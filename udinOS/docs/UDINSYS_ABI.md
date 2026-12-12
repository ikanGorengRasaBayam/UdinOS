# UdinSys ABI v1

UdinSys v1 is the initial x86-64 user-to-kernel syscall contract. It is an
internal kernel ABI; the initial ELF64 loader and runtime are intentionally
limited, with no compatibility promise for future major versions.

## Calling convention

User code places the syscall number in `RAX` and up to six arguments in
`RDI, RSI, RDX, R10, R8, R9`. The result is returned in `RAX`. A negative
result is `-errno`; positive errno constants are listed below.

`SYSCALL` hardware overwrites `RCX` with the return RIP and `R11` with user
RFLAGS. UdinSys therefore defines `RAX`, `RCX`, and `R11` as clobbered; the
entry stub preserves the other general-purpose registers. `IA32_FMASK` clears
IF, DF, TF, and AC while in the kernel. Pure syscall returns use validated
`SYSRETQ`; initial entry and interrupt/preemption returns continue to use
`IRETQ` because those contexts have a full interrupt frame.
Interrupt and exception stubs also execute `CLD` before calling Rust handlers;
`IRETQ` restores the interrupted flags, including a user-set direction flag.
`IA32_STAR` is configured with the matching `SYSRETQ` selector layout.

`SYSCALL` does not change `RSP`. The entry stub first executes `SWAPGS`, saves
the user stack pointer in the active CPU `CpuLocal`, and loads the kernel stack top
that is also installed in `TSS.RSP0`. Each scheduler switch updates both stack
references. User-origin IRQs and exceptions conditionally execute `SWAPGS`
before accessing per-CPU state.

## Selectors and MSRs

The GDT selectors are:

| Purpose | Selector |
| --- | ---: |
| Kernel code | `0x08` |
| Kernel data | `0x10` |
| User data | `0x18` |
| User code | `0x20` |

`IA32_STAR[47:32]` is `0x08` for syscall entry. `IA32_STAR[63:48]` is `0x10`;
`SYSRETQ` consequently selects user code `0x23` and user data `0x1b`.
`IRETQ` user frames use the same user selectors with RPL 3. The BSP enables
`IA32_EFER.SCE`, points `IA32_LSTAR` at the syscall entry stub, and sets
`IA32_FMASK` to clear IF/DF/TF/AC. APs remain parked and do not enter user mode.
Interrupt and exception entry clears DF for the Rust ABI and relies on the
hardware return frame to restore the prior user flags.

## Syscall numbers

| Number | Name | Arguments | Result |
| ---: | --- | --- | --- |
| 0 | `SYS_EXIT` | `status: i32` in `RDI` | Does not return; terminates the current thread. |
| 1 | `SYS_WRITE` | `fd`, user buffer, byte length | Bytes written, or negative errno. Supports console, pipes, devices, and writable VFS descriptions; one call is limited to 4096 bytes. |
| 2 | `SYS_YIELD` | — | `0` after the thread is scheduled again. |
| 3 | `SYS_SLEEP_MS` | milliseconds in `RDI` | `0` after the deadline wakes the thread; PIT resolution is about 10 ms. |
| 4 | `SYS_GETPID` | — | Generation/slot process ID encoded as `u64`. |
| 5 | `SYS_MMAP` | `hint, length, prot, flags` | Page-aligned mapping address, or negative errno. |
| 6 | `SYS_MUNMAP` | `address, length` | `0`, or negative errno. |
| 7 | `SYS_PIPE` | pointer to two `u64` descriptors | `0`, or negative errno. |
| 8 | `SYS_READ` | `fd`, buffer, byte length | Bytes read, `0` for EOF, or negative errno. |
| 9 | `SYS_CLOSE` | `fd` | `0`, or negative errno. |
| 10 | `SYS_WAITPID` | `pid`, pointer to 32-bit status | Reaped PID, or negative errno. |
| 11 | `SYS_OPEN` | path pointer, path length, flags, mode | New descriptor, or negative errno. |
| 12 | `SYS_LSEEK` | `fd`, signed offset, whence | New 64-bit offset, or negative errno. |
| 13 | `SYS_MKDIR` | path pointer, path length | `0`, or negative errno. |
| 14 | `SYS_UNLINK` | path pointer, path length | `0`, or negative errno. |
| 15 | `SYS_STAT` | path pointer, path length, `UdinStat*` | `0`, or negative errno. |
| 16 | `SYS_SPAWN` | path pointer, path length, `argv` pointer-array, `argc`, `envp` pointer-array, `envc` | Generation-checked child process handle, or negative errno. |
| 17 | `SYS_GETPPID` | — | Parent process handle. |
| 18 | `SYS_RMDIR` | path pointer, path length | `0`, or negative errno; removes an empty directory. |
| 19 | `SYS_READDIR` | directory fd, output buffer, byte length | Bytes written as complete 68-byte records, `0` at end, or negative errno. |
| 20 | `SYS_UPTIME_MS` | — | Monotonic uptime in milliseconds. |
| 21 | `SYS_SPAWN_STDIO` | pointer to `SpawnStdioOptions` | Spawn a VFS ELF with explicitly selected standard descriptors, or negative errno. |

