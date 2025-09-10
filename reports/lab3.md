# Lab 3 Multiprog OS & Coop OS & Time-sharing OS
## 0. 一些问题和注意事项
1. Lab 2 中实现的 `sys_write` 中的内存检查要小心，不能直接套用到 Lab3 中，因为应用程序加载的区域不再相同了，现在并非每一个应用程序都从 `APP_BASE_ADDRESS` 开始加载。
2. 在实现 Multiprog OS 的过程中，要注意应用的加载和执行控制不再集成到 `batch.rs` 中，而是分离为 `loader.rs` 和 `task.rs` 两个子模块。
3. 在用 `__switch` 函数切换任务上下文的时候，一个比较精妙的操作是：在 `task/switch.rs` 中将 `__switch` 的汇编代码硬编码到其中，然后声明 `__switch` 为一个 Rust 函数，这样编译器就可以帮我们自动插入保存和恢复寄存器的代码，省去了手动管理寄存器的麻烦。
4. 在协作式系统中，调用 `sys_yield` 后可能长时间不能恢复，可能远大于 I/O 相应完成的时间，怎么解决这个问题？
5. 反正 `sys_yield` 需要陷入内核态，为什么有了 `TrapContext`，还需要 `TaskContext` ?  
6. `s0`~`s11` 寄存器是什么，为什么需要手动维护？是 Callee Saved 寄存器。`__switch` 函数是我们手写汇编的，所以编译器并不会自动帮我们维护 `__switch` 作为被调用者的寄存器，只会自动维护 `__switch` 的调用者的寄存器，所以需要我们手动维护。
7. 目前不支持 Trap 的嵌套，运行在内核时，不会被 Trap 打断，具体而言，在 S-Mode，总是设置 `sstatus.sie` 为 0。
8. 跟 Trap 相关的寄存器，如 `sstatus` 和 `sepc`，并非 caller saved 寄存器或者 callee saved 寄存器，而是特权上下文的一部分。
9. `__switch` 函数结束后发生了什么？`__switch` 函数会返回到下一个任务的 `ra` 处，如果下一个任务是新的任务，其 `ra` 为 `__restore` 的入口处，因为每个任务的初始化代码为： `tasks[i].task_cx = TaskContext::goto_restore(init_app_cx(i));`，其中 `goto_restore` 函数把 `ra` 设置为 `__restore` 入口；如果下一个任务是之前已经运行了一段时间的任务，其 `ra` 在 `trap_handler` 的结束处，因为此任务之前一定触发了 `Trap::Interrupt(Interrupt::SupervisorTimer)`，然后执行 `suspend_current_and_run_next();` 进行任务切换，此时其 `ra` 被设置为 `suspend_current_and_run_next()` 的下一句，即 `trap_handler` 的结束处。不管怎样，`__switch` 结束后，一定能够立马顺利执行 `__restore`，从而回到用户态。
10. 在调用 `__switch` 函数的地方的后面加一句 `trace!("Could this be displayed after __switch?");`，然后执行 `make run`，发现居然可以打印出这句话（见下图），有点反直觉啊，`__switch` 之后不是切换到下一个任务了吗？为什么之后这条语句还会被执行？的确是切换到下一个任务，但是下一个任务的返回地址恰恰就是 `__switch` 之后的那一条语句（`run_fist_task` 中的 `__switch` 除外，这一点从图示也可以看出），然后再从 `run_next_task`（或者 `run_first_task`）处层层返回，最终进入 `__restore`。![print_after_switch](pics/3-4.png)

