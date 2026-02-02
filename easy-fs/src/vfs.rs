#![allow(unused)]

use core::{iter::empty};
use alloc::{string::{String, ToString}, sync::Arc, vec::Vec};
use spin::{Mutex, MutexGuard};
use crate::{BLOCK_SIZE, BlockDevice, block_cache::{self, get_block_cache}, efs::EasyFileSystem, layout::{DIRENT_SZ, DirEntry, DiskInode, DiskInodeType}};

/// Virtual file system layer over easy-fs
pub struct Inode {
    block_id: usize,
    block_offset: usize,
    fs: Arc<Mutex<EasyFileSystem>>,
    block_device: Arc<dyn BlockDevice>,
}

impl Inode {
    /// Call a function over a disk inode to read it
    fn read_disk_inode<V> (&self, f: impl FnOnce(&DiskInode) -> V) -> V {
        get_block_cache(self.block_id,
            Arc::clone(&self.block_device))
            .lock()
            .read(self.block_offset, f)
    }
    /// Call a function over a disk inode to modify it
    fn modify_disk_inode<V> (&self, f: impl  FnOnce(&mut DiskInode) -> V) -> V {
        get_block_cache(
            self.block_id,
            Arc::clone(&self.block_device))
            .lock()
            .modify(self.block_offset, f)
    } 

    /// read file size of this file.
    pub fn file_size(&self) -> usize {
        self.read_disk_inode(|inode| {
            inode.size as usize 
        })
    }

    /// Create a vfs inode
    pub fn new(
        block_id: u32,
        block_offset: usize,
        fs: Arc<Mutex<EasyFileSystem>>,
        block_device: Arc<dyn BlockDevice>,
    ) -> Self {
        Self {
            block_id: block_id as usize,
            block_offset,
            fs,
            block_device,
        }
    }

    /// Only called by ROOT_INODE. find file named [name].
    pub fn find(&self, name: &str) -> Option<Arc<Inode>> {
        let fs = self.fs.lock();
        self.read_disk_inode(|disk_inode| {
            self.find_inode_id(name, disk_inode)
            .map(|inode_id| {
                let (block_id, block_offset) = fs.disk_inode_pos(inode_id);
                Arc::new(Self::new(
                    block_id,
                    block_offset,
                    self.fs.clone(),
                    self.block_device.clone(),
                ))
            })
        })
    }

    /// Only called by ROOT_INODE. find file's inode id with [name] under [disk_inode] dir.
    fn find_inode_id(&self, name: &str, disk_inode: &DiskInode) -> Option<u32> {
        assert!(disk_inode.is_dir(), "Not a Directory!");
        let dir_entries = disk_inode.size as usize / DIRENT_SZ ;
        for i in 0..dir_entries {
            let mut dirent = DirEntry::empty();
            assert_eq!(
                disk_inode.read_at(
                    i * DIRENT_SZ,
                    dirent.as_bytes_mut(), 
                    &self.block_device),    
                DIRENT_SZ,
            );
            if dirent.name() == name {
                return Some(dirent.inode_number());
            }
        }
        None
    }

    /// In efs, only the root inode call it.
    pub fn ls(&self) -> Vec<String> {
        // Avoid concurrence conflict. 
        let _fs = self.fs.lock();
        self.read_disk_inode(|disk_inode| {
            let files_num = disk_inode.size as usize/ DIRENT_SZ;
            let mut file_names: Vec<String> = Vec::new();
            for i in 0..files_num {
                let mut dirent = DirEntry::empty();
                assert_eq!(
                    disk_inode.read_at(
                        i * DIRENT_SZ,
                        dirent.as_bytes_mut(),
                        &self.block_device),
                    DIRENT_SZ,
                );
                file_names.push(String::from(dirent.name()));
            }
            file_names
        })
    }

    /// increase size to [new_size], get new blocks from fs, then record them in disk_inode.  
    fn increase_size(
        &self, 
        new_size: u32,
        disk_inode: &mut DiskInode,
        fs: &mut MutexGuard<EasyFileSystem>,
    ) -> Result<(), ()>{
        if new_size < disk_inode.size {
            return Err(());
        }
        let blocks_needed = disk_inode.blocks_num_needed(new_size);
        let mut v: Vec<u32> = Vec::new();
        for _ in 0..blocks_needed {
            if let Some(alloc_blk_id) =fs.alloc_data() {
                v.push(alloc_blk_id);
            } else {
                return Err(());
            }
        }
        disk_inode.increase_size(new_size, v, &self.block_device);
        Ok(())
    }

    /// create a file under root dir.
    pub fn create(&self, name: &str) -> Option<Arc<Inode>> {
        // Avoid concurrence conflict.
        let mut fs = self.fs.lock();
        // check if there already is.
        if self.read_disk_inode(|root_inode|{
            assert!(root_inode.is_dir());
            self.find_inode_id(name, root_inode)
        }).is_some() {
            return None;
        }
        // create a new file.
        let new_inode_id = fs.alloc_inode();
        let (new_inode_block_id, new_inode_block_offset) = fs.disk_inode_pos(new_inode_id);
        get_block_cache(
            new_inode_block_id as usize,
            Arc::clone(&self.block_device))
            .lock()
            .modify(new_inode_block_offset, |new_inode: &mut DiskInode| {
                new_inode.initialize(DiskInodeType::File);
            });
        self.modify_disk_inode(|root_inode: &mut DiskInode|{
            let file_count = (root_inode.size as usize) / DIRENT_SZ;
            let new_size = (file_count + 1) * DIRENT_SZ;
            self.increase_size(new_size as u32, root_inode, &mut fs);
            // write dirent.
            let dirent = DirEntry::new(name, new_inode_id);
            root_inode.write_at(file_count * DIRENT_SZ, dirent.as_bytes(), &self.block_device);
        });

        let (block_id, block_offset) = fs.disk_inode_pos(new_inode_id);
        // return inode
        Some(Arc::new(Self::new(
            block_id,
            block_offset,
            self.fs.clone(),
            self.block_device.clone()
        )))
    }

