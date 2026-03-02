use core::cell::RefMut;
use core::iter::empty;
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::task;
use alloc::vec;
use alloc::vec::{Vec};

use crate::mm::{KERNEL_SPACE, translated_refmut};
use crate::mm::address::{PhysPageNum, VirtAddr};
use crate::mm::memory_set::{MemorySet, MapPermission};
use crate::sync::up::UPSafeCell;
use crate::task::mail::MailBox;
use super::{pid_alloc, KernelStack, PidHandle, TaskContext, SchedEntity};
use crate::trap::{trap_handler, TrapContext};
use crate::{config::*, println};
use crate::fs::{File, Stdin, Stdout};
use crate::task::signal::{MAX_SIG, SignalFlags};
use crate::task::action::SignalActions;

pub struct ProcessControlBlock {
    pid: usize,
    inner: UPSafeCell<ProcessControlBlockInner>,
}

pub struct ProcessControlBlockInner {
    // is zombie process or not.
    pub is_zombie: bool,
    // memory set of this process.
    pub memory_set: MemorySet,
    // parent process.
    pub parent: Option<Weak<TaskControlBlock>>,
    // children process.
    pub children: Vec<Arc<TaskControlBlock>>,
    // exit code.
    pub exit_code: i32,
    // file descriptor table.
    pub fd_table: Vec<Option<Arc<dyn File + Send + Sync>>>,
    // signals needed to be handled.
    pub signals: SignalFlags,
    // tasks(threads) it dominate.
    pub tasks: Vec<Option<Arc<TaskControlBlock>>>,

}



pub struct TaskControlBlock {
    // immutable
    pub process: Weak<ProcessControlBlock>, 
    // kernel stack corresponding to its process.
    pub kernel_stack: KernelStack,
    // mutable
    inner: UPSafeCell<TaskControlBlockInner>,
}