## 1. 课后练习
### 1.1 编程题
1. 任务开始运行或者暂停的关键节点有：`mark_current_suspended`, `mark_current_exited`, `run_first_task` 和 `run_next_task`。只需要在函数里边加入相应的打印信息即可，例如：在 `mark_current_suspended` 中插入：`debug!("Task {} suspended!", cur_task);`。最终成效图（篇幅有限，仅展示部分）：![3-1](pics/3-1.png)
2. （此题提到的函数的具体实现见 commit `feat: add kernel and user time counter`）关键是利用 `timer.rs` 中提供的 `get_time_us` 函数来监控系统运行的时间。为了能够统计各个应用程序在内核态和用户态上占用的时间，需要在 `TaskControlBlock` 结构体中加入 `user_time` 和 `kernel_time` 字段，还要在 `TaskManagerInner` 中加入 `timer_snapshot` 字段用于记录计时器的一个快照，函数 `refresh_global_timer` 负责更新快照，如此一来，就可用两次快照之间的增量来计算度过的时间。为了专门统计在内核中的时间，在 `trap_handler` 函数中的首尾处分别插入 `kernel_time_start` 和 `kernel_time_end` 函数，分别对 `user_time` 和 `kernel_time` 做一次结算。然后分别在 `mark_current_suspended` 和 `mark_current_exited` 中对 `kernel_time` 做一次结算，最后别忘了在 `run_first_task` 中插入一个 `refresh_global_timer` 函数，对计时器做初始化。

在实践中，我踩了一个大坑——在某些函数的作用域中，`let inner = self.inner.exclusive_access()` 还没有得到释放的时候，我调用了另一个需要用到此可变引用的函数，例如，之前我实现了一个名为 `update_time_record` 的函数，作为一个统一接口，对 `kernel_time` 和 `user_time` 更新，接着我在 `mark_current_suspended` 中调用 `update_time_record`，编译器会报错：`already borrowed: BorrowMutError`。
```rust
fn mark_current_suspended(&self) {
    let mut inner =self.inner.exclusive_access(); // <======== 已经申请了一个 borrow_mut.
    let cur_task = inner.current_task;
    // settle kernel time increment
    self.update_time_record(cur_task, "S", inner.refresh_global_timer()); // <======== 错误：此函数内部申请了一个 borrow_mut， 然而前一个还没有释放!
    debug!("Task {} suspended!", cur_task);
}

fn update_time_record(&self, id:usize, mode:&str, time_passed: usize) {// update kernel time or user time of task $id.
    debug!("now updating!");
    let mut inner = self.inner.exclusive_access();
    match mode {
        "S" => {inner.tasks[id].kernel_time += time_passed;},
        "U" => {inner.tasks[id].user_time += time_passed;},
        _ => {panic!("Not a valid mode!");},
    }
}
```
我这样写的初衷是为了尽量模块化，增加代码的可读性和可维护性，然而 Rust 为了安全起见，并不允许我这样做，这或许是一种不得已的取舍吧。其实还有一种方法，就是重构已有的代码，将所有需要用到 `inner` 的逻辑块都模块化，这样每个 `inner` 都在各自模块中被释放，就不会出现这种问题，但是工作量可能较大，就此作罢。
3. 感觉比较复杂，暂时跳过。
4. 题意应该是让我们算 `__switch` 函数的开销，比较棘手的是，`__switch` 函数是用汇编写的，我们不方便在这个函数的头尾处设置监视。实际上无需把监视放在内部，把监视放在 `__switch` 外部的两端即可（想不明白可以参考 0.9 小节和 0.10 小节中的讨论）。为了调用的方便，直接把原来的 `switch::__switch` 的两端加上监视，然后包装为新的 `__switch` 接口：
```rust
/// 切换的开始时间
static mut SWITCH_TIME_START: usize = 0;
/// 切换的总时间
static mut SWITCH_TIME_COUNT: usize = 0;

unsafe fn __switch(current_task_cx_ptr: *mut TaskContext, next_task_cx_ptr: *const TaskContext) {
    unsafe {SWITCH_TIME_START = get_time_us();}
    unsafe {switch::__switch(current_task_cx_ptr, next_task_cx_ptr);}
    unsafe {SWITCH_TIME_COUNT += get_time_us() - SWITCH_TIME_START;}
}

fn get_switch_time_count() -> usize {
    unsafe { SWITCH_TIME_COUNT }
}
```
到此还没有结束，仔细想想会发现，对于第一次运行的任务，`switch::__switch` 返回之后并不会回到 `unsafe{SWITCH_TIME_COUNT += get_time_us() -SWITCH_TIME_START;}`， 而是会回到 `__restore`（因为初始化时 `ra` 寄存器被设置为 `__restore`），为了将第一次的切换开销也统计在内，还需要做出一些修改。为了将两种情况都包含在内，有一种想法是修改 `__restore` 函数，在开头先跳转到 `switch_cost` 函数（假设已经写好了），然后再回来。这样固然是可行，但是我觉得尽量不要对源码做这么大的修改，尤其是牵扯到 Trap 核心功能的代码。还有其他方法吗？经过思考，发现可以从初始化时的 `goto_restore` 函数入手，让 `goto_restore` 先不要直接把 `ra` 寄存器设置为 `__restore`，可以先设置为 `__after_switch`，然后让 `__after_switch` 执行计时的逻辑，然后再返回到 `__restore`，`__after_switch` 的具体写法值得一看：
```
__after_switch:
    mv a0, sp
    call switch_cost
    mv sp, a0
    j __restore
```
通过 `a0` 和 `sp` 的互相倒，巧妙的避免了 `sp` 的修改，从而使得 `__restore` 可以正常运行。其中的 `switch_cost` 函数可以定义在 `task/mod.rs` 中，利用 `#[unsafe(no_mangle)]` 和 `extern "C"` 让汇编得以调用。具体代码如下：
```rust
#[unsafe(no_mangle)]
pub unsafe extern "C" fn switch_cost(cx: usize) -> usize {
    //trace!("Now we are in switch_cost!");
    unsafe {SWITCH_TIME_COUNT += get_time_us() - SWITCH_TIME_START;}
    cx
}
```
这样一来，不论是否为初次运行的任务，都可以在 `__switch` 前后执行统计切换时间的代码。再插一嘴，统计时间的代码中，尽量不要加入其他逻辑（例如 log 语句），否则会显著增加任务切换的消耗。
5. 经过调查，了解到 `sstatus` 的 `sie` 为能够决定内核是否响应中断，`sie = 0` 时，S-Mode 屏蔽所有中断；`sie = 1` 时，S-Mode 可以响应中断。`spie` 是 `sie` 的备份，当中断发生时，`spie` 存入 `sie` 的值，然后 `sie` 再修改为 0。中断结束，即 `sret` 时，`sie` 再从 `spie` 恢复。具体的实现，暂且留到后面。
   
