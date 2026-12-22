//! JavaScript WebAssembly runtime implementation for SWC Next Wasm plugins.
//!
//! This runtime instantiates the relinked plugin module through the host's
//! `WebAssembly` JavaScript API and bridges host imports to JavaScript
//! functions backed by Rust callbacks.

#![cfg(all(target_arch = "wasm32", target_os = "unknown"))]

use std::{any::Any, cell::RefCell, rc::Rc};

use anyhow::{Context, Result, anyhow, bail, ensure};
use js_sys::{Array, BigInt, Function, Object, Reflect, Uint8Array, WebAssembly};
use swc_next_plugin_runtime::{HostCallback, HostContext, HostImport, Runtime, Value, ValueType};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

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
    _instance: WebAssembly::Instance,
    exports: Object,
    memory: WebAssembly::Memory,
    state: Rc<RefCell<JsStoreData>>,
    _host_functions: Vec<Box<dyn Any>>,
}

struct JsStoreData {
    store_data: Box<dyn Any>,
    exports: Option<Object>,
    memory: Option<WebAssembly::Memory>,
    error: Option<String>,
}

/// A JavaScript function handle bound to the instance that exported it.
#[derive(Clone)]
pub struct JsFunction {
    function: Function,
    state: Rc<RefCell<JsStoreData>>,
}

unsafe impl Runtime for JsRuntime {
    type Instance = JsInstance;
    type Function = JsFunction;

    fn load_plugins<F, D: 'static>(
        &self,
        plugins: &[WasmPlugin],
        _provider_hash: &[u8; 32],
        store_data: D,
        imports: Vec<HostImport>,
        relink: F,
    ) -> Result<JsInstance>
    where
        F: FnOnce(&[WasmPlugin]) -> Result<Box<[u8]>>,
    {
        let wasm = relink(plugins)?;
        let bytes = Uint8Array::new_from_slice(&wasm);
        let plugin = WebAssembly::Module::new(bytes.as_ref())
            .map_err(js_error)
            .context("compiling linked Wasm plugin module")?;

        let state = Rc::new(RefCell::new(JsStoreData {
            store_data: Box::new(store_data),
            exports: None,
            memory: None,
            error: None,
        }));
        let import_object = Object::new();
        let mut host_functions = Vec::new();
        for import in imports {
            let module = import.module.clone();
            let name = import.name.clone();
            let (function, keepalive) = wrap_host_function(Rc::clone(&state), import)?;
            host_functions.push(keepalive);
            set_import(&import_object, &module, &name, &function)?;
        }

        let instance = WebAssembly::Instance::new(&plugin, &import_object).map_err(js_error)?;
        let exports = instance.exports();
        let memory = export::<WebAssembly::Memory>(&exports, "memory")?;
        {
            let mut state = state.borrow_mut();
            state.exports = Some(exports.clone());
            state.memory = Some(memory.clone());
        }
        Ok(JsInstance {
            _instance: instance,
            exports,
            memory,
            state,
            _host_functions: host_functions,
        })
    }

    fn function(&self, instance: &mut JsInstance, name: &str) -> Result<JsFunction> {
        Ok(JsFunction {
            function: export::<Function>(&instance.exports, name)?,
            state: Rc::clone(&instance.state),
        })
    }

    fn read_memory_buffer(&self, instance: &JsInstance, offset: u32, buf: &mut [u8]) -> Result<()> {
        read_memory(&instance.memory, offset, buf)
    }

    fn write_memory_buffer(
        &self,
        instance: &mut JsInstance,
        offset: u32,
        bytes: &[u8],
    ) -> Result<()> {
        write_memory(&instance.memory, offset, bytes)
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
        let result = match call_js_function(&function.function, args) {
            Ok(result) => result,
            Err(error) => {
                if let Some(error) = instance.state.borrow_mut().error.take() {
                    bail!("{error}");
                }
                return Err(error);
            }
        };
        if let Some(error) = instance.state.borrow_mut().error.take() {
            bail!("{error}");
        }
        Ok(result)
    }
}

struct JsHostContext<'a> {
    state: &'a mut JsStoreData,
}

