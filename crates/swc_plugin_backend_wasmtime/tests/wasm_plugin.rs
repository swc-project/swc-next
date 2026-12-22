use std::{
    fs,
    sync::{
        Barrier,
        atomic::{AtomicUsize, Ordering},
    },
};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{
    AstCtx, DUMMY_SP, Diagnostic, Label, Lang, Severity, SourceType, Span, SubRange,
};
use swc_next_plugin_backend_wasmtime::{WasmPlugin, WasmPluginRuntime, WasmtimeRuntime};
use swc_next_plugin_runtime::Runtime as _;
use wasm_encoder::{CustomSection, Encode, Section};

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

#[test]
fn transform_plugins() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let first = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    let second = metadata_guest(Lang::Ts, SourceType::Script, Lang::Jsx);
    // SAFETY: The fixtures only change valid program metadata and use a private cache.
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

#[test]
fn plugin_options() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let first = options_guest(b'A', SourceType::Script, Lang::Ts);
    let second = options_guest(b'B', SourceType::Module, Lang::Jsx);
    // SAFETY: The fixtures and temporary cache are trusted.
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
    // SAFETY: The fixture and temporary cache are trusted.
    let wrong = unsafe { runtime.compile(&wrong) }.unwrap();
    let (instance, plugins) = runtime
        .instantiation(std::slice::from_ref(&wrong), vec!["C".into()])
        .unwrap();
    let arena = Allocator::new();
    let ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "").unwrap();
    assert!(instance.transform(&plugins[0], &handle).is_err());
}

#[test]
fn multiple_asts() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata and uses a private cache.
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

#[test]
fn export_ast_checks_host_source() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata and uses a private cache.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    let (instance, _) = runtime
        .instantiation(std::slice::from_ref(&plugin), vec![String::new()])
        .unwrap();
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
    let handle = instance.import_ast(&first, "").unwrap();
    assert!(instance.export_ast(&mut second, &handle).is_err());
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

#[test]
fn replacement_source_address() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let same = replacement_guest(true);
    let different = replacement_guest(false);
    // SAFETY: The fixtures only replace the AST with a valid program and use a private cache.
    let same = unsafe { runtime.compile(&same) }.unwrap();
    let different = unsafe { runtime.compile(&different) }.unwrap();
    let arena = Allocator::new();
    let mut ast = AstCtx::new("input", &arena);
    ast.with_mut(|ast| {
        let program = ast.program(DUMMY_SP, SubRange::empty(), SubRange::empty(), None);
        ast.set_root_program(program);
    });

    let (instance, plugins) = runtime
        .instantiation(std::slice::from_ref(&same), vec![String::new()])
        .unwrap();
    let handle = instance.import_ast(&ast, "").unwrap();
    instance.transform(&plugins[0], &handle).unwrap();
    instance.export_ast(&mut ast, &handle).unwrap();
    assert_eq!(ast.source(), "input");

    let (instance, plugins) = runtime
        .instantiation(std::slice::from_ref(&different), vec![String::new()])
        .unwrap();
    let handle = instance.import_ast(&ast, "").unwrap();
    instance.transform(&plugins[0], &handle).unwrap();
    assert!(instance.export_ast(&mut ast, &handle).is_err());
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

#[test]
fn metadata_and_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let guest = metadata_diagnostics_guest();
    // SAFETY: The fixture reads metadata and emits one diagnostic using a private cache.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    let (instance, plugins) = runtime
        .instantiation(std::slice::from_ref(&plugin), vec![String::new()])
        .unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.import_ast(&ast, "hello.js").unwrap();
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
    assert_eq!(
        instance.transform(&plugins[0], &handle).unwrap(),
        vec![expected.clone()]
    );
    assert_eq!(
        instance.transform(&plugins[0], &handle).unwrap(),
        vec![expected]
    );
    instance.export_ast(&mut ast, &handle).unwrap();
}

#[test]
fn parallel_transform() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<WasmPluginRuntime>();
    assert_send_sync::<WasmPlugin>();

    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata and uses a private cache.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            let runtime = &runtime;
            let plugin = &plugin;
            scope.spawn(move || {
                let (instance, plugins) = runtime
                    .instantiation(std::slice::from_ref(plugin), vec![String::new()])
                    .unwrap();
                let arena = Allocator::new();
                let mut ast = empty_ast(&arena);
                let handle = instance.import_ast(&ast, "").unwrap();
                instance.transform(&plugins[0], &handle).unwrap();
                instance.export_ast(&mut ast, &handle).unwrap();
                assert_eq!(ast.lang(), Lang::Ts);
            });
        }
    });
}

