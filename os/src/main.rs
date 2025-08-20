#![no_main]
#![no_std]
use core::{arch::global_asm};


//#[macro_use]
// 在较新版本的rust，这里不需要写 #[macro_use] 也可以使用 println! 宏，因为只要在 console.rs 的宏定义上方写了 
// #[macro_export]，就可以在 crate 根模块中自动调用这个宏。
mod console;
mod lang_items;
mod sbi;


global_asm!(include_str!("entry.asm"));

#[unsafe(no_mangle)]
pub fn rust_main()-> ! {
    clear_bss();
    println!("Hellow world!");
    panic!("Shutdown machine!");
}

fn clear_bss() {
    unsafe extern "C" {
       safe fn sbss();
       safe fn ebss();
    }
    (sbss as usize..ebss as usize).for_each(|a| {
        unsafe {(a as *mut u8).write_volatile(0);}
    });
}