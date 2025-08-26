#![no_std]
use riscv::register::sstatus::{self, SPP, Sstatus};
#[repr(C)]
pub struct TrapContext { // member's order matters ! Must be consistant with trap.S
    pub x: [usize; 32], //x0 - x31
    pub sstatus: Sstatus, //privilege level 
    pub sepc: usize,// address of the last instruction before an exception.
}

impl TrapContext {
    pub fn set_sp(&mut self, sp:usize) {
        self.x[2] = sp;
    }

    pub fn app_init_context(entry: usize, sp: usize) -> Self{
        let mut sstatus = sstatus::read();
        sstatus.set_spp(SPP::User);
        let mut cx = Self {
            x: [0; 32],
            sstatus,
            sepc: entry,
        };
        cx.set_sp(sp);
        cx
    }
}