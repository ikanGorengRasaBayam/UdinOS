#!/usr/bin/env python3
"""Exercise boot and interactive kernel paths under QEMU/OVMF."""

import argparse
import json
import os
import select
import signal
import socket
import subprocess
import tempfile
import time
from collections import Counter


class QmpClient:
    def __init__(self, path):
        self.socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.socket.connect(path)
        self.socket.settimeout(5)
        self.buffer = bytearray()
        self.request_id = 0
        self._read_message()
        self.execute("qmp_capabilities")

    def _read_message(self, timeout=5):
        deadline = time.monotonic() + timeout
        while b"\n" not in self.buffer:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("timed out waiting for QMP response")
            self.socket.settimeout(remaining)
            data = self.socket.recv(4096)
            if not data:
                raise RuntimeError("QMP disconnected")
            self.buffer.extend(data)
        line, _, rest = self.buffer.partition(b"\n")
        self.buffer[:] = rest
        return json.loads(line)

    def execute(self, command, arguments=None, timeout=5):
        self.request_id += 1
        request_id = self.request_id
        request = {"execute": command, "id": request_id}
        if arguments is not None:
            request["arguments"] = arguments
        self.socket.sendall(json.dumps(request).encode() + b"\r\n")
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            response = self._read_message(max(0.1, deadline - time.monotonic()))
            if response.get("id") != request_id:
                continue
            if "error" in response:
                raise RuntimeError(f"QMP {command} failed: {response['error']}")
            return response.get("return")
        raise TimeoutError(f"timed out waiting for QMP {command}")

    def hmp(self, command):
        return self.execute(
            "human-monitor-command", {"command-line": command}
        )

    def close(self):
        self.socket.close()


class SerialCapture:
    def __init__(self, path):
        self.socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.socket.connect(path)
        self.socket.setblocking(False)
        self.data = bytearray()

    def drain(self):
        while select.select([self.socket], [], [], 0)[0]:
            chunk = self.socket.recv(8192)
            if not chunk:
                break
            self.data.extend(chunk)

    def wait_for(self, marker, count=1, timeout=5):
        expected = marker.encode()
        deadline = time.monotonic() + timeout
        while self.data.count(expected) < count and time.monotonic() < deadline:
            self.drain()
            time.sleep(0.04)
        if self.data.count(expected) < count:
            tail = self.data[-2000:].decode(errors="replace")
            raise AssertionError(
                f"missing serial marker {marker!r}; recent output:\n{tail}"
            )

    def close(self):
        self.socket.close()


def wait_for_socket(path, process, timeout=10):
    deadline = time.monotonic() + timeout
    while not os.path.exists(path) and time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"QEMU exited early with status {process.returncode}")
        time.sleep(0.05)
    if not os.path.exists(path):
        raise TimeoutError(f"QEMU socket was not created: {path}")


def key(qmp, serial, name, delay=0.035):
    qmp.hmp(f"sendkey {name} 10")
    time.sleep(delay)
    serial.drain()


def type_text(qmp, serial, text):
    for character in text:
        key(qmp, serial, "spc" if character == " " else character)


def submit_line(qmp, serial, text):
    type_text(qmp, serial, text)
    key(qmp, serial, "ret")


def screen_non_background_pixels(qmp, path):
    qmp.hmp(f"screendump {path}")
    with open(path, "rb") as dump:
        data = dump.read()
    position = 0
    tokens = []
    while len(tokens) < 4:
        while position < len(data):
            if data[position] in b" \t\r\n":
                position += 1
            elif data[position] == ord("#"):
                newline = data.find(b"\n", position)
                position = len(data) if newline < 0 else newline + 1
            else:
                break
        start = position
        while position < len(data) and data[position] not in b" \t\r\n#":
            position += 1
        tokens.append(data[start:position])
    magic, width, height, maximum = tokens
    if magic != b"P6" or maximum != b"255":
        raise ValueError("QEMU screendump is not an 8-bit PPM image")
    if data[position : position + 2] == b"\r\n":
        position += 2
    else:
        position += 1
    pixels = data[position:]
    pixel_count = int(width) * int(height)
    if len(pixels) != pixel_count * 3:
        raise ValueError("QEMU screendump has an invalid pixel payload")
    colors = Counter(
        pixels[offset : offset + 3] for offset in range(0, len(pixels), 3)
    )
    return pixel_count - colors.most_common(1)[0][1]


