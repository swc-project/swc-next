use std::{
    any::Any,
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
};

use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use swc_next_plugin_runtime::{HostContext, HostImport, Runtime, Value, ValueType};
use wasmtime::{
    AsContextMut, Config, Engine, Extern, ExternType, Func, Inlining, Instance,
    Memory as WasmMemory, Module, Store, Val, ValType,
};

mod cache;

pub use swc_next_plugin_runtime::WasmPlugin;

/// Wasmtime-backed runtime for SWC Next Wasm plugins.
pub struct WasmtimeRuntime {
    engine: Engine,
    cache: cache::Cache,
    modules: Mutex<HashMap<[u8; 32], Module>>,
}

impl WasmtimeRuntime {
    pub fn new(cache_dir: Option<&Path>) -> Result<Self> {
        let directory = match cache_dir {
            Some(dir) => dir.to_path_buf(),
            None => directories::ProjectDirs::from("rs", "SWC", "SWC Next")
                .context("could not determine the SWC Next cache directory")?
                .cache_dir()
                .join("wasm-plugins"),
        };
        let mut config = Config::new();
        config.compiler_inlining(Inlining::Yes);
        let engine = Engine::new(&config)?;
        let cache = cache::Cache::new(directory, &engine);
        Ok(Self {
            engine,
            cache,
            modules: Mutex::new(HashMap::new()),
        })
    }
}

pub struct WasmtimeInstance {
    store: Store<StoreData>,
    instance: Instance,
    memory: WasmMemory,
}

impl Runtime for WasmtimeRuntime {
    type Plugin = Module;
    type Instance = WasmtimeInstance;
    type Function = Func;

    fn load_plugin(&self, wasm: &[u8]) -> Result<Module> {
        let key: [u8; 32] = Sha256::digest(wasm).into();
        if let Some(module) = self
            .modules
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&key)
            .cloned()
        {
            return Ok(module);
        }
        let disk_key = self.cache.key(&key);
        // SAFETY: The caller guarantees the cache directory is trusted.
        let module = if let Some(module) = unsafe { self.cache.load(&disk_key, &self.engine) } {
            module
        } else {
            let module = Module::from_binary(&self.engine, wasm)?;
            self.cache.store(&disk_key, &module);
            module
        };
        self.modules
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(key, module.clone());
        Ok(module)
    }

    fn inject_imports<D: 'static>(
        &self,
        plugin: &Module,
        store_data: D,
        imports: Vec<HostImport>,
    ) -> Result<WasmtimeInstance> {
        let mut store = Store::new(
            &self.engine,
            StoreData {
                store_data: Box::new(store_data),
                memory: None,
            },
        );
        let mut provided = imports
            .into_iter()
            .map(|import| ((import.module.clone(), import.name.clone()), import))
            .collect::<HashMap<_, _>>();
        let mut externs = Vec::new();
        for import in plugin.imports() {
            let module = import.module();
            let name = import.name();
            let host = provided
                .remove(&(module.to_owned(), name.to_owned()))
                .with_context(|| format!("missing host import `{module}.{name}`"))?;
            let ExternType::Func(ty) = import.ty() else {
                bail!("unsupported import type for `{module}.{name}`");
            };
            let HostImport {
                params,
                results,
                function,
                ..
            } = host;
            ensure!(
                types_match(ty.params(), &params),
                "host import `{module}.{name}` parameter mismatch"
            );
            ensure!(
                types_match(ty.results(), &results),
                "host import `{module}.{name}` result mismatch"
            );
            let callback = Arc::new(Mutex::new(function));
            let result_types = results;
            let func = Func::new(&mut store, ty, move |mut caller, args, out| {
                let values = val_args_to_values(args).map_err(wasmtime::Error::from_anyhow)?;
                let outcome = {
                    let mut context = WasmtimeHostContext {
                        caller: &mut caller,
                    };
                    let mut callback = callback.lock().unwrap_or_else(|error| error.into_inner());
                    callback(&mut context, &values)
                }
                .map_err(wasmtime::Error::from_anyhow)?;
                write_results(out, &result_types, outcome).map_err(wasmtime::Error::from_anyhow)
            });
            externs.push(func.into());
        }
        let instance = Instance::new(&mut store, plugin, &externs)?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .context("missing main plugin memory")?;
        store.data_mut().memory = Some(memory);
        Ok(WasmtimeInstance {
            store,
            instance,
            memory,
        })
    }

    fn function(&self, instance: &mut WasmtimeInstance, name: &str) -> Result<Func> {
        instance
            .instance
            .get_func(&mut instance.store, name)
            .with_context(|| format!("missing export {name}"))
    }

    fn read_memory_buffer(
        &self,
        instance: &WasmtimeInstance,
        offset: u32,
        buf: &mut [u8],
    ) -> Result<()> {
        let end = offset
            .checked_add(u32::try_from(buf.len()).context("memory read overflow")?)
            .context("memory read overflow")?;
        let range = offset as usize..end as usize;
        let bytes = instance
            .memory
            .data(&instance.store)
            .get(range)
            .context("memory read out of bounds")?;
        buf.copy_from_slice(bytes);
        Ok(())
    }

    fn write_memory_buffer(
        &self,
        instance: &mut WasmtimeInstance,
        offset: u32,
        bytes: &[u8],
    ) -> Result<()> {
        let end = offset
            .checked_add(u32::try_from(bytes.len()).context("memory write overflow")?)
            .context("memory write overflow")?;
        let range = offset as usize..end as usize;
        let dest = instance
            .memory
            .data_mut(&mut instance.store)
            .get_mut(range)
            .context("memory write out of bounds")?;
        dest.copy_from_slice(bytes);
        Ok(())
    }

    fn call_function(
        &self,
        instance: &mut WasmtimeInstance,
        function: &Func,
        args: &[Value],
    ) -> Result<Option<Value>> {
        call_func(&mut instance.store, function, args)
    }
}

