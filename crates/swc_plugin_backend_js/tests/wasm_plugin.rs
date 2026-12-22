#![cfg(all(target_arch = "wasm32", target_os = "unknown"))]

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{AstCtx, DUMMY_SP, Lang, SourceType, SubRange};
use swc_next_plugin_backend_js::{JsRuntime, WasmPlugin, WasmPluginRuntime};
use swc_next_plugin_runtime::Runtime as _;
use wasm_bindgen_test::*;
use wasm_encoder::{CustomSection, Encode, Section};

wasm_bindgen_test_configure!(run_in_browser);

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

fn run_plugin(runtime: &WasmPluginRuntime, plugin: &WasmPlugin, ast: &mut AstCtx<'_>) {
    let (instance, plugins) = runtime
        .instantiation(std::slice::from_ref(plugin), vec![String::new()])
        .unwrap();
    let handle = instance.import_ast(ast, "").unwrap();
    instance.transform(&plugins[0], &handle).unwrap();
    instance.export_ast(ast, &handle).unwrap();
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

#[wasm_bindgen_test]
fn transform_plugins() {
    let runtime = WasmPluginRuntime::new().unwrap();
    let first = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    let second = metadata_guest(Lang::Ts, SourceType::Script, Lang::Jsx);
    // SAFETY: The fixtures only change valid program metadata.
    let first = unsafe { runtime.compile(&first) }.unwrap();
    let second = unsafe { runtime.compile(&second) }.unwrap();
    let (instance, plugins) = runtime
        .instantiation(&[first, second], vec![String::new(); 2])
        .unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "").unwrap();
    instance.transform(&plugins[0], &handle).unwrap();
    instance.transform(&plugins[1], &handle).unwrap();
    instance.export_ast(&mut ast, &handle).unwrap();
    assert_eq!(ast.source_type(), SourceType::Script);
    assert_eq!(ast.lang(), Lang::Jsx);
}

#[wasm_bindgen_test]
fn plugin_options() {
    let runtime = WasmPluginRuntime::new().unwrap();
    let first = options_guest(b'A', SourceType::Script, Lang::Ts);
    let second = options_guest(b'B', SourceType::Module, Lang::Jsx);
    // SAFETY: The fixtures only change valid program metadata.
    let first = unsafe { runtime.compile(&first) }.unwrap();
    let second = unsafe { runtime.compile(&second) }.unwrap();
    let (instance, plugins) = runtime
        .instantiation(&[first, second], vec!["A".into(), "B".into()])
        .unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "").unwrap();
    instance.transform(&plugins[0], &handle).unwrap();
    instance.transform(&plugins[1], &handle).unwrap();
    instance.export_ast(&mut ast, &handle).unwrap();
    assert_eq!(ast.source_type(), SourceType::Module);
    assert_eq!(ast.lang(), Lang::Jsx);

    let wrong = options_guest(b'A', SourceType::Script, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let wrong = unsafe { runtime.compile(&wrong) }.unwrap();
    let (instance, plugins) = runtime
        .instantiation(std::slice::from_ref(&wrong), vec!["C".into()])
        .unwrap();
    let arena = Allocator::new();
    let ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "").unwrap();
    assert!(instance.transform(&plugins[0], &handle).is_err());
}

#[wasm_bindgen_test]
fn multiple_asts() {
    let runtime = WasmPluginRuntime::new().unwrap();
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    let (instance, plugins) = runtime
        .instantiation(std::slice::from_ref(&plugin), vec![String::new()])
        .unwrap();
    let first_arena = Allocator::new();
    let second_arena = Allocator::new();
    let mut first = empty_ast(&first_arena);
    let mut second = empty_ast(&second_arena);
    let first_handle = instance.import_ast(&first, "").unwrap();
    let second_handle = instance.import_ast(&second, "").unwrap();
    instance.transform(&plugins[0], &first_handle).unwrap();
    instance.transform(&plugins[0], &second_handle).unwrap();
    instance.export_ast(&mut first, &first_handle).unwrap();
    instance.export_ast(&mut second, &second_handle).unwrap();
    assert_eq!(first.lang(), Lang::Ts);
    assert_eq!(second.lang(), Lang::Ts);
    let (other, _) = runtime
        .instantiation(std::slice::from_ref(&plugin), vec![String::new()])
        .unwrap();
    assert!(other.transform(&plugins[0], &first_handle).is_err());
    let other_arena = Allocator::new();
    let other_ast = empty_ast(&other_arena);
    let other_handle = other.import_ast(&other_ast, "").unwrap();
    assert!(other.transform(&plugins[0], &other_handle).is_err());
}

