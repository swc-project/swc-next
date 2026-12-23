#![cfg(all(target_arch = "wasm32", target_os = "unknown"))]

use std::{cell::Cell, rc::Rc};

use anyhow::{Context, Result, bail, ensure};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{AstCtx, DUMMY_SP, Lang, SourceType, SubRange};
use swc_next_plugin_backend_js::{JsRuntime, WasmPlugin, WasmPluginRuntime};
use swc_next_plugin_runtime::{HostContext, HostImport, Runtime as _, Value, ValueType};
use wasm_encoder::{CustomSection, Encode, Section};

#[swc_next_bridge::bridge]
pub fn run_test(name: String) -> Result<()> {
    match name.as_str() {
        "transform_plugins" => transform_plugins(),
        "plugin_options" => plugin_options(),
        "multiple_asts" => multiple_asts(),
        "instance_recovery" => instance_recovery(),
        "grows_shared_memory" => grows_shared_memory(),
        "relocation" => relocation(),
        "shared_allocator" => shared_allocator(),
        "plugin_reuse_across_runtimes" => plugin_reuse_across_runtimes(),
        "relink_each_instantiation" => relink_each_instantiation(),
        "constructor_reads_options" => constructor_reads_options(),
        "host_imports_i32_i64" => host_imports_i32_i64(),
        "call_export_limits" => call_export_limits(),
        "host_callback_error" => host_callback_error(),
        "host_context_memory" => host_context_memory(),
        "memory_growth_host_call" => memory_growth_host_call(),
        "nested_host_import" => nested_host_import(),
        "instance_id_recycling" => instance_id_recycling(),
        "function_handle_lifetime" => function_handle_lifetime(),
        "missing_export" => missing_export(),
        other => bail!("unknown test: {other}"),
    }
}

// LLVM's dylink.0 MemInfo describes the whole static region, including BSS.
fn pic(body: &str, memory: (u32, u32), table: (u32, u32)) -> Vec<u8> {
    pic_pages(body, memory.0.div_ceil(65536), memory, table)
}

fn pic_pages(body: &str, pages: u32, memory: (u32, u32), table: (u32, u32)) -> Vec<u8> {
    let wat = format!(
        r#"(module
        (import "env" "memory" (memory {pages}))
        (import "env" "__stack_pointer" (global $sp (mut i32)))
        (import "env" "__memory_base" (global $base i32))
        (import "env" "__table_base" (global $table i32))
        {body})"#
    );
    let wasm = wat::parse_str(wat).unwrap();
    let mut fields = Vec::new();
    for x in [memory.0, memory.1, table.0, table.1] {
        x.encode(&mut fields);
    }
    let mut subsection = vec![1];
    fields.encode(&mut subsection);
    let mut bytes = wasm[..8].to_vec();
    CustomSection {
        name: "dylink.0".into(),
        data: subsection.into(),
    }
    .append_to(&mut bytes);
    bytes.extend_from_slice(&wasm[8..]);
    bytes
}

fn empty_ast<'a>(arena: &'a Allocator) -> AstCtx<'a> {
    let mut ast = AstCtx::new("", arena);
    ast.with_mut(|ast| {
        let program = ast.program(DUMMY_SP, SubRange::empty(), SubRange::empty(), None);
        ast.set_root_program(program);
    });
    ast
}

fn run_plugin(
    runtime: &WasmPluginRuntime,
    plugin: &WasmPlugin,
    ast: &mut AstCtx<'_>,
) -> Result<()> {
    let (instance, plugins) =
        runtime.instantiation(std::slice::from_ref(plugin), vec![String::new()])?;
    let handle = instance.import_ast(ast, "")?;
    instance.transform(&plugins[0], &handle)?;
    instance.export_ast(ast, &handle)?;
    Ok(())
}

