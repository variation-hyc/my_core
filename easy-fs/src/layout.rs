#![allow(unused)]

use crate::{BLOCK_SIZE, BlockDevice, block_cache::{self, BLOCK_CACHE_MANAGER, get_block_cache}};
use alloc::{sync::Arc, vec::Vec};

/// Magic number for sanity check
const EFS_MAGIC: u32 = 0x3b800001;

#[repr(C)]
pub struct SuperBlock {
    magic: u32,
    pub total_blocks: u32,
    pub inode_bitmap_blocks: u32,
    pub inode_area_blocks: u32,
    pub data_bitmap_blocks: u32,
    pub data_area_blocks: u32,
} 

impl SuperBlock {
    pub fn initialize(
        &mut self, 
        total_blocks: u32,
        inode_bitmap_blocks: u32,
        inode_area_blocks: u32,
        data_bitmap_blocks: u32,
        data_area_blocks: u32,
    ) {
        *self = Self {
            magic: EFS_MAGIC,
            total_blocks,
            inode_bitmap_blocks,
            inode_area_blocks,
            data_bitmap_blocks,
            data_area_blocks,
        }
    }

    pub fn is_valid(&self) -> bool {
        self.magic == EFS_MAGIC
    }
}

const INODE_DIRECT_COUNT: usize = 27; // make DiskInode 128 bytes, a block contains 4 Inode.
const INODE_INDIRECT1_COUNT: usize = BLOCK_SIZE /4 ;
const DIRECT_BOUND: usize = INODE_DIRECT_COUNT;
const INDIRECT1_BOUND: usize = DIRECT_BOUND + INODE_INDIRECT1_COUNT;

type IndirectBlock = [u32; BLOCK_SIZE / 4];
pub type DataBlock = [u8; BLOCK_SIZE];

#[repr(C)]
pub struct DiskInode {
    pub size: u32,
    pub direct: [u32; INODE_DIRECT_COUNT], // array of block_ids
    pub indirect1: u32, // block id of who store indirect1 index.
    pub indirect2: u32,
    type_: DiskInodeType,
    nlink: u32,
}

#[derive(PartialEq, Clone, Copy)]
pub enum DiskInodeType {
    File,
    Directory,
}

impl DiskInode {
    pub fn initialize(&mut self, type_: DiskInodeType) {
        self.size = 0;
        self.direct.iter_mut().for_each(|v| *v = 0);
        self.indirect1 = 0;
        self.indirect2 = 0;
        self.type_ = type_;
        self.nlink = 1;
    }

    pub fn is_dir(&self) -> bool {
        self.type_ == DiskInodeType::Directory
    }

    pub fn is_file(&self) -> bool {
        self.type_ == DiskInodeType::File
    }

    pub fn nlink(&self) -> u32 {
        self.nlink
    }

    /// add a link and return nlink now.
    pub fn add_link_rec(&mut self) -> u32 {
        self.nlink = self.nlink.saturating_add(1);
        self.nlink
    }
    /// remove a link and return nlink now.
    pub fn remove_link_rec(&mut self) -> u32 {
        self.nlink = self.nlink.saturating_sub(1);
        self.nlink
    }

    /// get the [inner_id] th block's real id .
    pub fn get_block_id(&self, inner_id: u32, block_device: &Arc<dyn BlockDevice>) -> u32 {
        let inner_id = inner_id as usize;
        if inner_id < DIRECT_BOUND { // direct index
            self.direct[inner_id]
        } else if inner_id < INDIRECT1_BOUND{ // indirect1 index  
            if self.indirect1 == 0 {return 0;}
            get_block_cache(
                self.indirect1 as usize,
                Arc::clone(block_device))
                .lock()
                .read(0, |indirect1_block_addr: &IndirectBlock| {
                    indirect1_block_addr[inner_id - DIRECT_BOUND]
                })
        } else {
            if self.indirect2 == 0 {return 0;}
            let last = inner_id - INDIRECT1_BOUND;
            let indirect1 = get_block_cache(
                self.indirect2 as usize,
                Arc::clone(block_device))
                .lock()
                .read(0, |indirect1_block_addr: &IndirectBlock| {
                    indirect1_block_addr[last / INODE_INDIRECT1_COUNT]
                });
            if indirect1 == 0{
                return 0;
            }
            get_block_cache(
                indirect1 as usize,
                Arc::clone(block_device))
                .lock()
                .read(0, |indirect1_block_addr: &IndirectBlock| {
                    indirect1_block_addr[last % INODE_INDIRECT1_COUNT]
                })
        }
    }

