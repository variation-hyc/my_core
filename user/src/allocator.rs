#![no_std]
#![allow(unused)]
use core::alloc::{GlobalAlloc, Layout};
use core::ptr::null_mut;

use super::heap::{malloc, free_simple};

pub struct MyHeapAllocator;

unsafe impl GlobalAlloc for MyHeapAllocator {
    /// 分配内存
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // TODO: 处理对齐 (align)
        // 我们目前的 malloc 还没有处理对齐，这是一个简化。
        // 一个真正的分配器需要找到一个满足 layout.align() 的地址。
        // 但对于基本功能，我们可以暂时忽略它。
        unsafe {
            malloc(layout.size())
        }
    }

    /// 释放内存
    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        // _layout 参数在这里通常用不到，因为我们的 Header 中存储了大小信息。
        unsafe {
            free_simple(ptr);
        }
    }
}

#[global_allocator]
static USER_ALLOCATOR: MyHeapAllocator = MyHeapAllocator;
// 同时，别忘了提供一个分配错误处理函数
#[alloc_error_handler]
/// panic when heap allocation error occurs
pub fn handle_alloc_error(layout: core::alloc::Layout) -> ! {
    panic!("Heap allocation error, layout = {:?}", layout);
}