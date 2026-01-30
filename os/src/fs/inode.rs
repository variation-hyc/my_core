use alloc::{sync::Arc, vec::Vec};
use lazy_static::*;
use easy_fs::{EasyFileSystem, Inode};
use crate::{drivers::block::BLOCK_DEVICE, fs::File, mm::UserBuffer, println, sync::UPSafeCell};

pub struct OSInode {
    readable: bool,
    writable: bool,
    inner: UPSafeCell<OSInodeInner>,
}

pub struct OSInodeInner {
    offset: usize,
    inode: Arc<Inode>,
}

impl OSInode {
    pub fn new(
        readable: bool,
        writable: bool,
        inode: Arc<Inode>,
    ) -> Self {
        Self {
            readable,
            writable,
            inner: unsafe {UPSafeCell::new(OSInodeInner {
                offset: 0,
                inode,
            })}
        }
    }

    pub fn read_all(&self) -> Vec<u8> {
        let mut inner_exclusive = self.inner.exclusive_access();
        let file_size = inner_exclusive.inode.file_size();
        let mut read_vec: Vec<u8> = Vec::with_capacity(file_size);
        let mut buffer = [0u8; 512];
        loop {
            let len = inner_exclusive.inode.read_at(inner_exclusive.offset, &mut buffer);
            if len == 0{
                return read_vec;
            }
            inner_exclusive.offset += len;
            read_vec.extend_from_slice(&buffer[..len]);
        }
        read_vec
    }
}

impl File for OSInode {
    fn readable(&self) -> bool {
        self.readable
    }
    fn writable(&self) -> bool {
        self.writable
    }
    fn read(&self, mut buf: UserBuffer) -> usize {
        let mut inner = self.inner.exclusive_access();
        let mut total_read_size: usize = 0;
        for slice in buf.buffers.iter_mut() {
            let read_size = inner.inode.read_at(inner.offset, *slice);
            if read_size == 0 {
                break;
            }
            inner.offset += read_size;
            total_read_size += read_size;
        }
        total_read_size
    }

    fn write(&self, buf: UserBuffer) -> usize {
        let mut inner = self.inner.exclusive_access();
        let mut total_write_len: usize = 0;
        for slice in buf.buffers.iter() {
            let write_size = inner.inode.write_at(inner.offset, slice);
            assert_eq!(write_size, slice.len());
            inner.offset += write_size;
            total_write_len += write_size;
        }
        total_write_len
    }
}

lazy_static! {
    pub static ref ROOT_INODE: Arc<Inode> = {
        let efs = EasyFileSystem::open(BLOCK_DEVICE.clone());
        Arc::new(EasyFileSystem::root_inode(&efs))
    };
}

pub fn list_apps() {
    println!("/**** APPS ****");
    for app in ROOT_INODE.ls() {
        println!("{}", app);
    }
    println!("**************/");
}

bitflags! {
    pub struct OpenFlags: u32 {
        const RDONLY = 0;
        const WRONLY = 1 << 0;
        const RDWR = 1 << 1;
        const CREATE = 1 << 9;
        const TRUNC = 1 << 10;
    }
}

impl OpenFlags {
    /// return (readable, wirtalbe)
    pub fn read_write(&self) -> (bool, bool) {
        if self.is_empty() {
            (false, false)
        } else if self.contains(Self::WRONLY) {
            (false, true)
        } else{
            (true, true)
        }
    }
}

pub fn open_file(name: &str, flags: OpenFlags) -> Option<Arc<OSInode>> {
    let (r, w) = flags.read_write();
    if flags.contains(OpenFlags::CREATE) {
        if let Some(inode) = ROOT_INODE.find(name) {
            // clear size.
            inode.clear();
            Some(Arc::new(OSInode::new(r, w, inode)))
        } else {
            // create file
            ROOT_INODE.create(name)
                .map(|inode|{
                    Arc::new(OSInode::new(
                        r,
                        w,
                        inode
                    ))
                })
        }
    } else {
        ROOT_INODE.find(name)
            .map(|inode| {
                if flags.contains(OpenFlags::TRUNC) {
                    inode.clear();
                }
                Arc::new(
                    OSInode::new(
                        r, 
                        w,
                        inode,
                    )
                )
            })
    }
}

pub fn link_file(name: &str, old_name: &str){
    assert_ne!(name, old_name, "[link_file]: Try to link itself!");
    let old_inode_num: u32 = ROOT_INODE.find_inode_id_neatly(old_name)
        .unwrap_or({panic!("[link_file]: Invalid name!")});
    ROOT_INODE.link_to_existed(name, old_inode_num);
}

pub fn unlink_file(name: &str) {
    assert!(file_exist(name), "[unlink_file]: Try to unlink non-existed file!");
    ROOT_INODE.unlink_existed(name);
}

pub fn file_exist(name: &str) -> bool {
    ROOT_INODE.find_inode_id_neatly(name).is_some()
}