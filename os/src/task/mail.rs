use alloc::{string::String, sync::Arc, vec::Vec};

use crate::sync::UPSafeCell;

pub const MES_LEN: usize = 256;
pub const MES_CAP: usize = 16;

pub struct MailBox {
    buffer: Arc<UPSafeCell<MailRingBuffer>>,
}

impl MailBox {

    pub fn new() -> Self {
        Self {
            buffer: unsafe {Arc::new(UPSafeCell::new(MailRingBuffer::new()))},
        }
    }

    pub fn available_read(&self) -> usize {
        let mut ring_buf = self.buffer.exclusive_access();
        ring_buf.available_read()
    }

    pub fn available_write(&self) -> usize {
        let mut ring_buf = self.buffer.exclusive_access();
        ring_buf.available_write()
    }

    pub fn read(&self) -> Option<(Vec<u8>, usize)>{
        let mut ring_buf = self.buffer.exclusive_access();
        ring_buf.read_message()
    }

    pub fn write(&self, mes: &[u8]) -> usize {
        let mut ring_buf = self.buffer.exclusive_access();
        ring_buf.write_message(mes)
    }
}

pub struct MailRingBuffer {
    pub buffer: [u8; MES_LEN * MES_CAP],
    len_buf: [usize; MES_CAP],
    head: usize,
    tail: usize,
}

impl MailRingBuffer {

    pub fn new() -> Self {
        Self {
            buffer: [0u8; MES_LEN * MES_CAP],
            len_buf: [0usize; MES_CAP],
            head: 0,
            tail: 0,
        }
    }

    /// availabe bytes for read. 
    pub fn available_read(&self) -> usize {
        (self.head - self.tail) * MES_LEN
    }

    /// availbale bytes for write.
    pub fn available_write(&self) -> usize {
        (MES_CAP - self.head + self.tail) * MES_LEN
    }

    /// read a message.
    pub fn read_message(&mut self) -> Option<(Vec<u8>, usize)> {
        if self.available_read() == 0{
            return None;
        }
        self.tail += 1;
        let slot = (self.tail - 1) % MES_CAP;
        let mes_s = slot * MES_LEN;
        Some((
            self.buffer[mes_s..mes_s + MES_LEN].to_vec(),
            self.len_buf[slot],
        ))
    }

    /// write a message into buffer, and return write len.
    pub fn write_message(&mut self, mes: &[u8]) -> usize {
        if self.available_write() == 0{
            return 0;
        }
        self.head += 1;
        let slot = (self.head - 1) % MES_CAP;
        let mes_s = slot * MES_LEN;
        let write_len = MES_LEN.min(mes.len());
        self.len_buf[slot] = write_len;
        let mes_e = mes_s + write_len;
        self.buffer[mes_s..mes_s + MES_LEN].fill(0);
        self.buffer[mes_s..mes_e].copy_from_slice(&mes[..write_len]);
        write_len
    }
}