impl HostContext for JsHostContext<'_> {
    fn store_data(&self) -> &dyn Any {
        &*self.state.store_data
    }

    fn store_data_mut(&mut self) -> &mut dyn Any {
        &mut *self.state.store_data
    }

    fn read_memory(&self, offset: u32, buf: &mut [u8]) -> Result<()> {
        let memory = self
            .state
            .memory
            .as_ref()
            .context("Wasm plugin memory is not initialized")?;
        read_memory(memory, offset, buf)
    }

    fn write_memory(&mut self, offset: u32, bytes: &[u8]) -> Result<()> {
        let memory = self
            .state
            .memory
            .as_ref()
            .context("Wasm plugin memory is not initialized")?;
        write_memory(memory, offset, bytes)
    }

    fn call_export(&mut self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let exports = self
            .state
            .exports
            .as_ref()
            .context("Wasm plugin exports are not initialized")?;
        let function = export::<Function>(exports, name)?;
        call_js_function(&function, args)
    }
}

macro_rules! wrap_host {
    ($state:expr, $callback:expr, $params:expr, $results:expr, ($($arg:ident),*), ($($ty:ty),*)) => {{
        let state = $state;
        let callback = $callback;
        let params = $params;
        let results = $results;
        let closure: Closure<dyn Fn($($ty),*) -> JsValue> =
            Closure::new(move |$($arg: $ty),*| {
                let args: &[JsValue] = &[$($arg),*];
                invoke_host(&state, callback, &params, &results, args)
            });
        let value: JsValue = closure.as_ref().clone();
        (value, Box::new(closure) as Box<dyn Any>)
    }};
}

fn wrap_host_function(
    state: Rc<RefCell<JsStoreData>>,
    import: HostImport,
) -> Result<(JsValue, Box<dyn Any>)> {
    let HostImport {
        params,
        results,
        function,
        ..
    } = import;
    ensure!(
        results.len() <= 1,
        "host functions support at most one result"
    );
    match params.len() {
        0 => Ok(wrap_host!(state, function, params, results, (), ())),
        1 => Ok(wrap_host!(
            state,
            function,
            params,
            results,
            (a0),
            (JsValue)
        )),
        2 => Ok(wrap_host!(
            state,
            function,
            params,
            results,
            (a0, a1),
            (JsValue, JsValue)
        )),
        3 => Ok(wrap_host!(
            state,
            function,
            params,
            results,
            (a0, a1, a2),
            (JsValue, JsValue, JsValue)
        )),
        4 => Ok(wrap_host!(
            state,
            function,
            params,
            results,
            (a0, a1, a2, a3),
            (JsValue, JsValue, JsValue, JsValue)
        )),
        5 => Ok(wrap_host!(
            state,
            function,
            params,
            results,
            (a0, a1, a2, a3, a4),
            (JsValue, JsValue, JsValue, JsValue, JsValue)
        )),
        6 => Ok(wrap_host!(
            state,
            function,
            params,
            results,
            (a0, a1, a2, a3, a4, a5),
            (JsValue, JsValue, JsValue, JsValue, JsValue, JsValue)
        )),
        7 => Ok(wrap_host!(
            state,
            function,
            params,
            results,
            (a0, a1, a2, a3, a4, a5, a6),
            (
                JsValue, JsValue, JsValue, JsValue, JsValue, JsValue, JsValue
            )
        )),
        count => bail!("host function arity {count} exceeds supported maximum of 7"),
    }
}

fn invoke_host(
    state: &Rc<RefCell<JsStoreData>>,
    callback: HostCallback,
    params: &[ValueType],
    results: &[ValueType],
    args: &[JsValue],
) -> JsValue {
    let values = match js_args_to_values(args, params) {
        Ok(values) => values,
        Err(error) => {
            set_host_error(state, &error);
            return default_host_result(results);
        }
    };
    let outcome = {
        let mut state = state.borrow_mut();
        let mut context = JsHostContext { state: &mut state };
        callback(&mut context, &values)
    };
    match outcome {
        Ok(value) => match host_result_to_js(value, results) {
            Ok(value) => value,
            Err(error) => {
                set_host_error(state, &error);
                default_host_result(results)
            }
        },
        Err(error) => {
            set_host_error(state, &error);
            default_host_result(results)
        }
    }
}

fn set_host_error(state: &Rc<RefCell<JsStoreData>>, error: &anyhow::Error) {
    let mut state = state.borrow_mut();
    if state.error.is_none() {
        state.error = Some(format!("{error:#}"));
    }
}

