#![cfg(all(target_arch = "wasm32", target_os = "unknown"))]

use anyhow::{Context, Result, bail, ensure};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{
    AstCtx, DUMMY_SP, Diagnostic, Label, Lang, Severity, SourceType, Span, SubRange,
};
use swc_next_plugin_backend_js::JsInstance;
use swc_next_plugin_runtime::{
    BaseInstance as _, FunctionIndex, Instance, TrustedInstance, Value, WasmPlugin,
    compose::{LinkedModule, Prepared},
    instantiation,
};
use wasm_encoder::{CustomSection, Encode, Section};

#[swc_next_bridge::bridge]
pub fn run_test(name: String) -> Result<()> {
    match name.as_str() {
        "transform_plugins" => transform_plugins(),
        "plugin_options" => plugin_options(),
        "export_ast_checks_host_source" => export_ast_checks_host_source(),
        "replacement_source_address" => replacement_source_address(),
        "metadata_and_diagnostics" => metadata_and_diagnostics(),
        "multiple_asts" => multiple_asts(),
        "instance_recovery" => instance_recovery(),
        "grows_shared_memory" => grows_shared_memory(),
        "relocation" => relocation(),
        "shared_allocator" => shared_allocator(),
        "plugin_reuse_across_providers" => plugin_reuse_across_providers(),
        "constructor_reads_options" => constructor_reads_options(),
        "grows_memory_before_options" => grows_memory_before_options(),
        "call_export_limits" => call_export_limits(),
        "instance_id_recycling" => instance_id_recycling(),
        "function_indices" => function_indices(),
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

fn instantiate(
    provider: &Prepared,
    plugins: &[WasmPlugin],
    options: &[&str],
) -> Result<Instance<JsInstance>> {
    let linked = provider.relink(plugins)?;
    let instance = JsInstance::instantiate(&linked, &serde_json::to_string(options)?)?;
    // SAFETY: all tests load their own trusted guests with the matching options import.
    instantiation(unsafe { TrustedInstance::new(instance) })
}

fn run_plugin(provider: &Prepared, plugin: &WasmPlugin, ast: &mut AstCtx<'_>) -> Result<()> {
    let instance = instantiate(provider, std::slice::from_ref(plugin), &[""])?;
    let handle = instance.import_ast(ast, "")?;
    instance.transform(0, &handle)?;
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
    let provider = Prepared::new()?;
    let first = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    let second = metadata_guest(Lang::Ts, SourceType::Script, Lang::Jsx);
    // SAFETY: The fixtures only change valid program metadata.
    let first = unsafe { provider.compile(&first) }?;
    let second = unsafe { provider.compile(&second) }?;
    let instance = instantiate(&provider, &[first, second], &["", ""])?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(0, &handle)?;
    instance.transform(1, &handle)?;
    instance.export_ast(&mut ast, &handle)?;
    ensure!(
        ast.source_type() == SourceType::Script,
        "unexpected source type"
    );
    ensure!(ast.lang() == Lang::Jsx, "unexpected language");
    Ok(())
}

fn plugin_options() -> Result<()> {
    let provider = Prepared::new()?;
    let first = options_guest(b'A', SourceType::Script, Lang::Ts);
    let second = options_guest(b'B', SourceType::Module, Lang::Jsx);
    // SAFETY: The fixtures only change valid program metadata.
    let first = unsafe { provider.compile(&first) }?;
    let second = unsafe { provider.compile(&second) }?;
    let instance = instantiate(&provider, &[first, second], &["A", "B"])?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(0, &handle)?;
    instance.transform(1, &handle)?;
    instance.export_ast(&mut ast, &handle)?;
    ensure!(
        ast.source_type() == SourceType::Module,
        "unexpected source type"
    );
    ensure!(ast.lang() == Lang::Jsx, "unexpected language");

    let wrong = options_guest(b'A', SourceType::Script, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let wrong = unsafe { provider.compile(&wrong) }?;
    let instance = instantiate(&provider, std::slice::from_ref(&wrong), &["C"])?;
    let arena = Allocator::new();
    let ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "")?;
    ensure!(
        instance.transform(0, &handle).is_err(),
        "expected option mismatch error"
    );
    Ok(())
}

fn multiple_asts() -> Result<()> {
    let provider = Prepared::new()?;
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let plugin = unsafe { provider.compile(&guest) }?;
    let instance = instantiate(&provider, std::slice::from_ref(&plugin), &[""])?;
    let first_arena = Allocator::new();
    let second_arena = Allocator::new();
    let mut first = empty_ast(&first_arena);
    let mut second = empty_ast(&second_arena);
    let first_handle = instance.import_ast(&first, "")?;
    let second_handle = instance.import_ast(&second, "")?;
    instance.transform(0, &first_handle)?;
    instance.transform(0, &second_handle)?;
    instance.export_ast(&mut first, &first_handle)?;
    instance.export_ast(&mut second, &second_handle)?;
    ensure!(first.lang() == Lang::Ts, "unexpected first language");
    ensure!(second.lang() == Lang::Ts, "unexpected second language");
    let other = instantiate(&provider, std::slice::from_ref(&plugin), &[""])?;
    ensure!(
        other.transform(0, &first_handle).is_err(),
        "expected instance mismatch error"
    );
    let other_arena = Allocator::new();
    let other_ast = empty_ast(&other_arena);
    let other_handle = other.import_ast(&other_ast, "")?;
    other.transform(0, &other_handle)?;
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
    let provider = Prepared::new()?;
    // SAFETY: The fixtures only change valid program metadata.
    let change = unsafe { provider.compile(&change_wasm) }?;
    let fail_once_reused = unsafe { provider.compile(&fail_once_wasm) }?;
    let plugins = [change, fail_once_reused];
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let instance = instantiate(&provider, &plugins, &["", ""])?;
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(0, &handle)?;
    instance.transform(1, &handle)?;
    instance.export_ast(&mut ast, &handle)?;
    ensure!(ast.lang() == Lang::Ts, "unexpected language");

    ast.with_mut(|ast| ast.set_source_metadata(SourceType::Script, Lang::Js));
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(0, &handle)?;
    ensure!(
        instance.transform(1, &handle).is_err(),
        "expected transform error"
    );
    ensure!(ast.lang() == Lang::Js, "unexpected language");

    let instance = instantiate(&provider, &plugins, &["", ""])?;
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(0, &handle)?;
    instance.transform(1, &handle)?;
    instance.export_ast(&mut ast, &handle)?;
    ensure!(ast.lang() == Lang::Ts, "unexpected language after recovery");
    Ok(())
}

fn grows_shared_memory() -> Result<()> {
    let provider = Prepared::new()?;
    let wat = "(func (export \"swc_guest_transform\") (param i32))";
    let large = pic_pages(wat, 32, (0, 0), (0, 0));
    // SAFETY: The fixture is trusted.
    let plugin = unsafe { provider.compile(&large) }?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&provider, &plugin, &mut ast)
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
    let provider = Prepared::new()?;
    let two = relocation_guest(2);
    let three = relocation_guest(3);
    // SAFETY: The test uses its own plugins.
    let two_plugin = unsafe { provider.compile(&two) }?;
    let three_plugin = unsafe { provider.compile(&three) }?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&provider, &two_plugin, &mut ast)?;
    run_plugin(&provider, &three_plugin, &mut ast)
}

