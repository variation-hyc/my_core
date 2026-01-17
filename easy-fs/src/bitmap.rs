#![allow(unused)]

use crate::{BLOCK_SIZE, BlockDevice, bitmap, block_cache::{self, get_block_cache}};
use alloc::sync::Arc;

/// A bitmap
pub struct Bitmap { // consisit of multiple blocks, stored in memeory
    start_block_id: usize,
    blocks: usize,
}

type BitmapBlock = [u64; 64]; // a structure on disk. split a block into 64 groups, each group has 64 bits.
pub const BLOCK_BITS: usize = BLOCK_SIZE * 8; // a block has 512 bytes (4096 bits)

fn decomposition(mut bit: usize) -> (usize, usize, usize) {
    let block_pos = bit / BLOCK_BITS;
    bit = bit % BLOCK_BITS;
    (block_pos, bit / 64, bit % 64)
}

impl Bitmap {
    /// A new bitmap from start block id and number of blocks
    pub fn new(start_block_id: usize, blocks: usize) -> Self {
        Self { start_block_id, blocks}
    }
    /// Allocate a new block from a block device
    pub fn alloc(&self, block_device: & Arc<dyn BlockDevice>)-> Option<usize> {
        for rid in 0..self.blocks { // relative id.
            let pos = get_block_cache(
                rid + self.start_block_id, 
                Arc::clone(block_device))
                .lock()
                .modify(0, |bitmap_block:&mut BitmapBlock| {
                    if let Some((bits64_pos, inner_pos)) = bitmap_block
                        .iter()
                        .enumerate()
                        .find(|(_, bits64)| **bits64 != u64::MAX)
                        .map(|(bits64_pos, bits64)| {
                            (bits64_pos, bits64.trailing_ones() as usize)
                        }) {
                            // modify cache
                            bitmap_block[bits64_pos] |= 1u64 << inner_pos;
                            Some(rid * BLOCK_BITS + bits64_pos *64 + inner_pos as usize ) 
                        } else {
                            None
                        }
                });
                if pos.is_some() {
                    return pos;
                }
        }
        None
    }

    ///  Deallocate a block
    pub fn dealloc(&self, block_device: &Arc<dyn BlockDevice>, bit: usize) {
        let (block_pos, bits64_pos, inner_pos) = decomposition(bit);
        get_block_cache(
            block_pos + self.start_block_id, 
            Arc::clone(block_device)
        ).lock().modify(0, |bitmap_block:&mut BitmapBlock| {
           assert!(bitmap_block[bits64_pos] & (1u64 << inner_pos) > 0);
           bitmap_block[bits64_pos] -= 1u64 << inner_pos; 
        }) 
        
    }

    /// Get the max number of allocatable blocks
    pub fn maximum(&self) -> usize {
        self.blocks * BLOCK_BITS
    }
}




