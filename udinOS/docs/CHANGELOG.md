# Changelog

## Unreleased - Serial output reliability and QEMU stability matrix

- After successful UART initialization, raw serial output now waits for the
  transmitter-holding register to become ready before each byte. Before
  initialization, error reporting remains best-effort. This fixes truncated
  messages when keyboard-event logging and TTY overflow reporting coincide.
- Added `make qemu-test` and a standard-library QMP runner. It checks boot-time
  UEFI/PMM/VMM/guard/cache/PCI/framebuffer/interrupt markers, COM1 receive,
  Shift/Caps/punctuation, every built-in command, backspace/Tab, the 128-byte
  TTY boundary, intact one-time overflow reporting under load, framebuffer
  clearing through a QEMU screendump, PS/2 mouse packets, and PageUp/PageDown
  key events in both APIC/NX and PIC/no-NX profiles.
- `cargo fmt --all -- --check`, `make test` (90 host tests), and
  `make qemu-test` passed. QEMU exits cleanly through QMP after each profile.
  ANSI escape-sequence rendering remains host-tested; the QMP matrix does not
  inject arbitrary ANSI sequences. Physical NMI/MCE and firmware paths absent
  from OVMF remain outside this verification.
- UEFI MMIO port-space descriptors (type 12) now share the reserved UC/NX
  mapping path with MMIO descriptors. The shared type classifier also keeps
  them out of PMM and counts them as MMIO. Host tests cover type recognition,
  accounting, and allocation exclusion; OVMF supplies no type-12 descriptor,
  so that specific cache transition is not claimed as runtime-tested.
- After this change, `cargo fmt --all -- --check`, `make test` (92 host tests),
  and `make qemu-test` passed on APIC/NX and PIC/no-NX.
- Renamed the graphical QEMU launcher target to `run-gui`; the existing `run`
  target remains the headless serial-console launcher. `run-gui` forwards COM1
  diagnostics to the invoking terminal while displaying the framebuffer.
- Launched `make run-gui` with the graphical display active; the serial stream
  showed the expected boot probes and reached `Kernel idle loop: running on
  allocated stack`.
- Made `image` a phony target with explicit `boot` and `kernel` prerequisites,
  so parallel Make builds finish both artifacts before assembling the disk
  image without relying on a recursive Make invocation.
- Verified the dependency change with `make -j2 qemu-test`; the full APIC/NX
  and PIC/no-NX stability matrix passed.

## Unreleased - ANSI terminal cursor addressing

- The terminal model now implements CSI absolute cursor positioning (`H`/`f`),
  relative movement (`A`-`D`), and absolute column/row positioning (`G`/`d`).
  Coordinates are one-based with ANSI defaults, clamp to visible dimensions,
  and can address blank visible rows without discarding existing terminal
  history.
- Added host tests for cursor movement, overwrite behavior, coordinate
  defaults/clamping, blank-row extension, and preserving later lines when
  moving or writing from earlier lines. `cargo fmt --all -- --check`, `make
  test` (90 host tests), and `make image` passed. QEMU/OVMF APIC/NX and
  PIC/no-NX each validated UBP v1 and reached kernel idle; both runs were
  stopped by a 12-second timeout after idle. The ANSI cursor model is tested on
  the host; QEMU was used as a boot regression check, not as an ANSI injection
  test. Extended colors remain unsupported.

## Unreleased - UEFI file resource lifecycle and validation

- `LocateProtocol`, `OpenVolume`, and file `Open` now clear output handles and
  reject `EFI_SUCCESS` with a null handle rather than letting callers
  dereference null. File reads now take a bounded mutable slice, return the
  actual byte count, and reject firmware-reported lengths beyond the supplied
  buffer. The loader uses its allocated 16 MiB buffer as that bound.
- The loader now closes both the kernel file and root volume after reading,
  attempts both closes even if one fails, and releases the temporary 16 MiB
  staging allocation after ELF loading (also on read/load errors), before
  building the final memory map.
- File `Open` converts nonempty ASCII paths to terminated UTF-16 and rejects
  embedded NUL, non-ASCII, or paths that exceed its 32-code-unit buffer instead
  of silently truncating them. The loader passes its root path without a
  pre-embedded terminator.
