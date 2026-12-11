// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Udin OS Contributors

use alloc::vec;
use alloc::vec::Vec;

const ELF_HEADER_SIZE: usize = 64;
const PROGRAM_HEADER_SIZE: usize = 56;
const PAGE_SIZE: usize = 4096;

pub(crate) fn valid() -> Vec<u8> {
    let code = [
        0xb8, 0x04, 0, 0, 0, 0x0f, 0x05, 0xb8, 0x01, 0, 0, 0, 0xbf, 0x01, 0, 0, 0, 0x48, 0x8d,
        0x35, 0xe8, 0x0f, 0, 0, 0xba, 0x0c, 0, 0, 0, 0x0f, 0x05, 0x48, 0x3d, 0x0c, 0, 0, 0, 0x75,
        0x0c, 0x8b, 0x3d, 0xd2, 0x1f, 0, 0, 0xb8, 0, 0, 0, 0, 0x0f, 0x05, 0xbf, 0x63, 0, 0, 0,
        0xb8, 0, 0, 0, 0, 0x0f, 0x05,
    ];
    let rodata = b"ELF64 valid\n";
    let mut image = Vec::with_capacity(4 * PAGE_SIZE);
    image.extend_from_slice(&elf_header(3));
    image.extend_from_slice(&program_header(
        5,
        0x1000,
        0x0040_0000,
        code.len() as u64,
        PAGE_SIZE as u64,
        0x1000,
    ));
    image.extend_from_slice(&program_header(
        4,
        0x2000,
        0x0040_1000,
        rodata.len() as u64,
        PAGE_SIZE as u64,
        0x1000,
    ));
    image.extend_from_slice(&program_header(
        6,
        0x3000,
        0x0040_2000,
        0,
        PAGE_SIZE as u64,
        0x1000,
    ));
    image.resize(0x1000, 0);
    image.extend_from_slice(&code);
    image.resize(0x2000, 0);
    image.extend_from_slice(rodata);
    image.resize(0x3000, 0);
    image.resize(0x4000, 0);
    image
}

pub(crate) fn invalid_pointer() -> Vec<u8> {
    let code = [
        0xb8, 0x01, 0, 0, 0, 0xbf, 0x01, 0, 0, 0, 0x48, 0xbe, 0, 0, 0, 0, 0x80, 0xff, 0xff, 0xff,
        0xba, 0x01, 0, 0, 0, 0x0f, 0x05, 0x48, 0x3d, 0xf2, 0xff, 0xff, 0xff, 0x75, 0x09, 0xb8,
        0x63, 0, 0, 0, 0x31, 0xff, 0x0f, 0x05, 0x48, 0xb8, 0, 0, 0, 0, 0x80, 0xff, 0xff, 0xff,
        0x48, 0x8b, 0x00, 0x0f, 0x05, 0xb8, 0x62, 0, 0, 0, 0x31, 0xff, 0x0f, 0x05,
    ];
    let mut image = Vec::with_capacity(2 * PAGE_SIZE);
    image.extend_from_slice(&elf_header(1));
    image.extend_from_slice(&program_header(
        5,
        0x1000,
        0x0040_0000,
        code.len() as u64,
        PAGE_SIZE as u64,
        0x1000,
    ));
    image.resize(0x1000, 0);
    image.extend_from_slice(&code);
    image.resize(0x2000, 0);
    image
}

pub(crate) fn mmap() -> Vec<u8> {
    let code = [
        0xb8, 0x05, 0, 0, 0, 0xbf, 0, 0, 0, 0, 0xbe, 0, 0x10, 0, 0, 0xba, 0x03, 0, 0, 0, 0x49,
        0xc7, 0xc2, 0x03, 0, 0, 0, 0x0f, 0x05, 0x48, 0x85, 0xc0, 0x78, 0x31, 0x48, 0x89, 0x05,
        0xd7, 0x1f, 0, 0, 0xc6, 0x00, 0x5a, 0x80, 0x38, 0x5a, 0x75, 0x22, 0x48, 0x8b, 0x3d, 0xc8,
        0x1f, 0, 0, 0xbe, 0, 0x10, 0, 0, 0xb8, 0x06, 0, 0, 0, 0x0f, 0x05, 0x48, 0x85, 0xc0, 0x75,
        0x0a, 0x48, 0x8b, 0x05, 0xb0, 0x1f, 0, 0, 0xc6, 0x00, 0x5a, 0xbf, 0x63, 0, 0, 0, 0xb8, 0,
        0, 0, 0, 0x0f, 0x05,
    ];
    let mut image = Vec::with_capacity(2 * PAGE_SIZE);
    image.extend_from_slice(&elf_header(2));
    image.extend_from_slice(&program_header(
        5,
        0x1000,
        0x0040_0000,
        code.len() as u64,
        PAGE_SIZE as u64,
        0x1000,
    ));
    image.extend_from_slice(&program_header(
        6,
        0x2000,
        0x0040_2000,
        0,
        PAGE_SIZE as u64,
        0x1000,
    ));
    image.resize(0x1000, 0);
    image.extend_from_slice(&code);
    image.resize(0x2000, 0);
    image.resize(0x3000, 0);
    image
}