fn metadata_guest(expected: Lang, source_type: SourceType, lang: Lang) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module (@custom "dylink.0" (before first) "\01\04\00\00\00\00")
        (import "env" "memory" (memory 1))
        (import "swc_ast" "swc_provider_input_split" (func $enter (param i32) (result i64)))
        (import "swc_ast" "swc_provider_ast_lang" (func $lang (param i32) (result i32)))
        (import "swc_ast" "swc_provider_ast_set_metadata" (func $set (param i32 i32 i32)))
        (func (export "swc_guest_transform") (param i32)
            (local $ast i32)
            local.get 0 call $enter i32.wrap_i64 local.set $ast
            local.get $ast call $lang i32.const {} i32.ne if unreachable end
            local.get $ast i32.const {} i32.const {} call $set))"#,
        expected as u32, source_type as u32, lang as u32,
    ))
    .unwrap()
}

fn options_guest(expected: u8, source_type: SourceType, lang: Lang) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module (@custom "dylink.0" (before first) "\01\04\00\00\00\00")
        (import "env" "memory" (memory 1))
        (import "env" "swc_plugin_get_options" (func $options (param i32) (result i64)))
        (import "swc_ast" "swc_provider_input_split" (func $enter (param i32) (result i64)))
        (import "swc_ast" "swc_provider_ast_set_metadata" (func $set (param i32 i32 i32)))
        (func (export "swc_guest_transform") (param i32)
            (local $ast i32) (local $packed i64) (local $p i32) (local $len i32)
            local.get 0 call $enter i32.wrap_i64 local.set $ast
            i32.const 99 call $options local.set $packed
            local.get $packed i32.wrap_i64 local.set $p
            local.get $packed i64.const 32 i64.shr_u i32.wrap_i64 local.set $len
            local.get $len i32.const 1 i32.ne if unreachable end
            local.get $p i32.load8_u i32.const {expected} i32.ne if unreachable end
            local.get $ast i32.const {} i32.const {} call $set))"#,
        source_type as u32, lang as u32,
    ))
    .unwrap()
}

fn options_constructor_guest(expected: u8) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module (@custom "dylink.0" (before first) "\01\04\00\00\00\00")
        (import "env" "memory" (memory 1))
        (import "env" "swc_plugin_get_options" (func $options (param i32) (result i64)))
        (func (export "__wasm_call_ctors")
            (local $packed i64) (local $p i32) (local $len i32)
            i32.const 0 call $options local.set $packed
            local.get $packed i32.wrap_i64 local.set $p
            local.get $packed i64.const 32 i64.shr_u i32.wrap_i64 local.set $len
            local.get $len i32.const 1 i32.ne if unreachable end
            local.get $p i32.load8_u i32.const {expected} i32.ne if unreachable end)
        (func (export "swc_guest_transform") (param i32)))"#,
    ))
    .unwrap()
}

fn transform_plugins() -> Result<()> {
    let runtime = WasmPluginRuntime::new()?;
    let first = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    let second = metadata_guest(Lang::Ts, SourceType::Script, Lang::Jsx);
    // SAFETY: The fixtures only change valid program metadata.
    let first = unsafe { runtime.compile(&first) }?;
    let second = unsafe { runtime.compile(&second) }?;
    let (instance, plugins) = runtime.instantiation(&[first, second], vec![String::new(); 2])?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(&plugins[0], &handle)?;
    instance.transform(&plugins[1], &handle)?;
    instance.export_ast(&mut ast, &handle)?;
    ensure!(
        ast.source_type() == SourceType::Script,
        "unexpected source type"
    );
    ensure!(ast.lang() == Lang::Jsx, "unexpected language");
    Ok(())
}