- Mock-firmware tests cover valid and null protocol handles, read lengths and
  over-reporting, path conversion/boundaries, and invalid path rejection.
  Close tests verify both handles are attempted after read and close failures.
  `cargo fmt --all -- --check`, `make test` (88 host tests), and `make image`
  passed. QEMU/OVMF APIC/NX and PIC/no-NX each validated UBP v1 and reached
  kernel idle; PMM reported 63,737 and 63,738 available frames, respectively,
  4,096 more than the matching pre-release runs. Both runs were stopped by a
  12-second timeout after idle.

## Unreleased - kernel built-in command shell

- TTY submissions now reach a small `no_std` command parser and kernel command
  dispatcher. The built-ins are `help`, `clear` (framebuffer console only; the
  serial log is retained), and `mem` (PMM free-frame count and approximate MiB).
  Empty lines are ignored; unknown commands and unexpected arguments report
  errors. This is not a user-space shell and does not provide command
  arguments, processes, or program execution.
- Added host parser tests for all built-ins, blank input, whitespace, unknown
  commands, and unexpected arguments. `cargo fmt --all -- --check`, `make test`
  (82 host tests), and `make image` passed. QEMU/OVMF Q35 256 MiB APIC/NX
  accepted keyboard-entered `help`, `mem`, an unknown command, and `clear`;
  serial output confirmed help text, PMM statistics, and error reporting.
  `qemu64,-apic,-nx` booted through the PIC/no-NX fallback to idle.

## Unreleased - UEFI memory-map retry state machine

- Extracted the final map retrieval and `ExitBootServices` retry sequence into
  the boot-services wrapper used by UdinBoot. It retries stale keys with a new
  map, distinguishes `EFI_BUFFER_TOO_SMALL` before exit from a too-small map
  after an exit attempt, and rejects maps over the UBP entry limit before exit.
- Extracted the outer memory-map allocation loop into the production helper and
  added mock-firmware tests that force map growth, verify freeing the old block,
  re-querying requirements, allocating a larger block, and completing handoff.
  The tests also verify the four-allocation retry bound.
- `cargo fmt --all -- --check`, `cargo test -p udinboot`, `make test` (79 host
  tests), and `make image` passed. QEMU/OVMF APIC/NX and PIC/no-NX each validated
  UBP v1 and reached idle (111 and 105 map entries); both runs ended at the
  15-second timeout. OVMF did not naturally trigger the outer reallocation
  path; its complete behavior is covered by the mock-firmware test.

## Unreleased - UBP memory-map copy consistency

- The kernel now rejects UBP memory maps whose first external entry does not
  match the `memory_map` copy embedded in `UdinBootInfo`. Added host regression
  coverage for both matching and mismatched records; the v1 layout is unchanged.
- `cargo fmt --all -- --check`, `make test` (69 host tests), and `make image`
  passed. QEMU/OVMF APIC/NX and PIC/no-NX each validated UBP v1 and reached
  kernel idle; map counts were 111 and 105. The 15-second timeout stopped each
  run after idle.

## Unreleased - dynamically sized UEFI memory map

- UdinBoot now queries the firmware descriptor stride and map size after its
  other boot allocations, then reserves a contiguous header/map block with 32
  descriptors of slack. The raw buffer is capped at 1 MiB; a too-small map
  retrieval triggers a bounded free/re-query/reallocate cycle. After the first
  `ExitBootServices` attempt, stale-key retries only refresh the map and never
  allocate or free; if the refreshed map no longer fits, boot fails rather
  than resizing. The normalized UBP v1 map is rejected before exit if it
  exceeds its 64 KiB capacity.
- Added host tests for dynamic sizing/slack, page rounding, invalid descriptor
  stride and size, overflow, the raw-buffer cap, and normalized UBP capacity.
  `make test` now includes the bootloader test binary. `cargo fmt --all
  -- --check`, `make test` (68 host tests), and `make image` passed. QEMU/OVMF
  Q35 256 MiB APIC/NX and `qemu64,-apic,-nx` PIC/no-NX each validated UBP v1
  and reached kernel idle (map counts 111 and 105); both runs were stopped by
  the 15-second timeout after idle. These OVMF maps did not exercise the outer
  reallocation path; its production helper is now exercised end-to-end with a
  mock firmware that forces `EFI_BUFFER_TOO_SMALL` and subsequent map growth.

