#![allow(unused)]

//pub const APP_SIZE_LIMIT:usize = 0x20000;
//pub const APP_BASE_ADDRESS:usize = 0x80400000;
pub const KERNEL_STACK_SIZE: usize = 4096 * 2; // 0x20000
pub const USER_STACK_SIZE: usize = 4096 * 2; // 0x20000
pub const KERNEL_HEAP_SIZE: usize = 0x200_0000;

pub const PAGE_SIZE:usize = 4096;
pub const PAGE_SIZE_BITS:usize = 12;
pub const MAX_SYSCALL_NUM:usize = 500;
pub const TRAMPOLINE: usize = usize::MAX - PAGE_SIZE + 1;
pub const TRAP_CONTEXT_BASE: usize = TRAMPOLINE - PAGE_SIZE;
pub const USER_STACK_TOP: usize = TRAP_CONTEXT_BASE - PAGE_SIZE;
pub const USER_STACK_BOTTOM: usize = USER_STACK_TOP - USER_STACK_SIZE;
pub const CLOCK_FREQ:usize = 12500000;
pub const MEMORY_END: usize = 0x8800_0000;
pub const USER_MMAP_TOP: usize = USER_STACK_BOTTOM;
pub const USER_MMAP_BASE: usize = PAGE_SIZE;
pub const MAX_PROCESS_NUM: usize = 65536;

// #cfg[feature = "board_qemu"]
pub const MMIO: &[(usize, usize)] = &[
    (0x1000_1000, 0x1000),
];
