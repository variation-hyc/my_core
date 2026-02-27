#![no_std]
#![no_main]

#[macro_use]
extern crate user_lib;
use user_lib::{fork, wait, mailread ,mailwrite, yield_};

#[unsafe(no_mangle)]
pub fn main(_argc: usize, _argv: &[&str]) -> i32 {
    let pid = fork();
    if pid == 0{ // child process.
        let buf = &mut [0u8; 256];
        let len = 30;
        loop {
            let read_len = mailread(buf.as_mut_ptr(), len);
            if read_len > 0 {
                let read_str = &buf[0..read_len as usize].to_vec();
                let read_str = core::str::from_utf8(read_str).unwrap();
                println!("mail content: {}", read_str);
                break;
            } else {
                yield_();
            }
        }
    } else { // parent process.
        let write_str = "Hello world!";
        let buf = write_str.as_bytes();
        mailwrite(pid as usize, buf.as_ptr(), buf.len());
        let mut child_exit_code = 0;
        wait(&mut child_exit_code);
    }
    0
}