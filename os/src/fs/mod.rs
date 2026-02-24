use crate::mm::UserBuffer;

mod inode;
mod stdio;
mod pipe;

pub trait File: Send + Sync {
    // Is readable?
    fn readable(&self) -> bool;
    // Is writable?
    fn writable(&self) -> bool;
    // Read into buf, and return read size.
    fn read(&self, buf: UserBuffer) -> usize;
    // write into buf, and return write size.
    fn write(&self, buf: UserBuffer) -> usize;
    // get file state.
    fn get_stat(&self) -> Option<Stat> {None}
}

/// The stat of a inode
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Stat {
    /// ID of device containing file
    pub dev: u64,
    /// inode number
    pub ino: u64,
    /// file type and mode
    pub mode: StatMode,
    /// number of hard links
    pub nlink: u32,
    /// unused pad
    pad: [u64; 7],
}

impl Stat {
    pub fn new(ino: u64, mode: StatMode, nlink: u32) -> Self {
        Self {
            dev: 0,
            ino, 
            mode,
            nlink,
            pad: [0u64; 7],
        }
    }
}

impl Default for Stat {
    fn default() -> Self {
        Self {
            dev: 0,
            ino: 0,
            mode: StatMode::NULL,
            nlink: 0,
            pad: [0u64; 7]
        }       
    }
}

bitflags! {
    /// The mode of a inode
    /// whether a directory or a file
    pub struct StatMode: u32 {
        /// null
        const NULL  = 0;
        /// directory
        const DIR   = 0o040000;
        /// ordinary regular file
        const FILE  = 0o100000;
        /// stdin/stdout.
        const S_IFCHR =0o020000; 
    }
}

pub use stdio::{Stdin, Stdout};
pub use inode::{list_apps, open_file, link_file, unlink_file, file_exist, ls_root, OpenFlags, OSInode};
pub use pipe::{make_pipe};