impl ProcessControlBlock {
    pub fn inner_exclusive_access(&self) -> RefMut<'_, ProcessControlBlockInner> {
        self.inner.exclusive_access()
    }

    pub fn get_pid(&self) -> usize {
        self.pid
    }

    pub fn new(elf_data: &[u8]) -> Self {
        let (memory_set, user_sp, entry_point) = MemorySet::from_elf(elf_data);
        let trap_cx_ppn = memory_set
            .translate(VirtAddr(TRAP_CONTEXT_BASE)
            .into())
            .unwrap()
            .ppn();
        let pid_handle = pid_alloc();
        let kernel_stack: KernelStack = KernelStack::new(&pid_handle);
        let kernel_stack_top = kernel_stack.get_top();
        let task_control_block = Self {
            pid: pid_handle,
            kernel_stack,
            inner: unsafe { UPSafeCell::new(TaskControlBlockInner {
                    task_status: TaskStatus::Ready,
                    task_cx: TaskContext::goto_trap_return(kernel_stack_top),
                    memory_set,
                    trap_cx_ppn,
                    base_size:user_sp,
                    sched_entity: SchedEntity::new(),
                    parent: None,
                    children: Vec::new(),
                    exit_code: 0,
                    user_time: 0,
                    kernel_time: 0,
                    fd_table: vec![
                        // 0 -> Stdin,
                        Some(Arc::new(Stdin)),
                        // 1 -> Stdout,
                        Some(Arc::new(Stdout)),
                        // 2 -> Stderr, (TODO),
                        Some(Arc::new(Stdout)),
                    ],
                    signal_mask: SignalFlags::empty(),
                    signal_actions: SignalActions::default(),
                    signals: SignalFlags::empty(),
                    killed: false,
                    frozen: false,
                    handling_sig: -1,
                    trap_ctx_backup: None,
                    mailbox: MailBox::new(),
                })
            }
        };
        let trap_cx = task_control_block.inner_exclusive_access().get_trap_cx();
        *trap_cx = TrapContext::app_init_context(
            entry_point, 
            user_sp, 
            KERNEL_SPACE.exclusive_access().token(), 
            kernel_stack_top, 
            trap_handler as usize,
        );
        task_control_block
    }

    /// Load a new elf to replace the original application address space and start execution.
    pub fn exec(&self, elf_data: &[u8], args: Vec<String>) {
        // memory_set with elf program headers/trampoline/trap context/user stack
        let (memory_set, mut user_sp, entry_point) = MemorySet::from_elf(elf_data);
        let trap_cx_ppn = memory_set
            .translate(VirtAddr::from(TRAP_CONTEXT_BASE).into())
            .unwrap()
            .ppn();
        // push arguments on user stack
        user_sp -= (args.len() + 1) * core::mem::size_of::<usize>();
        let argv_base = user_sp;
        let mut argv: Vec<_> = (0..=args.len())
            .map(|arg| {
                translated_refmut(
                    memory_set.token(),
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
                *translated_refmut(memory_set.token(), p as *mut u8) = *c;
                p += 1;
            }
            *translated_refmut(memory_set.token(), p as *mut u8) = 0;
        }
        // make the user_sp aligned to 8B for k210 platform
        user_sp -= user_sp % core::mem::size_of::<usize>();

        // **** access current TCB exclusively
        let mut inner = self.inner_exclusive_access();
        // substitute memory_set
        inner.memory_set = memory_set;
        // update trap_cx ppn
        inner.trap_cx_ppn = trap_cx_ppn;
        // initialize trap_cx
        let mut trap_cx = TrapContext::app_init_context(
            entry_point,
            user_sp,
            KERNEL_SPACE.exclusive_access().token(),
            self.kernel_stack.get_top(),
            trap_handler as usize,
        );
        trap_cx.x[10] = args.len();
        trap_cx.x[11] = argv_base;
        *inner.get_trap_cx() = trap_cx;
        // **** release current PCB
    }

    /// parent process fork the child process.
    pub fn fork(self: &Arc<TaskControlBlock>) -> Arc<TaskControlBlock> {
        // ---- access parent PCB exclusively
        let mut parent_inner = self.inner_exclusive_access();
        // copy user space(include trap context)
        let memory_set = MemorySet::from_existed_user(
            &parent_inner.memory_set
        );
        let trap_cx_ppn = memory_set
            .translate(VirtAddr::from(TRAP_CONTEXT_BASE).into())
            .unwrap()
            .ppn();
        // alloc a pid and a kernel stack in kernel space
        let pid_handle = pid_alloc();
        let kernel_stack = KernelStack::new(&pid_handle);
        let kernel_stack_top = kernel_stack.get_top();
        let mut new_fd_table: Vec<Option<Arc<dyn File + Send + Sync>>> = Vec::new();
        for fd in parent_inner.fd_table.iter() {
            if let Some(file) = fd {
                new_fd_table.push(Some((file.clone())));
            } else {
                new_fd_table.push(None);
            }
        }
        let task_control_block = Arc::new(TaskControlBlock {
            pid: pid_handle,
            kernel_stack,
            inner: unsafe { UPSafeCell::new(TaskControlBlockInner {
                trap_cx_ppn,
                base_size: parent_inner.base_size,
                task_cx: TaskContext::goto_trap_return(kernel_stack_top),
                task_status: TaskStatus::Ready,
                memory_set,
                sched_entity: SchedEntity::new(),
                parent: Some(Arc::downgrade(self)),
                children: Vec::new(),
                exit_code: 0,
                kernel_time: 0,
                user_time: 0,
                fd_table: new_fd_table,
                signal_actions: parent_inner.signal_actions.clone(),
                signal_mask: parent_inner.signal_mask.clone(),
                signals: parent_inner.signals.clone(),
                killed: false,
                frozen: false,
                handling_sig: -1,
                trap_ctx_backup: None,
                mailbox: MailBox::new(),
            })},
        });
        // add child
        parent_inner.children.push(task_control_block.clone());
        // modify kernel_sp in trap_cx
        // **** access children PCB exclusively
        let trap_cx = task_control_block.inner_exclusive_access().get_trap_cx();
        trap_cx.kernel_sp = kernel_stack_top;
        // return
        task_control_block
        // ---- stop exclusively accessing parent/children PCB automatically
    }
    
    /// create a new process by [elf_data], and start execution.
    pub fn spawn(self: &Arc<TaskControlBlock>, elf_data: &[u8]) -> Arc<TaskControlBlock> {
        // ---- access parent PCB exclusively
        let mut parent_inner = self.inner_exclusive_access();
        let (memory_set, user_sp, entry_point) = MemorySet::from_elf(elf_data);
        let trap_cx_ppn = memory_set
            .translate(VirtAddr::from(TRAP_CONTEXT_BASE).into())
            .unwrap()
            .ppn();
        // alloc a pid and a kernel stack in kernel space
        let pid_handle = pid_alloc();
        let kernel_stack = KernelStack::new(&pid_handle);
        let kernel_stack_top = kernel_stack.get_top();
        let task_control_block = Arc::new(TaskControlBlock {
            pid: pid_handle,
            kernel_stack,
            inner: unsafe { UPSafeCell::new(TaskControlBlockInner {
                trap_cx_ppn,
                base_size: parent_inner.base_size,
                task_cx: TaskContext::goto_trap_return(kernel_stack_top),
                task_status: TaskStatus::Ready,
                memory_set,
                sched_entity: SchedEntity::new(),
                parent: Some(Arc::downgrade(self)),
                children: Vec::new(),
                exit_code: 0,
                kernel_time: 0,
                user_time: 0,
                fd_table: vec![
                    // 0 -> Stdin,
                    Some(Arc::new(Stdin)),
                    // 1 -> Stdout,
                    Some(Arc::new(Stdout)),
                    // 2 -> Stderr,
                    Some(Arc::new(Stdout)),
                ],
                signal_actions: SignalActions::default(),
                signal_mask: SignalFlags::empty(),
                signals: SignalFlags::empty(),
                killed: false,
                frozen: false,
                handling_sig: -1,
                trap_ctx_backup: None,
                mailbox: MailBox::new(),
            })},
        });
        let mut inner = task_control_block.inner_exclusive_access();
        let trap_cx = inner.get_trap_cx();
        *trap_cx = TrapContext::app_init_context(
            entry_point,
            user_sp,
            KERNEL_SPACE.exclusive_access().token(),
            self.kernel_stack.get_top(),
            trap_handler as usize,
        );
        drop(inner);
        // add child
        parent_inner.children.push(task_control_block.clone());
        // modify kernel_sp in trap_cx
        // **** access children PCB exclusively
        let trap_cx = task_control_block.inner_exclusive_access().get_trap_cx();
        trap_cx.kernel_sp = kernel_stack_top;
        // return
        task_control_block
        // ---- stop exclusively accessing parent/children PCB automatically  
    }

}