## Unreleased - persistent and unaccepted UEFI memory

- `EfiPersistentMemory` remains outside PMM and now receives WB only when its
  complete descriptor advertises WB capability, otherwise UC for its HHDM
  range. `EfiUnacceptedMemoryType` receives the same alias exclusion as
  unusable memory; pages are not accessed until a platform acceptance protocol
  exists. Neither type appeared in the tested OVMF maps.
- Added host coverage that persistent and unaccepted descriptors are never
  allocated, plus persistent WB capability classification. `cargo fmt --all
  -- --check`, `make test` (65 host tests), and `make image` passed. QEMU
  APIC/NX and PIC/no-NX each reached idle; both reported 0 persistent, unusable,
  and unaccepted pages. The generic alias-removal probe passed on each run.
  Real persistent/unusable/unaccepted descriptor paths remain unexercised
  because those types were absent from both OVMF maps.

## Unreleased - UEFI unusable-memory exclusion

- UEFI `EfiUnusableMemoryType` pages are now removed from both the identity
  map and HHDM instead of remaining accidentally addressable through the
  broad direct map. The range is checked against PMM ownership, clipped to
  the HHDM, and removed with 1-GiB/2-MiB huge-page handling and alias
  verification. PMM host tests confirm these pages are never allocated.
- `cargo fmt --all -- --check`, `make test` (64 host tests), and `make image`
  passed. QEMU/OVMF APIC/NX and PIC/no-NX each verified that a temporary
  physical page faults through both aliases while unmapped, restored
  successfully, and reached idle. Neither OVMF map contained unusable or
  unaccepted descriptors, so their real descriptor paths were not triggered
  at runtime.

## Unreleased - runtime-attribute cache policy

- Runtime cache classification now includes descriptors carrying
  `EFI_MEMORY_ATTRIBUTE_RUNTIME`, even when their UEFI type is Conventional or
  Boot Services. Such ranges remain excluded from PMM and now receive WB only
  when the complete descriptor advertises WB; otherwise the in-HHDM range is
  configured UC with active-alias verification. Runtime classification is
  shared with memory accounting.
- `cargo fmt --all -- --check`, `make test` (63 host tests), and `make image`
  passed. QEMU/OVMF APIC/NX and PIC/no-NX each reached idle and reported
  5 runtime WB ranges, 0 UC. Neither OVMF map contained a runtime-attributed
  Conventional/Boot Services descriptor, so that exact cache transition is
  covered by the host classifier test but not boot-tested.

## Unreleased - UEFI ReservedMemoryType cache policy

- The in-HHDM portion of UEFI `EfiReservedMemoryType` descriptors now selects
  WB only when the complete descriptor advertises WB capability; otherwise it
  is configured UC. It remains unavailable to PMM, and the transition checks
  PMM overlap and verifies active aliases.
- `cargo fmt --all -- --check`, `make test` (62 host tests), and `make image`
  passed. QEMU/OVMF APIC/NX and PIC/no-NX each verified one WB and one UC
  reserved descriptor range, including the UC fallback, and reached idle.
  Other reserved/device types remain unclassified; effective MTRR-combined
  cache types were not read back.

## Unreleased - WB-capability-gated RAM

- PMM now manages Conventional and reclaimable Boot Services ranges only when
  their descriptors are non-runtime and advertise WB capability. Otherwise-
  reclaimable RAM without WB is excluded from PMM and its in-HHDM portion is
  mapped UC through identity and HHDM aliases. Accounting reports these pages
  when initialization succeeds; PMM fails closed with a distinct boot
  diagnostic if no allocatable region remains. WB-capable RAM keeps the
  initial WB selector, verified at both range ends through identity and HHDM
  aliases.
- Host tests cover exclusion when a RAM candidate lacks WB and failure when no
  WB-capable candidate remains. `cargo fmt --all -- --check`, `make test`
  (62 host tests), `make build`, and `make image` passed. QEMU/OVMF APIC/NX
  verified 92 WB RAM ranges; PIC/no-NX verified 86. Both reported 0 UC RAM
  ranges and 0 PMM candidate pages without WB, then reached idle. The OVMF
  maps did not exercise the UC RAM fallback.

