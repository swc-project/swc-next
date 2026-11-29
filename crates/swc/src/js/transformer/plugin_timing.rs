use std::{cell::Cell, sync::LazyLock, time::Instant};

thread_local! {
    static COUNTERS: Cell<[u64; 5]> = const { Cell::new([0; 5]) };
}

static START: LazyLock<Instant> = LazyLock::new(Instant::now);

pub(super) fn now() -> u64 {
    START.elapsed().as_nanos() as u64
}

fn record(index: usize, duration: u64) {
    COUNTERS.with(|cell| {
        let mut counters = cell.get();
        counters[index] += duration;
        counters[index + 1] += 1;
        cell.set(counters);
    });
}

pub(super) fn logic(duration: u64) {
    record(2, duration);
}

pub(super) fn edit_count(count: usize) {
    COUNTERS.with(|cell| {
        let mut counters = cell.get();
        counters[4] += count as u64;
        cell.set(counters);
    });
}

pub(super) fn stage<T>(body: impl FnOnce() -> T) -> T {
    let start = now();
    let result = body();
    record(0, now() - start);
    result
}

/// Take thread-local counters from an instrumented Node binding.
pub fn take() -> Vec<f64> {
    COUNTERS.with(|cell| cell.take().into_iter().map(|value| value as f64).collect())
}
