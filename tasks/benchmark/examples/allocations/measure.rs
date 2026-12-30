use std::{
    alloc::{GlobalAlloc, Layout},
    cell::Cell,
    hint::black_box,
};

use mimalloc::MiMalloc;
use serde::Serialize;
use swc_next_allocator::tracking;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Metrics {
    pub heap_allocs: usize,
    pub heap_reallocs: usize,
    pub heap_deallocs: usize,
    pub heap_alloc_bytes: usize,
    pub heap_peak_growth: usize,
    pub arena_allocs: usize,
    pub arena_reallocs: usize,
    pub released_arena_bytes: usize,
}

#[derive(Serialize)]
pub struct Snapshot {
    total: Metrics,
    #[serde(skip_serializing_if = "Option::is_none")]
    parts: Option<[Metrics; 2]>,
}

#[derive(Clone, Copy, Default)]
struct Sample {
    metrics: Metrics,
    // A stage can free storage passed in by an earlier stage.
    live_delta: isize,
}

thread_local! {
    // Ignore the test harness and concurrent tests on other threads.
    static SAMPLE: Cell<Option<Sample>> = const { Cell::new(None) };
    static FIRST_PART: Cell<Option<Sample>> = const { Cell::new(None) };
}

fn record(old: usize, new: usize) {
    let _ = SAMPLE.try_with(|slot| {
        let Some(mut sample) = slot.get() else {
            return;
        };
        if tracking::in_arena() {
            return;
        }

        let metrics = &mut sample.metrics;
        // GlobalAlloc requires non-zero layouts, so zero denotes an absent block.
        let counter = match (old, new) {
            (0, _) => &mut metrics.heap_allocs,
            (_, 0) => &mut metrics.heap_deallocs,
            _ => &mut metrics.heap_reallocs,
        };
        *counter = counter.saturating_add(1);
        metrics.heap_alloc_bytes = metrics
            .heap_alloc_bytes
            .saturating_add(new.saturating_sub(old));
        sample.live_delta = sample
            .live_delta
            .saturating_add(new as isize - old as isize);
        metrics.heap_peak_growth = metrics
            .heap_peak_growth
            .max(sample.live_delta.max(0) as usize);
        slot.set(Some(sample));
    });
}

#[global_allocator]
static HEAP: CountingAllocator = CountingAllocator;

struct CountingAllocator;

// SAFETY: All operations forward the original pointers and layouts to the
// same allocator. Accounting only touches const-initialized, drop-free TLS.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { MiMalloc.alloc(layout) };
        if !ptr.is_null() {
            record(0, layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { MiMalloc.alloc_zeroed(layout) };
        if !ptr.is_null() {
            record(0, layout.size());
        }
        ptr
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let ptr = unsafe { MiMalloc.realloc(ptr, layout, size) };
        if !ptr.is_null() {
            record(layout.size(), size);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { MiMalloc.dealloc(ptr, layout) };
        record(layout.size(), 0);
    }
}

fn start() {
    tracking::take_stats();
    SAMPLE.set(Some(Sample::default()));
}

fn finish() -> Sample {
    let mut sample = SAMPLE.take().unwrap();
    let arena = tracking::take_stats();
    sample.metrics.arena_allocs = arena.allocations;
    sample.metrics.arena_reallocs = arena.reallocations;
    sample.metrics.released_arena_bytes = arena.released_bytes;
    sample
}

/// Mirrors Callgrind's dump before the type stripping pass.
pub fn boundary() {
    assert!(FIRST_PART.replace(Some(finish())).is_none());
    start();
}

pub fn run<I, O>(input: I, work: impl FnOnce(I) -> O) -> Snapshot {
    start();
    let _result = black_box(work(black_box(input)));
    let last = finish();
    let Some(first) = FIRST_PART.take() else {
        return Snapshot {
            total: last.metrics,
            parts: None,
        };
    };

    let a = first.metrics;
    let b = last.metrics;
    // The second peak is relative to the live bytes at the split.
    let peak = b.heap_peak_growth.saturating_add_signed(first.live_delta);
    Snapshot {
        total: Metrics {
            heap_allocs: a.heap_allocs + b.heap_allocs,
            heap_reallocs: a.heap_reallocs + b.heap_reallocs,
            heap_deallocs: a.heap_deallocs + b.heap_deallocs,
            heap_alloc_bytes: a.heap_alloc_bytes + b.heap_alloc_bytes,
            heap_peak_growth: a.heap_peak_growth.max(peak),
            arena_allocs: a.arena_allocs + b.arena_allocs,
            arena_reallocs: a.arena_reallocs + b.arena_reallocs,
            released_arena_bytes: a.released_arena_bytes + b.released_arena_bytes,
        },
        parts: Some([a, b]),
    }
}

#[test]
fn heap() {
    let previous = black_box(vec![0u8; 16]);
    let snapshot = run(previous, |previous| {
        drop(previous);
        let mut bytes = black_box(vec![0u8; 32]);
        bytes.reserve_exact(32);
        black_box(&bytes);
        bytes.shrink_to_fit();
        drop(black_box(bytes));
    });
    assert_eq!(
        snapshot.total,
        Metrics {
            heap_allocs: 1,
            heap_reallocs: 2,
            heap_deallocs: 2,
            heap_alloc_bytes: 64,
            heap_peak_growth: 48,
            ..Metrics::default()
        }
    );
    assert!(snapshot.parts.is_none());
}

#[test]
fn parts() {
    let snapshot = run((), |()| {
        let retained = black_box(vec![0u8; 16]);
        drop(black_box(vec![0u8; 8]));
        boundary();
        (retained, black_box(vec![0u8; 32]))
    });
    let [first, second] = snapshot.parts.unwrap();
    assert_eq!(first.heap_peak_growth, 24);
    assert_eq!(second.heap_peak_growth, 32);
    assert_eq!(snapshot.total.heap_peak_growth, 48);
    assert_eq!(snapshot.total.heap_allocs, 3);
    assert_eq!(snapshot.total.heap_deallocs, 1);
}

#[test]
fn arenas() {
    use swc_next_allocator::{Allocator, vec::ArenaVec};

    let allocator = Allocator::new();
    allocator.alloc_str("input");
    let snapshot = run(&allocator, |allocator| {
        let mut bytes = ArenaVec::with_capacity_in(1, allocator);
        bytes.push(1u8);
        bytes.push(2);
        let mut temporary = Allocator::new();
        temporary.alloc_str("first");
        temporary.reset();
        temporary.alloc_str("second");
        black_box(bytes)
    });
    assert_eq!(
        snapshot.total,
        Metrics {
            arena_allocs: 3,
            arena_reallocs: 1,
            released_arena_bytes: 5 + 6,
            ..Metrics::default()
        }
    );
}
