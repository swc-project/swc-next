#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use swc_next_formatter::graphql;

const DOCUMENTS: &[(&str, &str)] = &[
    (
        "base-introspection",
        include_str!("../fixtures/graphql/base-introspection.graphql"),
    ),
    (
        "supergraph",
        include_str!("../fixtures/graphql/supergraph.graphql"),
    ),
    (
        "vscode-pull-requests",
        include_str!("../fixtures/graphql/vscode-pull-requests.graphql"),
    ),
];

fn bench_documents(c: &mut Criterion) {
    let format_options = graphql::FormatOptions::default();
    for &(name, source) in DOCUMENTS {
        let bytes = source.len() as u64;
        let mut formatter = c.benchmark_group(format!("{name}/graphql/format"));
        formatter.throughput(Throughput::Bytes(bytes));
        formatter.bench_function(ARCH, |b| {
            b.iter_with_large_drop(|| graphql::format(black_box(source), format_options).unwrap())
        });
        formatter.finish();
    }
}

criterion_group!(benches, bench_documents);
criterion_main!(benches);
