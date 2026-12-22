#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, criterion_group, criterion_main};
use swc_next_formatter::json;

const JSON: &[(&str, &str)] = &[
    (
        "swc-next-package",
        include_str!("../fixtures/json/swc-next-package.json"),
    ),
    (
        "vscode-emmet",
        include_str!("../fixtures/json/vscode-emmet.json"),
    ),
    (
        "typescript-diagnostics",
        include_str!("../fixtures/json/typescript-diagnostics.json"),
    ),
];
const JSONC: &[(&str, &str)] = &[
    (
        "biome-tsconfig",
        include_str!("../fixtures/json/biome-tsconfig.jsonc"),
    ),
    (
        "vscode-launch",
        include_str!("../fixtures/json/vscode-launch.jsonc"),
    ),
    (
        "chromium-flag-metadata",
        include_str!("../fixtures/json/chromium-flag-metadata.jsonc"),
    ),
];

fn bench_documents(c: &mut Criterion) {
    let format_options = json::FormatOptions::default();

    for (language, kind, documents) in [
        ("json", json::SourceKind::Json, JSON),
        ("jsonc", json::SourceKind::Jsonc, JSONC),
    ] {
        for &(name, source) in documents {
            c.bench_function(&format!("{name}/{language}/format/{ARCH}"), |b| {
                b.iter_with_large_drop(|| {
                    json::format(black_box(source), kind, format_options).unwrap()
                })
            });
        }
    }
}

criterion_group!(benches, bench_documents);
criterion_main!(benches);
