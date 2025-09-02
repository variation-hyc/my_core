use core::arch::asm;

use crate::config::*;
use crate::trap::context::TrapContext;

#[repr(align(4096))]
#[derive(Clone, Copy)]
pub struct KernelStack {
    data: [u8; KERNEL_STACK_SIZE],
}

#[repr(align(4096))]
#[derive(Clone, Copy)]
pub struct UserStack {
    data: [u8; USER_STACK_SIZE],
}

impl KernelStack {
    pub fn get_sp(&self) -> usize { //bottom of kernel stack
        self.data.as_ptr() as usize + KERNEL_STACK_SIZE
    }

    pub fn push_context(&self, cx: TrapContext) -> usize {
        let cx_ptr = (self.get_sp() - core::mem::size_of::<TrapContext>()) as *mut TrapContext;
        unsafe {
            *cx_ptr = cx;
        }
        cx_ptr as usize
    }
}

impl UserStack {
    pub fn get_sp(&self) -> usize {
        self.data.as_ptr() as usize + USER_STACK_SIZE
    }
}

// stacks for all apps
pub static KERNEL_STACK:[KernelStack; MAX_APP_NUM] = [KernelStack { data: [0; KERNEL_STACK_SIZE] }; MAX_APP_NUM];
pub static USER_STACK:[UserStack; MAX_APP_NUM] = [UserStack { data: [0; USER_STACK_SIZE] }; MAX_APP_NUM];

pub fn get_base_i(i:usize) -> usize { // load base of the i th app
    APP_BASE_ADDRESS + i * APP_SIZE_LIMIT
}

pub fn get_num_app() -> usize { // get number of apps.
    unsafe extern "C" {unsafe fn _num_app();}
    unsafe {(_num_app as usize as *const usize).read_volatile()}
}

pub fn load_apps(){
    unsafe extern "C" {unsafe fn _num_app();}
    let num_app_ptr = _num_app as usize as *const usize;
    let num_app = get_num_app();
    let app_start = unsafe {core::slice::from_raw_parts(num_app_ptr.add(1), num_app + 1)};
    for i in 0..num_app {
        //clear app area
        (get_base_i(i)..get_base_i(i) + APP_SIZE_LIMIT).for_each(|addr| 
            unsafe {(addr as *mut u8).write_volatile(0)});
        //copy app from .data section to memory
        let src = unsafe {
            core::slice::from_raw_parts(app_start[i] as *const u8, app_start[i+1] - app_start[i])
        };
        let dst = unsafe {
            core::slice::from_raw_parts_mut(get_base_i(i) as *mut u8, src.len())
        };
        dst.copy_from_slice(src);
    }
    unsafe {
        asm!("fence.i");
    }
}

pub fn init_app_cx(app_id:usize) -> usize{
    KERNEL_STACK[app_id].push_context(
        TrapContext::app_init_context(get_base_i(app_id), USER_STACK[app_id].get_sp()) 
    )
}