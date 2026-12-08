// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Udin OS Contributors

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

const IA32_APIC_BASE: u32 = 0x1b;
const APIC_BASE_ADDRESS_MASK: u64 = 0x0000_000f_ffff_f000;
const APIC_GLOBAL_ENABLE: u64 = 1 << 11;
const APIC_X2APIC_ENABLE: u64 = 1 << 10;
const LAPIC_TPR: u64 = 0x80;
const LAPIC_EOI: u64 = 0xb0;
const LAPIC_SVR: u64 = 0xf0;
const LAPIC_LVT_TIMER: u64 = 0x320;
const LAPIC_LVT_LINT0: u64 = 0x350;
const LAPIC_LVT_LINT1: u64 = 0x360;
const LAPIC_TIMER_DIVIDE: u64 = 0x3e0;
const LAPIC_TIMER_INITIAL_COUNT: u64 = 0x380;
const LAPIC_TIMER_CURRENT_COUNT: u64 = 0x390;
const IOAPIC_SELECT: u64 = 0;
const IOAPIC_WINDOW: u64 = 0x10;
const IOAPIC_VERSION: u8 = 1;
const IOAPIC_REDIR_BASE: u8 = 0x10;
const IOAPIC_MASKED: u32 = 1 << 16;
const IOAPIC_ACTIVE_LOW: u32 = 1 << 13;
const IOAPIC_LEVEL_TRIGGERED: u32 = 1 << 15;
const APIC_TIMER_VECTOR: u8 = 64;
const APIC_KEYBOARD_VECTOR: u8 = 65;
const LAPIC_TIMER_VECTOR: u8 = 66;
const APIC_SERIAL_VECTOR: u8 = 67;
const APIC_RTC_VECTOR: u8 = 68;
const APIC_MOUSE_VECTOR: u8 = 69;
const APIC_SPURIOUS_VECTOR: u8 = 255;
const LAPIC_TIMER_PERIODIC: u32 = 1 << 17;
const MAX_IOAPICS: usize = 8;
const MAX_PROCESSORS: usize = 256;
const MAX_LOCAL_NMIS: usize = 32;
const MAX_ACPI_TABLE_SIZE: usize = 1024 * 1024;
const HHDM_PHYSICAL_LIMIT: u64 = 1 << 39;
const CALIBRATION_INTERVALS: u32 = 100;

static LAPIC_BASE: AtomicU64 = AtomicU64::new(0);
static CALIBRATION_TICKS: AtomicU32 = AtomicU32::new(0);
static CALIBRATION_START_COUNT: AtomicU32 = AtomicU32::new(0);
static LAPIC_TIMER_ACTIVE: AtomicBool = AtomicBool::new(false);
static LAPIC_TIMER_TICKS: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy)]
struct IoApic {
    address: u64,
    gsi_base: u32,
    redirection_count: u32,
}

impl IoApic {
    const EMPTY: Self = Self {
        address: 0,
        gsi_base: 0,
        redirection_count: 0,
    };
}

#[derive(Clone, Copy)]
struct Processor {
    uid: u8,
    apic_id: u8,
}

impl Processor {
    const EMPTY: Self = Self { uid: 0, apic_id: 0 };
}

#[derive(Clone, Copy)]
struct LocalApicNmi {
    processor_uid: u8,
    flags: u16,
    lint: u8,
}

impl LocalApicNmi {
    const EMPTY: Self = Self {
        processor_uid: 0,
        flags: 0,
        lint: 0,
    };
}

#[derive(Clone, Copy)]
struct IsaRoute {
    gsi: u32,
    active_low: bool,
    level_triggered: bool,
}

struct Topology {
    lapic_address: u64,
    ioapics: [IoApic; MAX_IOAPICS],
    ioapic_count: usize,
    isa_routes: [IsaRoute; 13],
    processors: [Processor; MAX_PROCESSORS],
    processor_count: usize,
    local_nmis: [LocalApicNmi; MAX_LOCAL_NMIS],
    local_nmi_count: usize,
}