## Unreleased - runtime memory allocation and accounting

- PMM now rejects every descriptor carrying `EFI_MEMORY_ATTRIBUTE_RUNTIME`
  before considering its memory type. This prevents a malformed or unusual
  Conventional descriptor from becoming allocatable; Boot Services reclamation
  remains limited to non-runtime descriptors. Runtime accounting now includes
  descriptors with the runtime attribute or Runtime Services Code/Data types,
  even if the type and attribute do not agree.
- Added host regression tests for Conventional memory carrying the runtime
  attribute and for type/attribute-based runtime accounting.
  `cargo fmt --all -- --check`, `make test` (60 host tests), and `make image`
  passed. QEMU/OVMF APIC/NX and PIC/no-NX both preserved the existing boot path
  through idle. The OVMF maps used here did not contain a Conventional
  runtime-attributed descriptor, so that negative case is host-tested only.

## Unreleased - typed firmware cache policy

- In-HHDM ACPI Reclaim/NVS and EFI Runtime Services Code/Data descriptors now
  receive WB cache selectors only when their complete UEFI descriptor
  advertises WB capability; other in-range firmware ranges use conservative
  UC selectors. Both active aliases are verified; PMM overlap or unmapped
  ranges fail initialization. Verification covers PTE/PAT selectors, not
  effective cache type after MTRR combination. Runtime Services remain unused.
- `cargo fmt --all -- --check`, `make test` (58 host tests), and `make image`
  passed. QEMU/OVMF Q35 256 MiB APIC/NX and
  `-cpu qemu64,-apic,-nx` PIC/no-NX each verified 6 ACPI WB selectors, 0 ACPI
  UC fallbacks, 5 Runtime Services WB selectors, 0 runtime UC fallbacks, 3 PCI
  BARs UC, and framebuffer UC fallback, then reached idle. OVMF did not
  exercise either firmware UC fallback or WC; effective MTRR-combined cache
  types were not read back. Both QEMU runs were stopped after idle by the
  15-second timeout (exit status 124).
- Other reserved/device types remain unclassified; memory type alone is not
  treated as evidence for cache policy.

## Unreleased - typed MMIO cache policy

- Added UEFI cacheability-capability constants and a range classifier that
  requires complete, gap-free coverage by non-overlapping descriptors of the
  expected type.
- Configured PAT index 4 as WC while preserving WB index 0 and UC index 3.
  Framebuffer pages use WC only when the entire page-rounded
  `EfiMemoryMappedIO` range advertises WC and PAT is available; otherwise they
  remain UC. Prefetchable PCI BARs use the same gate; BARs are first mapped UC,
  and framebuffer WC is suppressed when it overlaps a non-prefetchable BAR.
  Cache changes verify aliases, flush global/non-global TLB translations, and
  reject unsupported PCID.
- `cargo fmt --all -- --check`, `make test` (57 host tests), `make build`, and
  `make image` passed. QEMU/OVMF Q35 256 MiB APIC/NX and
  `-cpu qemu64,-apic,-nx` PIC/no-NX boots both reported 3 BARs UC and 0 WC,
  verified framebuffer UC fallback, and reached idle. The OVMF map did not
  select WC, so hardware WC activation is not claimed as runtime-tested.

## Unreleased - identity-map transition

- Converted runtime page-table frame access, ACPI table reads, and LAPIC/IOAPIC
  register access to the HHDM. UC cache attributes are established before
  switching APIC registers to their HHDM aliases.
- After consuming UBP/ACPI and switching to the guarded PMM-backed higher-half
  stack, the kernel clears PML4 entry 0 and flushes global and non-global TLB
  entries. It refuses to mutate the map if CR4.PCIDE is enabled.
- The transition probe verifies the PML4 entry is absent, a PMM frame faults
  through its identity address with the expected non-present #PF, and its HHDM
  alias retains the test value. A post-transition VMM map/write/read/unmap
  cycle also verifies page-table frame access and cleanup through the HHDM.
