// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Udin OS Contributors

use udin_pci::{decode_memory_bar, MemoryBar};

const CONFIG_ADDRESS: u16 = 0x0cf8;
const CONFIG_DATA: u16 = 0x0cfc;
const MAX_BUSES: usize = 256;
const MAX_BARS: usize = 6;
const PAGE_SIZE: u64 = 4096;

struct ScanSummary {
    functions: u32,
    uncached_bars: u32,
    write_combining_bars: u32,
    skipped_bars: u32,
    framebuffer_wc_blocked: bool,
}

/// # Safety
/// The caller must keep interrupts disabled and serialize PCI and page-table access.
pub(super) unsafe fn initialize(
    memory_map: &[udin_ubp::MemoryMapEntry],
    framebuffer: udin_ubp::FramebufferInfo,
) -> Result<bool, &'static str> {
    let mut summary = ScanSummary {
        functions: 0,
        uncached_bars: 0,
        write_combining_bars: 0,
        skipped_bars: 0,
        framebuffer_wc_blocked: false,
    };
    let framebuffer_range = if framebuffer.is_valid() && framebuffer.is_present() {
        page_aligned_range(framebuffer.base, framebuffer.size)
    } else {
        None
    };
    let mut buses = [0u8; MAX_BUSES];
    let mut queued = [false; MAX_BUSES];
    let mut queue_head = 0;
    let mut queue_tail = 1;
    buses[0] = 0;
    queued[0] = true;

    while queue_head < queue_tail {
        let bus = buses[queue_head];
        queue_head += 1;
        scan_bus(
            bus,
            &mut buses,
            &mut queue_tail,
            &mut queued,
            &mut summary,
            memory_map,
            framebuffer_range,
        )?;
    }

    crate::serial::write_raw("PCI scan: ");
    crate::write_decimal(u64::from(summary.functions));
    crate::serial::write_raw(" functions, ");
    crate::write_decimal(u64::from(summary.uncached_bars));
    crate::serial::write_raw(" memory BARs UC, ");
    crate::write_decimal(u64::from(summary.write_combining_bars));
    crate::serial::write_raw(" memory BARs WC, ");
    crate::write_decimal(u64::from(summary.skipped_bars));
    crate::serial::write_raw(" memory BARs skipped\n");
    Ok(!summary.framebuffer_wc_blocked)
}

fn scan_bus(
    bus: u8,
    buses: &mut [u8; MAX_BUSES],
    queue_tail: &mut usize,
    queued: &mut [bool; MAX_BUSES],
    summary: &mut ScanSummary,
    memory_map: &[udin_ubp::MemoryMapEntry],
    framebuffer_range: Option<(u64, u64)>,
) -> Result<(), &'static str> {
    for device in 0..32u8 {
        let id = read_config(bus, device, 0, 0);
        if id as u16 == u16::MAX {
            continue;
        }

        let header = (read_config(bus, device, 0, 0x0c) >> 16) as u8;
        scan_function(
            bus,
            device,
            0,
            header,
            buses,
            queue_tail,
            queued,
            summary,
            memory_map,
            framebuffer_range,
        )?;
        if header & 0x80 != 0 {
            for function in 1..8u8 {
                if read_config(bus, device, function, 0) as u16 != u16::MAX {
                    let header = (read_config(bus, device, function, 0x0c) >> 16) as u8;
                    scan_function(
                        bus,
                        device,
                        function,
                        header,
                        buses,
                        queue_tail,
                        queued,
                        summary,
                        memory_map,
                        framebuffer_range,
                    )?;
                }
            }
        }
    }
    Ok(())
}

fn scan_function(
    bus: u8,
    device: u8,
    function: u8,
    header: u8,
    buses: &mut [u8; MAX_BUSES],
    queue_tail: &mut usize,
    queued: &mut [bool; MAX_BUSES],
    summary: &mut ScanSummary,
    memory_map: &[udin_ubp::MemoryMapEntry],
    framebuffer_range: Option<(u64, u64)>,
) -> Result<(), &'static str> {
    summary.functions = summary.functions.saturating_add(1);
    let header_type = header & 0x7f;
    if header_type == 1 && (read_config(bus, device, function, 0x08) >> 16) as u16 == 0x0604 {
        let numbers = read_config(bus, device, function, 0x18);
        let secondary = (numbers >> 8) as u8;
        if secondary != 0 && !queued[usize::from(secondary)] && *queue_tail < MAX_BUSES {
            buses[*queue_tail] = secondary;
            *queue_tail += 1;
            queued[usize::from(secondary)] = true;
        }
    }

    let bar_count = match header_type {
        0 => 6,
        1 => 2,
        2 => 1,
        _ => 0,
    };
    probe_and_map_bars(
        bus,
        device,
        function,
        bar_count,
        summary,
        memory_map,
        framebuffer_range,
    )
}

