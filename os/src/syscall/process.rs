use crate::println;
use crate::task::tasks::TaskInfo;
use crate::task::{suspend_current_and_run_next, exit_current_and_run_next, get_task_info};
use crate::timer::get_time_us;

pub fn sys_exit(xstate: i32) -> ! {
    println!("[kernel] Application exited with code {}", xstate);
    exit_current_and_run_next();
    panic!("Unreachable in sys_exit!");
}

pub fn sys_yield() -> isize {
    suspend_current_and_run_next();
    0
}

pub fn sys_get_time() -> isize {
    get_time_us() as isize
}

pub fn sys_task_info(info: *mut TaskInfo) -> isize {
    get_task_info(info)
}