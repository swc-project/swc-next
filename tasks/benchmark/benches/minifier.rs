#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{AstCtx, Lang, SourceType};
use swc_next_ecma_minifier::{Minifier, MinifierOptions};
use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options, Parser};
use swc_next_ecma_semantic::{AnalyzeOptions, SyntaxChecks, analyze};

self_cell::self_cell!(
    struct MinifierInput {
        owner: Allocator,
        #[not_covariant]
        dependent: AstCtx,
    }
);

fn parse<'a>(allocator: &'a Allocator, source: &'a str) -> AstCtx<'a> {
    let result = Parser::init(
        allocator,
        source,
        Options {
            source_type: SourceType::Script,
            lang: Lang::Js,
            preserve_parens: false,
            comments: CommentMode::None,
            ..Options::default()
        },
        NoTokenParserConfig,
    )
    .parse();
    assert!(result.diagnostics.is_empty());
    result.ast
}

fn bench_minifier(c: &mut Criterion) {
    let bench_cases = [
        ("underscore", include_str!("../files/underscore-1.5.2.js")),
        ("angular", include_str!("../files/angular-1.2.5.js")),
        ("typescript", include_str!("../files/typescript.js")),
        (
            "semantic",
            include_str!(
                "../../../crates/swc_ecma_minifier/tests/fixtures/semantic/combined/input.js"
            ),
        ),
    ];

    for (name, source) in bench_cases {
        let allocator = Allocator::new();
        let ast = parse(&allocator, source);
        let analysis = analyze(
            &ast,
            AnalyzeOptions {
                check_syntax: SyntaxChecks::all(),
            },
        );
        assert!(analysis.diagnostics.is_empty());

        c.bench_function(&format!("{name}/minifier/minify/{ARCH}"), |b| {
            b.iter_batched_ref(
                || MinifierInput::new(Allocator::new(), |allocator| parse(allocator, source)),
                |input| {
                    input.with_dependent_mut(|_, ast| {
                        Minifier::minify(ast, black_box(MinifierOptions::default()));
                        black_box(ast);
                    });
                },
                BatchSize::PerIteration,
            );
        });
    }
}

criterion_group!(benches, bench_minifier);
criterion_main!(benches);
