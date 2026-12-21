use std::{
    fs,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{AstCtx, DUMMY_SP, Lang, SourceType, SubRange};
use wasm_encoder::{CustomSection, Encode, Section};
use wasmtime::{Engine, Module};

use super::super::{WasmPlugin, WasmPluginRuntime, cache::Cache};
use super::*;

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

#[test]
fn layout() {
    let oversized = pic("", (u32::MAX, 0), (0, 0));
    assert!(SideModule::read_header(&oversized).is_err());

    let bytes = pic(r#"(data (global.get $base) "ab")"#, (1, 0), (0, 0));
    let mut layout = SideModule::read_header(&bytes).unwrap();
    assert!(ModuleInfo::read(&bytes, Some(&mut layout)).is_err());
}

fn provider_bytes() -> Vec<u8> {
    // A small main module with a normal heap, stack, and an existing function pointer.
    wat::parse_str(r#"(module
        (memory 16) (global i32 (i32.const 0))
        (global $sp (export "__stack_pointer") (mut i32) (i32.const 64))
        (global $heap (mut i32) (i32.const 256))
        (data (i32.const 64) "\2a")
        (table 2 2 funcref) (func $top (result i32) global.get $sp) (elem (i32.const 1) $top)
        (func (export "swc_provider_host_abi_version") (result i64) i64.const 1)
        (func (export "swc_provider_host_alloc_descriptor") (result i32) i32.const 48)
        (func (export "swc_provider_host_prepare_input")
            (param $out i32) (param $nodes i32) (param $extra i32) (param $source i32)
            (param $strings i32) (param $comments i32) (param $root i32) (param $flags i32)
            (result i64)
            local.get $root i64.extend_i32_u i64.const 12 i64.const 32 i64.shl i64.or)
        (func (export "swc_provider_host_describe_output") (param i32 i32) local.get 1 local.get 0 i32.store)
        (func (export "swc_provider_ast_ctx_drop") (param i32))
        (func (export "ast_get") (param i32) (result i32) local.get 0 i32.load)
        (global $counter (mut i32) (i32.const 0))
        (func $tick (result i32) global.get $counter i32.const 1 i32.add global.set $counter global.get $counter)
        (func $twice (param i32) (result i32) local.get 0 i32.const 2 i32.mul)
        (func (export "ast_step") (param i32) (result i32) local.get 0 call $twice call $tick i32.add)
        (func $alloc (export "swc_provider_heap_alloc") (param $size i32) (param $align i32) (result i32) (local $p i32)
            global.get $heap local.get $align i32.const 1 i32.sub i32.add i32.const 0 local.get $align i32.sub i32.and local.tee $p
            local.get $size i32.add global.set $heap
            local.get $p i32.const 255 local.get $size memory.fill local.get $p)
        (func (export "swc_provider_heap_dealloc") (param i32 i32 i32)
            local.get 0 i32.const 0 local.get 1 memory.fill)
        (func (export "swc_provider_heap_realloc") (param i32 i32 i32 i32) (result i32) (local $p i32)
            local.get 3 local.get 2 call $alloc local.tee $p local.get 0 local.get 1 memory.copy local.get $p))"#).unwrap()
}

fn prepared(bytes: &[u8]) -> Prepared {
    prepare(Box::leak(bytes.to_vec().into_boxed_slice())).unwrap()
}

fn runtime(provider: &[u8], cache_dir: &Path) -> WasmPluginRuntime {
    WasmPluginRuntime::build(
        prepared(provider),
        Sha256::digest(provider).into(),
        Some(cache_dir),
    )
    .unwrap()
}

fn link_plugins(runtime: &WasmPluginRuntime, plugins: &[&[u8]]) -> anyhow::Result<Vec<u8>> {
    link(&runtime.provider, plugins).map_err(Into::into)
}

fn guest() -> Vec<u8> {
    let gets = "local.get 0 call $get drop\n".repeat(32);
    pic(
        &format!(
            r#"
        (import "swc_ast" "ast_get" (func $get (param i32) (result i32)))
        (func (export "swc_guest_transform") (param i32 i32) (result i32)
            {gets} local.get 0 call $get local.get 1 i32.add)"#
        ),
        (0, 0),
        (0, 0),
    )
}

fn run_plugins(runtime: &WasmPluginRuntime, plugins: &[&WasmPlugin], input: u32) -> u32 {
    let options = vec![String::new(); plugins.len()];
    run_plugins_with_options(runtime, plugins, options, input)
}

fn run_plugins_with_options(
    runtime: &WasmPluginRuntime,
    plugins: &[&WasmPlugin],
    options: Vec<String>,
    input: u32,
) -> u32 {
    let plugins = plugins
        .iter()
        .map(|plugin| (*plugin).clone())
        .collect::<Vec<_>>();
    let mut instance = runtime.instantiation(&plugins, options).unwrap();
    let inner = instance.inner.get_mut();
    let handles = inner
        .reserve
        .call(
            &mut inner.store,
            (inner.descriptor, 0, 0, 0, 0, 0, input, 0),
        )
        .unwrap();
    let mut handle = handles as u32;
    let arena = (handles >> 32) as u32;
    for (_, transform) in &inner.transforms {
        handle = transform.call(&mut inner.store, (handle, arena)).unwrap();
    }
    inner
        .describe
        .call(&mut inner.store, (handle, inner.descriptor))
        .unwrap();
    assert_eq!(
        &inner.memory.data(&inner.store)[48..52],
        &handle.to_le_bytes()
    );
    handle
}

fn empty_ast<'a>(arena: &'a Allocator) -> AstCtx<'a> {
    let mut ast = AstCtx::new("", arena);
    ast.with_mut(|ast| {
        let program = ast.program(DUMMY_SP, SubRange::empty(), SubRange::empty(), None);
        ast.set_root_program(program);
    });
    ast
}

