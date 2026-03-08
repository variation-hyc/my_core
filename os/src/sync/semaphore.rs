use alloc::{collections::vec_deque::VecDeque, sync::Arc};

use crate::{sync::UPSafeCell, task::{TaskControlBlock, block_current_and_run_next, current_task, wakeup_task}};

pub struct Semaphore {
    inner: UPSafeCell<SemaphoreInner>,
}

pub struct SemaphoreInner {
    pub count: isize,
    pub wait_queue: VecDeque<Arc<TaskControlBlock>>,
}

impl Semaphore {

    pub fn new(res_count: usize) -> Self {
        Self {
            inner: unsafe {
                UPSafeCell::new(SemaphoreInner{
                    count: res_count as isize,
                    wait_queue: VecDeque::new(),
                })
            }
        }
    }

    /// Release a resource.
    /// If there is waiting task(i.e. count < 0), then wake it up.
    pub fn up(&self) {
        let mut inner = self.inner.exclusive_access();
        inner.count += 1;
        if inner.count <= 0 {
            let task = inner.wait_queue.pop_front().unwrap();
            wakeup_task(task);
        }
    }

    /// Aquire a resource.
    /// If there is no enough resource, block current task.
    pub fn down(&self) {
        let mut inner = self.inner.exclusive_access();
        inner.count -= 1;
        if inner.count <= -1 {
            inner.wait_queue.push_back(current_task().unwrap());
            drop(inner);
            block_current_and_run_next();
        }
    }
}
