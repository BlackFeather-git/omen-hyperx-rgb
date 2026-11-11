# SPDX-License-Identifier: GPL-2.0
# OMEN HyperX 4-Zone RGB — Kernel Module & Rust Daemon Build System

MODULE_NAME := omen_hyperx_rgb
BIN_NAME    := hyperx-rgb
ALIAS_NAME  := omen-rgb

ifneq ($(KERNELRELEASE),)
# =========================================================================
# Kbuild Context (Invoked by the Linux Kernel Build System)
# =========================================================================
obj-m := $(MODULE_NAME).o
ccflags-y := -Wall -Wextra -Wno-unused-parameter -Wno-sign-compare

else
# =========================================================================
# Host Make Context
# =========================================================================
KERNEL_VER   ?= $(shell uname -r)
KDIR         ?= /lib/modules/$(KERNEL_VER)/build
PREFIX       ?= /usr/local
BINDIR       ?= $(PREFIX)/bin
UDEV_RULES_D ?= /etc/udev/rules.d
MODLOAD_D    ?= /etc/modules-load.d
SYSFS_PATH   := /sys/devices/platform/omen-hyperx-rgb

# Auto-detect whether the active kernel was compiled with Clang/LLVM
ifneq ($(wildcard $(KDIR)/.config),)
    CLANG_KERNEL := $(shell grep -q "^CONFIG_CC_IS_CLANG=y" $(KDIR)/.config && echo 1 || echo 0)
else
    CLANG_KERNEL := 1
endif

ifeq ($(CLANG_KERNEL),1)
    TOOLCHAIN_ARGS ?= CC=clang LLVM=1
else
    TOOLCHAIN_ARGS ?=
endif

.PHONY: default all kmod cli install install-cli install-kmod install-udev \
        uninstall load unload reload status clean clean-kmod

# Default target preserves original behavior (builds kernel module)
default: kmod

# Build both kernel module and Rust release binary
all: kmod cli

kmod:
	@if [ ! -d "$(KDIR)" ]; then \
		echo "Error: Kernel headers not found at $(KDIR)"; \
		exit 1; \
	fi
	$(MAKE) -C $(KDIR) M=$(CURDIR) $(TOOLCHAIN_ARGS) modules

cli:
	cargo build --release

# Preserves original 'make install' behavior + installs udev permissions
install: install-cli

install-cli: cli
	sudo install -Dm 755 target/release/$(BIN_NAME) $(BINDIR)/$(BIN_NAME)
	sudo ln -sf $(BINDIR)/$(BIN_NAME) $(BINDIR)/$(ALIAS_NAME)

# Install udev rule so the Rust daemon can write to sysfs at 30 FPS without root
install-udev:
	@echo 'ACTION=="add", SUBSYSTEM=="platform", KERNEL=="omen-hyperx-rgb", RUN+="/bin/sh -c '\''chmod 0666 /sys/devices/platform/omen-hyperx-rgb/zones /sys/devices/platform/omen-hyperx-rgb/all /sys/devices/platform/omen-hyperx-rgb/brightness /sys/devices/platform/omen-hyperx-rgb/zone[0-3] /sys/devices/platform/omen-hyperx-rgb/wasd /sys/devices/platform/omen-hyperx-rgb/left /sys/devices/platform/omen-hyperx-rgb/center /sys/devices/platform/omen-hyperx-rgb/right'\''"' \
		| sudo tee $(UDEV_RULES_D)/99-omen-hyperx-rgb.rules >/dev/null
	sudo udevadm control --reload-rules
	sudo udevadm trigger --subsystem-match=platform --sysname-match=omen-hyperx-rgb

# Install kernel module system-wide and autoload at boot
install-kmod: kmod install-udev
	sudo $(MAKE) -C $(KDIR) M=$(CURDIR) $(TOOLCHAIN_ARGS) modules_install
	sudo depmod -a
	@echo "$(MODULE_NAME)" | sudo tee $(MODLOAD_D)/omen-hyperx-rgb.conf >/dev/null

# Full system installation (CLI + Kernel Module + Boot Autoload + udev rules)
install-all: install-cli install-kmod reload

# Live-load the compiled .ko from the working directory and grant user write access
load: kmod
	@if ! lsmod | grep -q "^$(MODULE_NAME)"; then \
		sudo insmod $(CURDIR)/$(MODULE_NAME).ko; \
	fi
	@if [ -d "$(SYSFS_PATH)" ]; then \
		sudo chmod 0666 $(SYSFS_PATH)/zones $(SYSFS_PATH)/all $(SYSFS_PATH)/brightness \
			$(SYSFS_PATH)/zone0 $(SYSFS_PATH)/zone1 $(SYSFS_PATH)/zone2 $(SYSFS_PATH)/zone3 \
			$(SYSFS_PATH)/wasd $(SYSFS_PATH)/left $(SYSFS_PATH)/center $(SYSFS_PATH)/right 2>/dev/null || true; \
	fi

unload:
	@if lsmod | grep -q "^$(MODULE_NAME)"; then \
		sudo rmmod $(MODULE_NAME); \
	fi

reload: unload load

status:
	@echo "=== Kernel Module ==="
	@lsmod | grep "^$(MODULE_NAME)" || echo "Not loaded"
	@echo "=== Sysfs State ==="
	@if [ -d "$(SYSFS_PATH)" ]; then \
		printf "Zones:      "; cat $(SYSFS_PATH)/zones; \
		printf "Brightness: "; cat $(SYSFS_PATH)/brightness; \
		printf "Mode:       "; cat $(SYSFS_PATH)/mode_status; \
	else \
		echo "Sysfs node $(SYSFS_PATH) not active"; \
	fi

# Clean only kernel artifacts without wiping Rust dependency cache
clean-kmod:
	$(MAKE) -C $(KDIR) M=$(CURDIR) clean

clean: clean-kmod
	cargo clean

uninstall: unload
	sudo rm -f $(BINDIR)/$(BIN_NAME) $(BINDIR)/$(ALIAS_NAME)
	sudo rm -f $(UDEV_RULES_D)/99-omen-hyperx-rgb.rules
	sudo rm -f $(MODLOAD_D)/omen-hyperx-rgb.conf
	sudo rm -f /lib/modules/$(KERNEL_VER)/extra/$(MODULE_NAME).ko*
	sudo depmod -a
endif