fn plugin_options() -> Result<()> {
    let runtime = WasmPluginRuntime::new()?;
    let first = options_guest(b'A', SourceType::Script, Lang::Ts);
    let second = options_guest(b'B', SourceType::Module, Lang::Jsx);
    // SAFETY: The fixtures only change valid program metadata.
    let first = unsafe { runtime.compile(&first) }?;
    let second = unsafe { runtime.compile(&second) }?;
    let (instance, plugins) =
        runtime.instantiation(&[first, second], vec!["A".into(), "B".into()])?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(&plugins[0], &handle)?;
    instance.transform(&plugins[1], &handle)?;
    instance.export_ast(&mut ast, &handle)?;
    ensure!(
        ast.source_type() == SourceType::Module,
        "unexpected source type"
    );
    ensure!(ast.lang() == Lang::Jsx, "unexpected language");

    let wrong = options_guest(b'A', SourceType::Script, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let wrong = unsafe { runtime.compile(&wrong) }?;
    let (instance, plugins) =
        runtime.instantiation(std::slice::from_ref(&wrong), vec!["C".into()])?;
    let arena = Allocator::new();
    let ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "")?;
    ensure!(
        instance.transform(&plugins[0], &handle).is_err(),
        "expected option mismatch error"
    );
    Ok(())
}

fn multiple_asts() -> Result<()> {
    let runtime = WasmPluginRuntime::new()?;
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let plugin = unsafe { runtime.compile(&guest) }?;
    let (instance, plugins) =
        runtime.instantiation(std::slice::from_ref(&plugin), vec![String::new()])?;
    let first_arena = Allocator::new();
    let second_arena = Allocator::new();
    let mut first = empty_ast(&first_arena);
    let mut second = empty_ast(&second_arena);
    let first_handle = instance.import_ast(&first, "")?;
    let second_handle = instance.import_ast(&second, "")?;
    instance.transform(&plugins[0], &first_handle)?;
    instance.transform(&plugins[0], &second_handle)?;
    instance.export_ast(&mut first, &first_handle)?;
    instance.export_ast(&mut second, &second_handle)?;
    ensure!(first.lang() == Lang::Ts, "unexpected first language");
    ensure!(second.lang() == Lang::Ts, "unexpected second language");
    let (other, _) = runtime.instantiation(std::slice::from_ref(&plugin), vec![String::new()])?;
    ensure!(
        other.transform(&plugins[0], &first_handle).is_err(),
        "expected instance mismatch error"
    );
    let other_arena = Allocator::new();
    let other_ast = empty_ast(&other_arena);
    let other_handle = other.import_ast(&other_ast, "")?;
    ensure!(
        other.transform(&plugins[0], &other_handle).is_err(),
        "expected instance mismatch error"
    );
    Ok(())
}

fn instance_recovery() -> Result<()> {
    let guest = |body: &str| {
        wat::parse_str(format!(
            r#"(module (@custom "dylink.0" (before first) "\01\04\00\00\00\00")
        (import "env" "memory" (memory 1)) {body})"#
        ))
        .unwrap()
    };
    let change_wasm = guest(&format!(
        r#"(import "swc_ast" "swc_provider_input_split" (func $enter (param i32) (result i64)))
        (import "swc_ast" "swc_provider_ast_set_metadata" (func $set (param i32 i32 i32)))
        (func (export "swc_guest_transform") (param i32)
            (local $ast i32)
            local.get 0 call $enter i32.wrap_i64 local.set $ast
            local.get $ast i32.const {} i32.const {} call $set)"#,
        SourceType::Script as u32,
        Lang::Ts as u32
    ));
    let fail_once_wasm = guest(
        r#"(import "swc_ast" "swc_provider_input_split" (func $enter (param i32) (result i64)))
        (global $called (mut i32) (i32.const 0))
        (func (export "swc_guest_transform") (param i32)
            local.get 0 call $enter drop
            global.get $called if unreachable end
            i32.const 1 global.set $called)"#,
    );
    let runtime = WasmPluginRuntime::new()?;
    // SAFETY: The fixtures only change valid program metadata.
    let change = unsafe { runtime.compile(&change_wasm) }?;
    let fail_once_reused = unsafe { runtime.compile(&fail_once_wasm) }?;
    let plugins = [change, fail_once_reused];
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let (instance, instantiated) = runtime.instantiation(&plugins, vec![String::new(); 2])?;
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(&instantiated[0], &handle)?;
    instance.transform(&instantiated[1], &handle)?;
    instance.export_ast(&mut ast, &handle)?;
    ensure!(ast.lang() == Lang::Ts, "unexpected language");

    ast.with_mut(|ast| ast.set_source_metadata(SourceType::Script, Lang::Js));
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(&instantiated[0], &handle)?;
    ensure!(
        instance.transform(&instantiated[1], &handle).is_err(),
        "expected transform error"
    );
    ensure!(ast.lang() == Lang::Js, "unexpected language");

    let (instance, instantiated) = runtime.instantiation(&plugins, vec![String::new(); 2])?;
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(&instantiated[0], &handle)?;
    instance.transform(&instantiated[1], &handle)?;
    instance.export_ast(&mut ast, &handle)?;
    ensure!(ast.lang() == Lang::Ts, "unexpected language after recovery");
    Ok(())
}

