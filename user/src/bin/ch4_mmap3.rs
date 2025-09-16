#![no_std]
#![no_main]

#[macro_use]
extern crate user_lib;

use user_lib::mmap;

/*
理想结果：对于错误的 mmap 返回 -1，最终输出 Test 04_4 test OK!
*/

#[unsafe(no_mangle)]
fn main() -> i32 {
    let start: usize = 0x10000000;
    let len: usize = 4096;
    let prot: usize = 3;
    assert_eq!(0, mmap(start, len, prot));
    unsafe {
        let str = "hello mmap!";
        let src_addr = str.as_ptr();
        let dst_addr = start as *mut u8;
        dst_addr.copy_from(src_addr, str.len());
        let byte_slice = core::slice::from_raw_parts(dst_addr, str.len());
        let dst_str = core::str::from_utf8(byte_slice).unwrap();
        println!("{:?}", dst_str);
    }
    assert_eq!(mmap(start - len, len + 1, prot), -1);
    assert_eq!(mmap(start + len + 1, len, prot), -1);
    assert_eq!(mmap(start + len, len, 0), -1);
    assert_eq!(mmap(start + len, len, prot | 8), -1);
    println!("Test 04_4 test OK!");
    0
}
