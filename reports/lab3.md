# Lab 3 Multiprog OS & Coop OS & Time-sharing OS
## 一些问题和注意事项
1. Lab 2 中实现的 `sys_write` 中的内存检查要小心，不能直接套用到 Lab3 中，因为应用程序加载的区域不再相同了，现在并非每一个应用程序都从 `APP_BASE_ADDRESS` 开始加载。
2. 在实现 Multiprog OS 的过程中，要注意应用的加载和执行控制不再集成到 `batch.rs` 中，而是分离为 `loader.rs` 和 `task.rs` 两个子模块。
3. 在用 `__switch` 函数切换任务上下文的时候，一个比较精妙的操作是：在 `task/switch.rs` 中将 `__switch` 的汇编代码硬编码到其中，然后声明 `__switch` 为一个 Rust 函数，这样编译器就可以帮我们自动插入保存和恢复寄存器的代码，省去了手动管理寄存器的麻烦。
4. 在协作式系统中，调用 `sys_yield` 后可能长时间不能恢复，可能远大于 I/O 相应完成的时间，怎么解决这个问题？
5. 反正 `sys_yield` 需要陷入内核态，为什么有了 `TrapContext`，还需要 `TaskContext` ?  
6. `s0`~`s11` 寄存器是什么，为什么需要手动维护？是 Callee Saved 寄存器。`__switch` 函数是我们手写汇编的，所以编译器并不会自动帮我们维护 `__switch` 作为被调用者的寄存器，只会自动维护 `__switch` 的调用者的寄存器，所以需要我们手动维护。
7. 目前不支持 Trap 的嵌套，运行在内核时，不会被 Trap 打断，具体而言，在 S-Mode，总是设置 `sstatus.sie` 为 0。