//!An easy file system isolated from the kernel
#![no_std]
#![deny(missing_docs)]

extern crate alloc;
extern crate lazy_static;
extern crate spin;
mod block_dev;
mod block_cache;
mod layout;
mod bitmap;
mod efs;
mod vfs;

/// Use a block size of 512 bytes
pub const BLOCK_SIZE: usize = 512;
pub use block_dev::{BlockDevice};
pub use bitmap::{Bitmap};
pub use efs::EasyFileSystem;
pub use vfs::{Inode};