#![cfg(all(not(target_family = "wasm"), target_endian = "little"))]

use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_codegen::{Comments, Options as PrintOptions, generate};
use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParserOptions, Parser};
use swc_next_plugin_backend_wasmtime::{WasmPlugin, WasmPluginRuntime, WasmtimeRuntime};

struct Fixture {
    runtime: WasmPluginRuntime,
    plugin: WasmPlugin,
}

fn plugin_fixture() -> Option<&'static Fixture> {
    static FIXTURE: OnceLock<Option<Fixture>> = OnceLock::new();
    FIXTURE
        .get_or_init(|| {
            let wasm = if let Some(path) = env::var_os("REACT_COMPILER_WASM") {
                fs::read(&path).unwrap_or_else(|e| {
                    panic!("failed to read REACT_COMPILER_WASM ({path:?}): {e}")
                })
            } else {
                let default = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
                    "../../../target/wasm32-unknown-unknown/wasm-release/swc_next_ecma_react_compiler.wasm",
                );
                if !default.is_file() {
                    return None;
                }
                fs::read(&default)
                    .unwrap_or_else(|e| panic!("failed to read {}: {e}", default.display()))
            };
            let runtime = WasmPluginRuntime::new(WasmtimeRuntime::new().unwrap()).unwrap();
            // SAFETY: the test runs the trusted guest built from the same checkout.
            let plugin = unsafe { runtime.compile(&wasm) }.unwrap();
            Some(Fixture { runtime, plugin })
        })
        .as_ref()
}

fn run_snapshots(subdir: &str, comments: bool) {
    let Some(fixture) = plugin_fixture() else {
        return;
    };
    let (instance, plugins) = fixture
        .runtime
        .instantiation(std::slice::from_ref(&fixture.plugin), vec![String::new()])
        .unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(subdir);
    insta::glob!(&root, "**/*.{js,jsx,ts,tsx}", |path| {
        let source = fs::read_to_string(path).unwrap();
        let parser = ParserOptions {
            lang: Lang::from_path(path.to_str().unwrap()),
            source_type: SourceType::Unambiguous,
            ..Default::default()
        };
        let arena = Allocator::new();
        let mut ast = Parser::init(&arena, &source, parser, NoTokenParserConfig)
            .parse()
            .ast;
        let handle = instance
            .import_ast(&ast, path.to_str().unwrap_or(""))
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        instance
            .transform(&plugins[0], &handle)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        instance
            .export_ast(&mut ast, &handle)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let code = generate(
            &ast,
            PrintOptions {
                comments: if comments {
                    Comments::all()
                } else {
                    Comments::none()
                },
                ..Default::default()
            },
        )
        .code;

        let directory = path.parent().unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        let mut settings = insta::Settings::clone_current();
        settings.set_snapshot_path(directory);
        settings.set_prepend_module_to_snapshot(false);
        settings.set_omit_expression(true);
        settings.remove_snapshot_suffix();
        settings.remove_input_file();
        settings.bind(|| {
            insta::assert_snapshot!(name, code);
        });
    });
}

#[test]
fn swc() {
    run_snapshots("swc", false);
}

#[test]
fn fixtures() {
    run_snapshots("fixtures", true);
}
