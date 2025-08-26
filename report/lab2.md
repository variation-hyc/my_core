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