- `cargo fmt --all -- --check`, `make test` (52 host tests), `make build`, and
  `make image` passed. QEMU/OVMF Q35 APIC/NX and
  `-cpu qemu64,-apic,-nx` PIC/no-NX both reached idle. QMP-injected `a`+Enter
  was submitted by the TTY after transition in both configurations; the APIC
  run delivered 100 periodic timer ticks afterward.
- This is a single-core boot transition; PCID-enabled boot, SMP, physical
  hardware, and complete cache typing for all reserved/device memory remain
  unsupported or unverified.

## Unreleased - guarded kernel and TSS stacks

- Added a fixed 64-KiB PMM-backed bootstrap execution stack and six 16-KiB
  PMM-backed stacks for TSS RSP0/IST1-5. Every stack has a reserved 4-KiB
  guard, writable/NX mappings where supported, allocation rollback, a
  guard-fault probe, and a mapped-stack access probe.
- Added an x86-64 assembly stack switch and moved the non-returning idle loop
  onto the new stack. After installing guarded TSS pointers, a second #PF guard
  probe verifies the active page-fault IST stack.
- `cargo fmt --all -- --check`, `make test` (52 host tests), `make build`, and
  `make image` passed. QEMU/OVMF APIC/NX and PIC/no-NX boots verified TSS stack
  installation, the active #PF IST guard, and the post-switch marker.
  QMP-injected `a`+Enter was handled through PS/2 IRQs in both modes, and the
  TTY submitted the line.
- The inherited UEFI stack, static TSS fallback storage, and broad identity
  map remained at this stack milestone. This did not provide a general
  task-stack allocator; the subsequent transition is recorded above.

## Unreleased - PCI BAR UC cache policy

- Added the `udin-pci` `no_std` crate to decode PCI memory BAR apertures, with
  host tests for 32-bit, 64-bit, below-1-MiB, unimplemented, and invalid
  encodings.
- Added PCI segment-0 enumeration through configuration mechanism 1, following
  secondary buses from PCI-to-PCI bridges. BAR sizing temporarily disables
  device I/O/memory decoding, restores the BARs and command word, and verifies
  the restoration before applying page-table changes.
- Assigned in-HHDM memory BAR ranges are page-rounded and mapped UC through
  identity and HHDM aliases. Unsupported/out-of-range resources are skipped;
  mapping failures are reported and stop boot. No device driver is added.
- `cargo fmt --all -- --check`, `make test` (52 host tests), and `make image`
  passed. QEMU/OVMF Q35 APIC/NX and PIC/no-NX boots each reported 5 functions,
  3 memory BARs mapped UC, and 0 skipped, then reached idle.

## Unreleased - framebuffer console, canonical TTY, and ANSI subset

- Added the `udin-terminal` `no_std` fixed-capacity text buffer with configurable
  visible dimensions, wrapping, scrolling, newline, carriage return, tab, and
  backspace behavior. Host tests cover editing, scrolling, and resize bounds.
- Added a full printable ASCII 5x7 glyph set, framebuffer console header,
  cursor, keyboard text echo, line wrapping, and visible-row scrolling on the
  mapped UC framebuffer. Oversized or unavailable modes leave serial
  diagnostics available and do not claim a working console.
- Connected translated keyboard text to the console in the idle loop; IRQ
  handlers remain limited to buffering scancodes.
- Added fixed-capacity scrollback for up to 256 total terminal lines, including
  ring-buffer eviction of the oldest lines. PageUp/PageDown move the view by
  half a screen, the header identifies history mode, and new output returns to
  the live view. Host tests cover navigation, cursor visibility, ring wrap,
  and live-view recovery.
- Added canonical line discipline with a 128-byte edit buffer, backspace,
  Tab-as-space, one-time overflow reporting, and an eight-line submission
  queue. Enter submits and echoes a fresh prompt. The kernel reports submitted
  lines on serial; it does not execute commands.
- Added ANSI SGR 8/bright foreground/background colors, bold/reset, CSI erase
  line/screen, and ESC reset handling. Unsupported and malformed sequences do
  not leak escape bytes into displayed text. Cursor positioning and extended
  colors are explicitly unsupported.
