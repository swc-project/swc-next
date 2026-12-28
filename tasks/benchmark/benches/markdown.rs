#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, criterion_group, criterion_main};
use swc_next_formatter::markdown::{self, Dialect, FormatOptions, ParseOptions, ProseWrap, Syntax};
use swc_next_markdown_parser::{Event, Sink, parse, parse_with};

const BIOME_README: &str = include_str!("../fixtures/markdown/biome-readme.zh-CN.md");
const PRETTIER_OPTIONS: &str = include_str!("../fixtures/markdown/prettier-options.md");
const NIX_CHANGELOG: &str = include_str!("../fixtures/markdown/nix-changelog.md");

const DOCUMENTS: [(&str, &str); 3] = [
    ("biome-readme", BIOME_README),
    ("prettier-options", PRETTIER_OPTIONS),
    ("nix-changelog", NIX_CHANGELOG),
];

struct EntityEvents;

impl Sink for EntityEvents {
    const ENTITY_EVENTS: bool = true;

    fn event(&mut self, event: Event<'_>) {
        black_box(event);
    }
}

fn bench_documents(c: &mut Criterion) {
    let parse_options = ParseOptions {
        syntax: Syntax {
            dialect: Dialect::Extended,
        },
        ..ParseOptions::default()
    };
    let default_options = FormatOptions::default();
    let wrap_options = FormatOptions {
        syntax: markdown::SyntaxOptions {
            prose_wrap: ProseWrap::Always,
            ..default_options.syntax
        },
        ..default_options
    };
    for (name, source) in DOCUMENTS {
        c.bench_function(&format!("{name}/markdown/parse/{ARCH}"), |b| {
            b.iter(|| {
                parse(black_box(source), parse_options, |event| {
                    black_box(event);
                })
            })
        });
        if name == "prettier-options" {
            c.bench_function(&format!("{name}/markdown/parse/entities/{ARCH}"), |b| {
                b.iter(|| parse_with(black_box(source), parse_options, &mut EntityEvents))
            });
        }

        c.bench_function(&format!("{name}/markdown/format/{ARCH}"), |b| {
            b.iter_with_large_drop(|| {
                let ast = markdown::parse_document_with_options(black_box(source), parse_options);
                markdown::format_ast(&ast, default_options).unwrap()
            })
        });
        if name == "nix-changelog" {
            c.bench_function(&format!("{name}/markdown/format/prose-wrap/{ARCH}"), |b| {
                b.iter_with_large_drop(|| {
                    let ast =
                        markdown::parse_document_with_options(black_box(source), parse_options);
                    markdown::format_ast(&ast, wrap_options).unwrap()
                })
            });
        }
    }
}

criterion_group!(benches, bench_documents);
criterion_main!(benches);
