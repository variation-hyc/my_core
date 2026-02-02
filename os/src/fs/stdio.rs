//! Stdin and Stdout.
use crate::{print, sbi::console_getchar, task::suspend_current_and_run_next};

use super::{File, Stat, StatMode};

pub struct Stdin;
pub struct Stdout;

impl File for Stdin {
    fn readable(&self) -> bool {
        true
    }

    fn writable(&self) -> bool {
        false
    }

    fn read(&self, mut buf: crate::mm::UserBuffer) -> usize {
        assert_eq!(buf.len() ,1);
        let mut c: usize;
        // busy loop
        loop {
            c = console_getchar();
            if (c == 0) {
                suspend_current_and_run_next();
                continue;
            } else {
                break;
            }
        }
        let ch = c as u8;
        unsafe {
            buf.buffers[0].as_mut_ptr().write_volatile(ch);
        }
        1
    }

    fn write(&self, buf: crate::mm::UserBuffer) -> usize {
        panic!("Can not write to Stdin!");
    }

    fn get_stat(&self) -> Option<Stat> {
        let mut stat = Stat::default();
        stat.dev = 1;
        stat.mode = StatMode::S_IFCHR;
        Some(stat)
    }
}

impl File for Stdout {
    fn readable(&self) -> bool {
        false
    }

    fn writable(&self) -> bool {
        true
    }

    fn read(&self, buf: crate::mm::UserBuffer) -> usize {
        panic!("Can not read Stdout!");
    }

    fn write(&self, buf: crate::mm::UserBuffer) -> usize {
        for buffer in buf.buffers.iter() {
            print!("{}", core::str::from_utf8(*buffer).unwrap());
        }
        buf.len()
    }

    fn get_stat(&self) -> Option<Stat> {
        let mut stat = Stat::default();
        stat.dev = 1;
        stat.mode = StatMode::S_IFCHR;
        Some(stat)
    }
}