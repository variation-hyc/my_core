#![allow(unused)]
use alloc::sync::{Arc, Weak};
use crate::{sync::UPSafeCell, task::suspend_current_and_run_next};
use super::File;

pub struct Pipe {
    readable: bool,
    writable: bool,
    buffer: Arc<UPSafeCell<PipeRingBuffer>>,
}

impl Pipe {
    pub fn read_end_with_buffer(buffer: Arc<UPSafeCell<PipeRingBuffer>>) -> Self {
        Self {
            readable : true,
            writable: false,
            buffer,
        }
    }

    pub fn write_end_with_buffer(buffer: Arc<UPSafeCell<PipeRingBuffer>>) -> Self {
        Self {
            readable: false,
            writable: true,
            buffer,
        }
    }
}

impl File for Pipe {
    fn readable(&self) -> bool {
        self.readable
    }

    fn writable(&self) -> bool {
        self.writable
    }

    /// read from a pipe. If there is avaliable bytes in ring buffer, read as much as it can.
    /// If there is no avaliable bytes, and there is a valid write end, then block wait until
    /// write end writes.
    fn read(&self, mut buf: crate::mm::UserBuffer) -> usize {
        assert!(self.readable);
        assert!(!self.writable);
        let mut read_len: usize = 0;
        let mut buf_iter = buf.into_iter();
        loop {
            let mut ring_buf = self.buffer.exclusive_access();
            let available = ring_buf.available_read();
            if available == 0 { // empty buffer
                if ring_buf.write_end_alive() { // block and wait.
                    drop(ring_buf);
                    suspend_current_and_run_next();
                    continue;
                } else { // no write end
                    return read_len;
                }
            } 
            for i in 0..available {
                if let Some(byte_ref) = buf_iter.next() {
                    unsafe {
                        *byte_ref = ring_buf.read_byte().unwrap();
                    }
                    read_len += 1;
                } else {
                    return read_len;
                }
            }
            return read_len;
        }
    }
     

    /// 
    fn write(&self, buf: crate::mm::UserBuffer) -> usize {
        assert!(self.writable);
        assert!(!self.readable);
        let mut already_write_len: usize = 0;
        let mut should_write_len: usize = buf.len();
        let mut buf_iter = buf.into_iter();
        loop {
            let mut ring_buf = self.buffer.exclusive_access();
            if !ring_buf.read_end_alive() { // broken pipe.
                return already_write_len;
            }
            if ring_buf.available_write() == 0{ // block process.
                drop(ring_buf);
                suspend_current_and_run_next();
                continue;
            }
            for _ in 0..ring_buf.available_write() {
                if let Some(byte_ref) = buf_iter.next() {
                    unsafe {
                        ring_buf.write_byte(*byte_ref);
                    }
                    already_write_len += 1;
                    if already_write_len == should_write_len {
                        return already_write_len;
                    }
                } else {
                    return already_write_len;
                }
            }
        }
    }

    fn get_stat(&self) -> Option<super::Stat> {
        None
    }

}

const RING_BUFFER_SIZE: usize = 32;

#[derive(PartialEq, Clone, Copy)]
enum RingBufferStatus {
    FULL,
    EMPTY,
    NORMAL,
}

pub struct PipeRingBuffer {
    arr: [u8; RING_BUFFER_SIZE],
    head: usize,
    tail: usize,
    status: RingBufferStatus,
    write_end: Option<Weak<Pipe>>,
    read_end: Option<Weak<Pipe>>,
}

impl PipeRingBuffer {
    pub fn new() -> Self {
        Self {
            arr: [0u8; RING_BUFFER_SIZE],
            head: 0,
            tail: 0,
            status: RingBufferStatus::EMPTY,
            write_end: None,
            read_end: None,
        }
    }
    /// available read. [head, tail)
    pub fn available_read(&self) -> usize {
        self.tail - self.head
    }

    /// available write. [head, tail)
    pub fn available_write(&self) -> usize {
        RING_BUFFER_SIZE - (self.tail - self.head)
    }

    /// set a write_end
    pub fn set_write_end(&mut self, write_end: &Arc<Pipe>) {
        self.write_end = Some(Arc::downgrade(write_end));
    }

    /// set a read_end
    pub fn set_read_end(&mut self, read_end: &Arc<Pipe>) {
        self.read_end = Some(Arc::downgrade(read_end));
    }

    /// test if write end alive.
    pub fn write_end_alive(&self) -> bool {
        self.write_end.as_ref().unwrap().upgrade().is_some()
    }

    pub fn read_end_alive(&self) -> bool {
        self.read_end.as_ref().unwrap().upgrade().is_some()
    }

    /// dequeue.
    pub fn read_byte(&mut self) -> Option<u8> {
        if self.available_read() > 0 {
            self.status = RingBufferStatus::NORMAL;
            let ret = self.arr[self.head % RING_BUFFER_SIZE];
            self.head += 1;
            Some(ret)
        } else {
            self.status = RingBufferStatus::EMPTY;
            None
        }
    }

    /// inqueue.
    pub fn write_byte(&mut self, ch: u8) {
        if self.available_write() > 0 {
            self.status = RingBufferStatus::NORMAL;
            self.arr[self.tail % RING_BUFFER_SIZE] = ch;
            self.tail += 1;
        } else {
            self.status = RingBufferStatus::FULL;
        }
    }
}

/// new a ring buffer, and return (read_end, write_end).
pub fn make_pipe() -> (Arc<Pipe>, Arc<Pipe>) {
    let ring_buffer = unsafe{
        Arc::new(UPSafeCell::new(PipeRingBuffer::new()))
    };
    let read_end = Arc::new(Pipe::read_end_with_buffer(Arc::clone(&ring_buffer)));
    let write_end = Arc::new(Pipe::write_end_with_buffer(Arc::clone(&ring_buffer)));
    ring_buffer.exclusive_access().set_read_end(&read_end);
    ring_buffer.exclusive_access().set_write_end(&write_end);
    (read_end, write_end)
}