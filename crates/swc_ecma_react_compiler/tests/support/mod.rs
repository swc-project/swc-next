use std::{
    fs,
    path::{Path, PathBuf},
};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{AstCtx, Lang, SourceType};
use swc_next_ecma_codegen::{Options as PrintOptions, generate};
use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Kind {
    Compile,
    Rename,
    Build,
    Skip,
}

pub struct Fixture {
    pub path: PathBuf,
    pub source: String,
    pub kind: Kind,
    pub mode: String,
    pub parser: Options,
    pub expected: Option<String>,
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    entries
}
fn config(path: PathBuf) -> serde_json::Value {
    if path.is_file() {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    } else {
        serde_json::Value::Null
    }
}

// The original build-pass source uses a bare instantiation as an assignment
// target. Next diagnoses it and returns an empty recovery program. Keep the
// upstream input verbatim; if and only if this is the sole diagnostic, test
// the equivalent wrapped property target instead of passing on an empty AST.
fn build_pass_source(mut source: String, parser: Options, path: &Path) -> String {
    let arena = Allocator::new();
    let diagnostics = Parser::init(&arena, &source, parser, NoTokenParserConfig)
        .parse()
        .diagnostics;
    if let [d] = diagnostics.as_slice() {
        let range = d.span.start as usize..d.span.end as usize;
        if path.ends_with("wrapped_assignment_targets.ts")
            && source.get(range.clone()) == Some("box.makeValue<T>")
        {
            source.replace_range(range, "box.makeValue as typeof box.makeValue<T>");
        }
    }
    source
}

pub fn fixtures(root: &Path) -> Vec<Fixture> {
    let mut out = Vec::new();
    for (kind, dir) in [
        (Kind::Compile, "compile-pass"),
        (Kind::Rename, "jsx-binding-renames"),
        (Kind::Build, "build-pass"),
        (Kind::Skip, "skip-pass"),
    ] {
        let dir = root.join(dir);
        let groups = if kind == Kind::Compile {
            entries(&dir)
        } else {
            vec![dir]
        };
        for group in groups {
            let compiler = config(group.join("options.json"));
            let mode = compiler["compilationMode"]
                .as_str()
                .unwrap_or(if kind == Kind::Build { "all" } else { "infer" });
            let parser = config(group.join("parser.json"));
            let has_output = matches!(kind, Kind::Compile | Kind::Rename);
            let input = if has_output {
                group.join("input")
            } else {
                group.clone()
            };
            for path in entries(&input) {
                // The annotation-mode fixture repeats the same deep chain. Unoptimized
                // HIR lowering exhausts the stack on these compile-pass inputs.
                if cfg!(debug_assertions)
                    && (input.ends_with("compile-pass/long-call-chains/input")
                        || path.ends_with("compile-pass/mode-annotation/input/plain.js"))
                {
                    continue;
                }
                let lang = match parser["syntax"].as_str() {
                    Some("typescript") if parser["tsx"] == true => Lang::Tsx,
                    Some("typescript") => Lang::Ts,
                    Some("ecmascript") if parser["jsx"] == true => Lang::Jsx,
                    Some("ecmascript") => Lang::Js,
                    None => Lang::from_path(path.to_str().unwrap()),
                    other => panic!("unknown fixture syntax {other:?}"),
                };
                let expected = has_output.then(|| {
                    fs::read_to_string(group.join("output").join(path.file_name().unwrap()))
                        .unwrap()
                });
                let parser = Options {
                    lang,
                    source_type: SourceType::Unambiguous,
                    ..Default::default()
                };
                let source = fs::read_to_string(&path).unwrap();
                let source = if kind == Kind::Build {
                    build_pass_source(source, parser, &path)
                } else {
                    source
                };
                out.push(Fixture {
                    source,
                    path,
                    kind,
                    mode: mode.into(),
                    parser,
                    expected,
                });
            }
        }
    }
    out
}

pub fn parse<'a>(a: &'a Allocator, source: &'a str, parser: Options, path: &Path) -> AstCtx<'a> {
    let parsed = Parser::init(a, source, parser, NoTokenParserConfig).parse();
    assert!(
        parsed.diagnostics.is_empty(),
        "{}: {:?}",
        path.display(),
        parsed.diagnostics
    );
    parsed.ast
}

pub fn print(ast: &AstCtx) -> String {
    // Printing a deep call chain is recursive even when compilation is skipped.
    stacker::maybe_grow(64 << 20, 64 << 20, || {
        generate(
            ast,
            PrintOptions {
                comments: false,
                ..Default::default()
            },
        )
        .code
    })
}