fn grows_shared_memory() -> Result<()> {
    let runtime = WasmPluginRuntime::new()?;
    let wat = "(func (export \"swc_guest_transform\") (param i32))";
    let large = pic_pages(wat, 32, (0, 0), (0, 0));
    // SAFETY: The fixture is trusted.
    let plugin = unsafe { runtime.compile(&large) }?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&runtime, &plugin, &mut ast)
}

fn relocation_guest(value: u8) -> Vec<u8> {
    pic(
        &format!(
            r#"
        (import "env" "__indirect_function_table" (table 1 funcref))
        (type $read (func (result i32)))
        (data (i32.add (global.get $base) (i32.const 8)) "\{value:02x}")
        (global $relocated i32 (global.get $base))
        (func $read (result i32) global.get $relocated i32.load i32.load8_u)
        (elem (global.get $table) $read)
        (func $start global.get $base i32.load offset=65536 if unreachable end) (start $start)
        (func (export "__wasm_apply_data_relocs") global.get $base global.get $base i32.const 8 i32.add i32.store)
        (func (export "__wasm_call_ctors") global.get $base i32.load i32.load8_u i32.const {value} i32.ne if unreachable end
            global.get $base global.get $base i32.load offset=12 i32.const 1 i32.add i32.store offset=12)
        (func (export "swc_guest_transform") (param i32)
            global.get $base i32.load offset=12 i32.const 1 i32.ne if unreachable end
            global.get $base i32.const 63 i32.and if unreachable end
            global.get $table i32.const 3 i32.and if unreachable end
            global.get $table call_indirect (type $read) i32.const {value} i32.ne if unreachable end)"#
        ),
        (65540, 6),
        (1, 2),
    )
}

fn relocation() -> Result<()> {
    let runtime = WasmPluginRuntime::new()?;
    let two = relocation_guest(2);
    let three = relocation_guest(3);
    // SAFETY: The test uses its own plugins.
    let two_plugin = unsafe { runtime.compile(&two) }?;
    let three_plugin = unsafe { runtime.compile(&three) }?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&runtime, &two_plugin, &mut ast)?;
    run_plugin(&runtime, &three_plugin, &mut ast)
}

fn shared_allocator() -> Result<()> {
    let runtime = WasmPluginRuntime::new()?;
    let wat = r#"
        (import "swc_ast" "swc_provider_heap_alloc" (func $alloc (param i32 i32) (result i32)))
        (import "swc_ast" "swc_provider_heap_realloc" (func $realloc (param i32 i32 i32 i32) (result i32)))
        (import "swc_ast" "swc_provider_heap_dealloc" (func $free (param i32 i32 i32)))
        (func (export "swc_guest_transform") (param i32) (local $p i32)
            i32.const 8 i32.const 4 call $alloc local.tee $p
            i32.const 123 i32.store
            local.get $p i32.const 8 i32.const 4 i32.const 16 call $realloc local.tee $p
            i32.load i32.const 123 i32.ne if unreachable end
            local.get $p i32.const 16 i32.const 4 call $free)"#;
    let wasm = pic(wat, (0, 0), (0, 0));
    // SAFETY: The fixture is trusted.
    let plugin = unsafe { runtime.compile(&wasm) }?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&runtime, &plugin, &mut ast)
}

