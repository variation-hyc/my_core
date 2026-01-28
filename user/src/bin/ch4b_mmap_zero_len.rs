#![no_std]
#![no_main]

#[macro_use]
extern crate user_lib;

use core::arch::asm;

const SYSCALL_MMAP: usize = 222;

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

/*
Expected: mmap with len=0 should fail and return -1.
*/

#[unsafe(no_mangle)]
fn main() -> i32 {
    let ret = syscall(SYSCALL_MMAP, [0x10000000, 0, 3]);
    if ret < 0 {
        println!("Test 04b_mmap_zero_len OK!");
    } else {
        println!("Test 04b_mmap_zero_len FAIL: mmap returned {}", ret);
    }
    0
}
