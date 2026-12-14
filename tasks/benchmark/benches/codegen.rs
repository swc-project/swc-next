#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, criterion_group, criterion_main};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::Lang;
use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};

fn bench_codegen(c: &mut Criterion) {
    let bench_cases = [
        (
            "jquery",
            include_str!("../files/jquery-1.9.1.js"),
            "jquery-1.9.1.js",
        ),
        (
            "typescript",
            include_str!("../files/typescript.js"),
            "typescript.js",
        ),
        (
            "cal.com.tsx",
            include_str!("../files/cal.com.tsx"),
            "cal.com.tsx",
        ),
        (
            "hono-types",
            include_str!("../files/hono-types.ts"),
            "hono-types.ts",
        ),
    ];

    for (name, source, filename) in bench_cases {
        // The generator only reads the AST, so parse once and share the AST
        // across iterations.
        let allocator = Allocator::new();
        let result = Parser::init(
            &allocator,
            source,
            Options {
                lang: Lang::from_path(filename),
                ..Options::default()
            },
            NoTokenParserConfig,
        )
        .parse();
        assert!(result.diagnostics.is_empty());
        let ast = result.ast;

        let configs = [
            ("default", GeneratorOptions::default()),
            (
                "minify",
                GeneratorOptions {
                    minify: true,
                    ..GeneratorOptions::default()
                },
            ),
            (
                "sourcemap",
                GeneratorOptions {
                    source_map_path: Some(filename.into()),
                    ..GeneratorOptions::default()
                },
            ),
        ];

        for (config, options) in configs {
            c.bench_function(&format!("{name}/codegen/{config}/{ARCH}"), |b| {
                b.iter(|| generate(black_box(&ast), black_box(options.clone())));
            });
        }
    }
}

criterion_group!(benches, bench_codegen);
criterion_main!(benches);
