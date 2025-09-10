use core::arch::asm;
use log::{debug, error};

use crate::syscall::process::sys_exit;
use crate::task::{get_current_task, current_user_token};
use crate::mm::page_table::translated_byte_buffer;
use crate::config::{USER_STACK_SIZE};
use crate::{ print, println};
const FD_STDOUT: usize = 1;

pub fn check_memory_legality(slice: &[u8]) -> Option<usize> {
    /*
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
     */
    Some(slice.len())
}

pub fn sys_write(fd: usize, buf: *const u8, len: usize) -> isize {
    match fd {
        FD_STDOUT => {
            let buffers = translated_byte_buffer(current_user_token(), buf, len);
            for buffer in buffers {
                print!("{}", core::str::from_utf8(buffer).unwrap());
            }
            len as isize
        },
        _ => {
            error!("Unsupported fd in sys_write!");
            -1
            //panic!("Unsupported fd in sys_write!");
        }
    }
}