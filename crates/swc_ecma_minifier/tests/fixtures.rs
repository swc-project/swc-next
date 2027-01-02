use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::Value;
use swc_next::js::minifier::JsMinifierConfig;
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Diagnostic, Lang, Severity, SourceType};
use swc_next_ecma_codegen::{Comments, Options as GeneratorOptions, generate, generate_expression};
use swc_next_ecma_minifier::{Minifier, MinifierOptions};
use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options as ParseOptions, Parser};
use swc_next_ecma_semantic::{AnalyzeOptions, SyntaxChecks, analyze};

#[derive(Default)]
struct FixtureOptions {
    source_type: SourceType,
    lang: Lang,
    minify: MinifierOptions,
}

fn collect_inputs(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap())
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            collect_inputs(&path, out);
        } else if entry.file_name() == "input.js" {
            out.push(path);
        }
    }
}

fn load_options(directory: &Path) -> FixtureOptions {
    let path = directory.join("options.json");
    let json = match fs::read_to_string(&path) {
        Ok(json) => json,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return FixtureOptions::default(),
        Err(error) => panic!("read {}: {error}", path.display()),
    };
    let Value::Object(map) =
        serde_json::from_str(&json).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    else {
        panic!("{}: expected options object", path.display());
    };
    let mut options = FixtureOptions::default();
    for (key, value) in map {
        match key.as_str() {
            "source_type" => {
                options.source_type = match value.as_str() {
                    Some("module") => SourceType::Module,
                    Some("script") => SourceType::Script,
                    _ => panic!("{}: invalid source_type: {value}", path.display()),
                };
            }
            "lang" => {
                options.lang = match value.as_str() {
                    Some("js") => Lang::Js,
                    Some("jsx") => Lang::Jsx,
                    _ => panic!("{}: invalid lang: {value}", path.display()),
                };
            }
            "minify" => {
                let config: JsMinifierConfig = serde_json::from_value(value)
                    .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                options.minify = config
                    .try_into()
                    .unwrap_or_else(|errors| panic!("{}: {errors:?}", path.display()));
            }
            _ => panic!("{}: unknown fixture option `{key}`", path.display()),
        }
    }
    options
}

fn check_diagnostics(id: &Path, stage: &str, diagnostics: &[Diagnostic]) {
    if let Some(error) = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.severity == Severity::Error)
    {
        panic!(
            "{}: {stage}: {} at {}..{}",
            id.display(),
            error.message,
            error.span.start,
            error.span.end
        );
    }
}

fn minify_source(id: &Path, source: &str, options: &FixtureOptions) -> String {
    let allocator = Allocator::new();
    let parsed = Parser::init(
        &allocator,
        source,
        ParseOptions {
            source_type: options.source_type,
            lang: options.lang,
            preserve_parens: false,
            comments: CommentMode::None,
            bind_annotations: true,
            ..ParseOptions::default()
        },
        NoTokenParserConfig,
    )
    .parse();
    check_diagnostics(id, "parser", &parsed.diagnostics);

    let mut ast = parsed.ast;
    let analysis = analyze(
        &ast,
        AnalyzeOptions {
            check_syntax: SyntaxChecks::all(),
        },
    );
    check_diagnostics(id, "semantic", &analysis.diagnostics);
    drop(analysis);

    Minifier::minify(&mut ast, options.minify.clone());
    generate(
        &ast,
        GeneratorOptions {
            minify: true,
            comments: Comments::none(),
            ..GeneratorOptions::default()
        },
    )
    .code
}

fn normalize_newlines(source: &str) -> String {
    source
        .replace("\r\n", "\n")
        .trim_end_matches('\n')
        .to_owned()
}

#[test]
fn fixtures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut inputs = Vec::new();
    collect_inputs(&root, &mut inputs);
    assert!(
        !inputs.is_empty(),
        "no fixtures found in {}",
        root.display()
    );

    let update = std::env::var_os("UPDATE").is_some();
    for path in inputs {
        let input = fs::read_to_string(&path).unwrap();
        let directory = path.parent().unwrap();
        let options = load_options(directory);

        let actual = minify_source(&path, &input, &options);
        // Names are planned before compression removes references, so a second
        // pass can choose different names. Only compression must be stable.
        let repeat_options = FixtureOptions {
            source_type: options.source_type,
            lang: options.lang,
            minify: MinifierOptions {
                mangle: None,
                ..options.minify.clone()
            },
        };
        let repeated = minify_source(&path, &actual, &repeat_options);
        assert_eq!(
            repeated,
            actual,
            "{}: minification is not stable",
            path.display()
        );

        let output_path = directory.join("output.js");
        if update {
            fs::write(&output_path, format!("{actual}\n")).unwrap();
        } else {
            let expected = fs::read_to_string(&output_path)
                .unwrap_or_else(|error| panic!("read {}: {error}", output_path.display()));
            assert_eq!(
                normalize_newlines(&actual),
                normalize_newlines(&expected),
                "{}: output differs from output.js",
                path.display()
            );
        }
    }
}

/// Minifies a wrapper program and prints only the wrapped expression, as a
/// bundler does for each module factory.
fn minify_wrapped_expression(source: &str) -> String {
    let allocator = Allocator::new();
    let parse_options = ParseOptions {
        source_type: SourceType::Script,
        preserve_parens: false,
        bind_annotations: true,
        ..ParseOptions::default()
    };
    let parsed = Parser::init(&allocator, source, parse_options, NoTokenParserConfig).parse();
    assert!(parsed.diagnostics.is_empty());
    let mut ast = parsed.ast;
    Minifier::minify(&mut ast, MinifierOptions::default());

    let options = GeneratorOptions {
        minify: true,
        ..GeneratorOptions::default()
    };
    ast.with(|ast| {
        let statement = ast.root_program().body(ast).get_node(ast, 0).unwrap();
        let expression = statement
            .as_expression_statement(ast)
            .unwrap()
            .expression(ast);
        let right = expression.as_assignment_expression(ast).unwrap().right(ast);
        generate_expression(ast, right, options).code
    })
}

#[test]
fn wrapped_expression() {
    let code = minify_wrapped_expression("x = (function (e) { e.v(1) })");
    assert_eq!(code, "function(n){n.v(1)}");

    let code = minify_wrapped_expression("x = /*! a */ /*#__PURE__*/ f()");
    assert_eq!(code, "/*! a *//* #__PURE__ */f()");
}
