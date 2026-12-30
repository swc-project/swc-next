#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, criterion_group, criterion_main};
use swc_next_formatter::toml;
use swc_next_toml_parser::{ParseOptions, events, parse};

const DOCUMENTS: &[(&str, &str)] = &[
    (
        "ruff-cargo",
        include_str!("../fixtures/toml/ruff-cargo.toml"),
    ),
    (
        "ruff-pyproject",
        include_str!("../fixtures/toml/ruff-pyproject.toml"),
    ),
    (
        "swc-next-cliff",
        include_str!("../fixtures/toml/swc-next-cliff.toml"),
    ),
];

fn bench_documents(c: &mut Criterion) {
    let parse_options = ParseOptions::default();
    let format_options = toml::FormatOptions::default();
    let consume_event = |event| {
        black_box(event);
    };

    for &(name, source) in DOCUMENTS {
        c.bench_function(&format!("{name}/toml/parse/{ARCH}"), |b| {
            b.iter(|| parse(black_box(source), parse_options, events(consume_event)))
        });
        c.bench_function(&format!("{name}/toml/format/{ARCH}"), |b| {
            b.iter_with_large_drop(|| toml::format(black_box(source), format_options).unwrap())
        });
    }
}

criterion_group!(benches, bench_documents);
criterion_main!(benches);