pub(super) fn initialize(
    rsdp_address: u64,
    keyboard_ready: bool,
    serial_ready: bool,
    rtc_ready: bool,
    mouse_ready: bool,
) -> Result<(), &'static str> {
    if !cpu_has_apic() {
        return Err("CPU does not advertise xAPIC support");
    }

    let mut topology = parse_topology(rsdp_address)?;
    for ioapic in &mut topology.ioapics[..topology.ioapic_count] {
        let physical_address = ioapic.address;
        if !direct_mapped_range(physical_address, 0x20) || physical_address & 0xfff != 0 {
            return Err("MADT IOAPIC address is outside the supported mapping");
        }
        // SAFETY: Boot is still single-core with interrupts disabled. The
        // MADT-validated IOAPIC register page is reserved MMIO.
        unsafe { crate::memory::paging::set_mmio_range(physical_address, 0x1000) }
            .map_err(|_| "could not establish uncached IOAPIC mapping")?;
        ioapic.address = crate::memory::paging::physical_to_virtual(physical_address)
            .ok_or("MADT IOAPIC address is outside the HHDM")?;
        let version = ioapic_read(ioapic.address, IOAPIC_VERSION);
        if version == u32::MAX || version & 0xff == 0 || version & 0xff00_0000 != 0 {
            return Err("could not read an IOAPIC version register");
        }
        ioapic.redirection_count = ((version >> 16) & 0xff) + 1;
        if ioapic.redirection_count == 0
            || ioapic.redirection_count > 120
            || ioapic
                .gsi_base
                .checked_add(ioapic.redirection_count)
                .is_none()
        {
            return Err("invalid IOAPIC GSI range");
        }
    }
    for first_index in 0..topology.ioapic_count {
        let first = topology.ioapics[first_index];
        let first_end = first.gsi_base + first.redirection_count;
        for second in topology
            .ioapics
            .iter()
            .take(topology.ioapic_count)
            .skip(first_index + 1)
        {
            let second_end = second.gsi_base + second.redirection_count;
            if first.gsi_base < second_end && second.gsi_base < first_end {
                return Err("overlapping IOAPIC GSI ranges");
            }
        }
    }

    let timer_route = topology.isa_routes[0];
    let timer_ioapic = find_ioapic(&topology, timer_route.gsi)
        .ok_or("MADT does not map ISA timer IRQ0 to an IOAPIC")?;
    let keyboard_ioapic = if keyboard_ready {
        let route = topology.isa_routes[1];
        if route.gsi == timer_route.gsi {
            return Err("MADT maps timer and keyboard IRQs to the same GSI");
        }
        Some((
            route,
            find_ioapic(&topology, route.gsi)
                .ok_or("MADT does not map ISA keyboard IRQ1 to an IOAPIC")?,
        ))
    } else {
        None
    };
    let serial_ioapic = if serial_ready {
        let route = topology.isa_routes[4];
        if route.gsi == timer_route.gsi
            || keyboard_ioapic.is_some_and(|(keyboard, _)| route.gsi == keyboard.gsi)
        {
            return Err("MADT maps multiple active devices to the same GSI");
        }
        Some((
            route,
            find_ioapic(&topology, route.gsi).ok_or("MADT does not map COM1 IRQ4 to an IOAPIC")?,
        ))
    } else {
        None
    };
    let rtc_ioapic = if rtc_ready {
        let route = topology.isa_routes[8];
        if route.gsi == timer_route.gsi
            || keyboard_ioapic.is_some_and(|(keyboard, _)| route.gsi == keyboard.gsi)
            || serial_ioapic.is_some_and(|(serial, _)| route.gsi == serial.gsi)
        {
            return Err("MADT maps multiple active devices to the same GSI");
        }
        Some((
            route,
            find_ioapic(&topology, route.gsi).ok_or("MADT does not map RTC IRQ8 to an IOAPIC")?,
        ))
    } else {
        None
    };
    let mouse_ioapic = if mouse_ready {
        let route = topology.isa_routes[12];
        if route.gsi == timer_route.gsi
            || keyboard_ioapic.is_some_and(|(keyboard, _)| route.gsi == keyboard.gsi)
            || serial_ioapic.is_some_and(|(serial, _)| route.gsi == serial.gsi)
            || rtc_ioapic.is_some_and(|(rtc, _)| route.gsi == rtc.gsi)
        {
            return Err("MADT maps multiple active devices to the same GSI");
        }
        Some((
            route,
            find_ioapic(&topology, route.gsi)
                .ok_or("MADT does not map PS/2 mouse IRQ12 to an IOAPIC")?,
        ))
    } else {
        None
    };

    let lapic_physical_address = topology.lapic_address;
    if !direct_mapped_range(lapic_physical_address, 0x1000)
        || lapic_physical_address & 0xfff != 0
        || lapic_physical_address & !APIC_BASE_ADDRESS_MASK != 0
    {
        return Err("MADT local APIC address is outside the supported mapping");
    }
    // SAFETY: Boot is still single-core with interrupts disabled. The
    // MADT-validated local APIC register page is reserved MMIO.
    unsafe { crate::memory::paging::set_mmio_range(lapic_physical_address, 0x1000) }
        .map_err(|_| "could not establish uncached local APIC mapping")?;
    let lapic_address = crate::memory::paging::physical_to_virtual(lapic_physical_address)
        .ok_or("MADT local APIC address is outside the HHDM")?;
    crate::serial::write_raw("Local APIC/IOAPIC MMIO UC aliases verified\n");
    let mut apic_base = read_msr(IA32_APIC_BASE);
    if apic_base & APIC_X2APIC_ENABLE != 0 {
        return Err("x2APIC mode is not supported by this interrupt controller");
    }
    apic_base = (apic_base & !APIC_BASE_ADDRESS_MASK) | lapic_physical_address | APIC_GLOBAL_ENABLE;
    write_msr(IA32_APIC_BASE, apic_base);

    lapic_write(lapic_address, LAPIC_TPR, 0);
    lapic_write(lapic_address, LAPIC_LVT_TIMER, IOAPIC_MASKED);
    let svr = lapic_read(lapic_address, LAPIC_SVR);
    lapic_write(
        lapic_address,
        LAPIC_SVR,
        (svr & !0xff) | u32::from(APIC_SPURIOUS_VECTOR) | (1 << 8),
    );
    let apic_id = (lapic_read(lapic_address, 0x20) >> 24) & 0xff;
    configure_local_nmis(&topology, apic_id as u8, lapic_address);

    for ioapic in &topology.ioapics[..topology.ioapic_count] {
        for index in 0..ioapic.redirection_count {
            let low_register = IOAPIC_REDIR_BASE + (index as u8 * 2);
            ioapic_write(ioapic.address, low_register, IOAPIC_MASKED);
            ioapic_write(ioapic.address, low_register + 1, apic_id << 24);
        }
    }

    crate::arch::pic::mask_all();
    crate::arch::pic::configure_pit();
    route_legacy_interrupts_to_apic();
    LAPIC_BASE.store(lapic_address, Ordering::Release);
    CALIBRATION_TICKS.store(0, Ordering::Relaxed);
    LAPIC_TIMER_ACTIVE.store(false, Ordering::Relaxed);
    LAPIC_TIMER_TICKS.store(0, Ordering::Relaxed);
    lapic_write(lapic_address, LAPIC_TIMER_DIVIDE, 0x3);
    lapic_write(
        lapic_address,
        LAPIC_LVT_TIMER,
        u32::from(LAPIC_TIMER_VECTOR) | IOAPIC_MASKED,
    );
    lapic_write(lapic_address, LAPIC_TIMER_INITIAL_COUNT, u32::MAX);
    program_route(
        timer_ioapic.0.address,
        timer_ioapic.1,
        timer_route,
        APIC_TIMER_VECTOR,
        apic_id,
    );
    if let Some((route, ioapic)) = keyboard_ioapic {
        program_route(
            ioapic.0.address,
            ioapic.1,
            route,
            APIC_KEYBOARD_VECTOR,
            apic_id,
        );
    }
    if let Some((route, ioapic)) = serial_ioapic {
        program_route(
            ioapic.0.address,
            ioapic.1,
            route,
            APIC_SERIAL_VECTOR,
            apic_id,
        );
    }
    if let Some((route, ioapic)) = rtc_ioapic {
        program_route(ioapic.0.address, ioapic.1, route, APIC_RTC_VECTOR, apic_id);
    }
    if let Some((route, ioapic)) = mouse_ioapic {
        program_route(
            ioapic.0.address,
            ioapic.1,
            route,
            APIC_MOUSE_VECTOR,
            apic_id,
        );
    }

    crate::serial::write_raw("Local APIC/IOAPIC routing enabled\n");
    Ok(())
}

