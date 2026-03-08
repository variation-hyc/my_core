use alloc::sync::Arc;
use log::*;

use crate::trap::trap_handler;
use crate::{mm::KERNEL_SPACE, task::{TaskControlBlock, add_task, current_task}, trap::TrapContext};


pub fn sys_thread_create(entry: usize, arg: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_thread_create",
        current_task().unwrap().process.upgrade().unwrap().get_pid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let task = current_task().unwrap();
    let proc = task.process.upgrade().unwrap();
    // create a new thread.
    let new_tcb = Arc::new(TaskControlBlock::new(
        Arc::clone(&proc),
        task.inner_exclusive_access().res.as_ref().unwrap().ustack_base,
        true,
    ));
    add_task(Arc::clone(&new_tcb));
    let new_task_inner = new_tcb.inner_exclusive_access();
    let new_task_res = new_task_inner.res.as_ref().unwrap();
    let new_task_tid = new_task_res.tid;
    let mut proc_inner = proc.inner_exclusive_access();
    //proc_inner.tasks.push(Some(Arc::clone(&new_tcb)));
    let mut task_vec = &mut proc_inner.tasks;
    while task_vec.len() < new_task_tid + 1{
        task_vec.push(None);
    }
    task_vec[new_task_tid] = Some(Arc::clone(&new_tcb));
    // set new task's trap context.
    let new_trap_ctx = new_task_inner.get_trap_cx();
    *new_trap_ctx = TrapContext::app_init_context(
        entry,
        new_task_res.ustack_top(), 
        KERNEL_SPACE.exclusive_access().token(), 
        new_tcb.kstack.get_top(), 
        trap_handler as usize,
    );
    (*new_trap_ctx).x[10] = arg;
    new_task_tid as isize
}

/// thread does not exsit, return -1,
/// thread has not exited yet, return -2,
/// otherwise, clear tcb and return thread's exit code.
/// TODO: check correctness.
pub fn sys_waittid(tid: usize) -> isize {
    let task = current_task().unwrap();
    // a thread can not wait itself.
    if tid == task.inner_exclusive_access().res.as_ref().unwrap().tid {
        return -1;
    }
    let proc = task.process.upgrade().unwrap();
    let mut proc_inner = proc.inner_exclusive_access();
    if tid >= proc_inner.tasks.len() {
        return -1;
    }
    if proc_inner.tasks[tid].is_none() {
        return -1;
    }
    let tar_tcb = proc_inner.tasks[tid].as_ref().unwrap();
    if !tar_tcb.inner_exclusive_access().is_zombie() {
        return -2;
    }
    let exit_code = tar_tcb.inner_exclusive_access().exit_code.unwrap();
    proc_inner.tasks[tid] = None;
    exit_code as isize
}