- `cargo fmt --all -- --check`, `make test` (46 host tests), and `make image`
  passed. QEMU/OVMF APIC/NX and PIC/no-NX verified TTY editing, Tab, submit,
  PageUp/PageDown, and ANSI-colored banner pixels (936 exact green pixels per
  screendump). Shell execution remains future work.

## Unreleased - PS/2 keyboard decoding

- Added the `udin-input` `no_std` crate with a Set 1 decoder, make/break and
  repeat events, E0 navigation/right-side modifiers, Pause-sequence handling,
  Shift/Caps Lock letter casing, US punctuation, and Num Lock keypad text.
- Enabled and verified the 8042 translation bit so the controller's Set 1
  output matches the decoder contract.
- Replaced serial logging from the keyboard ISR with a bounded SPSC scancode
  queue. The idle loop decodes events, reports them on serial, and explicitly
  reports overflow while resetting decoder state.
- Added host coverage for decoder behavior and queue FIFO, wraparound, and
  overflow. `make test` passes 31 host tests; `cargo fmt --all -- --check`,
  `make build`, and `make image` pass.
- QEMU/OVMF APIC and legacy PIC fallback boots both translated injected letter,
  Shift, Caps Lock, and arrow key events correctly. Keyboard text remains
  serial-only; console, TTY, and shell integration are not implemented.

## Unreleased - GOP framebuffer splash

- Added UEFI GOP discovery for the active RGB-reserved, BGR-reserved, and
  validated bitmask modes without changing firmware display mode.
- Corrected the GOP protocol GUID so firmware discovery succeeds.
- Extended UBP v1 framebuffer validation and present/unsupported flags without
  changing the 48-byte `FramebufferInfo` or 192-byte boot-info ABI.
- Added checked, page-rounded UC mapping for supported GOP framebuffer ranges
  through identity and HHDM aliases. Invalid ranges and overlap with
  PMM-managed RAM fail initialization; unsupported/unavailable GOP remains a
  bootable no-framebuffer state.
- Added serial diagnostics for mapped mode metadata and unavailable/unsupported
  status; unsupported/unavailable GOP remains a bootable no-framebuffer state.
- Added tested UBP helpers for RGB pixel packing and stride-aware pixel offsets.
- Added a static graphical/text startup splash with clipped rectangle fills and
  a compact uppercase/digit bitmap glyph set. It is not a terminal or console.
- `cargo fmt --all -- --check`, `make test` (25 host tests), `make build`, and
  `make image` passed. Headless QEMU/OVMF APIC/NX and PIC/no-NX boots reached
  idle and rendered the 1280x800 BGR splash. A QEMU screendump verified the
  accent, background, title, and subtitle pixels; UC aliases were verified on
  both boot paths.

## 2026-12-08 - Higher-half kernel and memory ownership policy

- Linked the kernel at `0xffffffff80000000` with low physical load addresses
  and separate RX, R, and RW ELF `PT_LOAD` segments.
- Hardened UdinBoot ELF checks for segment bounds, canonical virtual ranges,
  segment overlap, executable entry membership, and W^X; the boot page tables
  now map high kernel segments and apply matching permissions to their
  physical identity aliases.
- Deferred EFER.NXE activation until after `ExitBootServices`; NX leaf flags
  are emitted only on CPUs that advertise NX support.
- Added PMM accounting and safe reclamation of non-runtime UEFI Boot Services
  memory. Loader, ACPI reclaim/NVS, runtime, MMIO, reserved types, physical
  frame zero, and memory above the 512 GiB map limit remain unavailable.
- Reject overlapping UEFI memory descriptors before PMM initialization.
- Made VMM map collisions fail before page-table mutation and added rollback
  of partially allocated page-table frames on OOM.
- Added boot probes for higher-half `.text`/`.rodata` write protection,
  writable `.data`, `.data` NX when supported, mapping collision behavior, and
  partial allocation rollback.
- Verified `make test`, `make build`, and `make image`; QEMU/OVMF APIC and PIC
  boots reached the idle loop, including a PIC run without NX support.
- Added a fixed-capacity VMM guard-page registry. Reservations require
  canonical unmapped pages; mapping attempts are blocked before PMM/page-table
  mutation, and QEMU verifies the expected non-present write fault.