fn plugin_reuse_across_runtimes() -> Result<()> {
    let original = WasmPluginRuntime::new()?;
    let other = WasmPluginRuntime::new()?;
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let plugin = unsafe { original.compile(&guest) }?;
    let (instance, plugins) =
        other.instantiation(std::slice::from_ref(&plugin), vec![String::new()])?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(&plugins[0], &handle)?;
    instance.export_ast(&mut ast, &handle)?;
    ensure!(ast.lang() == Lang::Ts, "unexpected language");
    Ok(())
}

fn relink_each_instantiation() -> Result<()> {
    let runtime = WasmPluginRuntime::new()?;
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let plugin = unsafe { runtime.compile(&guest) }?;
    let runtime = JsRuntime::new();
    let wasm = wat::parse_str(r#"(module (memory (export "memory") 1))"#)?;
    let calls = Cell::new(0);
    let provider_hash = [5u8; 32];
    for _ in 0..2 {
        runtime.load_plugins(
            std::slice::from_ref(&plugin),
            &provider_hash,
            (),
            Vec::new(),
            |plugins| {
                ensure!(plugins.len() == 1, "unexpected plugin count");
                calls.set(calls.get() + 1);
                Ok(wasm.clone().into_boxed_slice())
            },
        )?;
    }
    ensure!(calls.get() == 2, "expected relink on every instantiation");
    Ok(())
}

fn constructor_reads_options() -> Result<()> {
    let runtime = WasmPluginRuntime::new()?;
    let guest = options_constructor_guest(b'A');
    // SAFETY: The fixture only reads its configured options in a constructor.
    let plugin = unsafe { runtime.compile(&guest) }?;
    let (instance, plugins) =
        runtime.instantiation(std::slice::from_ref(&plugin), vec!["A".into()])?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(&plugins[0], &handle)?;
    instance.export_ast(&mut ast, &handle)?;
    Ok(())
}

fn host_imports_i32_i64() -> Result<()> {
    let runtime = JsRuntime::new();
    let wasm = wat::parse_str(
        r#"(module
            (import "host" "echo_i32" (func $echo_i32 (param i32) (result i32)))
            (import "host" "add_i64" (func $add_i64 (param i64 i64) (result i64)))
            (import "host" "check_i64" (func $check_i64 (param i64)))
            (memory (export "memory") 1)
            (func (export "run") (result i32)
                (local $ok i32)
                (i32.eq (call $echo_i32 (i32.const 41)) (i32.const 41))
                local.set $ok
                (i32.and
                    local.get $ok
                    (i32.and
                        (i64.eq (call $add_i64 (i64.const 2) (i64.const 40)) (i64.const 42))
                        (i64.eq (call $add_i64 (i64.const -1) (i64.const 0)) (i64.const -1))))
                local.set $ok
                (call $check_i64 (i64.const -1))
                local.get $ok))"#,
    )?
    .into_boxed_slice();
    let imports = vec![
        HostImport {
            module: "host".into(),
            name: "echo_i32".into(),
            params: vec![ValueType::I32],
            results: vec![ValueType::I32],
            function: echo_i32,
        },
        HostImport {
            module: "host".into(),
            name: "add_i64".into(),
            params: vec![ValueType::I64, ValueType::I64],
            results: vec![ValueType::I64],
            function: add_i64,
        },
        HostImport {
            module: "host".into(),
            name: "check_i64".into(),
            params: vec![ValueType::I64],
            results: Vec::new(),
            function: check_i64,
        },
    ];
    let mut instance = runtime.load_plugins(&[], &[0; 32], (), imports, |_| Ok(wasm.clone()))?;
    let function = runtime.function(&mut instance, "run")?;
    let result = runtime.call_function(&mut instance, &function, &[])?;
    ensure!(
        matches!(result, Some(Value::I32(1))),
        "unexpected host import result: {result:?}"
    );
    Ok(())
}