fn assert_host_import(module: &Module) {
    let imports = module.imports().collect::<Vec<_>>();
    assert_eq!(imports.len(), 1);
    assert_eq!(imports[0].module(), "env");
    assert_eq!(imports[0].name(), "swc_plugin_get_options");
}

#[test]
fn linking() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = runtime(&provider_bytes(), dir.path());
    let guest = guest();
    let artifact = link_plugins(&runtime, &[&guest, &guest]).unwrap();
    let module = Module::from_binary(&Engine::default(), &artifact).unwrap();
    assert_host_import(&module);
    assert!(module.get_export("swc_guest_transform_0").is_some());
    assert!(module.get_export("swc_guest_transform_1").is_some());
    // SAFETY: The fixtures and temporary cache are trusted.
    let compiled = unsafe { runtime.compile(&guest) }.unwrap();
    assert_eq!(run_plugins(&runtime, &[&compiled], 64), 54);
    // SAFETY: The fixture and temporary cache are trusted.
    assert!(unsafe { runtime.compile(&provider_bytes()) }.is_err());
    assert!(link_plugins(&runtime, &[&provider_bytes()]).is_err());
    assert!(link_plugins(&runtime, &[]).is_err());
    assert!(runtime.instantiation(&[], vec![]).is_err());
}

fn options_guest(expected: u8) -> Vec<u8> {
    pic(
        &format!(
            r#"
        (import "env" "swc_plugin_get_options" (func $options (param i32) (result i64)))
        (func (export "swc_guest_transform") (param i32 i32) (result i32)
            (local $packed i64) (local $p i32) (local $len i32)
            i32.const 99 call $options local.set $packed
            local.get $packed i32.wrap_i64 local.set $p
            local.get $packed i64.const 32 i64.shr_u i32.wrap_i64 local.set $len
            local.get $len i32.const 1 i32.ne if unreachable end
            local.get $p i32.load8_u i32.const {expected} i32.ne if unreachable end
            local.get 0)"#
        ),
        (0, 0),
        (0, 0),
    )
}

