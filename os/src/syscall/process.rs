use core::slice;
use alloc::{sync::Arc, vec::Vec, string::String};
use log::*;


use crate::task::action::SignalAction;
use crate::task::signal::SignalFlags;
use crate::task::*;
use crate::mm::{UserBuffer, copy_data_to_user, current_task_mmap, current_task_munmap, res_mem, translated_byte_buffer, translated_ref, translated_refmut, translated_str};
use crate::mm::{MemorySet, MapArea, MapPermission, MapType, StepByOne, VPNRange};
use crate::mm::{PageTable, PageTableEntry, PhysAddr, PhysPageNum, VirtAddr, VirtPageNum};
//use crate::loader::{get_app_data_by_name};
use crate::timer::get_time_us;
use crate::config::{PAGE_SIZE, PAGE_SIZE_BITS};
use crate::println;
use crate::fs::{OpenFlags, list_apps, open_file};
use crate::sbi::shutdown;
use crate::syscall::process::signal::MAX_SIG;
use crate::task::mail::{MES_CAP, MES_LEN};


#[repr(C)]
#[derive(Debug)]
pub struct TimeVal {
    pub sec: usize,
    pub usec: usize,
}

pub fn sys_exit(exit_code: i32) -> ! {
    //println!("[kernel] Application exited with code {}", xstate);
    exit_current_and_run_next(exit_code);
    panic!("Unreachable in sys_exit!");
}

pub fn sys_yield() -> isize {
    //trace!("kernel:pid[{}] sys_yield", current_task().unwrap().pid.0);
    suspend_current_and_run_next();
    0
}

pub fn sys_set_priority(prio: isize) -> isize {
    current_set_priority(prio)
}

pub fn sys_shutdown() -> isize {
    shutdown(false)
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
    if copy_data_to_user(ts as *const u8, token, data).is_ok() {
        0
    } else {
        -1
    }
}

