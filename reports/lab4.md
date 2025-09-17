# Lab 4 Address Space OS
## 0 一些问题和注意事项
1. 按照文档中的写法，`os/src/mm/heap_allocator` 中将 `HEAP_SPACE` 声明为 `static mut`，之后在 `init_heap` 函数中写道 `HEAP_SPACE.as_ptr()`，对此我的项目中 rust 编译器会报错：`error: creating a shared reference to mutable static is discouraged`（rust 版本：rustc 1.87.0-nightly （ce36a966c 2025-02-17））。究其原因，`.as_ptr()` 方法被调用时，为 `HEAP_SPACE` 隐式地创建了一个共享引用，从而触发报错。为了绕开共享引用，我们可以用 `&raw` 操作符直接获取 `HEAP_SPACE` 的地址：
```rust
// os/src/mm/heap_allocator

pub fn init_heap() {
    unsafe {
        let heap_start = &raw mut HEAP_SPACE as *mut u8;
        HEAP_ALLOCATOR
            .lock()
            .init(heap_start as usize, KERNEL_HEAP_SIZE);
    }
}
```
这样就不会报错了，`heap_test` 也成功通过：![heap_test_result](pics/4-1.png)
2. 思考：lab 3 中为了实现 `sys_task_info`，向 `TaskControlBlock` 中加入了 `syscall_times` 数组，为内存带来了极大的负担——为每个任务都开辟了一个长 500（即 `MAX_SYSCALL_NUM`）的 `u32` 数组。可实际上很多简单的任务不会调用太多种类的系统调用，也就是说，数组空间被浪费了。既然 lab 4 中实现了堆的分配，那么能否用智能数组 `Vec` 来节省存储系统调用次数的开销呢？
3. 多级页表为何能够省空间？因为多级页表采用按需分配，对于不存在的映射，不需要为它分配子页表。在连续分配内存的情况下，通常来讲，某个三级页表表项用完时，只需要再开辟一个三级页表即可，开销很小，也不会造成很多的内碎片。反观只有一个一级页表的情况，对于本项目的例子，需要事先预留 `2^27` 个页表项的空间，即 `1GiB`，开销过大，而且通常会有很大的内碎片，利用率很低。
4. 管理物理帧的逻辑：用一个智能数组 Vec 来记录已经被回收的帧，在分配时，如果存在被回收的帧，就从 Vec 中弹出，并且分配；否则就开辟一个新的帧（`self.current += 1`）。在回收时，如果想要回收的帧并没有被分配过，那么直接 panic，否则压入 `recycled` 智能数组。可分配的范围为：(`ekernel`, `MEMORY_END`]，即内核数据的结束位置到整个物理内存的顶部。
5. TLB 到底是如何加快地址翻译的？TLB 存储了 vpn 到 ppn 的映射，所以一个页的某个地址被翻译并记录在 TLB 之后，这个页的其他虚拟地址就不再需要走一边多级页表的翻译流程，而是可以直接查询 TLB。可以看出，页越大，TLB的利用效率就越高，所以对于需要大型连续数据块的程序，操作系统会使用大页来提升性能。
6. 页面的大小有讲究吗？页面较小可以提升内存利用率，减少内碎片，但是页表就会比较大，TLB利用效率也会比较低；页面较大带来的利弊则相反。现代的操作系统用 4 KB 作为标准，这个值是经过大量实践验证的通用计算负载的最佳平衡点。但同时操作系统也为一些需要大块连续内存的应用场景提供了大页（2 MB 或 4 MB）甚至巨页（1 GB），也就是说，操作系统会智能选择页面的大小。
7.  应用的内核栈是什么？就是应用程序陷入内核态之后其 trap 处理过程的内核栈栈帧。
8.  进一步解释开启分页之后 Trap 上下文的实现，尤其是为什么必须在用户的地址空间中存入 Trap 上下文？先看看如果还像以往一样把用户的寄存器存在内核栈上会有什么问题：首先不能立马开始在 `sp` 处存寄存器的值，因为此时还在用户态，页表并不是内核的页表，所以这样的存储没有意义。这样的话，能不能一开始就修改 `satp` 寄存器来切换页表呢？理论上好像不会有问题，但是实际上 RISC-V 没有提供额外的寄存器来切换和保存用户态和内核态的 `satp`，就像之前对用户栈指针和内核栈指针做的一样（`sscratch` 和 `sp` 互相倒），如果强行做切换，势必导致寄存器值的污染。这么看来，只好在用户的地址空间中保存 Trap 上下文，想想也是，自己用的东西为什么要交给别人保管呢？具体来讲，在 `trap.S` 的 `__all_trap` 中，直接把寄存器的值存到当前的用户栈中，最后再切换 `satp` 即可；在 `__restore` 中，一开始就把 `satp` 换成用户的 `satp`，然后逐步从自己的内存中恢复寄存器的值就可以了。所以说 `__all_traps` 中的第一句 `csrrw sp, sscratch, sp` 中的 `sp` 的含义也不再是内核栈栈顶，而是 Trap 上下文的入口处，也就是 `*TrapContext`。此时内核栈栈顶无处可存，所以要在 `TrapContext` 上新开辟一个变量 `kernel_sp` 来存储它。
9.  注意到 `TrapContext` 在用户空间上维护，而 `TaskContext` 还是在内核空间上维护，所以 `__switch` 函数不用修改。内核地址空间大体分为两个部分：低 256 GiB 和高 256 GiB。在低 256 GiB 中，除了内核代码的各个段，还有一段区域预留给可分配的物理帧；在高 256 GiB 中，存放着各个任务的内核栈，和一个跳板，各个内核栈之间隔着一个保护页。
10. `token` 是什么含义？`token` 是一个符合 SV39 规范的64位无符号整数，代表某个多级页表的入口，即一级页表的地址。
11. 疑问：`mm/memory_set` 中的 `MapArea` 结构体中的 `data_frames` 成员有什么用？看起来是一个储存虚拟地址和 `FrameTracker` 组成的键值对的 `BTreeMap`，可是 `page_table` 已经记录了相应的映射啊，为什么还需要 `data_frames` 呢？因为调用 `unmap_one` 和 `unmap` 方法时，会删除相应的键值对，`FrameTracker` 会自动调用 `drop` 方法，将其关联的物理页的内存释放，这样就使得内存释放非常方便。
12. `__all_traps` 的地址是怎样被设置为 `TRAMPOLINE` 的？首先，在 `src/trap/trap.S` 中，将 `__all_traps` 和 `__restore` 的代码标识为 `.text.trampoline` 段，然后在 `src/linker.ld` 中将 `.text.trampoline` 段加入 `.text` 段。这样这段代码就被加载到了物理内存中我们希望的地方。在 `MemorySet` 的 `new_kernel` 方法中，首先调用 `map_trampoline` 方法，将 `.text.trampoline` 段关联到 `TRAMPOLINE` 这个虚拟地址处（一个页面的大小），然后使用 `MemorySet` 的 `push` 方法，将代表 `.text` 段的若干个 `MapArea` 加入到其中，这样就完成了记录。值得注意的是，`push` 方法的第二个参数 `data` 被设置为了 `None`（不同于加载应用程序时的做法），但是这并不代表这部分没有数据，实际上，在内核的二进制文件被加载到 QEMU 上时，这些数据就已经在物理内存中了，我们要做的只是和虚拟地址关联起来而已。
13. 堆分为内核堆和用户堆，内核堆的空间本质是我们在 `mm/heap_allocator.rs` 中定义的 `HEAP_SPACE`，位于内核的 `.bss` 段上，由 `HEAP_ALLOCATOR` 管理；而用户堆只是虚拟地址空间中的一个抽象，其内存本质上属于 `FRAME_ALLOCATOR` 关联的一段空间（从 `ekernel` 到 `MEMORY_END`）。
14. 
15. 到底为什么 `__all_traps` 中要使用 `jr` 指令跳转到 `trap_handler`，而不能使用 `call trap_handler`？
16. 内核地址空间的映射是恒等映射，为什么？
17. 熔断漏洞是什么？
18. 为什么分页开启后内核也必须用虚拟地址？
19. 页表自映射的原理：

