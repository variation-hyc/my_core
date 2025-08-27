#![no_std]
use core::arch::asm;
use core::ptr;
use log::*;
use crate::logging;
use crate::trap::context::TrapContext;
pub fn print_call_stack(){
    let mut fp:*const usize;
    let mut idx = 1;
    unsafe {
        asm!("mv {}, fp", out(reg) fp);// read fp into fp(variable)
    }
    trace!("----- Begining backtrace! -----");
    while fp != ptr::null() {
        let ret_addr= unsafe {*fp.offset(-1)}; // ra
        let prev_fp = unsafe {*fp.offset(-2)}; // fp
        trace!("Return address: {:#x}, fp: {:#x}", ret_addr, prev_fp);
        fp = prev_fp as *const usize;
        idx += 1;
    }
    trace!("----- Ending backtrace! -----");
}