//! JavaScript WebAssembly runtime implementation for SWC Next Wasm plugins.
//!
//! This runtime instantiates the relinked plugin module through the host's
//! `WebAssembly` JavaScript API. The host runtime is injected through the
//! `swc_wasm_plugin_js_backend` Wasm import module and keeps the JavaScript
//! plugin instances in an array addressed by numeric instance IDs. Instantiation
//! suspends via JSPI: the JavaScript loader enters through a promising Wasm
//! export. Already-loaded transforms do not suspend.

#![cfg(all(target_arch = "wasm32", target_os = "unknown"))]

use std::{marker::PhantomData, rc::Rc};

use anyhow::Result;
use swc_next_plugin_runtime::{BaseInstance, FunctionIndex, Value, compose::LinkedModule};

mod abi;

/// A module and its resolved functions in the owning JavaScript environment.
pub struct JsInstance {
    id: u32,
    plugin_count: usize,
    // The host table and its IDs are local to this JS thread.
    _thread: PhantomData<Rc<()>>,
}

impl Drop for JsInstance {
    fn drop(&mut self) {
        abi::drop_instance(self.id);
    }
}

impl JsInstance {
    /// Instantiate already-linked bytes using the current host callback. The
    /// context is passed through unchanged; the host supplies all guest imports.
    pub fn instantiate(module: &LinkedModule, context: &str) -> Result<Self> {
        let mut instance = Self {
            id: abi::instantiate(&module.wasm, context)?,
            plugin_count: module.plugin_exports.len(),
            _thread: PhantomData,
        };
        // Start the function array with the transforms in relink order.
        for name in &module.plugin_exports {
            instance.function(name)?;
        }
        Ok(instance)
    }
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
