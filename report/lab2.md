# Lab 2 BatchOS
## 关键词
批处理，特权级别，系统调用

## 一些疑问
1. 过程调用中保存寄存器不应该是编译器的任务吗？为什么这里没有让编译器决定，而是一股脑全部保存到了 USER_STACK 或者 KERNEL_STACK ?
2. 什么情况才会触发 ecall 从而陷入内核态？也就是说怎么才会触发 trap_handler ? APP 是否完全不可控？
3. `trap_handler` 中的 `cx.x[10] = syscall(cx.x[17], [cx.x[10], cx.x[11], cx.x[12]]) as usize;` 是什么含义？ANWSER: 根据 RISC-V ABI，`x[17]` 是系统调用号，`x[10]` 是参数1或者返回值（在等号左侧是返回值，在等号右侧是参数1），`x[11]` 和 `x[12]` 是第2，3个参数。这里的 `cx` 保存的是完成系统调用后，要为用户态恢复的上下文。
4. `build.rs` 是什么？怎么写的？ANWSER: `build.rs` 生成一份 `link_app.S` 文件，把 `user/src/bin` 中的各个应用程序生成的二进制可执行文件（已去除头文件）加载到内存中的 `.data` 段。
5. 为什么 `APP_BASE_ADDRESS` 必须是 `0x80400000`? 经过测试，不能大也不能小。并非必须，注意到 `user/linker.ld` 中规定了各应用程序的 `BASE_ADDRESS` 是 `0x80400000`，故 `os/batch.rs` 中的 `APP_BASE_ADDRESS` 也要保持一致。
6. 整个流程是怎么样的？ANWSER: 首先把内核的入口代码和应用程序的数据通过内联汇编加入到内核的内存中。然后将 trap handler 初始化，设置 `stvec` 寄存器为 `__alltraps` 过程的入口，用于发生 trap 时陷入内核态。再调用 `run_next_app` 函数，开始依次执行应用程序。值得注意的是 `run_next_app` 的写法，先用 `AppManager` 的 `load` 方法将应用程序从 `.data` 段加载到 `APP_BASEADDRESS` 处，然后初始化栈帧，并且压入内核栈，调用 `__restore` 函数保存上下文，`sret` 后进入用户态执行。
7. 用户应用程序的代码存在哪里，怎么执行呢？ANESER: 存在以 `APP_BASE_ADDRESS` 开始的位置，在 `run_next_app` 中调用 `__restore` 函数的时候，将 `sepc` 的值设为 `APP_BASE_ADDRESS`，在 `sret` 之后就能跳转到 `sepc` 开始执行用户应用程序代码了。
8. 为什么要先加载到 `.data` 段，再从 `.data` 段加载到 `APP_BASE_ADDRESS` 处？

## 课后练习
### 编程题
1. 直接一层层地访问 `fp` 寄存器即可，需要注意的是可以用一行内联汇编读取 `fp` 的值到变量中：
```rust
unsafe {asm!("mv {}, fp", out(reg) fp);}
```
2. ~ 4. 根据评论区的建议，留到 lab3 来完成。

### 问答题
1. 系统调用同样是函数调用，但是与一般的函数调用相比，系统调用处于内核态中，有权进行 S 级的操作。如果一般的函数想要进行类似读写文件的 S 级操作，必须要调用系统调用。
2. 主要有两个 CSR 寄存器记录委托信息：`medeleg` 和 `mideleg` 寄存器。`medeleg` 委托了所有同步异常，值为 `0xB3FF`，`mideleg` 委托了S态软件/时钟/外部中断，值为 `0x222`。补充（摘自 RISC-V 中文手册）：默认情况下，发生所有异常（不论在什么权限模式下）的时候，控制权都会被移交到M 模式的异常处理程序。但是 Unix 系统中的大多数例外都应该进行 S 模式下的系统调用。M 模式的异常处理程序可以将异常重新导向 S 模式，但这些额外的操作会减慢大多数异常的处理速度。因此，RISC-V 提供了一种异常委托机制。通过该机制可以选择性地将中断和同步异常交给 S 模式处理，而完全绕过 M 模式。
3. 内存溢出，可以直接改写操作系统的数据，可以拦截系统调用，还可以肆意消耗 CPU，内存等硬件资源。
4. 由 CSR 寄存器保证的特权级别；ASLR，即地址空间布局随机化。补充：TEE（可信执行环境），用于抵御恶意软件和攻击，确保敏感应用程序的安全。
5. `sret`，从 S-Mode 返回 U-Mode ；`ecall`，环境调用，从 U-Mode 陷入 S-Mode，；还有读写 S-Mode 的 CSR 寄存器，例如 `sepc`, `sstatus`, `sscratch`, `scause` 等等；补充：`wif`，让 CPU 进入低功耗模式等待，直到中断到来。`sfence.vma` 刷新 TLB 缓存。
6. 首先设置 `sstatus` 为 `SPP::Supervisor`，`sepc` 会被设置为触发 trap 的下一条指令，`scause` 会被设置为 trap 的原因，`stval` 会被设置为附加信息，然后跳转到 `stvec`，开始执行陷入处理程序。执行完毕后，通过 `sret` 返回到用户态，设置 `sstatus` 为 `SPP::Supervisor`。
7. 总体来讲就是用户态陷入到内核态的 trap_handler，执行完毕之后会从 trap_handler 返回到用户态。
8. 可以通过 `scause` 的最高位来判断，为 1 表示中断，为 0 表示异常。重要的寄存器：`sstatus`, `scause`, `sepc`, `stval`, `stvec`等等。具体含义不在赘述。
9. 用户态到内核态：应用程序执行系统调用；应用程序出错；应用程序执行完毕。内核态到用户态：trap handler 返回；执行下一个应用程序，需要初始化应用程序上下文。
10. Trap 上下文的含义为用户应用程序在陷入内核态前后的状态。Trap 上下文包括 CSR 寄存器和通用寄存器。如果不进行 Trap 上下文的保存与恢复，用户应用程序不能正常执行，因为寄存器的值全部乱了。

