// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Udin OS Contributors

use core::arch::global_asm;
use core::sync::atomic::{AtomicU16, Ordering};
use udin_udinsys::{
    error, Descriptor, DescriptorError, PipeError, PipeState, SyscallNumber, EBADF, EFAULT, EINVAL,
    ENFILE, ENOMEM, ENOSYS, EPIPE,
};

const IA32_EFER: u32 = 0xc000_0080;
const IA32_STAR: u32 = 0xc000_0081;
const IA32_LSTAR: u32 = 0xc000_0082;
const IA32_FMASK: u32 = 0xc000_0084;
const EFER_SCE: u64 = 1;
const STAR_VALUE: u64 = (0x10u64 << 48) | (0x08u64 << 32);
const FMASK_VALUE: u64 = (1 << 8) | (1 << 9) | (1 << 10) | (1 << 18);
const USER_WRITE_LIMIT: usize = 4096;
const USER_COPY_CHUNK: usize = 128;
const PIPE_CAPACITY: usize = 16;

global_asm!(
    r#"
.global udinos_syscall_entry
.type udinos_syscall_entry,@function
.text
.align 16
udinos_syscall_entry:
    swapgs
    mov qword ptr gs:[48], rsp
    mov rsp, qword ptr gs:[40]

    push 0x1b
    push qword ptr gs:[48]
    push r11
    push 0x23
    push rcx

    push rdi
    push rsi
    push rdx
    push rbx
    push rbp
    push r8
    push r9
    push r10
    push r12
    push r13
    push r14
    push r15

    sub rsp, 8
    mov r12, rax
    mov rax, qword ptr [rsp + 48]
    mov qword ptr [rsp], rax
    mov r9, r8
    mov r8, r10
    mov rcx, rdx
    mov rdx, rsi
    mov rsi, rdi
    mov rdi, r12
    call udinos_syscall_dispatch
    add rsp, 8

    pop r15
    pop r14
    pop r13
    pop r12
    pop r10
    pop r9
    pop r8
    pop rbp
    pop rbx
    pop rdx
    pop rsi
    pop rdi
    mov rcx, qword ptr [rsp]
    test rcx, rcx
    jz syscall_invalid_return
    push rax
    mov rax, 0x0000800000000000
    cmp rcx, rax
    pop rax
    jae syscall_invalid_return
    mov r11, qword ptr [rsp + 24]
    mov rsp, qword ptr gs:[48]
    swapgs
    sysretq
syscall_invalid_return:
    call udinos_syscall_invalid_return_impl
    ud2

.global udinos_enter_user_mode
.type udinos_enter_user_mode,@function
udinos_enter_user_mode:
    push 0x1b
    push rsi
    push 0x202
    push 0x23
    push rdi
    swapgs
    iretq
"#,
);

unsafe extern "C" {
    fn udinos_syscall_entry();
    fn udinos_enter_user_mode(entry: u64, stack_top: u64) -> !;
}

#[no_mangle]
extern "C" fn udinos_syscall_invalid_return_impl() -> ! {
    crate::scheduler::exit_current_thread_with_code(udin_udinsys::USER_PAGE_FAULT_EXIT_CODE)
}

pub(crate) fn initialize() -> Result<(), &'static str> {
    if crate::arch::logical_cpu_id() != Some(0) {
        return Err("UdinSys syscall MSRs can only be initialized on the BSP");
    }
    let mut efer = read_msr(IA32_EFER);
    efer |= EFER_SCE;
    write_msr(IA32_EFER, efer);
    write_msr(IA32_STAR, STAR_VALUE);
    write_msr(IA32_LSTAR, udinos_syscall_entry as *const () as u64);
    write_msr(IA32_FMASK, FMASK_VALUE);

    if read_msr(IA32_EFER) & EFER_SCE == 0
        || read_msr(IA32_STAR) != STAR_VALUE
        || read_msr(IA32_LSTAR) != udinos_syscall_entry as *const () as u64
        || read_msr(IA32_FMASK) != FMASK_VALUE
    {
        return Err("UdinSys syscall MSR readback mismatch");
    }
    Ok(())
}

