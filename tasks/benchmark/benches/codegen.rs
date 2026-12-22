#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, criterion_group, criterion_main};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::Lang;
use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};

fn bench_codegen(c: &mut Criterion) {
    let bench_cases: [(&str, &str, &str, &[&str]); 3] = [
        (
            "typescript",
            include_str!("../files/typescript.js"),
            "typescript.js",
            &["default", "minify-sourcemap"],
        ),
        (
            "cal.com.tsx",
            include_str!("../files/cal.com.tsx"),
            "cal.com.tsx",
            &["default", "minify-sourcemap"],
        ),
        (
            "hono-types",
            include_str!("../files/hono-types.ts"),
            "hono-types.ts",
            &["default"],
        ),
    ];

    for (name, source, filename, configs) in bench_cases {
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

        for &config in configs {
            let options = match config {
                "default" => GeneratorOptions::default(),
                "minify-sourcemap" => GeneratorOptions {
                    minify: true,
                    source_map_path: Some(filename.into()),
                    ..GeneratorOptions::default()
                },
                _ => unreachable!(),
            };
            c.bench_function(&format!("{name}/codegen/{config}/{ARCH}"), |b| {
                b.iter(|| {
                    let generated = generate(black_box(&ast), black_box(options.clone()));
                    black_box(generated.map.as_ref().map(|map| map.encode_mappings()));
                    black_box(generated);
                });
            });
        }
    }
}

criterion_group!(benches, bench_codegen);
criterion_main!(benches);
