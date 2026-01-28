#![no_std]
#![no_main]

#[macro_use]
extern crate user_lib;

use user_lib::mmap;

const PAGE_SIZE: usize = 4096;

/*
Expected: accessing the first byte past the mapped range should fault and kill
the process. If we reach the print below, the boundary check is wrong.
*/

#[unsafe(no_mangle)]
fn main() -> i32 {
    let start: usize = 0x10000000;
    let len: usize = PAGE_SIZE;
    let prot: usize = 3;
    assert_eq!(0, mmap(start, len, prot));
    unsafe {
        let out_of_bounds = (start + len) as *mut u8;
        *out_of_bounds = 1;
    }
    println!("Test 04b_vma_end FAIL: access past end did not fault!");
    0
}
