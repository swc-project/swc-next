#![cfg(all(not(target_family = "wasm"), target_endian = "little"))]

#[path = "../../../crates/swc_ecma_react_compiler/tests/support/mod.rs"]
mod support;

use anyhow::{Context, Result, ensure};
use std::{env, fs, path::Path, process::Command};
use support::{Kind, fixtures, parse, print};
use swc_next::js::wasm_plugin::{WasmPlugin, WasmPluginRuntime};
use swc_next_allocator::Allocator;
use swc_next_ecma_react_compiler::{default_plugin_options, transform};

#[test]
#[ignore = "requires a separately compiled stable-API guest; run by the Wasm plugin CI job"]
fn guest() -> Result<()> {
    let path = env::var_os("REACT_COMPILER_WASM")
        .context("set REACT_COMPILER_WASM to the locally built guest")?;
    let cache = tempfile::tempdir()?;
    let runtime = WasmPluginRuntime::with_stack_size(Some(cache.path()), 2 << 20)?;
    // SAFETY: the test runs the trusted guest built from the same checkout.
    let module = unsafe { runtime.compile(&fs::read(path)?) }?;
    let mut worker = module.instantiate()?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/swc_ecma_react_compiler/tests/fixture");
    for f in fixtures(&root) {
        // Guest ABI takes no options. Even when the native fixture exercises a
        // non-default mode, compare the actual guest with native infer mode.
        let a = Allocator::new();
        let mut native = parse(&a, &f.source, f.parser, &f.path);
        let result =
            transform(&mut native, default_plugin_options()).map_err(anyhow::Error::msg)?;
        if f.mode == "infer" && f.expected.is_some() {
            assert!(result.changed, "{}", f.path.display());
        }
        if f.kind == Kind::Skip {
            assert!(!result.changed);
        }
        let expected = print(&native);
        let a = Allocator::new();
        let mut ast = parse(&a, &f.source, f.parser, &f.path);
        worker
            .transform(&mut ast)
            .with_context(|| f.path.display().to_string())?;
        let code = print(&ast);
        assert_eq!(code, expected, "{}", f.path.display());
        if f.path.ends_with("postfix-chain/input/access.ts") {
            execute(
                &code,
                "assert.equal(useNames(undefined), undefined); assert.equal(useNames(null), undefined); assert.equal(useNames({profile:{name:'ok'}}),'ok'); assert.throws(() => useNames({profile:null}), TypeError);",
            )?;
        } else if f.path.ends_with("postfix-chain/input/grouped.ts") {
            execute(
                &code,
                "assert.throws(() => useValue(undefined), TypeError);",
            )?;
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires the separately built React Compiler and identifier rename PIC plugins"]
fn chain() -> Result<()> {
    let react = fs::read(env::var_os("REACT_COMPILER_WASM").context("set REACT_COMPILER_WASM")?)?;
    let rename = fs::read(
        env::var_os("SWC_VISITOR_WASM").context("set SWC_VISITOR_WASM to the rename plugin")?,
    )?;
    let cache = tempfile::tempdir()?;
    let runtime = WasmPluginRuntime::with_stack_size(Some(cache.path()), 2 << 20)?;
    // SAFETY: All workers use trusted locally built plugins and a private cache.
    let single = |bytes: &[u8]| unsafe { runtime.compile(bytes) }?.instantiate();
    let mut compiler = single(&react)?;
    let mut renamer = single(&rename)?;
    let path = Path::new("component.jsx");
    let parser = swc_next_ecma_parser::Options {
        lang: swc_next_ecma_ast::Lang::Jsx,
        ..Default::default()
    };
    let source = r#"export function Card({value}) { "use memo"; return <div>{value}</div>; }"#;
    let check = |plugins: [&[u8]; 2], workers: [&mut WasmPlugin; 2]| -> Result<String> {
        let a = Allocator::new();
        let mut expected = parse(&a, source, parser, path);
        for worker in workers {
            worker.transform(&mut expected)?;
        }
        let expected = print(&expected);
        assert!(expected.contains("react/compiler-runtime"));
        // SAFETY: Same trusted plugins in the specified order; the relinked instances share one worker’s provider heap.
        let mut chain = unsafe { runtime.compile_plugins(&plugins) }?.instantiate()?;
        for _ in 0..2 {
            let a = Allocator::new();
            let mut ast = parse(&a, source, parser, path);
            chain.transform(&mut ast)?;
            assert_eq!(print(&ast), expected);
        }
        Ok(expected)
    };
    let forward = check([&react, &rename], [&mut compiler, &mut renamer])?;
    let reverse = check([&rename, &react], [&mut renamer, &mut compiler])?;
    assert_ne!(forward, reverse);
    Ok(())
}

fn execute(code: &str, checks: &str) -> Result<()> {
    let status = Command::new("node")
        .args([
            "--input-type=module-typescript",
            "--eval",
            &format!("{code}\nimport assert from 'node:assert/strict';\n{checks}"),
        ])
        .status()?;
    ensure!(status.success(), "compiled optional-chain behavior differs");
    Ok(())
}
