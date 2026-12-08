// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Udin OS Contributors

use udin_memory::{FrameAllocator, InitError};
use udin_ubp::MemoryMapEntry;

pub(crate) mod paging;
pub(crate) mod stack;

static mut FRAME_ALLOCATOR: FrameAllocator = FrameAllocator::empty();

#[derive(Clone, Copy)]
pub struct MemoryStatus {
    pub available_pages: u64,
    pub reclaimed_boot_services_pages: u64,
    pub pmm_candidate_pages_without_wb: u64,
    pub nx_enabled: bool,
    pub framebuffer_mapped: bool,
}

#[derive(Clone, Copy)]
pub enum MemoryInitError {
    Physical,
    NoUsableMemory,
    Paging,
    Framebuffer,
}

pub fn initialize(
    entries: &[MemoryMapEntry],
    framebuffer: udin_ubp::FramebufferInfo,
) -> Result<MemoryStatus, MemoryInitError> {
    {
        // SAFETY: Initialization runs once during single-core boot with interrupts
        // disabled, before any code can access the allocator.
        let allocator = unsafe { &mut *core::ptr::addr_of_mut!(FRAME_ALLOCATOR) };
        allocator
            .initialize_after_exit_boot_services(entries)
            .map_err(|error| match error {
                InitError::NoUsableMemory => MemoryInitError::NoUsableMemory,
                _ => MemoryInitError::Physical,
            })?;
    }

    // SAFETY: Initialization is still single-core and interrupts remain disabled.
    let frame = unsafe { allocate_frame() }.ok_or(MemoryInitError::Physical)?;
    // SAFETY: `frame` was just allocated and has no users.
    unsafe { free_frame(frame) }.map_err(|_| MemoryInitError::Physical)?;

    let nx_enabled = paging::initialize(entries).map_err(|_| MemoryInitError::Paging)?;
    let framebuffer_mapped =
        paging::initialize_framebuffer(framebuffer).map_err(|_| MemoryInitError::Framebuffer)?;
    let (available_pages, reclaimed_boot_services_pages, pmm_candidate_pages_without_wb) = {
        // SAFETY: Initialization remains single-core with interrupts disabled.
        let allocator = unsafe { &*core::ptr::addr_of!(FRAME_ALLOCATOR) };
        (
            allocator.available_pages(),
            allocator.accounting().reclaimed_boot_services_pages,
            allocator.accounting().pmm_candidate_pages_without_wb,
        )
    };
    Ok(MemoryStatus {
        available_pages,
        reclaimed_boot_services_pages,
        pmm_candidate_pages_without_wb,
        nx_enabled,
        framebuffer_mapped,
    })
}

/// Allocates one physical frame from the boot-initialized allocator.
///
/// # Safety
/// The caller must serialize all allocator access, keep interrupts disabled,
/// and ensure no other CPU can access the allocator concurrently.
pub unsafe fn allocate_frame() -> Option<u64> {
    // SAFETY: The caller guarantees exclusive access to the initialized allocator.
    unsafe { &mut *core::ptr::addr_of_mut!(FRAME_ALLOCATOR) }.allocate_frame()
}

/// Returns an allocated physical frame to the allocator.
///
/// # Safety
/// The caller must serialize all allocator access, keep interrupts disabled,
/// ensure no other CPU can access the allocator, and pass a frame allocated
/// from this allocator that is no longer in use.
pub unsafe fn free_frame(frame: u64) -> Result<(), udin_memory::FreeError> {
    // SAFETY: The caller guarantees exclusive access to the initialized allocator.
    unsafe { &mut *core::ptr::addr_of_mut!(FRAME_ALLOCATOR) }.free_frame(frame)
}

/// Returns the number of frames currently available to the PMM.
///
/// # Safety
/// The caller must serialize allocator access, keep interrupts disabled, and
/// ensure no other CPU can access the allocator concurrently.
pub unsafe fn available_pages() -> u64 {
    // SAFETY: The caller guarantees exclusive access to the initialized allocator.
    unsafe { &*core::ptr::addr_of!(FRAME_ALLOCATOR) }.available_pages()
}

/// Checks whether a physical range contains frames managed by the PMM.
///
/// # Safety
/// The caller must serialize allocator access and keep interrupts disabled.
pub(crate) unsafe fn overlaps_managed_range(start: u64, end: u64) -> bool {
    // SAFETY: The caller guarantees serialized access to the initialized allocator.
    unsafe { &*core::ptr::addr_of!(FRAME_ALLOCATOR) }.overlaps_managed_range(start, end)
}