pub(crate) unsafe fn enter_user_mode(entry: u64, stack_top: u64) -> ! {
    // SAFETY: The caller supplies mapped user code/stack and runs on a kernel
    // thread whose TSS.RSP0 and per-CPU syscall stack are installed.
    unsafe { udinos_enter_user_mode(entry, stack_top) }
}

#[no_mangle]
extern "C" fn udinos_syscall_dispatch(
    number: u64,
    arg0: u64,
    arg1: u64,
    arg2: u64,
    arg3: u64,
    _arg4: u64,
    _arg5: u64,
) -> u64 {
    let Some(number) = SyscallNumber::from_raw(number) else {
        return error(ENOSYS) as u64;
    };
    match number {
        SyscallNumber::Exit => {
            crate::scheduler::exit_current_thread_with_code(arg0 as i32);
        }
        SyscallNumber::Write => syscall_write(arg0, arg1, arg2),
        SyscallNumber::Yield => {
            crate::scheduler::yield_now();
            0
        }
        SyscallNumber::SleepMs => {
            crate::scheduler::sleep_ms(arg0);
            0
        }
        SyscallNumber::GetPid => crate::scheduler::current_process_id()
            .map_or(error(EFAULT) as u64, |process_id| process_id.as_u64()),
        SyscallNumber::Mmap => syscall_mmap(arg0, arg1, arg2, arg3),
        SyscallNumber::Munmap => syscall_munmap(arg0, arg1),
        SyscallNumber::Pipe => syscall_pipe(arg0),
        SyscallNumber::Read => syscall_read(arg0, arg1, arg2),
        SyscallNumber::Close => syscall_close(arg0),
        SyscallNumber::WaitPid => syscall_waitpid(arg0, arg1),
    }
}

struct PipePool {
    pipes: [Option<PipeState>; PIPE_CAPACITY],
}

impl PipePool {
    const fn new() -> Self {
        Self {
            pipes: [const { None }; PIPE_CAPACITY],
        }
    }

    fn allocate(&mut self) -> Option<u16> {
        let index = self.pipes.iter().position(Option::is_none)?;
        self.pipes[index] = Some(PipeState::new());
        Some(index as u16)
    }

    fn release(&mut self, id: u16) {
        if let Some(pipe) = self.pipes.get_mut(id as usize) {
            *pipe = None;
        }
    }
}

static PIPE_POOL: crate::sync::InterruptSpinLock<PipePool> =
    crate::sync::InterruptSpinLock::new(PipePool::new());
static PIPE_READ_WAIT: [crate::scheduler::WaitQueue; PIPE_CAPACITY] =
    [const { crate::scheduler::WaitQueue::new() }; PIPE_CAPACITY];
static PIPE_WRITE_WAIT: [crate::scheduler::WaitQueue; PIPE_CAPACITY] =
    [const { crate::scheduler::WaitQueue::new() }; PIPE_CAPACITY];
static PIPE_TEST_CREATED_ID: AtomicU16 = AtomicU16::new(u16::MAX);

pub(crate) fn close_process_descriptors(
    descriptors: [Option<Descriptor>; udin_udinsys::MAX_DESCRIPTORS],
) {
    for descriptor in descriptors.into_iter().flatten() {
        close_pipe_descriptor(descriptor);
    }
}

pub(crate) fn add_pipe_reader(pipe_id: u16) -> bool {
    let mut pool = PIPE_POOL.lock();
    let Some(pipe) = pool
        .pipes
        .get_mut(pipe_id as usize)
        .and_then(Option::as_mut)
    else {
        return false;
    };
    pipe.open_reader();
    true
}