pub(super) fn eoi() {
    let base = LAPIC_BASE.load(Ordering::Acquire);
    if base != 0 {
        lapic_write(base, LAPIC_EOI, 0);
    }
}

pub(super) fn pit_tick() {
    if LAPIC_TIMER_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let base = LAPIC_BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }

    let tick = CALIBRATION_TICKS.fetch_add(1, Ordering::Relaxed);
    if tick == 0 {
        CALIBRATION_START_COUNT.store(
            lapic_read(base, LAPIC_TIMER_CURRENT_COUNT),
            Ordering::Relaxed,
        );
        return;
    }
    if tick != CALIBRATION_INTERVALS {
        return;
    }

    let start = CALIBRATION_START_COUNT.load(Ordering::Relaxed);
    let current = lapic_read(base, LAPIC_TIMER_CURRENT_COUNT);
    let Some(elapsed) = start.checked_sub(current) else {
        crate::serial::write_raw("Local APIC timer calibration failed; PIT remains active\n");
        return;
    };
    let periodic_count = elapsed / CALIBRATION_INTERVALS;
    if periodic_count == 0 || current == 0 {
        crate::serial::write_raw("Local APIC timer calibration failed; PIT remains active\n");
        return;
    }

    let periodic_lvt = u32::from(LAPIC_TIMER_VECTOR) | LAPIC_TIMER_PERIODIC | IOAPIC_MASKED;
    lapic_write(base, LAPIC_LVT_TIMER, periodic_lvt);
    lapic_write(base, LAPIC_TIMER_INITIAL_COUNT, periodic_count);
    lapic_write(
        base,
        LAPIC_LVT_TIMER,
        u32::from(LAPIC_TIMER_VECTOR) | LAPIC_TIMER_PERIODIC,
    );
    LAPIC_TIMER_ACTIVE.store(true, Ordering::Release);
    crate::serial::write_raw("Local APIC timer calibrated from PIT\n");
}