## 2 实验练习
### 重写 `sys_get_time`
先看一看原来的代码：
```rust
pub fn sys_get_time(ts: *mut TimeVal, _tz: usize) -> isize {
    let us = get_time_us();
    unsafe {
        *ts = TimeVal {
            sec: us / 1_000_000,
            usec: us % 1_000_000,
        };
    }
    0
}
```
可以看到，用户态调用 `sys_get_time` 时，将一个 `TimeVal` 结构体的地址作为参数传入，然后切换到内核的地址空间执行具体内容。由于地址空间的改变，需要将用户态的地址转换为内核态的地址才能正确执行。物理地址是两者之间唯一的桥梁，找到用户态地址对应的物理地址并不算难事，但是根据物理地址反查页表中的虚拟地址很难，不过因为内核采用的是 `Idential` 的映射方式，也就是说物理地址和虚拟地址相等，即使内核开启了分页，也可以很方便地管理内存。现在还剩下一个问题，就是 `TimeVal` 结构体可能横跨两个页面，对此我们可以运用已经写好的 `page_table::translated_byte_buffer` 将 `TimeVal` 对应的若干段连续物理地址块提取出来，然后往里面塞数据。为了有普适性，我写了一个 `copy_data_to_user`，专门负责在内核态拷贝数据到用户态。
```rust
// mm/mod.rs

/// only run this in kernel!
pub fn copy_data_to_user(ptr: * const u8, token: usize, data: &[u8]){
    let mut dst_vec = translated_byte_buffer(token, ptr, data.len());
    let mut start: usize= 0;
    for (i, dst) in dst_vec.into_iter().enumerate() {
        let dst_len = dst.len();
        let src = & data[start..start + dst_len];
        dst.copy_from_slice(src);
        start += dst_len;
    }
}
```
`sys_get_time` 的实现就很简单了：
```rust
pub fn sys_get_time(ts: *mut TimeVal, _tz: usize) -> isize {
    let us = get_time_us();
    let time_val = TimeVal {
        sec: us / 1_000_000,
        usec: us % 1_000_000,
    };
    let data: &[u8];
    unsafe { data = slice::from_raw_parts(
        &time_val as *const TimeVal as *const u8, 
        core::mem::size_of::<TimeVal>());}
    let token = current_user_token();
    copy_data_to_user(ts as *const u8, token, data);
    0
}
```
两个 `sleep` 测试样例也成功通过：![sleep_test_result](pics/4-2.png)
### mmap 和 munmap 匿名映射
题目已经将 `mmap` 的实现大大简化了：目标虚拟内存区间按页对齐，申请失败不需要考虑已分配页的回收。我的第一个想法是直接使用 `memory_set::MapArea` 中已有的方法 `map` 来实现这一功能，然而系统调用要求失败时直接返回 -1，而不是 panic，这和 `map` 中调用的 `map_one` 方法的设计产生冲突：
```rust
// mm::memory_set::MapArea::map_one

pub fn map_one(&mut self, page_table: &mut PageTable, vpn: VirtPageNum) {
    // ...
        MapType::Framed => {
            if let Some(frame) = frame_alloc() {
                // ...
            }else {
                panic!("Memory used up!"); // <==== 这里直接 panic 了！
            }             
        }
    // ...
}
```
现在有两条路：1. 修改底层的实现逻辑，不要直接 panic，而是将执行结果嵌入一个 `Result`，然后交给上层处理。2. 自己重构一份代码，或者在调用可能产生 panic 的代码之前事先做判断。第一种方法动摇了根基，需要修改调用链上的所有函数，有点麻烦。而且这样做不符合裸机环境下的设计哲学，在这样一个底层的系统中，应该对错误比较严格，一旦发现，立即停止执行，不要让错误不断累积。基于这样的考虑，我选择第二条路。