    pub fn data_blocks_num(&self) -> u32 {
        (self.size + BLOCK_SIZE as u32 - 1) / BLOCK_SIZE as u32
    }

    /// get numbers of blocks needed including indirect1/2
    pub fn total_blocks_num(size: u32) -> u32 {
        let blocks: usize = ((size + BLOCK_SIZE as u32 - 1) / BLOCK_SIZE as u32) as usize;
        let mut total = blocks;
        // indirect1
        if blocks > DIRECT_BOUND {
            total += 1;
        }
        // indirect2
        if blocks > INDIRECT1_BOUND {
            total += 1 + (blocks - INDIRECT1_BOUND + INODE_INDIRECT1_COUNT - 1)/ INODE_INDIRECT1_COUNT ;
        }
        total as u32
    }

    pub fn blocks_num_needed(&self, new_size: u32) -> u32 {
        assert!(new_size > self.size);
        Self::total_blocks_num(new_size) - Self::total_blocks_num(self.size)
    }

    pub fn increase_size(
        &mut self,
        new_size: u32,
        new_blocks: Vec<u32>, // a vector of new_blocks' block ids.
        block_device: &Arc<dyn BlockDevice>,
    ) {
        let data_blocks_num = self.data_blocks_num();
        self.size = new_size;
        let new_blocks_num = self.data_blocks_num();
        if new_blocks_num <= data_blocks_num{
            return;
        }
        let mut new_iter: usize = 0;
        let mut inode_iter: usize = data_blocks_num as usize;

        // Fill direct indexing.
        while inode_iter < DIRECT_BOUND.min(new_blocks_num as usize) {
            self.direct[inode_iter] = new_blocks[new_iter as usize];
            inode_iter += 1;
            new_iter += 1; 
        }

        // Alloc and fill indirect1 block.
        if new_blocks_num > DIRECT_BOUND as u32{
            if inode_iter == DIRECT_BOUND {
                self.indirect1 = new_blocks[new_iter as usize];
                new_iter += 1;
            }

            if inode_iter < INDIRECT1_BOUND {
                get_block_cache(
                    self.indirect1 as usize,
                    Arc::clone(block_device))
                    .lock()
                    .modify(0, |l1_blk: &mut IndirectBlock| {
                        while inode_iter < INDIRECT1_BOUND.min(new_blocks_num as usize) {
                            l1_blk[inode_iter - DIRECT_BOUND] = new_blocks[new_iter];
                            inode_iter += 1;
                            new_iter += 1;
                        }
                    });
            }
        }

        // Alloc and fill indirect2.
        if new_blocks_num > INDIRECT1_BOUND as u32{
            if inode_iter == INDIRECT1_BOUND {
                self.indirect2 = new_blocks[new_iter];
                new_iter += 1;
            }
            let start_offset = (data_blocks_num as usize).saturating_sub(INDIRECT1_BOUND);
            let end_offset = new_blocks_num as usize - INDIRECT1_BOUND;

            let l2_start = start_offset / INODE_INDIRECT1_COUNT;
            let l2_end = (end_offset - 1) / INODE_INDIRECT1_COUNT;
            let l1_start = start_offset % INODE_INDIRECT1_COUNT;
            let l1_end = (end_offset - 1) % INODE_INDIRECT1_COUNT;
            
            struct FillArea {
                l1_blk_id: u32, // fill which l1 block.
                new_idx_start: usize, // start from which idx in new_blocks.
                cnt: usize, // how many ids to fill.
                offset_start: usize, // start position.
            }

            let mut fill_vec:Vec<FillArea> = Vec::new();

            // modify l2 index block, and extract l1 index blocks which need filled.
            get_block_cache(
                self.indirect2 as usize,
                Arc::clone(block_device))
                .lock()
                .modify(0, |l2_blk: &mut IndirectBlock| {
                    let mut temp_new_iter = new_iter;
                    for l2 in l2_start..=l2_end {
                        if l2 > l2_start || (l2 == l2_start && l1_start == 0) { // alloc new l1_blk_id
                            l2_blk[l2] = new_blocks[temp_new_iter];
                            temp_new_iter += 1;
                        }
                        let offset_start = if l2 == l2_start {l1_start} else {0};
                        let limit: usize = if l2 == l2_end {l1_end + 1} else {INODE_INDIRECT1_COUNT};
                        let cnt = limit - offset_start;
                        fill_vec.push(FillArea {
                            l1_blk_id: l2_blk[l2],
                            new_idx_start: temp_new_iter,
                            cnt,
                            offset_start,
                        });
                        temp_new_iter += cnt;
                    }

                    new_iter = temp_new_iter;
                });

            for area in fill_vec {
                get_block_cache(area.l1_blk_id as usize,
                    Arc::clone(block_device))
                    .lock()
                    .modify(0, |l1_blk: &mut IndirectBlock| {
                        for l1 in area.offset_start..area.offset_start + area.cnt {
                            l1_blk[l1] = new_blocks[area.new_idx_start + l1 - area.offset_start];
                        }
                    })
            }
        }   

        assert_eq!(new_iter, new_blocks.len(), "Not all new blocks were used!");
    }