pub(super) fn timer_interrupt() {
    if LAPIC_TIMER_ACTIVE.load(Ordering::Acquire) {
        let ticks = LAPIC_TIMER_TICKS.fetch_add(1, Ordering::Relaxed) + 1;
        if ticks == 1 {
            crate::serial::write_raw("Local APIC timer delivered\n");
        } else if ticks == 100 {
            crate::serial::write_raw("Local APIC timer reached 100 periodic ticks\n");
        }
    }
}

pub(super) fn route_legacy_interrupts_to_pic() {
    outb(0x22, 0x70);
    outb(0x23, inb(0x23) & !1);
}

fn program_route(
    ioapic_address: u64,
    redirection_index: u32,
    route: IsaRoute,
    vector: u8,
    apic_id: u32,
) {
    let low_register = IOAPIC_REDIR_BASE + (redirection_index as u8 * 2);
    let mut low = u32::from(vector);
    if route.active_low {
        low |= IOAPIC_ACTIVE_LOW;
    }
    if route.level_triggered {
        low |= IOAPIC_LEVEL_TRIGGERED;
    }
    ioapic_write(ioapic_address, low_register, low | IOAPIC_MASKED);
    ioapic_write(ioapic_address, low_register + 1, apic_id << 24);
    ioapic_write(ioapic_address, low_register, low);
}