首先依次检查：`start` 是否按页对齐，`prot` 是否合法，可分配内存是否用完：
```rust
// syscall/process.rs

pub fn sys_mmap(start: usize, len: usize, prot: usize) -> isize {
    // 检查是否按页对齐
    if VirtAddr(start).page_offset() != 0 {
        error!("start: {:#?} is not aligned with PAGE_SIZE", VirtAddr(start));
        return -1;
    } 
    // 检查 prot
    if prot & !0x7 != 0 {
        error!("the rest bits of prot: {:#x} are not 0", prot);
        return -1;
    } 
    if prot & 0x7 == 0 {
        error!("all bits of prot: {:#x} are 0, it is meaningless", prot);
        return -1;
    }
    // 检查内存是否用完
    let step = (len + PAGE_SIZE - 1) / PAGE_SIZE;
    if step > res_mem() {
        error!("memory used up!");
        return -1;
    }
    let start_vpn: VirtPageNum = VirtAddr(start).into();
    let end_vpn: VirtPageNum = (start_vpn.0 + step).into();
    let page_table = PageTable::from_token(current_user_token());
    let vpn_range = VPNRange::new(start_vpn, end_vpn);
    // 检查虚拟地址是否已经分配
    for vpn in vpn_range {
        if let Some(pte) = page_table.translate(vpn) {
            if pte.is_valid() {
                error!("already been maped!");
                return -1;
            }
        }
    }
    let start_va: VirtAddr = start_vpn.into();
    let end_va: VirtAddr = end_vpn.into();
    let map_perm = MapPermission::from_bits_truncate((prot << 1) as u8)
        | MapPermission::U;
    // 向当前任务的 memory_set 压入一个新的 MapArea
    push_map_area(start_va, end_va, map_perm);
    0
}
```
然后获取当前任务的页表，并且检查每个 VPN 是否已经被分配过了。最后调用 `task::push_map_area` 向当前任务的 `memory_set` 压入一个新的 `MapArea`。

