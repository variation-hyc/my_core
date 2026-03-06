pub mod heap_allocator;
pub mod address;
pub mod page_table;
pub mod frame_allocator;
pub mod memory_set;

pub use frame_allocator::*;
pub use memory_set::*;
pub use page_table::*;
pub use address::*;

use riscv::register::scause::Scause;
use crate::task::{current_process, current_task};
use crate::config::*;
use log::*;

pub fn init() {
    heap_allocator::init_heap();
    frame_allocator::init_frame_allocator();
    KERNEL_SPACE.exclusive_access().activate();
}

/// only run this in kernel!
pub fn copy_data_to_user(ptr: * const u8, token: usize, data: &[u8]) -> Result<(), ()> {
    if let Some(mut dst_vec) = translated_byte_buffer(token, ptr, data.len()) {
        let mut start: usize= 0;
        for (i, dst) in dst_vec.into_iter().enumerate() {
            let dst_len = dst.len();
            let src = & data[start..start + dst_len];
            dst.copy_from_slice(src);
            start += dst_len;
        }
        Ok(())
    } else {
        error!("[copy_data_to_user]: Copy failed! Invalid memory access!");
        Err(())
    }
}

/// Do mmap for current task.
pub fn current_task_mmap(start_vpn: VirtPageNum, pages: usize, map_perm: MapPermission) -> Result<usize, usize> {
    let current_proc = current_process().unwrap();
    let mut current_task_inner = current_proc.inner_exclusive_access();
    current_task_inner.memory_set.mmap(start_vpn, pages, map_perm)
}

/// Do munmap for current task.
pub fn current_task_munmap(start_vpn: VirtPageNum, end_vpn: VirtPageNum) -> Result<(), ()> {
    let current_proc = current_process().unwrap();
    let mut current_task_inner = current_proc.inner_exclusive_access();
    current_task_inner.memory_set.munmap(start_vpn, end_vpn)
}

/// Handle current task's page fault.
pub fn current_task_page_fault_handler(va: VirtAddr, cause: Scause) -> Result<(), ()> {
    let current_proc = current_process().unwrap();
    let mut current_task_inner = current_proc.inner_exclusive_access();
    current_task_inner.memory_set.page_fault_handler(va, cause) 
}