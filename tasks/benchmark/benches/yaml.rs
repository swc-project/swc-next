#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, criterion_group, criterion_main};
use swc_next_formatter::yaml;
use swc_next_yaml_parser::{events, parse};

const DOCUMENTS: &[(&str, &str)] = &[
    (
        "biome-pull-request-js",
        include_str!("../fixtures/yaml/biome-pull-request-js.yml"),
    ),
    (
        "csi-hostpath-plugin",
        include_str!("../fixtures/yaml/csi-hostpath-plugin.yaml"),
    ),
    ("vscode-pr", include_str!("../fixtures/yaml/vscode-pr.yml")),
];

fn bench_documents(c: &mut Criterion) {
    let format_options = yaml::FormatOptions::default();
    let consume_event = |event| {
        black_box(event);
    };

    for &(name, source) in DOCUMENTS {
        c.bench_function(&format!("{name}/yaml/parse/{ARCH}"), |b| {
            b.iter(|| parse(black_box(source), events(consume_event)))
        });
        c.bench_function(&format!("{name}/yaml/format/{ARCH}"), |b| {
            b.iter_with_large_drop(|| yaml::format(black_box(source), format_options).unwrap())
        });
    }
}

criterion_group!(benches, bench_documents);
criterion_main!(benches);
