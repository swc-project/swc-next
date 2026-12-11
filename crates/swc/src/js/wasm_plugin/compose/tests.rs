use sha2::{Digest, Sha256};
use wasmparser::Operator;
use wasmtime::{Engine, Instance, Module, Store};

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
            (func (export "swc_ast_init_from_input_tables"))
            (func (export "swc_ast_write_result_descriptor"))
            (func (export "ast_array_pattern_get_rest") (param i32) (result i32)
                local.get 0 i32.load)
            (func (export "ast_test_alloc") (param i32) (result i32)
                local.get 0 i32.const 1 call $alloc))"#,
    )
    .unwrap()
}

fn prepared(bytes: &[u8]) -> Prepared {
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&Sha256::digest(bytes));
    let bytes: &'static [u8] = Box::leak(bytes.to_vec().into_boxed_slice());
    Prepared {
        bytes,
        info: ModuleInfo::read(bytes).unwrap(),
        hash,
    }
}

fn provider() -> Prepared {
    prepared(&provider_bytes())
}

fn runtime(provider: &[u8], config: &Path) -> crate::js::wasm_plugin::WasmPluginRuntime {
    crate::js::wasm_plugin::WasmPluginRuntime::build(prepared(provider), Some(config)).unwrap()
}

fn guest() -> Vec<u8> {
    // Exceed the call-count heuristic so the accessor is inlined at link time.
    let gets = "local.get 0 call $get drop\n".repeat(32);
    wat::parse_str(format!(
        r#"(module
            (import "swc_ast_v1" "ast_array_pattern_get_rest" (func $get (param i32) (result i32)))
            (import "swc_ast_v1" "ast_test_alloc" (func $alloc (param i32) (result i32)))
            (memory 1) (global (mut i32) (i32.const 8))
            (data (i32.const 32) "guest")
            (func (export "swc_ast_guest_alloc") (param i32 i32) (result i32)
                local.get 0 local.get 1 i32.add)
            (func (export "swc_ast_transform") (param i32) (result i32)
                {gets}i32.const 32
                local.get 0 call $get call $alloc i32.store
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
    let provider = provider();
    let bytes = compose(&provider, &guest()).unwrap();
    let linked = ModuleInfo::read(&bytes).unwrap();
    let transform = linked.defined_export("swc_ast_transform").unwrap();
    let alloc = provider.info.defined_export("ast_test_alloc").unwrap();
    assert!(linked.imports.is_empty());
    assert_eq!(calls(&bytes, transform), [alloc]);

    let engine = Engine::default();
    let module = Module::from_binary(&engine, &bytes).unwrap();
    let mut store = Store::new(&engine, ());
    let instance = Instance::new(&mut store, &module, &[]).unwrap();
    let transform = instance
        .get_typed_func::<i32, i32>(&mut store, "swc_ast_transform")
        .unwrap();
    let memory = instance.get_memory(&mut store, "memory").unwrap();
    assert_eq!(transform.call(&mut store, 16).unwrap(), 32);
    assert_eq!(memory.data(&store)[32..36], 43i32.to_le_bytes());
}

struct CacheDir {
    root: PathBuf,
    cache: PathBuf,
    config: PathBuf,
}

impl Drop for CacheDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn temp_cache_dir(name: &str) -> CacheDir {
    let root = std::env::temp_dir().join(format!("swc-plugin-cache-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let cache = root.join("cache");
    fs::create_dir_all(&cache).unwrap();
    let config = root.join("config.toml");
    fs::write(&config, format!("[cache]\ndirectory = {cache:?}\n")).unwrap();
    CacheDir {
        root,
        cache,
        config,
    }
}

#[test]
fn cache_key_covers_provider_and_guest() {
    let cache = Cache::new(Path::new("/unused"));
    let provider = provider();
    let guest = guest();
    let key = cache.key(&provider, &guest);

    let mut other_guest = guest.clone();
    other_guest.push(0);
    assert_ne!(key, cache.key(&provider, &other_guest));

    let other_provider = prepared(&module_at(1114112));
    assert_ne!(key, cache.key(&other_provider, &guest));
}

#[test]
fn composed_cache_roundtrip() {
    let dir = temp_cache_dir("roundtrip");
    let cache = Cache::new(&dir.cache);
    let key = cache.key(&provider(), &guest());

    assert!(cache.get(&key).is_none());
    cache.put(&key, b"linked");
    assert_eq!(cache.get(&key).as_deref(), Some(&b"linked"[..]));
    cache.remove(&key);
    assert!(cache.get(&key).is_none());
}

#[test]
fn compile_writes_composed_cache() {
    let dir = temp_cache_dir("compile");
    let runtime = runtime(&provider_bytes(), &dir.config);
    let guest = guest();
    let key = runtime.cache.key(&prepared(&provider_bytes()), &guest);

    // SAFETY: The fixture modules are trusted and built for this test.
    drop(unsafe { runtime.compile(&guest) }.unwrap());
    assert!(runtime.cache.get(&key).is_some());

    // The second compile reuses the cached module.
    // SAFETY: The fixture modules are trusted and built for this test.
    drop(unsafe { runtime.compile(&guest) }.unwrap());
}

#[test]
fn corrupt_composed_cache_entry_is_recomposed() {
    let dir = temp_cache_dir("corrupt");
    let runtime = runtime(&provider_bytes(), &dir.config);
    let guest = guest();
    let key = runtime.cache.key(&prepared(&provider_bytes()), &guest);
    runtime.cache.put(&key, b"not wasm");

    // SAFETY: The fixture modules are trusted and built for this test.
    drop(unsafe { runtime.compile(&guest) }.unwrap());
    assert_ne!(runtime.cache.get(&key).as_deref(), Some(&b"not wasm"[..]));
}

#[test]
fn embedded_provider() {
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&Sha256::digest(super::super::provider::get()));
    assert_eq!(hash, super::super::provider::hash());

    let dir = temp_cache_dir("embedded");
    let _runtime = crate::js::wasm_plugin::WasmPluginRuntime::new(Some(&dir.config)).unwrap();
}
