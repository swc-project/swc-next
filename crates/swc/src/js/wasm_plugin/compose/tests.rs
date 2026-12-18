use std::{
    fs,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};
use wasm_encoder::{CustomSection, Encode, Section};
use wasmparser::Operator;
use wasmtime::{Engine, Inlining, Module};

use super::super::{
    MAX_FULL_INLINING_BYTES, PluginInstance, WasmPluginModule, WasmPluginRuntime, cache::Cache,
};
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
        (memory 4) (global i32 (i32.const 0))
        (global $sp (export "__stack_pointer") (mut i32) (i32.const 64))
        (global $heap (mut i32) (i32.const 256))
        (data (i32.const 64) "\2a")
        (table 2 2 funcref) (func $top (result i32) global.get $sp) (elem (i32.const 1) $top)
        (func (export "swc_provider_host_abi_version") (result i64) i64.const 1)
        (func (export "swc_provider_host_alloc_descriptor") (result i32) i32.const 48)
        (func (export "swc_provider_host_prepare_input") (param i32 i32 i32 i32 i32 i32 i32) (result i32) i32.const 64)
        (func (export "swc_provider_host_commit_input") (param i32 i32 i32) (result i64)
            i64.const 12 i64.const 32 i64.shl local.get 0 i64.extend_i32_u i64.or)
        (func (export "swc_provider_host_describe_output") (param i32 i32) local.get 1 local.get 0 i32.store)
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
        None,
    )
    .unwrap()
}

fn guest() -> Vec<u8> {
    // Exceed the call-count heuristic so the accessor is inlined at link time.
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

fn entry_calls(bytes: &[u8]) -> Vec<u32> {
    let mut functions = 0;
    let mut entry = None;
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.unwrap() {
            Payload::ImportSection(s) => {
                functions = s
                    .into_imports()
                    .map(|i| i.unwrap())
                    .filter(|i| matches!(i.ty, TypeRef::Func(_)))
                    .count() as u32
            }
            Payload::ExportSection(s) => {
                entry = s
                    .into_iter()
                    .map(|i| i.unwrap())
                    .find(|e| e.name == "swc_guest_transform")
                    .map(|e| e.index)
            }
            Payload::CodeSectionEntry(body) => {
                if entry == Some(functions) {
                    return body
                        .get_operators_reader()
                        .unwrap()
                        .into_iter()
                        .filter_map(|op| match op.unwrap() {
                            Operator::Call { function_index } => Some(function_index),
                            _ => None,
                        })
                        .collect();
                }
                functions += 1;
            }
            _ => {}
        }
    }
    panic!("missing transform entry");
}

fn run_compiled(module: &WasmPluginModule, input: u32) -> u32 {
    let mut worker = PluginInstance::new(module).unwrap();
    let handles = worker.init.call(&mut worker.store, (input, 0, 0)).unwrap();
    let mut handle = handles as u32;
    for transform in &worker.transforms {
        handle = transform
            .call(&mut worker.store, (handle, (handles >> 32) as u32))
            .unwrap();
    }
    worker
        .describe
        .call(&mut worker.store, (handle, worker.descriptor))
        .unwrap();
    assert_eq!(
        &worker.memory.data(&worker.store)[48..52],
        &handle.to_le_bytes()
    );
    handle
}

#[test]
fn linking() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = runtime(&provider_bytes(), dir.path());
    let guest = guest();
    let artifacts = runtime.relink_plugins(&[&guest, &guest]).unwrap();
    assert_eq!(artifacts.len(), 2);
    let engine = Engine::default();
    let first = Module::from_binary(&engine, &artifacts[0]).unwrap();
    let second = Module::from_binary(&engine, &artifacts[1]).unwrap();
    assert_eq!(first.imports().len(), 0);
    assert!(
        second
            .imports()
            .any(|i| i.module() == PRIMARY && i.name() == "memory")
    );
    assert!(!second.imports().any(|i| i.name() == "ast_get")); // The provider accessor was linked locally.
    assert!(entry_calls(&artifacts[0]).is_empty());
    assert!(entry_calls(&artifacts[1]).is_empty()); // Link-time splicing also applies in the secondary.
    // SAFETY: The fixtures and temporary cache are trusted.
    let compiled = unsafe { runtime.compile(&guest) }.unwrap();
    assert_eq!(run_compiled(&compiled, 64), 54);
    assert!(runtime.relink_plugins(&[&provider_bytes()]).is_err());
    assert!(runtime.relink_plugins(&[]).is_err());
}

