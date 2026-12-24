use std::sync::Arc;

use wasm_encoder::{CustomSection, Encode, Section};
use wasmparser::{Parser, Payload, Validator};

use super::super::{Runtime, Value, WasmPlugin, WasmPluginRuntime};
use super::*;

// LLVM's dylink.0 MemInfo describes the whole static region, including BSS.
fn pic(body: &str, memory: (u32, u32), table: (u32, u32)) -> Vec<u8> {
    let wat = format!(
        r#"(module
        (import "env" "memory" (memory 0))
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

fn provider_bytes_with_memory(memory: &str) -> Vec<u8> {
    let wat = r#"(module
        (import "env" "swc_plugin_get_options" (func (param i32) (result i64)))
        (memory 16) (global i32 (i32.const 0))
        (global $sp (export "__stack_pointer") (mut i32) (i32.const 64))
        (global $heap (mut i32) (i32.const 256))
        (data (i32.const 64) "\2a")
        (table 2 2 funcref) (func $top (result i32) global.get $sp) (elem (i32.const 1) $top)
        (func (export "swc_provider_host_abi_version") (result i64) i64.const 1)
        (func (export "swc_provider_host_input_alloc") (result i32) i32.const 12)
        (func (export "swc_provider_host_prepare_input_ast")
            (param i32 i32 i32 i32 i32 i32 i32 i32))
        (func (export "swc_provider_host_prepare_input_metadata")
            (param i32 i32))
        (func (export "swc_provider_input_commit") (param i32))
        (func (export "swc_provider_input_sync") (param i32))
        (func (export "swc_provider_host_input_drop") (param i32))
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
            local.get 3 local.get 2 call $alloc local.tee $p local.get 0 local.get 1 memory.copy local.get $p))"#;
    wat::parse_str(wat.replace("(memory 16)", memory)).unwrap()
}

fn provider_bytes() -> Vec<u8> {
    // A small main module with a normal heap, stack, and an existing function pointer.
    provider_bytes_with_memory("(memory 16)")
}

struct TestRuntime;

unsafe impl Runtime for TestRuntime {
    type Instance = ();
    type Function = ();

    fn load_plugins(
        &self,
        _provider: Arc<Prepared>,
        _plugins: &[WasmPlugin],
        _datas: Vec<String>,
    ) -> anyhow::Result<()> {
        unreachable!()
    }

    fn function(&self, _instance: &mut (), _name: &str) -> anyhow::Result<()> {
        unreachable!()
    }

    fn read_memory_buffer(
        &self,
        _instance: &(),
        _offset: u32,
        _buf: &mut [u8],
    ) -> anyhow::Result<()> {
        unreachable!()
    }

    fn write_memory_buffer(
        &self,
        _instance: &mut (),
        _offset: u32,
        _bytes: &[u8],
    ) -> anyhow::Result<()> {
        unreachable!()
    }

    fn call_function(
        &self,
        _instance: &mut (),
        _function: &(),
        _args: &[Value],
    ) -> anyhow::Result<Option<Value>> {
        unreachable!()
    }
}

fn runtime(provider: &[u8]) -> WasmPluginRuntime<TestRuntime> {
    let provider: &'static [u8] = Box::leak(provider.to_vec().into_boxed_slice());
    unsafe { WasmPluginRuntime::new_with_provider(provider, TestRuntime) }.unwrap()
}

fn link_plugins(
    runtime: &WasmPluginRuntime<TestRuntime>,
    plugins: &[&[u8]],
) -> anyhow::Result<Vec<u8>> {
    link(&runtime.provider, plugins.iter().copied())
}

fn guest() -> Vec<u8> {
    let gets = "local.get 0 call $get drop\n".repeat(32);
    pic(
        &format!(
            r#"
        (import "swc_ast" "ast_get" (func $get (param i32) (result i32)))
        (func (export "swc_guest_transform") (param i32)
            {gets} local.get 0 call $get drop)"#
        ),
        (0, 0),
        (0, 0),
    )
}

fn assert_host_import(bytes: &[u8]) {
    let mut imports = Vec::new();
    for payload in Parser::new(0).parse_all(bytes) {
        if let Payload::ImportSection(section) = payload.unwrap() {
            for import in section.into_imports() {
                let import = import.unwrap();
                imports.push((import.module.to_string(), import.name.to_string()));
            }
        }
    }
    assert_eq!(
        imports,
        [("env".to_string(), "swc_plugin_get_options".to_string())]
    );
}

fn has_export(bytes: &[u8], name: &str) -> bool {
    for payload in Parser::new(0).parse_all(bytes) {
        if let Payload::ExportSection(section) = payload.unwrap() {
            for export in section {
                if export.unwrap().name == name {
                    return true;
                }
            }
        }
    }
    false
}

#[test]
fn linking() {
    let runtime = runtime(&provider_bytes());
    let guest = guest();
    let artifact = link_plugins(&runtime, &[&guest, &guest]).unwrap();
    assert_host_import(&artifact);
    assert!(has_export(&artifact, "swc_guest_transform_0"));
    assert!(has_export(&artifact, "swc_guest_transform_1"));
    // SAFETY: The fixture is trusted.
    let _ = unsafe { runtime.compile(&guest) }.unwrap();
    // SAFETY: The fixture is trusted.
    assert!(unsafe { runtime.compile(&provider_bytes()) }.is_err());
    assert!(link_plugins(&runtime, &[&provider_bytes()]).is_err());
    assert!(link_plugins(&runtime, &[]).is_err());
    assert!(runtime.instantiation(&[], vec![]).is_err());
}

