#![no_std]
use crate::task::context::TaskContext;
use crate::config;
#[derive(Copy, Clone, PartialEq)]
pub enum TaskStatus {
    UnInit, // 未初始化
    Ready, // 准备运行
    Running, // 正在运行
    Exited, // 已退出
}

#[derive(Copy, Clone)]
pub struct TaskControlBlock {
    pub task_status: TaskStatus,
    pub task_cx: TaskContext,
    pub kernel_time: usize,
    pub user_time: usize,
    pub running_time: usize,
    pub syscall_times: [u8; config::MAX_SYSCALL_NUM],
}

impl TaskControlBlock {
    pub fn new() -> Self {
        Self {
            task_cx: TaskContext::zero_init(),
            task_status: TaskStatus::UnInit,
            kernel_time: 0,
            user_time: 0,
            running_time: 0,
            syscall_times: [0; config::MAX_SYSCALL_NUM],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TaskInfo{
    pub status: TaskStatus,
    pub syscall_times: [u8; config::MAX_SYSCALL_NUM],
    pub time: usize, // personal modify, record both kernel_time and user_time.
}

impl TaskInfo {
    pub fn new() -> Self {
        TaskInfo {
            status: TaskStatus::UnInit,
            syscall_times: [0; config::MAX_SYSCALL_NUM],
            time: 0,
        }
    }
}