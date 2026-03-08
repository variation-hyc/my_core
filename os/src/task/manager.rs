//! Implementation of [`TaskManager`]
//!
//! It is only used to manage processes and schedule process based on ready queue.
//! Other CPU process monitoring functions are in Processor.
use core::cmp::Ordering;
use alloc::collections::btree_map::BTreeMap;
use alloc::{collections::vec_deque::VecDeque, collections::BTreeSet, sync::Arc};
use lazy_static::*;

use crate::task::TaskControlBlock;
use crate::task::process::{ProcessControlBlock};
use crate::task::TaskStatus;
use crate::sync::up::UPSafeCell;

pub const BIG_STRIDE: usize = 4096;

pub struct SchedEntity {
    pub priority: usize,
    pub stride: usize,
}

struct SchedWrapper(Arc<TaskControlBlock>);

pub struct TaskManager {
   ready_set: BTreeSet<SchedWrapper>, 
   stop_task: Option<Arc<TaskControlBlock>>,
}

impl TaskManager {
    pub fn new() -> Self {
        Self { 
            ready_set: BTreeSet::new(), 
            stop_task: None,
        }
    }

    pub fn add(&mut self, task: Arc<TaskControlBlock>) {
        self.ready_set.insert(SchedWrapper(task));
    }

    pub fn fetch(&mut self) -> Option<Arc<TaskControlBlock>> {
        if let Some(wrapper) = self.ready_set.pop_first() {
            let mut inner = wrapper.0.inner_exclusive_access();
            inner.sched_action();
            drop(inner);
            Some(wrapper.0)
        } else {
            None
        }
    }

    /// add task to `stop_task`.
    pub fn add_stop(&mut self, task: Arc<TaskControlBlock>) {
        // in single core situation, we could simple replace the old one.
        // Because that the old one is completely stopped, not using the 
        // kernel stack anymore.
        self.stop_task = Some(task);
    }

}

impl SchedEntity {
    pub fn new() -> Self {
        Self {
            priority: 16,
            stride: 0,
        }
    }
}

impl Ord for SchedWrapper {
    fn cmp(&self, other: &Self) -> Ordering {
        if Arc::ptr_eq(&self.0, &other.0) {
            return Ordering::Equal;
        }
        let inner = self.0.inner_exclusive_access();
        let other_inner = other.0.inner_exclusive_access();
        let stride = inner.sched_entity.stride;
        let other_stride = other_inner.sched_entity.stride;
        match stride.cmp(&other_stride) {
            Ordering::Equal => {
                (self.0.as_ref() as *const TaskControlBlock as usize)
                    .cmp(&(other.0.as_ref() as *const TaskControlBlock as usize))
            }
            other_ordering => other_ordering,
        }
    }
}

impl PartialOrd for SchedWrapper {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for SchedWrapper {
    fn eq(&self, other: &Self) -> bool {
        // 使用 Arc::ptr_eq 来判断两个 Arc 是否指向同一个内存分配。
        // 这就是“实例是否一样”的精确定义。
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for SchedWrapper {}
 

lazy_static! {
    pub static ref TASK_MANAGER: UPSafeCell<TaskManager> = unsafe {
        UPSafeCell::new(TaskManager::new())
    };

    pub static ref PID2PCB: UPSafeCell<BTreeMap<usize, Arc<ProcessControlBlock>>> = 
        unsafe {UPSafeCell::new(BTreeMap::new())};
}


//  ******************************** Task Management ******************************** //

/// push a task to ready queue.
pub fn add_task(task: Arc<TaskControlBlock>) {
    TASK_MANAGER.exclusive_access().add(task);
}

/// add task to stopping task status.
pub fn add_stopping_task(task: Arc<TaskControlBlock>) {
    TASK_MANAGER.exclusive_access().add_stop(task);
}

pub fn remove_task(task: Arc<TaskControlBlock>) {
    // TODO
}

/// fetch a task from ready queue.
pub fn fetch_task() -> Option<Arc<TaskControlBlock>> {
    TASK_MANAGER.exclusive_access().fetch()
}

pub fn wakeup_task(task: Arc<TaskControlBlock>) {
    let mut task_inner = task.inner_exclusive_access();
    task_inner.task_status = TaskStatus::Ready;
    drop(task_inner);
    add_task(task);
}

// ******************** map between `pid` and `process` ************************* //

pub fn pid2proc(pid: usize) -> Option<Arc<ProcessControlBlock>> {
    let map = PID2PCB.exclusive_access();
    map.get(&pid).map(Arc::clone)
}

pub fn insert_into_pid2process(pid: usize, process: Arc<ProcessControlBlock>) {
    PID2PCB.exclusive_access().insert(pid, process);
}

/// called by exit_current_and_run_next
pub fn remove_from_pid2proc(pid: usize) {
    let mut map = PID2PCB.exclusive_access();
    if map.remove(&pid).is_none() {
        panic!("can not find pid {} in pid2task", pid);
    }
}


