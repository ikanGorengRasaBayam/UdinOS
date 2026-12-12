#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::ffi::CStr;
use libudin::env::Environment;
use libudin::path;

#[no_mangle]
pub extern "C" fn main(argc: usize, argv: *const *const u8, envp: *const *const u8) -> i32 {
    let arguments = match copy_arguments(argc, argv) {
        Ok(arguments) => arguments,
        Err(status) => return status,
    };
    if arguments.is_empty() {
        return report("udbox: missing applet name");
    }
    // SAFETY: `_start` receives the kernel-created null-terminated envp vector.
    let environment = match unsafe { Environment::from_envp(envp) } {
        Ok(environment) => environment,
        Err(error) => {
            libudin::println!("udbox: invalid environment (errno {})", error.0);
            return 2;
        }
    };
    let invoked_as = arguments[0].rsplit('/').next().unwrap_or(&arguments[0]);
    let (name, args) = if invoked_as == "udbox" {
        let Some(name) = arguments.get(1) else {
            return report("udbox: usage: udbox APPLET [ARG...]");
        };
        (name.as_str(), &arguments[2..])
    } else {
        (invoked_as, &arguments[1..])
    };
    match dispatch(name, args, &environment) {
        Ok(status) => status,
        Err(message) => report(message),
    }
}

fn copy_arguments(argc: usize, argv: *const *const u8) -> Result<Vec<String>, i32> {
    if argc > 32 || (argc != 0 && argv.is_null()) {
        return Err(2);
    }
    let mut arguments = Vec::new();
    for index in 0..argc {
        // SAFETY: The kernel builds a valid argument pointer vector.
        let pointer = unsafe { *argv.add(index) };
        if pointer.is_null() {
            return Err(2);
        }
        // SAFETY: The kernel constructs each argument as a NUL-terminated string.
        let bytes = unsafe { CStr::from_ptr(pointer.cast()) }.to_bytes();
        let value = core::str::from_utf8(bytes).map_err(|_| 2)?;
        arguments.push(value.to_string());
    }
    Ok(arguments)
}

fn dispatch(name: &str, args: &[String], environment: &Environment) -> Result<i32, &'static str> {
    match name {
        "ls" => list_directory(args, environment),
        "cat" => cat(args, environment),
        "mkdir" => mutate_paths(args, environment, libudin::mkdir, "mkdir"),
        "rmdir" => mutate_paths(args, environment, libudin::rmdir, "rmdir"),
        "rm" => mutate_paths(args, environment, libudin::unlink, "rm"),
        "cp" => copy_file(args, environment, false),
        "mv" => copy_file(args, environment, true),
        "touch" => touch(args, environment),
        "stat" => show_stat(args, environment),
        "grep" => grep(args, environment),
        "wc" => word_count(args, environment),
        "uptime" => {
            let milliseconds = libudin::uptime_ms().map_err(|_| "uptime: syscall failed")?;
            output(format!("uptime: {milliseconds} ms\n").as_bytes());
            Ok(0)
        }
        "uname" => {
            if args.iter().any(|arg| arg == "-a") {
                output(b"UdinOS x86_64\n");
            } else {
                output(b"UdinOS\n");
            }
            Ok(0)
        }
        "echo" => {
            for (index, argument) in args.iter().enumerate() {
                if index != 0 {
                    output(b" ");
                }
                output(argument.as_bytes());
            }
            output(b"\n");
            Ok(0)
        }
        _ => Err("udbox: unknown applet"),
    }
}

fn list_directory(args: &[String], environment: &Environment) -> Result<i32, &'static str> {
    let mut long = false;
    let mut all = false;
    let mut selected = None;
    for argument in args {
        if argument.starts_with('-') && argument != "-" {
            for flag in argument[1..].chars() {
                match flag {
                    'l' => long = true,
                    'a' => all = true,
                    _ => return Err("ls: invalid option"),
                }
            }
        } else {
            selected = Some(argument.as_str());
        }
    }
    let directory = path::resolve_path(path::cwd(environment), selected.unwrap_or("."))
        .map_err(|_| "ls: invalid directory path")?;
    let fd = match libudin::open(&directory, libudin::O_RDONLY, 0) {
        Ok(fd) => fd,
        Err(error) => {
            libudin::println!(
                "ls: {}: cannot open directory (errno {})",
                directory,
                error.0
            );
            return Ok(1);
        }
    };
    let result = list_records(fd, all, long);
    let close_result = libudin::close(fd);
    result?;
    close_result.map_err(|_| "ls: close failed")?;
    Ok(0)
}

fn list_records(fd: u64, all: bool, long: bool) -> Result<(), &'static str> {
    let mut records = [0; 68 * 16];
    loop {
        let count = libudin::readdir(fd, &mut records).map_err(|_| "ls: readdir failed")?;
        if count == 0 {
            return Ok(());
        }
        if count % 68 != 0 {
            return Err("ls: malformed directory entry");
        }
        for record in records[..count].chunks_exact(68) {
            let name_length = record[0] as usize;
            if name_length > 58 {
                return Err("ls: malformed entry name");
            }
            let name = core::str::from_utf8(&record[10..10 + name_length])
                .map_err(|_| "ls: entry name is not UTF-8")?;
            if !all && name.starts_with('.') {
                continue;
            }
            let size = u64::from_le_bytes(record[2..10].try_into().unwrap());
            let kind = match record[1] {
                1 => "FILE",
                2 => "DIR ",
                3 => "CHAR",
                _ => "????",
            };
            if long {
                output(format!("{kind} {size:>8} {name}\n").as_bytes());
            } else {
                output(format!("{name}\n").as_bytes());
            }
        }
    }
}