### 1.2 问答题
1. 协作式调度依赖各个任务自觉交出 CPU 资源，具体到本项目来讲，需要主动调用 `yield_` 函数来暂停运行；而抢占式调度由内核管理一个全局的时间片，让每个应用轮流占用时间片，当某个时间片到期时，硬件会触发一个中断，然后我们实现的 `trap_handler` 函数会挂起当前任务并运行下一个。
2. 这三者统一被称为 Trap（陷入），在这个项目里都由 `stvec` 寄存器引导到 `__all_traps`，然后进入 `trap_handler`。中断多指来自外部硬件（比如时钟，鼠标，键盘等等）；异常通常指 CPU 内部执行指令时遇到了错误或者无法正常运行的情况，例如 Page Fault，除以0，断点等等；系统调用是一种特殊的异常，是用户态有意识的调用内核提供的接口，从而陷入内核态安全地执行。
3. 见官方文档。
4. 检查 mcause 寄存器的最高位，1 表示中断，0 表示异常。
5. CLINT 负责处理时钟中断和核间软件中断，而 PLIC 负责外部来源的中断。
6. 原生 RISCV 并不支持中断嵌套。另外的信息见 1.1.5 的讨论。
7. 本项目的任务可以看作简化版的进程，目前尚未支持地址空间隔离之类的功能。
8. 分为两部分，一部分是代码由 `linker.ld` 链接之后形成的可执行二进制文件，包含 `.text`, `.rodata`, `.data` 和 `.bss` 段；另一部分是 os 为任务开辟的用户栈。
9. 包含任务状态和任务上下文（必须）；以及运行时间和系统调用次数（可选实现）。
10. `ra` 用于记录返回地址，以便任务继续从触发 Trap 的后一条指令开始执行；`sp` 用于恢复用户栈；s系列寄存器是 callee saved 寄存器，也由我们手动维护；剩下的通用寄存器和一些 CSR 寄存器（例如 `sstatus`），由编译器自动帮我们维护。
11. 特权级上下文切换可以发生在中断异常时，可以非常突然，无法让编译器事先预料，所以所有的寄存器都需要我们手动维护；而任务上下文由内核有计划地触发，所以不需要我们维护 caller saved 寄存器，因为编译器自动插入了维护代码。
12. 因为要直接操纵寄存器。
13. 系统调用和时钟中断。
14. 用户栈是相对灵活的，`sp` 可任指；而内核栈相对保守，始终在一个特定范围内。
15. 总体和本项目我们实现的部分非常相似，不再赘述，具体可以自行阅读源码。

