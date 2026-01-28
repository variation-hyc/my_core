#![no_std]
use alloc::{collections::btree_map::BTreeMap, format};
use alloc::vec::Vec;
use alloc::vec;
use alloc::sync::Arc;
use lazy_static::lazy_static;
use riscv::register::{satp, scause, scause::*};
use core::arch::asm;
use core::{error, mem};

use crate::mm::{address::{PhysAddr, PhysPageNum, VirtAddr, VirtPageNum, VPNRange, StepByOne}, 
    frame_allocator::{frame_alloc, FrameTracker, res_mem}, 
    page_table::{PTEFlags, PageTable, PageTableEntry}};
use crate::sync::up::UPSafeCell;
use crate::config::*;
use crate::println;
use log::*;

#[derive(Copy, Clone, PartialEq, Debug)]
pub enum MapType {
    Identical,
    Framed,
}

/// a continuous virtual memory with consistent map type and map permission!
pub struct MapArea {
    vpn_range: VPNRange,
    data_frames: BTreeMap<VirtPageNum, FrameTracker>,
    map_type: MapType,
    map_perm: MapPermission,
}

impl MapArea {
    pub fn new(
        start_va: VirtAddr,
        end_va: VirtAddr,
        map_type: MapType,
        map_perm: MapPermission,
    ) -> Self {
        let start_vpn: VirtPageNum = start_va.floor();
        let end_vpn: VirtPageNum = end_va.ceil();
        Self {
            vpn_range: VPNRange::new(start_vpn, end_vpn),
            data_frames: BTreeMap::new(),
            map_type,
            map_perm,
        }
    }

    /// create a new map area from another existing map area.
    pub fn from_another(another: &MapArea) -> Self {
        Self {
            vpn_range: VPNRange::new(another.vpn_range.get_start(), another.vpn_range.get_end()),
            data_frames: BTreeMap::new(),
            map_type: another.map_type,
            map_perm: another.map_perm,
        }
    }

    /// split off a MapArea by split_vpn.
    /// returns the second half, and the origin MapArea is set to be the first half. 
    pub fn split_off(&mut self, split_vpn: VirtPageNum) -> Self {
        let map_type = self.map_type;
        let map_perm = self.map_perm;
        let split_data_frames = self.data_frames.split_off(&split_vpn);
        let split_map_area = Self {
            vpn_range: VPNRange::new(split_vpn, self.vpn_range.get_end()),
            data_frames: split_data_frames,
            map_type,
            map_perm,
        };
        self.vpn_range = VPNRange::new(self.vpn_range.get_start(), split_vpn);
        split_map_area
    }

    /// Append VMA to a new end.
    #[allow(unused)]
    pub fn append_to(&mut self, page_table: &mut PageTable, new_end_vpn: VirtPageNum) {
        let start_vpn = self.vpn_range.get_start();
        let end_vpn = self.vpn_range.get_end();
        let range = VPNRange::new(start_vpn, new_end_vpn);
    }

    /// Shrink VMA to a new end.
    #[allow(unused)]
    pub fn shrink_to(&mut self, page_table: &mut PageTable , new_end_vpn: VirtPageNum) {
        let start_vpn = self.vpn_range.get_start();
        let end_vpn = self.vpn_range.get_end();
        for vpn in VPNRange::new(new_end_vpn, end_vpn) {
            self.unmap_one(page_table, vpn);
        }
        self.vpn_range = VPNRange::new(start_vpn, new_end_vpn);
    }

    /// decide the vpn's ppn(if Identical, ppn = vpn; if Framed, frame_alloc), and map them.
    pub fn map_one(&mut self, page_table: &mut PageTable, vpn: VirtPageNum) {
        let ppn: PhysPageNum;
        match self.map_type {
            MapType::Identical => {
                ppn = PhysPageNum(vpn.0);
            }
            MapType::Framed => {
                if let Some(frame) = frame_alloc() {
                    ppn = frame.ppn;
                    self.data_frames.insert(vpn, frame);
                }else {
                    panic!("Memory used up!");
                }             
            }
        } 
        let pte_flags = PTEFlags::from_bits(self.map_perm.bits).unwrap();
        page_table.map(vpn, ppn, pte_flags);
    }

    /// unmap a vpn in page table.
    pub fn unmap_one(&mut self, page_table: &mut PageTable, vpn: VirtPageNum) {
        match self.map_type {
            MapType::Framed => {
                self.data_frames.remove(&vpn); // the corresponding ppn is deallocated, because it's FrameTracker is freed!
            }
            _ => {}
        }        
        page_table.unmap(vpn);
    }

