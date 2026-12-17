#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use swc_next_graphql_parser::parse;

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

fn bench_parse(c: &mut Criterion) {
    let consume_event = |event| {
        black_box(event);
    };
    for &(name, source) in DOCUMENTS {
        let mut group = c.benchmark_group(format!("{name}/graphql/parse"));
        group.throughput(Throughput::Bytes(source.len() as u64));
        group.bench_function(ARCH, |b| b.iter(|| parse(black_box(source), consume_event)));
    }
}

criterion_group!(benches, bench_parse);
criterion_main!(benches);