fn find_ioapic(topology: &Topology, gsi: u32) -> Option<(IoApic, u32)> {
    topology.ioapics[..topology.ioapic_count]
        .iter()
        .find_map(|ioapic| {
            let end = ioapic.gsi_base.checked_add(ioapic.redirection_count)?;
            if gsi >= ioapic.gsi_base && gsi < end {
                Some((*ioapic, gsi - ioapic.gsi_base))
            } else {
                None
            }
        })
}

fn parse_topology(rsdp_address: u64) -> Result<Topology, &'static str> {
    let madt = find_madt(rsdp_address)?;
    let table_length = validate_sdt(madt, *b"APIC")?;
    if table_length < 44 {
        return Err("MADT is shorter than its fixed header");
    }

    let mut topology = Topology {
        lapic_address: u64::from(read_u32(madt + 36)),
        ioapics: [IoApic::EMPTY; MAX_IOAPICS],
        ioapic_count: 0,
        isa_routes: [
            default_isa_route(0),
            default_isa_route(1),
            default_isa_route(2),
            default_isa_route(3),
            default_isa_route(4),
            default_isa_route(5),
            default_isa_route(6),
            default_isa_route(7),
            default_isa_route(8),
            default_isa_route(9),
            default_isa_route(10),
            default_isa_route(11),
            default_isa_route(12),
        ],
        processors: [Processor::EMPTY; MAX_PROCESSORS],
        processor_count: 0,
        local_nmis: [LocalApicNmi::EMPTY; MAX_LOCAL_NMIS],
        local_nmi_count: 0,
    };
    let mut seen_override = [false; 13];
    let mut offset = 44usize;
    while offset < table_length {
        if table_length - offset < 2 {
            return Err("truncated MADT entry header");
        }
        let entry = madt
            .checked_add(offset as u64)
            .ok_or("MADT entry address overflow")?;
        let kind = read_u8(entry);
        let length = usize::from(read_u8(entry + 1));
        if length < 2 || length > table_length - offset {
            return Err("invalid MADT entry length");
        }

        match kind {
            0 => {
                if length < 8 {
                    return Err("truncated MADT local APIC processor entry");
                }
                let flags = read_u32(entry + 4);
                if flags & 3 != 0 {
                    if topology.processor_count == MAX_PROCESSORS {
                        return Err("too many local APIC processors in MADT");
                    }
                    topology.processors[topology.processor_count] = Processor {
                        uid: read_u8(entry + 2),
                        apic_id: read_u8(entry + 3),
                    };
                    topology.processor_count += 1;
                }
            }
            1 => {
                if length < 12 {
                    return Err("truncated MADT IOAPIC entry");
                }
                if topology.ioapic_count == MAX_IOAPICS {
                    return Err("too many IOAPICs in MADT");
                }
                let address = u64::from(read_u32(entry + 4));
                if address == 0 {
                    return Err("MADT contains a zero IOAPIC address");
                }
                topology.ioapics[topology.ioapic_count] = IoApic {
                    address,
                    gsi_base: read_u32(entry + 8),
                    redirection_count: 0,
                };
                topology.ioapic_count += 1;
            }
            2 => {
                if length < 10 {
                    return Err("truncated MADT interrupt source override");
                }
                let bus = read_u8(entry + 2);
                let source = read_u8(entry + 3);
                if bus == 0 && source < 13 {
                    let route_index = usize::from(source);
                    if seen_override[route_index] {
                        return Err("duplicate ISA interrupt source override");
                    }
                    let flags = read_u16(entry + 8);
                    let polarity = flags & 3;
                    let trigger = (flags >> 2) & 3;
                    if flags & !0x0f != 0 || polarity == 2 || trigger == 2 {
                        return Err("reserved MADT interrupt override flags");
                    }
                    topology.isa_routes[route_index] = IsaRoute {
                        gsi: read_u32(entry + 4),
                        active_low: polarity == 3,
                        level_triggered: trigger == 3,
                    };
                    seen_override[route_index] = true;
                }
            }
            5 => {
                if length < 12 {
                    return Err("truncated MADT local APIC address override");
                }
                topology.lapic_address = read_u64(entry + 4);
            }
            4 => {
                if length < 6 {
                    return Err("truncated MADT local APIC NMI entry");
                }
                if topology.local_nmi_count == MAX_LOCAL_NMIS {
                    return Err("too many local APIC NMI entries in MADT");
                }
                let flags = read_u16(entry + 3);
                let polarity = flags & 3;
                let trigger = (flags >> 2) & 3;
                if flags & !0x0f != 0 || polarity == 2 || trigger == 2 {
                    return Err("reserved MADT local APIC NMI flags");
                }
                let lint = read_u8(entry + 5);
                if lint > 1 {
                    return Err("invalid MADT local APIC LINT input");
                }
                let processor_uid = read_u8(entry + 2);
                if topology.local_nmis[..topology.local_nmi_count]
                    .iter()
                    .any(|nmi| nmi.processor_uid == processor_uid && nmi.lint == lint)
                {
                    return Err("duplicate MADT local APIC NMI route");
                }
                topology.local_nmis[topology.local_nmi_count] = LocalApicNmi {
                    processor_uid,
                    flags,
                    lint,
                };
                topology.local_nmi_count += 1;
            }
            _ => {}
        }
        offset += length;
    }

    if topology.lapic_address == 0 || topology.ioapic_count == 0 {
        return Err("MADT does not describe a local APIC and IOAPIC");
    }
    Ok(topology)
}