#[test]
fn plugin_options() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = runtime(&provider_bytes(), dir.path());
    let first = options_guest(b'A');
    let second = options_guest(b'B');
    // SAFETY: The fixtures and temporary cache are trusted.
    let first = unsafe { runtime.compile(&first) }.unwrap();
    let second = unsafe { runtime.compile(&second) }.unwrap();
    let options = vec!["A".into(), "B".into()];
    assert_eq!(
        run_plugins_with_options(&runtime, &[&first, &second], options, 64),
        64
    );

    let wrong = options_guest(b'A');
    // SAFETY: The fixture and temporary cache are trusted.
    let wrong = unsafe { runtime.compile(&wrong) }.unwrap();
    let mut instance = runtime
        .instantiation(std::slice::from_ref(&wrong), vec!["C".into()])
        .unwrap();
    let inner = instance.inner.get_mut();
    let handles = inner
        .reserve
        .call(&mut inner.store, (inner.descriptor, 0, 0, 0, 0, 0, 64, 0))
        .unwrap();
    let handle = handles as u32;
    let arena = (handles >> 32) as u32;
    let transform = inner.transforms[0].1.clone();
    assert!(transform.call(&mut inner.store, (handle, arena)).is_err());
}

#[test]
fn provider_callees() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = runtime(&provider_bytes(), dir.path());
    let step_wat = "(import \"swc_ast\" \"ast_step\" (func $step (param i32) (result i32)))\n(func (export \"swc_guest_transform\") (param i32 i32) (result i32) local.get 0 call $step)";
    let step = pic(step_wat, (0, 0), (0, 0));
    let artifact = link_plugins(&runtime, &[&step, &step]).unwrap();
    let module = Module::from_binary(&Engine::default(), &artifact).unwrap();
    // All provider callees are linked into the single module.
    assert_host_import(&module);
    // SAFETY: The fixtures and temporary cache are trusted.
    let chain = [&step, &step, &step].map(|wasm| unsafe { runtime.compile(wasm) }.unwrap());
    let chain = chain.iter().collect::<Vec<_>>();
    assert_eq!(run_plugins(&runtime, &chain, 1), 19);
}

#[test]
fn provider_compatibility() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = provider_bytes();
    let original = runtime(&bytes, dir.path());
    let mut different_build = bytes;
    CustomSection {
        name: "build".into(),
        data: (&b"different"[..]).into(),
    }
    .append_to(&mut different_build);
    let other = runtime(&different_build, dir.path());
    let guest = guest();
    let plugin = unsafe { original.compile(&guest) }.unwrap();
    assert!(other.instantiation(&[plugin], vec![String::new()]).is_err());
}

#[test]
fn shared_allocator() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = runtime(&provider_bytes(), dir.path());
    let first_wat = "(import \"swc_ast\" \"swc_provider_heap_alloc\" (func $alloc (param i32 i32) (result i32)))\n(func (export \"swc_guest_transform\") (param i32 i32) (result i32) (local $p i32) i32.const 4 i32.const 4 call $alloc local.tee $p local.get 0 i32.store local.get $p)";
    let first = pic(first_wat, (0, 0), (0, 0));
    let later_wat = "(import \"swc_ast\" \"swc_provider_heap_alloc\" (func $alloc (param i32 i32) (result i32)))\n(import \"swc_ast\" \"swc_provider_heap_realloc\" (func $realloc (param i32 i32 i32 i32) (result i32)))\n(import \"swc_ast\" \"swc_provider_heap_dealloc\" (func $free (param i32 i32 i32)))\n(func (export \"swc_guest_transform\") (param i32 i32) (result i32) (local $p i32) i32.const 8 i32.const 4 call $alloc i32.const 8 i32.const 4 call $free local.get 0 i32.const 4 i32.const 4 i32.const 8 call $realloc local.tee $p i32.load local.get $p i32.const 8 i32.const 4 call $free)";
    let later = pic(later_wat, (0, 0), (0, 0));
    let artifact = link_plugins(&runtime, &[&first, &later]).unwrap();
    let module = Module::from_binary(&Engine::default(), &artifact).unwrap();
    assert_host_import(&module);
    // SAFETY: The fixtures and temporary cache are trusted.
    let compiled = [&first, &later].map(|wasm| unsafe { runtime.compile(wasm) }.unwrap());
    let compiled = compiled.iter().collect::<Vec<_>>();
    assert_eq!(run_plugins(&runtime, &compiled, 37), 37);
}