    /// Clear size to 0 and return ids of recycled blocks.
    pub fn clear_size(&mut self, block_device: &Arc<dyn BlockDevice>) -> Vec<u32> {
        let mut reclaimed_blocks: Vec<u32> = Vec::with_capacity(self.data_blocks_num() as usize);
        let data_blocks_num = self.data_blocks_num() as usize;
        self.size = 0;
        let mut inode_iter: usize = 0;

        // clear direct index.
        while inode_iter < DIRECT_BOUND.min(data_blocks_num) {
            reclaimed_blocks.push(self.direct[inode_iter]);
            self.direct[inode_iter] = 0;
            inode_iter += 1;
        }

        // clear indirect1.
        if data_blocks_num > DIRECT_BOUND {
            reclaimed_blocks.push(self.indirect1);
        } else {
            return reclaimed_blocks;
        }
        get_block_cache(
            self.indirect1 as usize,
            Arc::clone(block_device))
            .lock()
            .modify(0, |l1_blk: &mut IndirectBlock| {
                while inode_iter < INDIRECT1_BOUND.min(data_blocks_num) {
                    reclaimed_blocks.push(l1_blk[inode_iter - DIRECT_BOUND]);
                    l1_blk[inode_iter - DIRECT_BOUND] = 0;
                    inode_iter += 1;
                }
            });
        self.indirect1 = 0;

        // clear indirect2.
        if data_blocks_num > INDIRECT1_BOUND {
            reclaimed_blocks.push(self.indirect2);
        } else {
            return reclaimed_blocks;
        }

        let l2_lim = (data_blocks_num - INDIRECT1_BOUND - 1) / INODE_INDIRECT1_COUNT;
        let sub_lim = (data_blocks_num - INDIRECT1_BOUND - 1) % INODE_INDIRECT1_COUNT;
        let l2_idx_begin = reclaimed_blocks.len();
        get_block_cache(self.indirect2 as usize,
            Arc::clone(block_device))
            .lock()
            .modify(0, |l2_blk: &mut IndirectBlock| {
                for l2 in 0..=l2_lim {
                    reclaimed_blocks.push(l2_blk[l2]);
                    l2_blk[l2] = 0;
                }
            });
        let l2_idx_end = reclaimed_blocks.len();
        for vec_idx in l2_idx_begin..l2_idx_end {
            get_block_cache(
                reclaimed_blocks[vec_idx] as usize,
                Arc::clone(block_device))
                .lock()
                .modify(0, |sub_blk: &mut IndirectBlock| {
                    let limit = if vec_idx == l2_idx_end - 1 {sub_lim + 1} else {INODE_INDIRECT1_COUNT};
                    for sub in 0..limit {
                        reclaimed_blocks.push(sub_blk[sub]);
                        sub_blk[sub] = 0;
                    }
                });
        }

        self.indirect2 = 0;
        reclaimed_blocks
    }