其中 `res_mem` 的实现如下：
```rust
// mm/frame_allocator.rs

/// 返回当前可用页面个数
pub fn res_mem() -> usize {
    FRAME_ALLOCATOR
        .exclusive_access()
        .res_mem()
}

impl FrameAllocator for StackFrameAllocator {
    fn res_mem(&self) -> usize {
        self.end - self.current + self.recycled.len()
    }
}
```
`push_map_area` 的实现如下：
```rust
// task/mod.rs

pub fn push_map_area(start_va: VirtAddr, end_va: VirtAddr, map_perm: MapPermission) {
    let mut inner = TASK_MANAGER.inner.exclusive_access();
    let cur = inner.current_task;
    inner.tasks[cur].memory_set.insert_framed_area(start_va, end_va, map_perm);
}
```
最后也是顺利通过了 `mmap` 相关的四个测试样例：![mmap_test](pics/4-3.png)
接下来要实现 `munmap`。`munmap` 看上去很简单，不就是调用 `MapArea` 的 `unmap` 方法吗？然而，除了要解除映射之外，还要维护当前任务的 `memory_set` 中的 `MapArea` 列表。我们想要去除的区域，可能会与已有的若干个 `MapArea` 交叠，需要依次剔除每一个交叠部分，并且根据剩下的情况重新构建 `MapArea` 列表。交叠部分分为三种情况：1. 刚好与 `MapArea` 一致。直接从列表中剔除即可。2. 与 `MapArea` 的某一端重叠。修改此 `MapArea` 的范围即可。3. 在此 `MapArea` 的中间挖掉了一块。这种情况最复杂，会产生两个新的 `MapArea`。在某些运用场景下（例如管理庞大的数据库），为了高效地支持如此复杂的删除和插入操作，需要用优良的数据结构（例如红黑树）来管理各个 `MapArea`。然而对于我们这个玩具操作系统，用 Vec 就好了，并不会对性能带来很大影响。再者，大佬 Knuth 有一句名言：“过早的优化是万恶之源”，我非常认可，所以暂且不考虑用红黑树管理的事，先老老实实实现基本功能吧。

