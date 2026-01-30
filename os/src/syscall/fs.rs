use core::arch::asm;
use log::*;

//use super::process::sys_exit;
use crate::task::{current_task, current_user_token, suspend_current_and_run_next};
use crate::mm::{UserBuffer, translated_byte_buffer, translated_str};
use crate::sbi::{console_getchar};
//use crate::config::{USER_STACK_SIZE};
use crate::{ print, println};
use crate::fs::{OpenFlags, link_file, unlink_file,open_file, file_exist};

/*
const FD_STDIN: usize = 0;
const FD_STDOUT: usize = 1;
 */

/// unlink
pub fn sys_unlinkat(name: *const u8) -> isize {
    let token = current_user_token();
    let name = translated_str(token, name);
    if !file_exist(name.as_str()) {
        return -1;
    }
    unlink_file(name.as_str());
    0
}
 
/// hard link
pub fn sys_linkat(_old_name: *const u8, _new_name: *const u8) -> isize {
    let token = current_user_token();
    let old_name = translated_str(token, _old_name);
    if !file_exist(old_name.as_str()) {
        return -1;
    }
    let new_name = translated_str(token, _new_name);
    if new_name == old_name {
        return 0;
    }
    if file_exist(new_name.as_str()) {
        return -1;
    }
    // link file
    link_file(new_name.as_str(), old_name.as_str());
    0
}

/// open a file named [path], returns the file descriptor.
pub fn sys_open(path: *const u8, flags: u32) -> isize {
    let task = current_task().unwrap();
    let token = current_user_token();
    let path = translated_str(token, path);
    if let Some(inode) = open_file(
        path.as_str(),
    OpenFlags::from_bits(flags).unwrap()) {
        let mut inner = task.inner_exclusive_access();
        let fd = inner.alloc_fd();
        inner.fd_table[fd] = Some(inode);
        fd as isize
    } else {
        -1
    }
}

// close current process's file by fd.
pub fn sys_close(fd: usize) -> isize {
    trace!("kernel: pid{}, sys_close.", current_task().unwrap().pid.0);
    let task = current_task().unwrap();
    let mut inner = task.inner_exclusive_access();
    if fd >= inner.fd_table.len() {
        return -1;
    } else if inner.fd_table[fd].is_none() {
        return -1;
    } else {
        inner.fd_table[fd].take();
        0
    }

}

/// read current process's file by [fd], into [buf]
pub fn sys_read(fd: usize, buf: *const u8, len: usize) -> isize {
    //trace!("kernel:pid[{}] sys_read", current_task().unwrap().pid.0);
    let token = current_user_token();
    let task = current_task().unwrap();
    let inner = task.inner_exclusive_access();
    //let inner = task.unwrap().inner_exclusive_access();
    if fd >= inner.fd_table.len() {
        return -1;
    } 
    if let Some(file) = &inner.fd_table[fd] {
        let file = file.clone();
        if !file.readable() {
            return -1;
        }
        // release current task TCB to avoid multi-borrow.
        drop(inner);
        if let Some(buffers) = translated_byte_buffer(token, buf, len) {
            file.read(UserBuffer::new(buffers)) as isize
        } else {
            -1
        }
    } else {
        -1
    }
}

/// write current process's file by [fd], into [buf]
pub fn sys_write(fd: usize, buf: *const u8, len: usize) -> isize {
    let token = current_user_token();
    let task = current_task().unwrap();
    let inner = task.inner_exclusive_access();
    if fd >= inner.fd_table.len() {
        return -1;
    }
    if let Some(file) = &inner.fd_table[fd] {
        let file = file.clone();
        if !file.writable() {
            return -1;
        }
        drop(inner);
        if let Some(buffers) = translated_byte_buffer(token, buf, len) {
            file.write(UserBuffer::new(buffers)) as isize
        } else {
            -1
        }
    } else {
        -1
    }
}
