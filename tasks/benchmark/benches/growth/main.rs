#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod cases;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use std::{env::consts::ARCH, hint::black_box};

macro_rules! measure {
    ($($name:ident => $case:ident),*) => {
        fn growth(c: &mut Criterion) {
            $(bench(c, stringify!($name), cases::$case);)*
        }
    };
}
cases::workloads!(measure);

fn bench(c: &mut Criterion, name: &str, case: cases::Case) {
    let mut group = c.benchmark_group(name);
    for (index, source) in case.inputs().enumerate() {
        let bytes = source.len();
        group.throughput(Throughput::Bytes(bytes as u64));
        group.bench_function(format!("size_{index}/{bytes}/{ARCH}"), |b| {
            b.iter(|| (case.run)(black_box(&source)))
        });
    }
    group.finish();
}

criterion_group!(benches, growth);
criterion_main!(benches);
