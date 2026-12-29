//! Measure parsing and formatting on the same in-memory stylesheets.
//! Run the allocation sample separately from the timed batches.

use std::{
    alloc::{GlobalAlloc, Layout},
    env, fs,
    hint::black_box,
    path::Path,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    time::Instant,
};

use mimalloc::MiMalloc;
use swc_next_css_parser::{Dialect, ParseOptions, events, parse};
use swc_next_formatter::css;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

struct CountingAllocator;

static COUNTING: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

fn record(size: usize) {
    if COUNTING.load(Relaxed) {
        CALLS.fetch_add(1, Relaxed);
        BYTES.fetch_add(size, Relaxed);
    }
}

// SAFETY: all pointers and layouts pass unchanged to the same global allocator.
// Recording uses only atomics and cannot allocate or unwind.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { MiMalloc.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { MiMalloc.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record(size);
        unsafe { MiMalloc.realloc(ptr, layout, size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { MiMalloc.dealloc(ptr, layout) }
    }
}

fn measure(stage: &str, bytes: usize, run: impl Fn()) {
    run();
    CALLS.store(0, Relaxed);
    BYTES.store(0, Relaxed);
    COUNTING.store(true, Relaxed);
    run();
    COUNTING.store(false, Relaxed);

    let iterations = (2 * 1024 * 1024 / bytes.max(1)).clamp(2, 512);
    let mut samples = [0.0; 7];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..iterations {
            run();
        }
        *sample = start.elapsed().as_secs_f64() * 1e6 / iterations as f64;
    }
    samples.sort_unstable_by(f64::total_cmp);
    println!(
        "{stage}: {:.2} us, {} allocations, {} requested bytes",
        samples[samples.len() / 2],
        CALLS.load(Relaxed),
        BYTES.load(Relaxed)
    );
}

fn main() {
    for path in env::args().skip(1) {
        let source = fs::read_to_string(&path).unwrap();
        println!("{path} ({} bytes)", source.len());
        let dialect = Path::new(&path)
            .extension()
            .and_then(|ext| ext.to_str())
            .and_then(|ext| Dialect::from_extension(&ext.to_ascii_lowercase()))
            .unwrap_or_default();
        let mut options = css::FormatOptions::default();
        options.syntax.dialect = dialect;
        let output = css::format(&source, options).unwrap();
        assert!(css::format(&output, options).unwrap() == output);
        measure("parse", source.len(), || {
            parse(
                black_box(&source),
                ParseOptions { dialect },
                events(|event| {
                    black_box(event);
                }),
            );
        });
        measure("format", source.len(), || {
            black_box(css::format(black_box(&source), options).unwrap());
        });
    }
}
