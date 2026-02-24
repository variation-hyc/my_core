# Lab7 管道 & I/O重定向
## 0 一些想法和注意事项

### 0.0 管道
### 0.1 信号
- 为什么 `TaskControlBlockInner` 和 `SignalAction` 中各有一个 `mask` 字段？前者是决定是否接受特定的信号，如果某个信号被 `mask` 屏蔽，就直接忽略，不会被执行；而后者是决定特定的信号是否可以打断当前信号例程，如果某个信号被 `mask` 屏蔽，此信号不能够打断当前例程，但是仍然会被记录在进程的待处理信号集合中。
### 待办
- 所有权的问题要小心
```rust
    fn read(&self, buf: crate::mm::UserBuffer) -> usize {
        assert!(self.readable);
        assert!(!self.writable);
        let mut inner = self.buffer.exclusive_access();
        let mut pre_read: usize = 0;
        for buffer in buf.buffers {
            let len = buffer.len();
            for i in 0..len {
                if let Some(ch) = inner.read_byte() { // => 这里会报错所有权已经移动，是下面 drop 搞的鬼。
                    buffer[pre_read + i] = ch;
                } else {
                    //drop(inner); 
                    suspend_current_and_run_next();
                }
            }
            pre_read += len;
        }
        pre_read
    }
```
- 信号对进程调度产生的影响？