    /// map all vpns in VPNRange.
    pub fn map(&mut self, page_table: &mut PageTable) {
        for vpn in self.vpn_range {
            self.map_one(page_table, vpn);
        }
    }

    /// unmap all vpns in VPNRange.
    pub fn unmap(&mut self, page_table: &mut PageTable) {
        for vpn in self.vpn_range {
            self.unmap_one(page_table, vpn);
        }
    }

    /// data: start-aligned but maybe with shorter length
    /// assume that all frames were cleared before
    /// only invoked when need to copy data by just knowing location in virtual space 
    /// copy the data page by page
    pub fn copy_data(&mut self, page_table: &mut PageTable, data: &[u8]){
        assert_eq!(self.map_type, MapType::Framed);
        let mut start: usize = 0;
        let mut current_vpn = self.vpn_range.get_start();
        let len = data.len();
        loop {
            let src = &data[start..len.min(start + PAGE_SIZE)];
            let dst = &mut page_table
                .translate(current_vpn)
                .unwrap()
                .ppn()
                .get_bytes_array()[..src.len()];
            dst.copy_from_slice(src);
            start += PAGE_SIZE;
            if start >= len {
                break;
            }
            current_vpn.step();
        }
    }


}

bitflags ! {
    pub struct MapPermission: u8 {
        const R = 1 << 1;
        const W = 1 << 2;
        const X = 1 << 3;
        const U = 1 << 4;
    }
}
/// address space
pub struct MemorySet {
    page_table: PageTable,
    areas: Vec<MapArea>,
    brk: VirtAddr,
    heap_bottom: VirtAddr,
}

unsafe extern "C" {
    fn stext();
    fn etext();
    fn srodata();
    fn erodata();
    fn sdata();
    fn edata();
    fn sbss_with_stack();
    fn ebss();
    fn ekernel();
    fn strampoline();
}

impl MemorySet {
    pub fn new_bare() -> Self {
        Self {
            page_table: PageTable::new(),
            areas: Vec::new(),
            brk: VirtAddr(0),
            heap_bottom: VirtAddr(0),
        }
    }

    /// Create a new memoryset from a existed user process,
    /// used in fork.
    pub fn from_existed_user(user_space: &MemorySet) -> Self {
        let mut memory_set = Self::new_bare();
        memory_set.map_trampoline();
        for area in user_space.areas.iter() {
            let new_area = MapArea::from_another(area);
            memory_set.push(new_area, None);
            for vpn in area.vpn_range {
                let src_ppn = user_space.translate(vpn).unwrap().ppn();
                let dst_ppn = memory_set.translate(vpn).unwrap().ppn();
                dst_ppn.get_bytes_array().copy_from_slice(src_ppn.get_bytes_array());
            }
        }
        memory_set
    }

    pub fn recycle_data_pages(&mut self) {
        self.areas.clear();
    }

    /// Get the page table token
    pub fn token(&self) -> usize {
        self.page_table.token()
    }

    /// Push a bare(unmapped, unallocated) MapArea into MemorySet.
    fn push_bare(&mut self, map_area: MapArea, idx: usize) {
        let vpn_range = map_area.vpn_range;
        self.areas.insert(idx, map_area)
    }

    /// push a new map area into mem set, and insert inital data by choice
    fn push(&mut self, mut map_area: MapArea, data: Option<&[u8]>) {
        map_area.map(&mut self.page_table);
        if let Some(data) = data {
            map_area.copy_data(&mut self.page_table, data);
        }
        let vpn_range = map_area.vpn_range;
        if let Some(idx) = self.locate_extern_range(vpn_range) {
            self.areas.insert(idx, map_area);
        } else {
            panic!("This memory area can not be inserted, whose range is: {:#X}, {:#X}", 
                vpn_range.get_start().0, vpn_range.get_end().0);
        }
        //self.areas.push(map_area);
    }

    /// push a new framed area to memory set
    pub fn insert_framed_area(
        &mut self, 
        start_va: VirtAddr, end_va: VirtAddr, perminssion: MapPermission
    ) {
        self.push(
            MapArea::new(start_va, end_va, MapType:: Framed, perminssion), 
            None);
    }

    /// remove a area
    pub fn remove_area_with_start_vpn(&mut self, start_vpn: VirtPageNum) {
        if let Some((idx, area)) = self
            .areas
            .iter_mut()
            .enumerate()
            .find(|(_, area)| area.vpn_range.get_start() == start_vpn)
        {
            area.unmap(&mut self.page_table);
            self.areas.remove(idx);
        }
    }

