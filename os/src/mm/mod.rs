pub mod heap_allocator;
pub mod address;
pub mod page_table;
pub mod frame_allocator;
pub mod memory_set;

pub use frame_allocator::*;
pub use memory_set::*;
pub use page_table::*;
pub use address::*;
use crate::config::*;
use log::*;

pub fn init() {
    heap_allocator::init_heap();
    frame_allocator::init_frame_allocator();
    KERNEL_SPACE.exclusive_access().activate();
}

/// only run this in kernel!
pub fn copy_data_to_user(ptr: * const u8, token: usize, data: &[u8]){
    let mut dst_vec = translated_byte_buffer(token, ptr, data.len());
    let mut start: usize= 0;
    for (i, dst) in dst_vec.into_iter().enumerate() {
        let dst_len = dst.len();
        let src = & data[start..start + dst_len];
        dst.copy_from_slice(src);
        start += dst_len;
    }
}
/*
pub fn copy_data_to_user(addr: usize, page_table: PageTable, data: &[u8]) {
    let len = data.len();
    let mut va: VirtAddr = addr.into(); 
    let mut va_end = VirtAddr(va.0 + len);
    let mut start_vpn  = va.floor();
    let mut end_vpn = VirtPageNum(start_vpn.0 + 1);
    let mut start: usize = 0;
    loop {
        let mut start_va: VirtAddr = start_vpn.into();
        let mut end_va: VirtAddr = end_vpn.into();
        if start_va >= va_end {
            break;
        }
        let mut left_bound = start_va.max(va).page_offset();
        let mut right_bound = (end_va).min(va_end).page_offset();
        if right_bound == 0 {
            right_bound = PAGE_SIZE;
        }
        let dst = &mut page_table.translate(start_vpn)
            .unwrap()
            .ppn()
            .get_bytes_array()[left_bound..right_bound];
        let cp_len = right_bound - left_bound;
        let src = &data[start..cp_len];
        dst.copy_from_slice(src);
        start += cp_len;
        start_vpn.step();
        end_vpn.step();
    }
}
 */