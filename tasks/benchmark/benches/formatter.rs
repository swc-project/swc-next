#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, criterion_group, criterion_main};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::Lang;
use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options, Parser};
use swc_next_formatter::js;

fn bench_js(c: &mut Criterion) {
    let bench_cases = [
        ("three", include_str!("../files/three-0.138.3.js"), Lang::Js),
        (
            "effect-schema-ast.ts",
            include_str!("../files/effect-schema-ast.ts"),
            Lang::Ts,
        ),
        (
            "hono-types.ts",
            include_str!("../files/hono-types.ts"),
            Lang::Ts,
        ),
        (
            "cal.com.tsx",
            include_str!("../files/cal.com.tsx"),
            Lang::Tsx,
        ),
    ];

    for (name, source, lang) in bench_cases {
        // `format_ast` reads the AST and does not change it, so parse once
        // outside the measurement and format the same AST in each iteration.
        let allocator = Allocator::new();
        let parsed = Parser::init(
            &allocator,
            source,
            Options {
                lang,
                comments: CommentMode::Flat,
                preserve_parens: true,
                ..Options::default()
            },
            NoTokenParserConfig,
        )
        .parse();
        assert!(parsed.diagnostics.is_empty());
        let ast = parsed.ast;

        c.bench_function(&format!("{name}/formatter/js/{ARCH}"), |b| {
            b.iter(|| js::format_ast(black_box(&ast), js::FormatOptions::prettier()).unwrap());
        });
    }
}

criterion_group!(benches, bench_js);
criterion_main!(benches);