def run_profile(name, image, ovmf_code, ovmf_vars):
    with tempfile.TemporaryDirectory(prefix=f"udin-{name}-") as directory:
        qmp_path = os.path.join(directory, "qmp.sock")
        serial_path = os.path.join(directory, "serial.sock")
        command = [
            "qemu-system-x86_64",
            "-machine",
            "q35",
            "-m",
            "256M",
        ]
        if name == "pic-no-nx":
            command.extend(["-cpu", "qemu64,-apic,-nx"])
        command.extend(
            [
                "-drive",
                f"if=pflash,format=raw,readonly=on,file={ovmf_code}",
                "-drive",
                f"if=pflash,format=raw,readonly=on,file={ovmf_vars}",
                "-drive",
                f"format=raw,file={image},if=ide",
                "-net",
                "none",
                "-display",
                "none",
                "-no-reboot",
                "-serial",
                f"unix:{serial_path},server=on,wait=off",
                "-qmp",
                f"unix:{qmp_path},server=on,wait=off",
            ]
        )
        process = subprocess.Popen(
            command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
        )
        qmp = None
        serial = None
        try:
            wait_for_socket(qmp_path, process)
            wait_for_socket(serial_path, process)
            qmp = QmpClient(qmp_path)
            serial = SerialCapture(serial_path)

            serial.wait_for("UBP v1 validated", timeout=30)
            serial.wait_for("PCI scan:", timeout=5)
            serial.wait_for("Framebuffer boot splash: rendered", timeout=5)
            serial.wait_for("Kernel idle loop: running on allocated stack", timeout=5)
            serial.wait_for("RTC periodic IRQ8 delivered 4 ticks", timeout=10)
            for marker in (
                "UEFI reserved-memory cache policy:",
                "UEFI ACPI cache policy:",
                "UEFI runtime-memory cache policy:",
                "VMM unusable-range alias removal/restoration: verified",
                "CR0.WP fault: verified",
                "Higher-half .text/.rodata read-only: verified",
                "Higher-half .data writable: verified",
                "VMM 1 GiB/2 MiB split: verified",
                "VMM 4 KiB mapping: verified",
                "VMM page-table allocation rollback: verified",
                "VMM mapping collision rollback: verified",
                "VMM guard-page reservation/fault: verified",
                "TSS RSP0/IST1-5 guarded stacks: installed; PF IST guard: verified",
                "Framebuffer initial UC aliases: verified",
                "Framebuffer text console: ready",
                "Identity map removed; HHDM/VMM access and non-present fault verified",
            ):
                serial.wait_for(marker)
            if name == "apic-nx":
                serial.wait_for("NX instruction fault: verified")
                serial.wait_for("Local APIC/IOAPIC MMIO UC aliases verified")
                serial.wait_for("Local APIC timer reached 100 periodic ticks", timeout=10)
                serial.wait_for("IOAPIC timer IRQ0 delivered")
                serial.wait_for("NXE: enabled")
            else:
                serial.wait_for("APIC unavailable; using legacy PIC:")
                serial.wait_for("PIC timer IRQ0 delivered")
                serial.wait_for("NXE: unsupported")
                serial.wait_for("NX instruction fault: unsupported")
            serial.wait_for("PS/2 mouse IRQ12 enabled")
            print(f"[{name}] boot, memory, PCI, framebuffer, timers: PASS")

            serial.socket.sendall(b"\x5a")
            serial.wait_for("COM1 RX: 0x000000000000005a")
            print(f"[{name}] COM1 RX IRQ: PASS")

            key(qmp, serial, "shift-a")
            serial.wait_for("text=0x41")
            key(qmp, serial, "backspace")
            key(qmp, serial, "caps_lock")
            key(qmp, serial, "a")
            serial.wait_for("caps=true num=false] text=0x41")
            key(qmp, serial, "backspace")
            key(qmp, serial, "caps_lock")
            key(qmp, serial, "shift-1")
            serial.wait_for("text=0x21")
            key(qmp, serial, "backspace")

            submit_line(qmp, serial, "help")
            serial.wait_for("Built-in commands:")
            submit_line(qmp, serial, "mem")
            serial.wait_for("PMM free frames:")
            submit_line(qmp, serial, "notacommand")
            serial.wait_for("Unknown command. Run")
            submit_line(qmp, serial, "help x")
            serial.wait_for("Built-in commands do not accept arguments.")

            help_count = serial.data.count(b"Built-in commands:")
            type_text(qmp, serial, "helx")
            key(qmp, serial, "backspace")
            type_text(qmp, serial, "p")
            key(qmp, serial, "ret")
            serial.wait_for("Built-in commands:", count=help_count + 1)

            type_text(qmp, serial, "help")
            key(qmp, serial, "tab")
            type_text(qmp, serial, "x")
            key(qmp, serial, "ret")
            serial.wait_for(
                "Built-in commands do not accept arguments.", count=2
            )
            before_clear = screen_non_background_pixels(
                qmp, os.path.join(directory, "before-clear.ppm")
            )
            submit_line(qmp, serial, "clear")
            serial.wait_for("shell: clear")
            after_clear = screen_non_background_pixels(
                qmp, os.path.join(directory, "after-clear.ppm")
            )
            if before_clear <= after_clear:
                raise AssertionError(
                    "clear did not reduce visible framebuffer text"
                )
            submit_line(qmp, serial, "help")
            serial.wait_for("Built-in commands:", count=help_count + 2)
            print(f"[{name}] keyboard, TTY commands/editing, clear rendering: PASS")

            for _ in range(132):
                key(qmp, serial, "x", delay=0.03)
            serial.wait_for("TTY input line full; maximum bytes: 128", timeout=8)
            if serial.data.count(b"TTY input line full; maximum bytes: 128") != 1:
                raise AssertionError("TTY overflow should be reported exactly once")
            key(qmp, serial, "ret")
            serial.wait_for("Unknown command. Run", count=2)
            print(f"[{name}] TTY capacity and serial output under load: PASS")

            qmp.hmp("mouse_move 24 12 0")
            qmp.hmp("mouse_button 1")
            time.sleep(0.2)
            qmp.hmp("mouse_button 0")
            serial.wait_for("PS/2 mouse packet:", timeout=3)

            for _ in range(32):
                key(qmp, serial, "ret", delay=0.02)
            key(qmp, serial, "pgup")
            serial.wait_for("PS/2 key event: PageUp down")
            key(qmp, serial, "pgdn")
            serial.wait_for("PS/2 key event: PageDown down")
            serial.drain()
            if b"PANIC:" in serial.data or b"Unhandled interrupt vector:" in serial.data:
                raise AssertionError("kernel reported a panic or unhandled interrupt")
            print(f"[{name}] mouse IRQ12 and scrollback keys: PASS")
        finally:
            if qmp is not None:
                try:
                    qmp.execute("quit", timeout=2)
                except (OSError, RuntimeError, TimeoutError):
                    pass
                qmp.close()
            if process.poll() is None:
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    os.kill(process.pid, signal.SIGTERM)
                    process.wait(timeout=5)
            if serial is not None:
                serial.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--image", required=True)
    parser.add_argument("--ovmf-code", required=True)
    parser.add_argument("--ovmf-vars", required=True)
    arguments = parser.parse_args()
    for profile in ("apic-nx", "pic-no-nx"):
        run_profile(
            profile,
            arguments.image,
            arguments.ovmf_code,
            arguments.ovmf_vars,
        )
    print("QEMU stability matrix: PASS")


if __name__ == "__main__":
    main()