#[test]
fn grows_shared_memory() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = runtime(&provider_bytes(), dir.path());
    let wat = "(func (export \"swc_guest_transform\") (param i32 i32) (result i32) local.get 0)";
    let large = pic_pages(wat, 32, (0, 0), (0, 0));
    // SAFETY: The fixture and temporary cache are trusted.
    let compiled = [&large].map(|wasm| unsafe { runtime.compile(wasm) }.unwrap());
    let compiled = compiled.iter().collect::<Vec<_>>();
    assert_eq!(run_plugins(&runtime, &compiled, 7), 7);
    // A plugin grows the shared memory before instantiation.
    let guest = guest();
    // SAFETY: The fixtures and temporary cache are trusted.
    let compiled = [&guest, &large].map(|wasm| unsafe { runtime.compile(wasm) }.unwrap());
    let compiled = compiled.iter().collect::<Vec<_>>();
    assert_eq!(run_plugins(&runtime, &compiled, 64), 54);
}

fn digit(value: u8) -> Vec<u8> {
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
        (func (export "swc_guest_transform") (param i32 i32) (result i32)
            global.get $base i32.load offset=12 i32.const 1 i32.ne if unreachable end
            local.get 1 i32.const 12 i32.ne if unreachable end
            global.get $base i32.const 63 i32.and if unreachable end
            global.get $sp i32.const 16 i32.sub global.set $sp
            i32.const 1 call_indirect (type $read) i32.const 48 i32.ne if unreachable end
            global.get $sp i32.const 16 i32.add global.set $sp
            local.get 0 i32.const 10 i32.mul global.get $table call_indirect (type $read) i32.add)"#
        ),
        (65540, 6),
        (1, 2),
    )
}

#[test]
fn relocation() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = runtime(&provider_bytes(), dir.path());
    let two = digit(2);
    let three = digit(3);
    // SAFETY: The test uses its own provider, plugins and private cache.
    let two_plugin = unsafe { runtime.compile(&two) }.unwrap();
    let three_plugin = unsafe { runtime.compile(&three) }.unwrap();
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    assert_eq!(run_plugins(&runtime, &[&two_plugin, &three_plugin], 1), 123);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);

    let cached = unsafe { runtime.compile(&two) }.unwrap();
    assert_eq!(run_plugins(&runtime, &[&cached, &three_plugin], 1), 123);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);

    assert_eq!(run_plugins(&runtime, &[&three_plugin, &two_plugin], 1), 132);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);

    let repeated = [&two_plugin, &three_plugin, &three_plugin];
    assert_eq!(run_plugins(&runtime, &repeated, 1), 1233);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);

    let four = digit(4);
    let four_plugin = unsafe { runtime.compile(&four) }.unwrap();
    let added = [&two_plugin, &three_plugin, &four_plugin];
    assert_eq!(run_plugins(&runtime, &added, 1), 1234);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 4);
    let reordered = [&two_plugin, &four_plugin, &three_plugin];
    assert_eq!(run_plugins(&runtime, &reordered, 1), 1243);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 5);
}

#[test]
fn cache_key_covers_provider_and_guest() {
    let engine = Engine::default();
    let directory = PathBuf::from("/unused");
    let cache = Cache::new(directory.clone(), &engine, &[1; 32]);
    let guest = guest();
    let guest_hash: [u8; 32] = Sha256::digest(&guest).into();
    let key = cache.key(&[guest_hash]);

    let mut other_guest = guest.clone();
    other_guest.push(0);
    let other_hash: [u8; 32] = Sha256::digest(&other_guest).into();
    assert_ne!(key, cache.key(&[other_hash]));
    assert_ne!(key, cache.key(&[guest_hash, guest_hash]));
    assert_ne!(key, cache.key(&[other_hash, guest_hash]));

    let other_provider = Cache::new(directory, &engine, &[2; 32]);
    assert_ne!(key, other_provider.key(&[guest_hash]));
}

