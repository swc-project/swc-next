use std::{collections::BTreeSet, time::Instant};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Diagnostic, Lang, Severity, SourceType};
use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
use swc_next_ecma_minifier::{Minifier, MinifierOptions};
use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options, Parser};
use swc_next_ecma_semantic::{AnalyzeOptions, analyze};

use crate::Outcome;

fn options(comments: CommentMode) -> Options {
    Options {
        source_type: SourceType::Script,
        lang: Lang::Js,
        preserve_parens: false,
        comments,
        ..Options::default()
    }
}

pub fn minify(source: &str) -> Outcome {
    minify_with(source, MinifierOptions::default())
}

/// Whether minifying `code` again without mangling changes it. Names are
/// chosen before compression removes references, so only compression must
/// be stable.
pub fn is_stable(code: &str) -> bool {
    let options = MinifierOptions {
        mangle: None,
        ..MinifierOptions::default()
    };
    matches!(minify_with(code, options).result, Ok(repeated) if repeated == code)
}

fn minify_with(source: &str, minifier_options: MinifierOptions) -> Outcome {
    let allocator = Allocator::new();
    let result = Parser::init(
        &allocator,
        source,
        options(CommentMode::Flat),
        NoTokenParserConfig,
    )
    .parse();
    if let Err(error) = check_diagnostics(&result.diagnostics) {
        return Outcome {
            time: 0.0,
            result: Err(format!("input: {error}")),
        };
    }
    let mut ast = result.ast;
    let start = Instant::now();
    Minifier::minify(&mut ast, minifier_options);
    let time = start.elapsed().as_secs_f64();
    let code = generate(
        &ast,
        GeneratorOptions {
            minify: true,
            comments: false,
            ..GeneratorOptions::default()
        },
    )
    .code;
    Outcome {
        time,
        result: Ok(code),
    }
}

/// Returns the names of the references in `code` that no declaration
/// resolves, which are global names.
pub fn globals(code: &str) -> Result<BTreeSet<String>, String> {
    let allocator = Allocator::new();
    let result = Parser::init(
        &allocator,
        code,
        options(CommentMode::None),
        NoTokenParserConfig,
    )
    .parse();
    check_diagnostics(&result.diagnostics)?;
    let analysis = analyze(&result.ast, AnalyzeOptions::default());
    // SAFETY: The names are read from the AST that the analysis borrows.
    let ast = unsafe { analysis.semantic.ctx().ast() };
    Ok(analysis
        .semantic
        .semantic()
        .iter_references()
        .filter(|entry| entry.reference.symbol.is_none())
        .map(|entry| ast.get_utf8(entry.reference.name).to_owned())
        .collect())
}

fn check_diagnostics(diagnostics: &[Diagnostic]) -> Result<(), String> {
    match diagnostics
        .iter()
        .find(|diagnostic| diagnostic.severity == Severity::Error)
    {
        Some(error) => Err(format!(
            "{} at {}..{}",
            error.message, error.span.start, error.span.end
        )),
        None => Ok(()),
    }
}
