# Udin OS

Udin OS is a from-scratch x86-64 Rust `no_std` operating system project.
Milestone 1 establishes the UdinBoot Protocol, custom kernel target, COM1 serial output,
UEFI boot package, and a reproducible QEMU/OVMF launch path.

```sh
make build
make image
make test
make qemu-test
make run
# Or use `make run-gui` for a graphical display with COM1 output in this terminal.
```

## Development Status
Milestone 1 (UEFI boot to COM1 serial) is verified. Phase 2 has loaded the
kernel GDT/TSS and passed controlled `INT3`, `#GP`, `#PF`, and `#DF` dispatch
tests with IST-backed diagnostics. ACPI/MADT-based xAPIC/IOAPIC routing handles
PIT IRQ0, PS/2 IRQ1/IRQ12, COM1 IRQ4, and RTC IRQ8; all have tested legacy PIC
fallback paths. PS/2 mouse movement and button packets are handled on IRQ12,
and the RTC periodic interrupt is configured at 2 Hz. The local APIC timer is
PIT-calibrated and periodic. QEMU NMI/MCE injection reaches the dedicated IST
handlers; physical-hardware validation, additional devices, SMP/x2APIC, and
exception recovery remain in progress.
The final UEFI memory map is transferred to the kernel and initializes a
tested physical frame allocator. An initial 4 KiB VMM map/unmap path and
CR0.WP/NXE setup and controlled write-protection/NX faults are verified in
QEMU. A 512 GiB HHDM direct map is also verified, including on-demand splitting
of 1 GiB/2 MiB mappings. The kernel now runs at `0xffffffff80000000` with
per-segment RX/R/RW permissions, tests CR0.WP/NX where supported, and the PMM
reclaims non-runtime UEFI Boot Services memory while reserving loader, ACPI,
runtime, and MMIO regions. These memory paths are verified in QEMU; the broad
identity map is removed after boot information is consumed and the kernel
switches to its guarded stack; the HHDM remains broad. The idle loop uses a
64-KiB PMM-backed stack, and TSS RSP0/IST1-5 use six separate 16-KiB PMM-backed
stacks; each has a lower guard page and boot-time access/fault checks. The
page-fault IST guard is also tested after installing the new TSS pointers. The
original UEFI stack and static fallback stack storage remain inactive but
mapped through the HHDM; this is not a general task stack allocator. UEFI MMIO descriptors,
APIC/IOAPIC pages, and in-range assigned PCI memory BARs receive verified UC
policy on both aliases before identity-map removal. PCI scanning currently
covers segment 0 through configuration mechanism 1; resources outside the
HHDM are skipped, and there are no PCI device drivers. UdinBoot discovers and
validates the active UEFI GOP mode, and the kernel maps a supported framebuffer
UC through identity and HHDM aliases before identity-map removal. QEMU/OVMF
verified the 1280x800 BGR mode and UC aliases with APIC/NX and PIC/no-NX boots.
A static text-and-graphics boot splash now transitions to a framebuffer text console.
PS/2 Set 1 text is echoed with wrapping, backspace, newline, tabs, and visible
row scrolling. PageUp/PageDown navigate up to 256 total buffered lines;
incoming text returns the view to the live cursor. Decoded key events remain
available on serial. Canonical TTY input supports backspace, Tab-as-space,
128-byte lines, and Enter submission through an eight-line queue; submitted
lines are dispatched to the kernel built-ins `help`, `clear`, and `mem`.
Unknown commands and unexpected arguments report errors. `clear` affects only
the framebuffer console, retaining serial diagnostics. This is not a
general-purpose shell: command arguments, processes, user-space programs, and
program execution are not implemented. The terminal supports the ANSI subset
SGR colors/bold/reset, line/screen erase, and cursor positioning/movement via
CSI `H`/`f`, `A`-`D`, `G`, and `d`; extended colors remain unsupported.
`make test` runs host tests, while `make qemu-test` rebuilds the image and
checks boot plus interactive behavior in APIC/NX and PIC/no-NX configurations.
PCI ECAM/other segments, expansion-ROM BARs, remaining typed MMIO regions,
general task/interrupt stack allocation, and heap allocation remain pending.
