# Lab1 LibOS
## 一些疑问
- 具体来讲，Rust std 标准库是如何依赖操作系统内核的？ANWSER:文件系统，网络，线程，堆内存分配等等。
- docker 怎么写？与操作系统有关吗？docker build 的时候执行的指令主要由 `Dockerfile` 决定，指令是垮平台的，`RUN` 执行的指令只和 `FROM` 指定的基础镜像的操作系统有关，与本机的操作系统无关。
- 解释命令：`rustup target add riscv64gc-unknown-none-elf`。ANWSER: 通常来讲，rust 只提供了对本机指令架构的编译工具（比如在我的mac上，目标就是 `aarch64-apple-darwin`），这条指令允许在本机上安装对其他指令架构（比如 RISCV）的编译工具，实现交叉编译。 `rustup` 是 rust 的官方工具链安装器，`target add` 是添加一个新的编译目标。`riscv64gc-unknown-none-elf` 逐步拆解：`riscv64gc` 指64位 RISCV, `g` 指通用，代表通用扩展集，支持整数，乘除法，原子操作等等。`c` 指压缩指令集。`unknown`指通用的，非特定供应商（比如 apple ）的。 `none` 指在裸机上，没有操作系统。`elf` 指编译为二进制文件格式。
- 为什么函数调用上下文寄存器要分为两套——调用者保存寄存器和被调用者保存寄存器？而不是全权让调用者负责，即保存所有自己的寄存器？ANWSER: 为了高效，很多时候被调用者不会改变全部的寄存器，让被调用者自行恢复自己改动的寄存器即可，这样能尽可能地高效。
- rust 中 的 `safe` 和 `unsafe` 怎么用的？正常的 rust 代码是 safe 的，由编译器的检查功能保证。如果想引入一些绕过编译器检查的代码，例如 `extern "C"`，就需要再前面加上 `unsafe`，告知编译器这是自己刻意引入的代码，不要判错。
  
## 课后练习
### 编程题
1. 直接用 `std` 标准库中的 `fs` 模块就行了，代码如下：
```rust
use std::fs;
use std::io;

fn main()->io::Result<()>{
    let entries = fs::read_dir(".")?;
    for entry in entries{
        let entry = entry?;
        let path = entry.path();
        if path.is_file(){
            println!("{}", path.display());
        }
    }
    Ok(())
}
```

2. 用 `backtrace` 库即可。
```rust
use backtrace::Backtrace;

fn main(){
    function_a();
}

fn function_a() {
    function_b(42);
}

fn function_b(x: i32) {
    println!("Inside function_b with value: {}", x);
    capture_and_print_backtrace();
}

fn capture_and_print_backtrace(){
    println!("--- Capturing Backtrace ---");
    let bt = Backtrace::new();
    println!("{:?}", bt);
    println!("--- Backtrace Captured ---");
}
```
如果想要查看 `sp` 和 `pc` 寄存器的值，可以这样写：
```c++
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

#define UNW_LOCAL_ONLY
#include <libunwind.h>

// Compile with -funwind-tables -lunwind
void print_stack_trace_libunwind() {
    printf("=== Stack trace from libunwind ===\n");

    unw_cursor_t cursor; unw_context_t uc;
    unw_word_t pc, sp;

    unw_getcontext(&uc);
    unw_init_local(&cursor, &uc);

    while (unw_step(&cursor) > 0) {
        unw_get_reg(&cursor, UNW_REG_IP, &pc);
        unw_get_reg(&cursor, UNW_REG_SP, &sp);

        printf("Program counter: 0x%016" PRIxPTR "\n", (uintptr_t) pc);
        printf("Stack pointer: 0x%016" PRIxPTR "\n", (uintptr_t) sp);
        printf("\n");
    }
    printf("=== End ===\n\n");
}
```
3. 可以基于 RustSBI 实现这一功能：
```rust
// os/src/sbi.rs
//----- sleep function -------
use riscv::register::time;
use sbi_rt::{self};
const TIMEBASE_FREQUENCY: u64 = 10_000_000;

pub fn sleep(ms:u64) {
    let ticks_to_wait = ms * TIMEBASE_FREQUENCY / 1000;
    let current_time = time::read64();
    let target_time = current_time.wrapping_add(ticks_to_wait);
    sbi_rt::set_timer(target_time);
    unsafe {
        riscv::asm::wfi();
    }
}
```

