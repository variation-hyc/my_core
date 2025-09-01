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
}

impl TaskControlBlock {
    pub fn new() -> Self {
        Self {
            task_cx: TaskContext::zero_init(),
            task_status: TaskStatus::UnInit,
            kernel_time: 0,
            user_time: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub struct TaskInfo{
    pub id: usize,
    pub status: TaskStatus,
    pub call: [SyscallInfo; config::MAX_SYSCALL_NUM],
    pub time: (usize, usize), // personal modify, record both kernel_time and user_time.
}

impl TaskInfo{
    pub fn new() -> Self{
        let mut call = [SyscallInfo{syscall_id:0, times:0}; config::MAX_SYSCALL_NUM];
        for i in 0..config::MAX_SYSCALL_NUM {
            call[i].syscall_id = i;
        }
        Self {
            id: 0,
            status: TaskStatus::UnInit,
            call,
            time: (0, 0),
        }
    }

    pub fn update_time(){
        
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SyscallInfo {
    syscall_id: usize,
    times: usize
}