#[test]
fn compiled_cache_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let provider = provider_bytes();
    let guest = guest();
    let guest_hash: [u8; 32] = Sha256::digest(&guest).into();

    let runtime = runtime(&provider, dir.path());
    let key = runtime.engine.cache.key(&[guest_hash]);
    // SAFETY: SWC writes the only entries in this fresh test directory.
    assert!(unsafe { runtime.engine.cache.load(&key, &runtime.engine.engine) }.is_none());
    // SAFETY: The fixture modules and fresh test cache are trusted.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    drop(
        runtime
            .instantiation(std::slice::from_ref(&plugin), vec![String::new()])
            .unwrap(),
    );
    drop(plugin);
    drop(runtime);

    let runtime = self::runtime(&provider, dir.path());
    // SAFETY: An earlier runtime wrote this entry using Module::serialize.
    let module = unsafe { runtime.engine.cache.load(&key, &runtime.engine.engine) }.unwrap();
    assert!(module.get_export("swc_guest_transform_0").is_some());
}

#[test]
fn damaged_compiled_cache_is_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    let provider = provider_bytes();
    let runtime = runtime(&provider, dir.path());
    let guest = guest();
    let guest_hash: [u8; 32] = Sha256::digest(&guest).into();
    let key = runtime.engine.cache.key(&[guest_hash]);
    // SAFETY: The fixture modules and test cache are trusted.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    drop(
        runtime
            .instantiation(std::slice::from_ref(&plugin), vec![String::new()])
            .unwrap(),
    );
    drop(plugin);
    drop(runtime);

    let entry = fs::read_dir(dir.path()).unwrap().next().unwrap().unwrap();
    let mut bytes = fs::read(entry.path()).unwrap();
    // Simulate a damaged file by changing the checksum.
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(entry.path(), bytes).unwrap();
    let runtime = self::runtime(&provider, dir.path());
    // SAFETY: The only module in the cache was generated by SWC. The damaged
    // checksum causes load to reject it before calling Module::deserialize.
    assert!(unsafe { runtime.engine.cache.load(&key, &runtime.engine.engine) }.is_none());
    // SAFETY: The fixture modules and test cache are trusted.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    drop(
        runtime
            .instantiation(std::slice::from_ref(&plugin), vec![String::new()])
            .unwrap(),
    );
    assert!(unsafe { runtime.engine.cache.load(&key, &runtime.engine.engine) }.is_some());
}

#[test]
fn embedded_provider() {
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&Sha256::digest(super::super::provider::get()));
    assert_eq!(hash, super::super::provider::HASH);

    let dir = tempfile::tempdir().unwrap();
    let _runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
}

fn metadata_guest(expected: Lang, source_type: SourceType, lang: Lang) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module (@custom "dylink.0" (before first) "\01\04\00\00\00\00")
        (import "env" "memory" (memory 1))
        (import "swc_ast" "swc_provider_ast_lang" (func $lang (param i32) (result i32)))
        (import "swc_ast" "swc_provider_ast_set_metadata" (func $set (param i32 i32 i32)))
        (func (export "swc_guest_transform") (param i32 i32) (result i32)
            local.get 0 call $lang i32.const {} i32.ne if unreachable end
            local.get 0 i32.const {} i32.const {} call $set
            local.get 0))"#,
        expected as u32, source_type as u32, lang as u32,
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
    let instance = runtime
        .instantiation(&[first.clone(), second.clone()], vec![String::new(); 2])
        .unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let handle = instance.read_ast(&ast).unwrap();
    instance.transform(&first, &handle).unwrap();
    instance.transform(&second, &handle).unwrap();
    instance.write_ast(&mut ast, &handle).unwrap();
    assert_eq!(ast.source_type(), SourceType::Script);
    assert_eq!(ast.lang(), Lang::Jsx);
}

