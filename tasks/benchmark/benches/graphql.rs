#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, criterion_group, criterion_main};
use swc_next_formatter::graphql;
use swc_next_graphql_parser::{events, parse};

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
    let consume_event = |event| {
        black_box(event);
    };
    for &(name, source) in DOCUMENTS {
        c.bench_function(&format!("{name}/graphql/parse/{ARCH}"), |b| {
            b.iter(|| parse(black_box(source), events(consume_event)))
        });
        c.bench_function(&format!("{name}/graphql/format/{ARCH}"), |b| {
            b.iter_with_large_drop(|| graphql::format(black_box(source), format_options).unwrap())
        });
    }
}

criterion_group!(benches, bench_documents);
criterion_main!(benches);
