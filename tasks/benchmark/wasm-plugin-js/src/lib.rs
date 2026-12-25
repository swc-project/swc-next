#![cfg(all(target_arch = "wasm32", target_os = "unknown"))]

use std::hint::black_box;

use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{AstCtx, Lang, Severity};
use swc_next_ecma_codegen::{Comments, Options as GeneratorOptions, generate};
use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};
use swc_next_plugin_backend_js::{JsInstance, encode_linked_module, js_runtime_now_ms};
use swc_next_plugin_runtime::{TrustedInstance, compose::Prepared, instantiation};

#[swc_next_bridge::bridge]
pub fn relink_plugin(plugin_wasm: &[u8]) -> Result<Vec<u8>> {
    let provider = Prepared::new()?;
    // SAFETY: The benchmark runner passes its locally built Rust fixture.
    let plugin = unsafe { provider.compile(plugin_wasm) }?;
    Ok(encode_linked_module(provider.relink(&[plugin])?))
}

#[swc_next_bridge::bridge]
/// # Safety
/// The runner supplies a fresh instance of the trusted benchmark fixture with its options import.
pub unsafe fn benchmark(
    base: JsInstance,
    load_ms: f64,
    fixtures_json: String,
    warmup: u32,
    samples: u32,
) -> Result<String> {
    ensure!(warmup > 0, "warmup must be positive");
    ensure!(samples > 0, "samples must be positive");
    let inputs: Vec<FixtureInput> = serde_json::from_str(&fixtures_json)?;
    ensure!(!inputs.is_empty(), "expected at least one fixture");
    let files = inputs
        .into_iter()
        .map(|input| Fixture {
            options: Options {
                lang: Lang::from_path(&input.name),
                ..Options::default()
            },
            name: input.name,
            source: input.source,
        })
        .collect::<Vec<_>>();

    let start = now_ns();
    let instance = instantiation(unsafe { TrustedInstance::new(base) })?;
    let load_ns = (load_ms * 1_000_000.0) as u128 + now_ns().saturating_sub(start);

    let wasm = benchmark_loop(&files, warmup as usize, samples as usize, |ast| {
        let mut handle = instance.import_ast(ast, "")?;
        instance.transform(0, &mut handle)?;
        instance.export_ast(ast, &handle)
    })?;
    Ok(serde_json::to_string(&json!({
        "wasm": wasm,
        "loadNs": load_ns,
    }))?)
}

#[derive(Deserialize)]
struct FixtureInput {
    name: String,
    source: String,
}

struct Fixture {
    name: String,
    source: String,
    options: Options,
}

fn now_ns() -> u128 {
    (js_runtime_now_ms() * 1_000_000.0) as u128
}

fn benchmark_loop(
    files: &[Fixture],
    warmup: usize,
    samples: usize,
    mut transform: impl FnMut(&mut AstCtx<'_>) -> Result<()>,
) -> Result<serde_json::Value> {
    let mut hash = Sha256::new();
    let mut run = |mut hash: Option<&mut Sha256>| -> Result<_> {
        let mut parse_ns = 0;
        let mut plugin_ns = 0;
        let mut print_ns = 0;
        let start = now_ns();
        for file in files {
            let allocator = Allocator::new();
            let parse_start = now_ns();
            let parsed =
                Parser::init(&allocator, &file.source, file.options, NoTokenParserConfig).parse();
            if hash.is_some() {
                ensure!(
                    parsed
                        .diagnostics
                        .iter()
                        .all(|diagnostic| diagnostic.severity != Severity::Error),
                    "parser diagnostics for {}: {:?}",
                    file.name,
                    parsed.diagnostics
                );
            }
            let mut ast = parsed.ast;
            let plugin_start = now_ns();
            transform(&mut ast)?;
            let print_start = now_ns();
            // Match the standalone JS generators, which print the program
            // without the parser's attached comments.
            // SAFETY: Clearing comments leaves AST handles valid.
            unsafe { ast.ast_mut() }.clear_attached_comments();
            let code = generate(
                &ast,
                GeneratorOptions {
                    comments: Comments::none(),
                    ..GeneratorOptions::default()
                },
            )
            .code;
            let end = now_ns();
            parse_ns += plugin_start.saturating_sub(parse_start);
            plugin_ns += print_start.saturating_sub(plugin_start);
            print_ns += end.saturating_sub(print_start);
            black_box(code.len());
            if let Some(hash) = hash.as_deref_mut() {
                hash.update(file.name.as_bytes());
                hash.update(b"\0");
                hash.update(code.as_bytes());
                hash.update(b"\0");
            }
        }
        let elapsed_ns = now_ns().saturating_sub(start);
        Ok(
            json!({ "parseNs": parse_ns, "pluginNs": plugin_ns, "printNs": print_ns, "elapsedNs": elapsed_ns }),
        )
    };

    let cold = run(None)?;
    run(Some(&mut hash))?;
    for _ in 0..warmup {
        run(None)?;
    }
    let samples = (0..samples)
        .map(|_| run(None))
        .collect::<Result<Vec<_>>>()?;
    Ok(
        json!({ "coldPluginNs": cold["pluginNs"], "rawOutputHash": hex(&hash.finalize()), "samples": samples }),
    )
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}
