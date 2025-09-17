#![no_std]
#![allow(unused)]
use super::syscall::{sys_mmap, sys_munmap};
use core::ptr::{null, null_mut};

const NUM_LISTS: usize = 8; // 假设我们有8个空闲链表
const MIN_BLOCK_SIZE: usize = 64; // 最小块大小
const HEADER_SIZE: usize = core::mem::size_of::<Header>();
const FOOTER_SIZE: usize = core::mem::size_of::<Footer>();
// 内存块头部
#[repr(C)]
pub struct Header {
   size: usize,
   is_free: bool, 
}

// 新增的尾部！
#[repr(C)]
struct Footer {
    size: usize,
    is_free: bool,
}

// 空闲块，头部后面紧跟着链表指针
// 只有当 is_free=true 时，Header 后面的数据才是有效的 FreeBlock
#[repr(C)]
struct FreeBlock {
    header: Header,
    next: *mut FreeBlock,
    prev: *mut FreeBlock,
}

struct GlobalHeap {
    free_lists: [*mut FreeBlock; NUM_LISTS],
}

static mut HEAP: GlobalHeap = GlobalHeap {
    free_lists: [null_mut(); NUM_LISTS],
};

pub unsafe fn malloc(size: usize) -> *mut u8 {
    if size == 0 {
        return null_mut();
    }
    let required_block_size = {
        let mut s = size + HEADER_SIZE;
        s = s.max(MIN_BLOCK_SIZE);
        align_up(s, MIN_BLOCK_SIZE)
    };
    let start_list_idx = get_list_index(required_block_size);
    unsafe {
        match find_free_block(start_list_idx, required_block_size) {
            Some(blk_header_ptr) => {
                split_block(blk_header_ptr, required_block_size);
                (*blk_header_ptr).is_free = false;
                (blk_header_ptr as *mut u8).add(HEADER_SIZE)
            }
            None => {
                match request_arena_from_kernel(required_block_size) {
                    Some(new_arena_header_ptr) => {
                        add_block_to_free_list(new_arena_header_ptr);
                        malloc(size)
                    }
                    None => {
                        null_mut()
                    }
                }
            }
    
        } 
    }
 }

/// free a block, and try to merge with neighboring free block.
pub unsafe fn free(ptr: *mut u8) {
    if ptr.is_null() { return; }
    unsafe {
        let header_ptr = (ptr as *mut u8).sub(HEADER_SIZE) as *mut Header;
        let size = (*header_ptr).size;
        let mut current_block_start = header_ptr as *mut u8;
        let next_block_header_ptr = (header_ptr as *mut u8).add(size) as *mut Header;
        if (*next_block_header_ptr).is_free {
            let next_block_size = (*next_block_header_ptr).size;
            remove_block_from_free_list(next_block_header_ptr);
            (*header_ptr).size += next_block_size;
        }
        let prev_block_footer_ptr = (header_ptr as *mut u8).sub(FOOTER_SIZE) as *mut Footer;
        if (*prev_block_footer_ptr).is_free {
            let prev_block_size = (*prev_block_footer_ptr).size;
            let prev_block_header_ptr = (header_ptr as *mut u8).sub(prev_block_size) as *mut Header;
            remove_block_from_free_list(prev_block_header_ptr);
            (*prev_block_header_ptr).size += (*header_ptr).size;
            current_block_start = prev_block_header_ptr as *mut u8;
        }
        let final_header_ptr = current_block_start as *mut Header;
        let final_size = (*final_header_ptr).size;
        (*final_header_ptr).is_free = true;
        let final_footer_ptr = (current_block_start as *mut u8)
            .add(final_size)
            .sub(FOOTER_SIZE) as *mut Footer;
        (*final_footer_ptr).size = final_size;
        (*final_footer_ptr).is_free = true;
        add_block_to_free_list(final_header_ptr);
    }
}

pub unsafe fn remove_block_from_free_list(block_header_ptr: *mut Header) {
    unsafe {
        assert!((*block_header_ptr).is_free, "Attempted to remove a non-free block from free list");
        let block_ptr = block_header_ptr as *mut FreeBlock;
        let block = &*block_ptr;
        let prev_ptr = block.prev;
        let next_ptr = block.next;
        if !prev_ptr.is_null() {
            (*prev_ptr).next = next_ptr;
        } else {
            let list_index = get_list_index(block.header.size);
            assert_eq!(HEAP.free_lists[list_index], block_ptr, "Block is not the head of its list");
            HEAP.free_lists[list_index] = next_ptr;
        }
        if !next_ptr.is_null() {
            (*next_ptr).prev = prev_ptr;
        }

        (*block_ptr).next = null_mut();
        (*block_ptr).prev = null_mut();
    }
}