fn shared_allocator() -> Result<()> {
    let provider = Prepared::new()?;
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
    let plugin = unsafe { provider.compile(&wasm) }?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&provider, &plugin, &mut ast)
}

fn plugin_reuse_across_providers() -> Result<()> {
    let original = Prepared::new()?;
    let other = Prepared::new()?;
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let plugin = unsafe { original.compile(&guest) }?;
    let instance = instantiate(&other, std::slice::from_ref(&plugin), &[""])?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(0, &handle)?;
    instance.export_ast(&mut ast, &handle)?;
    ensure!(ast.lang() == Lang::Ts, "unexpected language");
    Ok(())
}

fn constructor_reads_options() -> Result<()> {
    let provider = Prepared::new()?;
    let guest = options_constructor_guest(b'A');
    // SAFETY: The fixture only reads its configured options in a constructor.
    let plugin = unsafe { provider.compile(&guest) }?;
    let instance = instantiate(&provider, std::slice::from_ref(&plugin), &["A"])?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(0, &handle)?;
    instance.export_ast(&mut ast, &handle)?;
    Ok(())
}

fn grows_memory_before_options() -> Result<()> {
    let provider = Prepared::new()?;
    let guest = pic(
        r#"(import "env" "swc_plugin_get_options" (func $options (param i32) (result i64)))
        (func (export "swc_guest_transform") (param i32)
            i32.const 1 memory.grow drop
            i32.const 0 call $options drop)"#,
        (0, 0),
        (0, 0),
    );
    // SAFETY: The fixture only reads its configured options after growing memory.
    let plugin = unsafe { provider.compile(&guest) }?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let instance = instantiate(&provider, std::slice::from_ref(&plugin), &["A"])?;
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(0, &handle)?;
    instance.export_ast(&mut ast, &handle)?;
    Ok(())
}