fn probe_and_map_bars(
    bus: u8,
    device: u8,
    function: u8,
    bar_count: usize,
    summary: &mut ScanSummary,
    memory_map: &[udin_ubp::MemoryMapEntry],
    framebuffer_range: Option<(u64, u64)>,
) -> Result<(), &'static str> {
    let command = read_config_word(bus, device, function, 0x04);
    write_config_word(bus, device, function, 0x04, command & !0x3);

    let mut ranges: [Option<(u8, MemoryBar)>; MAX_BARS] = [None; MAX_BARS];
    let mut range_count = 0;
    let mut restore_failed = false;
    let mut index = 0;
    while index < bar_count {
        let offset = 0x10 + (index as u8) * 4;
        let base_low = read_config(bus, device, function, offset);
        if base_low == 0 || base_low & 1 != 0 {
            index += 1;
            continue;
        }

        let memory_type = (base_low >> 1) & 0x3;
        if memory_type == 3 {
            summary.skipped_bars = summary.skipped_bars.saturating_add(1);
            index += 1;
            continue;
        }
        if memory_type == 2 && index + 1 >= bar_count {
            summary.skipped_bars = summary.skipped_bars.saturating_add(1);
            index += 1;
            continue;
        }

        let base_high = if memory_type == 2 {
            Some(read_config(bus, device, function, offset + 4))
        } else {
            None
        };
        write_config(bus, device, function, offset, u32::MAX);
        if memory_type == 2 {
            write_config(bus, device, function, offset + 4, u32::MAX);
        }
        let mask_low = read_config(bus, device, function, offset);
        let mask_high = if memory_type == 2 {
            Some(read_config(bus, device, function, offset + 4))
        } else {
            None
        };
        if let Some(base_high) = base_high {
            write_config(bus, device, function, offset + 4, base_high);
            restore_failed |= read_config(bus, device, function, offset + 4) != base_high;
        }
        write_config(bus, device, function, offset, base_low);
        restore_failed |= read_config(bus, device, function, offset) != base_low;

        match decode_memory_bar(base_low, mask_low, base_high, mask_high) {
            Ok(Some(bar)) if bar.base != 0 => {
                ranges[range_count] = Some((index as u8, bar));
                range_count += 1;
            }
            Ok(_) => summary.skipped_bars = summary.skipped_bars.saturating_add(1),
            Err(_) => summary.skipped_bars = summary.skipped_bars.saturating_add(1),
        }
        index += if memory_type == 2 { 2 } else { 1 };
    }

    write_config_word(bus, device, function, 0x04, command);
    restore_failed |= read_config_word(bus, device, function, 0x04) != command;
    if restore_failed {
        return Err("could not restore PCI configuration state after BAR sizing");
    }

    for (bar_index, bar) in ranges[..range_count].iter().flatten() {
        if framebuffer_range.is_some_and(|(start, length)| {
            udin_pci::blocks_write_combining_for_range(*bar, start, length)
        }) {
            summary.framebuffer_wc_blocked = true;
        }
        match page_range(*bar) {
            Some((start, length)) => {
                // SAFETY: PCI configuration has established an assigned memory
                // BAR range; setup is single-core with interrupts disabled.
                if unsafe { crate::memory::paging::set_mmio_range(start, length) }.is_err() {
                    crate::serial::write_raw("PCI BAR UC mapping failed at ");
                    write_bdf(bus, device, function);
                    crate::serial::write_raw(" BAR");
                    crate::write_decimal(u64::from(*bar_index));
                    crate::serial::write_raw(" base ");
                    crate::write_hex(bar.base);
                    crate::serial::write_raw("\n");
                    return Err("could not establish uncached PCI BAR mapping");
                }
                let write_combining = if udin_pci::uefi_advertises_write_combining(*bar, memory_map)
                {
                    // SAFETY: The assigned prefetchable BAR owns this range;
                    // the UEFI map and PAT gate the WC transition.
                    match unsafe {
                        crate::memory::paging::try_enable_write_combining_range(
                            start, length, memory_map,
                        )
                    } {
                        Ok(enabled) => enabled,
                        Err(_) => {
                            crate::serial::write_raw("PCI BAR WC mapping failed at ");
                            write_bdf(bus, device, function);
                            crate::serial::write_raw(" BAR");
                            crate::write_decimal(u64::from(*bar_index));
                            crate::serial::write_raw(" base ");
                            crate::write_hex(bar.base);
                            crate::serial::write_raw("\n");
                            return Err("could not establish write-combining PCI BAR mapping");
                        }
                    }
                } else {
                    false
                };
                if write_combining {
                    summary.write_combining_bars = summary.write_combining_bars.saturating_add(1);
                } else {
                    summary.uncached_bars = summary.uncached_bars.saturating_add(1);
                }
                crate::serial::write_raw("PCI memory BAR ");
                write_bdf(bus, device, function);
                crate::serial::write_raw(" BAR");
                crate::write_decimal(u64::from(*bar_index));
                crate::serial::write_raw(" base ");
                crate::write_hex(bar.base);
                crate::serial::write_raw(" size ");
                crate::write_decimal(bar.size);
                crate::serial::write_raw(" bytes ");
                crate::serial::write_raw(if write_combining { "WC\n" } else { "UC\n" });
            }
            None => summary.skipped_bars = summary.skipped_bars.saturating_add(1),
        }
    }
    Ok(())
}

