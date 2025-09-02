#![no_std]
pub mod context;
use core::arch::global_asm;
use riscv::register::{stvec, utvec::TrapMode, scause ,scause::*, stval, sie};
use context::TrapContext;
use crate::task::{suspend_current_and_run_next, exit_current_and_run_next,
    kernel_time_start, kernel_time_end, count_syscall_times};
use crate::timer::set_next_trigger;
use crate::{println};
use crate::syscall::syscall;

global_asm!(include_str!("trap.S"));

pub fn init() {
    unsafe extern "C" {fn __alltraps();}
    unsafe {
        stvec::write(__alltraps as usize, TrapMode::Direct);//set entry of trap_handler code.
    }

} 

pub fn enable_timer_interrupt() {
    unsafe {
        sie::set_stimer();
    }
}

#[unsafe(no_mangle)]
pub fn trap_handler(cx: &mut TrapContext) -> &mut TrapContext {
    kernel_time_start();
    let scause = scause::read();
    let stval = stval::read();
    match scause.cause() {
        Trap::Exception(Exception::UserEnvCall) => {
            count_syscall_times(cx.x[17]);
            cx.sepc += 4;
            cx.x[10] = syscall(cx.x[17], [cx.x[10], cx.x[11], cx.x[12]]) as usize;
        }
        Trap::Exception(Exception::StoreFault) |
        Trap::Exception(Exception::StorePageFault) => {
            println!("[kernel] PageFault in application, kernel killed it.");
            //panic!("[kernel] Cannot continue!");
            exit_current_and_run_next();
            //run_next_app();
        }
        Trap::Exception(Exception::IllegalInstruction) => {
            println!("[kernel] IllegalInstruction in application, kernel killed it.");
            //panic!("[kernel] Cannot continue!");
            exit_current_and_run_next();
            //run_next_app();
        }
        Trap::Interrupt(Interrupt::SupervisorTimer) => {
            set_next_trigger();
            suspend_current_and_run_next();
        }
        _ => {
            panic!("Unsupported trap {:?}, stval = {:#x}!", scause.cause(), stval);
        }
    }   
    kernel_time_end();     
    cx
}