`SYS_STAT` writes a 24-byte little-endian `UdinStat`:
`inode:u64, size:u64, mode:u32, file_type:u32` (`1` regular, `2` directory,
`3` character device). `SYS_LSEEK` uses `SEEK_SET=0`, `SEEK_CUR=1`, and
`SEEK_END=2`; negative resulting positions and unsupported whence values are
rejected.

`SYS_OPEN` uses the documented `O_*` values and ignores `mode` until
permissions are implemented. `SYS_MKDIR` creates a directory and `SYS_UNLINK`
removes a regular file. Paths are absolute UTF-8 byte sequences; invalid path
shape returns `-EINVAL`, inaccessible user pointers return `-EFAULT`, and a
missing path returns `-ENOENT`.

`SpawnStdioOptions` is a 72-byte `repr(C)` structure containing six `u64`
fields (`path_ptr`, `path_len`, `argv_ptr`, `argc`, `envp_ptr`, `envc`) followed
by `stdio_fds: [i64; 3]`. For each child standard descriptor, `-1` selects and
duplicates the matching parent standard descriptor; a nonnegative value
selects that parent descriptor. Values below `-1` are rejected. The kernel
validates the options structure and each nested path/vector/string pointer
before access, then duplicates selected resources with rollback on failure.
Duplicated VFS descriptors share one reference-counted open-file description
and offset; pipe endpoint reference counts are also incremented. Each child
receives only its three selected standard descriptors, and process exit closes
the child references.

Defined errors include `EINVAL=22`, `EFAULT=14`, `ENOMEM=12`, `ENOSYS=38`,
`EBADF=9`, `EPIPE=32`, `ENFILE=23`, `ENOENT=2`, `EEXIST=17`, `EISDIR=21`,
`ENOTDIR=20`, `ENOSPC=28`, `EROFS=30`, `EACCES=13`, `EBUSY=16`, and
`EAGAIN=11`, and `ECHILD=10`; syscall results carry their negatives. Unknown
numbers return `-ENOSYS`.
`SYS_WRITE` rejects unsupported descriptors or lengths over 4096 with
`-EINVAL`. User-buffer validation requires a canonical lower-half range and
present `USER` mappings at every page-table level; writable copies additionally
require `PTE_WRITABLE` at the leaf. Null pointers, arithmetic overflow, and
higher-half addresses are rejected before any dereference. Data is copied
through the kernel HHDM alias before output. A zero-length range performs no
memory read.

## SYSRET and syscall return

Pure syscall returns use `SYSRETQ`; the entry stub validates `RCX` as a
non-null canonical lower-half address before restoring `R11` and the saved
user RSP. An invalid return address terminates the process with `-EFAULT`.
`IRETQ` remains the required path for initial user entry and for returns
interrupted by exception/preemption because those contexts are not pure
`SYSCALL` return frames.

## Dynamic memory and descriptors

`SYS_MMAP` accepts anonymous private mappings only. Length and hint are
page-aligned, the range is overflow-safe and below `USER_SPACE_END`, and
`PROT_WRITE | PROT_EXEC` is rejected. A VMA is recorded before pages are
mapped; failure rolls back every page and the VMA. `SYS_MUNMAP` requires an
exact mapped VMA, unmaps every page, frees PMM frames and empty tables, and
invalidates local translations.

Each process owns 16 descriptors. `0` is canonical console input, `1`/`2` are
serial/console output, and pipe or VFS endpoints occupy the first free slots.
Pipe descriptors use the bounded 4096-byte ring: `SYS_READ` blocks while empty
and writers remain, and `SYS_WRITE` blocks while full and readers remain.
Closing the final writer returns EOF; closing the final reader makes writes
return `-EPIPE`.
`SYS_WAITPID` validates a writable 32-bit status pointer and uses the existing
generation-safe process join/reap path. A specific handle can be joined using
the current kernel policy (a generation-valid non-self process handle; parent
ownership is not enforced); `pid = u64::MAX` reaps any unclaimed exited child
belonging to the caller, returning `-EAGAIN` if children exist but none is
available yet and `-ECHILD` when none remain. Process IDs are generation/slot
handles, not Unix PIDs.

