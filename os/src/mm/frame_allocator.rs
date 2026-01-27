#![no_std]
use alloc::vec::Vec;
use lazy_static::lazy_static;

use crate::config::MEMORY_END;
use crate::mm::address::{PhysPageNum, PhysAddr};
use crate::sync::up::UPSafeCell;
use log::*;

trait FrameAllocator {
    fn new() -> Self;
    fn res_mem(&self) -> usize;
    fn alloc(&mut self) -> Option<PhysPageNum>;
    fn dealloc(&mut self, ppn: PhysPageNum);
}

pub struct StackFrameAllocator { // [current, end) is never allocated before. the Vec recycled records recycled PhysPageNumber 
    current: usize,
    end: usize,
    recycled: Vec<usize>,
}

impl FrameAllocator for StackFrameAllocator {
    fn new() -> Self {
        Self {
            current: 0,
            end: 0,
            recycled: Vec::new(),
        }
    }

    fn res_mem(&self) -> usize {
        self.end - self.current + self.recycled.len()
    }

    fn alloc(&mut self) -> Option<PhysPageNum> {
        if let Some(ppn) = self.recycled.pop() {
            Some(ppn.into())
        }else {
            if self.current == self.end {
                debug!("memory used up!");
                None
            }else {
                self.current += 1;
                Some((self.current - 1).into())
            }
        }
    }

    fn dealloc(&mut self, ppn: PhysPageNum) {
        let ppn = ppn.0;
        // check validity
        if ppn >= self.current && self.recycled.iter().find(|&v| {*v == ppn}).is_some() {
            panic!("[FrameAllocator::dealloc] Frame ppn = {:#x} has not been allocated!", ppn);
        }else {
            self.recycled.push(ppn);
        }
    }
}

impl StackFrameAllocator {
    pub fn init(&mut self, l: PhysPageNum, r: PhysPageNum) {
        self.current = l.0;
        self.end = r.0;
    } 
}

/// bind to a ppn, when FrameTracker is freed, the drop function executes automatically, 
/// and deallocates the ppn.
pub struct FrameTracker {
    pub ppn: PhysPageNum,
}

impl FrameTracker {
    pub fn new(ppn: PhysPageNum) -> Self {
        let bytes_array = ppn.get_bytes_array();
        for i in bytes_array {
            *i = 0;
        }
        Self {ppn}
    }
}

impl Drop for FrameTracker {
    fn drop(&mut self) {
        frame_dealloc(self.ppn);
    } 
}

type FrameAllocatorImpl = StackFrameAllocator;
lazy_static ! {
    pub static ref FRAME_ALLOCATOR: UPSafeCell<FrameAllocatorImpl> = unsafe {
        UPSafeCell::new(FrameAllocator::new())
    };
}

pub fn init_frame_allocator() {
    unsafe extern "C" {
        fn ekernel();    
    }
    FRAME_ALLOCATOR
        .exclusive_access()
        .init(PhysAddr::from(ekernel as usize).ceil(), PhysAddr::from(MEMORY_END).floor());
}

pub fn frame_alloc() -> Option<FrameTracker>{
    FRAME_ALLOCATOR
        .exclusive_access()
        .alloc()
        .map(|ppn| FrameTracker::new(ppn))
}

pub fn frame_dealloc(ppn: PhysPageNum) {
    FRAME_ALLOCATOR
        .exclusive_access()
        .dealloc(ppn);
}

pub fn res_mem() -> usize {
    FRAME_ALLOCATOR
        .exclusive_access()
        .res_mem()
}