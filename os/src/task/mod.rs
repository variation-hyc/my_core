#![no_std]
//use core::{task, time};
use alloc::vec::Vec;
use alloc::sync::Arc;
use log::*;
use lazy_static::*;
use riscv::register::{scause::*};

use crate::mm::*;
use crate::sync::up::UPSafeCell;
use crate::{config, println};
use crate::loader::{get_num_app, get_app_data_by_name};
use crate::timer::{get_time_us};
use crate::trap::context::TrapContext;

pub mod context;
pub mod switch;
pub mod tasks;
pub mod pid;
pub mod manager;
pub mod processor;

pub use tasks::*;
pub use context::*;
pub use pid::*;
pub use manager::*;
pub use processor::*;
pub use switch::*;


/*
pub struct TaskManager {
    num_app: usize,
    inner: UPSafeCell<TaskManagerInner>,
}

struct TaskManagerInner {
    tasks: Vec<TaskControlBlock>,
    current_task: usize, // only imply current task, cannot know anything about others.
    timer_snapshot: usize, // snapshot of global timer.
}

impl TaskManager {
    // ========== general modules ==========
    
    fn get_current_task(&self) -> usize {
        let inner = self.inner.exclusive_access();
        inner.current_task
    }

    fn update_current_task(&self, new_cur:usize) {
        let mut inner = self.inner.exclusive_access();
        inner.current_task = new_cur;
    }

    fn get_task_cx_ptr(&self, task_id:usize) -> *mut TaskContext {
        let mut inner = self.inner.exclusive_access();
        &mut inner.tasks[task_id].task_cx as *mut TaskContext
    }

    fn get_current_token(&self) -> usize {
        let inner = self.inner.exclusive_access();
        let current = inner.current_task;
        inner.tasks[current].get_user_token()
    }

    fn get_current_trap_cx(&self) -> &mut TrapContext {
        let inner = self.inner.exclusive_access();
        let current = inner.current_task;
        inner.tasks[current].get_trap_cx()
    }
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

    // ========== task status module ==========

    fn update_task_status(&self, task_id:usize ,status: TaskStatus) {
        let mut inner =self.inner.exclusive_access();
        inner.tasks[task_id].task_status = status;
    }

    fn mark_current_suspended(&self) {
        let cur_task = self.get_current_task();
        // settle kernel time increment
        self.update_time_record(cur_task, "S", self.refresh_global_timer());
        self.update_task_status(cur_task, TaskStatus::Ready);
        trace!("Task {} suspended!", cur_task);
    }

    fn mark_current_exited(&self) {
        let cur_task = self.get_current_task();
        // settle kernel time increment, and count this app
        self.update_time_record(cur_task, "S", self.refresh_global_timer());
        self.update_task_status(cur_task, TaskStatus::Exited);
        let mut inner =self.inner.exclusive_access();
        trace!("Task {} exited!", cur_task);
        
        info!("Task {} total running time: {} us in kernel, {} us in user",
            cur_task, inner.tasks[cur_task].kernel_time , inner.tasks[cur_task].user_time);
        
    }

    // ========== task running modules ==========

    fn run_first_task(&self) -> !{
        //debug!("Task 0 start!");
        println!("=======================================================");
        println!("==========      NOW APPS START RUNNING!      ==========");
        println!("=======================================================");
        let first:usize = 0;
        self.update_task_status(first, TaskStatus::Running);
        let next_task_cx_ptr = self.get_task_cx_ptr(first);
        let mut _unused = TaskContext::zero_init();
        self.refresh_global_timer();
        unsafe {
            __switch(&mut _unused as *mut TaskContext, 
                next_task_cx_ptr);
        }
        panic!("Unreachable in run_first_task!");
    }

    fn run_next_task(&self){
        if let Some(next) = self.find_next_task(){
            let current = self.get_current_task();
            self.update_task_status(next, TaskStatus::Running);
            self.update_current_task(next);
            let current_task_cx_ptr = self.get_task_cx_ptr(current);
            let next_task_cx_ptr = self.get_task_cx_ptr(next);
            trace!("Now task {} is running!", next);
            unsafe {
                __switch(current_task_cx_ptr, next_task_cx_ptr);
                //trace!("Could this be displayed after __switch?");
            }
        } else {
            trace!("All applications completed!");
            // 统计任务切换时间
            trace!("task switch time: {} us", get_switch_time_count());
            panic!("All Applications Completed!");
        }
    }

    fn find_next_task(&self) -> Option<usize> {
        let inner = self.inner.exclusive_access();
        let current = inner.current_task;
        // Then traverse all task, and find out the first whose task status is Ready.
        (current + 1..current + self.num_app + 1)
        .map(|id| id % self.num_app)
        .find(|id| {
            inner.tasks[*id].task_status == TaskStatus::Ready
        })
    }

    // ========== externel usage ==========

    /*
    fn count_syscall_times(&self, syscall_id: usize) {
        let mut inner = self.inner.exclusive_access();
        let current = inner.current_task;
        inner.tasks[current].syscall_times[syscall_id] += 1;
    }

    fn get_task_info(&self, info: *mut TaskInfo) -> isize {
        if info.is_null(){
            println!("Info is invalid!!!");
            return -1;
        }else{
            let inner = self.inner.exclusive_access();
            let current = inner.current_task;
            unsafe {
                *info = TaskInfo {
                    status: inner.tasks[current].task_status,
                    syscall_times: inner.tasks[current].syscall_times,
                    time: inner.tasks[current].kernel_time + inner.tasks[current].user_time,
                };
                return 0;
            }
        }
    }
     */

    fn get_task_info(&self, info: *mut TaskInfo) -> isize {
        0
    }
    
}
 */

lazy_static! {
    pub static ref INITPROC: Arc<TaskControlBlock> = Arc::new(
        TaskControlBlock::new(get_app_data_by_name("ch5b_initproc").unwrap())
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

/*
pub fn count_syscall_times(syscall_id:usize) {
    TASK_MANAGER.count_syscall_times(syscall_id);
}
*/

/*
pub fn get_task_info(info: *mut TaskInfo) -> isize {
    TASK_MANAGER.get_task_info(info)
}

/// Get the current 'Running' task's token.
pub fn current_user_token() -> usize {
    TASK_MANAGER.get_current_token()
}

/// Get current task's TrapContext.
pub fn current_trap_cx() -> &'static mut TrapContext {
    TASK_MANAGER.get_current_trap_cx()
}

*/