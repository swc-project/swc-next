use std::{
    collections::BTreeMap,
    env, fs,
    hint::black_box,
    path::{Path, PathBuf},
    time::Instant,
};

use anyhow::{Context, Result, bail, ensure};
use benchmark_wasm_plugin::{remove_react_properties, rename};
use serde_json::json;
use sha2::{Digest, Sha256};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{AstCtx, Lang, Severity};
use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};
use swc_next_plugin_backend_wasmtime::{WasmPluginRuntime, WasmtimeRuntime};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let wasm = fs::read(args.next().context("expected a plugin Wasm path")?)?;
    let transform: Option<for<'a> fn(&'a Allocator, &mut AstCtx<'a>)> =
        match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
            None | Some("ident-rename") => Some(rename),
            Some("react-remove-properties") => Some(remove_react_properties),
            Some("react-compiler") => None,
            Some(other) => bail!("unknown plugin benchmark: {other}"),
        };
    let cache_dir = env::var_os("WASM_PLUGIN_CACHE_DIR").map(PathBuf::from);
    let files = load_fixtures()?;
    let warmup = iterations("JS_PLUGIN_WARMUP", 3)?;
    let samples = iterations("JS_PLUGIN_SAMPLES", 20)?;
    let runtime = match cache_dir {
        Some(dir) => {
            // SAFETY: The cache directory is explicitly selected by the benchmark user.
            unsafe { WasmtimeRuntime::with_cache(&dir)? }
        }
        None => WasmtimeRuntime::new()?,
    };
    let runtime = WasmPluginRuntime::new(runtime)?;
    let start = Instant::now();
    // SAFETY: The comparison runner passes its locally built Rust fixture.
    let plugin = unsafe { runtime.compile(&wasm) }?;
    let compile_ns = start.elapsed().as_nanos();
    let start = Instant::now();
    let (instance, plugins) =
        runtime.instantiation(std::slice::from_ref(&plugin), vec![String::new()])?;
    let instantiate_ns = start.elapsed().as_nanos();

    let wasm = benchmark(&files, warmup, samples, |ast| {
        let handle = instance.import_ast(ast, "")?;
        instance.transform(&plugins[0], &handle)?;
        instance.export_ast(ast, &handle)
    })?;
    let native = transform
        .map(|transform| {
            benchmark(&files, warmup, samples, |ast| {
                let allocator = ast.with(|ast| ast.allocator());
                transform(allocator, ast);
                Ok(())
            })
        })
        .transpose()?;
    if let Some(native) = &native {
        ensure!(
            wasm["rawOutputHash"] == native["rawOutputHash"],
            "Wasm and native output differ"
        );
    }
    println!(
        "{}",
        json!({ "wasm": wasm, "native": native, "compileNs": compile_ns, "instantiateNs": instantiate_ns })
    );
    Ok(())
}

struct Fixture {
    name: String,
    source: String,
    options: Options,
}

fn load_fixtures() -> Result<Vec<Fixture>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut paths = BTreeMap::new();
    for directory in ["../files", "../js-plugin/fixtures"] {
        for entry in fs::read_dir(root.join(directory))? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_file()
                && matches!(
                    path.extension().and_then(|ext| ext.to_str()),
                    Some("js" | "jsx" | "ts" | "tsx")
                )
            {
                paths.insert(entry.file_name().into_string().unwrap(), path);
            }
        }
    }
    if let Ok(selected) = env::var("JS_PLUGIN_FILES") {
        let selected: Vec<_> = selected
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .collect();
        for name in &selected {
            ensure!(
                paths.contains_key(*name),
                "unknown benchmark fixture: {name}"
            );
        }
        paths.retain(|name, _| selected.contains(&name.as_str()));
    }
    ensure!(!paths.is_empty(), "select at least one benchmark fixture");
    paths
        .into_iter()
        .map(|(name, path)| {
            let options = Options {
                lang: Lang::from_path(&name),
                ..Options::default()
            };
            Ok(Fixture {
                name,
                source: fs::read_to_string(path)?,
                options,
            })
        })
        .collect()
}

fn iterations(name: &str, default: usize) -> Result<usize> {
    let count = env::var(name).map_or(Ok(default), |value| value.parse())?;
    ensure!(count > 0, "{name} must be a positive integer");
    Ok(count)
}

fn benchmark(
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
        let start = Instant::now();
        for file in files {
            let allocator = Allocator::new();
            let parse_start = Instant::now();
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
            let plugin_start = Instant::now();
            transform(&mut ast)?;
            let print_start = Instant::now();
            // Match the standalone JS generators, which print the program
            // without the parser's attached comments.
            // SAFETY: Clearing comments leaves AST handles valid.
            unsafe { ast.ast_mut() }.clear_attached_comments();
            let code = generate(
                &ast,
                GeneratorOptions {
                    comments: false,
                    ..GeneratorOptions::default()
                },
            )
            .code;
            let end = Instant::now();
            parse_ns += (plugin_start - parse_start).as_nanos();
            plugin_ns += (print_start - plugin_start).as_nanos();
            print_ns += (end - print_start).as_nanos();
            black_box(code.len());
            if let Some(hash) = hash.as_deref_mut() {
                hash.update(file.name.as_bytes());
                hash.update(b"\0");
                hash.update(code.as_bytes());
                hash.update(b"\0");
            }
        }
        let elapsed_ns = start.elapsed().as_nanos();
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