pub struct TaskControlBlockInner {
    pub task_status: TaskStatus,
    pub task_cx: TaskContext,
    pub memory_set: MemorySet,// memory set of this task
    pub trap_cx_ppn: PhysPageNum,// physical page number of trap context in user space
    pub base_size: usize,// size of app data, from 0x0 to user stack bottom
    pub sched_entity: SchedEntity, // struct for process scheduling.
    pub parent: Option<Weak<TaskControlBlock>>, // parent process.
    pub children: Vec<Arc<TaskControlBlock>>, // 
    pub exit_code: i32,
    pub kernel_time: usize,
    pub user_time: usize,
    //pub syscall_times: [u8; MAX_SYSCALL_NUM],
    pub fd_table: Vec<Option<Arc<dyn File + Send + Sync>>>,
    pub signal_mask: SignalFlags,
    pub signal_actions: SignalActions,
    pub signals: SignalFlags,
    pub killed: bool,
    pub frozen: bool,
    // the signal which is being handling.
    pub handling_sig: isize,
    pub trap_ctx_backup: Option<TrapContext>,
    pub mailbox: MailBox,
}

impl TaskControlBlockInner {
    /// get the trap context
    pub fn get_trap_cx(&self) -> &'static mut TrapContext {
        self.trap_cx_ppn.get_mut()
    }
    /// get the user token
    pub fn get_user_token(&self) -> usize {
        self.memory_set.token()
    }

    /// get task status
    fn get_status(&self) -> TaskStatus {
        self.task_status
    }

    pub fn is_zombie(&self) -> bool {
        self.task_status == TaskStatus::Zombie
    }

    pub fn set_priority(&mut self, prio: isize) -> isize {
        if prio >= 2 {
            self.sched_entity.priority = prio as usize;
            prio
        } else {
            -1
        }
    }
    
    /// alloc a unused file descriptor.
    pub fn alloc_fd(&mut self) -> usize {
        if let Some(fd) = (0..self.fd_table.len()).find(|idx| {self.fd_table[*idx].is_none()}) {
            fd
        } else {
            self.fd_table.push(None);
            self.fd_table.len() - 1
        }
    }

}

/*
 */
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