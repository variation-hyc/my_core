use core::hint::spin_loop;

use crate::arch::riscv::atomic::AtomicWord;

/// Raw non-blocking spin lock.
///
/// This lock only protects very short critical sections and does not sleep.
/// It is intended as a low-level building block.
pub struct RawSpinLock {
    state: AtomicWord, // 0: unlocked, 1: locked
}

impl RawSpinLock {
    pub const fn new() -> Self {
        Self {
            state: AtomicWord::new(0),
        }
    }

    #[inline]
    pub fn is_locked(&self) -> bool {
        self.state.load_relaxed() != 0
    }

    #[inline]
    pub fn try_lock(&self) -> bool {
        self.state.cmpxchg_acq_rel(0, 1).is_ok()
    }

    pub fn lock(&self) {
        loop {
            if self.try_lock() {
                return;
            }
            while self.is_locked() {
                spin_loop();
            }
        }
    }

    pub fn unlock(&self) {
        debug_assert!(self.is_locked(), "unlock an unlocked RawSpinLock");
        self.state.store_release(0);
    }
}

impl Default for RawSpinLock {
    fn default() -> Self {
        Self::new()
    }
}

