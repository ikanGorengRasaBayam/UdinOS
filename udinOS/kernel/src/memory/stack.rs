// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Udin OS Contributors

use super::paging::{self, PageFlags};

const PAGE_SIZE: u64 = 4096;
const STACK_ARENA_BASE: u64 = 0xffff_a000_0000_0000;
const STACK_SLOT_SIZE: u64 = 128 * 1024;
const STACK_SLOT_COUNT: usize = 7;
const MAX_STACK_PAGE_COUNT: usize = 16;
const STACK_PROBE_VALUE: u64 = 0x5544_494e_5354_414b;

pub(crate) const BOOTSTRAP_STACK_SLOT: usize = 0;
pub(crate) const BOOTSTRAP_STACK_PAGE_COUNT: usize = 16;
pub(crate) const TSS_STACK_PAGE_COUNT: usize = 4;

#[derive(Clone, Copy)]
pub(crate) struct GuardedStack {
    pub(crate) top: u64,
    pub(crate) guard_address: u64,
    base: u64,
    page_count: usize,
    frames: [u64; MAX_STACK_PAGE_COUNT],
}

/// Allocates a stack in its fixed virtual slot, reserving and testing its guard.
///
/// # Safety
/// The caller must keep interrupts disabled, ensure single-core access to PMM
/// and VMM, and initialize the exception handlers before the guard-page probe.
pub(crate) unsafe fn allocate(
    slot: usize,
    page_count: usize,
    nx_enabled: bool,
) -> Result<GuardedStack, &'static str> {
    if slot >= STACK_SLOT_COUNT || page_count == 0 || page_count > MAX_STACK_PAGE_COUNT {
        return Err("invalid guarded stack slot or size");
    }

    let slot_offset = (slot as u64)
        .checked_mul(STACK_SLOT_SIZE)
        .ok_or("guarded stack slot address overflow")?;
    let guard_address = STACK_ARENA_BASE
        .checked_add(slot_offset)
        .ok_or("guarded stack address overflow")?;
    let base = guard_address
        .checked_add(PAGE_SIZE)
        .ok_or("guarded stack base overflow")?;
    let stack_bytes = (page_count as u64)
        .checked_mul(PAGE_SIZE)
        .ok_or("guarded stack size overflow")?;
    let top = base
        .checked_add(stack_bytes)
        .ok_or("guarded stack top overflow")?;

    // SAFETY: The caller guarantees exclusive VMM access with interrupts disabled.
    unsafe { paging::reserve_guard_page(guard_address) }
        .map_err(|_| "guard page could not be reserved")?;

    let mut stack = GuardedStack {
        top,
        guard_address,
        base,
        page_count,
        frames: [0; MAX_STACK_PAGE_COUNT],
    };
    let mut flags = PageFlags::WRITABLE;
    if nx_enabled {
        flags = flags.union(PageFlags::NO_EXECUTE);
    }

    let mut mapped_pages = 0;
    for index in 0..page_count {
        // SAFETY: The caller guarantees exclusive access to the initialized PMM.
        let Some(frame) = (unsafe { super::allocate_frame() }) else {
            if !rollback(&stack, mapped_pages) {
                return Err("guarded stack allocation rollback failed");
            }
            return Err("guarded stack physical memory is exhausted");
        };
        let virtual_address = base + index as u64 * PAGE_SIZE;
        // SAFETY: The frame is PMM-owned, the slot is reserved for this stack,
        // and all page-table access is serialized.
        if unsafe { paging::map_page(virtual_address, frame, flags) }.is_err() {
            // SAFETY: A failed map leaves this newly allocated frame unmapped.
            let frame_released = unsafe { super::free_frame(frame) }.is_ok();
            let rollback_succeeded = rollback(&stack, mapped_pages);
            if !frame_released || !rollback_succeeded {
                return Err("guarded stack mapping rollback failed");
            }
            return Err("guarded stack page mapping failed");
        }
        stack.frames[index] = frame;
        mapped_pages += 1;
    }

    if !crate::arch::verify_not_present_write_fault(guard_address) {
        if !rollback(&stack, mapped_pages) {
            return Err("guarded stack fault-test rollback failed");
        }
        return Err("guard page did not fault as expected");
    }

    let probe_address = top - core::mem::size_of::<u64>() as u64;
    // SAFETY: The probe address lies within the newly mapped top stack page.
    unsafe { core::ptr::write_volatile(probe_address as *mut u64, STACK_PROBE_VALUE) };
    // SAFETY: The same stack page remains mapped and writable.
    let observed = unsafe { core::ptr::read_volatile(probe_address as *const u64) };
    if observed != STACK_PROBE_VALUE {
        if !rollback(&stack, mapped_pages) {
            return Err("guarded stack access-test rollback failed");
        }
        return Err("guarded stack mapping failed its access test");
    }

    Ok(stack)
}

/// Releases an inactive stack and its guard reservation.
///
/// # Safety
/// The stack must not be current or referenced by the TSS or another CPU.
pub(crate) unsafe fn release(stack: GuardedStack) -> Result<(), &'static str> {
    if rollback(&stack, stack.page_count) {
        Ok(())
    } else {
        Err("guarded stack release failed")
    }
}

fn rollback(stack: &GuardedStack, mapped_pages: usize) -> bool {
    for index in (0..mapped_pages).rev() {
        let virtual_address = stack.base + index as u64 * PAGE_SIZE;
        // SAFETY: This stack owns these mappings and access is serialized.
        let Ok(mapping) = (unsafe { paging::unmap_page(virtual_address) }) else {
            return false;
        };
        if mapping.physical_address != stack.frames[index] {
            return false;
        }
        // SAFETY: The mapping was detached before its PMM frame is freed.
        if unsafe { super::free_frame(mapping.physical_address) }.is_err() {
            return false;
        }
    }

    // SAFETY: All stack mappings were removed before releasing their guard.
    unsafe { paging::release_guard_page(stack.guard_address) }.is_ok()
}
