#![no_std]
use core::cell::RefMut;
use core::iter::empty;
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::task;
use alloc::vec;
use alloc::vec::{Vec};

use crate::mm::{KERNEL_SPACE, translated_refmut};
use crate::mm::address::{PhysPageNum, VirtAddr};
use crate::mm::memory_set::{MemorySet, MapPermission};
use crate::sync::up::UPSafeCell;
use crate::task::{TaskUserRes, kstack_alloc};
use crate::task::mail::MailBox;
use super::{pid_alloc, KernelStack, PidHandle, TaskContext, SchedEntity};
use crate::trap::{trap_handler, TrapContext};
use crate::{config::*, println};
use crate::fs::{File, Stdin, Stdout};
use crate::task::signal::{MAX_SIG, SignalFlags};
use crate::task::action::SignalActions;
use crate::task::process::{ProcessControlBlock};
use crate::task::manager::BIG_STRIDE;

#[derive(Copy, Clone, PartialEq)]
pub enum TaskStatus {
    // Uninitialized.
    UnInit,
    // Ready to run.
    Ready,
    // Running.
    Running,
    // Blocked.
    Blocked,
    Exited,
    // Wait parent to recycle.
    Zombie,
}


pub struct TaskControlBlock {
    // immutable
    pub process: Weak<ProcessControlBlock>, 
    // kernel stack corresponding to its process.
    pub kstack: KernelStack,
    // mutable
    inner: UPSafeCell<TaskControlBlockInner>,
}

/// Mutable inner of a TCB.
pub struct TaskControlBlockInner {
    // resource with tid, user stack base and corresponding process in it.
    pub res: Option<TaskUserRes>,
    // trap context's physical page table.
    pub trap_ctx_ppn: PhysPageNum,
    // task context.
    pub task_cx: TaskContext,
    // task status.
    pub task_status: TaskStatus,
    // exit code.
    pub exit_code: Option<i32>,
    // scheduling entity.
    pub sched_entity: SchedEntity,
}

impl TaskControlBlock {
    pub fn inner_exclusive_access(&self) -> RefMut<'_, TaskControlBlockInner> {
        self.inner.exclusive_access()
    }

    /// Create a new thread entity, by using user stack base, belonging process,
    /// and `alloc_usr_res`.
    pub fn new(
        process: Arc<ProcessControlBlock>,
        ustack_base: usize,
        alloc_usr_res: bool,
    ) -> Self {
        let res = TaskUserRes::new(
            Arc::clone(&process),
            ustack_base,
            alloc_usr_res);
        let trap_ctx_ppn = res.trap_ctx_ppn();
        let kstack = kstack_alloc();
        Self {
            process: Arc::downgrade(&process),
            inner: unsafe {
                UPSafeCell::new(TaskControlBlockInner {
                    res: Some(res),
                    trap_ctx_ppn,
                    task_cx: TaskContext::goto_trap_return(kstack.get_top()),
                    task_status: TaskStatus::Ready,
                    exit_code: Some(0),
                    sched_entity: SchedEntity::new(),
                })
            },
            kstack,
        }
    }
}

impl TaskControlBlockInner {
    /// get the trap context
    pub fn get_trap_cx(&self) -> &'static mut TrapContext {
        self.trap_ctx_ppn.get_mut()
    }

    /// get task status
    fn get_status(&self) -> TaskStatus {
        self.task_status
    }

    pub fn is_zombie(&self) -> bool {
        self.task_status == TaskStatus::Zombie
    }

    pub fn sched_action(&mut self) {
        self.sched_entity.stride += BIG_STRIDE / self.sched_entity.priority;
    }

    pub fn set_priority(&mut self, prio: isize) -> isize {
        if prio >= 2 {
            self.sched_entity.priority = prio as usize;
            prio
        } else {
            -1
        }
    }
    
}

/*
 */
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