fn cat(args: &[String], environment: &Environment) -> Result<i32, &'static str> {
    if args.is_empty() {
        return copy_stream(0, 1);
    }
    for name in args {
        if name == "-" {
            copy_stream(0, 1)?;
        } else {
            let resolved = resolve(environment, name)?;
            let fd = match libudin::open(&resolved, libudin::O_RDONLY, 0) {
                Ok(fd) => fd,
                Err(error) => {
                    libudin::println!(
                        "cat: {}: cannot open input file (errno {})",
                        resolved,
                        error.0
                    );
                    return Ok(1);
                }
            };
            let result = copy_stream(fd, 1);
            let close = libudin::close(fd);
            result?;
            close.map_err(|_| "cat: close failed")?;
        }
    }
    Ok(0)
}

fn copy_stream(source: u64, destination: u64) -> Result<i32, &'static str> {
    let mut buffer = [0; 4096];
    loop {
        let count = libudin::read(source, &mut buffer).map_err(|_| "read failed")?;
        if count == 0 {
            return Ok(0);
        }
        write_all(destination, &buffer[..count]).map_err(|_| "write failed")?;
    }
}

fn mutate_paths(
    args: &[String],
    environment: &Environment,
    operation: fn(&str) -> libudin::SysResult<()>,
    name: &str,
) -> Result<i32, &'static str> {
    if args.is_empty() {
        return Err("utility: missing operand");
    }
    let mut status = 0;
    for argument in args {
        let resolved = resolve(environment, argument)?;
        if operation(&resolved).is_err() {
            libudin::println!("{}: {}: operation failed", name, argument);
            status = 1;
        }
    }
    Ok(status)
}

fn copy_file(
    args: &[String],
    environment: &Environment,
    remove_source: bool,
) -> Result<i32, &'static str> {
    if args.len() != 2 {
        return Err("cp/mv: expected source and destination");
    }
    let source = resolve(environment, &args[0])?;
    let destination = resolve(environment, &args[1])?;
    if source == destination {
        return Err("cp/mv: source and destination are the same path");
    }
    let input =
        libudin::open(&source, libudin::O_RDONLY, 0).map_err(|_| "cp/mv: open source failed")?;
    let output_fd = match libudin::open(
        &destination,
        libudin::O_WRONLY | libudin::O_CREAT | libudin::O_TRUNC,
        0o644,
    ) {
        Ok(fd) => fd,
        Err(_) => {
            let _ = libudin::close(input);
            return Err("cp/mv: open destination failed");
        }
    };
    let result = copy_stream(input, output_fd);
    let input_close = libudin::close(input);
    let output_close = libudin::close(output_fd);
    result?;
    input_close.map_err(|_| "cp/mv: close source failed")?;
    output_close.map_err(|_| "cp/mv: close destination failed")?;
    if remove_source {
        libudin::unlink(&source).map_err(|_| "mv: could not unlink source")?;
    }
    Ok(0)
}

fn touch(args: &[String], environment: &Environment) -> Result<i32, &'static str> {
    if args.is_empty() {
        return Err("touch: missing operand");
    }
    let mut status = 0;
    for name in args {
        let resolved = resolve(environment, name)?;
        let mut info = libudin::UdinStat::default();
        if libudin::stat(&resolved, &mut info).is_ok() {
            if info.file_type != libudin::FILE_TYPE_REGULAR {
                libudin::println!("touch: {}: not a regular file", name);
                status = 1;
            }
            continue;
        }
        match libudin::open(&resolved, libudin::O_CREAT | libudin::O_WRONLY, 0o644) {
            Ok(fd) => {
                if libudin::close(fd).is_err() {
                    status = 1;
                }
            }
            Err(_) => {
                libudin::println!("touch: {}: cannot create file", name);
                status = 1;
            }
        }
    }
    Ok(status)
}

fn show_stat(args: &[String], environment: &Environment) -> Result<i32, &'static str> {
    if args.is_empty() {
        return Err("stat: missing operand");
    }
    let mut status = 0;
    for name in args {
        let resolved = resolve(environment, name)?;
        let mut info = libudin::UdinStat::default();
        if libudin::stat(&resolved, &mut info).is_err() {
            libudin::println!("stat: {}: not found", name);
            status = 1;
            continue;
        }
        let kind = match info.file_type {
            libudin::FILE_TYPE_DIRECTORY => "directory",
            libudin::FILE_TYPE_REGULAR => "file",
            libudin::FILE_TYPE_CHARACTER => "character",
            _ => "unknown",
        };
        let blocks = info.size.saturating_add(511) / 512;
        output(
            format!(
                "{}: inode={} type={} size={} blocks={}\n",
                name, info.inode, kind, info.size, blocks
            )
            .as_bytes(),
        );
    }
    Ok(status)
}

