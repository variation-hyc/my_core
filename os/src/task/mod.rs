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

 // ******************** INITPROC ********************* //
 /// create a initproc.
lazy_static! {
    pub static ref INITPROC: Arc<ProcessControlBlock> = {
        let inode = open_file("ch7b_initproc", OpenFlags::RDONLY).unwrap();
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



/// Exit current task and run next task in ready queue.
pub fn exit_current_and_run_next(exit_code: i32) {
    let task = take_current_task().unwrap();
    let mut task_inner = task.inner_exclusive_access();
    let task_res = task_inner.res.as_ref().unwrap();
    let process = task.process.upgrade().unwrap();
    let tid = task_res.tid;
    // record exit code.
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
        // move all children process under init process
        {
            let init_proc = Arc::clone(&INITPROC);
            for child in process_inner.children.iter() {
                child.inner_exclusive_access().parent = Some(Arc::downgrade(&init_proc));
                init_proc.inner_exclusive_access().children.push(Arc::clone(child));
            }
        }
        process_inner.children.clear();

        // dealloc user resource of all threads.
        for task in process_inner.tasks.iter()
            .filter(|task| task.is_some()) {
                let task = task.as_ref().unwrap();
                trace!("kernel: exit_current_and_run_next .. remove_inactive_task");
                remove_inactive_task(Arc::clone(task));
                let mut task_inner = task.inner_exclusive_access();
                task_inner.res.take();
        }
        // TODO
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
    /*
    remove_task(Arc::clone(&task));
    trace!("kernel: remove_inactive_task .. remove_timer");
    remove_timer(Arc::clone(&task));
     */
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

