.PHONY: build boot kernel test qemu-test storage-image image clean run run-gui user

export PATH := $(HOME)/.cargo/bin:$(PATH)


TARGET_CONFIG := config/x86_64-udin-kernel.json
OVMF_CODE := /usr/share/edk2/x64/OVMF_CODE.4m.fd
OVMF_VARS := /usr/share/edk2/x64/OVMF_VARS.4m.fd
BUILD_DIR := build
STORAGE_IMAGE := $(BUILD_DIR)/udin-storage.img
USER_TARGET_DIR := $(BUILD_DIR)/user-target
USER_INIT := $(USER_TARGET_DIR)/x86_64-unknown-none/release/udin-init
USER_SHELL := $(USER_TARGET_DIR)/x86_64-unknown-none/release/udsh
USER_UBOX := $(USER_TARGET_DIR)/x86_64-unknown-none/release/udbox
QEMU_SMP ?= 4
QEMU_ACCEL ?= $(shell if test -r /dev/kvm -a -w /dev/kvm; then printf '%s' '-enable-kvm'; fi)
QEMU_CPU ?= $(if $(filter -enable-kvm,$(QEMU_ACCEL)),host,)

build: boot kernel user

boot:
	cargo build --target x86_64-unknown-uefi -p udinboot --release
	@mkdir -p $(BUILD_DIR)/esp/EFI/BOOT
	cp target/x86_64-unknown-uefi/release/udinboot.efi $(BUILD_DIR)/esp/EFI/BOOT/BOOTX64.EFI

kernel:
	RUSTC_BOOTSTRAP=1 RUSTFLAGS="-C link-arg=-Tconfig/kernel.ld" cargo build -Zjson-target-spec -Z build-std=core,alloc,compiler_builtins -Z build-std-features=compiler-builtins-mem --target $(TARGET_CONFIG) -p udin-kernel --release
	@mkdir -p $(BUILD_DIR)/esp
	cp target/x86_64-udin-kernel/release/udin-kernel $(BUILD_DIR)/esp/udin-kernel.elf

test:
	cargo test -p udinboot -p udin-ubp -p udin-memory -p udin-input -p udin-pci -p udin-shell -p udin-scheduler -p udin-terminal -p udin-udinsys -p udin-elf -p udin-storage -p udin-vfs
	cargo test --manifest-path user/Cargo.toml -p libudin

user:
	cd user && CARGO_TARGET_DIR=../$(USER_TARGET_DIR) RUSTFLAGS="-C relocation-model=static -C link-arg=-no-pie -C link-arg=-T$(CURDIR)/user/user.ld" cargo build --release --target x86_64-unknown-none -p udin-init -p udsh -p udbox

qemu-test: image storage-image
	python3 scripts/qemu_stability.py --image $(BUILD_DIR)/udin-os.img --storage-image $(STORAGE_IMAGE) --ovmf-code $(OVMF_CODE) --ovmf-vars $(OVMF_VARS)

storage-image: user
	python3 scripts/make_storage_image.py --output $(STORAGE_IMAGE) --init-binary $(USER_INIT) --shell-binary $(USER_SHELL) --utility-binary $(USER_UBOX)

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

run-gui: image storage-image
	qemu-system-x86_64 -machine q35 -m 256M \
		$(QEMU_ACCEL) $(if $(QEMU_CPU),-cpu $(QEMU_CPU),) -smp $(QEMU_SMP) \
		-drive if=pflash,format=raw,readonly=on,file=$(OVMF_CODE) \
		-drive if=pflash,format=raw,readonly=on,file=$(OVMF_VARS) \
		-drive format=raw,file=$(BUILD_DIR)/udin-os.img,if=ide \
		-drive if=none,id=udin_storage,format=raw,file=$(STORAGE_IMAGE) \
		-device virtio-blk-pci,drive=udin_storage \
		-net none -serial stdio -no-reboot -no-shutdown

run: image storage-image
	qemu-system-x86_64 -machine q35 -m 256M \
		$(QEMU_ACCEL) $(if $(QEMU_CPU),-cpu $(QEMU_CPU),) -smp $(QEMU_SMP) \
		-drive if=pflash,format=raw,readonly=on,file=$(OVMF_CODE) \
		-drive if=pflash,format=raw,readonly=on,file=$(OVMF_VARS) \
		-drive format=raw,file=$(BUILD_DIR)/udin-os.img,if=ide \
		-drive if=none,id=udin_storage,format=raw,file=$(STORAGE_IMAGE) \
		-device virtio-blk-pci,drive=udin_storage \
		-net none -display none -serial stdio -no-reboot -no-shutdown
clean:
	rm -rf build target
