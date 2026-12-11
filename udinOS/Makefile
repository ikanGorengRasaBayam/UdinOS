.PHONY: build boot kernel test qemu-test image clean run run-gui

export PATH := $(HOME)/.cargo/bin:$(PATH)


TARGET_CONFIG := config/x86_64-udin-kernel.json
OVMF_CODE := /usr/share/edk2/x64/OVMF_CODE.4m.fd
OVMF_VARS := /usr/share/edk2/x64/OVMF_VARS.4m.fd
BUILD_DIR := build
QEMU_SMP ?= 4
QEMU_ACCEL ?= $(shell if test -r /dev/kvm -a -w /dev/kvm; then printf '%s' '-enable-kvm'; fi)
QEMU_CPU ?= $(if $(filter -enable-kvm,$(QEMU_ACCEL)),host,)

build: boot kernel

boot:
	cargo build --target x86_64-unknown-uefi -p udinboot --release
	@mkdir -p $(BUILD_DIR)/esp/EFI/BOOT
	cp target/x86_64-unknown-uefi/release/udinboot.efi $(BUILD_DIR)/esp/EFI/BOOT/BOOTX64.EFI

kernel:
	RUSTC_BOOTSTRAP=1 RUSTFLAGS="-C link-arg=-Tconfig/kernel.ld" cargo build -Zjson-target-spec -Z build-std=core,alloc,compiler_builtins -Z build-std-features=compiler-builtins-mem --target $(TARGET_CONFIG) -p udin-kernel --release
	@mkdir -p $(BUILD_DIR)/esp
	cp target/x86_64-udin-kernel/release/udin-kernel $(BUILD_DIR)/esp/udin-kernel.elf

test:
	cargo test -p udinboot -p udin-ubp -p udin-memory -p udin-input -p udin-pci -p udin-shell -p udin-scheduler -p udin-terminal -p udin-udinsys -p udin-elf

qemu-test: image
	python3 scripts/qemu_stability.py --image $(BUILD_DIR)/udin-os.img --ovmf-code $(OVMF_CODE) --ovmf-vars $(OVMF_VARS)

image: boot kernel
	truncate -s 64M $(BUILD_DIR)/udin-os.img
	parted -s $(BUILD_DIR)/udin-os.img mklabel gpt
	parted -s $(BUILD_DIR)/udin-os.img mkpart ESP fat32 1MiB 63MiB
	parted -s $(BUILD_DIR)/udin-os.img set 1 esp on
	mformat -i $(BUILD_DIR)/udin-os.img@@1M -F ::
	mmd -i $(BUILD_DIR)/udin-os.img@@1M ::/EFI
	mmd -i $(BUILD_DIR)/udin-os.img@@1M ::/EFI/BOOT
	mcopy -i $(BUILD_DIR)/udin-os.img@@1M $(BUILD_DIR)/esp/EFI/BOOT/BOOTX64.EFI ::/EFI/BOOT/BOOTX64.EFI
	mcopy -i $(BUILD_DIR)/udin-os.img@@1M $(BUILD_DIR)/esp/udin-kernel.elf ::/udin-kernel.elf

run-gui: image
	qemu-system-x86_64 -machine q35 -m 256M \
		$(QEMU_ACCEL) $(if $(QEMU_CPU),-cpu $(QEMU_CPU),) -smp $(QEMU_SMP) \
		-drive if=pflash,format=raw,readonly=on,file=$(OVMF_CODE) \
		-drive if=pflash,format=raw,readonly=on,file=$(OVMF_VARS) \
		-drive format=raw,file=$(BUILD_DIR)/udin-os.img,if=ide \
		-net none -serial stdio -no-reboot -no-shutdown

run: image
	qemu-system-x86_64 -machine q35 -m 256M \
		$(QEMU_ACCEL) $(if $(QEMU_CPU),-cpu $(QEMU_CPU),) -smp $(QEMU_SMP) \
		-drive if=pflash,format=raw,readonly=on,file=$(OVMF_CODE) \
		-drive if=pflash,format=raw,readonly=on,file=$(OVMF_VARS) \
		-drive format=raw,file=$(BUILD_DIR)/udin-os.img,if=ide \
		-net none -display none -serial stdio -no-reboot -no-shutdown

clean:
	rm -rf build target