## 实验练习
### 实践作业
首先，最最重要的一点为要对齐 `USER_STACK_SIZE` 和 `test1_write0` 中的 `STACK_SIZE`，都设置为 `4096` 。一个应用程序可以合法访问的区域有两块，一块是应用程序加载的区域，另一块是用户栈。前者即 `[APP_BASE_ADDRESS, APP_BASE_ADDRESS + app_start[app_num] - app_start[app_num - 1])`。其中细节的点为，每次开始运行应用程序时， `app_num` 已经加1了（见 `/batch.rs`的 `run_next_app` 代码）；后者即 `[USER_STACK.get_sp() - USER_STACK_SIZE, USER_STACK.get_sp())`。`sys_write` 合法等价于写入区域要么落在应用程序加载的区域，要么落在用户栈，如果不合法，返回 `-1` 即可。
### 问答作业
1.RustSBI 版本：`[rustsbi] RustSBI version 0.3.1, adapting to RISC-V SBI v1.0.0`，测试结果：
```bash
[kernel] Loading app_5
[kernel] PageFault in application, kernel killed it.
[kernel] Loading app_6
[kernel] IllegalInstruction in application, kernel killed it.
[kernel] Loading app_7
[kernel] IllegalInstruction in application, kernel killed it.
```
2. 刚进入 `__restore` 的时候，`a0` 寄存器就是内核栈的栈顶，具体可以参见 `run_next_app` 中调用 `__restore` 的代码：
```rust
__restore(KERNEL_STACK.push_context(TrapContext::app_init_context(APP_BASE_ADDRESS, USER_STACK.get_sp())
        ) as *const _ as usize);
```
可以看到，这行代码将用户应用程序的 `TrapContext` 初始化，并且将其压入内核栈，实际传入的参数为这个栈帧的指针，即内核栈的栈顶。在 L46 - L51，从栈中恢复了 `sstatus` 的值，此值能够将特权级别改回用户级。还恢复了 `sepc` 的值，能够让 `sret` 返回到正确的地址（陷入内核前的下一条指令）。最后恢复了 `sscratch` 的值，此即用户栈的栈顶，结合 `sret` 前的 `csrrw sp, sscratch, sp` 指令，可以交换 `sscratch` 和 `sp` 的值，使得 `sret` 之后能够回到用户栈的栈顶继续执行程序。`x2` 和 `x4` 寄存器分别是 `sp` 和 `tp`。不改动 `sp`，是因为要基于目前 `sp` 的值继续恢复其他寄存器，所以留到最后恢复；而 `tp` 一般不会被改动，自然也没有保存与恢复的必要。L63 的含义前面已经说过，`sp` 与 `sscratch` 交换，可以继续在用户栈上执行应用程序，而且把内核栈顶巧妙地保存到 `sscratch` 中，等待下次发生 Trap，调用 `__alltraps` 的时候再交换回来（`__alltraps`第一条指令），得以恢复。`__restore` 中执行 `sret` 后发生状态切换，`sret` 返回到 `sepc` 存的地址，因为之前已经通过用户栈恢复了 `sepc` 的值，所以能够正确跳转到用户态。L13 发生的事前面已经说的很清楚了，不再赘述。
3. 并非需要保存所有寄存器，比如 `x0` 寄存器和大部分情况下的 `tp` 寄存器和浮点运算相关的寄存器就不需要保存和恢复 。值得注意的是，对于应用程序来讲，发生中断（例如键盘输入）是不可预料的，是很突然的，没有机会像普通调用一样去保存 "caller saved" 寄存器。但是对于主动的系统调用，完全可以预料，所以可以像正常调用一样区分 caller saved 和 callee saved 寄存器，从而加速。
