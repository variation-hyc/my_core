#![no_std]
use riscv::register::sstatus::{self, SPP, Sstatus};
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct TrapContext { // member's order matters ! Must be consistant with trap.S
    pub x: [usize; 32], //x0 - x31
    pub sstatus: Sstatus, //privilege level 
    pub sepc: usize,// address of the last instruction before an exception.
    pub kernel_satp: usize, // start of kernel page table.
    pub kernel_sp: usize, // 
    pub trap_handler: usize,
}

impl TrapContext {
    pub fn set_sp(&mut self, sp:usize) {
        self.x[2] = sp;
    }

    pub fn app_init_context(entry: usize, sp: usize ,kernel_satp: usize, kernel_sp: usize, trap_handler: usize) -> Self{
        let mut sstatus = sstatus::read();
        sstatus.set_spp(SPP::User);
        let mut cx = Self {
            x: [0; 32],
            sstatus,
            sepc: entry,
            kernel_satp,
            kernel_sp,
            trap_handler,
        };
        cx.set_sp(sp);
        cx
    }

    
}