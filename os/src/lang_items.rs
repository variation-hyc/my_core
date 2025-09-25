use core::panic::PanicInfo;
use crate::{println, sbi::shutdown};
use crate::backtrace;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    if let Some(location) = info.location() {
        println!(
            "[kernel] Panicked at {}:{} {}",
            location.file(),
            location.line(),
            info.message(),
        );
    } else {
        println!("[kernel] Panicked: {}", info.message());
    }
    //backtrace::print_call_stack();
    shutdown(true)
}