#![no_std]
pub mod context;
use core::arch::{global_asm, asm};
use riscv::register::{stvec, utvec::TrapMode, scause ,scause::*, stval, sie};
pub use context::TrapContext;
use crate::task::signal::MAX_SIG;
use crate::task::signal::SignalFlags;
use crate::task::*;
use crate::mm::*;
use crate::timer::check_timer;
use crate::timer::set_next_trigger;
use crate::{println};
use crate::syscall::syscall;
use crate::config::TRAMPOLINE;

global_asm!(include_str!("trap.S"));

pub fn init() {
    set_kernel_trap_entry();
} 

/// enable timer interrupt in supervisor mode
pub fn enable_timer_interrupt() {
    unsafe {
        sie::set_stimer();
    }
}

fn set_kernel_trap_entry() {
    unsafe {
        stvec::write(trap_from_kernel as usize, TrapMode::Direct);
    }
}

fn set_user_trap_entry() {
    unsafe {
        stvec::write(TRAMPOLINE as usize, TrapMode::Direct);
    }
}

#[unsafe(no_mangle)]
pub fn trap_from_kernel() -> ! {
    panic!("a trap from kernel!");
}

#[unsafe(no_mangle)]
pub fn trap_return() -> ! {
    set_user_trap_entry();
    let trap_cx_ptr = current_trap_cx_user_va();
    let user_satp = current_user_token();
    unsafe extern "C" {
        fn __alltraps();
        fn __restore();
    }
    let restore_va = __restore as usize - __alltraps as usize + TRAMPOLINE;
    unsafe {
        asm!(
            "fence.i",
            "jr {restore_va}",
            restore_va = in(reg) restore_va,
            in("a0") trap_cx_ptr,
            in("a1") user_satp,
            options(noreturn)
        );
    }
    panic!("Unreachable in back_to_user!");
}

#[unsafe(no_mangle)]
pub fn trap_handler(cx: &mut TrapContext) -> ! {
    //kernel_time_start();
    set_kernel_trap_entry();
    let scause = scause::read();
    let stval = stval::read();
    match scause.cause() {
        Trap::Exception(Exception::UserEnvCall) => {
            /*
            count_syscall_times(cx.x[17]);
             */
            let mut cx = current_trap_cx(); 
            cx.sepc += 4;
            let result = syscall(cx.x[17], [cx.x[10], cx.x[11], cx.x[12]]) as usize;
            // cx is changed during sys_exec!
            cx = current_trap_cx();
            cx.x[10] = result;
        }
        Trap::Exception(Exception::StoreFault) 
        | Trap::Exception(Exception::LoadFault) 
        | Trap::Exception(Exception::InstructionFault) => {
            println!(
                "[kernel] {:?} in application, bad addr = {:#x}, bad instruction = {:#x}, core dumped.",
                scause.cause(),
                stval,
                current_trap_cx().sepc,
            );
            current_add_signal(SignalFlags::SIGSEGV);
            // TODO: delete below?
            // page fault exit code.
            exit_current_and_run_next(-2);
        }
        Trap::Exception(Exception::StorePageFault) 
        | Trap::Exception(Exception::LoadPageFault)
        | Trap::Exception(Exception::InstructionPageFault) => {
            // into page fault handler
            let page_fault_handle_result = current_task_page_fault_handler(stval.into(), scause);
            match page_fault_handle_result {
                Ok(()) => {/* do nothing */}
                Err(()) => {
                    println!(
                        "[kernel] {:?} in application, bad addr = {:#x}, bad instruction = {:#x}, core dumped.",
                        scause.cause(),
                        stval,
                        current_trap_cx().sepc,
                    );
                    current_add_signal(SignalFlags::SIGSEGV);
                    // TODO: delete below?
                    exit_current_and_run_next(-2);
                }
            }
        }
        Trap::Exception(Exception::IllegalInstruction) => {
            println!("[kernel] IllegalInstruction in application, kernel killed it.");
            // illegal instruction exit code.
            current_add_signal(SignalFlags::SIGILL);
            exit_current_and_run_next(-3);
        }
        Trap::Interrupt(Interrupt::SupervisorTimer) => {
            set_next_trigger();
            check_timer();
            suspend_current_and_run_next();
        }
        _ => {
            panic!("Unsupported trap {:?}, stval = {:#x}!", scause.cause(), stval);
        }
    }   
    //handle_signals();
    // check error signals (if error then exit)
    if let Some((errno, msg)) = check_signals_of_current() {
        println!("[kernel] {}", msg);
        exit_current_and_run_next(errno);
    }
    //kernel_time_end();     
    trap_return();
}