## 2. 实践练习
此题需要我们完成一个 `sys_task_info` 系统调用，要求能够反映任务的信息，例如当前查询的任务 ID，任务状态（Ready, Running 之类），任务的系统调用情况（系统调用种类和次数）还有任务运行的时间。题目提示我们需要维护一个 `TaskInfo` 结构体：
```rust
pub struct TaskInfo {
    id: usize,
    status: TaskStatus,
    call: [SyscallInfo, MAX_SYSCALL_NUM],
    time: (usize, usize) // 原来是 time: usize
}

struct SyscallInfo {
    id: usize,
    times: usize,
}
```
为了更细致的反应运行时间，我把 `time` 的类型改为了 `(usize, usize)`，分别记录 `kernel_time` 和 `user_time`（反正我们之前已经实现了）。
先想一想会有哪些主要的改动：首先每次切换任务时，需要同步 `status` 的改变（旧的任务被挂起， `status` 变为 `Ready`；新的任务开始，其 `status` 变为 `Running`；若有任务完成，其 `status` 变为 `Exited`）;每次对内核态或者用户态的运行时间结算时，也要同步反映到 `TaskInfo::time` 中；每次在 `trap_handler` 中进行系统调用时，需要同时记录其类型，并在次数上累加一次。总体来讲，尽量像之前一样向外提供各种功能的函数接口，而不是将一些变量直接暴露在外。

为了管理方便，还是将所有的任务统一用 `TaskManager` 来管理。首先，在 `TaskManagerInner` 结构体中加入一个成员 `tasks_info` 来记录各个任务的信息：
```rust
struct TaskManagerInner {
    tasks: [TaskControlBlock; MAX_APP_NUM],
    tasks_info:[TaskInfo; MAX_APP_NUM], // <==== 新增
    current_task: usize, // only imply current task, cannot know anything about others.
    timer_snapshot: usize, // snapshot of global timer.
}
```

