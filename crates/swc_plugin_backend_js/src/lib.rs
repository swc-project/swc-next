//! JavaScript WebAssembly runtime implementation for SWC Next Wasm plugins.
//!
//! This runtime instantiates the relinked plugin module through the host's
//! `WebAssembly` JavaScript API. The host runtime is injected through the
//! `swc_wasm_plugin_js_backend` Wasm import module and keeps the JavaScript
//! plugin instances in an array addressed by numeric instance IDs.

#![cfg(all(target_arch = "wasm32", target_os = "unknown"))]

use std::{rc::Rc, sync::Arc};

use anyhow::{Result, ensure};
use swc_next_plugin_runtime::{Runtime, Value, compose::Prepared};

mod abi;
mod js;

use js::JsState;

pub use swc_next_plugin_runtime::WasmPlugin;

/// JavaScript `WebAssembly` runtime for SWC Next Wasm plugins.
pub struct JsRuntime;

impl JsRuntime {
    pub fn new() -> Self {
        Self
    }
}

impl Default for JsRuntime {
    fn default() -> Self {
        Self::new()
    }
}

/// An instantiated plugin module and its host import state.
pub struct JsInstance {
    state: Rc<JsState>,
}

/// A JavaScript function handle bound to the instance that exported it.
#[derive(Clone)]
pub struct JsFunction {
    state: Rc<JsState>,
    name: String,
}

unsafe impl Runtime for JsRuntime {
    type Instance = JsInstance;
    type Function = JsFunction;

    fn load_plugins(
        &self,
        provider: Arc<Prepared>,
        plugins: &[WasmPlugin],
        datas: Vec<String>,
    ) -> Result<JsInstance> {
        ensure!(
            datas.len() == plugins.len(),
            "expected one data string per Wasm plugin"
        );
        let wasm = provider.relink(plugins)?;
        let id = abi::instantiate(&wasm, &datas)?;
        let state = JsState::register(id, provider);
        Ok(JsInstance { state })
    }

    fn function(&self, instance: &mut JsInstance, name: &str) -> Result<JsFunction> {
        ensure!(
            abi::has_export(instance.state.id, name)?,
            "missing export `{name}`"
        );
        Ok(JsFunction {
            state: Rc::clone(&instance.state),
            name: name.to_owned(),
        })
    }

    fn read_memory_buffer(&self, instance: &JsInstance, offset: u32, buf: &mut [u8]) -> Result<()> {
        abi::read_memory(instance.state.id, offset, buf)
    }

    fn write_memory_buffer(
        &self,
        instance: &mut JsInstance,
        offset: u32,
        bytes: &[u8],
    ) -> Result<()> {
        abi::write_memory(instance.state.id, offset, bytes)
    }

    fn call_function(
        &self,
        instance: &mut JsInstance,
        function: &JsFunction,
        args: &[Value],
    ) -> Result<Option<Value>> {
        ensure!(
            Rc::ptr_eq(&instance.state, &function.state),
            "Wasm function belongs to a different instance"
        );
        abi::call_export(function.state.id, &function.name, args)
    }
}

/// JavaScript-backed plugin runtime.
pub struct WasmPluginRuntime {
    inner: swc_next_plugin_runtime::WasmPluginRuntime<JsRuntime>,
}

impl WasmPluginRuntime {
    pub fn new() -> Result<Self> {
        Ok(Self {
            inner: swc_next_plugin_runtime::WasmPluginRuntime::new(JsRuntime::new())?,
        })
    }

    /// # Safety
    ///
    /// The plugin must be trusted and built against the matching SDK.
    pub unsafe fn compile(&self, wasm: &[u8]) -> Result<WasmPlugin> {
        unsafe { self.inner.compile(wasm) }
    }

    /// Return the prepared AST provider shared by this runtime.
    pub fn provider(&self) -> Arc<Prepared> {
        self.inner.provider()
    }

    pub fn instantiation(
        &self,
        plugins: &[WasmPlugin],
        options: Vec<String>,
    ) -> Result<(WasmPluginInstance, Vec<InstantiatedWasmPlugin>)> {
        self.inner.instantiation(plugins, options)
    }
}

pub type WasmPluginInstance = swc_next_plugin_runtime::WasmPluginInstance<JsRuntime>;
pub type InstantiatedWasmPlugin = swc_next_plugin_runtime::InstantiatedWasmPlugin<JsRuntime>;
pub type AstHandle<'inst, 'ast> = swc_next_plugin_runtime::AstHandle<'inst, 'ast, JsRuntime>;

/// Return the current time in milliseconds from the host JavaScript runtime.
pub fn js_runtime_now_ms() -> f64 {
    abi::now_ms()
}
