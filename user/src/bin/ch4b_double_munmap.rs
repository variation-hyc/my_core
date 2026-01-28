#![no_std]
#![no_main]

#[macro_use]
extern crate user_lib;

use user_lib::{mmap, munmap};

const PAGE_SIZE: usize = 4096;

/*
Expected: double munmap should fail on the second call.
*/

#[unsafe(no_mangle)]
fn main() -> i32 {
    let start: usize = 0x10000000;
    let prot: usize = 3;
    assert_eq!(0, mmap(start, PAGE_SIZE, prot));
    assert_eq!(0, munmap(start, PAGE_SIZE));
    let second = munmap(start, PAGE_SIZE);
    if second == -1 {
        println!("Test 04b_double_munmap OK!");
    } else {
        println!("Test 04b_double_munmap FAIL: munmap returned {}", second);
    }
    0
}