#[test]
fn provider_callees() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = runtime(&provider_bytes(), dir.path());
    let step_wat = "(import \"swc_ast\" \"ast_step\" (func $step (param i32) (result i32)))\n(func (export \"swc_guest_transform\") (param i32 i32) (result i32) local.get 0 call $step)";
    let step = pic(step_wat, (0, 0), (0, 0));
    let artifacts = runtime.relink_plugins(&[&step, &step]).unwrap();
    let secondary = Module::from_binary(&Engine::default(), &artifacts[1]).unwrap();
    let imports: Vec<_> = secondary
        .imports()
        .filter(|i| matches!(i.ty(), wasmtime::ExternType::Func(_)))
        .collect();
    // ast_step and its private arithmetic callee are local; only $tick, which
    // mutates a provider global, must execute in the owner instance.
    assert_eq!(imports.len(), 1);
    assert!(imports[0].name().starts_with("__swc_func_"));
    let chain = unsafe { runtime.compile_plugins(&[&step, &step, &step]) }.unwrap();
    assert_eq!(run_compiled(&chain, 1), 19);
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
    let a = original.relink_plugins(&[&guest, &guest]).unwrap();
    let b = other.relink_plugins(&[&guest, &guest]).unwrap();
    let engine = Engine::default();
    let module = |wasm: &[u8]| Module::from_binary(&engine, wasm).unwrap();
    let layout = allocation(&guest).unwrap();
    let mixed = WasmPluginModule {
        modules: vec![(module(&a[0]), layout), (module(&b[1]), layout)].into(),
        host_stack: original.host_stack,
    };
    assert!(mixed.instantiate().is_err());
}

#[test]
fn shared_allocator() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = runtime(&provider_bytes(), dir.path());
    let first_wat = "(import \"swc_ast\" \"swc_provider_heap_alloc\" (func $alloc (param i32 i32) (result i32)))\n(func (export \"swc_guest_transform\") (param i32 i32) (result i32) (local $p i32) i32.const 4 i32.const 4 call $alloc local.tee $p local.get 0 i32.store local.get $p)";
    let first = pic(first_wat, (0, 0), (0, 0));
    let later_wat = "(import \"swc_ast\" \"swc_provider_heap_alloc\" (func $alloc (param i32 i32) (result i32)))\n(import \"swc_ast\" \"swc_provider_heap_realloc\" (func $realloc (param i32 i32 i32 i32) (result i32)))\n(import \"swc_ast\" \"swc_provider_heap_dealloc\" (func $free (param i32 i32 i32)))\n(func (export \"swc_guest_transform\") (param i32 i32) (result i32) (local $p i32) i32.const 8 i32.const 4 call $alloc i32.const 8 i32.const 4 call $free local.get 0 i32.const 4 i32.const 4 i32.const 8 call $realloc local.tee $p i32.load local.get $p i32.const 8 i32.const 4 call $free)";
    let later = pic(later_wat, (0, 0), (0, 0));
    let artifacts = runtime.relink_plugins(&[&first, &later]).unwrap();
    assert_eq!(entry_calls(&artifacts[0]), [runtime.provider.heap.alloc]);
    let engine = Engine::default();
    let secondary = Module::from_binary(&engine, &artifacts[1]).unwrap();
    let heap = secondary
        .imports()
        .filter(|i| matches!(i.ty(), wasmtime::ExternType::Func(_)))
        .map(|i| (i.module(), i.name()))
        .collect::<Vec<_>>();
    assert_eq!(
        heap,
        [
            (PRIMARY, "swc_provider_heap_alloc"),
            (PRIMARY, "swc_provider_heap_dealloc"),
            (PRIMARY, "swc_provider_heap_realloc")
        ]
    );
    assert_eq!(entry_calls(&artifacts[1]), [0, 1, 2, 1]);
    // SAFETY: The second guest grows and frees the first guest's allocation in the same heap.
    let compiled = unsafe { runtime.compile_plugins(&[&first, &later]) }.unwrap();
    assert_eq!(run_compiled(&compiled, 37), 37);
}

