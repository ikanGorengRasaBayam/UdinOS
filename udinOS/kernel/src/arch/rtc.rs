// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Udin OS Contributors

use core::sync::atomic::{AtomicU64, Ordering};

const CMOS_INDEX_PORT: u16 = 0x70;
const CMOS_DATA_PORT: u16 = 0x71;
const RTC_REGISTER_A: u8 = 0x0a;
const RTC_REGISTER_B: u8 = 0x0b;
const RTC_REGISTER_C: u8 = 0x0c;
const RTC_RATE_2_HZ: u8 = 0x0f;
const PERIODIC_INTERRUPT: u8 = 1 << 6;
const ALARM_INTERRUPT: u8 = 1 << 5;
const UPDATE_INTERRUPT: u8 = 1 << 4;
const INTERRUPT_ENABLES: u8 = PERIODIC_INTERRUPT | ALARM_INTERRUPT | UPDATE_INTERRUPT;
const PERIODIC_FLAG: u8 = 1 << 6;

static IRQ_TICKS: AtomicU64 = AtomicU64::new(0);

pub(super) fn prepare() -> Result<(), &'static str> {
    let original_a = read_register(RTC_REGISTER_A);
    let original_b = read_register(RTC_REGISTER_B);

    write_register(RTC_REGISTER_B, original_b & !INTERRUPT_ENABLES);
    let register_a = (original_a & 0xf0) | RTC_RATE_2_HZ;
    write_register(RTC_REGISTER_A, register_a);
    let _ = read_register(RTC_REGISTER_C);

    if read_register(RTC_REGISTER_A) & 0x0f != RTC_RATE_2_HZ
        || read_register(RTC_REGISTER_B) & INTERRUPT_ENABLES != 0
    {
        write_register(RTC_REGISTER_A, original_a);
        write_register(RTC_REGISTER_B, original_b);
        let _ = read_register(RTC_REGISTER_C);
        return Err("RTC periodic mode could not be configured");
    }

    IRQ_TICKS.store(0, Ordering::Relaxed);
    Ok(())
}

pub(super) fn enable() -> bool {
    let _ = read_register(RTC_REGISTER_C);
    let register_b = read_register(RTC_REGISTER_B) & !INTERRUPT_ENABLES;
    write_register(RTC_REGISTER_B, register_b | PERIODIC_INTERRUPT);
    let enabled = read_register(RTC_REGISTER_B) & PERIODIC_INTERRUPT != 0;
    if !enabled {
        write_register(RTC_REGISTER_B, register_b);
    }
    enabled
}

pub(super) fn handle_irq() {
    if read_register(RTC_REGISTER_C) & PERIODIC_FLAG != 0 {
        let previous_ticks = IRQ_TICKS.fetch_add(1, Ordering::Relaxed);
        if previous_ticks == 3 {
            crate::serial::write_raw("RTC periodic IRQ8 delivered 4 ticks\n");
        }
    }
}

fn read_register(register: u8) -> u8 {
    let previous_index = select_register(register);
    let value = inb(CMOS_DATA_PORT);
    restore_index(previous_index);
    value
}

fn write_register(register: u8, value: u8) {
    let previous_index = select_register(register);
    outb(CMOS_DATA_PORT, value);
    io_wait();
    restore_index(previous_index);
}

fn select_register(register: u8) -> u8 {
    let previous_index = inb(CMOS_INDEX_PORT);
    outb(CMOS_INDEX_PORT, (previous_index & 0x80) | (register & 0x7f));
    io_wait();
    previous_index
}

fn restore_index(previous_index: u8) {
    outb(CMOS_INDEX_PORT, previous_index);
    io_wait();
}

fn io_wait() {
    outb(0x80, 0);
}

fn outb(port: u16, value: u8) {
    // SAFETY: The CMOS index/data and POST ports are fixed legacy x86 I/O ports.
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
    // SAFETY: CMOS index/data ports are fixed legacy x86 I/O ports.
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