- Added host coverage for guard address validation, duplicate/release behavior,
  and registry capacity.
- Verified the mapped-page rejection, guard fault, and normal teardown in QEMU
  with APIC/NX enabled and with the PIC fallback on a CPU without NX.
- Established a known PAT UC index while preserving WB index 0. UEFI MMIO
  descriptors and MADT APIC/IOAPIC pages are mapped UC through both identity
  and HHDM aliases; partial huge-page ranges split only at necessary boundaries,
  and cache lines/TLBs are flushed around the cache-type transition.
- MMIO remapping rejects physical ranges that overlap PMM-managed RAM, with
  host coverage for intersecting, adjacent, and empty ranges.
- Verified APIC/IOAPIC UC aliases and interrupt operation in QEMU/OVMF, plus
  PIC fallback on a CPU without NX. This initial update did not yet include
  PCI BAR cache policy.

## 2026-12-07 - Fixed-address ELF and exception handoff

- Corrected kernel PT_LOAD placement to use UEFI `AllocateAddress` for the
  statically linked `ET_EXEC` image, including range/page checks and returned
  address validation.
- Prepared the boot GDT before `ExitBootServices` but deferred loading it until
  afterward; disabled interrupts before GDT/CR3 handoff to prevent firmware IRQs
  from being delivered through a stale IDT.
- Installed gates for CPU exception vectors 0-31 and aligned the assembly-to-Rust
  call stack.
- Loaded a kernel GDT with a 64-bit TSS and dedicated IST stacks for #DF, NMI,
  #MC, #GP, and #PF.
- Verified controlled OVMF `INT3` dispatch prints vector 3, error code 0, and
  `CR2`, and halts without triple fault. Removed the test instruction from normal
  startup.
- Verified controlled hardware #GP and #PF delivery through IST. #GP reported
  vector 13/error `0x38`; #PF reported vector 14/error 0 and
  `CR2=0x0000008000000000`.
- Verified a delivery fault escalates to #DF on its IST stack without a
  triple fault. Software deliveries to vectors 2 and 18 exercised the NMI and
  machine-check IST gates; they do not prove hardware NMI/MCE signaling.
- Added saved `RIP`/GPR/frame-stack diagnostics; confirmed #PF and #GP frame
  addresses lie inside their dedicated IST stacks. #DF's frame was likewise
  verified on its dedicated stack.
- Remapped the legacy dual 8259 PIC to vectors `0x20`/`0x28`, masked all IRQs
  during setup, and initially unmasked only PIT IRQ0 after installing its IDT
  stub.
- Configured PIT channel 0 near 100 Hz, added PIC EOI/spurious IRQ7/15 handling,
  and added a GPR-preserving IRQ stub that returns via `iretq`.
- Verified recurring IRQ0 delivery and return under OVMF; QEMU traced 541
  kernel-mode IRQ0 entries without triple fault. The first timer event is
  reported over COM1.
- Added PS/2 controller initialization and IRQ1 handling. IRQ1 remains masked
  while the controller is configured; failure is reported and leaves it masked.
  The handler drains the output byte before sending PIC EOI.
- Verified OVMF/QEMU monitor `sendkey a` produced make (`0x1e`) and break
  (`0x9e`) scancodes over COM1, with no stale setup ACK, exception, or unhandled
  IRQ. Existing timer IRQ delivery continued during the same boot.
- Added checksum- and bounds-validated ACPI RSDP/root/MADT parsing, xAPIC
  enablement, IOAPIC redirection setup, MADT local-APIC NMI routing, and
  local-APIC EOI handling. Only PIT IRQ0, PS/2 IRQ1/IRQ12, COM1 IRQ4, and RTC
  IRQ8 are routed; all other IOAPIC inputs and the legacy PIC are masked in
  APIC mode.
  Unsupported APIC configurations are reported and retain the legacy PIC/PIT
  fallback.
- Verified QEMU/OVMF APIC delivery with repeated timer interrupts and injected
  PS/2 make/break bytes; `info irq` reported 362 timer and 13 keyboard GSI
  deliveries. Verified `-cpu qemu64,-apic` selects the PIC fallback and keeps
  both timer and keyboard paths operational.
