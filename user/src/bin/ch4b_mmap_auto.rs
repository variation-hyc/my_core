#![no_std]
#![no_main]

#[macro_use]
extern crate user_lib;

use core::arch::asm;

const SYSCALL_MMAP: usize = 222;
const SYSCALL_MUNMAP: usize = 215;
const PAGE_SIZE: usize = 4096;
const USER_STACK_SIZE: usize = 4096 * 2;
const TRAMPOLINE: usize = usize::MAX - PAGE_SIZE + 1;
const TRAP_CONTEXT_BASE: usize = TRAMPOLINE - PAGE_SIZE;
const USER_STACK_TOP: usize = TRAP_CONTEXT_BASE - PAGE_SIZE;
const USER_STACK_BOTTOM: usize = USER_STACK_TOP - USER_STACK_SIZE;

unsafe extern "C" {
    fn ebss();
}

fn syscall(id: usize, args: [usize; 3]) -> isize {
    let mut ret: isize;
    unsafe {
        asm!(
            "ecall",
            inlateout("x10") args[0] => ret,
            in("x11") args[1],
            in("x12") args[2],
            in("x17") id
        );
    }
    ret
}

fn align_up(addr: usize) -> usize {
    (addr + PAGE_SIZE - 1) & !(PAGE_SIZE - 1)
}

/*
Expected: auto mmap (start=0) returns a page-aligned address above .bss
and below the reserved user stack/trap region.
*/

#[unsafe(no_mangle)]
fn main() -> i32 {
    let ret = syscall(SYSCALL_MMAP, [0, PAGE_SIZE, 3]);
    if ret < 0 {
        println!("Test 04b_mmap_auto FAIL: mmap returned {}", ret);
        return 0;
    }
    let addr = ret as usize;
    let ebss_addr = ebss as usize ;
    let min_addr = align_up(ebss_addr);
    if addr < min_addr || addr + PAGE_SIZE > USER_STACK_BOTTOM {
        println!(
            "Test 04b_mmap_auto FAIL: bad addr {:#x}, ebss {:#x}",
            addr, ebss_addr
        );
        return 0;
    }
    unsafe {
        let p = addr as *mut u8;
        *p = 0x5a;
        assert_eq!(*p, 0x5a);
    }
    let unmap_ret = syscall(SYSCALL_MUNMAP, [addr, PAGE_SIZE, 0]);
    if unmap_ret != 0 {
        println!("Test 04b_mmap_auto FAIL: munmap returned {}", unmap_ret);
        return 0;
    }
    println!("Test 04b_mmap_auto OK!");
    0
}
