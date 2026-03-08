use core::sync::atomic::{AtomicUsize, Ordering};

/// A thin architecture-facing wrapper over `AtomicUsize`.
///
/// On `riscv64gc`, the compiler lowers these operations to RISC-V atomic
/// instructions (A extension) with the requested memory ordering.
pub struct AtomicWord(AtomicUsize);

impl AtomicWord {
    pub const fn new(v: usize) -> Self {
        Self(AtomicUsize::new(v))
    }

    #[inline]
    pub fn load_relaxed(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }

    #[inline]
    pub fn load_acquire(&self) -> usize {
        self.0.load(Ordering::Acquire)
    }

    #[inline]
    pub fn store_relaxed(&self, v: usize) {
        self.0.store(v, Ordering::Relaxed);
    }

    #[inline]
    pub fn store_release(&self, v: usize) {
        self.0.store(v, Ordering::Release);
    }

    #[inline]
    pub fn swap_acq_rel(&self, v: usize) -> usize {
        self.0.swap(v, Ordering::AcqRel)
    }

    #[inline]
    pub fn cmpxchg_acq_rel(&self, old: usize, new: usize) -> Result<usize, usize> {
        self.0
            .compare_exchange(old, new, Ordering::AcqRel, Ordering::Relaxed)
    }

    #[inline]
    pub fn cmpxchg_weak_acq_rel(&self, old: usize, new: usize) -> Result<usize, usize> {
        self.0
            .compare_exchange_weak(old, new, Ordering::AcqRel, Ordering::Relaxed)
    }
}