- Added PIT-calibrated periodic local APIC timer delivery near 100 Hz; the
  original PIT IRQ0 remains active as the calibration reference.
- Verified the local APIC timer reached 100 periodic interrupts in QEMU while
  IOAPIC IRQ0 and PS/2 IRQ1 remained operational.
- Added COM1 receive IRQ4 on APIC vector 67 and PIC fallback. The handler drains
  UART data into a bounded SPSC buffer; the idle loop reports bytes and dropped
  or line-error counts.
- Verified QEMU COM1 socket input `0x5a` was received and reported through IRQ4
  in both APIC/IOAPIC and PIC fallback boots.
- Added RTC periodic IRQ8 at 2 Hz, routed through APIC vector 68 or PIC vector
  40. Alarm/update interrupts stay disabled, and the handler reads RTC status
  register C before sending EOI.
- Verified four RTC IRQ8 events in both APIC/IOAPIC and PIC fallback QEMU boots;
  each also completed the existing timer check without an exception or
  unhandled interrupt.
- Added PS/2 mouse IRQ12 support. The auxiliary device is reset and data
  reporting is enabled before routing, while IRQ12 stays disabled until the
  APIC or PIC path and handler are ready. Mouse bytes use a bounded SPSC ring
  and are synchronized into three-byte packets outside the ISR.
- Verified QEMU monitor mouse movement and button events through IRQ12 in both
  APIC vector 69 and PIC vector 44 paths; keyboard make/break remained
  operational.
- Verified QEMU monitor `nmi` and controlled `mce` injection reached vectors 2
  and 18, respectively, using the dedicated NMI and machine-check IST stacks.
  These emulator injections do not replace physical-hardware validation.
- Re-verified normal OVMF boot-to-serial.

## 2026-12-07 - UEFI memory map and initial PMM

- UdinBoot now transfers the final UEFI memory map as normalized UBP v1 entries
  and recomputes the handoff checksum after `ExitBootServices`.
- Added a 64 KiB map capacity limit with explicit UBP validation and documented
  rejection when the firmware map exceeds it.
- Added the no_std `udin-memory` crate and initialized its single-core physical
  frame allocator from conventional UEFI regions. The allocator sorts and
  coalesces regions, excludes frame zero and addresses beyond the current
  512 GiB identity map, detects overlap/double-free, and has fixed metadata
  capacities.
- Added host unit tests for UBP map validation and PMM allocation/free paths;
  verified boot and frame availability under QEMU APIC and PIC routing.
- Added an initial active-address-space VMM for 4 KiB mappings, PMM-backed
  page-table allocation/reclamation, ownership tracking for intermediate page
  tables, and TLB invalidation. CR0.WP is enabled; EFER.NXE is enabled when
  CPUID reports support. QEMU APIC and PIC boots verified the 4 KiB
  map/access/unmap smoke check. At that stage, existing boot identity mappings
  remained broadly RWX.
- Added and QEMU-verified a 512 GiB HHDM at `0xffff800000000000` using 1 GiB
  writable mappings and NX when supported. The current direct map is broad and
  does not yet apply region-specific MMIO/cache permissions.
- Added on-demand splitting of 1 GiB and 2 MiB mappings down to 4 KiB leaves,
  preserving page attributes. QEMU APIC and PIC boots exercised both split
  levels by changing and restoring one HHDM page's permissions.
- Added narrowly armed #PF recovery for boot-time permission probes. QEMU
  verified supervisor write protection through CR0.WP and instruction-fetch
  denial through NXE; `qemu64,-nx` verified the unsupported-NX fallback while
  retaining the write-protection test. Unrelated exceptions remain fatal.

## Remaining

- Physical-hardware NMI and machine-check validation.
- Additional device IRQ handlers; x2APIC and SMP support.
- General exception recovery/IRET policy (only exact-match boot #PF probes
  currently resume).
- PCI ECAM/other segments, expansion-ROM BARs, broader typed-region cache
  policy, guard-page integration with a future stack allocator, huge-page
  coalescing, and heap allocation.
- ACPI reclaim and UEFI runtime memory remain intentionally excluded from PMM.

`make test` runs host unit tests for UBP map validation and PMM frame
allocation; QEMU remains the integration verification path.