    /// Clear the data in current inode
    pub fn clear(&self) {
        let mut fs = self.fs.lock();
        self.modify_disk_inode(|disk_inode| {
            let size = disk_inode.size;
            let data_blocks_dealloc = disk_inode.clear_size(&self.block_device);
            assert!(data_blocks_dealloc.len() == DiskInode::total_blocks_num(size) as usize);
            for data_block in data_blocks_dealloc.into_iter() {
                fs.dealloc_data(data_block);
            }
        })
    }

    /// Read data from current inode
    pub fn read_at(&self, offset: usize ,buf: &mut [u8]) -> usize {
        let _fs = self.fs.lock();
        self.read_disk_inode(|disk_inode| {
            disk_inode.read_at(offset, buf, &self.block_device)
        })
    }

    /// Write data to current inode
    pub fn write_at(&self, offset: usize, buf: &[u8]) -> usize {
        let mut fs = self.fs.lock();
        self.modify_disk_inode(|disk_inode| {
            self.increase_size((offset + buf.len()) as u32, disk_inode, &mut fs);
            disk_inode.write_at(offset, buf, &self.block_device)
        })
    }

    /// find inode id by name directly.
    pub fn find_inode_id_neatly(&self, name: &str) -> Option<u32> {
        let _fs = self.fs.lock();
        self.read_disk_inode(|disk_inode| {
            self.find_inode_id(name, disk_inode)
        })
    }

    /// Only called by ROOT_INODE.Link a file name to existed file.
    /// Add nlink by 1 first, then create new dirent.
    pub fn link_to_existed(&self, name: &str, inode_number: u32) {
        //debug 
        //assert!(self.find(name).is_none());
        let fs = self.fs.lock();
        let target_inode = {
                let (block_id, block_offset) = fs.disk_inode_pos(inode_number);
                Arc::new(Self::new(
                    block_id,
                    block_offset,
                    self.fs.clone(),
                    self.block_device.clone(),
                ))
        };
        drop(fs);
        target_inode.modify_disk_inode(|disk_inode| {
            disk_inode.add_link_rec();
        });
        let file_count = self.file_size() / DIRENT_SZ;
        let new_dirent = DirEntry::new(name, inode_number);
        let new_dirent_buf = new_dirent.as_bytes();
        self.write_at(file_count * DIRENT_SZ, new_dirent_buf);
    }

    /// Only called by ROOT_INODE.Unlink existed file.
    /// Erase dirent first, then sub nlink by 1.
    /// TODO: mark erased part to reuse.
    pub fn unlink_existed(&self, name: &str) {
        let mut found: bool = false;
        let mut target_inode_id: u32 = 0;
        // erase dirent.
        self.modify_disk_inode(|disk_inode| {
            let file_count = disk_inode.size as usize / DIRENT_SZ;
            for i in 0..file_count {
                let mut dirent = DirEntry::empty();
                disk_inode.read_at(i * DIRENT_SZ, dirent.as_bytes_mut(), &self.block_device);
                if dirent.name() == name {
                    found = true;
                    target_inode_id = dirent.inode_number();
                    // let new_dirent = DirEntry::new(name, 0);
                    let new_dirent = DirEntry::empty();
                    disk_inode.write_at(i*DIRENT_SZ, new_dirent.as_bytes(), &self.block_device);
                    break;
                }
            }
        });
        assert!(found, "[Inode::unlink_existed]: Invalid file name!");
        let (block_id, block_offset) = {
            let fs = self.fs.lock();
            fs.disk_inode_pos(target_inode_id)
        };
        let target_inode = Arc::new(Inode::new(
            block_id,
            block_offset,
            self.fs.clone(),
            self.block_device.clone(),
        ));
        let should_clear = target_inode.modify_disk_inode(|disk_inode| {
            disk_inode.remove_link_rec();
            disk_inode.nlink() == 0 
        });
        if should_clear {
            target_inode.clear();
        }
    }

    /// get inode id.
    pub fn inode_id(&self) -> u32 {
        let inode_size = core::mem::size_of::<DiskInode>();
        (self.block_id * BLOCK_SIZE + self.block_offset) as u32 / inode_size as u32
    }
    
    /// get file type. Directory or File.
    pub fn file_type(&self) -> u8 {
        let _fs = self.fs.lock();
        self.read_disk_inode(|disk_inode| {
            if disk_inode.is_dir() {
                1u8
            } else {
                0u8
            }
        })
    }

    /// get nlink.
    pub fn nlink(&self) -> u32 {
        let _fs = self.fs.lock();
        self.read_disk_inode(|disk_inode| {
            disk_inode.nlink()
        })
    }

}
