#![no_std]
pub mod context;
pub mod switch;
pub mod tasks;


use core::{task, time};

use lazy_static::lazy_static;
use crate::sync::up::UPSafeCell;
use crate::{config::*, println};
use crate::loader::{get_num_app, init_app_cx};
use crate::timer::{get_time_us};
use crate::trap::context::TrapContext;
use log::*;
use tasks::{TaskControlBlock, TaskStatus};
use context::{TaskContext};


pub struct TaskManager {
    num_app: usize,
    inner: UPSafeCell<TaskManagerInner>,
}

struct TaskManagerInner {
    tasks: [TaskControlBlock; MAX_APP_NUM],
    current_task: usize, // only imply current task, cannot know anything about others.
    timer_snapshot: usize, // snapshot of global timer.
}

impl TaskManagerInner {
    fn refresh_global_timer(&mut self) -> usize{
        let increment = get_time_us() - self.timer_snapshot;
        self.timer_snapshot = get_time_us();
        increment
    }
}

impl TaskManager {
    fn mark_current_suspended(&self) {
        let mut inner =self.inner.exclusive_access();
        let cur_task = inner.current_task;
        // settle kernel time increment
        inner.tasks[cur_task].kernel_time += inner.refresh_global_timer();
        inner.tasks[cur_task].task_status = TaskStatus::Ready;
        debug!("Task {} suspended!", cur_task);
    }

    fn mark_current_exited(&self) {
        let mut inner = self.inner.exclusive_access();
        let cur_task = inner.current_task;
        // settle kernel time increment, and count this app
        inner.tasks[cur_task].kernel_time += inner.refresh_global_timer();
        info!("Task {} total running time: {} us in kernel, {} us in user",
            cur_task, inner.tasks[cur_task].kernel_time , inner.tasks[cur_task].user_time);
        inner.tasks[cur_task].task_status = TaskStatus::Exited;
        debug!("Task {} exited!", cur_task);
    }

    fn run_first_task(&self) -> !{
        let mut inner = TASK_MANAGER.inner.exclusive_access();
        let task0 = &mut inner.tasks[0];
        task0.task_status = TaskStatus::Running;
        let next_task_cx_ptr = &task0.task_cx as *const TaskContext;
        inner.refresh_global_timer();
        drop(inner);
        let mut _unused = TaskContext::zero_init();
        debug!("Now task 0 is running!");
        unsafe {
            __switch(&mut _unused as *mut TaskContext, 
                next_task_cx_ptr);
        }
        panic!("Unreachable in run_first_task!");
    }

    fn run_next_task(&self){
        if let Some(next) = self.find_next_task(){
            let mut inner = self.inner.exclusive_access();
            let current = inner.current_task;
            inner.tasks[next].task_status = TaskStatus::Running;
            inner.current_task = next;
            let current_task_cx_ptr = &mut inner.tasks[current].task_cx as *mut TaskContext;
            let next_task_cx_ptr = & inner.tasks[next].task_cx as *const TaskContext;
            drop(inner);
            debug!("Now task {} is running!", current);
            unsafe {
                __switch(current_task_cx_ptr, next_task_cx_ptr);
                trace!("Could this be displayed after __switch?");
            }
        } else {
            info!("All applications completed!");
            // 统计任务切换时间
            info!("task switch time: {} us", get_switch_time_count());
            panic!("All Applications Completed!");
        }
    }

    fn find_next_task(&self) -> Option<usize> {
        let inner = self.inner.exclusive_access();
        let current = inner.current_task;
        // Then traverse all other task, and find out the first whose task status is Ready.
        (current + 1..current + self.num_app + 1)
        .map(|id| id % self.num_app)
        .find(|id| {
            inner.tasks[*id].task_status == TaskStatus::Ready
        })
    }

    /*
    fn get_current_task(&self) -> usize{
        let mut inner = self.inner.exclusive_access();
        inner.current_task
    }
     */

    /*
    fn update_time_record(&self, id:usize, mode:&str, time_passed: usize) {// update kernel time or user time of task $id.
        debug!("now updating!");
        let mut inner = self.inner.exclusive_access();
        match mode {
            "S" => {inner.tasks[id].kernel_time += time_passed;},
            "U" => {inner.tasks[id].user_time += time_passed;},
            _ => {panic!("Not a valid mode!");},
        }
    }
     */

    fn kernel_time_start(&self){// count user time
        let mut inner = self.inner.exclusive_access();
        let current = inner.current_task;
        inner.tasks[current].user_time += inner.refresh_global_timer();
    }

    fn kernel_time_end(&self){// count kernel time
        let mut inner = self.inner.exclusive_access();
        let current = inner.current_task;
        inner.tasks[current].kernel_time += inner.refresh_global_timer();
    }
}

lazy_static! {
    pub static ref TASK_MANAGER: TaskManager = {
        let num_app = get_num_app();
        let mut tasks = [
            TaskControlBlock {
                task_cx: TaskContext::zero_init(),
                task_status: TaskStatus::UnInit,
                kernel_time: 0,
                user_time: 0,
            };
            MAX_APP_NUM
        ];
        for i in 0..num_app {
            tasks[i].task_cx = TaskContext::goto_restore(init_app_cx(i));
            tasks[i].task_status = TaskStatus::Ready;
        }
        TaskManager {
            num_app,
            inner: unsafe { UPSafeCell::new(TaskManagerInner {
                tasks,
                current_task: 0,
                timer_snapshot: get_time_us(),
            })},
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