`SYS_SPAWN` validates the path, argument/environment vector pointers, and each
string before copying them into a new user stack. It accepts at most 32
arguments and 32 environment entries, with each string at most 256 bytes.
It preserves legacy matching inheritance of descriptors 0/1/2.
`SYS_SPAWN_STDIO` provides explicit descriptor selection for redirection and
pipelines. `SYS_GETPPID` returns the parent handle. On parent exit, live
children are reparented to the live init process (or to the kernel process if
init is exiting).

`SYS_READDIR` requires a directory descriptor and emits fixed 68-byte
little-endian records: name length at byte 0, file type at byte 1 (`1`
regular, `2` directory, `3` character device), size at bytes 2..10, and up to
58 name bytes beginning at byte 10; unused bytes are zero. The open directory
description tracks its own entry offset. `SYS_RMDIR` removes only empty
directories. `SYS_UPTIME_MS` reads the monotonic PIT-backed clock.

`SYS_READ` on fd 0 and `/dev/tty` or `/dev/console` waits on the canonical TTY
queue while no complete line is available; it does not spin. Enter makes the
line readable, and explicit EOF returns zero.

VFS open descriptions carry generation-checked IDs, mount references, access
flags, and an independent 64-bit file offset. `O_RDONLY=0`, `O_WRONLY=1`,
`O_RDWR=2`, `O_CREAT=0x40`, `O_TRUNC=0x200`, and `O_APPEND=0x400`.
`SYS_CLOSE` synchronizes and releases VFS descriptions and closes pipe ends.
Process reaping closes every remaining descriptor. Path arguments are explicit
length byte sequences (1..=256), need not be NUL-terminated, and must be valid
UTF-8; user pages are validated before the kernel copies them.

## Ring-3 fault isolation

Exceptions whose saved `CS` has CPL 3 are converted to controlled process
termination instead of a kernel panic. `#PF` exits with `-EFAULT`, `#GP` and
`#UD` with `-EINVAL`, and `#DE` with `-EDOM`; the diagnostic records vector,
error code, CR2, and RIP. The scheduler marks the current thread terminated,
switches to another thread, and reaps its kernel stack, process, address space,
and PMM frames. Ring-0 exceptions retain the fatal path.

## ELF64 user loader

Milestone 7.2 accepts little-endian ELF64 `ET_EXEC` x86-64 images with a
bounded program-header table and one or more `PT_LOAD` segments. It rejects
unsupported headers, segment/file overflow, `p_filesz > p_memsz`, invalid
alignment or flags, kernel-range addresses, overlapping segments, `W+X`
segments, and an entry outside executable load memory. The loader maps pages
with `R`, `RX`, or `RW+NX`, copies file bytes, zeros `.bss`, and creates a
three-page RW+NX stack with the lowest page left unmapped. Initial `RSP` is
16-byte aligned. A failure during mapping or initialization destroys every
allocated page/table/root through the same address-space teardown used by
normal process exit.

## User address-space and lifecycle boundary

A user process receives a private PML4. The kernel higher-half entries
`256..511` are copied as supervisor-only mappings, while the lower half starts
empty and is populated only with process-owned user pages. Mapping metadata
tracks user leaf frames; empty VMM-owned page-table frames are reclaimed during
unmap, then the root frame is freed. The reaper first switches away from the
root and releases scheduler locks before teardown.

The scheduler and VMM user-root mutation path are BSP-only. APs stay parked on
the kernel root, so no remote TLB shootdown is required or claimed by this
milestone. There is no signal delivery or process-wide kill.
NX is applied to executable/data pages and user stacks when the CPU supports
it; on no-NX CPUs, write permission still applies but execution cannot be
prohibited by hardware.

## Verification

Host tests cover syscall-number decoding, negative errno values, lower-half
range edges/overflow, PTE USER/WRITABLE rules, ELF validation, VMA overlap/
W^X, descriptor allocation, pipe backpressure/EOF/EPIPE, and simulated OOM
rollback. The QEMU probe loads valid and negative ELF images, exercises
anonymous `mmap`/`munmap` plus post-unmap fault isolation, communicates
between two user processes through pipe/read/write/waitpid, and exercises VFS
create/write/seek/read/stat, `/dev/zero`, `/dev/null`, `EFAULT`/`ENOENT`, and
cleanup from Ring 3 followed by a filesystem consistency check. Every process
returns process/thread/stack/heap/PMM resources to baseline on APIC/NX
1-vCPU, APIC `-smp 4`, APIC `-smp 8`, PIC/no-NX, and KVM `-smp 4`.