fn call_export_limits() -> Result<()> {
    let runtime = JsRuntime::new();
    let wasm = wat::parse_str(
        r#"(module
            (memory (export "memory") 1)
            (func (export "i64_param") (param i64) (result i32) i32.const 0)
            (func (export "many_params")
                (param i32 i32 i32 i32 i32 i32 i32 i32 i32) (result i32)
                i32.const 0))"#,
    )?
    .into_boxed_slice();
    let mut instance = runtime.load_plugins(&[], &[0; 32], (), Vec::new(), |_| Ok(wasm.clone()))?;
    let i64_param = runtime.function(&mut instance, "i64_param")?;
    ensure!(
        runtime
            .call_function(&mut instance, &i64_param, &[Value::I64(0)])
            .is_err(),
        "expected i64 parameter error"
    );
    let many_params = runtime.function(&mut instance, "many_params")?;
    ensure!(
        runtime
            .call_function(&mut instance, &many_params, &[Value::I32(0); 9])
            .is_err(),
        "expected arity error"
    );
    Ok(())
}

fn echo_i32(_ctx: &mut dyn HostContext, args: &[Value]) -> Result<Option<Value>> {
    match args {
        [Value::I32(value)] => Ok(Some(Value::I32(*value))),
        _ => bail!("unexpected echo_i32 arguments"),
    }
}

fn add_i64(_ctx: &mut dyn HostContext, args: &[Value]) -> Result<Option<Value>> {
    match args {
        [Value::I64(left), Value::I64(right)] => Ok(Some(Value::I64(left.wrapping_add(*right)))),
        _ => bail!("unexpected add_i64 arguments"),
    }
}

fn check_i64(_ctx: &mut dyn HostContext, args: &[Value]) -> Result<Option<Value>> {
    match args {
        [Value::I64(value)] if *value == u64::MAX => Ok(None),
        _ => bail!("unexpected check_i64 arguments"),
    }
}

fn host_callback_error() -> Result<()> {
    let runtime = JsRuntime::new();
    let wasm = wat::parse_str(
        r#"(module
            (import "host" "fail" (func $fail (param i32) (result i32)))
            (memory (export "memory") 1)
            (func (export "run") (result i32) (call $fail (i32.const 1))))"#,
    )?
    .into_boxed_slice();
    let imports = vec![HostImport {
        module: "host".into(),
        name: "fail".into(),
        params: vec![ValueType::I32],
        results: vec![ValueType::I32],
        function: fail_host,
    }];
    let mut instance = runtime.load_plugins(&[], &[0; 32], (), imports, |_| Ok(wasm.clone()))?;
    let function = runtime.function(&mut instance, "run")?;
    let error = runtime
        .call_function(&mut instance, &function, &[])
        .err()
        .context("expected host callback error")?;
    ensure!(
        format!("{error:#}").contains("host failure"),
        "unexpected error: {error:#}"
    );
    Ok(())
}

fn fail_host(_ctx: &mut dyn HostContext, _args: &[Value]) -> Result<Option<Value>> {
    bail!("host failure")
}

fn host_context_memory() -> Result<()> {
    let runtime = JsRuntime::new();
    let wasm = wat::parse_str(
        r#"(module
            (import "host" "verify" (func $verify (param i32) (result i32)))
            (memory (export "memory") 1)
            (data (i32.const 16) "abc")
            (func (export "helper") (param i32) (result i32)
                local.get 0 i32.const 1 i32.add)
            (func (export "run") (result i32)
                i32.const 16 call $verify))"#,
    )?
    .into_boxed_slice();
    let imports = vec![HostImport {
        module: "host".into(),
        name: "verify".into(),
        params: vec![ValueType::I32],
        results: vec![ValueType::I32],
        function: verify_host,
    }];
    let mut instance = runtime.load_plugins(&[], &[0; 32], (), imports, |_| Ok(wasm.clone()))?;
    let function = runtime.function(&mut instance, "run")?;
    let result = runtime.call_function(&mut instance, &function, &[])?;
    ensure!(
        matches!(result, Some(Value::I32(1))),
        "unexpected host context result: {result:?}"
    );
    let mut bytes = [0u8; 3];
    runtime.read_memory_buffer(&instance, 16, &mut bytes)?;
    ensure!(&bytes == b"abc", "unexpected plugin memory contents");
    runtime.write_memory_buffer(&mut instance, 20, b"xyz")?;
    let mut written = [0u8; 3];
    runtime.read_memory_buffer(&instance, 20, &mut written)?;
    ensure!(&written == b"xyz", "unexpected plugin memory after write");
    Ok(())
}

