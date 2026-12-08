// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Udin OS Contributors

#![no_std]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryBar {
    pub base: u64,
    pub size: u64,
    pub prefetchable: bool,
}

/// Checks a prefetchable BAR against UEFI WC capabilities.
///
/// The caller must separately ensure PAT support before changing mappings.
pub fn uefi_advertises_write_combining(
    bar: MemoryBar,
    memory_map: &[udin_ubp::MemoryMapEntry],
) -> bool {
    if !bar.prefetchable {
        return false;
    }
    let Some((start, rounded_end)) = page_aligned_extent(bar.base, bar.size) else {
        return false;
    };
    udin_ubp::memory_range_has_cache_capability(
        memory_map,
        udin_ubp::EFI_MEMORY_TYPE_MMIO,
        start,
        rounded_end - start,
        udin_ubp::EFI_MEMORY_ATTRIBUTE_WC,
    )
}

/// Blocks WC for a range when a non-prefetchable BAR shares any covered page.
/// Invalid range arithmetic blocks conservatively.
pub fn blocks_write_combining_for_range(
    bar: MemoryBar,
    range_start: u64,
    range_length: u64,
) -> bool {
    if bar.prefetchable {
        return false;
    }
    if range_length == 0
        || range_start % udin_ubp::PAGE_SIZE != 0
        || range_length % udin_ubp::PAGE_SIZE != 0
    {
        return true;
    }
    let Some((bar_start, bar_end)) = page_aligned_extent(bar.base, bar.size) else {
        return true;
    };
    let Some(range_end) = range_start.checked_add(range_length) else {
        return true;
    };
    bar_start < range_end && range_start < bar_end
}