fn js_args_to_values(args: &[JsValue], params: &[ValueType]) -> Result<Vec<Value>> {
    ensure!(
        args.len() == params.len(),
        "host function argument count mismatch"
    );
    args.iter()
        .zip(params)
        .map(|(arg, ty)| match ty {
            ValueType::I32 => js_i32_bits(arg)
                .map(Value::I32)
                .context("invalid i32 host argument"),
            ValueType::I64 => {
                let value = i64::try_from(arg.clone()).map_err(js_error)?;
                Ok(Value::I64(value as u64))
            }
        })
        .collect()
}

fn host_result_to_js(value: Option<Value>, results: &[ValueType]) -> Result<JsValue> {
    match (results, value) {
        ([], None) => Ok(JsValue::undefined()),
        ([ValueType::I32], Some(Value::I32(value))) => Ok(JsValue::from(value as i32)),
        ([ValueType::I64], Some(Value::I64(value))) => {
            Ok(JsValue::from(BigInt::from(value as i64)))
        }
        _ => bail!("host function result does not match signature"),
    }
}

fn default_host_result(results: &[ValueType]) -> JsValue {
    match results.first() {
        Some(ValueType::I32) => JsValue::from(0),
        Some(ValueType::I64) => JsValue::from(BigInt::from(0)),
        None => JsValue::undefined(),
    }
}

fn set_import(imports: &Object, module: &str, name: &str, function: &JsValue) -> Result<()> {
    let module_key = JsValue::from_str(module);
    let module_object = match Reflect::get(imports.as_ref(), &module_key).map_err(js_error)? {
        value if value.is_undefined() || value.is_null() => {
            let object = Object::new();
            let defined =
                Reflect::set(imports.as_ref(), &module_key, object.as_ref()).map_err(js_error)?;
            ensure!(defined, "failed to define import module `{module}`");
            object
        }
        value => value
            .dyn_into::<Object>()
            .map_err(|_| anyhow!("invalid import module `{module}`"))?,
    };
    let defined = Reflect::set(module_object.as_ref(), &JsValue::from_str(name), function)
        .map_err(js_error)?;
    ensure!(defined, "failed to define host import `{module}.{name}`");
    Ok(())
}

fn read_memory(memory: &WebAssembly::Memory, offset: u32, buf: &mut [u8]) -> Result<()> {
    let len = u32::try_from(buf.len()).context("memory read overflow")?;
    let end = offset.checked_add(len).context("memory read overflow")?;
    let view = Uint8Array::new(&memory.buffer());
    ensure!(end <= view.length(), "memory read out of bounds");
    if !buf.is_empty() {
        view.subarray(offset, end).copy_to(buf);
    }
    Ok(())
}

fn write_memory(memory: &WebAssembly::Memory, offset: u32, bytes: &[u8]) -> Result<()> {
    let len = u32::try_from(bytes.len()).context("memory write overflow")?;
    let end = offset.checked_add(len).context("memory write overflow")?;
    let view = Uint8Array::new(&memory.buffer());
    ensure!(end <= view.length(), "memory write out of bounds");
    if !bytes.is_empty() {
        view.subarray(offset, end).copy_from(bytes);
    }
    Ok(())
}

fn call_js_function(function: &Function, args: &[Value]) -> Result<Option<Value>> {
    let js_args = Array::new();
    for value in args {
        let value = match *value {
            Value::I32(value) => JsValue::from(value as i32),
            Value::I64(value) => JsValue::from(BigInt::from(value as i64)),
        };
        js_args.push(&value);
    }
    let result = function
        .apply(&JsValue::undefined(), &js_args)
        .map_err(js_error)?;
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
    ) -> Result<(WasmPluginInstance, Vec<InstantiatedWasmPlugin>)> {
        self.inner.instantiation(plugins, options)
    }
}

pub type WasmPluginInstance = swc_next_plugin_runtime::WasmPluginInstance<JsRuntime>;
pub type InstantiatedWasmPlugin = swc_next_plugin_runtime::InstantiatedWasmPlugin<JsRuntime>;
pub type AstHandle<'a> = swc_next_plugin_runtime::AstHandle<'a, JsRuntime>;