    /// map a single page for trampoline
    fn map_trampoline(&mut self) {
        self.page_table.map(
            VirtAddr::from(TRAMPOLINE).into(), 
            PhysAddr::from(strampoline as usize).into(), 
            PTEFlags::R | PTEFlags::X);
    }

    /// building kernel memory space
    pub fn new_kernel() -> Self {
        let mut memory_set = Self::new_bare();
        memory_set.map_trampoline();
        println!(".text [{:#x}, {:#x})", stext as usize, etext as usize);
        println!(".rodata [{:#x}, {:#x})", srodata as usize, erodata as usize);
        println!(".data [{:#x}, {:#x})", sdata as usize, edata as usize);
        println!(".bss [{:#x}, {:#x})", sbss_with_stack as usize, ebss as usize);
        println!("mapping .text section");
        memory_set.push( MapArea::new(
            (stext as usize).into(),
            (etext as usize).into(),
            MapType::Identical,
            MapPermission::R | MapPermission::X
        ), None);
        println!("mapping .rodata section");
        memory_set.push(MapArea::new(
            (srodata as usize).into(),
            (erodata as usize).into(),
            MapType::Identical,
            MapPermission::R,
        ), None);
        println!("mapping .data section");
        memory_set.push(MapArea::new(
            (sdata as usize).into(),
            (edata as usize).into(),
            MapType::Identical,
            MapPermission::R | MapPermission::W,
        ), None);
        println!("mapping .bss section");
        memory_set.push(MapArea::new(
            (sbss_with_stack as usize).into(),
            (ebss as usize).into(),
            MapType::Identical,
            MapPermission::R | MapPermission::W,
        ), None);
        println!("mapping physical memory");
        memory_set.push(MapArea::new(
            (ekernel as usize).into(),
            MEMORY_END.into(),
            MapType::Identical,
            MapPermission::R | MapPermission::W,
        ), None);
        //debug!("after memory_set");
        println!("mapping memory-mapped registers");
        for pair in MMIO {
            memory_set.push(MapArea::new((*pair).0.into(),
                ((*pair).0 + (*pair).1).into(),
                MapType::Identical,
                MapPermission::R | MapPermission::W), None);
        }
        println!("==========     kernel VMA layout      ==========");
        memory_set.display_vma_layout();
        println!("================================================");
        memory_set
    }

    /// building a task's memory space by a elf data
    pub fn from_elf(elf_data: &[u8]) -> (Self, usize, usize) {
        let mut memory_set = MemorySet::new_bare();
        memory_set.map_trampoline();
        let elf = xmas_elf::ElfFile::new(elf_data).unwrap();
        let elf_header = elf.header;
        let magic = elf_header.pt1.magic;
        assert_eq!(magic, [0x7f, 0x45, 0x4c, 0x46], "invalid elf!");
        let ph_count = elf_header.pt2.ph_count(); // number of program header!
        let mut max_end_vpn = VirtPageNum(0);
        for i in 0..ph_count {
            let ph = elf.program_header(i).unwrap();
            if ph.get_type().unwrap() == xmas_elf::program::Type::Load {
                let start_va: VirtAddr = (ph.virtual_addr() as usize).into();
                let end_va: VirtAddr = ((ph.virtual_addr() + ph.mem_size()) as usize).into();
                let mut map_perm = MapPermission::U;
                let ph_flags = ph.flags();
                if ph_flags.is_read() { map_perm |= MapPermission::R; }
                if ph_flags.is_write() { map_perm |= MapPermission::W; }
                if ph_flags.is_execute() { map_perm |= MapPermission::X; }
                let map_area = MapArea::new(
                    start_va,
                    end_va,
                    MapType::Framed,
                    map_perm,
                );
                max_end_vpn = map_area.vpn_range.get_end().max(max_end_vpn);
                memory_set.push(
                    map_area,
                    Some(&elf.input[ph.offset() as usize..(ph.offset() + ph.file_size()) as usize])
                );
            }
        }
        // set heap_bottom and brk
        memory_set.heap_bottom = max_end_vpn.into();
        memory_set.brk = max_end_vpn.into();
        // map user stack with U flags
        memory_set.push(MapArea::new(
            USER_STACK_BOTTOM.into(),
            USER_STACK_TOP.into(),
            MapType::Framed,
            MapPermission::R | MapPermission::W | MapPermission::U,
        ), None);
        // map TrapContext
        memory_set.push(MapArea::new(
            TRAP_CONTEXT_BASE.into(),
            TRAMPOLINE.into(),
            MapType::Framed,
            MapPermission::R | MapPermission::W,
        ), None);
        // memory_set.display_vma_layout();
        (memory_set, USER_STACK_TOP, elf.header.pt2.entry_point() as usize)
    }

