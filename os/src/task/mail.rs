use alloc::{string::String, sync::Arc};

use crate::sync::UPSafeCell;

pub const MES_LEN: usize = 256;
pub const MES_CAP: usize = 16;

pub struct MailBox {
    buffer: Arc<UPSafeCell<MailRingBuffer>>,
}

impl MailBox {

    pub fn new() -> Self {
        Self {
            buffer: unsafe {Arc::new(UPSafeCell::new(MailRingBuffer::new()))}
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

    pub fn read(&self) -> String{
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
    head: usize,
    tail: usize,
}

impl MailRingBuffer {

    pub fn new() -> Self {
        Self {
            buffer: [0u8; MES_LEN * MES_CAP],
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
    pub fn read_message(&mut self) -> String {
        self.tail += 1;
        let mes_s = (self.tail - 1) % MES_CAP;
        String::from_utf8(
            self.buffer[mes_s * MES_LEN..(mes_s + 1) * MES_LEN].to_vec()).unwrap()
    }

    /// write a message into buffer, and return write len.
    pub fn write_message(&mut self, mes: &[u8]) -> usize {
        self.head += 1;
        let mes_s = ((self.head - 1) % MES_CAP) * MES_LEN;
        let write_len = MES_LEN.min(mes.len());
        let mes_e = mes_s + write_len;
        self.buffer[mes_s..mes_e].copy_from_slice(&mes[..MES_LEN]);
        write_len
    }
}

