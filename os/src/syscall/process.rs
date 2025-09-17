use crate::task::tasks::TaskInfo;
use crate::task::*;
use crate::mm::{copy_data_to_user, res_mem, translated_byte_buffer};
use crate::mm::{MemorySet, MapArea, MapPermission, MapType, StepByOne, VPNRange};
use crate::mm::{PageTable, PageTableEntry, PhysAddr, PhysPageNum, VirtAddr, VirtPageNum};
use crate::timer::get_time_us;
use crate::config::{PAGE_SIZE, PAGE_SIZE_BITS};

use core::slice;

use crate::println;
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

pub fn sys_mmap(start: usize, len: usize, prot: usize) -> isize {
    if VirtAddr(start).page_offset() != 0 {
        error!("[SYSCALL mmap]   Start: {:#?} is not aligned with PAGE_SIZE", VirtAddr(start));
        return -1;
    } 
    if prot & !0x7 != 0 {
        error!("[SYSCALL mmap]   The rest bits of prot: {:#x} are not 0", prot);
        return -1;
    } 
    if prot & 0x7 == 0 {
        error!("[SYSCALL mmap]   All bits of prot: {:#x} are 0, it is meaningless", prot);
        return -1;
    }
    let step = (len + PAGE_SIZE - 1) / PAGE_SIZE;
    let start_vpn: VirtPageNum = VirtAddr(start).into();
    //let end_vpn: VirtPageNum = (start_vpn.0 + step).into();
    let map_perm = MapPermission::from_bits_truncate((prot << 1) as u8)
        | MapPermission::U;
    let result = current_task_mmap(start_vpn, step, map_perm);
    match result {
        Ok(ptr) => {return ptr as isize;}
        Err(err_code) => {
            if err_code == 0 {
                error!("[SYSCALL mmap]   Memory used up!");
            } else {
                error!("[SYSCALL mmap]   This area is already been mapped!");
            }
            return -1;
        }
    }
}

pub fn sys_munmap(start: usize, len: usize) -> isize {
    if VirtAddr(start).page_offset() != 0 {
        error!("[SYSCALL munmap]   start: {:#?} is not aligned with PAGE_SIZE", VirtAddr(start));
        return -1;
    } 
    let step = (len + PAGE_SIZE - 1) / PAGE_SIZE;
    let start_vpn: VirtPageNum = VirtAddr(start).into();
    let end_vpn: VirtPageNum = (start_vpn.0 + step).into();
    let munmap_result = current_task_munmap(start_vpn, end_vpn);
    match munmap_result {
        Ok(()) => {return 0;}
        Err(()) => {
            error!("[SYSCALL munmap]   illegal vpn range in munmap: start {:?}, end {:?}", start_vpn, end_vpn);
            return -1;
        }
    }
}

