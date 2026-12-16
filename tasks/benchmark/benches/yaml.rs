#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use swc_next_yaml_parser::parse;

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

fn bench_parse(c: &mut Criterion) {
    let consume_event = |event| {
        black_box(event);
    };
    for &(name, source) in DOCUMENTS {
        let mut group = c.benchmark_group(format!("{name}/yaml/parse"));
        group.throughput(Throughput::Bytes(source.len() as u64));
        group.bench_function(ARCH, |b| b.iter(|| parse(black_box(source), consume_event)));
    }
}

criterion_group!(benches, bench_parse);
criterion_main!(benches);
