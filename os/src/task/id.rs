use alloc::vec::Vec;
use alloc::sync::{Arc, Weak};
use crate::sync::up::UPSafeCell;
use lazy_static::*;
use crate::config::*;
use crate::mm::{KERNEL_SPACE, MapPermission, PhysPageNum, VirtAddr};
use crate::task::process::{ProcessControlBlock};

#[derive(Debug, Clone)]
pub struct PidHandle(pub usize);

pub struct RecycleAllocator {
    current: usize,
    recycled: Vec<usize>,
}

impl RecycleAllocator {
    pub fn new() -> Self {
        Self {
            current: 0,
            recycled: Vec::new(),
        }
    }

    pub fn alloc(&mut self) -> usize {
        // check recycled resource first.
        if let Some(id) = self.recycled.pop() {
            id
        } else {
            self.current += 1;
            self.current - 1
        }
    }

    pub fn dealloc(&mut self, id: usize) {
        assert!(id < self.current);
        assert!(
            !self.recycled.iter().any(|i| *i == id),
            "id {} has been dealloced!",
            id,
        );
        self.recycled.push(id);
    }
}

lazy_static! {
    static ref PID_ALLOCATOR: UPSafeCell<RecycleAllocator> = unsafe {
        UPSafeCell::new(RecycleAllocator::new())
    };
    static ref KSTACK_ALLOCATOR: UPSafeCell<RecycleAllocator> = unsafe {
        UPSafeCell::new(RecycleAllocator::new())
    };
}

pub const IDLE_PID: usize = 0;

impl Drop for PidHandle {
    fn drop(&mut self) {
        PID_ALLOCATOR.exclusive_access().dealloc(self.0);
    }
}

pub fn pid_alloc() -> PidHandle {
    PidHandle(PID_ALLOCATOR.exclusive_access().alloc())
}

/// Return (bottom, top) of a kernel stack in kernel space.
pub fn kernel_stack_position(kstack_id: usize) -> (usize, usize) {
    let top = TRAMPOLINE - kstack_id * (KERNEL_STACK_SIZE + PAGE_SIZE);
    let bottom = top - KERNEL_STACK_SIZE;
    (bottom, top)
}

pub struct KernelStack(pub usize);

/// Alloc a kernel stack for a thread(task).
pub fn kstack_alloc() -> KernelStack {
    let kstack_id = KSTACK_ALLOCATOR.exclusive_access().alloc();
    let (kstack_bottom, kstack_top) = kernel_stack_position(kstack_id);
    KERNEL_SPACE.exclusive_access().insert_framed_area(
        kstack_bottom.into(),
        kstack_top.into(),
        MapPermission::R | MapPermission::W,
    );
    KernelStack(kstack_id)
}

impl KernelStack {
    /// Push a variable of type T into the top of the KernelStack and return its raw pointer
    #[allow(unused)]
    pub fn push_on_top<T>(&self, value: T) -> *mut T
    where
        T: Sized,
    {
        let kernel_stack_top = self.get_top();
        let ptr_mut = (kernel_stack_top - core::mem::size_of::<T>()) as *mut T;
        unsafe {
            *ptr_mut = value;
        }
        ptr_mut
    }
    /// return the top of the kernel stack
    pub fn get_top(&self) -> usize {
        let (_, kernel_stack_top) = kernel_stack_position(self.0);
        kernel_stack_top
    }
}

impl Drop for KernelStack {
    fn drop(&mut self) {
        let (kernel_stack_bottom, _) = kernel_stack_position(self.0);
        let kernel_stack_bottom_va: VirtAddr = kernel_stack_bottom.into();
        KSTACK_ALLOCATOR.exclusive_access().dealloc(self.0);
        KERNEL_SPACE
            .exclusive_access()
            .remove_area_with_start_vpn(kernel_stack_bottom_va.into());
    }
}

/// User resource of a stack.
pub struct TaskUserRes {
    pub tid: usize,
    pub ustack_base: usize,
    pub process: Weak<ProcessControlBlock>,
}

fn trap_ctx_bottom_from_tid(tid: usize) -> usize {
    TRAP_CONTEXT_BASE - tid * PAGE_SIZE
}

fn ustack_bottom_from_tid(ustack_base: usize, tid: usize) -> usize {
    ustack_base + tid * (PAGE_SIZE + USER_STACK_SIZE)
}

impl TaskUserRes {
    pub fn new(
        process: Arc<ProcessControlBlock>,
        ustack_base: usize,
        alloc_usr_res: bool,
    ) -> Self {
        let tid = process.inner_exclusive_access().alloc_tid();
        let mut task_usr_res = Self {
            tid,
            ustack_base,
            process: Arc::downgrade(&process),
        };
        if alloc_usr_res {
            task_usr_res.alloc_usr_res();
        }
        task_usr_res
    }

    /// alloc user stack VMA in process's memory space.
    pub fn alloc_usr_res(&mut self) {
        let process = self.process.upgrade().unwrap();
        let mut process_inner = process.inner_exclusive_access();
        let usr_stk_btm = ustack_bottom_from_tid(self.ustack_base, self.tid);
        let usr_stk_top = usr_stk_btm + USER_STACK_SIZE;
        process_inner.memory_set.insert_framed_area(
            usr_stk_btm.into(),
            usr_stk_top.into(),
            MapPermission::R | MapPermission::W | MapPermission::U
        );
        let trap_ctx_btm = trap_ctx_bottom_from_tid(self.tid);
        let trap_ctx_top = trap_ctx_btm + PAGE_SIZE;
        process_inner.memory_set.insert_framed_area(
            trap_ctx_btm.into(),
            trap_ctx_top.into(),
            MapPermission::R | MapPermission::W
        );
    }

    /// dealloc user resource.
    pub fn dealloc_usr_res(&self) {
        let process = self.process.upgrade().unwrap();
        let mut process_inner = process.inner_exclusive_access();
        let usr_stk_btm: VirtAddr = ustack_bottom_from_tid(self.ustack_base, self.tid).into();
        process_inner.memory_set.remove_area_with_start_vpn(usr_stk_btm.into());
        let trap_ctx_btm: VirtAddr = trap_ctx_bottom_from_tid(self.tid).into();
        process_inner.memory_set.remove_area_with_start_vpn(trap_ctx_btm.into());
    }

    /// dealloc thread tid.
    pub fn dealloc_tid(&mut self) {
        let process = self.process.upgrade().unwrap();
        let mut process_inner = process.inner_exclusive_access();
        process_inner.dealloc_tid(self.tid);
    }


    /// get trap context ppn
    pub fn trap_ctx_ppn(&self) -> PhysPageNum {
        let process = self.process.upgrade().unwrap();
        let process_inner = process.inner_exclusive_access();
        let trap_ctx_base: VirtAddr = trap_ctx_bottom_from_tid(self.tid).into();
        process_inner.memory_set
            .translate(trap_ctx_base.into())
            .unwrap()
            .ppn()
    }

    /// get trap context virtual address.
    pub fn trap_cx_user_va(&self) -> usize {
        trap_ctx_bottom_from_tid(self.tid)
    }

    /// the bottom addr (low addr) of the user stack for a task
    pub fn ustack_base(&self) -> usize {
        self.ustack_base
    }
    /// the top addr (high addr) of the user stack for a task
    pub fn ustack_top(&self) -> usize {
        ustack_bottom_from_tid(self.ustack_base, self.tid) + USER_STACK_SIZE
    }
}

impl Drop for TaskUserRes {
    fn drop(&mut self) {
        self.dealloc_tid();
        self.dealloc_usr_res();
    }
}