pub fn sys_getpid() -> isize {
    //trace!("kernel: sys_getpid pid:{}", current_task().unwrap().pid.0);
    current_process().unwrap().get_pid() as isize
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

pub fn sys_fork() -> isize {
    //trace!("kernel:pid[{}] sys_fork", current_task().unwrap().pid.0);
    let current_proc = current_process().unwrap();
    let new_proc = current_proc.fork();
    let new_pid = new_proc.get_pid();
    let new_proc_inner = new_proc.inner_exclusive_access();
    let task = new_proc_inner.tasks[0].as_ref().unwrap();
    let trap_cx = task.inner_exclusive_access().get_trap_cx();
    // for child process, set return value to 0.
    trap_cx.x[10] = 0;
    new_pid as isize
}

/// Load app data from ’path‘ and execute.
pub fn sys_exec(path: *const u8, mut args: *const usize) -> isize {
    trace!("kernel:pid[{}] sys_exec", current_process().unwrap().get_pid());
    let token = current_user_token();
    let path = translated_str(token, path);
    let mut args_vec: Vec<String> = Vec::new();
    loop{
        let args_ptr = *translated_ref(token, args);
        if args_ptr == 0 {
            break;
        }
        let arg_str = translated_str(token, args_ptr as *const u8);
        args_vec.push(arg_str);
        // advance to next argv entry
        unsafe { args = args.add(1) };
    }
    if let Some(app_inode) = open_file(path.as_str(), OpenFlags::RDONLY) {
        let elf_data = app_inode.read_all();
        let proc = current_process().unwrap();
        let argc = args_vec.len();
        proc.exec(elf_data.as_slice(), args_vec);
        argc as isize
    } else {
        error!("No file named {}!", path.as_str());
        -1
    }
}

pub fn sys_mmap(start: usize, len: usize, prot: usize) -> isize {
    if len == 0 {
        return -1;
    }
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

/// If there is not a child process whose pid is same as given, return -1.
/// Else if there is a child process but it is still running, return -2.
/// Else return pid of recycled child process.
pub fn sys_waitpid(pid: isize, exit_code_ptr: *mut i32) -> isize {
    //trace!("kernel::pid[{}] sys_waitpid [{}]", current_task().unwrap().pid.0, pid);
    let proc = current_process().unwrap();
    // find a child process

    // ---- access current PCB exclusively
    let mut inner = proc.inner_exclusive_access();
    if !inner
        .children
        .iter()
        .any(|p| pid == -1 || pid as usize == p.get_pid())
    {
        return -1;
        // ---- release current PCB
    }
    let pair = inner.children.iter().enumerate().find(|(_, p)| {
        // ++++ temporarily access child PCB exclusively
        p.inner_exclusive_access().is_zombie() && (pid == -1 || pid as usize == p.get_pid())
        // ++++ release child PCB
    });
    if let Some((idx, _)) = pair {
        let child = inner.children.remove(idx);
        // confirm that child will be deallocated after being removed from children list
        assert_eq!(Arc::strong_count(&child), 1);
        let found_pid = child.get_pid();
        // ++++ temporarily access child PCB exclusively
        let exit_code = child.inner_exclusive_access().exit_code;
        // ++++ release child PCB
        *translated_refmut(inner.memory_set.token(), exit_code_ptr) = exit_code;
        found_pid as isize
    } else {
        -2
    }
    // ---- release current PCB automatically
}


pub fn sys_spawn(path: *const u8) -> isize {
    /*
    //trace!("kernel:pid[{}] sys_spawn", current_task().unwrap().pid.0);
    let token = current_user_token();
    let path = translated_str(token, path);
    let current_task = current_task().unwrap();
    if let Some(app_inode) = open_file(path.as_str(), OpenFlags::RDONLY) {
        let app_data = app_inode.read_all();
        let new_task = current_task.spawn(app_data.as_slice());
        let new_pid = new_task.pid.0;
        add_task(new_task);
        new_pid as isize
    } else {
        -1
    }
     */
    0
}
 

pub fn sys_task_info(info: *mut TaskInfo) -> isize {
    //get_task_info(info)
    0
}

fn check_sigaction_error(signal: SignalFlags, action: usize, old_action: usize) -> bool {
    if action == 0
        || old_action == 0
        || signal == SignalFlags::SIGKILL
        || signal == SignalFlags::SIGSTOP
    {
        true
    } else {
        false
    }
}


/// set global signal mask.
pub fn sys_sigprocmask(mask: u32) -> isize {
    /*
    if let Some(task) = current_task() {
        let mut inner = task.inner_exclusive_access();
        let old_mask = inner.signal_mask;
        if let Some(flag) = SignalFlags::from_bits(mask) {
            inner.signal_mask = flag;
            old_mask.bits() as isize
        } else {
            -1
        }  
    } else {
        -1
    }
     */
    0
} 

/// set signal action in `table[signum]`, and store previous action in `old_action`.
pub fn sys_sigaction(
    signum: u32,
    action: *const SignalAction,
    old_action: *mut SignalAction) -> isize {
    /* 
        let token = current_user_token();
        let task = current_task().unwrap();
        let mut inner = task.inner_exclusive_access();
        if signum as usize >= MAX_SIG {
            return -1;
        }
        if let Some(flag) = SignalFlags::from_bits(1 << signum) {
            if !check_sigaction_error(flag, action as usize, old_action as usize) {
                let prev_action = inner.signal_actions.table[signum as usize];
                *translated_refmut(token, old_action) = prev_action;
                inner.signal_actions.table[signum as usize] = *translated_ref(token, action);
                return 0; 
            } else {
                return -1;
            }
        } else {
            return -1;
        }
     */
    0
}


pub fn sys_sigreturn() -> isize {
    /*
    trace!("kernel:pid[{}] sys_sigreturn", current_task().unwrap().pid.0);
    if let Some(task) = current_task() {
        let mut inner = task.inner_exclusive_access();
        let mut trap_ctx = inner.get_trap_cx();
        *trap_ctx = inner.trap_ctx_backup.unwrap();
        trap_ctx.x[10] as isize
    } else {
        -1
    }
     */
    0
}
 

/// send signal to process [pid].
pub fn sys_kill(pid: usize, signum: u32) -> isize {
    if let Some(task) = pid2proc(pid) {
        if let Some(flag) = SignalFlags::from_bits(1 << signum) {
            let mut inner = task.inner_exclusive_access();
            if inner.signals.contains(flag) {
                return -1;
            }
            inner.signals.insert(flag);
            0
        } else {
            -1
        }
    } else {
        -1
    }
}
/// read a message from mail box into `buf`. When `len` is 0, 
/// if mailbox is empty, return -1, otherwise return 0.
/// When 'len' is not 0, read `len.min(MES_len)`. 
pub fn sys_mailread(buf: *mut u8, len: usize) -> isize {
    let token = current_user_token();
    let proc = current_process().unwrap();
    let proc_inner = proc.inner_exclusive_access();
    if len == 0{
        if proc_inner.mailbox.available_read() == 0 {
            return -1;
        } else {
            return 0;
        }
    } else {
        if proc_inner.mailbox.available_read() == 0{
            error!("[sys_mailread]: no available read!");
            return -2;
        }
        let read_str = proc_inner.mailbox.read().unwrap();
        let read_len = len.min(MES_LEN).min(read_str.1);
        let read_str = read_str.0;
        let buffers = translated_byte_buffer(token, buf, len);
        if buffers.is_none() {
            error!("[sys_mailread]: Invalid buf!");
            return -2;
        }
        let mut dst_buf_iter = UserBuffer {
            buffers: buffers.unwrap()
        }.into_iter();
        for i in 0..read_len {
            if let Some(byte) = dst_buf_iter.next() {
                unsafe {*byte = read_str[i];}
            } else {
                return i as isize;
            }
        }
        read_len as isize
    }
}

pub fn sys_mailwrite(pid: usize, buf: *const u8, len: usize) -> isize {
    let token = current_user_token();
    let task = current_task().unwrap();
    let task_inner = task.inner_exclusive_access();
    if let Some(reciever) = pid2proc(pid) {
        let reciever_inner = reciever.inner_exclusive_access();
        /// no write, check if mailbox is full.
        if len == 0{
            if reciever_inner.mailbox.available_write() == 0{
                return -1;
            } else {
                return 0;
            }
        } else {
            if reciever_inner.mailbox.available_write() == 0 {
                error!("[sys_mailwrite]: No write space!");
                return -2;
            }
            let buffers = translated_byte_buffer(token, buf, len);
            if buffers.is_none() {
                error!("[sys_mailwrite]: Invalid buf!");
                return -2;
            }
            let mut write_buf_iter = UserBuffer {
                buffers: buffers.unwrap()
            }.into_iter();
            let write_len = len.min(MES_LEN);
            let mut write_slice = [0u8; MES_LEN];
            for i in 0..write_len {
                if let Some(byte) = write_buf_iter.next() {
                    unsafe {write_slice[i] = *byte;}
                } else {
                    break;
                }
            }
            let slice = &write_slice[0..write_len];
            let written = reciever_inner.mailbox.write(slice);
            if written == 0 {
                error!("[sys_mailwrite]: No write space!");
                return -2;
            }
            return written as isize;
        }
    } else {
        error!("Invalid pid {}", pid);
        return -2;
    }
}
