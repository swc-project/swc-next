//! JavaScript WebAssembly runtime implementation for SWC Next Wasm plugins.
//!
//! This runtime instantiates the relinked plugin module through the host's
//! `WebAssembly` JavaScript API and keeps the per-plugin options import in a
//! shared JavaScript closure.

#![cfg(all(target_arch = "wasm32", target_os = "unknown"))]

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use anyhow::{Context, Result, anyhow, bail, ensure};
use js_sys::{Array, BigInt, Function, Object, Reflect, Uint8Array, WebAssembly};
use sha2::{Digest, Sha256};
use swc_next_plugin_runtime::{Memory as PluginMemory, Runtime, Value};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

pub use swc_next_plugin_runtime::WasmPlugin;

/// JavaScript `WebAssembly` runtime for SWC Next Wasm plugins.
pub struct JsRuntime {
    modules: RefCell<HashMap<[u8; 32], WebAssembly::Module>>,
}

impl JsRuntime {
    pub fn new() -> Self {
        Self {
            modules: RefCell::new(HashMap::new()),
        }
    }
}

impl Default for JsRuntime {
    fn default() -> Self {
        Self::new()
    }
}

/// An instantiated plugin module and its per-instance options import state.
pub struct JsInstance {
    _instance: WebAssembly::Instance,
    exports: Object,
    memory: WebAssembly::Memory,
    state: Rc<RefCell<OptionsState>>,
    _options: Closure<dyn FnMut(u32) -> u64>,
}

/// Read-only view of a plugin instance's exported linear memory.
pub struct JsMemory<'a> {
    memory: &'a WebAssembly::Memory,
}

struct OptionsState {
    options: Vec<String>,
    heap_alloc: Option<Function>,
    memory: Option<WebAssembly::Memory>,
    error: Option<String>,
}

impl PluginMemory for JsMemory<'_> {
    fn read(&self, offset: u32, buf: &mut [u8]) -> Result<()> {
        let len = u32::try_from(buf.len()).context("memory read overflow")?;
        let end = offset.checked_add(len).context("memory read overflow")?;
        let view = Uint8Array::new(&self.memory.buffer());
        ensure!(end <= view.length(), "memory read out of bounds");
        if !buf.is_empty() {
            view.subarray(offset, end).copy_to(buf);
        }
        Ok(())
    }
}

impl Runtime for JsRuntime {
    type Plugin = WebAssembly::Module;
    type Instance = JsInstance;
    type Function = Function;
    type Memory<'a> = JsMemory<'a>;

    fn load_plugin(&self, wasm: &[u8]) -> Result<WebAssembly::Module> {
        let key: [u8; 32] = Sha256::digest(wasm).into();
        if let Some(module) = self.modules.borrow().get(&key).cloned() {
            return Ok(module);
        }
        let bytes = Uint8Array::new_from_slice(wasm);
        let module = WebAssembly::Module::new(bytes.as_ref())
            .map_err(js_error)
            .context("compiling linked Wasm plugin module")?;
        self.modules.borrow_mut().insert(key, module.clone());
        Ok(module)
    }

    fn inject_imports(
        &self,
        plugin: &WebAssembly::Module,
        options: Vec<String>,
    ) -> Result<JsInstance> {
        let state = Rc::new(RefCell::new(OptionsState {
            options,
            heap_alloc: None,
            memory: None,
            error: None,
        }));
        let options_state = Rc::clone(&state);
        let options_closure: Closure<dyn FnMut(u32) -> u64> =
            Closure::new(move |index| plugin_options(&options_state, index));

        let env = Object::new();
        let defined = Reflect::set(
            env.as_ref(),
            &JsValue::from_str("swc_plugin_get_options"),
            options_closure.as_ref(),
        )
        .map_err(js_error)?;
        ensure!(defined, "failed to define plugin options import");
        let imports = Object::new();
        let defined = Reflect::set(imports.as_ref(), &JsValue::from_str("env"), env.as_ref())
            .map_err(js_error)?;
        ensure!(defined, "failed to define plugin imports");

        let instance = WebAssembly::Instance::new(plugin, &imports).map_err(js_error)?;
        let exports = instance.exports();
        let memory = export::<WebAssembly::Memory>(&exports, "memory")?;
        let heap_alloc = export::<Function>(&exports, "swc_provider_heap_alloc")?;
        {
            let mut state = state.borrow_mut();
            state.memory = Some(memory.clone());
            state.heap_alloc = Some(heap_alloc);
        }
        Ok(JsInstance {
            _instance: instance,
            exports,
            memory,
            state,
            _options: options_closure,
        })
    }

    fn function(&self, instance: &mut JsInstance, name: &str) -> Result<Function> {
        export::<Function>(&instance.exports, name)
    }

