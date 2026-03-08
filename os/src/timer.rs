use alloc::sync::Arc;
use lazy_static::lazy_static;
use riscv::register::time;
use crate::config::CLOCK_FREQ;
use crate::sbi::set_timer;
use crate::sync::UPSafeCell;
use crate::task::{TaskControlBlock, wakeup_task};
use core::cmp::Ordering;
use alloc::collections::BinaryHeap;

#[inline(always)]
pub fn get_time() -> usize {
    time::read()
}

const TICKS_PER_SEC: usize = 1000;
pub fn set_next_trigger(){
    set_timer(get_time() + CLOCK_FREQ / TICKS_PER_SEC);
}

const MICRO_PER_SEC: usize = 1_000_000;
pub fn get_time_us() -> usize {
    time::read() / (CLOCK_FREQ / MICRO_PER_SEC)
}

const MSEC_PER_SEC: usize = 1000;
pub fn get_time_ms() -> usize {
    time::read() / (CLOCK_FREQ / MSEC_PER_SEC)
}

pub struct TimerCondVar {
    pub expire_ms: usize,
    pub task: Arc<TaskControlBlock>,
}

impl PartialEq for TimerCondVar {
    fn eq(&self, other: &Self) -> bool {
        self.expire_ms == other.expire_ms
    }
}
impl Eq for TimerCondVar {}
impl PartialOrd for TimerCondVar {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        let a = -(self.expire_ms as isize);
        let b = -(other.expire_ms as isize);
        Some(a.cmp(&b))
    }
}
impl Ord for TimerCondVar {
    fn cmp(&self, other: &Self) -> Ordering {
        self.partial_cmp(other).unwrap()
    }
}

lazy_static! {
    static ref TIMERS: UPSafeCell<BinaryHeap<TimerCondVar>> = 
        unsafe {UPSafeCell::new(BinaryHeap::new())};
}

/// Add a new timer into `TIMERS`. 
pub fn add_timer(expire_ms: usize, task: Arc<TaskControlBlock>) {
    let new_timer = TimerCondVar {
        expire_ms,
        task,
    };
    TIMERS.exclusive_access().push(new_timer);
}

/// check `TIMERS`, and if the first one(smallest one) expired, pop it out, 
/// and wake up the task. Called by 
pub fn check_timer() {
    let cur_ms = get_time_ms();
    let mut timers = TIMERS.exclusive_access();
    if let Some(timer) = timers.peek() {
        if timer.expire_ms <= cur_ms {
            let task = Arc::clone(&timer.task);
            wakeup_task(task);
            timers.pop();
        }
    }
}

/// remove timer of `task`
pub fn remove_timer(task: Arc<TaskControlBlock>) {
    let mut timers = TIMERS.exclusive_access();
    let mut temp: BinaryHeap<TimerCondVar> = BinaryHeap::new();
    for condvar in timers.drain() {
        if Arc::as_ptr(&task) != Arc::as_ptr(&condvar.task) {
            temp.push(condvar);
        }
    }
    timers.clear();
    timers.append(&mut temp);
}