#[test]
fn grows_shared_memory() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = runtime(&provider_bytes(), dir.path());
    let wat = "(func (export \"swc_guest_transform\") (param i32 i32) (result i32) local.get 0)";
    let large = pic_pages(wat, 32, (0, 0), (0, 0));
    // The main artifact raises the provider memory's initial pages.
    // SAFETY: The fixture and temporary cache are trusted.
    let compiled = unsafe { runtime.compile_plugins(&[&large]) }.unwrap();
    assert_eq!(run_compiled(&compiled, 7), 7);
    // A secondary artifact grows the shared memory before instantiation.
    // SAFETY: The fixtures and temporary cache are trusted.
    let compiled = unsafe { runtime.compile_plugins(&[&guest(), &large]) }.unwrap();
    assert_eq!(run_compiled(&compiled, 64), 54);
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
    let forward = unsafe { runtime.compile_plugins(&[&two, &three]) }.unwrap();
    assert_eq!(run_compiled(&forward, 1), 123);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);

    let cached = unsafe { runtime.compile_plugins(&[&two, &three]) }.unwrap();
    assert_eq!(run_compiled(&cached, 1), 123);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);

    let reversed = unsafe { runtime.compile_plugins(&[&three, &two]) }.unwrap();
    assert_eq!(run_compiled(&reversed, 1), 132);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 4); // The owner role changed.

    let repeated = unsafe { runtime.compile_plugins(&[&two, &three, &three]) }.unwrap();
    assert_eq!(run_compiled(&repeated, 1), 1233);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 4); // No new compilation for the repeated secondary.

    let four = digit(4);
    let added = unsafe { runtime.compile_plugins(&[&two, &three, &four]) }.unwrap();
    assert_eq!(run_compiled(&added, 1), 1234);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 5); // Only four needed relinking.
    let reordered = unsafe { runtime.compile_plugins(&[&two, &four, &three]) }.unwrap();
    assert_eq!(run_compiled(&reordered, 1), 1243);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 5);
}

#[test]
fn cache_key_covers_provider_and_guest() {
    let engine = Engine::default();
    let directory = PathBuf::from("/unused");
    let cache = Cache::new(directory.clone(), &engine, &[1; 32]);
    let guest = guest();
    let key = cache.key(Role::Main, &guest);

    let mut other_guest = guest.clone();
    other_guest.push(0);
    assert_ne!(key, cache.key(Role::Main, &other_guest));

    assert_ne!(key, cache.key(Role::Side, &guest));

    let other_provider = Cache::new(directory, &engine, &[2; 32]);
    assert_ne!(key, other_provider.key(Role::Main, &guest));
}

#[test]
fn compiled_cache_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let provider = provider_bytes();
    let small = guest();
    let mut large = small.clone();
    CustomSection {
        name: "padding".into(),
        data: vec![0; MAX_FULL_INLINING_BYTES].into(),
    }
    .append_to(&mut large);

    let runtime = runtime(&provider, dir.path());
    let at_limit = runtime.compiler(MAX_FULL_INLINING_BYTES);
    let above_limit = runtime.compiler(MAX_FULL_INLINING_BYTES + 1);
    assert_eq!(at_limit.engine.get_compiler_inlining(), Inlining::Yes);
    assert_eq!(
        above_limit.engine.get_compiler_inlining(),
        Inlining::Intrinsics
    );
    assert_ne!(
        at_limit.cache.key(Role::Main, &large),
        above_limit.cache.key(Role::Main, &large)
    );

    let guests = [(&small, Inlining::Yes), (&large, Inlining::Intrinsics)];
    for (bytes, expected) in guests {
        let compiler = runtime.compiler(bytes.len());
        let key = compiler.cache.key(Role::Main, bytes);
        // SAFETY: SWC writes the only entries in this fresh test directory.
        assert!(unsafe { compiler.cache.load(&key, &compiler.engine) }.is_none());
        // SAFETY: The fixture modules and fresh test cache are trusted.
        let compiled = unsafe { runtime.compile(bytes) }.unwrap();
        assert_eq!(
            compiled.modules[0].0.engine().get_compiler_inlining(),
            expected
        );
    }
    drop(runtime);

    let runtime = self::runtime(&provider, dir.path());
    for (bytes, _) in guests {
        let compiler = runtime.compiler(bytes.len());
        let key = compiler.cache.key(Role::Main, bytes);
        // SAFETY: An earlier runtime wrote this entry using Module::serialize.
        let module = unsafe { compiler.cache.load(&key, &compiler.engine) }.unwrap();
        assert!(module.get_export("swc_guest_transform").is_some());
    }
}

