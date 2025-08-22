# Build
TARGET_NAME := riscv64gc-unknown-none-elf
KERNEL_NAME := os
MODE := release

# Kernel file
KERNEL_ELF := target/${TARGET_NAME}/${MODE}/${KERNEL_NAME}
KERNEL_BIN := ${KERNEL_ELF}.bin

# Bootloader 
BOARD := qemu
SBI ?= rustsbi
BOOTLOADER := ../bootloader/${SBI}-${BOARD}.bin

# Binutils
OBJDUMP := rust-objdump --arch-name=riscv64
OBJCOPY := rust-objcopy --binary-architecture=riscv64

# Building mode argument
ifeq ($(MODE), release)
	MODE_ARG := --release
endif

# Kernel enrty
KERNEL_ENTRY := 0x80200000

# Qemu 
QEMU := qemu-system-riscv64
QEMU_ARGS := -machine virt \
    -nographic \
    -bios ${BOOTLOADER} \
    -device loader,file=${KERNEL_BIN},addr=${KERNEL_ENTRY}

all: build

build:
	@cargo build ${MODE_ARG}
	@${OBJCOPY} ${KERNEL_ELF} --strip-all -O binary ${KERNEL_BIN}

run: build
	@${QEMU} ${QEMU_ARGS}

gdb-server: build
	${QEMU} ${QEMU_ARGS} -s -S

gdb-client:
	@riscv64-unknown-elf-gdb -ex 'file $(KERNEL_ELF)' -ex 'set arch riscv:rv64' -ex 'target remote localhost:1234'

clean:
	@cargo clean
 

.PHONY: build run all clean
