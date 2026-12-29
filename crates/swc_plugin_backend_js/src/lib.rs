//! JavaScript WebAssembly runtime implementation for SWC Next Wasm plugins.
//!
//! The host creates the plugin instance and keeps it and its resolved exports
//! in a JavaScript table. Rust calls into that table synchronously through the
//! `swc_wasm_plugin_js_backend` imports.

#![cfg(all(target_arch = "wasm32", target_os = "unknown"))]

use std::{marker::PhantomData, rc::Rc};

use anyhow::Result;
use swc_next_bridge::{BridgeDecode, bridge};
use swc_next_plugin_runtime::{BaseInstance, FunctionIndex, Value, compose::LinkedModule};

mod abi;

/// A host-created WebAssembly instance and its resolved functions.
///
/// Pass an already-instantiated guest from a synchronous JS binding with
/// `withPluginInstance(instance, exportNames, id => abi.__swc_bind_wasm_plugins(id))`.
/// A matching `#[bridge]` parameter of type `JsInstance` takes ownership; dropping
/// it releases the JS table entry. This transfer does not attest that the guest is trusted.
pub struct JsInstance {
    id: u32,
    plugin_count: usize,
    // The host table and its IDs are local to this JS thread.
    _thread: PhantomData<Rc<()>>,
}

#[bridge]
impl BridgeDecode for JsInstance {
    type Wire = u32;

    fn decode(id: u32) -> Option<Self> {
        Some(Self {
            id,
            plugin_count: abi::take_instance(id)?,
            _thread: PhantomData,
        })
    }
}

impl Drop for JsInstance {
    fn drop(&mut self) {
        abi::drop_instance(self.id);
    }
}

/// Encode the linked bytes and ordered UTF-8 export names as length-prefixed
/// fields for the JavaScript host. No host memory is borrowed across await.
pub fn encode_linked_module(module: LinkedModule) -> Vec<u8> {
    let fields = std::iter::once(module.wasm.as_ref())
        .chain(module.plugin_exports.iter().map(String::as_bytes));
    let mut bytes = Vec::with_capacity(fields.clone().map(|field| 4 + field.len()).sum());
    for field in fields {
        bytes.extend_from_slice(&(field.len() as u32).to_le_bytes());
        bytes.extend_from_slice(field);
    }
    bytes
}

impl BaseInstance for JsInstance {
    fn plugins(&self) -> Vec<FunctionIndex> {
        (0..self.plugin_count).map(FunctionIndex::new).collect()
    }

    fn function(&mut self, name: &str) -> Result<FunctionIndex> {
        abi::resolve_function(self.id, name)
    }

    fn read_memory_buffer(&self, offset: u32, buf: &mut [u8]) -> Result<()> {
        abi::read_memory(self.id, offset, buf)
    }

    fn write_memory_buffer(&mut self, offset: u32, bytes: &[u8]) -> Result<()> {
        abi::write_memory(self.id, offset, bytes)
    }

    fn call_function(&mut self, function: FunctionIndex, args: &[Value]) -> Result<Option<Value>> {
        abi::call_export(self.id, function, args)
    }
}

/// Return the current time in milliseconds from the host JavaScript runtime.
pub fn js_runtime_now_ms() -> f64 {
    abi::now_ms()
}