fn page_range(bar: MemoryBar) -> Option<(u64, u64)> {
    let (start, length) = page_aligned_range(bar.base, bar.size)?;
    let rounded_end = start.checked_add(length)?;
    if rounded_end <= start
        || crate::memory::paging::physical_to_virtual(start).is_none()
        || crate::memory::paging::physical_to_virtual(rounded_end - 1).is_none()
    {
        return None;
    }
    Some((start, length))
}

fn page_aligned_range(base: u64, size: u64) -> Option<(u64, u64)> {
    let end = base.checked_add(size)?;
    let start = base & !(PAGE_SIZE - 1);
    let rounded_end = end.checked_add(PAGE_SIZE - 1)? & !(PAGE_SIZE - 1);
    (rounded_end > start).then_some((start, rounded_end - start))
}

fn write_bdf(bus: u8, device: u8, function: u8) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let bdf = [
        HEX[usize::from(bus >> 4)],
        HEX[usize::from(bus & 0xf)],
        b':',
        HEX[usize::from(device >> 4)],
        HEX[usize::from(device & 0xf)],
        b'.',
        HEX[usize::from(function)],
    ];
    // SAFETY: BDF contains only initialized ASCII hexadecimal characters and punctuation.
    let text = unsafe { core::str::from_utf8_unchecked(&bdf) };
    crate::serial::write_raw(text);
}

fn config_address(bus: u8, device: u8, function: u8, offset: u8) -> u32 {
    0x8000_0000
        | (u32::from(bus) << 16)
        | (u32::from(device) << 11)
        | (u32::from(function) << 8)
        | u32::from(offset & 0xfc)
}

fn read_config(bus: u8, device: u8, function: u8, offset: u8) -> u32 {
    write_config_address(config_address(bus, device, function, offset));
    let value: u32;
    // SAFETY: PCI configuration mechanism 1 uses the fixed CF8/CFC I/O ports.
    unsafe {
        core::arch::asm!(
            "in eax, dx",
            in("dx") CONFIG_DATA,
            out("eax") value,
            options(nomem, nostack, preserves_flags),
        );
    }
    value
}

fn write_config(bus: u8, device: u8, function: u8, offset: u8, value: u32) {
    write_config_address(config_address(bus, device, function, offset));
    // SAFETY: PCI configuration mechanism 1 uses the fixed CF8/CFC I/O ports.
    unsafe {
        core::arch::asm!(
            "out dx, eax",
            in("dx") CONFIG_DATA,
            in("eax") value,
            options(nomem, nostack, preserves_flags),
        );
    }
}

fn read_config_word(bus: u8, device: u8, function: u8, offset: u8) -> u16 {
    write_config_address(config_address(bus, device, function, offset));
    let value: u16;
    // SAFETY: PCI configuration mechanism 1 supports word accesses via CFC+offset.
    unsafe {
        core::arch::asm!(
            "in ax, dx",
            in("dx") (CONFIG_DATA + u16::from(offset & 2)),
            out("ax") value,
            options(nomem, nostack, preserves_flags),
        );
    }
    value
}

fn write_config_word(bus: u8, device: u8, function: u8, offset: u8, value: u16) {
    write_config_address(config_address(bus, device, function, offset));
    // SAFETY: PCI command is updated with a word write to avoid touching W1C status bits.
    unsafe {
        core::arch::asm!(
            "out dx, ax",
            in("dx") (CONFIG_DATA + u16::from(offset & 2)),
            in("ax") value,
            options(nomem, nostack, preserves_flags),
        );
    }
}

fn write_config_address(address: u32) {
    // SAFETY: PCI configuration mechanism 1 uses the fixed CF8 address port.
    unsafe {
        core::arch::asm!(
            "out dx, eax",
            in("dx") CONFIG_ADDRESS,
            in("eax") address,
            options(nomem, nostack, preserves_flags),
        );
    }
}
