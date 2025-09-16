#![no_std]
pub mod context;
pub mod switch;
pub mod tasks;


use core::{task, time};
use alloc::vec::Vec;
use log::*;
use lazy_static::lazy_static;
use riscv::register::{scause::*};

use crate::mm::*;
use crate::sync::up::UPSafeCell;
use crate::{config, println};
use crate::loader::{get_num_app, get_app_data};
use crate::timer::{get_time_us};
use crate::trap::context::TrapContext;
use tasks::{TaskControlBlock, TaskStatus, TaskInfo};
use context::{TaskContext};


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

/// create an only-one static TaskManager
lazy_static! {
    /// a `TaskManager` global instance through lazy_static!
    pub static ref TASK_MANAGER: TaskManager = {
        println!("init TASK_MANAGER");
        let num_app = get_num_app();
        println!("num_app = {}", num_app);
        let mut tasks: Vec<TaskControlBlock> = Vec::new();
        for i in 0..num_app {
            tasks.push(TaskControlBlock::new(get_app_data(i), i));
        }
        TaskManager {
            num_app,
            inner: unsafe {
                UPSafeCell::new(TaskManagerInner {
                    tasks,
                    current_task: 0,
                    timer_snapshot: 0,
                })
            },
        }
    };
}

pub fn suspend_current_and_run_next() {
    mark_current_suspended();
    run_next_task();
}

pub fn exit_current_and_run_next() {
    mark_current_exited();
    run_next_task();
}

pub fn run_first_task() {
    TASK_MANAGER.run_first_task();
}

fn mark_current_suspended() {
    TASK_MANAGER.mark_current_suspended();
}

fn mark_current_exited() {
    TASK_MANAGER.mark_current_exited();
}

fn run_next_task() {
    TASK_MANAGER.run_next_task();
}

pub fn kernel_time_start(){
    TASK_MANAGER.kernel_time_start();
}

pub fn kernel_time_end(){
    TASK_MANAGER.kernel_time_end();
}

pub fn get_current_task()->usize{
    TASK_MANAGER.get_current_task()
}

/// 切换的开始时间
static mut SWITCH_TIME_START: usize = 0;
/// 切换的总时间
static mut SWITCH_TIME_COUNT: usize = 0;

unsafe fn __switch(current_task_cx_ptr: *mut TaskContext, next_task_cx_ptr: *const TaskContext) {
    unsafe {SWITCH_TIME_START = get_time_us();}
    unsafe {switch::__switch(current_task_cx_ptr, next_task_cx_ptr);}
    unsafe {SWITCH_TIME_COUNT += get_time_us() - SWITCH_TIME_START;}
}

fn get_switch_time_count() -> usize {
    unsafe { SWITCH_TIME_COUNT }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn switch_cost(cx: usize) -> usize {
    //trace!("Now we are in switch_cost!");
    unsafe {SWITCH_TIME_COUNT += get_time_us() - SWITCH_TIME_START;}
    cx
}

/*
pub fn count_syscall_times(syscall_id:usize) {
    TASK_MANAGER.count_syscall_times(syscall_id);
}
*/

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

/// Do mmap for current task.
pub fn current_task_mmap(start_vpn: VirtPageNum, end_vpn: VirtPageNum, map_perm: MapPermission) -> Result<(), usize> {
    let mut inner = TASK_MANAGER.inner.exclusive_access();
    let cur = inner.current_task;
    inner.tasks[cur].memory_set.mmap(start_vpn, end_vpn, map_perm)
}

/// Do munmap for current task.
pub fn current_task_munmap(start_vpn: VirtPageNum, end_vpn: VirtPageNum) -> Result<(), ()> {
    let mut inner = TASK_MANAGER.inner.exclusive_access();
    let cur = inner.current_task;
    inner.tasks[cur].memory_set.munmap(start_vpn, end_vpn)
}

/// Handle current task's page fault.
pub fn current_task_page_fault_handler(va: VirtAddr, cause: Scause) -> Result<(), ()> {
    let mut inner = TASK_MANAGER.inner.exclusive_access();
    let cur = inner.current_task;
    inner.tasks[cur].memory_set.page_fault_handler(va, cause)
}