#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use gungraun::{Callgrind, EventKind, library_benchmark_group as group, main as suite, prelude::*};

macro_rules! workload {
    ($item:item) => {
        $item
    };
}

// Callgrind splits the profile at the benchmark_parse_boundary symbol.
macro_rules! allocation_boundary {
    () => {};
}

include!("../src/workloads.rs");