const fn default_isa_route(gsi: u32) -> IsaRoute {
    IsaRoute {
        gsi,
        active_low: false,
        level_triggered: false,
    }
}

fn configure_local_nmis(topology: &Topology, apic_id: u8, lapic_address: u64) {
    let processor_uid = topology.processors[..topology.processor_count]
        .iter()
        .find(|processor| processor.apic_id == apic_id)
        .map(|processor| processor.uid);
    let mut routes = [None; 2];
    let mut specific_route = [false; 2];
    for route in &topology.local_nmis[..topology.local_nmi_count] {
        let is_specific = route.processor_uid != 0xff;
        if is_specific && Some(route.processor_uid) != processor_uid {
            continue;
        }
        let lint = usize::from(route.lint);
        if is_specific {
            routes[lint] = Some(*route);
            specific_route[lint] = true;
        } else if !specific_route[lint] && routes[lint].is_none() {
            routes[lint] = Some(*route);
        }
    }

    for (lint, register) in [LAPIC_LVT_LINT0, LAPIC_LVT_LINT1].into_iter().enumerate() {
        let value = routes[lint].map_or(IOAPIC_MASKED, |route| {
            let mut value = 4 << 8;
            if route.flags & 3 == 3 {
                value |= IOAPIC_ACTIVE_LOW;
            }
            if (route.flags >> 2) & 3 == 3 {
                value |= IOAPIC_LEVEL_TRIGGERED;
            }
            value
        });
        lapic_write(lapic_address, register, value);
    }
}