fn page_aligned_extent(base: u64, size: u64) -> Option<(u64, u64)> {
    if size == 0 {
        return None;
    }
    let end = base.checked_add(size)?;
    let start = base & !(udin_ubp::PAGE_SIZE - 1);
    let rounded_end = end.checked_add(udin_ubp::PAGE_SIZE - 1)? & !(udin_ubp::PAGE_SIZE - 1);
    (rounded_end > start).then_some((start, rounded_end))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarDecodeError {
    UnexpectedUpperHalf,
    MissingUpperHalf,
    ReservedMemoryType,
    InvalidSize,
    MisalignedBase,
    AddressOverflow,
}

pub fn decode_memory_bar(
    base_low: u32,
    mask_low: u32,
    base_high: Option<u32>,
    mask_high: Option<u32>,
) -> Result<Option<MemoryBar>, BarDecodeError> {
    let memory_type = (base_low >> 1) & 0x3;
    let (base, mask, address_mask, width_mask) = match memory_type {
        0 => {
            if base_high.is_some() || mask_high.is_some() {
                return Err(BarDecodeError::UnexpectedUpperHalf);
            }
            (
                u64::from(base_low & 0xffff_fff0),
                u64::from(mask_low & 0xffff_fff0),
                0xffff_fff0,
                0xffff_ffff,
            )
        }
        1 => {
            if base_high.is_some() || mask_high.is_some() {
                return Err(BarDecodeError::UnexpectedUpperHalf);
            }
            (
                u64::from(base_low & 0x000f_fff0),
                u64::from(mask_low & 0x000f_fff0),
                0x000f_fff0,
                0x000f_ffff,
            )
        }
        2 => {
            let (Some(base_high), Some(mask_high)) = (base_high, mask_high) else {
                return Err(BarDecodeError::MissingUpperHalf);
            };
            (
                (u64::from(base_high) << 32) | u64::from(base_low & 0xffff_fff0),
                (u64::from(mask_high) << 32) | u64::from(mask_low & 0xffff_fff0),
                u64::MAX & !0xf,
                u64::MAX,
            )
        }
        _ => return Err(BarDecodeError::ReservedMemoryType),
    };

    if mask == 0 {
        return Ok(None);
    }

    let size = (!mask & width_mask).wrapping_add(1);
    if size == 0 || !size.is_power_of_two() {
        return Err(BarDecodeError::InvalidSize);
    }
    if base & !address_mask != 0 || base % size != 0 {
        return Err(BarDecodeError::MisalignedBase);
    }
    base.checked_add(size)
        .ok_or(BarDecodeError::AddressOverflow)?;

    Ok(Some(MemoryBar {
        base,
        size,
        prefetchable: base_low & 0x8 != 0,
    }))
}

#[cfg(test)]
mod tests {
    use super::{
        blocks_write_combining_for_range, decode_memory_bar, uefi_advertises_write_combining,
        BarDecodeError, MemoryBar,
    };

    fn mmio_entry(
        physical_start: u64,
        page_count: u64,
        attributes: u64,
    ) -> udin_ubp::MemoryMapEntry {
        udin_ubp::MemoryMapEntry {
            typ: udin_ubp::EFI_MEMORY_TYPE_MMIO,
            reserved: 0,
            physical_start,
            virtual_start: 0,
            page_count,
            attributes,
        }
    }

    #[test]
    fn requires_prefetchable_bar_and_full_wc_mmio_coverage() {
        let bar = MemoryBar {
            base: 0x8000_0000,
            size: 2 * udin_ubp::PAGE_SIZE,
            prefetchable: true,
        };
        let entries = [
            mmio_entry(0x8000_0000, 1, udin_ubp::EFI_MEMORY_ATTRIBUTE_WC),
            mmio_entry(0x8000_1000, 1, udin_ubp::EFI_MEMORY_ATTRIBUTE_WC),
        ];
        assert!(uefi_advertises_write_combining(bar, &entries));
        assert!(uefi_advertises_write_combining(
            MemoryBar {
                base: 0x8000_0010,
                size: 0x10,
                prefetchable: true,
            },
            &[mmio_entry(
                0x8000_0000,
                1,
                udin_ubp::EFI_MEMORY_ATTRIBUTE_WC,
            )],
        ));

        assert!(!uefi_advertises_write_combining(
            MemoryBar {
                prefetchable: false,
                ..bar
            },
            &entries,
        ));
        assert!(!uefi_advertises_write_combining(
            bar,
            &[mmio_entry(
                0x8000_0000,
                2,
                udin_ubp::EFI_MEMORY_ATTRIBUTE_UC,
            )],
        ));
        assert!(!uefi_advertises_write_combining(
            bar,
            &[
                mmio_entry(0x8000_0000, 1, udin_ubp::EFI_MEMORY_ATTRIBUTE_WC),
                mmio_entry(0x8000_2000, 1, udin_ubp::EFI_MEMORY_ATTRIBUTE_WC),
            ],
        ));
    }

    #[test]
    fn blocks_framebuffer_wc_for_overlapping_non_prefetchable_bars() {
        let framebuffer_start = 0x8000_0000;
        let framebuffer_length = udin_ubp::PAGE_SIZE;
        assert!(blocks_write_combining_for_range(
            MemoryBar {
                base: framebuffer_start + 0x10,
                size: 0x10,
                prefetchable: false,
            },
            framebuffer_start,
            framebuffer_length,
        ));
        assert!(!blocks_write_combining_for_range(
            MemoryBar {
                base: framebuffer_start + 0x10,
                size: 0x10,
                prefetchable: true,
            },
            framebuffer_start,
            framebuffer_length,
        ));
        assert!(!blocks_write_combining_for_range(
            MemoryBar {
                base: framebuffer_start + framebuffer_length,
                size: 0x10,
                prefetchable: false,
            },
            framebuffer_start,
            framebuffer_length,
        ));
    }

    #[test]
    fn decodes_a_32_bit_prefetchable_bar() {
        assert_eq!(
            decode_memory_bar(0xf000_0008, 0xff00_0008, None, None),
            Ok(Some(MemoryBar {
                base: 0xf000_0000,
                size: 0x0100_0000,
                prefetchable: true,
            }))
        );
    }

    #[test]
    fn decodes_a_64_bit_bar_above_four_gib() {
        assert_eq!(
            decode_memory_bar(0x0000_0004, 0xffff_e004, Some(1), Some(u32::MAX)),
            Ok(Some(MemoryBar {
                base: 0x1_0000_0000,
                size: 0x2000,
                prefetchable: false,
            }))
        );
    }

    #[test]
    fn decodes_a_below_one_megabyte_bar() {
        assert_eq!(
            decode_memory_bar(0x0008_0002, 0x000f_0002, None, None),
            Ok(Some(MemoryBar {
                base: 0x80000,
                size: 0x10000,
                prefetchable: false,
            }))
        );
    }

    #[test]
    fn reports_unimplemented_bar_without_creating_a_range() {
        assert_eq!(decode_memory_bar(0, 0, None, None), Ok(None));
    }

    #[test]
    fn rejects_incomplete_and_reserved_bar_encodings() {
        assert_eq!(
            decode_memory_bar(0x4, 0xffff_f004, None, None),
            Err(BarDecodeError::MissingUpperHalf)
        );
        assert_eq!(
            decode_memory_bar(0x6, 0xffff_f006, None, None),
            Err(BarDecodeError::ReservedMemoryType)
        );
        assert_eq!(
            decode_memory_bar(0x1000_0000, 0xffff_f000, Some(0), Some(0)),
            Err(BarDecodeError::UnexpectedUpperHalf)
        );
    }

    #[test]
    fn rejects_invalid_masks_bases_and_address_overflow() {
        assert_eq!(
            decode_memory_bar(0x1000_0000, 0xfffe_f000, None, None),
            Err(BarDecodeError::InvalidSize)
        );
        assert_eq!(
            decode_memory_bar(0x1000_1000, 0xffff_e000, None, None),
            Err(BarDecodeError::MisalignedBase)
        );
        assert_eq!(
            decode_memory_bar(0xffff_fff4, 0xffff_fff4, Some(u32::MAX), Some(u32::MAX),),
            Err(BarDecodeError::AddressOverflow)
        );
    }
}
