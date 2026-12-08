# Udin OS Architecture

## Toolchain
- Rust nightly with `rust-src` and `llvm-tools-preview`.
- UdinBoot: `x86_64-unknown-uefi`.
- UdinKernel: custom `config/x86_64-udin-kernel.json`.
- UdinFS and shared protocols are `#![no_std]`.

## Canonical Memory Map
- User: `0x0000_0000_0000_0000 - 0x0000_7fff_ffff_ffff`
- HHDM: `0xffff_8000_0000_0000`
- Kernel dynamic/MMIO regions: separate higher-half ranges
- Kernel image: `0xffff_ffff_8000_0000`; physical load base: `0x0010_0000`
- Boot mappings: the kernel ELF segments are mapped at their higher-half
  virtual addresses with ELF RX/R/RW permissions, with matching protected
  identity aliases at UdinBoot handoff. The kernel adds the HHDM at
  `0xffff_8000_0000_0000` using 1 GiB pages and switches physical page-table,
  ACPI, and APIC access to that direct map. Once UBP/ACPI use is complete and
  execution is on the guarded higher-half stack, the kernel removes the first
  512 GiB identity map. The VMM can reserve up to 64 canonical, unmapped 4 KiB
  guard pages;
  attempts to map a reserved page are rejected before page-table or PMM
  changes. The kernel establishes a known PAT UC entry and marks UEFI MMIO
  descriptors, local-APIC/IOAPIC register pages, a validated GOP framebuffer,
  and in-range assigned PCI memory BARs uncached in both identity and HHDM
  aliases before removing the identity map. PCI enumeration uses configuration
  mechanism 1 on segment 0 and probes BAR sizes with I/O and memory decoding
  disabled, restoring and verifying BARs and command state before mapping. GOP
  discovery only
  accepts the active RGB, BGR, or validated bitmask mode; BLT-only and
  malformed modes are reported unsupported. The kernel draws a static startup
  splash using the mapped framebuffer, then starts a fixed-capacity text
  console. PS/2 key events are decoded outside interrupt context and printable
  ASCII is echoed with wrapping and visible-row scrolling. The fixed-capacity
  buffer keeps up to 256 lines total; PageUp/PageDown navigate history, and
  new output returns the view to the live console. Canonical TTY input edits
  lines up to 128 bytes, treats Tab as one space, and submits through an
  eight-line queue. The kernel dispatches `help`, `clear`, and `mem` through a
  small `no_std` parser; unknown commands and arguments are reported. `clear`
  affects only the framebuffer console. This is not a general shell: processes,
  user-space, and program execution are not implemented. ANSI supports SGR
  colors/bold/reset, line/screen erase, and cursor positioning/movement via
  CSI `H`/`f`, `A`-`D`, `G`, and `d`. Cursor coordinates default to the first
  cell and clamp to the visible screen; extended colors are not supported.

UdinBoot now transfers the final UEFI memory map in UBP v1. The kernel validates
the normalized, non-overlapping descriptors and initializes the physical
frame allocator from conventional memory plus non-runtime UEFI Boot Services
memory after `ExitBootServices`. Loader, ACPI, runtime, MMIO, and other reserved
memory remain excluded. The allocator is single-core, uses fixed metadata
capacities, and only returns frames below the 512 GiB mapping limit. The
initial VMM can add and remove 4 KiB mappings, rejects collisions without
mutation, rolls back partial page-table allocation, and splits 1 GiB/2 MiB
leaves for permission changes. Guard-page reservations and a non-present-fault
probe are verified during boot. The idle loop now runs on a fixed 64-KiB
PMM-backed stack with a lower guard page. TSS RSP0 and IST1-5 are retargeted to
six separately guarded PMM stacks after memory initialization; a #PF probe
verifies the active page-fault IST. The inherited UEFI stack and static TSS
fallback storage remain mapped, and there is no general task-stack allocator.
MMIO cache updates split huge leaves only where needed; other HHDM regions
retain the broad inherited mapping policy. PCI ECAM/other segments, expansion
ROM BARs, and PCI drivers are not implemented. CR0.WP is enabled; EFER.NXE is
enabled when supported. Heap allocation is not implemented. The framebuffer
mapping is rejected if its
page-rounded range overflows, falls outside the HHDM, or overlaps PMM-managed
RAM; such a mapping failure halts boot rather than advertising a usable
framebuffer. The HHDM remains broad and writable, with NX when supported;
region-wide cache typing is incomplete. Identity-map removal is single-core
and halts if PCID is enabled because that TLB configuration is not supported.

## Crate Dependency Graph
`udin-ubp -> udinboot`; `udin-ubp -> udin-memory`; `udin-input`, `udin-pci`, `udin-shell`,
and `udin-terminal -> udin-kernel`. Later phases add `udinsys`, `udinfs-core`,
kernel subsystems, and userspace crates.
See [MEMORY_MANAGEMENT.md](./MEMORY_MANAGEMENT.md) for the current PMM/VMM
contract and limitations.

## Unsafe Boundary
Only UEFI tables, ELF buffers, page tables, CPU state, PCI configuration I/O,
and UART/MMIO operations may use `unsafe`.
