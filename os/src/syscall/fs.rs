use core::arch::asm;
use log::*;

//use super::process::sys_exit;
use crate::task::{current_process, current_task, current_user_token, suspend_current_and_run_next};
use crate::mm::{UserBuffer, copy_data_to_user, translated_byte_buffer, translated_refmut, translated_str};
use crate::sbi::{console_getchar};
//use crate::config::{USER_STACK_SIZE};
use crate::{ print, println};
use crate::fs::{OpenFlags, link_file, unlink_file,open_file, file_exist, ls_root,Stat, StatMode, make_pipe};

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
pub fn sys_linkat(old_name: *const u8, new_name: *const u8) -> isize {
    let token = current_user_token();
    let old_name = translated_str(token, old_name);
    //println!("old name: {}", old_name);
    if !file_exist(old_name.as_str()) {
        println!("file doesn't exit! {}", old_name);
        return -1;
    }
    let new_name = translated_str(token, new_name);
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
    let proc = current_process().unwrap();
    let token = current_user_token();
    let path_str = translated_str(token, path);
    if let Some(inode) = open_file(path_str.as_str(),
    OpenFlags::from_bits(flags).unwrap()) {
        let mut proc_inner = proc.inner_exclusive_access();
        let fd = proc_inner.alloc_fd();
        proc_inner.fd_table[fd] = Some(inode);
        fd as isize
    } else {
        -1
    }
}

// close current process's file by fd.
pub fn sys_close(fd: usize) -> isize {
    //trace!("kernel: pid{}, sys_close.", current_task().unwrap().pid.0);
    let proc = current_process().unwrap();
    let mut inner = proc.inner_exclusive_access();
    if fd >= inner.fd_table.len() {
        return -1;
    } else if inner.fd_table[fd].is_none() {
        return -1;
    } else {
        inner.fd_table[fd].take();
        0
    }

}

/// create a pipe with a write end and a read end.
pub fn sys_pipe(pipe_fd: *mut usize) -> isize {
    let token = current_user_token();
    let proc = current_process().unwrap();
    let mut inner = proc.inner_exclusive_access();
    let (read_end, write_end) = make_pipe();
    // Attention! Must write `fd_table` right after allocate fd.
    // Otherwise `read_fd` and `write_fd` will be the same.
    let read_fd = inner.alloc_fd();
    inner.fd_table[read_fd] = Some(read_end);
    let write_fd = inner.alloc_fd();
    inner.fd_table[write_fd] = Some(write_end);
    drop(inner);
    *translated_refmut(token, pipe_fd) = read_fd;
    *translated_refmut(token, unsafe{pipe_fd.add(1)}) = write_fd;
    0
}

/// alloc a new fd for file `fd`.
pub fn sys_dup(fd: usize) -> isize {
    let token = current_user_token();
    let proc = current_process().unwrap();
    let mut inner = proc.inner_exclusive_access();
    if fd >= inner.fd_table.len(){
        return -1;
    }
    if let Some(file) = &inner.fd_table[fd] {
        let file = file.clone();
        let new_fd = inner.alloc_fd();
        inner.fd_table[new_fd] = Some(file);
        return new_fd as isize;
    }
    return -1;
}

/// read current process's file by [fd], into [buf]
pub fn sys_read(fd: usize, buf: *const u8, len: usize) -> isize {
    //trace!("kernel:pid[{}] sys_read", current_task().unwrap().pid.0);
    let token = current_user_token();
    let proc = current_process().unwrap();
    let inner = proc.inner_exclusive_access();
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
    let proc = current_process().unwrap();
    let inner = proc.inner_exclusive_access();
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

pub fn sys_fstat(fd: usize, st: *mut Stat) -> isize {
    let proc = current_process().unwrap();
    let inner = proc.inner_exclusive_access();
    if fd >= inner.fd_table.len() {
        error!("[sys_fstat]: invalid fd!");
        return -1;
    }
    let file = match &inner.fd_table[fd] {
        Some(f) => f.clone(),
        _ => return -1, // bad fd.
    };
    drop(inner);
    let stat = match file.get_stat() {
        Some(s) => s,
        None => return -1,
    };
    let data = unsafe{
        core::slice::from_raw_parts(&stat as *const _ as *const u8, core::mem::size_of::<Stat>())
    };
    if copy_data_to_user(st as *const u8,
        current_user_token(),
        data).is_ok() {
        0
    } else {
        -1
    }
}

pub fn sys_ls_rt() -> isize {
    ls_root();
    0
}