#[test]
fn worker_recovery() {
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
    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    // SAFETY: The fixtures only change valid program metadata and use a private cache.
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
    assert!(instance.export_ast(&mut ast, &handle).is_err());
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

#[test]
fn grows_shared_memory() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let wat = "(func (export \"swc_guest_transform\") (param i32))";
    let large = pic_pages(wat, 32, (0, 0), (0, 0));
    // SAFETY: The fixture and temporary cache are trusted.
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

#[test]
fn relocation() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let two = relocation_guest(2);
    let three = relocation_guest(3);
    // SAFETY: The test uses its own plugins and private cache.
    let two_plugin = unsafe { runtime.compile(&two) }.unwrap();
    let three_plugin = unsafe { runtime.compile(&three) }.unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&runtime, &two_plugin, &mut ast);
    run_plugin(&runtime, &three_plugin, &mut ast);
}

#[test]
fn shared_allocator() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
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
    // SAFETY: The fixture and temporary cache are trusted.
    let plugin = unsafe { runtime.compile(&wasm) }.unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&runtime, &plugin, &mut ast);
}

#[test]
fn plugin_reuse_across_runtimes() {
    let dir = tempfile::tempdir().unwrap();
    let original = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let other = WasmPluginRuntime::new(Some(dir.path())).unwrap();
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

#[test]
fn compiled_cache_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);

    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    // SAFETY: The fixture and temporary cache are trusted.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&runtime, &plugin, &mut ast);
    drop(runtime);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);

    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    // SAFETY: The fixture and temporary cache are trusted.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&runtime, &plugin, &mut ast);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn damaged_compiled_cache_is_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    // SAFETY: The fixture and temporary cache are trusted.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&runtime, &plugin, &mut ast);
    drop(runtime);

    let entry = fs::read_dir(dir.path()).unwrap().next().unwrap().unwrap();
    let mut bytes = fs::read(entry.path()).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(entry.path(), bytes).unwrap();

    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    // SAFETY: The fixture and temporary cache are trusted.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    run_plugin(&runtime, &plugin, &mut ast);
}

#[test]
fn cache_keys_distinguish_guests() {
    let dir = tempfile::tempdir().unwrap();
    let first = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    let second = metadata_guest(Lang::Ts, SourceType::Script, Lang::Jsx);
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    // SAFETY: The fixtures and temporary cache are trusted.
    let first = unsafe { runtime.compile(&first) }.unwrap();
    // SAFETY: The fixtures and temporary cache are trusted.
    let second = unsafe { runtime.compile(&second) }.unwrap();
    run_plugin(&runtime, &first, &mut ast);
    run_plugin(&runtime, &second, &mut ast);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

fn minimal_linked_module() -> Box<[u8]> {
    wat::parse_str(r#"(module (memory (export "memory") 1))"#)
        .unwrap()
        .into_boxed_slice()
}

#[test]
fn cache_skips_relink() {
    let dir = tempfile::tempdir().unwrap();
    let compiler = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let plugin = unsafe { compiler.compile(&guest) }.unwrap();
    let runtime = WasmtimeRuntime::new(Some(dir.path())).unwrap();
    let provider_hash = [7u8; 32];
    let wasm = minimal_linked_module();
    let calls = AtomicUsize::new(0);
    runtime
        .load_plugins(
            std::slice::from_ref(&plugin),
            &provider_hash,
            (),
            Vec::new(),
            |_| {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(wasm.clone())
            },
        )
        .unwrap();
    runtime
        .load_plugins(
            std::slice::from_ref(&plugin),
            &provider_hash,
            (),
            Vec::new(),
            |_| panic!("relink called on in-memory cache hit"),
        )
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let runtime = WasmtimeRuntime::new(Some(dir.path())).unwrap();
    runtime
        .load_plugins(
            std::slice::from_ref(&plugin),
            &provider_hash,
            (),
            Vec::new(),
            |_| panic!("relink called on disk cache hit"),
        )
        .unwrap();
}

#[test]
fn concurrent_same_key_compiles_once() {
    let dir = tempfile::tempdir().unwrap();
    let compiler = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixture only changes valid program metadata.
    let plugin = unsafe { compiler.compile(&guest) }.unwrap();
    let runtime = WasmtimeRuntime::new(Some(dir.path())).unwrap();
    let provider_hash = [9u8; 32];
    let wasm = minimal_linked_module();
    let calls = AtomicUsize::new(0);
    let barrier = Barrier::new(4);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            let runtime = &runtime;
            let plugin = &plugin;
            let wasm = &wasm;
            let calls = &calls;
            let barrier = &barrier;
            scope.spawn(move || {
                barrier.wait();
                runtime
                    .load_plugins(
                        std::slice::from_ref(plugin),
                        &provider_hash,
                        (),
                        Vec::new(),
                        |_| {
                            calls.fetch_add(1, Ordering::SeqCst);
                            std::thread::sleep(std::time::Duration::from_millis(50));
                            Ok((*wasm).clone())
                        },
                    )
                    .unwrap();
            });
        }
    });
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn constructor_reads_options() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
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