    /// enable paging
    pub fn activate(&self) {
        //debug!("now in activate!");
        let satp = self.page_table.token();
        unsafe {
            satp::write(satp);
            asm!("sfence.vma"); // clear TLB after switching address space.
        }
    }

    /// Translate a virtual page number into a page table entry
    pub fn translate(&self, vpn: VirtPageNum) -> Option<PageTableEntry> {
        self.page_table.translate(vpn)
    }

    /// Display each VMA's start vpn, end vpn, and map permission. 
    pub fn display_vma_layout(&self) {
        for area in self.areas.iter() {
            let range = area.vpn_range;
            let map_type = area.map_type;
            let map_perm = area.map_perm;
            println!("VMA range: {:?}, {:?}     map type: {:?}      map permission: {:?}", 
                range.get_start(), range.get_end(), map_type, map_perm);
        }
    }

    /// Find a virtual addresss locate in which VMA.
    pub fn find_vma_idx(&self, va: VirtAddr) -> Option<usize> {
        let vpn: VirtPageNum = va.floor();
        let mut low: usize = 0;
        let mut high: usize = self.areas.len();
        while low < high {
            let mid = low + (high - low) / 2;
            let s = self.areas[mid].vpn_range.get_start();
            let e = self.areas[mid].vpn_range.get_end();
            match (vpn >= s, vpn < e) {
                (true ,true) => {return Some(mid);}
                (false, _) => {high = mid;}
                (_, false) => {low = mid + 1;} 
            }
        }
        None
    }

    /// Locate the position (index in area Vec) where a new map area should be inserted.
    /// return None if the new map area overlaps with the old ones.
    pub fn locate_extern_range(&self, range: VPNRange) -> Option<usize> {
        let start = range.get_start();
        let end = range.get_end();
        if start < VirtAddr(USER_MMAP_BASE).floor() || end > VirtAddr(USER_MMAP_TOP).floor() {
            return None;
        }
        let mut cur = VirtAddr(USER_MMAP_BASE).floor();
        let upper = VirtAddr(USER_MMAP_TOP).floor();
        for (i, area) in self.areas.iter().enumerate() {
            let s = area.vpn_range.get_start();
            let e = area.vpn_range.get_end();
            if cur < s {
                if cur <= start && s >= end {
                    return Some(i);
                }
            }
            if cur < e {
                cur = e;
            }
        }
        if cur <= start && upper >= end {
            return Some(self.areas.len())
        } 
        None
    }

    /// Locate which map areas a vpn range belongs to.
    /// if range is illegal (e.g. cannot be fully covered), 
    /// then returns an empty Vec.
    pub fn locate_sub_range(&self, range: VPNRange) -> Vec<usize> {
        let mut start = range.get_start();
        let end = range.get_end();
        let mut result: Vec<usize> = Vec::new();
        for i in 0..self.areas.len() {
            if start >= end {
                break;
            }
            let r = self.areas[i].vpn_range;
            if r.cover(start){
                result.push(i);
                start = r.get_end();
            }
        }
        if start < end {
            Vec::new()
        }else{
            result
        }
    }

    /// find an empty range of at least [pages].
    pub fn find_empty_range(&self, pages: usize) -> Option<VPNRange> {
        if pages == 0 {
            return None;
        }
        let mut cur = VirtAddr(USER_MMAP_BASE).floor();
        let upper = VirtAddr(USER_STACK_BOTTOM).floor();
        for area in self.areas.iter() {
            let s = area.vpn_range.get_start();
            let e = area.vpn_range.get_end();
            if cur < s {
                if cur.0 + pages <= s.0 {
                    return Some(VPNRange::new(cur, VirtPageNum(cur.0 + pages)));
                }
            }
            if cur < e{
                cur = e;
            }
            if cur.0 + pages > upper.0 {
                return None;
            }
        }
        if cur.0 + pages <= upper.0 {
            return Some(VPNRange::new(cur, VirtPageNum(cur.0 + pages)));
        } else {
            None
        }
    }