    fn memory<'a>(&self, instance: &'a JsInstance) -> JsMemory<'a> {
        JsMemory {
            memory: &instance.memory,
        }
    }

    fn write_memory_buffer(
        &self,
        instance: &mut JsInstance,
        offset: u32,
        bytes: &[u8],
    ) -> Result<()> {
        let len = u32::try_from(bytes.len()).context("memory write overflow")?;
        let end = offset.checked_add(len).context("memory write overflow")?;
        let view = Uint8Array::new(&instance.memory.buffer());
        ensure!(end <= view.length(), "memory write out of bounds");
        if !bytes.is_empty() {
            view.subarray(offset, end).copy_from(bytes);
        }
        Ok(())
    }

    fn call_function(
        &self,
        instance: &mut JsInstance,
        function: &Function,
        args: &[Value],
    ) -> Result<Option<Value>> {
        let js_args = Array::new();
        for value in args {
            let value = match *value {
                Value::I32(value) => JsValue::from(value as i32),
                Value::I64(value) => JsValue::from(BigInt::from(value as i64)),
            };
            js_args.push(&value);
        }
        let result = match function.apply(&JsValue::undefined(), &js_args) {
            Ok(result) => result,
            Err(error) => {
                if let Some(error) = instance.state.borrow_mut().error.take() {
                    bail!("{error}");
                }
                return Err(js_error(error));
            }
        };
        if let Some(error) = instance.state.borrow_mut().error.take() {
            bail!("{error}");
        }
        if result.is_undefined() {
            return Ok(None);
        }
        if result.is_bigint() {
            let signed = i64::try_from(result).map_err(js_error)?;
            return Ok(Some(Value::I64(signed as u64)));
        }
        if result.as_f64().is_some() {
            let value = js_i32_bits(&result).context("invalid Wasm ABI i32 result")?;
            return Ok(Some(Value::I32(value)));
        }
        bail!("unsupported Wasm ABI result value")
    }
}

fn plugin_options(state: &Rc<RefCell<OptionsState>>, index: u32) -> u64 {
    match allocate_plugin_options(state, index) {
        Ok(value) => value,
        Err(error) => {
            let mut state = state.borrow_mut();
            if state.error.is_none() {
                state.error = Some(format!("{error:#}"));
            }
            0
        }
    }
}

fn allocate_plugin_options(state: &Rc<RefCell<OptionsState>>, index: u32) -> Result<u64> {
    let (options, heap_alloc, memory) = {
        let state = state.borrow();
        let heap_alloc = state
            .heap_alloc
            .as_ref()
            .context("Wasm plugin options imports are not initialized")?
            .clone();
        let memory = state
            .memory
            .as_ref()
            .context("Wasm plugin options imports are not initialized")?
            .clone();
        let options = state
            .options
            .get(index as usize)
            .cloned()
            .with_context(|| format!("unknown Wasm plugin index {index}"))?;
        (options, heap_alloc, memory)
    };
    let len = u32::try_from(options.len())
        .ok()
        .filter(|len| *len <= i32::MAX as u32)
        .context("Wasm plugin options exceed ABI limits")?;
    let pointer = heap_alloc
        .call2(
            &JsValue::undefined(),
            &JsValue::from(len.max(1)),
            &JsValue::from(1u32),
        )
        .map_err(js_error)?;
    let pointer = js_i32_bits(&pointer)
        .filter(|pointer| *pointer != 0)
        .context("invalid plugin options allocation")?;
    if len != 0 {
        let end = pointer
            .checked_add(len)
            .context("plugin options allocation overflow")?;
        let view = Uint8Array::new(&memory.buffer());
        ensure!(
            end <= view.length(),
            "plugin options allocation is out of bounds"
        );
        view.subarray(pointer, end).copy_from(options.as_bytes());
    }
    Ok(u64::from(pointer) | (u64::from(len) << 32))
}

fn export<T: JsCast>(exports: &Object, name: &str) -> Result<T> {
    let value = Reflect::get(exports.as_ref(), &JsValue::from_str(name))
        .map_err(js_error)
        .with_context(|| format!("failed to read export `{name}`"))?;
    if value.is_undefined() || value.is_null() {
        bail!("missing export `{name}`");
    }
    value
        .dyn_into::<T>()
        .map_err(|_| anyhow!("invalid export `{name}`"))
}

fn js_i32_bits(value: &JsValue) -> Option<u32> {
    let number = value.as_f64()?;
    if !number.is_finite()
        || number.fract() != 0.0
        || number < i32::MIN as f64
        || number > i32::MAX as f64
    {
        return None;
    }
    Some(number as i32 as u32)
}

fn js_error(value: JsValue) -> anyhow::Error {
    if let Some(message) = value.as_string() {
        return anyhow!(message);
    }
    if let Ok(message) = Reflect::get(&value, &JsValue::from_str("message"))
        && let Some(message) = message.as_string()
    {
        return anyhow!(message);
    }
    anyhow!("JavaScript error: {value:?}")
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

    pub fn instantiation(
        &self,
        plugins: &[WasmPlugin],
        options: Vec<String>,
    ) -> Result<WasmPluginInstance> {
        self.inner.instantiation(plugins, options)
    }
}

pub type WasmPluginInstance = swc_next_plugin_runtime::WasmPluginInstance<JsRuntime>;
pub type AstHandle<'a> = swc_next_plugin_runtime::AstHandle<'a, JsRuntime>;