#[test]
fn damaged_compiled_cache_is_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = runtime(&provider_bytes(), dir.path());
    let guest = guest();
    let compiler = runtime.compiler(guest.len());
    let key = compiler.cache.key(Role::Main, &guest);
    // SAFETY: The fixture modules and test cache are trusted.
    drop(unsafe { runtime.compile(&guest) }.unwrap());

    let entry = fs::read_dir(dir.path()).unwrap().next().unwrap().unwrap();
    let mut bytes = fs::read(entry.path()).unwrap();
    // Simulate a damaged file by changing the checksum.
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(entry.path(), bytes).unwrap();
    // SAFETY: The only module in the cache was generated by SWC. The damaged
    // checksum causes load to reject it before calling Module::deserialize.
    assert!(unsafe { compiler.cache.load(&key, &compiler.engine) }.is_none());
    // SAFETY: The fixture modules and test cache are trusted.
    drop(unsafe { runtime.compile(&guest) }.unwrap());
    assert!(unsafe { compiler.cache.load(&key, &compiler.engine) }.is_some());
}

#[test]
fn embedded_provider() {
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&Sha256::digest(super::super::provider::get()));
    assert_eq!(hash, super::super::provider::HASH);

    let dir = tempfile::tempdir().unwrap();
    let _runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
}

#[test]
fn worker_recovery() {
    use swc_next_ecma_ast::{AstCtx, DUMMY_SP, Lang, SourceType, SubRange};

    let guest = |body: &str| {
        wat::parse_str(format!(
            r#"(module (@custom "dylink.0" (before first) "\01\04\00\00\00\00")
        (import "env" "memory" (memory 1)) {body})"#
        ))
        .unwrap()
    };
    let change = guest(&format!(
        r#"(import "swc_ast" "swc_provider_ast_set_metadata" (func $set (param i32 i32 i32)))
        (func (export "swc_guest_transform") (param i32 i32) (result i32)
            local.get 0 i32.const {} i32.const {} call $set local.get 0)"#,
        SourceType::Script as u32,
        Lang::Ts as u32
    ));
    let fail_once_reused = guest(
        r#"(global $called (mut i32) (i32.const 0))
        (func (export "swc_guest_transform") (param i32 i32) (result i32)
            global.get $called if unreachable end i32.const 1 global.set $called local.get 0)"#,
    );
    let dir = tempfile::tempdir().unwrap();
    let runtime = WasmPluginRuntime::new(Some(dir.path())).unwrap();
    // SAFETY: The fixtures only change valid program metadata and use a private cache.
    let mut worker = unsafe { runtime.compile_plugins(&[&change, &fail_once_reused]) }
        .unwrap()
        .instantiate()
        .unwrap();
    let arena = swc_next_allocator::Allocator::new();
    let mut ast = AstCtx::new("", &arena);
    ast.with_mut(|ast| {
        let program = ast.program(DUMMY_SP, SubRange::empty(), SubRange::empty(), None);
        ast.set_root_program(program);
    });
    worker.transform(&mut ast).unwrap();
    assert_eq!(ast.lang(), Lang::Ts);

    ast.with_mut(|ast| ast.set_source_metadata(SourceType::Script, Lang::Js));
    assert!(worker.transform(&mut ast).is_err());
    assert_eq!(ast.lang(), Lang::Js);

    worker.transform(&mut ast).unwrap();
    assert_eq!(ast.lang(), Lang::Ts);
}