#[wasm_bindgen_test]
fn instance_recovery() {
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
    let runtime = WasmPluginRuntime::new().unwrap();
    // SAFETY: The fixtures only change valid program metadata.
    let change = unsafe { runtime.compile(&change_wasm) }.unwrap();
    let fail_once_reused = unsafe { runtime.compile(&fail_once_wasm) }.unwrap();
    let plugins = [change, fail_once_reused];
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let (instance, instantiated) = runtime
        .instantiation(&plugins, vec![String::new(); 2])
        .unwrap();
    let handle = instance.import_ast(&ast, "").unwrap();
    instance.transform(&instantiated[0], &handle).unwrap();
    instance.transform(&instantiated[1], &handle).unwrap();
    instance.export_ast(&mut ast, &handle).unwrap();
    assert_eq!(ast.lang(), Lang::Ts);

    ast.with_mut(|ast| ast.set_source_metadata(SourceType::Script, Lang::Js));
    let handle = instance.import_ast(&ast, "").unwrap();
    instance.transform(&instantiated[0], &handle).unwrap();
    assert!(instance.transform(&instantiated[1], &handle).is_err());
    assert_eq!(ast.lang(), Lang::Js);

    let (instance, instantiated) = runtime
        .instantiation(&plugins, vec![String::new(); 2])
        .unwrap();
    let handle = instance.import_ast(&ast, "").unwrap();
    instance.transform(&instantiated[0], &handle).unwrap();
    instance.transform(&instantiated[1], &handle).unwrap();
    instance.export_ast(&mut ast, &handle).unwrap();
    assert_eq!(ast.lang(), Lang::Ts);
}

#[wasm_bindgen_test]
fn grows_shared_memory() {
    let runtime = WasmPluginRuntime::new().unwrap();
    let wat = "(func (export \"swc_guest_transform\") (param i32))";
    let large = pic_pages(wat, 32, (0, 0), (0, 0));
    // SAFETY: The fixture is trusted.
    let plugin = unsafe { runtime.compile(&large) }.unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&runtime, &plugin, &mut ast);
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

#[wasm_bindgen_test]
fn relocation() {
    let runtime = WasmPluginRuntime::new().unwrap();
    let two = relocation_guest(2);
    let three = relocation_guest(3);
    // SAFETY: The test uses its own plugins.
    let two_plugin = unsafe { runtime.compile(&two) }.unwrap();
    let three_plugin = unsafe { runtime.compile(&three) }.unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&runtime, &two_plugin, &mut ast);
    run_plugin(&runtime, &three_plugin, &mut ast);
}

#[wasm_bindgen_test]
fn shared_allocator() {
    let runtime = WasmPluginRuntime::new().unwrap();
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
    let plugin = unsafe { runtime.compile(&wasm) }.unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&runtime, &plugin, &mut ast);
}

#[wasm_bindgen_test]
fn plugin_reuse_across_runtimes() {
    let original = WasmPluginRuntime::new().unwrap();
    let other = WasmPluginRuntime::new().unwrap();
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let plugin = unsafe { original.compile(&guest) }.unwrap();
    let (instance, plugins) = other
        .instantiation(std::slice::from_ref(&plugin), vec![String::new()])
        .unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "").unwrap();
    instance.transform(&plugins[0], &handle).unwrap();
    instance.export_ast(&mut ast, &handle).unwrap();
    assert_eq!(ast.lang(), Lang::Ts);
}

#[wasm_bindgen_test]
fn relink_each_instantiation() {
    let runtime = WasmPluginRuntime::new().unwrap();
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    let runtime = JsRuntime::new();
    let wasm = wat::parse_str(r#"(module (memory (export "memory") 1))"#).unwrap();
    let calls = std::cell::Cell::new(0);
    let provider_hash = [5u8; 32];
    for _ in 0..2 {
        runtime
            .load_plugins(
                std::slice::from_ref(&plugin),
                &provider_hash,
                (),
                Vec::new(),
                |plugins| {
                    assert_eq!(plugins.len(), 1);
                    calls.set(calls.get() + 1);
                    Ok(wasm.clone().into_boxed_slice())
                },
            )
            .unwrap();
    }
    assert_eq!(calls.get(), 2);
}

#[wasm_bindgen_test]
fn constructor_reads_options() {
    let runtime = WasmPluginRuntime::new().unwrap();
    let guest = options_constructor_guest(b'A');
    // SAFETY: The fixture only reads its configured options in a constructor.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    let (instance, plugins) = runtime
        .instantiation(std::slice::from_ref(&plugin), vec!["A".into()])
        .unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "").unwrap();
    instance.transform(&plugins[0], &handle).unwrap();
    instance.export_ast(&mut ast, &handle).unwrap();
}
