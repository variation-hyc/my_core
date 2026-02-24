use core::cmp::Ordering;
use alloc::collections::btree_map::BTreeMap;
use alloc::{collections::vec_deque::VecDeque, collections::BTreeSet, sync::Arc};
use lazy_static::*;

use crate::task::TaskControlBlock;
use crate::sync::up::UPSafeCell;

const BIG_STRIDE: usize = 4096;

pub struct SchedEntity {
    pub priority: usize,
    stride: usize,
}

struct SchedWrapper(Arc<TaskControlBlock>);

pub struct TaskManager {
   ready_set: BTreeSet<SchedWrapper>, 
}

impl TaskManager {
    pub fn new() -> Self {
        Self { ready_set: BTreeSet::new(), }
    }

    pub fn add(&mut self, task: Arc<TaskControlBlock>) {
        self.ready_set.insert(SchedWrapper(task));
    }

    pub fn fetch(&mut self) -> Option<Arc<TaskControlBlock>> {
        if let Some(wrapper) = self.ready_set.pop_first() {
            let mut inner = wrapper.0.inner_exclusive_access();
            inner.sched_entity.stride += BIG_STRIDE / inner.sched_entity.priority;
            drop(inner);
            Some(wrapper.0)
        } else {
            None
        }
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

    pub static ref PID2TCB: UPSafeCell<BTreeMap<usize, Arc<TaskControlBlock>>> = 
        unsafe {UPSafeCell::new(BTreeMap::new())};
}

/// push a task to ready queue.
pub fn add_task(task: Arc<TaskControlBlock>) {
    PID2TCB.exclusive_access().insert(task.get_pid(), Arc::clone(&task));
    TASK_MANAGER.exclusive_access().add(task);
}

pub fn fetch_task() -> Option<Arc<TaskControlBlock>> {
    TASK_MANAGER.exclusive_access().fetch()
}

pub fn pid2task(pid: usize) -> Option<Arc<TaskControlBlock>> {
    let map = PID2TCB.exclusive_access();
    map.get(&pid).map(Arc::clone)
}

/// called by exit_current_and_run_next
pub fn remove_from_pid2task(pid: usize) {
    let mut map = PID2TCB.exclusive_access();
    if map.remove(&pid).is_none() {
        panic!("can not find pid {} in pid2task", pid);
    }
}