为了用 gdb 调试以进一步理解，可以在 `sleep` 函数前面加上 `#[inline(never)]`，意思是不要把 `sleep` 编译为内联的，防止打断点的时候找不到 `sleep`。运行到 `sleep` 断点时，查看后面的指令，可以得到：
```riscv
=> 0x80200356 <_ZN2os3sbi5sleep17h51941312e342d4adE+8>: rdtime  a0
   0x8020035a <_ZN2os3sbi5sleep17h51941312e342d4adE+12>:        lui     a1,0x5f5e
   0x8020035e <_ZN2os3sbi5sleep17h51941312e342d4adE+16>:        lui     a2,0x54495
   0x80200362 <_ZN2os3sbi5sleep17h51941312e342d4adE+20>:        addiw   a1,a1,256
   0x80200366 <_ZN2os3sbi5sleep17h51941312e342d4adE+24>:        add     a0,a0,a1
   0x80200368 <_ZN2os3sbi5sleep17h51941312e342d4adE+26>:        addiw   a7,a2,-699
   0x8020036c <_ZN2os3sbi5sleep17h51941312e342d4adE+30>:        li      a6,0
   0x8020036e <_ZN2os3sbi5sleep17h51941312e342d4adE+32>:        ecall
   0x80200372 <_ZN2os3sbi5sleep17h51941312e342d4adE+36>:        wfi
   0x80200376 <_ZN2os3sbi5sleep17h51941312e342d4adE+40>:        ld      ra,8(sp)
   0x80200378 <_ZN2os3sbi5sleep17h51941312e342d4adE+42>:        ld      s0,0(sp)
   0x8020037a <_ZN2os3sbi5sleep17h51941312e342d4adE+44>:        addi    sp,sp,16
   0x8020037c <_ZN2os3sbi5sleep17h51941312e342d4adE+46>:        ret
```

