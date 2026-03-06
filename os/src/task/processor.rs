//! Control flow of a CPU. Task switch, schedule.
use alloc::sync::Arc;
use lazy_static::*;
use log::warn;

use crate::sync::up::UPSafeCell;
use crate::task::{ProcessControlBlock, TaskContext, TaskControlBlock, TaskStatus};
use crate::task::{fetch_task, __switch};
use crate::trap::{TrapContext};
use crate::timer::{get_time_us};

pub struct Processor {
    current: Option<Arc<TaskControlBlock>>,
    idle_task_cx: TaskContext,
}

impl Processor {
    pub fn new()-> Self {
        Self {
            current: None,
            idle_task_cx: TaskContext::zero_init(),
        }
    }

    pub fn take_current(&mut self) -> Option<Arc<TaskControlBlock>> {
        self.current.take()
    }

    pub fn current(&self) -> Option<Arc<TaskControlBlock>> {
        self.current.as_ref().map(|task| Arc::clone(task))
    }

    pub fn get_idle_cx_ptr(&mut self) -> *mut TaskContext {
        &mut self.idle_task_cx as *mut _
    }

}

lazy_static! {
    pub static ref PROCESSOR: UPSafeCell<Processor> = unsafe {
        UPSafeCell::new(Processor::new())
    }; 
}

/// Take current task by moving ownership.
pub fn take_current_task() -> Option<Arc<TaskControlBlock>> {
    PROCESSOR.exclusive_access().take_current()
}

/// Get current task by cloning.
pub fn current_task() -> Option<Arc<TaskControlBlock>> {
    PROCESSOR.exclusive_access().current()
}

/// Get current process.
pub fn current_process() -> Option<Arc<ProcessControlBlock>> {
    current_task().unwrap().process.upgrade()
}

/// Get token of current process's user memory space.
pub fn current_user_token() -> usize {
    let task = current_task().unwrap();
    let proc = task.process.upgrade().unwrap();
    proc.get_token()
}

/// Get current task's trap context.
pub fn current_trap_cx() -> &'static mut TrapContext {
    current_task().unwrap().inner_exclusive_access().get_trap_cx()
}

/// Get current task's trap context virtual address.
pub fn current_trap_cx_user_va() -> usize {
    current_task()
        .unwrap()
        .inner_exclusive_access()
        .res
        .as_ref()
        .unwrap()
        .trap_cx_user_va()
}

/// Get current task's scheduling priority.
pub fn current_set_priority(prio: isize) -> isize {
    let task = current_task().unwrap();
    task.inner_exclusive_access().set_priority(prio)
}

/// Run tasks. Runing in main.rs
pub fn run_tasks() {
    loop {
        let mut processor = PROCESSOR.exclusive_access();
        if let Some(task) = fetch_task() {
            let idle_cx_ptr = processor.get_idle_cx_ptr(); 
            let mut task_inner = task.inner_exclusive_access();
            let next_task_cx_ptr = &task_inner.task_cx as *const TaskContext;
            task_inner.task_status = TaskStatus::Running;
            drop(task_inner);
            processor.current = Some(task);
            drop(processor);
            unsafe {
                __switch(idle_cx_ptr, next_task_cx_ptr);
            }
        } else {
            warn!("No avaliable tasks!");
        }
    }
}

/// switch task to idle, and `run_tasks` will fetch a new task.
pub fn schedule(switched_task_cx_ptr: *mut TaskContext) {
    let mut processor = PROCESSOR.exclusive_access();
    let idle_task_cx_ptr = processor.get_idle_cx_ptr();
    drop(processor);
    unsafe {
        __switch(switched_task_cx_ptr, idle_task_cx_ptr);
    }
}