为了实现良好的抽象和易用的借口，我打算在 `mm::MemorySet` 中实现 `munmap` 方法，因为在这个域中我们可以获得页表和全局的 `MapArea` 分布。我们要 unmap 的区域可能与多个 `MapArea` 有交叠，我们需要将这些 `MapArea` 找出来，然后分别处理。为此，我实现了一个 `locate_sub_range` 方法，它返回了一个 `Vec`，用于记录与 unmap 区域交叠的 `MapArea` 在 `MemorySet::area: Vec<MapArea>` 中的序号。特别的，如果返回值为空的 `Vec`，说明 unmap 的范围不合法（存在未映射的区域）。以下是 `locate_sub_range` 的代码：
```rust
// mm/memory_set.rs

impl MemorySet {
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
            if r.cover(start){ // 自己为 VPNRange 定义了一个 cover 方法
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
}
```
接下来分别处理每个与 unmap 区域有交叠的 `MapArea`，具体来讲，交叠有三种情况：
1. 覆盖了 `MapArea` 的左半边，即：
```
原 MapArea:  [   A   |   B   ]
munmap:      [---A---]
结果:                [   B   ]
```
需要将原 `MapArea` 替换为 B，并且将 A 部分 unmap 掉。
2. 覆盖了 `MapArea` 的右半边，即：
```
原 MapArea:  [   A   |   B   ]
munmap:              [---B---]
结果:        [   A   ]
```
需要将原 `MapArea` 替换为 A，并且将 B 部分 unmap 掉。
3. 在中间挖掉一块，即：
```
原 MapArea:  [   A   |   B   |   C   ]
munmap:              [---B---]
结果:         [   A   ]   +   [   C   ]
```
需要将原 `MapArea` 替换为 A，并且将 B 部分 unmap 掉，然后在列表中插入 C。
在此的过程中，要很小心地处理 `MapArea` 地生命周期和所有权问题：我们采用了 RAII 思想，物理帧的释放和 `MapArea::BTreeMap<VirtPageNum, FrameTracker>` 中的 `FrameTracker` 生命周期绑定在一起。在分割 `MapArea` 的时候（比如原来的 `MapArea` 被砍掉左边，还剩右边），不能先释放原来的 `BTreeMap` 键值对，然后复制到新的 `MapArea` 中，否则我们原本想保留的物理帧就会在这一过程中被释放。我们应该做的是所有权的转移，延长生命周期，直到我们想释放的时候为止。为此，我为 `MapArea` 实现了一个 `split_off` 方法，如下：
```rust
// mm/memory_set.rs
impl MapArea {
    /// split off a MapArea by split_vpn.
    /// returns the second half, and the origin MapArea is set to be the first half. 
    pub fn split_off(&mut self, split_vpn: VirtPageNum) -> Self {
        let map_type = self.map_type;
        let map_perm = self.map_perm;
        let split_data_frames = self.data_frames.split_off(&split_vpn); // <=== 这一过程没有释放，只有所有权的转移
        let split_map_area = Self {
            vpn_range: VPNRange::new(split_vpn, self.vpn_range.get_end()),
            data_frames: split_data_frames,
            map_type,
            map_perm,
        };
        self.vpn_range = VPNRange::new(self.vpn_range.get_start(), split_vpn);
        split_map_area
    }
}
```
现在万事具备，可以完成 `MemorySet::munmap` 的逻辑了，值得一提的是，为了避免 `Vec` 的插入和删除操作带来的序号变化，我采用了经典的反序遍历。其他的一些细节见注释：
```rust
impl MemorySet {
    pub fn munmap(&mut self, start_vpn: VirtPageNum, end_vpn: VirtPageNum) -> Result<(), ()>{
        let vpn_range = VPNRange::new(start_vpn, end_vpn);
        let locatoin = self.locate_sub_range(vpn_range);
        if locatoin.is_empty() { // <=== 非法的 unmap 范围！
            return Err(());
        }
        for &idx in locatoin.iter().rev() { // <=== 反序遍历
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
}
```
接下来就是在 `task/mod.rs` 中实现一个 `current_task_munmap`，作为 `sys_munmap` 需要的接口：
```rust
// task/mod.rs

/// do munmap for current task
pub fn current_task_munmap(start_vpn: VirtPageNum, end_vpn: VirtPageNum) -> Result<(), ()> {
    let mut inner = TASK_MANAGER.inner.exclusive_access();
    let cur = inner.current_task;
    inner.tasks[cur].memory_set.munmap(start_vpn, end_vpn)
}
```
`sys_munmap` 的实现就呼之欲出了：
```rust
// syscall/process.rs

pub fn sys_munmap(start: usize, len: usize) -> isize {
    if VirtAddr(start).page_offset() != 0 {
        error!("[SYSCALL munmap]   start: {:#?} is not aligned with PAGE_SIZE", VirtAddr(start));
        return -1;
    } 
    let step = (len + PAGE_SIZE - 1) / PAGE_SIZE;
    let start_vpn: VirtPageNum = VirtAddr(start).into();
    let end_vpn: VirtPageNum = (start_vpn.0 + step).into();
    let munmap_result = current_task_munmap(start_vpn, end_vpn);
    match munmap_result {
        Ok(()) => {return 0;}
        Err(()) => {
            error!("[SYSCALL munmap]   illegal vpn range in munmap: start {:?}, end {:?}", start_vpn, end_vpn);
            return -1;
        }
    }
}
```
做完 `sys_munmap` 之后，我意识到 `sys_mmap` 插入新的 `MapArea` 需要保证整个列表有序，也就是说需要计算插入位置，为此我实现了 `MemorySet::locate_extern_range` 方法：
```rust
// mm/memory_set.rs

impl MemorySet {
    /// Locate the position where a new map area should be inserted.
    /// return None if the new map area overlaps with the old ones.
    pub fn locate_extern_range(&self, range: VPNRange) -> Option<usize> {
        let start = range.get_start();
        let end = range.get_end();
        for i in (0..self.areas.len()).rev() {
            let e = self.areas[i].vpn_range.get_end();
            let mut pre_s =  VirtPageNum(MAX_VPN);
            if i < self.areas.len() - 1 {
                pre_s = self.areas[i + 1].vpn_range.get_start();
            }
            if e <= start && pre_s >= end{
                return Some(i + 1);
            }
            if e <= start && pre_s < end {
                return None;
            }
        }
        Some(0)
    }
}
```
然后对 `MemorySet::push` 方法做了修改：
```rust
// mm/memory_set.rs
impl MemorySet {
    /// push a new map area into mem set, and insert inital data by choice
    fn push(&mut self, mut map_area: MapArea, data: Option<&[u8]>) {
        map_area.map(&mut self.page_table);
        if let Some(data) = data {
            map_area.copy_data(&mut self.page_table, data);
        }
        let vpn_range = map_area.vpn_range;
        let idx = self.locate_extern_range(vpn_range).unwrap();
        self.areas.insert(idx, map_area);
        //self.areas.push(map_area);
    }
}
```
我对 `sys_mmap` 也做了一些修改，具体情况见源码，不再赘述，最后附上一张结果图：![lab4_result](pics/4-4.png)


