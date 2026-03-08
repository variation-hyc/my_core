use alloc::sync::Arc;
use log::*;

use crate::{
    sync::{Condvar, Semaphore, Mutex, mutex::{MutexBlocking, MutexSpin}},
    syscall::sys_get_time, 
    task::{TaskControlBlock, block_current_and_run_next, current_process, current_task}, 
    timer::{TimerCondVar, get_time_ms, add_timer}};


/// task gets blocked for `sleep_ms`.
pub fn sys_sleep(sleep_ms: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_sleep",
        current_task().unwrap().process.upgrade().unwrap().get_pid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let expire_ms = get_time_ms() + sleep_ms;
    add_timer(expire_ms, current_task().unwrap());
    block_current_and_run_next();
    0
}

/// create a mutex lock. If `blocking` is true,
/// use blocking mutex. Otherwise, use spin mutex.
/// Return allocated id in current process's `mutex_list`.
pub fn sys_mutex_create(blocking: bool) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_mutex_create",
        current_task().unwrap().process.upgrade().unwrap().get_pid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let new_mutex: Option<Arc<dyn Mutex>> = if !blocking {
        Some(Arc::new(MutexSpin::new()))
    } else {
        Some(Arc::new(MutexBlocking::new()))
    };
    let proc = current_process().unwrap();
    let mut proc_inner = proc.inner_exclusive_access();
    // find None and replace or push.
    if let Some(id) = proc_inner.mutex_list.iter().enumerate()
        .find(|(_, item)| item.is_none() )
        .map(|(id, _)| id) 
    {
        proc_inner.mutex_list[id] = new_mutex;
        id as isize
    } else {
        proc_inner.mutex_list.push(new_mutex);
        proc_inner.mutex_list.len() as isize - 1
    }
}

/// lock `mutex_id` th mutex in current process's mutex list.
/// if the `mutex_id` is invalid, return -1. Otherwise, return 0.
pub fn sys_mutex_lock(mutex_id: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_mutex_unlock",
        current_task().unwrap().process.upgrade().unwrap().get_pid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let proc = current_process().unwrap();
    let proc_inner = proc.inner_exclusive_access();
    // invalid.
    if mutex_id >= proc_inner.mutex_list.len()
        || proc_inner.mutex_list[mutex_id].is_none() 
    {
        -1
    } else {
        let tar = Arc::clone(proc_inner.mutex_list[mutex_id].as_ref().unwrap());
        drop(proc_inner);
        drop(proc);
        tar.lock();
        0
    }
}

pub fn sys_mutex_unlock(mutex_id: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_mutex_unlock",
        current_task().unwrap().process.upgrade().unwrap().get_pid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let proc = current_process().unwrap();
    let proc_inner = proc.inner_exclusive_access();
        // invalid.
    if mutex_id >= proc_inner.mutex_list.len()
        || proc_inner.mutex_list[mutex_id].is_none() 
    {
        -1
    } else {
        let tar = Arc::clone(proc_inner.mutex_list[mutex_id].as_ref().unwrap());
        drop(proc_inner);
        drop(proc);
        tar.unlock();
        0
    }
}

/// Create a new sempaphore.
pub fn sys_semaphore_create(res_count: usize) -> isize {
    let new_sem = Arc::new(Semaphore::new(res_count));
    let proc = current_process().unwrap();
    let mut proc_inner = proc.inner_exclusive_access();
    if let Some(id) = proc_inner.semaphore_list.iter().enumerate()
        .find(|(_, item)|{item.is_none()})
        .map(|(id, _)| id) 
    {
        proc_inner.semaphore_list[id] = Some(new_sem);
        id as isize
    } else {
        proc_inner.semaphore_list.push(Some(new_sem));
        proc_inner.semaphore_list.len() as isize - 1
    }
}

/// Release a resource.
pub fn sys_semaphore_up(sem_id: usize) -> isize {
    let process = current_process().unwrap();
    let process_inner = process.inner_exclusive_access();
    let sem = Arc::clone(process_inner.semaphore_list[sem_id].as_ref().unwrap());
    drop(process_inner);
    sem.up();
    0
}

/// Aquire a resource.
pub fn sys_semaphore_down(sem_id: usize) -> isize {
    let process = current_process().unwrap();
    let process_inner = process.inner_exclusive_access();
    let sem = Arc::clone(process_inner.semaphore_list[sem_id].as_ref().unwrap());
    drop(process_inner);
    sem.down();
    0
}

/// Create a conditional variable.
pub fn sys_condvar_create() -> isize {
    let process = current_process().unwrap();
    let mut process_inner = process.inner_exclusive_access();
    let id = if let Some(id) = process_inner
        .condvar_list
        .iter()
        .enumerate()
        .find(|(_, item)| item.is_none())
        .map(|(id, _)| id)
    {
        process_inner.condvar_list[id] = Some(Arc::new(Condvar::new()));
        id
    } else {
        process_inner
            .condvar_list
            .push(Some(Arc::new(Condvar::new())));
        process_inner.condvar_list.len() - 1
    };
    id as isize
}

/// condvar signal syscall.
/// wake up a waiting task on condvar.
pub fn sys_condvar_signal(condvar_id: usize) -> isize {
    let process = current_process().unwrap();
    let process_inner = process.inner_exclusive_access();
    let condvar = Arc::clone(process_inner.condvar_list[condvar_id].as_ref().unwrap());
    drop(process_inner);
    condvar.signal();
    0
}

/// condvar wait syscall
/// release the lock which current task holds.
/// Then block current task.
pub fn sys_condvar_wait(condvar_id: usize, mutex_id: usize) -> isize {
    let process = current_process().unwrap();
    let process_inner = process.inner_exclusive_access();
    let condvar = Arc::clone(process_inner.condvar_list[condvar_id].as_ref().unwrap());
    let mutex = Arc::clone(process_inner.mutex_list[mutex_id].as_ref().unwrap());
    drop(process_inner);
    condvar.wait(mutex);
    0
}