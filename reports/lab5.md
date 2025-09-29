# Lab 5 Process OS
## 0 一些问题和注意事项
1. `fork` 创建新进程，复制资源。父进程的返回值为创建的子进程的 PID，子进程的返回值为 0。
2. `watipid` 彻底释放一个僵尸进程的全部资源。所谓僵尸进程是释放了一部分资源的进程，具体哪些资源还没有释放呢？
3. 如果父进程比子进程先退出，那么子进程就变为用户初始进程的子进程。
4. `exec` 清空地址空间，加载一个新的可执行文件。在 UNIX 中，需要通过 `fork` 和 `exec` 的组合来创建一个新的进程，为了缓解 `fork` 复制父进程的开销，CoW 就很有必要了。
5. 再好好梳理一下 `RefCell`, `Weak`, `Arc` 等智能指针的运用场景。
6. `exit_code` 有什么用？

## 1 课后练习
### 1.1 编程题

## 2 实验练习
这次的两个实验练习都比较简单。第一个练习要求实现一个 `spawn` 方法来代替 `fork + exec`，我的方案是用 `MemorySet::from_elf` 方法加载出 `memory_set`, `user_sp`, `entry_point`，然后用它们来建立新进程的 `TaskControlBlock`，最后和父进程做关联即可，比较简单，不再赘述。第二个练习要求实现 Stride 调度算法，引入了 `stride` 和 `priority` 这两个新的属性，我设计了一个新的结构体 `SchedEntity` 来保存它们，然后在 `TaskControlBlockInner` 中加入一个新的字段 `sched_entity: SchedEntity`。为了高效地查找 `stride` 最小的任务，我用 `BTreeSet` 模拟了一个优先队列，并且为了方便比较，我用 `SchedWrapper` 结构体包裹了 `Arc<TaskControlBlock>`，并为之实现了 `Ord`, `PartialOrd`, `PartialEq` 和 `Eq` Trait：
```rust
// task/manager.rs

struct SchedWrapper(Arc<TaskControlBlock>);

pub struct TaskManager {
   ready_set: BTreeSet<SchedWrapper>, 
}

impl Ord for SchedWrapper {
    fn cmp(&self, other: &Self) -> Ordering {
        if Arc::ptr_eq(&self.0, &other.0) {
            return Ordering::Equal;
        }
        let inner = self.0.inner_exclusive_access();
        let other_inner = other.0.inner_exclusive_access();
        let stride = inner.sched_entity.stride;
        let other_stride = other_inner.sched_entity.stride;
        match stride.cmp(&other_stride) {
            Ordering::Equal => {
                (self.0.as_ref() as *const TaskControlBlock as usize)
                    .cmp(&(other.0.as_ref() as *const TaskControlBlock as usize))
            }
            other_ordering => other_ordering,
        }
    }
}

impl PartialOrd for SchedWrapper {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for SchedWrapper {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for SchedWrapper {}
```
值得注意的是，`BTreeMap` 理论上要求每个元素都不相同，为此，在判断是否相等时，我比较了两者的指针，这样就保证了即使两个任务的 `stride` 相等，也不会判定为同一个元素。最后对 `TaskManager::add` 和 `TaskManager::fetch` 稍作修改即可：
```rust
// task/manager.rs

impl TaskManager {
    pub fn add(&mut self, task: Arc<TaskControlBlock>) {
        self.ready_set.insert(SchedWrapper(task));
    }

    pub fn fetch(&mut self) -> Option<Arc<TaskControlBlock>> {
        if let Some(wrapper) = self.ready_set.pop_first() {
            let mut inner = wrapper.0.inner_exclusive_access();
            inner.sched_entity.stride += BIG_STRIDE / inner.sched_entity.priority;
            drop(inner);
            Some(wrapper.0)
        } else {
            None
        }
    }
}
```
至于 `sys_set_priority`，过于简单，不再赘述。测试结果如下：![5-1](pics/5-1.png)`Max_ratio/Min_ratio=1.0385`，符合要求。 