#[test]
fn function_references() {
    let runtime = runtime(&provider_bytes());
    let wat = r#"(func $helper (export "helper")) (func (export "swc_guest_transform") (param i32) ref.func $helper drop)"#;
    let guest = pic(wat, (0, 0), (0, 0));
    Validator::new().validate_all(&guest).unwrap();

    let artifact = link_plugins(&runtime, &[&guest, &guest]).unwrap();
    Validator::new().validate_all(&artifact).unwrap();
    assert!(!has_export(&artifact, "helper"));
}

#[test]
fn provider_callees() {
    let runtime = runtime(&provider_bytes());
    let step_wat = "(import \"swc_ast\" \"ast_step\" (func $step (param i32) (result i32)))\n(func (export \"swc_guest_transform\") (param i32) local.get 0 call $step drop)";
    let step = pic(step_wat, (0, 0), (0, 0));
    let artifact = link_plugins(&runtime, &[&step, &step]).unwrap();
    assert_host_import(&artifact);
    // SAFETY: The fixtures are trusted.
    let _ = unsafe { runtime.compile(&step) }.unwrap();
}

#[test]
fn shared_allocator() {
    let runtime = runtime(&provider_bytes());
    let first_wat = "(import \"swc_ast\" \"swc_provider_heap_alloc\" (func $alloc (param i32 i32) (result i32)))\n(func (export \"swc_guest_transform\") (param i32) (local $p i32) i32.const 4 i32.const 4 call $alloc local.tee $p local.get 0 i32.store)";
    let first = pic(first_wat, (0, 0), (0, 0));
    let later_wat = "(import \"swc_ast\" \"swc_provider_heap_alloc\" (func $alloc (param i32 i32) (result i32)))\n(import \"swc_ast\" \"swc_provider_heap_realloc\" (func $realloc (param i32 i32 i32 i32) (result i32)))\n(import \"swc_ast\" \"swc_provider_heap_dealloc\" (func $free (param i32 i32 i32)))\n(func (export \"swc_guest_transform\") (param i32) (local $p i32) i32.const 8 i32.const 4 call $alloc i32.const 8 i32.const 4 call $free local.get 0 i32.const 4 i32.const 4 i32.const 8 call $realloc local.tee $p i32.load drop local.get $p i32.const 8 i32.const 4 call $free)";
    let later = pic(later_wat, (0, 0), (0, 0));
    let artifact = link_plugins(&runtime, &[&first, &later]).unwrap();
    assert_host_import(&artifact);
    // SAFETY: The fixtures are trusted.
    let _ = unsafe { runtime.compile(&first) }.unwrap();
    // SAFETY: The fixtures are trusted.
    let _ = unsafe { runtime.compile(&later) }.unwrap();
}

#[test]
fn metadata_guest_is_valid() {
    let guest = wat::parse_str(
        r#"(module (@custom "dylink.0" (before first) "\01\04\00\00\00\00")
        (import "env" "memory" (memory 1))
        (func (export "swc_guest_transform") (param i32)))"#,
    )
    .unwrap();
    let runtime = runtime(&provider_bytes());
    // SAFETY: The fixture is trusted.
    let _: WasmPlugin = unsafe { runtime.compile(&guest) }.unwrap();
}

fn guest_with_memory(memory: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module (@custom "dylink.0" (before first) "\01\04\00\00\00\00")
        (import "env" "memory" (memory {memory}))
        (func (export "swc_guest_transform") (param i32)))"#
    ))
    .unwrap()
}

fn linked_memory(bytes: &[u8]) -> (u64, Option<u64>) {
    for payload in Parser::new(0).parse_all(bytes) {
        if let Payload::MemorySection(section) = payload.unwrap() {
            let memory = section.into_iter().next().unwrap().unwrap();
            return (memory.initial, memory.maximum);
        }
    }
    panic!("missing memory section");
}

#[test]
fn memory_bounds() {
    let unbounded = runtime(&provider_bytes());
    let guest = guest_with_memory("1 256");
    let artifact = link_plugins(&unbounded, &[&guest]).unwrap();
    assert_eq!(linked_memory(&artifact), (16, Some(256)));

    let bounded_provider = provider_bytes_with_memory("(memory 16 32)");
    let bounded = runtime(&bounded_provider);
    let artifact = link_plugins(&bounded, &[&guest]).unwrap();
    assert_eq!(linked_memory(&artifact), (16, Some(32)));

    let first = guest_with_memory("20 256");
    let second = guest_with_memory("24 128");
    let artifact = link_plugins(&unbounded, &[&first, &second]).unwrap();
    assert_eq!(linked_memory(&artifact), (24, Some(128)));

    let too_small = guest_with_memory("1 8");
    assert!(link_plugins(&bounded, &[&too_small]).is_err());
}