pub(crate) fn take_created_pipe_id() -> Option<u16> {
    let id = PIPE_TEST_CREATED_ID.swap(u16::MAX, Ordering::AcqRel);
    (id != u16::MAX).then_some(id)
}

fn syscall_mmap(hint: u64, length: u64, prot: u64, flags: u64) -> u64 {
    let Ok(prot) = u32::try_from(prot) else {
        return error(EINVAL) as u64;
    };
    let Ok(flags) = u32::try_from(flags) else {
        return error(EINVAL) as u64;
    };
    match crate::scheduler::mmap_user(hint, length, prot, flags) {
        Ok(address) => address,
        Err(crate::scheduler::AddressSpaceMutationError::Paging(
            crate::memory::paging::PagingError::OutOfMemory,
        )) => error(ENOMEM) as u64,
        Err(_) => error(EINVAL) as u64,
    }
}

fn syscall_munmap(address: u64, length: u64) -> u64 {
    crate::scheduler::munmap_user(address, length).map_or_else(|_| error(EINVAL) as u64, |_| 0)
}

fn syscall_pipe(user_fds: u64) -> u64 {
    let Some(process_id) = crate::scheduler::current_process_id() else {
        return error(EFAULT) as u64;
    };
    let Some(root) = crate::scheduler::process_address_space_root(process_id) else {
        return error(EFAULT) as u64;
    };
    if crate::memory::paging::validate_user_write(root, user_fds, 16).is_err() {
        return error(EFAULT) as u64;
    }
    let pipe_id = {
        let mut pool = PIPE_POOL.lock();
        match pool.allocate() {
            Some(id) => id,
            None => return error(ENFILE) as u64,
        }
    };
    PIPE_TEST_CREATED_ID.store(pipe_id, Ordering::Release);
    let descriptors = [
        Descriptor::PipeReader(pipe_id),
        Descriptor::PipeWriter(pipe_id),
    ];
    let fds = match crate::scheduler::allocate_current_descriptors(descriptors[0], descriptors[1]) {
        Ok(fds) => fds,
        Err(DescriptorError::Capacity) => {
            PIPE_POOL.lock().release(pipe_id);
            return error(ENFILE) as u64;
        }
        Err(_) => {
            PIPE_POOL.lock().release(pipe_id);
            return error(EFAULT) as u64;
        }
    };
    let bytes = fds.map(|fd| fd.to_le_bytes());
    // SAFETY: The output range was validated against the current process root.
    if unsafe {
        crate::memory::paging::copy_to_user(
            root,
            bytes.as_ptr().cast(),
            user_fds,
            core::mem::size_of::<[u64; 2]>(),
        )
    }
    .is_err()
    {
        for fd in fds {
            if let Ok(descriptor) = crate::scheduler::close_current_descriptor(fd) {
                close_pipe_descriptor(descriptor);
            }
        }
        return error(EFAULT) as u64;
    }
    0
}

fn syscall_read(descriptor: u64, user_buffer: u64, length: u64) -> u64 {
    let Ok(length) = usize::try_from(length) else {
        return error(EINVAL) as u64;
    };
    if length > USER_WRITE_LIMIT {
        return error(EINVAL) as u64;
    }
    let descriptor = match crate::scheduler::current_descriptor(descriptor) {
        Ok(descriptor) => descriptor,
        Err(_) => return error(EBADF) as u64,
    };
    match descriptor {
        Descriptor::Null => 0,
        Descriptor::Stdout | Descriptor::Stderr => error(EBADF) as u64,
        Descriptor::PipeReader(pipe_id) => pipe_read(pipe_id, user_buffer, length),
        Descriptor::PipeWriter(_) => error(EBADF) as u64,
    }
}