fn grep(args: &[String], environment: &Environment) -> Result<i32, &'static str> {
    if args.is_empty() {
        return Err("grep: missing pattern");
    }
    let pattern = args[0].as_bytes();
    let inputs = if args.len() == 1 { &[][..] } else { &args[1..] };
    let mut found = false;
    if inputs.is_empty() {
        let data = read_all(0)?;
        found = emit_matching_lines(&data, pattern);
    } else {
        for name in inputs {
            let resolved = resolve(environment, name)?;
            let fd =
                libudin::open(&resolved, libudin::O_RDONLY, 0).map_err(|_| "grep: open failed")?;
            let data = read_all(fd);
            let close = libudin::close(fd);
            let data = data?;
            close.map_err(|_| "grep: close failed")?;
            found |= emit_matching_lines(&data, pattern);
        }
    }
    Ok(if found { 0 } else { 1 })
}

fn emit_matching_lines(data: &[u8], pattern: &[u8]) -> bool {
    let mut found = false;
    let mut start = 0;
    for (index, byte) in data.iter().enumerate() {
        if *byte == b'\n' {
            let line = &data[start..=index];
            if contains(line, pattern) {
                output(line);
                found = true;
            }
            start = index + 1;
        }
    }
    if start < data.len() && contains(&data[start..], pattern) {
        output(&data[start..]);
        found = true;
    }
    found
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty()
        || haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn word_count(args: &[String], environment: &Environment) -> Result<i32, &'static str> {
    let mut count_lines = false;
    let mut count_words = false;
    let mut count_bytes = false;
    let mut files = Vec::new();
    for arg in args {
        if arg.starts_with('-') && arg != "-" {
            for flag in arg[1..].chars() {
                match flag {
                    'l' => count_lines = true,
                    'w' => count_words = true,
                    'c' => count_bytes = true,
                    _ => return Err("wc: invalid option"),
                }
            }
        } else {
            files.push(arg);
        }
    }
    if !count_lines && !count_words && !count_bytes {
        count_lines = true;
        count_words = true;
        count_bytes = true;
    }
    let mut total = [0u64; 3];
    if files.is_empty() {
        let data = read_all(0)?;
        total = count_data(&data);
        print_counts(total, count_lines, count_words, count_bytes, None);
    } else {
        for file in &files {
            let resolved = resolve(environment, file)?;
            let fd =
                libudin::open(&resolved, libudin::O_RDONLY, 0).map_err(|_| "wc: open failed")?;
            let data = read_all(fd);
            let close = libudin::close(fd);
            let data = data?;
            close.map_err(|_| "wc: close failed")?;
            let counts = count_data(&data);
            for index in 0..3 {
                total[index] += counts[index];
            }
            print_counts(counts, count_lines, count_words, count_bytes, Some(file));
        }
        if files.len() > 1 {
            print_counts(total, count_lines, count_words, count_bytes, Some("total"));
        }
    }
    Ok(0)
}

fn count_data(data: &[u8]) -> [u64; 3] {
    let mut words = 0;
    let mut in_word = false;
    for byte in data {
        if byte.is_ascii_whitespace() {
            in_word = false;
        } else if !in_word {
            words += 1;
            in_word = true;
        }
    }
    [
        data.iter().filter(|byte| **byte == b'\n').count() as u64,
        words,
        data.len() as u64,
    ]
}

fn print_counts(counts: [u64; 3], lines: bool, words: bool, bytes: bool, name: Option<&str>) {
    if lines {
        output(format!("{:>8} ", counts[0]).as_bytes());
    }
    if words {
        output(format!("{:>8} ", counts[1]).as_bytes());
    }
    if bytes {
        output(format!("{:>8} ", counts[2]).as_bytes());
    }
    if let Some(name) = name {
        output(name.as_bytes());
    }
    output(b"\n");
}

fn read_all(fd: u64) -> Result<Vec<u8>, &'static str> {
    let mut data = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        let count = libudin::read(fd, &mut buffer).map_err(|_| "read failed")?;
        if count == 0 {
            return Ok(data);
        }
        data.extend_from_slice(&buffer[..count]);
    }
}

fn resolve(environment: &Environment, value: &str) -> Result<String, &'static str> {
    path::resolve_path(path::cwd(environment), value).map_err(|_| "invalid path")
}

fn write_all(fd: u64, bytes: &[u8]) -> Result<(), libudin::Errno> {
    let mut written = 0;
    while written < bytes.len() {
        let count = libudin::write(fd, &bytes[written..])?;
        if count == 0 {
            return Err(libudin::Errno(5));
        }
        written += count;
    }
    Ok(())
}

fn output(bytes: &[u8]) {
    let _ = write_all(1, bytes);
}

fn report(message: &str) -> i32 {
    let _ = write_all(2, message.as_bytes());
    let _ = write_all(2, b"\n");
    1
}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    libudin::println!("udbox: panic");
    libudin::exit(127)
}