fn verify_host(ctx: &mut dyn HostContext, args: &[Value]) -> Result<Option<Value>> {
    let [Value::I32(offset)] = args else {
        bail!("unexpected verify arguments");
    };
    let mut bytes = [0u8; 3];
    ctx.read_memory(*offset, &mut bytes)?;
    ensure!(&bytes == b"abc", "unexpected memory contents");
    ctx.write_memory(*offset + 4, b"xyz")?;
    let mut written = [0u8; 3];
    ctx.read_memory(*offset + 4, &mut written)?;
    ensure!(&written == b"xyz", "memory write did not round-trip");
    let result = ctx.call_export("helper", &[Value::I32(41)])?;
    ensure!(
        matches!(result, Some(Value::I32(42))),
        "unexpected helper result: {result:?}"
    );
    Ok(Some(Value::I32(1)))
}

fn memory_growth_host_call() -> Result<()> {
    let runtime = JsRuntime::new();
    let wasm = wat::parse_str(
        r#"(module
            (import "host" "touch" (func $touch (param i32) (result i32)))
            (memory (export "memory") 1)
            (func (export "run") (result i32)
                i32.const 1 memory.grow drop
                i32.const 65536 call $touch))"#,
    )?
    .into_boxed_slice();
    let imports = vec![HostImport {
        module: "host".into(),
        name: "touch".into(),
        params: vec![ValueType::I32],
        results: vec![ValueType::I32],
        function: touch_host,
    }];
    let mut instance = runtime.load_plugins(&[], &[0; 32], (), imports, |_| Ok(wasm.clone()))?;
    let function = runtime.function(&mut instance, "run")?;
    let result = runtime.call_function(&mut instance, &function, &[])?;
    ensure!(
        matches!(result, Some(Value::I32(1))),
        "unexpected memory growth result: {result:?}"
    );
    let mut byte = [0u8; 1];
    runtime.read_memory_buffer(&instance, 65536, &mut byte)?;
    ensure!(byte == [0x5a], "unexpected grown memory contents");
    Ok(())
}

fn touch_host(ctx: &mut dyn HostContext, args: &[Value]) -> Result<Option<Value>> {
    let [Value::I32(offset)] = args else {
        bail!("unexpected touch arguments");
    };
    ctx.write_memory(*offset, b"Z")?;
    let mut byte = [0u8; 1];
    ctx.read_memory(*offset, &mut byte)?;
    ensure!(byte == [0x5a], "unexpected grown memory contents");
    Ok(Some(Value::I32(1)))
}

fn nested_host_import() -> Result<()> {
    let runtime = JsRuntime::new();
    let wasm = wat::parse_str(
        r#"(module
            (import "host" "outer" (func $outer (result i32)))
            (import "host" "inner" (func $inner (result i32)))
            (memory (export "memory") 1)
            (func (export "inner_export") (result i32) call $inner)
            (func (export "run") (result i32) call $outer))"#,
    )?
    .into_boxed_slice();
    let imports = vec![
        HostImport {
            module: "host".into(),
            name: "outer".into(),
            params: Vec::new(),
            results: vec![ValueType::I32],
            function: outer_host,
        },
        HostImport {
            module: "host".into(),
            name: "inner".into(),
            params: Vec::new(),
            results: vec![ValueType::I32],
            function: inner_host,
        },
    ];
    let mut instance = runtime.load_plugins(&[], &[0; 32], (), imports, |_| Ok(wasm.clone()))?;
    let function = runtime.function(&mut instance, "run")?;
    let error = runtime
        .call_function(&mut instance, &function, &[])
        .err()
        .context("expected nested host import error")?;
    ensure!(
        format!("{error:#}").contains("nested host import"),
        "unexpected error: {error:#}"
    );
    Ok(())
}

