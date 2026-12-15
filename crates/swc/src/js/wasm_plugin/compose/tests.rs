use std::{
    fs,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};
use wasmparser::Operator;
use wasmtime::{Engine, Instance, Module, Store};

use super::super::{WasmPluginRuntime, cache::Cache};
use super::*;

fn module_at(offset: u32) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module (memory 18) (global (mut i32) (i32.const 1048576))
            (data (i32.const {offset}) "x"))"#
    ))
    .unwrap()
}

#[test]
fn layout() {
    let provider = ModuleInfo::read(&module_at(1048576)).unwrap();

    let guest = ModuleInfo::read(&module_at(1114112)).unwrap();
    assert!(shared_layout(&provider, &guest).is_ok());

    let guest = ModuleInfo::read(&module_at(1048576)).unwrap();
    assert!(shared_layout(&provider, &guest).is_err());

    let guest = wat::parse_str(
        r#"(module (memory 18) (global (mut i32) (i32.const 1048576))
            (global (export "__heap_base") i32 (i32.const 1114112)))"#,
    )
    .unwrap();
    let guest = ModuleInfo::read(&guest).unwrap();
    assert!(shared_layout(&provider, &guest).is_ok());
}

fn provider_bytes() -> Vec<u8> {
    wat::parse_str(
        r#"(module
            (import "swc_ast_allocator" "alloc" (func $alloc (param i32 i32) (result i32)))
            (memory 1) (global (mut i32) (i32.const 8))
            (data (i32.const 16) "\2a\00\00\00")
            (func (export "swc_ast_abi"))
            (func (export "swc_ast_allocate_descriptor"))
            (func (export "swc_ast_reserve"))
            (func (export "swc_ast_init_from_input_tables") (param i32 i32 i32 i32) (result i32)
                local.get 3 i32.const 8 i32.store
                local.get 0)
            (func (export "swc_ast_write_result_descriptor") (param i32 i32)
                local.get 1 local.get 0 i32.store)
            (func (export "ast_array_pattern_get_rest") (param i32) (result i32)
                local.get 0 i32.load)
            (func (export "ast_test_alloc") (param i32) (result i32)
                local.get 0 i32.const 1 call $alloc))"#,
    )
    .unwrap()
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

fn guest() -> Vec<u8> {
    // Exceed the call-count heuristic so the accessor is inlined at link time.
    let gets = "local.get $ast call $get drop\n".repeat(32);
    wat::parse_str(format!(
        r#"(module
            (import "swc_ast_v1" "ast_array_pattern_get_rest" (func $get (param i32) (result i32)))
            (import "swc_ast_v1" "ast_test_alloc" (func $alloc (param i32) (result i32)))
            (import "swc_ast_v1" "swc_ast_init_from_input_tables" (func $init (param i32 i32 i32 i32) (result i32)))
            (import "swc_ast_v1" "swc_ast_write_result_descriptor" (func $describe (param i32 i32)))
            (memory 1) (global (mut i32) (i32.const 8))
            (data (i32.const 32) "guest")
            (func (export "swc_ast_guest_alloc") (param i32 i32) (result i32)
                local.get 0 local.get 1 i32.add)
            (func (export "swc_ast_transform") (param i32 i32 i32 i32) (result i32)
                (local $ast i32)
                local.get 0 local.get 1 local.get 2 i32.const 4 call $init local.set $ast
                {gets}i32.const 32
                local.get $ast call $get call $alloc i32.store
                i32.const 32 local.get 3 call $describe
                i32.const 32))"#
    ))
    .unwrap()
}

fn calls(bytes: &[u8], function: u32) -> Vec<u32> {
    Parser::new(0)
        .parse_all(bytes)
        .filter_map(|payload| match payload.unwrap() {
            Payload::CodeSectionEntry(body) => Some(body),
            _ => None,
        })
        .nth(function as usize)
        .unwrap()
        .get_operators_reader()
        .unwrap()
        .into_iter()
        .filter_map(|op| match op.unwrap() {
            Operator::Call { function_index } => Some(function_index),
            _ => None,
        })
        .collect()
}

