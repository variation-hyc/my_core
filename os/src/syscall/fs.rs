use core::arch::asm;

use log::{debug, error};

use crate::config::{USER_STACK_SIZE, APP_SIZE_LIMIT};
use crate::syscall::process::sys_exit;
use crate::task::get_current_task;
use crate::loader::{get_base_i, USER_STACK};
use crate::{ print, println};
const FD_STDOUT: usize = 1;

pub fn check_memory_legality(slice: &[u8]) -> Option<usize> {
    let cur_task = get_current_task();
    let (load_base, load_top) = (get_base_i(cur_task), get_base_i(cur_task) + APP_SIZE_LIMIT);
    let (stack_base, stack_top) = (USER_STACK[cur_task].get_sp() - USER_STACK_SIZE, USER_STACK[cur_task].get_sp());
    let (b, t) = (slice.as_ptr().addr(), slice.as_ptr().addr() + slice.len());
    if (b < load_base || t >= load_top) && (b < stack_base || t >= stack_top){
        debug!("app_code_base, app_code_top: {:#x}, {:#x}", load_base, load_top);
        debug!("app_stack_base, app_stack_top: {:#x}, {:#x}", stack_base, stack_top);
        debug!("b, t : {:#x}, {:#x}", b, t);
        error!("Out of user's legal space!");
        return None;
    }else{
        return Some(slice.len());
    }
}

pub fn sys_write(fd: usize, buf: *const u8, len: usize) -> isize {
    /*
    let legal_area = get_app_legal_area();
    let (load_base, load_top) = legal_area.0;
    let (stack_base, stack_top) = legal_area.1;
    let (b, t) = (buf as usize, buf as usize + len);
    if (b < load_base || t >= load_top) && (b < stack_base || t >= stack_top){
        debug!("app_code_base, app_code_top: {:#x}, {:#x}", load_base, load_top);
        debug!("app_stack_base, app_stack_top: {:#x}, {:#x}", stack_base, stack_top);
        debug!("b, t : {:#x}, {:#x}", b, t);
        error!("Out of user's legal space!");
        return -1;
    }    
     */
    match fd {
        FD_STDOUT => {
            let slice = unsafe { core::slice::from_raw_parts(buf, len) };
            let str = core::str::from_utf8(slice).unwrap();
            print!("{}", str);
            len as isize
        },
        _ => {
            error!("Unsupported fd in sys_write!");
            -1
            //panic!("Unsupported fd in sys_write!");
        }
    }
}
/*
 */