fn syscall_write(descriptor: u64, user_buffer: u64, length: u64) -> u64 {
    let Ok(length) = usize::try_from(length) else {
        return error(EINVAL) as u64;
    };
    if length > USER_WRITE_LIMIT {
        return error(EINVAL) as u64;
    }
    let descriptor = match crate::scheduler::current_descriptor(descriptor) {
        Ok(descriptor) => descriptor,
        Err(_) => return error(EBADF) as u64,
    };
    match descriptor {
        Descriptor::Null => error(EBADF) as u64,
        Descriptor::Stdout | Descriptor::Stderr => serial_write(user_buffer, length),
        Descriptor::PipeWriter(pipe_id) => pipe_write(pipe_id, user_buffer, length),
        Descriptor::PipeReader(_) => error(EBADF) as u64,
    }
}

fn serial_write(user_buffer: u64, length: usize) -> u64 {
    let Some(process_id) = crate::scheduler::current_process_id() else {
        return error(EFAULT) as u64;
    };
    let Some(root) = crate::scheduler::process_address_space_root(process_id) else {
        return error(EFAULT) as u64;
    };
    if crate::memory::paging::validate_user_read(root, user_buffer, length as u64).is_err() {
        return error(EFAULT) as u64;
    }
    let mut buffer = [0u8; USER_COPY_CHUNK];
    let mut copied = 0usize;
    while copied < length {
        let chunk = (length - copied).min(buffer.len());
        if unsafe {
            crate::memory::paging::copy_from_user(
                root,
                user_buffer + copied as u64,
                buffer.as_mut_ptr(),
                chunk,
            )
        }
        .is_err()
        {
            return error(EFAULT) as u64;
        }
        crate::serial::write_bytes(&buffer[..chunk]);
        copied += chunk;
    }
    length as u64
}

fn syscall_close(descriptor: u64) -> u64 {
    match crate::scheduler::close_current_descriptor(descriptor) {
        Ok(descriptor) => {
            close_pipe_descriptor(descriptor);
            0
        }
        Err(_) => error(EBADF) as u64,
    }
}

fn syscall_waitpid(pid: u64, status_pointer: u64) -> u64 {
    let Some(process_id) = crate::scheduler::current_process_id() else {
        return error(EFAULT) as u64;
    };
    let Some(root) = crate::scheduler::process_address_space_root(process_id) else {
        return error(EFAULT) as u64;
    };
    if crate::memory::paging::validate_user_write(root, status_pointer, 4).is_err() {
        return error(EFAULT) as u64;
    }
    let child = udin_scheduler::ProcessId::from_u64(pid);
    let exit_code = match crate::scheduler::join_process(child) {
        Ok(exit_code) => exit_code,
        Err(_) => return error(EINVAL) as u64,
    };
    let bytes = (exit_code as u32).to_le_bytes();
    // SAFETY: The status range was validated before join and is writable.
    if unsafe {
        crate::memory::paging::copy_to_user(root, bytes.as_ptr(), status_pointer, bytes.len())
    }
    .is_err()
    {
        return error(EFAULT) as u64;
    }
    pid
}

fn pipe_read(pipe_id: u16, user_buffer: u64, length: usize) -> u64 {
    if length == 0 {
        return 0;
    }
    let Some(process_id) = crate::scheduler::current_process_id() else {
        return error(EFAULT) as u64;
    };
    let Some(root) = crate::scheduler::process_address_space_root(process_id) else {
        return error(EFAULT) as u64;
    };
    if crate::memory::paging::validate_user_write(root, user_buffer, length as u64).is_err() {
        return error(EFAULT) as u64;
    }
    let mut buffer = [0u8; USER_WRITE_LIMIT];
    loop {
        let result = {
            let mut pool = PIPE_POOL.lock();
            let Some(pipe) = pool
                .pipes
                .get_mut(pipe_id as usize)
                .and_then(Option::as_mut)
            else {
                return error(EBADF) as u64;
            };
            pipe.read(&mut buffer[..length])
        };
        match result {
            Ok(0) => return 0,
            Ok(count) => {
                if unsafe {
                    crate::memory::paging::copy_to_user(root, buffer.as_ptr(), user_buffer, count)
                }
                .is_err()
                {
                    return error(EFAULT) as u64;
                }
                PIPE_WRITE_WAIT[pipe_id as usize].wake_one();
                return count as u64;
            }
            Err(PipeError::WouldBlock) => PIPE_READ_WAIT[pipe_id as usize].wait(),
            Err(PipeError::EndOfFile) => return 0,
            Err(PipeError::BrokenPipe) => return error(EPIPE) as u64,
        }
    }
}