#[test]
fn linking() {
    let provider = prepared(&provider_bytes());
    let bytes = compose(&provider, &guest()).unwrap();
    let linked = ModuleInfo::read(&bytes).unwrap();
    let transform = linked.defined_export("swc_ast_transform").unwrap();
    let init = provider
        .info
        .defined_export("swc_ast_init_from_input_tables")
        .unwrap();
    let alloc = provider.info.defined_export("ast_test_alloc").unwrap();
    let describe = provider
        .info
        .defined_export("swc_ast_write_result_descriptor")
        .unwrap();
    assert!(linked.imports.is_empty());
    assert_eq!(calls(&bytes, transform), [init, alloc, describe]);

    let engine = Engine::default();
    let module = Module::from_binary(&engine, &bytes).unwrap();
    let mut store = Store::new(&engine, ());
    let instance = Instance::new(&mut store, &module, &[]).unwrap();
    let transform = instance
        .get_typed_func::<(i32, i32, i32, i32), i32>(&mut store, "swc_ast_transform")
        .unwrap();
    let memory = instance.get_memory(&mut store, "memory").unwrap();
    assert_eq!(transform.call(&mut store, (16, 0, 0, 48)).unwrap(), 32);
    assert_eq!(memory.data(&store)[32..36], 43i32.to_le_bytes());
    assert_eq!(memory.data(&store)[48..52], 32i32.to_le_bytes());
}

struct CacheDir {
    root: PathBuf,
}

impl Drop for CacheDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn temp_cache_dir(name: &str) -> CacheDir {
    let root = std::env::temp_dir().join(format!("swc-plugin-cache-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    CacheDir { root }
}

#[test]
fn cache_key_covers_provider_and_guest() {
    let engine = Engine::default();
    let directory = PathBuf::from("/unused");
    let cache = Cache::new(directory.clone(), &engine, &[1; 32]);
    let guest = guest();
    let key = cache.key(&guest);

    let mut other_guest = guest.clone();
    other_guest.push(0);
    assert_ne!(key, cache.key(&other_guest));

    let other_provider = Cache::new(directory, &engine, &[2; 32]);
    assert_ne!(key, other_provider.key(&guest));
}

#[test]
fn compiled_cache_roundtrip() {
    let dir = temp_cache_dir("compile");
    let provider = provider_bytes();
    let guest = guest();
    let runtime = runtime(&provider, &dir.root);
    let key = runtime.cache.key(&guest);

    // SAFETY: SWC writes the only entries in this fresh test directory.
    assert!(unsafe { runtime.cache.load(&key, &runtime.engine) }.is_none());
    // SAFETY: The fixture modules and test cache are trusted.
    drop(unsafe { runtime.compile(&guest) }.unwrap());
    drop(runtime);

    let runtime = self::runtime(&provider, &dir.root);
    // SAFETY: An earlier runtime wrote this entry using Module::serialize.
    let module = unsafe { runtime.cache.load(&key, &runtime.engine) }.unwrap();
    assert!(module.get_export("swc_ast_transform").is_some());
}

#[test]
fn damaged_compiled_cache_is_rebuilt() {
    let dir = temp_cache_dir("corrupt");
    let runtime = runtime(&provider_bytes(), &dir.root);
    let guest = guest();
    let key = runtime.cache.key(&guest);
    // SAFETY: The fixture modules and test cache are trusted.
    drop(unsafe { runtime.compile(&guest) }.unwrap());

    let entry = fs::read_dir(&dir.root).unwrap().next().unwrap().unwrap();
    let mut bytes = fs::read(entry.path()).unwrap();
    // Simulate a damaged file by changing the checksum.
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(entry.path(), bytes).unwrap();
    // SAFETY: The only module in the cache was generated by SWC. The damaged
    // checksum causes load to reject it before calling Module::deserialize.
    assert!(unsafe { runtime.cache.load(&key, &runtime.engine) }.is_none());
    // SAFETY: The fixture modules and test cache are trusted.
    drop(unsafe { runtime.compile(&guest) }.unwrap());
    assert!(unsafe { runtime.cache.load(&key, &runtime.engine) }.is_some());
}

#[test]
fn embedded_provider() {
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&Sha256::digest(super::super::provider::get()));
    assert_eq!(hash, super::super::provider::HASH);

    let dir = temp_cache_dir("embedded");
    let _runtime = crate::js::wasm_plugin::WasmPluginRuntime::new(Some(&dir.root)).unwrap();
}
