#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod cases;

use gungraun::prelude::*;
use gungraun::{Callgrind, EventKind};
use std::hint::black_box;

// Callgrind toggles collection at each benchmark symbol. Keep parser callbacks
// and formatter calls out of those functions so they cannot toggle it again.
#[inline(never)]
fn run(work: fn(&str), source: &str) {
    work(black_box(source));
}

macro_rules! measure {
    ($($name:ident => $case:ident),*) => {
        $(
            #[library_benchmark]
            #[benches::size(iter = cases::$case.inputs())]
            fn $name(source: String) -> String {
                run(cases::$case.run, &source);
                // Drop the generated input outside the measured call.
                source
            }
        )*
        library_benchmark_group!(name = growth, benchmarks = [$($name),*]);
    }
}
cases::workloads!(measure);

main!(
    config =
        LibraryBenchmarkConfig::default().tool(
            Callgrind::with_args(["--branch-sim=no", "--cache-sim=no",]).format([EventKind::Ir]),
        ),
    library_benchmark_groups = [growth]
);
