#![no_std]
#![no_main]

#[macro_use]
extern crate user_lib;

use user_lib::{get_time, task_info, yield_, TaskInfo, SYSCALL_TASK_INFO};

#[unsafe(no_mangle)]
fn main() -> i32 {
    let mut info = TaskInfo::new();
    let current_timer = get_time();
    let wait_for = current_timer + 3000;
    while get_time() < wait_for {
        yield_();
    }
    task_info(&mut info);
    println!("Running time: {} us", info.time);
    println!("sys_write call times: {}", info.syscall_times[SYSCALL_TASK_INFO]);
    println!("Test sleep OK!");
    0
}