fn call_export_limits() -> Result<()> {
    let provider = Prepared::new()?;
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let plugin = unsafe { provider.compile(&guest) }?;
    let linked = provider.relink(std::slice::from_ref(&plugin))?;
    let mut instance = JsInstance::instantiate(&linked, r#"[""]"#)?;
    let function = instance.function("swc_provider_host_prepare_input_ast")?;
    ensure!(
        instance.call_function(function, &[Value::I64(0)]).is_err(),
        "expected i64 parameter error"
    );
    ensure!(
        instance
            .call_function(function, &[Value::I32(0); 9])
            .is_err(),
        "expected arity error"
    );
    ensure!(
        instance
            .call_function(FunctionIndex::new(usize::MAX), &[])
            .is_err(),
        "expected unknown function index"
    );
    Ok(())
}

#[link(wasm_import_module = "swc_wasm_plugin_js_backend")]
unsafe extern "C" {
    fn js_runtime_instantiate(
        wasm_ptr: u32,
        wasm_len: u32,
        options_ptr: u32,
        options_len: u32,
        result_ptr: u32,
    );
    fn js_runtime_drop(id: u32);
}

fn instance_id_recycling() -> Result<()> {
    let wasm = wat::parse_str(r#"(module (memory (export "memory") 1))"#)?;
    let first = instantiate_raw(&wasm)?;
    let second = instantiate_raw(&wasm)?;
    ensure!(first != second, "expected distinct instance ids");
    unsafe { js_runtime_drop(first) };
    let reused = instantiate_raw(&wasm)?;
    ensure!(reused == first, "expected recycled instance id");
    unsafe {
        js_runtime_drop(second);
        js_runtime_drop(reused);
    }
    Ok(())
}

fn instantiate_raw(wasm: &[u8]) -> Result<u32> {
    let wasm_len = u32::try_from(wasm.len()).context("Wasm module exceeds u32")?;
    let options = b"[]";
    let mut result = [u32::MAX; 4];
    unsafe {
        js_runtime_instantiate(
            wasm.as_ptr() as u32,
            wasm_len,
            options.as_ptr() as u32,
            options.len() as u32,
            result.as_mut_ptr() as u32,
        );
    }
    ensure!(
        result[0] == 1,
        "raw instance instantiation failed: {result:?}"
    );
    Ok(result[1])
}

fn function_indices() -> Result<()> {
    let wasm = wat::parse_str(
        r#"(module (memory (export "memory") 1)
        (func (export "first") (result i32) i32.const 7)
        (func (export "second") (result i32) i32.const 9))"#,
    )?;
    let mut module = LinkedModule {
        wasm: wasm.into_boxed_slice(),
        plugin_exports: vec!["second".into(), "first".into()],
    };
    let sentinel = instantiate_raw(&module.wasm)?;
    unsafe { js_runtime_drop(sentinel) };

    let mut first = JsInstance::instantiate(&module, "[]")?;
    let index = first.plugins()[0];
    let appended = first.function("first")?;
    ensure!(matches!(
        first.call_function(appended, &[])?,
        Some(Value::I32(7))
    ));
    ensure!(matches!(
        first.call_function(index, &[])?,
        Some(Value::I32(9))
    ));
    drop(first);

    // Holding a slot does not retain an instance or its function array.
    let reused = instantiate_raw(&module.wasm)?;
    ensure!(reused == sentinel, "instance id was not released on drop");
    unsafe { js_runtime_drop(reused) };

    module.plugin_exports.reverse();
    let mut second = JsInstance::instantiate(&module, "[]")?;
    let second_index = second.plugins()[0];
    ensure!(second_index == index);
    ensure!(matches!(
        second.call_function(second_index, &[])?,
        Some(Value::I32(7))
    ));
    ensure!(second.call_function(appended, &[]).is_err());
    Ok(())
}

fn missing_export() -> Result<()> {
    let provider = Prepared::new()?;
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let plugin = unsafe { provider.compile(&guest) }?;
    let linked = provider.relink(std::slice::from_ref(&plugin))?;
    let mut instance = JsInstance::instantiate(&linked, r#"[""]"#)?;
    ensure!(
        instance.function("missing").is_err(),
        "expected missing export error"
    );
    ensure!(
        instance.function("memory").is_err(),
        "expected invalid export error"
    );
    instance.function("swc_provider_host_input_alloc")?;
    // SAFETY: this is the freshly linked test fixture with its options import.
    let instance = instantiation(unsafe { TrustedInstance::new(instance) })?;
    let arena = Allocator::new();
    let ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "")?;
    ensure!(
        instance.transform(1, &handle).is_err(),
        "unexpected second transform"
    );
    instance.transform(0, &handle)?;
    Ok(())
}

fn export_ast_checks_host_source() -> Result<()> {
    let provider = Prepared::new()?;
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let plugin = unsafe { provider.compile(&guest) }?;
    let instance = instantiate(&provider, std::slice::from_ref(&plugin), &[""])?;
    let arena = Allocator::new();
    let mut first = AstCtx::new("first", &arena);
    first.with_mut(|ast| {
        let program = ast.program(DUMMY_SP, SubRange::empty(), SubRange::empty(), None);
        ast.set_root_program(program);
    });
    let mut second = AstCtx::new("second", &arena);
    second.with_mut(|ast| {
        let program = ast.program(DUMMY_SP, SubRange::empty(), SubRange::empty(), None);
        ast.set_root_program(program);
    });
    let handle = instance.import_ast(&first, "")?;
    assert!(instance.export_ast(&mut second, &handle).is_err());
    Ok(())
}

fn replacement_guest(same_source: bool) -> Vec<u8> {
    let (source_import, extra_local, source_args) = if same_source {
        (
            r#"(import "swc_ast" "swc_provider_ast_source" (func $source (param i32) (result i64)))"#,
            "(local $source i64)",
            r#"local.get $ast call $source local.set $source
            local.get $source i32.wrap_i64
            local.get $source i64.const 32 i64.shr_u i32.wrap_i64"#,
        )
    } else {
        (
            "",
            "",
            r#"(i32.add (global.get $base) (i32.const 8)) i32.const 5"#,
        )
    };
    let wat = format!(
        r#"
        {source_import}
        (import "swc_ast" "swc_provider_input_split" (func $enter (param i32) (result i64)))
        (import "swc_ast" "swc_provider_ast_ctx_new" (func $new (param i32 i32 i32) (result i32)))
        (import "swc_ast" "swc_provider_ast_new_program" (func $program (param i32 i64) (result i32)))
        (import "swc_ast" "swc_provider_ast_set_root" (func $set_root (param i32 i32)))
        (import "swc_ast" "swc_provider_ast_ctx_adopt_replacement" (func $adopt (param i32 i32)))
        (data (i32.add (global.get $base) (i32.const 8)) "input")
        (func (export "swc_guest_transform") (param $input i32)
            (local $packed i64) (local $ast i32) (local $arena i32)
            (local $new_ast i32) (local $root i32) {extra_local}
            local.get $input call $enter local.set $packed
            local.get $packed i32.wrap_i64 local.set $ast
            local.get $packed i64.const 32 i64.shr_u i32.wrap_i64 local.set $arena
            {source_args}
            local.get $arena call $new local.set $new_ast
            local.get $new_ast i64.const 0 call $program local.set $root
            local.get $new_ast local.get $root call $set_root
            local.get $input local.get $new_ast call $adopt)"#
    );
    pic(&wat, (13, 0), (0, 0))
}

fn replacement_source_address() -> Result<()> {
    let provider = Prepared::new()?;
    let same = replacement_guest(true);
    let different = replacement_guest(false);
    // SAFETY: The fixtures only replace the AST with a valid program.
    let same = unsafe { provider.compile(&same) }?;
    let different = unsafe { provider.compile(&different) }?;
    let arena = Allocator::new();
    let mut ast = AstCtx::new("input", &arena);
    ast.with_mut(|ast| {
        let program = ast.program(DUMMY_SP, SubRange::empty(), SubRange::empty(), None);
        ast.set_root_program(program);
    });

    let instance = instantiate(&provider, std::slice::from_ref(&same), &[""])?;
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(0, &handle)?;
    instance.export_ast(&mut ast, &handle)?;
    assert_eq!(ast.source(), "input");

    let instance = instantiate(&provider, std::slice::from_ref(&different), &[""])?;
    let handle = instance.import_ast(&ast, "")?;
    instance.transform(0, &handle)?;
    assert!(instance.export_ast(&mut ast, &handle).is_err());
    Ok(())
}

fn metadata_diagnostics_guest() -> Vec<u8> {
    let json = r#"{"severity":"Warning","message":"hello","span":{"start":0,"end":1},"help":"fix it","labels":[{"span":{"start":2,"end":3},"message":"label"}]}"#;
    let escaped = json.replace('"', "\\\"");
    let wat = format!(
        r#"
        (import "swc_ast" "swc_provider_input_split" (func $enter (param i32) (result i64)))
        (import "swc_ast" "swc_provider_metadata_get_filename" (func $filename (param i32) (result i64)))
        (import "swc_ast" "swc_provider_diagnostic_push" (func $push (param i32 i64)))
        (data (i32.add (global.get $base) (i32.const 8)) "{escaped}")
        (func (export "swc_guest_transform") (param $ast i32)
            (local $meta i64) (local $ptr i32)
            local.get $ast call $enter drop
            local.get $ast call $filename local.set $meta
            local.get $meta i64.const 32 i64.shr_u i32.wrap_i64 i32.const 8 i32.ne if unreachable end
            local.get $meta i32.wrap_i64 local.set $ptr
            local.get $ptr i32.load8_u i32.const 104 i32.ne if unreachable end
            local.get $ptr i32.load8_u offset=7 i32.const 115 i32.ne if unreachable end
            local.get $ast
            (i64.extend_i32_u (i32.add (global.get $base) (i32.const 8)))
            i64.const {len} i64.const 32 i64.shl i64.or
            call $push)"#,
        len = json.len()
    );
    pic(&wat, (8 + json.len() as u32, 0), (0, 0))
}

fn metadata_and_diagnostics() -> Result<()> {
    let provider = Prepared::new()?;
    let guest = metadata_diagnostics_guest();
    // SAFETY: The fixture reads metadata and emits one diagnostic.
    let plugin = unsafe { provider.compile(&guest) }?;
    let instance = instantiate(&provider, std::slice::from_ref(&plugin), &[""])?;
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "hello.js")?;
    let expected = Diagnostic {
        severity: Severity::Warning,
        message: "hello".into(),
        span: Span::new(0, 1),
        help: Some("fix it".into()),
        labels: vec![Label {
            span: Span::new(2, 3),
            message: "label".into(),
        }],
    };
    assert_eq!(instance.transform(0, &handle)?, vec![expected.clone()]);
    assert_eq!(instance.transform(0, &handle)?, vec![expected]);
    instance.export_ast(&mut ast, &handle)?;
    Ok(())
}
