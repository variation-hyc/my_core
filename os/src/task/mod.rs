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
use crate::timer::{get_time_us, remove_timer};
use crate::trap::context::TrapContext;
use crate::board::QEMUExit;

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
pub use process::ProcessControlBlock;

// ******************** INITPROC ********************* //
/// create a initproc.
lazy_static! {
    pub static ref INITPROC: Arc<ProcessControlBlock> = {
        let inode = open_file("ch8b_initproc", OpenFlags::RDONLY).unwrap();
        let v = inode.read_all();
        ProcessControlBlock::new(v.as_slice())
    };
}

pub fn add_initproc() {
    let _initproc = INITPROC.clone();
}

// ********************* Task Switch *********************** //

pub fn suspend_current_and_run_next() {
    let task = take_current_task().unwrap();
    let mut task_inner = task.inner_exclusive_access();
    let task_cx_ptr = &mut task_inner.task_cx as *mut TaskContext;
    task_inner.task_status = TaskStatus::Ready;
    drop(task_inner);
    add_task(task);
    schedule(task_cx_ptr);
}

/// set current task to `TaskStatus::Blocked`, and run next task.
pub fn block_current_and_run_next() {
    let task = take_current_task().unwrap();
    let mut task_inner = task.inner_exclusive_access();
    let task_ctx_ptr = &mut task_inner.task_cx as *mut TaskContext;
    task_inner.task_status = TaskStatus::Blocked;
    drop(task_inner);
    schedule(task_ctx_ptr);
}

/// Exit current task and run next task in ready queue.
pub fn exit_current_and_run_next(exit_code: i32) {
    let task = take_current_task().unwrap();
    let mut task_inner = task.inner_exclusive_access();
    let task_res = task_inner.res.as_ref().unwrap();
    let process = task.process.upgrade().unwrap();
    let tid = task_res.tid;
    // record exit code.
    task_inner.task_status = TaskStatus::Zombie;
    task_inner.exit_code = Some(exit_code);
    task_inner.res = None;
    drop(task_inner);
    // Move the task to stop-wait status, to avoid kernel stack from being freed
    if tid == 0 {
        add_stopping_task(task);
    } else {
        drop(task);
    }
    // main thread exit, then the whole process exit.
    if tid == 0{
        let pid = process.get_pid();
        if pid == IDLE_PID {
            println!(
                "[kernel] Idle process exit with exit_code {} ...",
                exit_code
            );
            if exit_code != 0 {
                //crate::sbi::shutdown(255); //255 == -1 for err hint
                crate::board::QEMU_EXIT_HANDLE.exit_failure();
            } else {
                //crate::sbi::shutdown(0); //0 for success hint
                crate::board::QEMU_EXIT_HANDLE.exit_success();
            }
        }
        remove_from_pid2proc(pid);
        let mut process_inner = process.inner_exclusive_access();
        process_inner.is_zombie = true;
        process_inner.exit_code = exit_code;
        // Detach children first, and reparent after releasing current process lock.
        let orphans = core::mem::take(&mut process_inner.children);

        // dealloc user resource of all threads.
        let mut res2drop: Vec<TaskUserRes> = Vec::new();
        for task in process_inner.tasks.iter()
            .filter(|task| task.is_some()) {
                let task = task.as_ref().unwrap();
                trace!("kernel: exit_current_and_run_next .. remove_inactive_task");
                remove_inactive_task(Arc::clone(task));
                let mut task_inner = task.inner_exclusive_access();
                if let Some(res) = task_inner.res.take() {
                    res2drop.push(res);
                }
        }
        drop(process_inner);
        res2drop.clear();
        // Reparent children without holding current process lock.
        if Arc::ptr_eq(&process, &INITPROC) {
            panic!("[kernel] initproc should not exit");
        } else {
            let init_proc = Arc::clone(&INITPROC);
            let mut init_inner = init_proc.inner_exclusive_access();
            for child in orphans {
                child.inner_exclusive_access().parent = Some(Arc::downgrade(&init_proc));
                init_inner.children.push(child);
            }
        }
        let mut process_inner = process.inner_exclusive_access();
        process_inner.memory_set.recycle_data_pages();
        process_inner.fd_table.clear();
        process_inner.tasks.clear();
    }
    drop(process);
    let mut _unused = TaskContext::zero_init();
    schedule(&mut _unused as *mut TaskContext);
}

/// the inactive(blocked) tasks are removed when the PCB is deallocated.(called by exit_current_and_run_next)
pub fn remove_inactive_task(task: Arc<TaskControlBlock>) {
    remove_task(Arc::clone(&task));
    trace!("kernel: remove_inactive_task .. remove_timer");
    remove_timer(Arc::clone(&task));
}


// ********************** Signal ************************ //

/// Check if the current task has any signal to handle
pub fn check_signals_of_current() -> Option<(i32, &'static str)> {
    let process = current_process().unwrap();
    let process_inner = process.inner_exclusive_access();
    process_inner.signals.check_error()
}

pub fn current_add_signal(signal: SignalFlags) {
    let proc = current_process().unwrap();
    let mut proc_inner = proc.inner_exclusive_access();
    proc_inner.signals.insert(signal);
}