#[test]
fn multiple_asts() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixtures only change valid program metadata and use a private cache.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    let instance = runtime
        .instantiation(std::slice::from_ref(&plugin), vec![String::new()])
        .unwrap();
    let first_arena = Allocator::new();
    let second_arena = Allocator::new();
    let mut first = empty_ast(&first_arena);
    let mut second = empty_ast(&second_arena);
    let first_handle = instance.read_ast(&first).unwrap();
    let second_handle = instance.read_ast(&second).unwrap();
    instance.transform(&plugin, &first_handle).unwrap();
    instance.transform(&plugin, &second_handle).unwrap();
    instance.write_ast(&mut first, &first_handle).unwrap();
    instance.write_ast(&mut second, &second_handle).unwrap();
    assert_eq!(first.lang(), Lang::Ts);
    assert_eq!(second.lang(), Lang::Ts);
    let other = runtime
        .instantiation(std::slice::from_ref(&plugin), vec![String::new()])
        .unwrap();
    assert!(other.transform(&plugin, &first_handle).is_err());
}

#[test]
fn parallel_transform() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<WasmPluginRuntime>();
    assert_send_sync::<WasmPlugin>();

    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    let guest = metadata_guest(Lang::Js, SourceType::Module, Lang::Ts);
    // SAFETY: The fixtures only change valid program metadata and use a private cache.
    let plugin = unsafe { runtime.compile(&guest) }.unwrap();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            let runtime = &runtime;
            let plugin = &plugin;
            scope.spawn(move || {
                let instance = runtime
                    .instantiation(std::slice::from_ref(plugin), vec![String::new()])
                    .unwrap();
                let arena = Allocator::new();
                let mut ast = empty_ast(&arena);
                let handle = instance.read_ast(&ast).unwrap();
                instance.transform(plugin, &handle).unwrap();
                instance.write_ast(&mut ast, &handle).unwrap();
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
        r#"(import "swc_ast" "swc_provider_ast_set_metadata" (func $set (param i32 i32 i32)))
        (func (export "swc_guest_transform") (param i32 i32) (result i32)
            local.get 0 i32.const {} i32.const {} call $set local.get 0)"#,
        SourceType::Script as u32,
        Lang::Ts as u32
    ));
    let fail_once_wasm = guest(
        r#"(global $called (mut i32) (i32.const 0))
        (func (export "swc_guest_transform") (param i32 i32) (result i32)
            global.get $called if unreachable end i32.const 1 global.set $called local.get 0)"#,
    );
    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    // SAFETY: The fixtures only change valid program metadata and use a private cache.
    let change = unsafe { runtime.compile(&change_wasm) }.unwrap();
    let fail_once_reused = unsafe { runtime.compile(&fail_once_wasm) }.unwrap();
    let arena = Allocator::new();
    let mut ast = empty_ast(&arena);
    let instance = runtime
        .instantiation(
            &[change.clone(), fail_once_reused.clone()],
            vec![String::new(); 2],
        )
        .unwrap();
    let handle = instance.read_ast(&ast).unwrap();
    instance.transform(&change, &handle).unwrap();
    instance.transform(&fail_once_reused, &handle).unwrap();
    instance.write_ast(&mut ast, &handle).unwrap();
    assert_eq!(ast.lang(), Lang::Ts);

    ast.with_mut(|ast| ast.set_source_metadata(SourceType::Script, Lang::Js));
    let handle = instance.read_ast(&ast).unwrap();
    instance.transform(&change, &handle).unwrap();
    assert!(instance.transform(&fail_once_reused, &handle).is_err());
    assert_eq!(ast.lang(), Lang::Js);

    let instance = runtime
        .instantiation(
            &[change.clone(), fail_once_reused.clone()],
            vec![String::new(); 2],
        )
        .unwrap();
    let handle = instance.read_ast(&ast).unwrap();
    instance.transform(&change, &handle).unwrap();
    instance.transform(&fail_once_reused, &handle).unwrap();
    instance.write_ast(&mut ast, &handle).unwrap();
    assert_eq!(ast.lang(), Lang::Ts);
}