## 1 课后练习
1. 略。
2. 选择不做，因为这是非必须的功能，而且对 OS 的改动比较大。不过值得一提的是，单页表的性能一定更高，因为在用户态和内核态之间切换的时候，不需要更换页表，也不需要清空 TLB。但是这样做会增加安全风险，所以现代的操作系统都采用的是分离页表。
3. 扩展内核，支持基于缺页异常机制，具有 Lazy 策略的按需分页机制。
所谓 Lazy 策略，就是在申请内存时只在 MapArea 中记录，但是暂且不在页表中做映射，也不分配物理帧，等到真的打算用到到这个虚拟地址处的内存时，会触发 PageFault，但是内核并不会直接杀死任务，而是会根据 MapArea 的记录来判断这条地址是否合法，如果合法，则分配物理帧并在页表中映射，然后返回用户态；如果不合法，再杀死任务。现在来具体实现这个功能。我的做法跟前面类似，先在 `MemorySet` 中实现一个基本的 `page_fault_handler`，然后在 `task/mod.rs` 中进一步包装，最后供 `trap_handler` 使用。
```rust
// mm/memory_set.rs

impl MemorySet {
    /// Handle page fault.
    pub fn page_fault_handler(&mut self, va: VirtAddr, cause: Scause) -> Result<(), ()> {
        if let Some(vma_idx) = self.find_vma(va) {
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

// task/mod.rs

/// Handle current task's page fault.
pub fn current_task_page_fault_handler(va: VirtAddr, cause: Scause) -> Result<(), ()> {
    let mut inner = TASK_MANAGER.inner.exclusive_access();
    let cur = inner.current_task;
    inner.tasks[cur].memory_set.page_fault_handler(va, cause)
}

// trap/mod.rs

#[unsafe(no_mangle)]
pub fn trap_handler(cx: &mut TrapContext) -> ! {
    match scause.cause() {
        // ...
        Trap::Exception(Exception::StoreFault) 
        | Trap::Exception(Exception::LoadFault)  => {
            println!("[kernel] Access Fault in application, kernel killed it.");
            //panic!("[kernel] Cannot continue!");
            exit_current_and_run_next();
            //run_next_app();
        }
        Trap::Exception(Exception::StorePageFault) 
        | Trap::Exception(Exception::LoadPageFault)
        | Trap::Exception(Exception::InstructionPageFault) => {
            // into page fault handler
            let page_fault_handle_result = current_task_page_fault_handler(stval.into(), scause);
            match page_fault_handle_result {
                Ok(()) => {/* do nothing */}
                Err(()) => {
                    println!("[kernel] Page Fault in application, kernel killed it.");
                    exit_current_and_run_next();
                }
            }
        }
        // ...
    }
}
```
另外，为了配合这个机制，我稍微修改了之前 `MemorySet::mmap` 的实现，就是只申请 `MapArea`，并不 map（具体修改见源码）。
现在我有了几乎完美的 `sys_mmap` 和 `sys_munmap`，我在此基础上实现了一个简易的用户堆，从而支持 Vec 的使用，具体代码见 `user/src/heap.rs` 和 `user/src/allocator.rs`。
4. 应该在第五章实现了进程之后再实现 CoW，所以暂且跳过。
5. 应该在第六章实现了文件系统之后再实现 swap in/out，跳过。
6. 扩展内核，实现自映射机制。