struct StoreData {
    store_data: Box<dyn Any>,
    memory: Option<WasmMemory>,
}

struct WasmtimeHostContext<'a, 'b> {
    caller: &'a mut wasmtime::Caller<'b, StoreData>,
}

impl HostContext for WasmtimeHostContext<'_, '_> {
    fn store_data(&self) -> &dyn Any {
        &*self.caller.data().store_data
    }

    fn store_data_mut(&mut self) -> &mut dyn Any {
        &mut *self.caller.data_mut().store_data
    }

    fn read_memory(&self, offset: u32, buf: &mut [u8]) -> Result<()> {
        let memory = self
            .caller
            .data()
            .memory
            .context("Wasm plugin memory is not initialized")?;
        let end = offset
            .checked_add(u32::try_from(buf.len()).context("memory read overflow")?)
            .context("memory read overflow")?;
        let range = offset as usize..end as usize;
        let bytes = memory
            .data(&*self.caller)
            .get(range)
            .context("memory read out of bounds")?;
        buf.copy_from_slice(bytes);
        Ok(())
    }

    fn write_memory(&mut self, offset: u32, bytes: &[u8]) -> Result<()> {
        let memory = self
            .caller
            .data()
            .memory
            .context("Wasm plugin memory is not initialized")?;
        let end = offset
            .checked_add(u32::try_from(bytes.len()).context("memory write overflow")?)
            .context("memory write overflow")?;
        let range = offset as usize..end as usize;
        let dest = memory
            .data_mut(&mut *self.caller)
            .get_mut(range)
            .context("memory write out of bounds")?;
        dest.copy_from_slice(bytes);
        Ok(())
    }

    fn call_export(&mut self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let Some(Extern::Func(function)) = self.caller.get_export(name) else {
            bail!("missing export `{name}`");
        };
        call_func(&mut *self.caller, &function, args)
    }
}

fn call_func(
    mut store: impl AsContextMut,
    function: &Func,
    args: &[Value],
) -> Result<Option<Value>> {
    let params = args
        .iter()
        .map(|value| value_to_val(*value))
        .collect::<Result<Vec<_>>>()?;
    let result_types = function.ty(&store).results().collect::<Vec<_>>();
    let mut results = result_types
        .into_iter()
        .map(|ty| match ty {
            ValType::I32 => Ok(Val::I32(0)),
            ValType::I64 => Ok(Val::I64(0)),
            _ => bail!("unsupported Wasm ABI result type"),
        })
        .collect::<Result<Vec<_>>>()?;
    function.call(&mut store, &params, &mut results)?;
    match results.as_slice() {
        [] => Ok(None),
        [Val::I32(value)] => Ok(Some(Value::I32(*value as u32))),
        [Val::I64(value)] => Ok(Some(Value::I64(*value as u64))),
        [_] => bail!("unsupported Wasm ABI result type"),
        _ => bail!("Wasm ABI function returned multiple values"),
    }
}

fn types_match(types: impl ExactSizeIterator<Item = ValType>, expected: &[ValueType]) -> bool {
    if types.len() != expected.len() {
        return false;
    }
    types
        .zip(expected.iter().copied())
        .all(|(ty, expected)| match ty {
            ValType::I32 => expected == ValueType::I32,
            ValType::I64 => expected == ValueType::I64,
            _ => false,
        })
}

fn value_to_val(value: Value) -> Result<Val> {
    match value {
        Value::I32(value) => Ok(Val::I32(value as i32)),
        Value::I64(value) => Ok(Val::I64(value as i64)),
    }
}

fn val_to_value(value: &Val) -> Result<Value> {
    match *value {
        Val::I32(value) => Ok(Value::I32(value as u32)),
        Val::I64(value) => Ok(Value::I64(value as u64)),
        _ => bail!("unsupported Wasm ABI value type"),
    }
}

fn val_args_to_values(args: &[Val]) -> Result<Vec<Value>> {
    args.iter().map(val_to_value).collect()
}

fn write_results(out: &mut [Val], result_types: &[ValueType], result: Option<Value>) -> Result<()> {
    ensure!(
        out.len() == result_types.len(),
        "host function result count mismatch"
    );
    match (result_types, result) {
        ([], None) => Ok(()),
        ([ValueType::I32], Some(Value::I32(value))) => {
            out[0] = Val::I32(value as i32);
            Ok(())
        }
        ([ValueType::I64], Some(Value::I64(value))) => {
            out[0] = Val::I64(value as i64);
            Ok(())
        }
        _ => bail!("host function result does not match signature"),
    }
}

pub struct WasmPluginRuntime {
    inner: swc_next_plugin_runtime::WasmPluginRuntime<WasmtimeRuntime>,
}

impl WasmPluginRuntime {
    pub fn new(cache_dir: Option<&Path>) -> Result<Self> {
        let runtime = WasmtimeRuntime::new(cache_dir)?;
        Ok(Self {
            inner: swc_next_plugin_runtime::WasmPluginRuntime::new(runtime)?,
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

pub type WasmPluginInstance = swc_next_plugin_runtime::WasmPluginInstance<WasmtimeRuntime>;
pub type InstantiatedWasmPlugin = swc_next_plugin_runtime::InstantiatedWasmPlugin<WasmtimeRuntime>;
pub type AstHandle<'a> = swc_next_plugin_runtime::AstHandle<'a, WasmtimeRuntime>;
