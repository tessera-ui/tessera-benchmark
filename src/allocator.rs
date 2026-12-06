//! Lock-free counting global allocator for driver-free heap metrics.
//!
//! Wraps [`std::alloc::System`] and tracks cumulative allocation counts,
//! cumulative allocated bytes, and current live heap bytes using relaxed
//! atomics. Because it observes only Rust heap allocations made inside the
//! process, it excludes OS shared pages and GPU driver memory.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering},
};

/// Global allocator wrapper that records Rust heap allocation counters.
pub struct CountingAllocator;

static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);
static LIVE_BYTES: AtomicUsize = AtomicUsize::new(0);

/// Point-in-time snapshot of heap allocation counters.
#[derive(Clone, Copy, Debug, Default)]
pub struct AllocSnapshot {
    /// Cumulative number of allocations (`alloc`, `alloc_zeroed`, `realloc`).
    pub alloc_count: usize,
    /// Cumulative bytes requested across allocations.
    pub alloc_bytes: usize,
    /// Approximate live bytes currently allocated on the Rust heap.
    pub live_bytes: usize,
}

/// Allocation activity observed between two [`AllocSnapshot`] points.
#[derive(Clone, Copy, Debug, Default)]
pub struct AllocDelta {
    /// Number of allocations performed in the interval.
    pub alloc_count: usize,
    /// Bytes allocated in the interval.
    pub alloc_bytes: usize,
    /// Live heap bytes at the end of the interval.
    pub end_live_bytes: usize,
}

impl AllocSnapshot {
    /// Captures the current global allocator counters.
    #[inline]
    pub fn capture() -> Self {
        Self {
            alloc_count: ALLOC_COUNT.load(Ordering::Relaxed),
            alloc_bytes: ALLOC_BYTES.load(Ordering::Relaxed),
            live_bytes: LIVE_BYTES.load(Ordering::Relaxed),
        }
    }

    /// Computes the allocation delta from `self` (start) to `end`.
    #[inline]
    pub fn delta_to(self, end: Self) -> AllocDelta {
        AllocDelta {
            alloc_count: end.alloc_count.saturating_sub(self.alloc_count),
            alloc_bytes: end.alloc_bytes.saturating_sub(self.alloc_bytes),
            end_live_bytes: end.live_bytes,
        }
    }
}

unsafe impl GlobalAlloc for CountingAllocator {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
            LIVE_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        ptr
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
            LIVE_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        ptr
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE_BYTES.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) };
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(new_size, Ordering::Relaxed);
            if new_size >= layout.size() {
                LIVE_BYTES.fetch_add(new_size - layout.size(), Ordering::Relaxed);
            } else {
                LIVE_BYTES.fetch_sub(layout.size() - new_size, Ordering::Relaxed);
            }
        }
        new_ptr
    }
}