fn find_madt(rsdp_address: u64) -> Result<u64, &'static str> {
    if !direct_mapped_range(rsdp_address, 20) || !bytes_equal(rsdp_address, b"RSD PTR ") {
        return Err("invalid ACPI RSDP address or signature");
    }
    if !checksum_valid(rsdp_address, 20) {
        return Err("invalid ACPI RSDP checksum");
    }
    let revision = read_u8(rsdp_address + 15);
    let (root_address, entry_size, root_signature) = if revision >= 2 {
        if !direct_mapped_range(rsdp_address, 36) {
            return Err("ACPI 2.0 RSDP is outside the HHDM");
        }
        let rsdp_length = read_u32(rsdp_address + 20) as usize;
        if !(36..=4096).contains(&rsdp_length)
            || !direct_mapped_range(rsdp_address, rsdp_length)
            || !checksum_valid(rsdp_address, rsdp_length)
        {
            return Err("invalid ACPI 2.0 RSDP length or checksum");
        }
        let xsdt = read_u64(rsdp_address + 24);
        if xsdt != 0 {
            (xsdt, 8usize, *b"XSDT")
        } else {
            (u64::from(read_u32(rsdp_address + 16)), 4usize, *b"RSDT")
        }
    } else {
        (u64::from(read_u32(rsdp_address + 16)), 4usize, *b"RSDT")
    };

    let root_length = validate_sdt(root_address, root_signature)?;
    let entries_length = root_length - 36;
    if entries_length % entry_size != 0 {
        return Err("invalid ACPI root table entry array");
    }
    for offset in (36..root_length).step_by(entry_size) {
        let entry_address = root_address
            .checked_add(offset as u64)
            .ok_or("ACPI root entry address overflow")?;
        let table_address = if entry_size == 8 {
            read_u64(entry_address)
        } else {
            u64::from(read_u32(entry_address))
        };
        if direct_mapped_range(table_address, 4) && bytes_equal(table_address, b"APIC") {
            validate_sdt(table_address, *b"APIC")?;
            return Ok(table_address);
        }
    }
    Err("ACPI root table does not contain a MADT")
}

fn validate_sdt(address: u64, signature: [u8; 4]) -> Result<usize, &'static str> {
    if !direct_mapped_range(address, 36) || !bytes_equal(address, &signature) {
        return Err("invalid ACPI table address or signature");
    }
    let length = read_u32(address + 4) as usize;
    if !(36..=MAX_ACPI_TABLE_SIZE).contains(&length)
        || !direct_mapped_range(address, length)
        || !checksum_valid(address, length)
    {
        return Err("invalid ACPI table length or checksum");
    }
    Ok(length)
}

fn checksum_valid(address: u64, length: usize) -> bool {
    if !direct_mapped_range(address, length) {
        return false;
    }
    // SAFETY: The HHDM maps this complete physical range and callers validate its bounds.
    let bytes = unsafe { core::slice::from_raw_parts(hhdm_address(address) as *const u8, length) };
    bytes.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte)) == 0
}

fn bytes_equal(address: u64, expected: &[u8]) -> bool {
    if !direct_mapped_range(address, expected.len()) {
        return false;
    }
    // SAFETY: The HHDM maps this complete physical range.
    let bytes =
        unsafe { core::slice::from_raw_parts(hhdm_address(address) as *const u8, expected.len()) };
    bytes == expected
}

fn direct_mapped_range(address: u64, length: usize) -> bool {
    address != 0
        && address < HHDM_PHYSICAL_LIMIT
        && address
            .checked_add(length as u64)
            .is_some_and(|end| end <= HHDM_PHYSICAL_LIMIT)
}

fn hhdm_address(physical_address: u64) -> u64 {
    crate::memory::paging::physical_to_virtual(physical_address)
        .expect("validated physical address is within the HHDM")
}

