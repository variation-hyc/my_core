use core::arch::asm;

use log::{debug, error};

use crate::syscall::process::sys_exit;
use crate::{print, println};
use crate::batch::{get_app_legal_area};
const FD_STDOUT: usize = 1;

pub fn sys_write(fd: usize, buf: *const u8, len: usize) -> isize {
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