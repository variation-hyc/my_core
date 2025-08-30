#![no_main]
#![no_std]
#![allow(unused)]
use core::{arch::global_asm};
use log::*;
//use crate::sbi::sleep;


//#[macro_use]
// 在较新版本的rust，这里不需要写 #[macro_use] 也可以使用 println! 宏，因为只要在 console.rs 的宏定义上方写了 
// #[macro_export]，就可以在 crate 根模块中自动调用这个宏。
mod console;
mod lang_items;
mod sbi;
mod logging;
mod loader;
mod task;
mod config;
mod sync;
mod trap;
mod syscall;
mod backtrace;
mod timer;

global_asm!(include_str!("entry.asm"));
global_asm!(include_str!("link_app.S"));

fn clear_bss() {
    unsafe extern "C" {
       safe fn sbss();
       safe fn ebss();
    }
    (sbss as usize..ebss as usize).for_each(|a| {
        unsafe {(a as *mut u8).write_volatile(0);}
    });
}

#[unsafe(no_mangle)]
pub fn rust_main()-> ! {
    unsafe extern "C" {
        safe fn stext(); // begin addr of text segment
        safe fn etext(); // end addr of text segment
        safe fn srodata(); // start addr of Read-Only data segment
        safe fn erodata(); // end addr of Read-Only data ssegment
        safe fn sdata(); // start addr of data segment
        safe fn edata(); // end addr of data segment
        safe fn sbss(); // start addr of BSS segment
        safe fn ebss(); // end addr of BSS segment
        safe fn boot_stack_lower_bound(); // stack lower bound
        safe fn boot_stack_top(); // stack top
    }
    clear_bss();
    logging::init();
    /*
    println!("Hellow world!");
    error!("This is error!");
    warn!("This is warn!");
    info!(".text [{:#x}, {:#x})", stext as usize, etext as usize);
    debug!(".data [{:#x}, {:#x})", sdata as usize, edata as usize);
    trace!(".bss [{:#x}, {:#x})", sbss as usize, ebss as usize);
     */
    //sleep(10000);
    trap::init();// set entry of trap handler code.
    loader::load_apps();
    trap::enable_timer_interrupt();
    timer::set_next_trigger();
    task::run_first_task();
    panic!("Unreachable in rust_main!");
}