fn read_u8(address: u64) -> u8 {
    // SAFETY: Callers validate that this physical ACPI address lies within the HHDM.
    unsafe { core::ptr::read_unaligned(hhdm_address(address) as *const u8) }
}

fn read_u16(address: u64) -> u16 {
    // SAFETY: Callers validate that this physical ACPI address lies within the HHDM.
    unsafe { core::ptr::read_unaligned(hhdm_address(address) as *const u16) }
}

fn read_u32(address: u64) -> u32 {
    // SAFETY: Callers validate that this physical ACPI address lies within the HHDM.
    unsafe { core::ptr::read_unaligned(hhdm_address(address) as *const u32) }
}

fn read_u64(address: u64) -> u64 {
    // SAFETY: Callers validate that this physical ACPI address lies within the HHDM.
    unsafe { core::ptr::read_unaligned(hhdm_address(address) as *const u64) }
}

fn cpu_has_apic() -> bool {
    core::arch::x86_64::__cpuid(1).edx & (1 << 9) != 0
}

fn read_msr(msr: u32) -> u64 {
    let low: u32;
    let high: u32;
    // SAFETY: IA32_APIC_BASE is a supported x86 architectural MSR.
    unsafe {
        core::arch::asm!(
            "rdmsr",
            in("ecx") msr,
            out("eax") low,
            out("edx") high,
            options(nomem, nostack, preserves_flags),
        );
    }
    (u64::from(high) << 32) | u64::from(low)
}

fn write_msr(msr: u32, value: u64) {
    // SAFETY: IA32_APIC_BASE is a supported x86 architectural MSR.
    unsafe {
        core::arch::asm!(
            "wrmsr",
            in("ecx") msr,
            in("eax") value as u32,
            in("edx") (value >> 32) as u32,
            options(nomem, nostack, preserves_flags),
        );
    }
}

fn lapic_read(base: u64, offset: u64) -> u32 {
    // SAFETY: The local APIC registers are mapped UC through their HHDM alias.
    unsafe { core::ptr::read_volatile((base + offset) as *const u32) }
}

fn lapic_write(base: u64, offset: u64, value: u32) {
    // SAFETY: The local APIC registers are mapped UC through their HHDM alias.
    unsafe { core::ptr::write_volatile((base + offset) as *mut u32, value) }
}

fn ioapic_read(base: u64, register: u8) -> u32 {
    // SAFETY: The IOAPIC selector and window are mapped UC through their HHDM alias.
    unsafe {
        core::ptr::write_volatile((base + IOAPIC_SELECT) as *mut u32, u32::from(register));
        core::ptr::read_volatile((base + IOAPIC_WINDOW) as *const u32)
    }
}

fn ioapic_write(base: u64, register: u8, value: u32) {
    // SAFETY: The IOAPIC selector and window are mapped UC through their HHDM alias.
    // SAFETY: The IOAPIC selector and window are mapped MMIO at the validated MADT address.
    unsafe {
        core::ptr::write_volatile((base + IOAPIC_SELECT) as *mut u32, u32::from(register));
        core::ptr::write_volatile((base + IOAPIC_WINDOW) as *mut u32, value);
    }
}

fn route_legacy_interrupts_to_apic() {
    outb(0x22, 0x70);
    outb(0x23, inb(0x23) | 1);
}

fn outb(port: u16, value: u8) {
    // SAFETY: Ports 0x22/0x23 implement the standard x86 IMCR interface.
    unsafe {
        core::arch::asm!(
            "out dx, al",
            in("dx") port,
            in("al") value,
            options(nomem, nostack, preserves_flags),
        );
    }
}

fn inb(port: u16) -> u8 {
    let value: u8;
    // SAFETY: Ports 0x22/0x23 implement the standard x86 IMCR interface.
    unsafe {
        core::arch::asm!(
            "in al, dx",
            in("dx") port,
            out("al") value,
            options(nomem, nostack, preserves_flags),
        );
    }
    value
}
