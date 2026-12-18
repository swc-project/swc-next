//! Compile a single JavaScript or TypeScript file and write the program to stdout.

use std::{env, fs, path::PathBuf, process::ExitCode};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_codegen::{Options as PrintOptions, generate};
use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};
use swc_next_ecma_react_compiler::{default_plugin_options, diagnostics::Severity, transform};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let path = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("usage: react_compiler <path-to-js-or-ts-file>")?;
    let source =
        fs::read_to_string(&path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let lang = match path.extension().and_then(|ext| ext.to_str()) {
        Some("ts" | "mts" | "cts") => Lang::Ts,
        Some("tsx") => Lang::Tsx,
        _ => Lang::Jsx,
    };
    let arena = Allocator::new();
    let parsed = Parser::init(
        &arena,
        &source,
        Options {
            lang,
            source_type: SourceType::Unambiguous,
            ..Default::default()
        },
        NoTokenParserConfig,
    )
    .parse();
    if !parsed.diagnostics.is_empty() {
        let mut message = format!("failed to parse {}:", path.display());
        for diagnostic in parsed.diagnostics {
            message.push('\n');
            message.push_str(&diagnostic.message);
        }
        return Err(message);
    }
    let mut ast = parsed.ast;
    let mut options = default_plugin_options();
    options.filename = Some(path.display().to_string());
    let result = transform(&mut ast, options)?;
    for diagnostic in result.diagnostics {
        let severity = match diagnostic.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        eprintln!("{severity}: {}", diagnostic.message);
    }
    let output = generate(
        &ast,
        PrintOptions {
            comments: false,
            ..Default::default()
        },
    );
    print!("{}", output.code);
    Ok(())
}
