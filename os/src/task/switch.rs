use core::arch::{asm, global_asm};
use super::context::TaskContext;

global_asm!(include_str!("switch.S"));

unsafe extern "C" {
    pub unsafe fn __switch(
        current_task_cx_ptr: *mut TaskContext,
        next_task_cx_ptr: *const TaskContext,
    );
}
