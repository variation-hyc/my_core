use lazy_static::lazy_static;
use crate::sbi::shutdown;
use crate::sync::up::UPSafeCell;
use core::arch::asm;
use crate::println;
use crate::logging;
use log::*;
use crate::trap::context::TrapContext;

//app manager
const MAX_APP_NUM:usize = 16;
const APP_BASE_ADDRESS:usize = 0x80400000;
const APP_SIZE_LIMIT:usize = 0x20000;
//stack
pub const USER_STACK_SIZE: usize = 4096 ;
const KERNEL_STACK_SIZE: usize = 4096 * 2;

#[repr(align(4096))]
struct KernelStack {
    data: [u8; KERNEL_STACK_SIZE],
}

impl KernelStack {
    fn get_sp(&self) -> usize { //bottom of kernel stack
        self.data.as_ptr() as usize + KERNEL_STACK_SIZE
    }
    pub fn push_context(&self, cx: TrapContext) -> &'static mut TrapContext {
        let cx_ptr = (self.get_sp() - core::mem::size_of::<TrapContext>()) as *mut TrapContext;
        unsafe {
            *cx_ptr = cx;
        }
        unsafe { cx_ptr.as_mut().unwrap() }
    }
}

#[repr(align(4096))]
struct UserStack {
    data: [u8; USER_STACK_SIZE],
}

impl UserStack {
    fn get_sp(&self) -> usize {
        self.data.as_ptr() as usize + USER_STACK_SIZE
    }
}

static KERNEL_STACK: KernelStack = KernelStack { data: [0; KERNEL_STACK_SIZE] };
static USER_STACK: UserStack = UserStack { data: [0; USER_STACK_SIZE] };


pub struct AppManager{
    num_app: usize,
    cur_app: usize,
    app_start: [usize; MAX_APP_NUM + 1],
}

impl AppManager {
    pub fn load_app(&self, app_id: usize) {// load from .data section to 0x80400000
        if app_id >= self.num_app {
            panic!("All applications completed!");
            shutdown(false);
        }
        println!("[kernel] Loading app_{}", app_id);
        // clear app area, 
        unsafe{
            core::slice::from_raw_parts_mut(
                APP_BASE_ADDRESS as *mut u8,
                APP_SIZE_LIMIT
            ).fill(0);
            let app_src = core::slice::from_raw_parts(
                self.app_start[app_id] as *const u8,
                self.app_start[app_id + 1] - self.app_start[app_id],
            );
            //info!("App id : {},  Source: {:#x} to {:#x}", app_id ,self.app_start[app_id], self.app_start[app_id + 1]);
            let app_dst = core::slice::from_raw_parts_mut(
                APP_BASE_ADDRESS as *mut u8,
                app_src.len()
            );
            app_dst.copy_from_slice(app_src);
            // memory fence about fetching the instruction memory
            asm!("fence.i");
        }
    }

    pub fn printf_app_info(&self) {
        println!("[kernel] num_app = {}", self.num_app);
        for i in 0..self.num_app {
            println!("[kernel] app_{}, {:#x}, {:#x}", i, self.app_start[i], self.app_start[i + 1]);
        }
    }

    pub fn get_current_app(&self) -> usize {
        self.cur_app
    }

    pub fn move_to_next_app(&mut self) {
        self.cur_app += 1;
    }
}

// create an instance of AppManager and initialize it.
lazy_static!{
    pub static ref APP_MANAGER: UPSafeCell<AppManager> = unsafe {UPSafeCell::new({//get app location from link_app.S 
        unsafe extern "C" {fn _num_app();}
        let num_app_ptr = _num_app as usize as *const usize;
        let num_app = num_app_ptr.read_volatile(); 
        let mut app_start = [0; MAX_APP_NUM + 1];
        let app_start_raw: &[usize] = core::slice::from_raw_parts(
            num_app_ptr.add(1), num_app + 1
        );
        app_start[..=num_app].copy_from_slice(app_start_raw) ;
        AppManager {
            num_app,
            cur_app : 0,
            app_start,
        }
    }
    )};
}

pub fn get_app_load_range() -> (usize, usize){
    let ref_manager = APP_MANAGER.exclusive_access();
    let app_num = ref_manager.get_current_app();
    let app_size = ref_manager.app_start[app_num] - ref_manager.app_start[app_num - 1];
    (APP_BASE_ADDRESS, APP_BASE_ADDRESS + app_size)
}

pub fn get_user_stack_range() -> (usize, usize){
    (USER_STACK.get_sp() - USER_STACK_SIZE, USER_STACK.get_sp())
}

pub fn get_app_legal_area() -> ((usize, usize),(usize, usize)){
    (get_app_load_range(), get_user_stack_range())
}

pub fn init(){
    print_app_info();
}

fn print_app_info(){
    APP_MANAGER.exclusive_access().printf_app_info();
    info!("KERNEL_STACK top is {:#x}", KERNEL_STACK.get_sp());
    info!("USER_STACK top is {:#x}", USER_STACK.get_sp());
}

pub fn run_next_app() -> !{
    let mut app_manager = APP_MANAGER.exclusive_access();
    let cur_app = app_manager.get_current_app(); 
    unsafe {
        app_manager.load_app(cur_app);
    }
    app_manager.move_to_next_app();
    drop(app_manager);//drop manually to release resources, otherwise there will be multiple mutable RefMut.
    unsafe extern "C" {unsafe fn __restore(cx_addr: usize);}
    unsafe {
        __restore(KERNEL_STACK.push_context(TrapContext::app_init_context(APP_BASE_ADDRESS, USER_STACK.get_sp())
        ) as *const _ as usize);
    }
    panic!("Unreachable in batch::run_current_app!");
}