fn pipe_write(pipe_id: u16, user_buffer: u64, length: usize) -> u64 {
    if length == 0 {
        return 0;
    }
    let Some(process_id) = crate::scheduler::current_process_id() else {
        return error(EFAULT) as u64;
    };
    let Some(root) = crate::scheduler::process_address_space_root(process_id) else {
        return error(EFAULT) as u64;
    };
    if crate::memory::paging::validate_user_read(root, user_buffer, length as u64).is_err() {
        return error(EFAULT) as u64;
    }
    let mut buffer = [0u8; USER_WRITE_LIMIT];
    if unsafe {
        crate::memory::paging::copy_from_user(root, user_buffer, buffer.as_mut_ptr(), length)
    }
    .is_err()
    {
        return error(EFAULT) as u64;
    }
    let mut written = 0usize;
    while written < length {
        let result = {
            let mut pool = PIPE_POOL.lock();
            let Some(pipe) = pool
                .pipes
                .get_mut(pipe_id as usize)
                .and_then(Option::as_mut)
            else {
                return error(EBADF) as u64;
            };
            pipe.write(&buffer[written..])
        };
        match result {
            Ok(count) => {
                written += count;
                PIPE_READ_WAIT[pipe_id as usize].wake_one();
                if written == length {
                    return written as u64;
                }
            }
            Err(PipeError::WouldBlock) => PIPE_WRITE_WAIT[pipe_id as usize].wait(),
            Err(PipeError::BrokenPipe) => return error(EPIPE) as u64,
            Err(PipeError::EndOfFile) => return error(EPIPE) as u64,
        }
    }
    written as u64
}

pub(crate) fn close_pipe_descriptor(descriptor: Descriptor) {
    let (pipe_id, reader) = match descriptor {
        Descriptor::PipeReader(id) => (id, true),
        Descriptor::PipeWriter(id) => (id, false),
        _ => return,
    };
    let (wake_readers, wake_writers, release) = {
        let mut pool = PIPE_POOL.lock();
        let Some(pipe) = pool
            .pipes
            .get_mut(pipe_id as usize)
            .and_then(Option::as_mut)
        else {
            return;
        };
        if reader {
            pipe.close_reader();
        } else {
            pipe.close_writer();
        }
        (
            !pipe.has_writers(),
            !pipe.has_readers(),
            !pipe.has_readers() && !pipe.has_writers(),
        )
    };
    if release {
        PIPE_POOL.lock().release(pipe_id);
    }
    if wake_readers {
        PIPE_READ_WAIT[pipe_id as usize].wake_all();
    }
    if wake_writers {
        PIPE_WRITE_WAIT[pipe_id as usize].wake_all();
    }
}

fn read_msr(msr: u32) -> u64 {
    let low: u32;
    let high: u32;
    // SAFETY: Syscall MSRs are available in long mode at ring 0.
    unsafe {
        core::arch::asm!(
            "rdmsr",
            in("ecx") msr,
            out("eax") low,
            out("edx") high,
            options(nomem, nostack, preserves_flags),
        );
    }
    (u64::from(high) << 32) | u64::from(low)
}

fn write_msr(msr: u32, value: u64) {
    // SAFETY: Caller supplies the architectural syscall MSR and valid value.
    unsafe {
        core::arch::asm!(
            "wrmsr",
            in("ecx") msr,
            in("eax") value as u32,
            in("edx") (value >> 32) as u32,
            options(nomem, nostack, preserves_flags),
        );
    }
}