fn get_list_index(mut size: usize) -> usize {
    // 一个简单的基于 2 的幂的分类
    // 16 -> 0, 32 -> 1, 64 -> 2, ...
    // size.leading_zeros() 是一种高效的计算 log2 的方法
    let index = usize::BITS as usize - size.leading_zeros() as usize - 5;
    index.min(NUM_LISTS - 1)
}

unsafe fn split_block(block_header_ptr: *mut Header, required_size: usize) {
    unsafe {
        let original_size = (*block_header_ptr).size;
    
        // 1. 检查分裂是否值得
        //    分裂后剩下的部分必须能容纳一个最小的空闲块
        if original_size >= required_size + MIN_BLOCK_SIZE {
            // --- 值得分裂 ---
    
            // 2. 计算分裂后剩下的新空闲块的大小和位置
            let remaining_size = original_size - required_size;
            let new_free_block_header_ptr = (block_header_ptr as *mut u8)
                .add(required_size) as *mut Header;
    
            // 3. 初始化新的、分裂出来的空闲块的头部
            (*new_free_block_header_ptr).size = remaining_size;
            (*new_free_block_header_ptr).is_free = true;
    
            // 4. 将这个新的空闲块添加回我们的库存中
            add_block_to_free_list(new_free_block_header_ptr);
    
            // 5. 更新原始块的头部大小，使其大小精确匹配需求
            (*block_header_ptr).size = required_size;
        }
    }
    // else: 不值得分裂，直接使用整个块，会产生一些内部碎片，但可以接受。
}

unsafe fn add_block_to_free_list(block_header_ptr: *mut Header) {
    unsafe {
        // 1. 确保传入的块确实是空闲的
        //    (虽然调用者应该保证，但这是一个好的断言)
        assert!((*block_header_ptr).is_free);
        
        // 2. 将 Header 指针转换为 FreeBlock 指针，以便操作 next/prev
        let free_block_ptr = block_header_ptr as *mut FreeBlock;
    
        // 3. 根据块的大小，找到它应该属于的链表的索引
        let list_index = get_list_index((*block_header_ptr).size);
    
        // 4. 执行头插法
        let current_head = HEAP.free_lists[list_index];
        
        // a. 新块的 next 指向原来的头
        (*free_block_ptr).next = current_head;
        // b. 新块的 prev 指向 null (因为它现在是头)
        (*free_block_ptr).prev = null_mut();
    
        // c. 如果原来的链表不是空的，让原来的头的 prev 指向新块
        if !current_head.is_null() {
            (*current_head).prev = free_block_ptr;
        }
    
        // d. 最后，更新全局的链表头指针，让它指向这个新块
        HEAP.free_lists[list_index] = free_block_ptr;
    }
}

unsafe fn find_free_block(start_idx: usize, required_size: usize) -> Option<*mut Header> {
    for i in start_idx..NUM_LISTS {
        unsafe {
            let mut blk_ptr = HEAP.free_lists[i];
            while !blk_ptr.is_null() {
                let mut cur_blk = &mut *blk_ptr;
                if cur_blk.header.size >= required_size {
                    let prev_ptr = cur_blk.prev;
                    let next_ptr = cur_blk.next;
                    if !prev_ptr.is_null() {
                        (*prev_ptr).next = next_ptr;
                    } else {
                        HEAP.free_lists[i] = next_ptr;
                    }

                    if !next_ptr.is_null() {
                        (*next_ptr).prev = prev_ptr;
                    }
                    return Some(&mut (*cur_blk).header as *mut Header);
                }
                blk_ptr = cur_blk.next;
            }
        }
    }
    None
}

const PAGE_SIZE: usize = 4096;
const DEFAULT_ARENA_SIZE: usize = 32 * PAGE_SIZE;

fn align_up(addr: usize, align: usize) -> usize {
    (addr + align - 1) & !(align - 1)
}

unsafe fn request_arena_from_kernel(min_size: usize) -> Option<*mut Header> {
    // 1. 确定本次“批发”的大小
    //    我们至少要满足 min_size，但通常会申请一个更大的默认尺寸，
    //    以避免频繁调用 mmap。
    let size_to_request = min_size.max(DEFAULT_ARENA_SIZE);
    
    //    确保最终请求的大小是页大小的整数倍
    let aligned_size = align_up(size_to_request, PAGE_SIZE);

    // 2. 准备参数并执行系统调用
    //    start=0 表示让内核选择地址
    let result = sys_mmap(0, aligned_size, 0x3);

    // 3. 处理返回值
    if result == -1 {
        // mmap 失败，内核可能内存耗尽
        return None;
    }

    // 4. mmap 成功，返回的是新区域的起始地址
    let new_arena_start_addr = result as usize;
    let header_ptr = new_arena_start_addr as *mut Header;

    // 5. 初始化这块新 Arena 的头部，将其标记为一个大的空闲块
    unsafe {
        (*header_ptr).size = aligned_size;
        (*header_ptr).is_free = true;
    }

    Some(header_ptr)
}


