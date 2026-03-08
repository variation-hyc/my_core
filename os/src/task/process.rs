use core::cell::RefMut;
use core::iter::empty;
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::task;
use alloc::vec;
use alloc::vec::{Vec};
use log::*;

use crate::mm::{KERNEL_SPACE, translated_refmut};
use crate::mm::memory_set::{MemorySet, MapPermission};
use crate::sync::{Condvar, Mutex, Semaphore};
use crate::sync::up::UPSafeCell;
use crate::task::{TaskControlBlock, TaskControlBlockInner, TaskStatus, add_task, insert_into_pid2process, kernel_stack_position, kstack_alloc};
use crate::task::mail::MailBox;
use super::{pid_alloc, KernelStack, PidHandle, TaskContext, SchedEntity};
use crate::trap::{trap_handler, TrapContext};
use crate::{config::*, println};
use crate::fs::{File, Stdin, Stdout};
use crate::task::signal::{MAX_SIG, SignalFlags};
use crate::task::action::SignalActions;

use crate::task::id::{RecycleAllocator};

pub struct ProcessControlBlock {
    pid: PidHandle,
    inner: UPSafeCell<ProcessControlBlockInner>,
}

pub struct ProcessControlBlockInner {
    // is zombie process or not.
    pub is_zombie: bool,
    // memory set of this process.
    pub memory_set: MemorySet,
    // parent process.
    pub parent: Option<Weak<ProcessControlBlock>>,
    // children process.
    pub children: Vec<Arc<ProcessControlBlock>>,
    // exit code.
    pub exit_code: i32,
    // file descriptor table.
    pub fd_table: Vec<Option<Arc<dyn File + Send + Sync>>>,
    // signals needed to be handled.
    pub signals: SignalFlags,
    // Mailbox.
    pub mailbox: MailBox,
    // tasks(threads) it dominate.
    pub tasks: Vec<Option<Arc<TaskControlBlock>>>,
    // task resource allocator.
    pub task_res_allocator: RecycleAllocator,
    // mutex list.
    pub mutex_list: Vec<Option<Arc<dyn Mutex>>>,
    // semaphore list.
    pub semaphore_list: Vec<Option<Arc<Semaphore>>>,
    // conditional variable list.
    pub condvar_list: Vec<Option<Arc<Condvar>>>,
}