    /// buf reads start from [offset] bytes, and returns read size 
    pub fn read_at(
        &self,
        offset: usize,
        buf: &mut [u8],
        block_device: &Arc<dyn BlockDevice>,
    ) -> usize {
        let start_byte = offset;
        let end_byte = (offset + buf.len()).min(self.size as usize);
        if start_byte >= end_byte {
            return 0;
        }

        let mut current_read_offset = start_byte;
        let mut buf_processed_len = 0;

        let start_logi_id = start_byte / BLOCK_SIZE;
        let end_logi_id = (end_byte + BLOCK_SIZE - 1) / BLOCK_SIZE;

        for logi_id in start_logi_id..end_logi_id {
            let block_base_offset = logi_id * BLOCK_SIZE;
            let block_offset = current_read_offset - block_base_offset;
            let read_len = (BLOCK_SIZE - block_offset).min(end_byte - current_read_offset);
            let dst = &mut buf[buf_processed_len..buf_processed_len + read_len];
            let block_id = self.get_block_id(logi_id as u32, block_device) as usize;
            if block_id == 0{
                dst.fill(0);
            } else {
                get_block_cache(
                    self.get_block_id(logi_id as u32, block_device) as usize,
                    Arc::clone(block_device),
                )
                .lock()
                .read(0, |data_block: &DataBlock| {
                    let src = &data_block[block_offset..block_offset + read_len];
                    dst.copy_from_slice(src);
                });
            }

            buf_processed_len += read_len;
            current_read_offset += read_len;
        }
        buf_processed_len
    }

    /// 
    pub fn write_at(
        &mut self, 
        offset: usize,
        buf: & [u8],
        block_device: &Arc<dyn BlockDevice>,
    ) -> usize {
        let start_byte: usize = offset;
        let end_byte: usize = offset + buf.len();
        let start_logi_id: usize = start_byte / BLOCK_SIZE;
        let end_logi_id: usize = ( end_byte + BLOCK_SIZE - 1) / BLOCK_SIZE;
        let mut cur_write_offset: usize = start_byte;
        let mut buf_processed_len: usize = 0;
        for logi_id in start_logi_id..end_logi_id {
            let block_base_offset: usize = logi_id * BLOCK_SIZE;
            let block_offset: usize = cur_write_offset - block_base_offset;
            let write_len: usize = (BLOCK_SIZE - block_offset).min(end_byte - cur_write_offset);
            let block_id = self.get_block_id(logi_id as u32, block_device) as usize;
            if block_id == 0{
                panic!("Writing to block 0!");
            }
            get_block_cache(
                block_id,
                Arc::clone(block_device))
                .lock()
                .modify(0, |data_block: &mut DataBlock| {
                    let src = & buf[buf_processed_len..buf_processed_len + write_len];
                    let dst = &mut data_block[block_offset..block_offset + write_len];
                    dst.copy_from_slice(src);
                });

            buf_processed_len += write_len;
            cur_write_offset += write_len;
        }
        buf_processed_len
    }

}

const NAME_LENGTH_LIMIT: usize = 27;

#[repr(C)]
pub struct DirEntry {
    name: [u8; NAME_LENGTH_LIMIT + 1],
    inode_number: u32,
}

pub const DIRENT_SZ: usize = 32;

impl DirEntry {
    pub fn empty() -> Self {
        Self {
            name: [0u8; NAME_LENGTH_LIMIT + 1],
            inode_number: 0,
        }
    }

    pub fn new(name: &str, inode_number: u32) -> Self {
        let mut _name = [0u8; NAME_LENGTH_LIMIT + 1];
        &mut _name[..name.len()].copy_from_slice(name.as_bytes());
        Self {
            name: _name,
            inode_number,
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        let src = self as *const _ as *const u8;
        unsafe {
            core::slice::from_raw_parts(src, DIRENT_SZ)
        }
    }

    pub fn as_bytes_mut(&mut self) -> &mut [u8] {
        let src = self as *mut _ as *mut u8;
        unsafe {
            core::slice::from_raw_parts_mut(src, DIRENT_SZ)
        }
    }

    pub fn name(&self) -> &str {
        let len = (0..).find(|i| self.name[*i] == 0).unwrap();
        core::str::from_utf8(&self.name[0..len]).unwrap()
    }

    pub fn inode_number(&self) -> u32 {
        self.inode_number
    }
}

