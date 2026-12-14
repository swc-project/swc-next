#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, criterion_group, criterion_main};
use swc_next_json_parser::{ParseOptions, parse};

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
    let consume_event = |event| {
        black_box(event);
    };

    for (language, options, documents) in [
        ("json", ParseOptions::JSON, JSON),
        ("jsonc", ParseOptions::JSONC, JSONC),
    ] {
        for &(name, source) in documents {
            c.bench_function(&format!("{name}/{language}/parse/{ARCH}"), |b| {
                b.iter(|| parse(black_box(source), options, consume_event).unwrap())
            });
        }
    }
}

criterion_group!(benches, bench_documents);
criterion_main!(benches);
