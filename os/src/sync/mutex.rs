use alloc::{collections::vec_deque::VecDeque, sync::Arc, vec::Vec};

use crate::{sync::UPSafeCell};
use crate::task::{TaskControlBlock, block_current_and_run_next, 
    current_task, wakeup_task, suspend_current_and_run_next};

pub trait Mutex: Sync + Send {
    fn lock(&self);
    fn unlock(&self);
}

/// Spinlock Mutex struct
pub struct MutexSpin {
    locked: UPSafeCell<bool>,
}

impl MutexSpin {
    /// Create a new spinlock mutex
    pub fn new() -> Self {
        Self {
            locked: unsafe { UPSafeCell::new(false) },
        }
    }
}

impl Mutex for MutexSpin {
    /// Lock the spinlock mutex
    fn lock(&self) {
        loop {
            let mut locked = self.locked.exclusive_access();
            if *locked {
                drop(locked);
                suspend_current_and_run_next();
                continue;
            } else {
                *locked = true;
                return;
            }
        }
    }

    fn unlock(&self) {
        let mut locked = self.locked.exclusive_access();
        *locked = false;
    }
}



pub struct MutexBlocking {
    inner: UPSafeCell<MutexBlockingInner>,
}

pub struct MutexBlockingInner {
    locked: bool,
    wait_queue: VecDeque<Arc<TaskControlBlock>>,
}

impl MutexBlocking {
    pub fn new() -> Self {
        Self {
            inner: unsafe {
                UPSafeCell::new(MutexBlockingInner{
                    locked: false,
                    wait_queue: VecDeque::new(),
                })
            }
        }
    }
}

impl Mutex for MutexBlocking {
    fn lock(&self) {
        let mut inner = self.inner.exclusive_access();
        // if not locked, require lock.
        if !inner.locked {
            inner.locked = true;
        } else {
            let task = current_task().unwrap();
            inner.wait_queue.push_back(task);
            drop(inner);
            block_current_and_run_next();
        }
    }

    fn unlock(&self) {
        let mut inner = self.inner.exclusive_access();
        assert!(inner.locked);
        if let Some(waiting_task) = inner.wait_queue.pop_front() {
            wakeup_task(waiting_task);
        } else {
            inner.locked = false;
        }
    }
}