fn outer_host(ctx: &mut dyn HostContext, _args: &[Value]) -> Result<Option<Value>> {
    let _ = ctx.call_export("inner_export", &[])?;
    Ok(Some(Value::I32(0)))
}

fn inner_host(_ctx: &mut dyn HostContext, _args: &[Value]) -> Result<Option<Value>> {
    Ok(Some(Value::I32(1)))
}

#[link(wasm_import_module = "swc_wasm_plugin_js_backend")]
unsafe extern "C" {
    fn js_runtime_instantiate(
        wasm_ptr: u32,
        wasm_len: u32,
        imports_ptr: u32,
        imports_len: u32,
        result_ptr: u32,
    );
    fn js_runtime_drop(id: u32);
}

fn instance_id_recycling() -> Result<()> {
    let wasm = wat::parse_str(r#"(module (memory (export "memory") 1))"#)?;
    let descriptor = 0u32.to_le_bytes();
    let first = instantiate_raw(&wasm, &descriptor)?;
    let second = instantiate_raw(&wasm, &descriptor)?;
    ensure!(first != second, "expected distinct instance ids");
    unsafe { js_runtime_drop(first) };
    let reused = instantiate_raw(&wasm, &descriptor)?;
    ensure!(reused == first, "expected recycled instance id");
    unsafe {
        js_runtime_drop(second);
        js_runtime_drop(reused);
    }
    Ok(())
}

fn instantiate_raw(wasm: &[u8], descriptor: &[u8]) -> Result<u32> {
    let wasm_len = u32::try_from(wasm.len()).context("Wasm module exceeds u32")?;
    let descriptor_len =
        u32::try_from(descriptor.len()).context("import descriptor exceeds u32")?;
    let mut result = [u32::MAX; 4];
    unsafe {
        js_runtime_instantiate(
            wasm.as_ptr() as u32,
            wasm_len,
            descriptor.as_ptr() as u32,
            descriptor_len,
            result.as_mut_ptr() as u32,
        );
    }
    ensure!(
        result[0] == 1,
        "raw instance instantiation failed: {result:?}"
    );
    Ok(result[1])
}

fn function_handle_lifetime() -> Result<()> {
    struct DropCounter(Rc<Cell<u32>>);
    impl Drop for DropCounter {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    let runtime = JsRuntime::new();
    let wasm = wat::parse_str(
        r#"(module
            (memory (export "memory") 1)
            (func (export "value") (result i32) i32.const 7))"#,
    )?
    .into_boxed_slice();
    let counter = Rc::new(Cell::new(0));
    let mut instance = runtime.load_plugins(
        &[],
        &[0; 32],
        DropCounter(Rc::clone(&counter)),
        Vec::new(),
        |_| Ok(wasm.clone()),
    )?;
    let function = runtime.function(&mut instance, "value")?;
    let cloned = function.clone();
    drop(instance);
    ensure!(
        counter.get() == 0,
        "instance state dropped while a function handle is alive"
    );
    drop(function);
    ensure!(
        counter.get() == 0,
        "instance state dropped while a cloned function handle is alive"
    );
    drop(cloned);
    ensure!(
        counter.get() == 1,
        "instance state was not dropped with the last function handle"
    );
    Ok(())
}

fn missing_export() -> Result<()> {
    let runtime = JsRuntime::new();
    let wasm = wat::parse_str(
        r#"(module
            (memory (export "memory") 1)
            (func (export "existing")))"#,
    )?
    .into_boxed_slice();
    let mut instance = runtime.load_plugins(&[], &[0; 32], (), Vec::new(), |_| Ok(wasm.clone()))?;
    ensure!(
        runtime.function(&mut instance, "missing").is_err(),
        "expected missing export error"
    );
    ensure!(
        runtime.function(&mut instance, "memory").is_err(),
        "expected invalid export error"
    );
    runtime.function(&mut instance, "existing")?;
    Ok(())
}