pub(crate) fn pipe_writer() -> Vec<u8> {
    let code = [
        0xb8, 0x07, 0, 0, 0, 0x48, 0x8d, 0x3d, 0xf4, 0x1f, 0, 0, 0x0f, 0x05, 0x48, 0x85, 0xc0,
        0x78, 0x42, 0x48, 0x8b, 0x3d, 0xee, 0x1f, 0, 0, 0x48, 0x8d, 0x35, 0xdf, 0x0f, 0, 0, 0xba,
        0x06, 0, 0, 0, 0xb8, 0x01, 0, 0, 0, 0x0f, 0x05, 0x48, 0x85, 0xc0, 0x78, 0x27, 0xbf, 0xf4,
        0x01, 0, 0, 0xb8, 0x03, 0, 0, 0, 0x0f, 0x05, 0x48, 0x8b, 0x3d, 0xc3, 0x1f, 0, 0, 0xb8,
        0x09, 0, 0, 0, 0x0f, 0x05, 0xbf, 0, 0, 0, 0, 0xb8, 0, 0, 0, 0, 0x0f, 0x05, 0xbf, 0x63, 0,
        0, 0, 0xb8, 0, 0, 0, 0, 0x0f, 0x05,
    ];
    let message = b"PIPE!\n";
    let mut image = Vec::with_capacity(4 * PAGE_SIZE);
    image.extend_from_slice(&elf_header(3));
    image.extend_from_slice(&program_header(
        5,
        0x1000,
        0x0040_0000,
        code.len() as u64,
        PAGE_SIZE as u64,
        0x1000,
    ));
    image.extend_from_slice(&program_header(
        4,
        0x2000,
        0x0040_1000,
        message.len() as u64,
        PAGE_SIZE as u64,
        0x1000,
    ));
    image.extend_from_slice(&program_header(
        6,
        0x3000,
        0x0040_2000,
        0,
        PAGE_SIZE as u64,
        0x1000,
    ));
    image.resize(0x1000, 0);
    image.extend_from_slice(&code);
    image.resize(0x2000, 0);
    image.extend_from_slice(message);
    image.resize(0x3000, 0);
    image.resize(0x4000, 0);
    image
}

pub(crate) fn pipe_reader(writer_pid: u64) -> Vec<u8> {
    let mut code = vec![
        0xbf, 0x03, 0, 0, 0, 0x48, 0xbe, 0, 0x20, 0x40, 0, 0, 0, 0, 0, 0xba, 0x06, 0, 0, 0, 0xb8,
        0x08, 0, 0, 0, 0x0f, 0x05, 0x48, 0x3d, 0x06, 0, 0, 0, 0x75, 0x6a, 0x48, 0xbe, 0, 0x20,
        0x40, 0, 0, 0, 0, 0, 0x80, 0x3e, 0x50, 0x75, 0x5b, 0x80, 0x7e, 0x01, 0x49, 0x75, 0x55,
        0x80, 0x7e, 0x02, 0x50, 0x75, 0x4f, 0x80, 0x7e, 0x03, 0x45, 0x75, 0x49, 0x80, 0x7e, 0x04,
        0x21, 0x75, 0x43, 0x80, 0x7e, 0x05, 0x0a, 0x75, 0x3d, 0x48, 0xbf,
    ];
    code.extend_from_slice(&writer_pid.to_le_bytes());
    code.extend_from_slice(&[
        0x48, 0xbe, 0x10, 0x20, 0x40, 0, 0, 0, 0, 0, 0xb8, 0x0a, 0, 0, 0, 0x0f, 0x05, 0x48, 0x39,
        0xf8,
    ]);
    code.extend_from_slice(&[
        0x75, 0x1d, 0x83, 0x3e, 0, 0x75, 0x18, 0xbf, 0x03, 0, 0, 0, 0xb8, 0x09, 0, 0, 0, 0x0f,
        0x05, 0xbf, 0, 0, 0, 0, 0xb8, 0, 0, 0, 0, 0x0f, 0x05, 0xbf, 0x63, 0, 0, 0, 0xb8, 0, 0, 0,
        0, 0x0f, 0x05,
    ]);
    let mut image = Vec::with_capacity(3 * PAGE_SIZE);
    image.extend_from_slice(&elf_header(2));
    image.extend_from_slice(&program_header(
        5,
        0x1000,
        0x0040_0000,
        code.len() as u64,
        PAGE_SIZE as u64,
        0x1000,
    ));
    image.extend_from_slice(&program_header(
        6,
        0x2000,
        0x0040_2000,
        0,
        PAGE_SIZE as u64,
        0x1000,
    ));
    image.resize(0x1000, 0);
    image.extend_from_slice(&code);
    image.resize(0x2000, 0);
    image.resize(0x3000, 0);
    image
}

fn elf_header(program_header_count: u16) -> [u8; ELF_HEADER_SIZE] {
    let mut header = [0u8; ELF_HEADER_SIZE];
    header[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    write_u16(&mut header, 16, 2);
    write_u16(&mut header, 18, 62);
    write_u32(&mut header, 20, 1);
    write_u64(&mut header, 24, 0x0040_0000);
    write_u64(&mut header, 32, ELF_HEADER_SIZE as u64);
    write_u16(&mut header, 52, ELF_HEADER_SIZE as u16);
    write_u16(&mut header, 54, PROGRAM_HEADER_SIZE as u16);
    write_u16(&mut header, 56, program_header_count);
    header
}

fn program_header(
    flags: u32,
    offset: u64,
    virtual_address: u64,
    file_size: u64,
    memory_size: u64,
    align: u64,
) -> [u8; PROGRAM_HEADER_SIZE] {
    let mut header = [0u8; PROGRAM_HEADER_SIZE];
    write_u32(&mut header, 0, 1);
    write_u32(&mut header, 4, flags);
    write_u64(&mut header, 8, offset);
    write_u64(&mut header, 16, virtual_address);
    write_u64(&mut header, 24, virtual_address);
    write_u64(&mut header, 32, file_size);
    write_u64(&mut header, 40, memory_size);
    write_u64(&mut header, 48, align);
    header
}

fn write_u16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn write_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn write_u64(bytes: &mut [u8], offset: usize, value: u64) {
    bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}
