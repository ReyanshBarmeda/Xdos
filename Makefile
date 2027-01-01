TARGET      := x86_64-xdos
BUILD       := build
KERNEL      := $(BUILD)/xdos.bin
ISO         := $(BUILD)/xdos.iso
SMOKE       := $(BUILD)/zeybros-smoke
DESKTOP     := $(BUILD)/zeybros-desktop
INITRD      := $(BUILD)/zeybros.initrd
RUST_LIB    := target/$(TARGET)/release/libxdos.a
BOOT_DIR    := kernel/boot
DISTRO_DIR  := distro

# Embedded by kernel/src/build.rs. Source snapshots without git keep the
# fallback values.
BUILD_COUNT := $(shell git rev-list --count HEAD 2>/dev/null || echo 0)
BUILD_HASH  := $(shell git rev-parse --short=7 HEAD 2>/dev/null || echo unknown)

.PHONY: all kernel iso run run-serial debug clean rustlib userland smoke desktop

all: iso

$(BUILD):
	mkdir -p $(BUILD)

$(BUILD)/boot.o: $(BOOT_DIR)/boot.S | $(BUILD)
	as --64 $< -o $@

$(BUILD)/long_mode_start.o: $(BOOT_DIR)/long_mode_start.S | $(BUILD)
	as --64 $< -o $@

$(BUILD)/context_switch.o: $(BOOT_DIR)/context_switch.S | $(BUILD)
	as --64 $< -o $@

$(BUILD)/syscall_entry.o: $(BOOT_DIR)/syscall_entry.S | $(BUILD)
	as --64 $< -o $@

$(BUILD)/usermode_entry.o: $(BOOT_DIR)/usermode_entry.S | $(BUILD)
	as --64 $< -o $@

# Defer staleness checking to cargo rather than listing sources here.
rustlib:
	XDOS_BUILD_COUNT=$(BUILD_COUNT) XDOS_BUILD_HASH=$(BUILD_HASH) \
		cargo -Zjson-target-spec build --release -p xdos

kernel: $(BUILD)/boot.o $(BUILD)/long_mode_start.o $(BUILD)/context_switch.o $(BUILD)/syscall_entry.o $(BUILD)/usermode_entry.o rustlib
	ld -n -z noexecstack -T $(BOOT_DIR)/linker.ld -o $(KERNEL) \
		$(BUILD)/boot.o $(BUILD)/long_mode_start.o $(BUILD)/context_switch.o \
		$(BUILD)/syscall_entry.o $(BUILD)/usermode_entry.o $(RUST_LIB)

smoke:
	XDOS_BUILD_COUNT=$(BUILD_COUNT) XDOS_BUILD_HASH=$(BUILD_HASH) \
		cargo rustc -Zjson-target-spec --release -p zeybros-smoke --bin zeybros-smoke -- \
		-C link-arg=-Tzeybros/smoke/linker.ld
	cp target/$(TARGET)/release/zeybros-smoke $(SMOKE)

desktop:
	XDOS_BUILD_COUNT=$(BUILD_COUNT) XDOS_BUILD_HASH=$(BUILD_HASH) \
		cargo rustc -Zjson-target-spec --release -p zeybros-desktop --bin zeybros-desktop -- \
		-C link-arg=-Tzeybros/desktop/linker.ld
	cp target/$(TARGET)/release/zeybros-desktop $(DESKTOP)

userland: smoke desktop

$(INITRD): userland
	python3 tools/make-initrd.py $(INITRD) \
		/bin/zeybros-smoke=$(SMOKE) /bin/zeybros-desktop=$(DESKTOP)

iso: kernel $(INITRD)
	mkdir -p $(BUILD)/isofiles/boot/grub
	cp $(KERNEL) $(BUILD)/isofiles/boot/xdos.bin
	cp $(INITRD) $(BUILD)/isofiles/boot/zeybros.initrd
	cp $(DISTRO_DIR)/grub.cfg $(BUILD)/isofiles/boot/grub/grub.cfg
	rm -rf $(BUILD)/isofiles/boot/grub/theme
	cp -r $(DISTRO_DIR)/theme $(BUILD)/isofiles/boot/grub/theme
	grub-mkrescue -o $(ISO) $(BUILD)/isofiles 2> /dev/null

# Serial output appears in your terminal; VGA output in the QEMU window.
run: iso
	qemu-system-x86_64 -cdrom $(ISO) -serial stdio

# No graphical window; everything over serial. Handy over SSH.
run-serial: iso
	qemu-system-x86_64 -cdrom $(ISO) -nographic

# Wait for gdb to attach on :1234, then `target remote :1234` in gdb.
debug: iso
	qemu-system-x86_64 -cdrom $(ISO) -serial stdio -s -S

clean:
	rm -rf $(BUILD) target
