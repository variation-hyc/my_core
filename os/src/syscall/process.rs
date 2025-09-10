use crate::println;
use crate::task::tasks::TaskInfo;
use crate::task::*;
use crate::mm::{PageTable, MapArea, MapType, MapPermission};
use crate::timer::get_time_us;
use core::slice;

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
    let token = current_user_token();
    let mut page_table = PageTable::from_token(token);
    let len = core::mem::size_of::<TimeVal>();
    let mut map_area = MapArea::new(
        (ts as usize).into(), 
        (ts as usize + len).into(), 
        MapType::Framed, 
        MapPermission::R | MapPermission::W
    );
    let us = get_time_us();
    let time_val = TimeVal {
        sec: us / 1_000_000,
        usec: us % 1_000_000,
    };
    unsafe {
        let ptr_time_val = &time_val as *const TimeVal as *const u8;
        let data = slice::from_raw_parts(ptr_time_val, len);
        map_area.copy_data(&mut page_table, data);
    }
    0
}

pub fn sys_task_info(info: *mut TaskInfo) -> isize {
    get_task_info(info)
}