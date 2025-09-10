# Lab 3 Address Space OS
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
11. 疑问：`mm/memory_set` 中的 `MapArea` 结构体中的 `data_frames` 成员有什么用？看起来是一个储存虚拟地址和 `FrameTracker` 组成的键值对的 `BTreeMap`，可是 `page_table` 已经记录了相应的映射啊，为什么还需要 `data_frames` 呢？因为调用 `unmap_one` 和 `unmap` 方法时，会删除相应的键值对，`FrameTracker` 会自动调用 `drop` 方法，将其关联的物理页的内存释放。
12. `__all_traps` 的地址是怎样被设置为 `TRAMPOLINE` 的？首先，在 `src/trap/trap.S` 中，将 `__all_traps` 和 `__restore` 的代码标识为 `.text.trampoline` 段，然后在 `src/linker.ld` 中将 `.text.trampoline` 段加入 `.text` 段。这样这段代码就被加载到了物理内存中我们希望的地方。在 `MemorySet` 的 `new_kernel` 方法中，首先调用 `map_trampoline` 方法，将 `.text.trampoline` 段关联到 `TRAMPOLINE` 这个虚拟地址处（一个页面的大小），然后使用 `MemorySet` 的 `push` 方法，将代表 `.text` 段的若干个 `MapArea` 加入到其中，这样就完成了记录。值得注意的是，`push` 方法的第二个参数 `data` 被设置为了 `None`（不同于加载应用程序时的做法），但是这并不代表这部分没有数据，实际上，在内核的二进制文件被加载到 QEMU 上时，这些数据就已经在物理内存中了，我们要做的只是和虚拟地址关联起来而已。
13. 堆分为内核堆和用户堆，内核堆的空间本质是我们在 `mm/heap_allocator.rs` 中定义的 `HEAP_SPACE`，位于内核的 `.bss` 段上，由 `HEAP_ALLOCATOR` 管理；而用户堆只是虚拟地址空间中的一个抽象，其内存本质上属于 `FRAME_ALLOCATOR` 关联的一段空间（从 `ekernel` 到 `MEMORY_END`）。
14. 
15. 到底为什么 `__all_traps` 中要使用 `jr` 指令跳转到 `trap_handler`，而不能使用 `call trap_handler`？
16. 内核地址空间的映射是恒等映射，为什么？
17. 熔断漏洞是什么？
18. 为什么分页开启后内核也必须用虚拟地址？
19. 页表自映射的原理：

## 1 课后练习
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
可以看到，用户态调用 `sys_get_time` 时，将一个 `TimeVal` 结构体的地址作为参数传入，然后切换到内核的地址空间执行具体内容。由于地址空间的改变，需要将用户态的地址转换为内核态的地址才能正确执行。物理地址是两者之间唯一的桥梁，找到用户态地址对应的物理地址并不算难事，但是根据物理地址反查页表中的虚拟地址很难，不过因为内核采用的是 `Idential` 的映射方式，也就是说物理地址和虚拟地址相等，即使内核开启了分页，也可以很方便地管理内存。现在还剩下一个问题，就是 `TimeVal` 结构体可能横跨两个页面，