impl ProcessControlBlock {
    pub fn inner_exclusive_access(&self) -> RefMut<'_, ProcessControlBlockInner> {
        self.inner.exclusive_access()
    }

    pub fn get_pid(&self) -> usize {
        self.pid.0
    }

    pub fn get_token(&self) -> usize {
        self.inner_exclusive_access().memory_set.token()
    }

    pub fn new(elf_data: &[u8]) -> Arc<Self> {
        let (memory_set, ustack_base, entry_point) = 
            MemorySet::from_elf(elf_data);
        // alloc pid.
        let pid_handle = pid_alloc();
        // create process block.
        let pcb = Arc::new(Self {
            pid: pid_handle,
            inner: unsafe { UPSafeCell::new(ProcessControlBlockInner {
                    is_zombie: false,
                    memory_set,
                    parent: None,
                    children: Vec::new(),
                    exit_code: 0,
                    fd_table: vec![
                        Some(Arc::new(Stdin)),
                        Some(Arc::new(Stdout)),
                        Some(Arc::new(Stdout)),
                    ],
                    signals: SignalFlags::empty(),
                    mailbox: MailBox::new(),
                    tasks: Vec::new(),
                    task_res_allocator: RecycleAllocator::new(),
                    mutex_list: Vec::new(),
                    semaphore_list: Vec::new(),
                    condvar_list: Vec::new(),
                })
            }
        });
        // create a main thread.
        let tcb = Arc::new(TaskControlBlock::new(
            Arc::clone(&pcb),
            ustack_base,
            true,
        ));
        // set main thread's trap context.
        let task_inner = tcb.inner_exclusive_access();
        let mut trap_ctx = task_inner.get_trap_cx();
        let ustack_top = task_inner.res.as_ref().unwrap().ustack_top();
        let kstack_top = tcb.kstack.get_top();
        drop(task_inner);
        *trap_ctx = TrapContext::app_init_context(
            entry_point,
            ustack_top,
            KERNEL_SPACE.exclusive_access().token(),
            kstack_top,
            trap_handler as usize,
        );
        pcb.inner_exclusive_access().tasks.push(Some(Arc::clone(&tcb)));
        insert_into_pid2process(pcb.get_pid(), Arc::clone(&pcb));
        // add main thread into scheduler.
        add_task(tcb);
        pcb
    }

    /// fork a new process.
    pub fn fork(self: &Arc<Self>) -> Arc<Self> {
        let mut parent_inner = self.inner_exclusive_access();
        assert_eq!(parent_inner.thread_count(), 1);
        // copy user space(include trap context)
        let memory_set = MemorySet::from_existed_user(
            &parent_inner.memory_set
        );
        // alloc a pid and a kernel stack in kernel space
        let pid_handle = pid_alloc();
        // copy fd table.
        let mut new_fd_table: Vec<Option<Arc<dyn File + Send + Sync>>> = Vec::new();
        for fd in parent_inner.fd_table.iter() {
            if let Some(file) = fd {
                new_fd_table.push(Some((file.clone())));
            } else {
                new_fd_table.push(None);
            }
        }
        // create child pcb.
        let child_pcb = Arc::new(ProcessControlBlock {
            pid: pid_handle,
            inner: unsafe {
                UPSafeCell::new(ProcessControlBlockInner {
                    is_zombie: false,
                    memory_set,
                    parent: Some(Arc::downgrade(self)),
                    children: Vec::new(),
                    exit_code: 0,
                    fd_table: new_fd_table,
                    signals: SignalFlags::empty(),
                    tasks: Vec::new(),
                    mailbox: MailBox::new(),
                    task_res_allocator: RecycleAllocator::new(),
                    mutex_list: Vec::new(),
                    semaphore_list: Vec::new(),
                    condvar_list: Vec::new(),
                })
            }
        });
        // add child.
        parent_inner.children.push(Arc::clone(&child_pcb));
        // create main thread for this process. Alloc a new kernel stack implicitly.
        let tcb = Arc::new(TaskControlBlock::new(
            Arc::clone(&child_pcb),
            parent_inner
                .get_task(0)
                .inner_exclusive_access()
                .res
                .as_ref()
                .unwrap()
                .ustack_base,
            false,
        ));
        // attach main thread to child process.
        child_pcb.inner_exclusive_access().tasks.push(Some(Arc::clone(&tcb)));
        // modify trap context in this process.
        let trap_ctx = tcb.inner_exclusive_access().get_trap_cx();
        trap_ctx.kernel_sp = tcb.kstack.get_top();
        insert_into_pid2process(child_pcb.get_pid(), Arc::clone(&child_pcb));
        add_task(tcb);
        child_pcb
    }

    /// Only support processes with a single thread.
    pub fn exec(self: &Arc<Self>, elf_data: &[u8], args: Vec<String>) {
        //trace!("kernel: exec");
        assert_eq!(self.inner_exclusive_access().thread_count(), 1);
        // memory_set with elf program headers/trampoline/trap context/user stack
        //trace!("kernel: exec .. MemorySet::from_elf");
        let (memory_set, ustack_base, entry_point) = MemorySet::from_elf(elf_data);
        let new_token = memory_set.token();
        // substitute memory_set
        //trace!("kernel: exec .. substitute memory_set");
        self.inner_exclusive_access().memory_set = memory_set;
        // then we alloc user resource for main thread again
        // since memory_set has been changed
        //trace!("kernel: exec .. alloc user resource for main thread again");
        let task = self.inner_exclusive_access().get_task(0);
        let mut task_inner = task.inner_exclusive_access();
        task_inner.res.as_mut().unwrap().ustack_base = ustack_base;
        task_inner.res.as_mut().unwrap().alloc_usr_res();
        task_inner.trap_ctx_ppn = task_inner.res.as_mut().unwrap().trap_ctx_ppn();
        // push arguments on user stack
        //trace!("kernel: exec .. push arguments on user stack");
        let mut user_sp = task_inner.res.as_mut().unwrap().ustack_top();
        user_sp -= (args.len() + 1) * core::mem::size_of::<usize>();
        let argv_base = user_sp;
        let mut argv: Vec<_> = (0..=args.len())
            .map(|arg| {
                translated_refmut(
                    new_token,
                    (argv_base + arg * core::mem::size_of::<usize>()) as *mut usize,
                )
            })
            .collect();
        *argv[args.len()] = 0;
        for i in 0..args.len() {
            user_sp -= args[i].len() + 1;
            *argv[i] = user_sp;
            let mut p = user_sp;
            for c in args[i].as_bytes() {
                *translated_refmut(new_token, p as *mut u8) = *c;
                p += 1;
            }
            *translated_refmut(new_token, p as *mut u8) = 0;
        }
        // make the user_sp aligned to 8B for k210 platform
        user_sp -= user_sp % core::mem::size_of::<usize>();
        // initialize trap_cx
        //trace!("kernel: exec .. initialize trap_cx");
        let mut trap_cx = TrapContext::app_init_context(
            entry_point,
            user_sp,
            KERNEL_SPACE.exclusive_access().token(),
            task.kstack.get_top(),
            trap_handler as usize,
        );
        trap_cx.x[10] = args.len();
        trap_cx.x[11] = argv_base;
        *task_inner.get_trap_cx() = trap_cx;
    }
}

impl ProcessControlBlockInner {

    pub fn alloc_tid(&mut self) -> usize {
        self.task_res_allocator.alloc()
    }

    pub fn dealloc_tid(&mut self, tid: usize) {
        self.task_res_allocator.dealloc(tid);
    } 

    /// Get thread counts.
    pub fn thread_count(&self) -> usize {
        self.tasks.len()
    }

    /// get task by `tid`, and clone it.
    pub fn get_task(&self, tid: usize) -> Arc<TaskControlBlock> {
        Arc::clone(self.tasks[tid].as_ref().unwrap())
    }

    pub fn is_zombie(&self) -> bool {
        self.is_zombie
    }

    /// allocate a file descriptor.
    pub fn alloc_fd(&mut self) -> usize {
        if let Some(fd) = (0..self.fd_table.len()).find(
            |fd|{self.fd_table[*fd].is_none()}
        ) {
            fd
        } else {
            self.fd_table.push(None);
            self.fd_table.len() - 1
        }
    }
}


#[repr(C)]
#[derive(Clone, Copy)]
pub struct TaskInfo{
    pub status: TaskStatus,
    pub syscall_times: [u8; MAX_SYSCALL_NUM],
    pub time: usize, // personal modify, record both kernel_time and user_time.
}

impl TaskInfo {
    pub fn new() -> Self {
        TaskInfo {
            status: TaskStatus::UnInit,
            syscall_times: [0; MAX_SYSCALL_NUM],
            time: 0,
        }
    }
}