### 问答题
1. 主要是 CPU 和 内存。
2. 使用 gdb 进入调试，在某处打上断点（例如我在`Ok(())`处打断点），然后运行，停在断点后执行 `info proc mappings` 即可查看代码段/数据段/堆栈的地址空间范围：
```
process 938
Mapped address spaces:

          Start Addr           End Addr       Size     Offset objfile
      0xaaaab4350000     0xaaaab43a4000    0x54000        0x0 /mnt/practices/target/debug/p1-1
      0xaaaab43b4000     0xaaaab43b7000     0x3000    0x54000 /mnt/practices/target/debug/p1-1
      0xaaaab43b7000     0xaaaab43b8000     0x1000    0x57000 /mnt/practices/target/debug/p1-1
      0xaaaac957c000     0xaaaac959d000    0x21000        0x0 [heap]
      0xffff8ff56000     0xffff900b1000   0x15b000        0x0 /usr/lib/aarch64-linux-gnu/libc-2.31.so
      0xffff900b1000     0xffff900c0000     0xf000   0x15b000 /usr/lib/aarch64-linux-gnu/libc-2.31.so
      0xffff900c0000     0xffff900c4000     0x4000   0x15a000 /usr/lib/aarch64-linux-gnu/libc-2.31.so
      0xffff900c4000     0xffff900c6000     0x2000   0x15e000 /usr/lib/aarch64-linux-gnu/libc-2.31.so
      0xffff900c6000     0xffff900c9000     0x3000        0x0 
      0xffff900c9000     0xffff900cc000     0x3000        0x0 /usr/lib/aarch64-linux-gnu/libdl-2.31.so
      0xffff900cc000     0xffff900db000     0xf000     0x3000 /usr/lib/aarch64-linux-gnu/libdl-2.31.so
--Type <RET> for more, q to quit, c to continue without paging--c
      0xffff900db000     0xffff900dc000     0x1000     0x2000 /usr/lib/aarch64-linux-gnu/libdl-2.31.so
      0xffff900dc000     0xffff900dd000     0x1000     0x3000 /usr/lib/aarch64-linux-gnu/libdl-2.31.so
      0xffff900dd000     0xffff900f9000    0x1c000        0x0 /usr/lib/aarch64-linux-gnu/libpthread-2.31.so
      0xffff900f9000     0xffff90108000     0xf000    0x1c000 /usr/lib/aarch64-linux-gnu/libpthread-2.31.so
      0xffff90108000     0xffff90109000     0x1000    0x1b000 /usr/lib/aarch64-linux-gnu/libpthread-2.31.so
      0xffff90109000     0xffff9010a000     0x1000    0x1c000 /usr/lib/aarch64-linux-gnu/libpthread-2.31.so
      0xffff9010a000     0xffff9010e000     0x4000        0x0 
      0xffff9010e000     0xffff90121000    0x13000        0x0 /usr/lib/aarch64-linux-gnu/libgcc_s.so.1
      0xffff90121000     0xffff90130000     0xf000    0x13000 /usr/lib/aarch64-linux-gnu/libgcc_s.so.1
      0xffff90130000     0xffff90131000     0x1000    0x12000 /usr/lib/aarch64-linux-gnu/libgcc_s.so.1
      0xffff90131000     0xffff90132000     0x1000    0x13000 /usr/lib/aarch64-linux-gnu/libgcc_s.so.1
      0xffff90132000     0xffff90153000    0x21000        0x0 /usr/lib/aarch64-linux-gnu/ld-2.31.so
      0xffff90153000     0xffff90154000     0x1000        0x0 
      0xffff90154000     0xffff90158000     0x4000        0x0 
      0xffff90158000     0xffff9015c000     0x4000        0x0 
      0xffff90160000     0xffff90162000     0x2000        0x0 [vvar]
      0xffff90162000     0xffff90163000     0x1000        0x0 [vdso]
      0xffff90163000     0xffff90164000     0x1000    0x21000 /usr/lib/aarch64-linux-gnu/ld-2.31.so
      0xffff90164000     0xffff90166000     0x2000    0x22000 /usr/lib/aarch64-linux-gnu/ld-2.31.so
      0xffffc8b23000     0xffffc8b44000    0x21000        0x0 [stack]
```
前三行分别是 `.text` 段， `.rodata` 段和 `.data + .bss` 段。第四行是堆，范围为 `0xaaaac957c000 - 0xaaaac959d000`，最后一行为栈，范围为 `0xffffc8b23000 - 0xffffc8b44000`。堆和栈中间还有共享库。值得注意的是，在现代的操作系统中，通常程序的地址分配都是随机的，堆并没有紧贴 `.bss` 段，栈也没有从地址上限开始增长，这是为了安全性考虑。
3. 操作系统也是应用程序，本质上都是运行在电脑上的一个进程；关键在于操作系统是基于 Machine Mode 提供的抽象运行，而一般的应用程序通常要基于操作系统提供的抽象来运行。
4. 在 QEMU 的源码中，刚上电后执行的指令为：
```
uint32_t reset_vec[10] = {
    0x00000297,                   /* 1:  auipc  t0, %pcrel_hi(fw_dyn) */
    0x02828613,                   /*     addi   a2, t0, %pcrel_lo(1b) */
    0xf1402573,                   /*     csrr   a0, mhartid  */
#if defined(TARGET_RISCV32)
    0x0202a583,                   /*     lw     a1, 32(t0) */
    0x0182a283,                   /*     lw     t0, 24(t0) */
#elif defined(TARGET_RISCV64)
    0x0202b583,                   /*     ld     a1, 32(t0) */
    0x0182b283,                   /*     ld     t0, 24(t0) */
#endif
    0x00028067,                   /*     jr     t0 */
    start_addr,                   /* start: .dword */
    start_addr_hi32,
    fdt_load_addr,                /* fdt_laddr: .dword */
    0x00000000,
                                  /* fw_dyn: */
};
```
完成的工作为：
- 读取当前的 Hart ID CSR mhartid 写入寄存器 a0
- 将 FDT (Flatten device tree) 在物理内存中的地址写入 a1
- 跳转到 start_addr ，即 RustSBI 的地址
5. SBI 即 Supervisor Binary Interface。是 S-Mode 和 M-Mode 之间的接口，为操作系统的实现提供了硬件级别的抽象。如此一来操作系统就只需要关心 SBI 接口，而不需要关心底层硬件在各个机器上的差异。
6. 主要在可执行文件的格式，ABI，进程内存布局和动态链接这几方面达成协议。
7. 从运行固件初始化 CPU 再到运行 RustSBI，SBI对串口进行初始化，然后跳转到 kernel，进行对内存管理，虚存管理，线程初始化之后就可以通过 sret 跳转到第一个应用程序开始执行。
8. 栈空间是由操作系统分配的。用户写的应用程序“看到”的地址空间是虚拟的地址空间，由 MMU 映射至物理地址空间，这一行为同样由内核管理。
9. 注意到可以从栈顶往下读出各次调用的 `ra` 寄存器的值，那么可以反推出调用链：flip <- flap <- flap <- ...

## 实验练习
首先在 `Cargo.toml` 的 `[dependencies]` 中添加一行 `log = "0.4"` 。参考 `crate log` 可知，需要有一个 `logger` 的实现，要求实现 `log::Log` 这个 `Trait`，具体需要实现 `enabled`, `log` 和 `flush` 这三个函数。为了实现打印彩色，可以在 `log` 中参考转义序列来设定颜色，再用之前写好的 `println!` 将日志信息输出到终端上。最终效果如下：![colorful_log](/report/pics/1-1.png)

## 问答作业
第一阶段从 `0x1000` 开始，控制者是 QEMU 的内置 ROM和初始化固件；第二阶段从 `0x80000000` 开始，控制者是 RustSBI；第三阶段从 `0x80200000` 开始，控制者是 `os.bin` 内核。 