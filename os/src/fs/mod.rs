use crate::mm::UserBuffer;

mod inode;
mod stdio;

pub trait File: Send + Sync {
    // Is readable?
    fn readable(&self) -> bool;
    // Is writable?
    fn writable(&self) -> bool;
    // Read into buf, and return read size.
    fn read(&self, buf: UserBuffer) -> usize;
    // write into buf, and return write size.
    fn write(&self, buf: UserBuffer) -> usize;
}

pub use stdio::{Stdin, Stdout};
pub use inode::{list_apps, open_file, link_file, unlink_file, file_exist, OpenFlags, OSInode};