#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, criterion_group, criterion_main};
use swc_next_formatter::markdown::{self, FormatOptions, ProseWrap};
use swc_next_markdown_parser::{Event, Sink, events, parse};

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
    let default_options = FormatOptions::default();
    let parse_options = default_options.syntax.parse_options();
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
                parse(
                    black_box(source),
                    parse_options,
                    events(|event| {
                        black_box(event);
                    }),
                )
            })
        });
        if name == "prettier-options" {
            c.bench_function(&format!("{name}/markdown/parse/entities/{ARCH}"), |b| {
                b.iter(|| parse(black_box(source), parse_options, &mut EntityEvents))
            });
        }

        c.bench_function(&format!("{name}/markdown/format/{ARCH}"), |b| {
            b.iter_with_large_drop(|| {
                let ast = markdown::parse_document(black_box(source));
                markdown::format_ast(&ast, default_options).unwrap()
            })
        });
        if name == "nix-changelog" {
            c.bench_function(&format!("{name}/markdown/format/prose-wrap/{ARCH}"), |b| {
                b.iter_with_large_drop(|| {
                    let ast = markdown::parse_document(black_box(source));
                    markdown::format_ast(&ast, wrap_options).unwrap()
                })
            });
        }
    }
}

criterion_group!(benches, bench_documents);
criterion_main!(benches);