    /// Create a new framed VMA.
    pub fn mmap(&mut self, start_vpn: VirtPageNum, pages: usize, map_perm: MapPermission) -> Result<usize, usize> {
        if pages > res_mem() { // physical memory used up
            return Err(0);
        }
        let mut range = VPNRange::new(start_vpn, VirtPageNum(start_vpn.0 + pages));
        if start_vpn.0 == 0 { // find a suitable area
            if let Some(ok_range) = self.find_empty_range(pages) {
                range = ok_range;
                println!("pages:{},range: {:?} to {:?}",pages, range.get_start(), range.get_end());
            }else{
                return Err(1);
            }
        }
        if let Some(idx) = self.locate_extern_range(range) {
            let start_va: VirtAddr = range.get_start().into();
            let end_va: VirtAddr = range.get_end().into();
            let vma = MapArea::new(start_va, end_va, MapType::Framed, map_perm);
            self.push_bare(vma, idx);
            //self.insert_framed_area(start_va, end_va, map_perm);
            Ok(start_va.into())
        }else {
            Err(1)
        }
    }

    /// Unmap a VMA.
    pub fn munmap(&mut self, start_vpn: VirtPageNum, end_vpn: VirtPageNum) -> Result<(), ()>{
        let vpn_range = VPNRange::new(start_vpn, end_vpn);
        let locatoin = self.locate_sub_range(vpn_range);
        if locatoin.is_empty() {
            return Err(());
        }
        for &idx in locatoin.iter().rev() {
            let area = &mut self.areas[idx];
            let area_start_vpn = area.vpn_range.get_start();
            let area_end_vpn = area.vpn_range.get_end();
            match (start_vpn <= area_start_vpn, area_end_vpn <= end_vpn) {
                (true, true) => {// just delete all
                    let mut area_to_remove = self.areas.remove(idx);
                    area_to_remove.unmap(&mut self.page_table);
                }
                (true, false) => {// delete second half
                    let new_area = area.split_off(end_vpn);
                    area.unmap(&mut self.page_table);
                    *area = new_area;
                }
                (false, true) => {// delete first half
                    let mut delete_area = area.split_off(start_vpn);
                    delete_area.unmap(&mut self.page_table);
                }
                (false, false) => {// map area is divided into 3 parts: first half, middle(should be deleted), second half
                    let area_after = area.split_off(end_vpn);
                    let mut area_to_unmap = area.split_off(start_vpn);
                    area_to_unmap.unmap(&mut self.page_table);
                    self.areas.insert(idx + 1, area_after);
                }
            }
        }
        Ok(())
    }

    /// Handle page fault.
    pub fn page_fault_handler(&mut self, va: VirtAddr, cause: Scause) -> Result<(), ()> {
        if let Some(vma_idx) = self.find_vma_idx(va) {
            let required_perm = match cause.cause() {
                Trap::Exception(Exception::InstructionPageFault) => MapPermission::X,
                Trap::Exception(Exception::LoadPageFault) => MapPermission::R,
                Trap::Exception(Exception::StorePageFault) => MapPermission::W,
                _ => panic!("Unreachable in page fault handler!"),
            };
            let vma = &mut self.areas[vma_idx];
            let vma_map_perm = vma.map_perm;
            if vma_map_perm.contains(required_perm) { // legal page fault
                //warn!("legal page fault!");
                vma.map_one(&mut self.page_table, va.floor());
                return Ok(());
            } else {
                return Err(());
            }
        }
        Err(())
    }


}

lazy_static! {
    pub static ref KERNEL_SPACE: Arc<UPSafeCell<MemorySet>> = Arc::new(unsafe {
        UPSafeCell::new(MemorySet::new_kernel()
    )});
}

/// The kernel token
pub fn kernel_token() -> usize {
    KERNEL_SPACE.exclusive_access().token()
}

/*
pub fn kernel_stack_position(app_id: usize) -> (usize, usize) {
    let top = TRAMPOLINE - app_id * (KERNEL_STACK_SIZE + PAGE_SIZE); // There is a gurad page bewteen two neighbouring app's kernel stack!
    let bottom = top - KERNEL_STACK_SIZE;
    (bottom, top)
}
 */

#[allow(unused)]
pub fn remap_test() {
    let mut kernel_space = KERNEL_SPACE.exclusive_access();
    let mid_text: VirtAddr = ((stext as usize + etext as usize) / 2).into();
    let mid_rodata: VirtAddr = ((srodata as usize + erodata as usize) / 2).into();
    let mid_data: VirtAddr = ((sdata as usize + edata as usize) / 2).into();
    assert_eq!(
        kernel_space.page_table.translate(mid_text.floor()).unwrap().writable(),
        false
    );
    assert_eq!(
        kernel_space.page_table.translate(mid_rodata.floor()).unwrap().writable(),
        false,
    );
    assert_eq!(
        kernel_space.page_table.translate(mid_data.floor()).unwrap().executable(),
        false,
    );
    println!("remap_test passed!");
}