#![no_main]
#![no_std]
#![allow(unused)]
#![feature(alloc_error_handler)]
use core::{arch::global_asm};
use log::*;

use crate::mm::heap_allocator;
//use crate::sbi::sleep;

extern crate alloc;
#[macro_use]
extern crate bitflags;

#[path = "boards/qemu.rs"]
mod board;
//#[macro_use]
// 在较新版本的rust，这里不需要写 #[macro_use] 也可以使用 println! 宏，因为只要在 console.rs 的宏定义上方写了 
// #[macro_export]，就可以在 crate 根模块中自动调用这个宏。
mod console;
pub mod lang_items;
pub mod sbi;
pub mod logging;
pub mod arch;
pub mod task;
pub mod config;
pub mod sync;
pub mod trap;
pub mod syscall;
pub mod backtrace;
pub mod timer;
pub mod mm;
pub mod fs;
pub mod drivers;

global_asm!(include_str!("entry.asm"));
global_asm!(include_str!("link_app.S"));

fn clear_bss() {
    unsafe extern "C" {
        fn sbss();
        fn ebss();
    }
    unsafe {
        core::slice::from_raw_parts_mut(sbss as usize as *mut u8, ebss as usize - sbss as usize)
            .fill(0);
    }
}

fn kernel_log_info() {
    unsafe extern "C" {
        fn stext(); // begin addr of text segment
        fn etext(); // end addr of text segment
        fn srodata(); // start addr of Read-Only data segment
        fn erodata(); // end addr of Read-Only data ssegment
        fn sdata(); // start addr of data segment
        fn edata(); // end addr of data segment
        fn sbss(); // start addr of BSS segment
        fn ebss(); // end addr of BSS segment
        fn boot_stack_lower_bound(); // stack lower bound
        fn boot_stack_top(); // stack top
    }
    logging::init();
    println!("[kernel] Hello, world!");
    trace!(
        "[kernel] .text [{:#x}, {:#x})",
        stext as usize,
        etext as usize
    );
    debug!(
        "[kernel] .rodata [{:#x}, {:#x})",
        srodata as usize, erodata as usize
    );
    info!(
        "[kernel] .data [{:#x}, {:#x})",
        sdata as usize, edata as usize
    );
    warn!(
        "[kernel] boot_stack top=bottom={:#x}, lower_bound={:#x}",
        boot_stack_top as usize, boot_stack_lower_bound as usize
    );
    error!("[kernel] .bss [{:#x}, {:#x})", sbss as usize, ebss as usize);
}

#[unsafe(no_mangle)]
pub fn rust_main()-> ! {
    clear_bss();
    kernel_log_info();
    mm::init();
    mm::remap_test();
    println!("after initproc!");
    trap::init();// set entry of trap handler code.
    trap::enable_timer_interrupt();
    timer::set_next_trigger();
    fs::list_apps();
    task::add_initproc();
    task::run_tasks();
    panic!("Unreachable in rust_main!");
}
