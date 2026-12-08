//! Minification of ASTs that a transform lowered, without printing and
//! parsing them again. The transform gives new nodes spans that do not nest
//! as parsed code would.

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
use swc_next_ecma_minifier::{Minifier, MinifierOptions};
use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParseOptions, Parser};
use swc_next_ecma_semantic::{AnalyzeOptions, SyntaxChecks, analyze};
use swc_next_ecma_transformer::{Transformer, TransformerOptions, normalize::Normalizer};

/// Parses `source` as TypeScript, lowers it, and minifies the lowered AST.
fn minify_lowered(source: &str, options: MinifierOptions) -> String {
    let allocator = Allocator::new();
    let parse_options = ParseOptions {
        source_type: SourceType::Module,
        lang: Lang::Ts,
        ..ParseOptions::default()
    };
    let parsed = Parser::init(&allocator, source, parse_options, NoTokenParserConfig).parse();
    assert!(parsed.diagnostics.is_empty());
    let mut ast = parsed.ast;
    Normalizer::normalize_runtime(&mut ast);
    let analyze_options = AnalyzeOptions {
        check_syntax: SyntaxChecks::all(),
    };
    let analyzed = analyze(&mut ast, analyze_options);
    assert!(analyzed.diagnostics.is_empty());
    let transformer_options = TransformerOptions {
        typescript: Some(Default::default()),
        ..TransformerOptions::default()
    };
    let transformed = Transformer::transform(analyzed.semantic, transformer_options);
    assert!(transformed.diagnostics.is_empty());
    drop(transformed);
    Minifier::minify(&mut ast, options);
    let generator_options = GeneratorOptions {
        minify: true,
        ..GeneratorOptions::default()
    };
    generate(&ast, generator_options).code
}

#[test]
fn lowered_namespaces() {
    let without_mangle = MinifierOptions {
        mangle: None,
        ..MinifierOptions::default()
    };
    // The reference in `N.f = f` has a span inside the function, which still
    // has a use outside it.
    let source = "namespace N { export function f(a: string) { if (!a.startsWith(\"x\")) throw new Error(\"blocked\"); return g(a) } }";

    let output = minify_lowered(source, without_mangle.clone());
    assert!(output.contains("\"blocked\""), "{output}");

    let output = minify_lowered(source, MinifierOptions::default());
    assert!(output.contains("\"blocked\""), "{output}");

    let output = minify_lowered(
        "namespace N { export function f() { return 1 } }",
        without_mangle,
    );
    assert!(output.contains("return 1"), "{output}");
}
