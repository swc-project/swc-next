#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use swc_next_formatter::yaml;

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

    for &(name, source) in DOCUMENTS {
        let bytes = source.len() as u64;
        let mut formatter = c.benchmark_group(format!("{name}/yaml/format"));
        formatter.throughput(Throughput::Bytes(bytes));
        formatter.bench_function(ARCH, |b| {
            b.iter_with_large_drop(|| yaml::format(black_box(source), format_options).unwrap())
        });
        formatter.finish();
    }
}

criterion_group!(benches, bench_documents);
criterion_main!(benches);
