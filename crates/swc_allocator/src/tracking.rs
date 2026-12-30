//! Per-thread arena accounting for the allocation benchmarks.

use std::cell::Cell;

#[derive(Clone, Copy, Default)]
pub struct Stats {
    pub allocations: usize,
    pub reallocations: usize,
    /// Bytes in use when arenas were reset or dropped, including padding.
    pub released_bytes: usize,
}

thread_local! {
    static STATS: Cell<Stats> = const { Cell::new(Stats {
        allocations: 0,
        reallocations: 0,
        released_bytes: 0,
    }) };
    static IN_ARENA: Cell<bool> = const { Cell::new(false) };
}

pub fn take_stats() -> Stats {
    STATS.take()
}

/// Lets the benchmark's global allocator ignore backing chunk operations.
pub fn in_arena() -> bool {
    IN_ARENA.get()
}

pub(super) struct Operation(bool);

impl Operation {
    fn enter() -> Self {
        Self(IN_ARENA.replace(true))
    }
}

impl Drop for Operation {
    fn drop(&mut self) {
        IN_ARENA.set(self.0);
    }
}

pub(super) fn allocate() -> Operation {
    STATS.update(|mut stats| {
        stats.allocations += 1;
        stats
    });
    Operation::enter()
}

pub(super) fn resize() -> Operation {
    STATS.update(|mut stats| {
        stats.reallocations += 1;
        stats
    });
    Operation::enter()
}

#[cfg(not(all(target_arch = "wasm32", feature = "wasm_plugin")))]
pub(super) fn release(allocator: &crate::Allocator) -> Operation {
    // SAFETY: Only the lengths are read. The iterator never escapes this
    // function and no allocation can occur in this single-threaded arena.
    let bytes: usize = unsafe { allocator.arena.iter_allocated_chunks_raw() }
        .map(|(_, len)| len)
        .sum();
    STATS.update(|mut stats| {
        stats.released_bytes += bytes;
        stats
    });
    Operation::enter()
}

#[cfg(not(all(target_arch = "wasm32", feature = "wasm_plugin")))]
impl Drop for crate::Allocator {
    fn drop(&mut self) {
        let _op = release(self);
        // Free the backing chunks while the global allocator can identify them.
        drop(std::mem::take(&mut self.arena));
    }
}
