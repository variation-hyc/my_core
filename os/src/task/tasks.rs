#![no_std]
use crate::mm::KERNEL_SPACE;
use crate::mm::address::{PhysPageNum, VirtAddr};
use crate::mm::memory_set::{MemorySet, MapPermission, kernel_stack_position};
use crate::task::context::TaskContext;
use crate::trap::{trap_handler, TrapContext};
use crate::{config::*, println};
#[derive(Copy, Clone, PartialEq)]
pub enum TaskStatus {
    UnInit, // 未初始化
    Ready, // 准备运行
    Running, // 正在运行
    Exited, // 已退出
}


pub struct TaskControlBlock {
    pub task_status: TaskStatus,
    pub task_cx: TaskContext,
    pub memory_set: MemorySet, // memory set of this task
    pub trap_cx_ppn: PhysPageNum, // physical page number of trap context in user space
    pub base_size: usize, // size of app data, from 0x0 to user stack bottom
    pub kernel_time: usize,
    pub user_time: usize,
    //pub syscall_times: [u8; MAX_SYSCALL_NUM],
}

impl TaskControlBlock {
    /// get the trap context
    pub fn get_trap_cx(&self) -> &'static mut TrapContext {
        self.trap_cx_ppn.get_mut()
    }
    /// get the user token
    pub fn get_user_token(&self) -> usize {
        self.memory_set.token()
    }

    pub fn new(elf_data: &[u8], app_id: usize) -> Self {
        println!("========== APP ID: {} ==========", app_id);
        let (memory_set, user_sp, entry_point) = MemorySet::from_elf(elf_data);
        let trap_cx_ppn = memory_set
                .translate(VirtAddr::from(TRAP_CONTEXT_BASE).into())
                .unwrap()
                .ppn();
        let task_status = TaskStatus::Ready;
        // map a kernel-stack in kernel space
        let (kernel_stack_bottom, kernel_stack_top) = kernel_stack_position(app_id);
        KERNEL_SPACE.exclusive_access().insert_framed_area(
                kernel_stack_bottom.into(),
                kernel_stack_top.into(),
                MapPermission::R | MapPermission::W,
        );
        let task_control_block = Self {
            task_status,
            task_cx: TaskContext::goto_trap_return(kernel_stack_top),
            memory_set,
            trap_cx_ppn,
            base_size: user_sp,
            kernel_time: 0,
            user_time: 0,
        };
        // prepare TrapContext in user space
        let trap_cx = task_control_block.get_trap_cx();
        *trap_cx = TrapContext::app_init_context(
            entry_point,
            user_sp,
            KERNEL_SPACE.exclusive_access().token(),
            kernel_stack_top,
            trap_handler as usize,
        );
        task_control_block
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TaskInfo{
    pub status: TaskStatus,
    pub syscall_times: [u8; MAX_SYSCALL_NUM],
    pub time: usize, // personal modify, record both kernel_time and user_time.
}

impl TaskInfo {
    pub fn new() -> Self {
        TaskInfo {
            status: TaskStatus::UnInit,
            syscall_times: [0; MAX_SYSCALL_NUM],
            time: 0,
        }
    }
}