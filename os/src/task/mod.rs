#![no_std]
//use core::{task, time};
use alloc::vec::Vec;
use alloc::sync::Arc;
use log::*;
use lazy_static::*;
use riscv::register::{scause::*};

use crate::fs::{File, OpenFlags, open_file};
use crate::mm::*;
use crate::sync::up::UPSafeCell;
use crate::{config, println};
use crate::timer::{get_time_us};
use crate::trap::context::TrapContext;

pub mod context;
pub mod switch;
pub mod tasks;
pub mod id;
pub mod manager;
pub mod processor;
pub mod action;
pub mod signal;
pub mod mail;
pub mod process;

pub use tasks::*;
pub use context::*;
pub use id::*;
pub use manager::*;
pub use processor::*;
pub use switch::*;
pub use action::{SignalAction, SignalActions};
pub use signal::{SignalFlags, MAX_SIG};

/*
impl TaskManager {
    // ========== time modules ==========

    fn refresh_global_timer(&self) -> usize {
        let mut inner = self.inner.exclusive_access();
        let increment = get_time_us() - inner.timer_snapshot;
        inner.timer_snapshot = get_time_us();
        increment
    }

    fn update_time_record(&self, id:usize, mode:&str, time_passed: usize) {// update kernel time or user time of task $id.
        //debug!("Now updating kernel & user time!");
        let mut inner = self.inner.exclusive_access();
        //inner.tasks[id].running_time += time_passed;
        match mode {
            "S" => {
                inner.tasks[id].kernel_time += time_passed;
            },
            "U" => {
                inner.tasks[id].user_time += time_passed;
            },
            _ => {panic!("Not a valid mode!");},
        }
    }

    fn kernel_time_start(&self){// count user time
        //let mut inner = self.inner.exclusive_access();
        let current = self.get_current_task();
        self.update_time_record(current, "U", self.refresh_global_timer());
    }

    fn kernel_time_end(&self){// count kernel time
        let current = self.get_current_task();
        self.update_time_record(current, "S", self.refresh_global_timer());
    }
}
 */

lazy_static! {
    pub static ref INITPROC: Arc<TaskControlBlock> = Arc::new({
        let inode = open_file("ch7b_initproc", OpenFlags::RDONLY).unwrap();
        let v = inode.read_all();
        TaskControlBlock::new(v.as_slice())
    }
    );
}

pub fn add_initproc() {
    add_task(INITPROC.clone());
}

pub fn suspend_current_and_run_next() {
    let task = take_current_task().unwrap();
    let mut task_inner = task.inner_exclusive_access();
    let task_cx_ptr = &mut task_inner.task_cx as *mut TaskContext;
    task_inner.task_status = TaskStatus::Ready;
    drop(task_inner);
    add_task(task);
    schedule(task_cx_ptr);
}

/// pid of usertests app in make run TEST=1
pub const IDLE_PID: usize = 0;

pub fn exit_current_and_run_next(exit_code: i32) {
    //println!("HERE!!!!!");
    let task = take_current_task().unwrap();
    let pid = task.get_pid();
    if pid == IDLE_PID {
        println!(
            "[kernel] Idle process exit with exit_code {} ...",
            exit_code
        );
        panic!("All applications completed!");
    }
    remove_from_pid2task(pid);
    let mut task_inner = task.inner_exclusive_access();
    task_inner.task_status = TaskStatus::Zombie;
    task_inner.exit_code = exit_code;
    // move children to initproc.
    {
        let mut initproc_inner = INITPROC.inner_exclusive_access();
        for child in task_inner.children.iter(){
            child.inner_exclusive_access().parent = Some(Arc::downgrade(&INITPROC));
            initproc_inner.children.push(child.clone());
        }
        // drop initproc_inner automatically.
    }
    task_inner.children.clear();
    // dealloc physical frames manually.
    task_inner.memory_set.recycle_data_pages();
    let task_cx_ptr = &mut task_inner.task_cx as *mut TaskContext;
    drop(task_inner);
    drop(task);
    let mut _unused = TaskContext::zero_init();
    schedule(&mut _unused as *mut _);
}

pub fn current_add_signal(signal: SignalFlags) {
    let task = current_task().unwrap();
    let mut inner = task.inner_exclusive_access();
    inner.signals.insert(signal);
}

/// Handle signals, called by trap_handler.
pub fn handle_signals() {
    loop {
        check_pending_signals();
        let (frozen, killed) = {
            let task = current_task().unwrap();
            let inner = task.inner_exclusive_access();
            (inner.frozen, inner.killed)
        };
        if !frozen || killed {
            break;
        }
        suspend_current_and_run_next();
    }
}

/// check and execute pending signals. 
fn check_pending_signals() {
    for sig in 0..MAX_SIG + 1 {
        let signal = SignalFlags::from_bits(1 << sig).unwrap();
        let task = current_task().unwrap();
        let inner = task.inner_exclusive_access();
        // check validity.
        if inner.signals.contains(signal) && (!inner.signal_mask.contains(signal)) {
            let mut masked = true;
            let hanlding_sig = inner.handling_sig;
            // check if it is masked by current handing signal.
            if hanlding_sig == -1 {
                masked = false;
            } else {
                if !inner.signal_actions.table[hanlding_sig as usize]
                    .mask
                    .contains(signal) 
                {
                    masked = false;
                }
            }
            if !masked {
                drop(inner);
                drop(task);
                if signal == SignalFlags::SIGKILL 
                    || signal == SignalFlags::SIGSTOP
                    || signal == SignalFlags::SIGCONT
                    || signal == SignalFlags::SIGDEF 
                {
                    // this signal is a kernel signal.
                    call_kernel_signal_handler(signal);
                } else {
                    call_user_signal_handler(sig, signal);
                }
            }
        }
    }
}

pub fn check_signals_error_of_current() -> Option<(i32, &'static str)> {
    let task = current_task().unwrap();
    let inner = task.inner_exclusive_access();
    inner.signals.check_error()
}

pub fn call_kernel_signal_handler(signal: SignalFlags) {
    let task = current_task().unwrap();
    let mut inner = task.inner_exclusive_access();
    match signal {
        SignalFlags::SIGSTOP => {
            inner.frozen = true;
            inner.signals.remove(SignalFlags::SIGSTOP);
        }
        SignalFlags::SIGCONT => {
            inner.signals.remove(SignalFlags::SIGCONT);
            inner.frozen = false;
        }
        _ => {
            inner.killed = true;
        }
    }
}

pub fn call_user_signal_handler(sig: usize, signal: SignalFlags) {
    let task = current_task().unwrap();
    let mut inner = task.inner_exclusive_access();
    let handler = inner.signal_actions.table[sig].handler;
    if handler != 0 {
        inner.handling_sig = sig as isize;
        inner.signals.remove(signal);

        // backup trap context.
        let mut trap_ctx = inner.get_trap_cx();
        inner.trap_ctx_backup = Some(*trap_ctx);

        trap_ctx.sepc = handler;

        // put args (a0), which is the signal recieved by routine.
        trap_ctx.x[10] = sig;
    } else {
        // default action
        println!("[K] task/call_user_signal_handler: default action: ignore it or kill process");
    }
}