既然题目说可以大胆修改已有框架，那么就先解决在 1.1.2（编程题第二题）中遇到的麻烦，现在，我打算尽量模块化各个功能，除了最底层的函数以外，尽量避免在函数中直接使用 `inner = self.inner.exclusive_access()`，从而避免使用嵌套函数容易出错的问题。具体的函数实现见[task/mod.rs](/os/src/task/mod.rs)，此处不再赘述。接下来就是实现 `sys_task_info`。依照上面确定的思路，固然是没有问题的，但是我发现这样的实现和官方的测试样例（见[rCore-Tutorial-Code-2023S](https://github.com/LearningOS/rCore-Tutorial-Code-2023S)）接口完全对不上，官方的思路并非让我们在运行内核的时候维护一个 `TaskInfo` 变量，只是需要我们最终把 `sys_task_info` 的结果呈现到某个 `TaskInfo` 结构体中而已。这里给出测试程序中的片段，可以更加清楚其意图：
```rust
// user/src/bin/ch3_taskinfo.rs
pun fn main() -> usize {
    // ......
    let mut info = TaskInfo::new();
    // ......
    assert_eq!(0, task_info(&mut info)); // <==== 呈现到 info 结构体中
    // ......
    assert_eq!(0, info.syscall_times[SYSCALL_EXIT]);
    assert!(t4 - t1 <= info.time + 1);
    // ......
}
```
为了提供维护 `TaskInfo` 要求的任务状态，系统调用次数和运行时间功能，我在 `TaskControlBlock` 中新增了以下成员变量：
```rust
pub struct TaskControlBlock {
    pub task_status: TaskStatus,
    pub task_cx: TaskContext,
    pub kernel_time: usize,
    pub user_time: usize,
    pub running_time: usize, // <===== 新增
    pub syscall_times: [u8; config::MAX_SYSCALL_NUM], // <===== 新增
}
```
得益于之前的封装函数，现在要维护 `running_time`，只需要一点点改动：
```rust
    fn update_time_record(&self, id:usize, mode:&str, time_passed: usize) {
        let mut inner = self.inner.exclusive_access();
        inner.tasks[id].running_time += time_passed; // <===== 新增
        match mode {
        // ....
        }
    }
```
至于 `syscall_times` 的维护，只需要在 `trap_handler` 中稍作添加——在触发 `Exception::UserEnvCall` 的时候将相应的系统调用的计数器加一即可。具体来讲，使用了 `TaskManager` 提供的 `count_syscall_times` 方法：
```rust
// trap/mod.rs
pub fn trap_handler(cx: &mut TrapContext) -> &mut TrapContext {
    // ......
    match scause.cause() {
        Trap::Exception(Exception::UserEnvCall) => {
            count_syscall_times(cx.x[17]);
            // ......
        }
        // ......
    }
}

// task/mod.rs
pub fn count_syscall_times(syscall_id:usize) {
    TASK_MANAGER.count_syscall_times(syscall_id);
}

impl TaskManager {
    // .......
    fn count_syscall_times(&self, syscall_id: usize) {
        let mut inner = self.inner.exclusive_access();
        let current = inner.current_task;
        inner.tasks[current].syscall_times[syscall_id] += 1;
    }
    // ......
}
```
其中 `user` 侧 `task_info` 的实现如下：
```rust
// user/src/lib.rs
pub fn task_info(info: &mut TaskInfo) -> isize {
    sys_task_info(info)
}
```
`sys_task_info`如下：
```rust
// user/src/syscall.rs
pub fn sys_task_info(info: &mut TaskInfo) -> isize {
    syscall(SYSCALL_TASK_INFO, [info as *const _ as usize, 0, 0])
}
```
可以看到，最终传递给 `syscall` 的参数，其实是原来的 `&mut TaksInfo` 经过类型转换后得到的地址（内存位置），因此我将 `os` 侧的 `sys_task_info` 系统调用设计为：
```rust
// os/syscall/process.rs
pub fn sys_task_info(info: *mut TaskInfo) -> isize {
    get_task_info(info)
}
```
其中 `get_task_info` 负责具体地修改 `info` 指向的值：
```rust
// os/task/mod.rs
pub fn get_task_info(info: *mut TaskInfo) -> isize {
    TASK_MANAGER.get_task_info(info)
}

impl TaskManger{
    // ......
    fn get_task_info(&self, info: *mut TaskInfo) -> isize {
        if info.is_null(){
            println!("Info is invalid!!!");
            return -1;
        }else{
            let inner = self.inner.exclusive_access();
            let current = inner.current_task;
            unsafe {
                *info = TaskInfo {
                    status: inner.tasks[current].task_status,
                    syscall_times: inner.tasks[current].syscall_times,
                    time: inner.tasks[current].running_time,
                };
                return 0;
            }
        }
    }
    // ......
}
```
至此 `sys_task_info` 系统调用实现完成。关于测试，特别是关于 `sys_write` 调用次数的测试，一定要注意到：官方代码中 `user/console.rs` 实现的 `print` 和 `Write Trait` 等和文档中搭建起来的不太一样，如果是后者，`sys_write` 只会调用一次，个人测试的时候注意修改即可。另外，测试 `ch3_taskinfo` 的时候，要把其他的应用程序移除，否则会影响 `get_time` 的表现。

在实践中，还有非常重要的一点要补充：一定要小心不要把 `TaskManager` 中的 `syscall_times` 数组开的太大，否则会爆内存，导致 `Page Fault` 的出现。我试着改为官方提供的 `[u32; MAX_SYSCALL_NUM]`，然后运行 `make run`，可以通过测试，但是如果加上 log 语句，即执行 `make run LOG=TRACE` ，又会爆内存，导致 `Page Fault`。在我的项目中，为了能够方便地查看日志输出，我选择把 `syscall_times` 数组进一步缩小为 `[u8; MAX_SYSCALL_NUM]`。