// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Udin OS Contributors

use core::alloc::Layout;

pub const HEAP_PAGE_SIZE: usize = 4096;
pub const HEAP_PAGE_COUNT: usize = 1024;
pub const HEAP_SIZE: usize = HEAP_PAGE_SIZE * HEAP_PAGE_COUNT;

const SLAB_CLASSES: [usize; 8] = [16, 32, 64, 128, 256, 512, 1024, 2048];
const SLAB_BITMAP_WORDS: usize = HEAP_PAGE_SIZE / 16 / 64;

const PAGE_FREE: u8 = 0;
const PAGE_SLAB: u8 = 1;
const PAGE_LARGE_HEAD: u8 = 2;
const PAGE_LARGE_TAIL: u8 = 3;

#[derive(Clone, Copy)]
struct HeapPage {
    kind: u8,
    class: u8,
    allocation_pages: u16,
    slots: [u64; SLAB_BITMAP_WORDS],
}

impl HeapPage {
    const EMPTY: Self = Self {
        kind: PAGE_FREE,
        class: 0,
        allocation_pages: 0,
        slots: [0; SLAB_BITMAP_WORDS],
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeapFreeError {
    UnalignedAddress,
    NotAllocated,
    AlreadyFree,
    LayoutMismatch,
}

pub struct HeapAllocator {
    pages: [HeapPage; HEAP_PAGE_COUNT],
}

impl HeapAllocator {
    pub const fn new() -> Self {
        Self {
            pages: [HeapPage::EMPTY; HEAP_PAGE_COUNT],
        }
    }

    pub fn allocate(&mut self, layout: Layout) -> Option<usize> {
        let size = layout.size().max(1);
        let alignment = layout.align();
        if size <= SLAB_CLASSES[SLAB_CLASSES.len() - 1]
            && alignment <= SLAB_CLASSES[SLAB_CLASSES.len() - 1]
        {
            return self.allocate_slab(size.max(alignment));
        }

        let pages = size.checked_add(HEAP_PAGE_SIZE - 1)? / HEAP_PAGE_SIZE;
        let alignment_pages = alignment.max(HEAP_PAGE_SIZE).div_ceil(HEAP_PAGE_SIZE);
        let start = self.find_free_run(pages, alignment_pages)?;
        self.pages[start].kind = PAGE_LARGE_HEAD;
        self.pages[start].allocation_pages = u16::try_from(pages).ok()?;
        for page in &mut self.pages[start + 1..start + pages] {
            page.kind = PAGE_LARGE_TAIL;
        }
        Some(start * HEAP_PAGE_SIZE)
    }

    pub fn deallocate(&mut self, offset: usize, layout: Layout) -> Result<(), HeapFreeError> {
        if offset >= HEAP_SIZE {
            return Err(HeapFreeError::NotAllocated);
        }
        let page_index = offset / HEAP_PAGE_SIZE;
        let within_page = offset % HEAP_PAGE_SIZE;
        let page = self.pages[page_index];
        if page.kind == PAGE_FREE {
            return Err(HeapFreeError::AlreadyFree);
        }

        if page.kind == PAGE_SLAB {
            let Some(class_index) = slab_class_index(layout) else {
                return Err(HeapFreeError::LayoutMismatch);
            };
            if page.class as usize != class_index {
                return Err(HeapFreeError::LayoutMismatch);
            }
            let class_size = SLAB_CLASSES[class_index];
            if !within_page.is_multiple_of(class_size) {
                return Err(HeapFreeError::UnalignedAddress);
            }
            let slot = within_page / class_size;
            let word = slot / 64;
            let mask = 1u64 << (slot % 64);
            if page.slots[word] & mask == 0 {
                return Err(HeapFreeError::AlreadyFree);
            }
            self.pages[page_index].slots[word] &= !mask;
            if self.pages[page_index].slots.iter().all(|word| *word == 0) {
                self.pages[page_index] = HeapPage::EMPTY;
            }
            return Ok(());
        }

        if within_page != 0 || page.kind != PAGE_LARGE_HEAD {
            return Err(HeapFreeError::NotAllocated);
        }
        let size = layout.size().max(1);
        let expected_pages = size
            .checked_add(HEAP_PAGE_SIZE - 1)
            .ok_or(HeapFreeError::LayoutMismatch)?
            / HEAP_PAGE_SIZE;
        let alignment_pages = layout.align().max(HEAP_PAGE_SIZE).div_ceil(HEAP_PAGE_SIZE);
        let count = usize::from(page.allocation_pages);
        if count != expected_pages
            || page_index % alignment_pages != 0
            || count == 0
            || page_index + count > HEAP_PAGE_COUNT
        {
            return Err(HeapFreeError::LayoutMismatch);
        }
        for entry in &mut self.pages[page_index..page_index + count] {
            *entry = HeapPage::EMPTY;
        }
        Ok(())
    }

    fn allocate_slab(&mut self, required: usize) -> Option<usize> {
        let class_index = SLAB_CLASSES.iter().position(|class| *class >= required)?;
        let class_size = SLAB_CLASSES[class_index];
        let slot_count = HEAP_PAGE_SIZE / class_size;

        for page_index in 0..HEAP_PAGE_COUNT {
            let page = self.pages[page_index];
            if page.kind != PAGE_SLAB || page.class as usize != class_index {
                continue;
            }
            for slot in 0..slot_count {
                let word = slot / 64;
                let mask = 1u64 << (slot % 64);
                if page.slots[word] & mask == 0 {
                    self.pages[page_index].slots[word] |= mask;
                    return Some(page_index * HEAP_PAGE_SIZE + slot * class_size);
                }
            }
        }

        let page_index = self.find_free_run(1, 1)?;
        let mut page = HeapPage::EMPTY;
        page.kind = PAGE_SLAB;
        page.class = class_index as u8;
        page.slots[0] = 1;
        self.pages[page_index] = page;
        Some(page_index * HEAP_PAGE_SIZE)
    }

    fn find_free_run(&self, count: usize, alignment_pages: usize) -> Option<usize> {
        if count == 0 || count > HEAP_PAGE_COUNT || !alignment_pages.is_power_of_two() {
            return None;
        }
        let mut start = 0;
        while start + count <= HEAP_PAGE_COUNT {
            let aligned = start.checked_add(alignment_pages - 1)? & !(alignment_pages - 1);
            if aligned + count > HEAP_PAGE_COUNT {
                return None;
            }
            if let Some(occupied) = self.pages[aligned..aligned + count]
                .iter()
                .position(|page| page.kind != PAGE_FREE)
            {
                start = aligned + occupied + 1;
            } else {
                return Some(aligned);
            }
        }
        None
    }
}

impl Default for HeapAllocator {
    fn default() -> Self {
        Self::new()
    }
}

fn slab_class_index(layout: Layout) -> Option<usize> {
    let required = layout.size().max(layout.align()).max(1);
    if required > SLAB_CLASSES[SLAB_CLASSES.len() - 1] {
        return None;
    }
    SLAB_CLASSES.iter().position(|class| *class >= required)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocates_and_reuses_slab_slots_with_layout_alignment() {
        let mut allocator = HeapAllocator::new();
        let layout = Layout::from_size_align(33, 32).unwrap();
        let first = allocator.allocate(layout).unwrap();
        let second = allocator.allocate(layout).unwrap();
        assert_eq!(first % 64, 0);
        assert_eq!(second - first, 64);
        allocator.deallocate(first, layout).unwrap();
        assert_eq!(allocator.allocate(layout), Some(first));
        allocator.deallocate(first, layout).unwrap();
        allocator.deallocate(second, layout).unwrap();
    }

    #[test]
    fn large_allocations_honor_alignment_and_reject_double_free() {
        let mut allocator = HeapAllocator::new();
        let layout = Layout::from_size_align(9000, 8192).unwrap();
        let offset = allocator.allocate(layout).unwrap();
        assert_eq!(offset % 8192, 0);
        allocator.deallocate(offset, layout).unwrap();
        assert_eq!(
            allocator.deallocate(offset, layout),
            Err(HeapFreeError::AlreadyFree)
        );
    }

    #[test]
    fn detects_fragmentation_and_recovers_after_freeing_all_blocks() {
        let mut allocator = HeapAllocator::new();
        let layout = Layout::from_size_align(HEAP_SIZE / 8, HEAP_PAGE_SIZE).unwrap();
        let mut offsets = [0; 8];
        for offset in &mut offsets {
            *offset = allocator.allocate(layout).unwrap();
        }
        for offset in offsets.iter().step_by(2) {
            allocator.deallocate(*offset, layout).unwrap();
        }
        let too_large = Layout::from_size_align(HEAP_SIZE / 4, HEAP_PAGE_SIZE).unwrap();
        assert_eq!(allocator.allocate(too_large), None);
        for offset in offsets.iter().skip(1).step_by(2) {
            allocator.deallocate(*offset, layout).unwrap();
        }
        assert_eq!(
            allocator.allocate(Layout::from_size_align(HEAP_SIZE, HEAP_PAGE_SIZE).unwrap()),
            Some(0)
        );
    }

    #[test]
    fn reports_out_of_memory_and_double_free_for_slab_slots() {
        let mut allocator = HeapAllocator::new();
        let layout = Layout::from_size_align(HEAP_PAGE_SIZE, HEAP_PAGE_SIZE).unwrap();
        assert_eq!(
            allocator.allocate(Layout::from_size_align(HEAP_SIZE + 1, 1).unwrap()),
            None
        );
        let offset = allocator.allocate(layout).unwrap();
        allocator.deallocate(offset, layout).unwrap();
        assert_eq!(
            allocator.deallocate(offset, layout),
            Err(HeapFreeError::AlreadyFree)
        );
    }
}
