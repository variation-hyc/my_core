#![no_std]
#![no_main]

#[macro_use]
extern crate user_lib;

use core::arch::asm;

const SYSCALL_WRITE: usize = 64;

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
Expected: invalid user pointer should not crash the kernel. The syscall should
return -1 or the process should be killed. If it returns >= 0, it's wrong.
*/

#[unsafe(no_mangle)]
fn main() -> i32 {
    let ret = syscall(SYSCALL_WRITE, [1, 0, 1]);
    if ret < 0 {
        println!("Test 04b_bad_ptr OK!");
    } else {
        println!("Test 04b_bad_ptr FAIL: write returned {}", ret);
    }
    0
}
