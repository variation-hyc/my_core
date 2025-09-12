use crate::println;
use crate::task::tasks::TaskInfo;
use crate::task::*;
use crate::mm::{PageTable, MapArea, MapType, MapPermission, copy_data_to_user, translated_byte_buffer};
use crate::timer::get_time_us;
use core::slice;
use log::*;

#[repr(C)]
#[derive(Debug)]
pub struct TimeVal {
    pub sec: usize,
    pub usec: usize,
}

pub fn sys_exit(xstate: i32) -> ! {
    println!("[kernel] Application exited with code {}", xstate);
    exit_current_and_run_next();
    panic!("Unreachable in sys_exit!");
}

pub fn sys_yield() -> isize {
    suspend_current_and_run_next();
    0
}

/*
pub fn sys_get_time(ts: *mut TimeVal, _tz: usize) -> isize {
    let us = get_time_us();
    unsafe {
        *ts = TimeVal {
            sec: us / 1_000_000,
            usec: us % 1_000_000,
        };
    }
    0
}
*/


pub fn sys_get_time(ts: *mut TimeVal, _tz: usize) -> isize {
    let us = get_time_us();
    let time_val = TimeVal {
        sec: us / 1_000_000,
        usec: us % 1_000_000,
    };
    let data: &[u8];
    unsafe { data = slice::from_raw_parts(
        &time_val as *const TimeVal as *const u8, 
        core::mem::size_of::<TimeVal>());}
    let token = current_user_token();
    copy_data_to_user(ts as *const u8, token, data);
    0
}


pub fn sys_task_info(info: *mut TaskInfo) -> isize {
    get_task_info(info)
}