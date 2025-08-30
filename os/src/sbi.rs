#![allow(dead_code)]
#![allow(unused_variables)]
use riscv::register::time;
use sbi_rt::{self};

pub fn console_putchar(c:usize){
    #[allow(deprecated)]
    sbi_rt::legacy::console_putchar(c);
}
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

pub fn set_timer(timer:usize){//set value of mtimecmp, if mtime is bigger than mtimecmp, trigger timer interrupt
    sbi_rt::set_timer(timer as u64);
}

pub fn shutdown(failure: bool) -> ! {
    use sbi_rt::{system_reset, NoReason, Shutdown, SystemFailure};
    if !failure{
        system_reset(Shutdown, NoReason);
    }else{
        system_reset(Shutdown, SystemFailure);
    }
    unreachable!();
}