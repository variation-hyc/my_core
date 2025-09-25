#![allow(dead_code)]
#![allow(unused)]
use core::arch::asm;
use riscv::register::time;
use sbi_rt::{self};


/*
const SBI_SET_TIMER: usize = 0;
const SBI_CONSOLE_PUTCHAR: usize = 1;
const SBI_CONSOLE_GETCHAR: usize = 2;
const SBI_SHUTDOWN: usize = 8;

/// general sbi call
#[inline(always)]
fn sbi_call(which: usize, arg0: usize, arg1: usize, arg2: usize) -> usize {
    let mut ret;
    unsafe {
        asm!(
            "ecall",
            inlateout("a0") arg0 => ret,
            in("a1") arg1,
            in("a2") arg2,
            in("a7") which,
            in("a6") 0, 
            clobber_abi("C"),
        );
    }
    ret
}
 */

pub fn console_putchar(c:usize){
    #[allow(deprecated)]
    sbi_rt::legacy::console_putchar(c);
    //sbi_call(SBI_CONSOLE_PUTCHAR, c, 0, 0);
}

pub fn console_getchar() -> usize {
    #[allow(deprecated)]
    sbi_rt::legacy::console_getchar()
    //sbi_call(SBI_CONSOLE_GETCHAR, 0, 0, 0)
}

pub fn set_timer(timer:usize){//set value of mtimecmp, if mtime is bigger than mtimecmp, trigger timer interrupt
    sbi_rt::set_timer(timer as u64);
    //sbi_call(SBI_SET_TIMER, timer, 0, 0);
}

pub fn shutdown(failure: bool) -> ! {
    use sbi_rt::{system_reset, NoReason, Shutdown, SystemFailure};
    if !failure{
        system_reset(Shutdown, NoReason);
    }else{
        system_reset(Shutdown, SystemFailure);
    }
    unreachable!();
     
    //sbi_call(SBI_SHUTDOWN, 0, 0, 0);
    //panic!("It should shutdown!");
}
/*
//----- sleep function -------
const TIMEBASE_FREQUENCY: u64 = 10_000_000;
//#[inline(never)]
pub fn sleep(ms:u64) {
    let ticks_to_wait = ms * TIMEBASE_FREQUENCY / 1000;
    let current_time = time::read64();
    let target_time = current_time.wrapping_add(ticks_to_wait);
    sbi_rt::set_timer(target_time);
    unsafe {
        riscv::asm::wfi();
    }
}
 */