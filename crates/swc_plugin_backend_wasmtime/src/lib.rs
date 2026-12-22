use std::{
    any::Any,
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex, OnceLock},
};

use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use swc_next_plugin_runtime::{ABI_VERSION, HostContext, HostImport, Runtime, Value, ValueType};
use wasmtime::{
    AsContextMut, Config, Engine, Extern, ExternType, Func, Inlining, Instance,
    Memory as WasmMemory, Module, Store, Val, ValType,
};

mod cache;

pub use swc_next_plugin_runtime::WasmPlugin;

type CompileSlot = Arc<OnceLock<Result<Module, String>>>;
type CompileCache = Mutex<HashMap<[u8; 32], CompileSlot>>;

/// Wasmtime-backed runtime for SWC Next Wasm plugins.
pub struct WasmtimeRuntime {
    engine: Engine,
    cache: cache::Cache,
    compiling: CompileCache,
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
            compiling: Mutex::new(HashMap::new()),
        })
    }

    fn resolve_module<F>(
        &self,
        plugins: &[WasmPlugin],
        provider_hash: &[u8; 32],
        relink: F,
    ) -> Result<Module>
    where
        F: FnOnce(&[WasmPlugin]) -> Result<Box<[u8]>>,
    {
        let key = cache_key(provider_hash, plugins);
        let disk_key = self.cache.key(&key);
        let (slot, cached) = {
            let mut compiling = self
                .compiling
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            match compiling.get(&key) {
                Some(slot) => match slot.get() {
                    Some(Ok(module)) => (None, Some(module.clone())),
                    Some(Err(_)) => {
                        compiling.remove(&key);
                        (None, None)
                    }
                    None => (Some(slot.clone()), None),
                },
                None => (None, None),
            }
        };
        if let Some(module) = cached {
            return Ok(module);
        }

        // Cache file reads happen without holding the module cache lock, so
        // multiple threads can deserialize the same entry concurrently.
        if let Some(module) = unsafe {
            // SAFETY: The caller guarantees the cache directory is trusted.
            self.cache.load(&disk_key, &self.engine)
        } {
            let slot = slot.unwrap_or_else(|| {
                let mut compiling = self
                    .compiling
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                compiling
                    .entry(key)
                    .or_insert_with(|| Arc::new(OnceLock::new()))
                    .clone()
            });
            let _ = slot.set(Ok(module.clone()));
            return Ok(module);
        }

        let slot = match slot {
            Some(slot) => slot,
            None => {
                let mut compiling = self
                    .compiling
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                match compiling.get(&key) {
                    Some(existing) => match existing.get() {
                        Some(Ok(module)) => return Ok(module.clone()),
                        Some(Err(_)) => {
                            let slot = Arc::new(OnceLock::new());
                            compiling.insert(key, slot.clone());
                            slot
                        }
                        None => existing.clone(),
                    },
                    None => {
                        let slot = Arc::new(OnceLock::new());
                        compiling.insert(key, slot.clone());
                        slot
                    }
                }
            }
        };
        let result = slot
            .get_or_init(|| {
                let wasm = relink(plugins).map_err(|error| format!("{error:#}"))?;
                let module =
                    Module::from_binary(&self.engine, &wasm).map_err(|error| error.to_string())?;
                self.cache.store(&disk_key, &module);
                Ok(module)
            })
            .clone();
        match result {
            Ok(module) => Ok(module),
            Err(error) => {
                let mut compiling = self
                    .compiling
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                if compiling
                    .get(&key)
                    .is_some_and(|current| Arc::ptr_eq(current, &slot))
                {
                    compiling.remove(&key);
                }
                bail!("{error}")
            }
        }
    }
}

pub struct WasmtimeInstance {
    store: Store<StoreData>,
    instance: Instance,
    memory: WasmMemory,
    instance_id: Arc<()>,
}

/// A Wasmtime function handle bound to the instance that exported it.
#[derive(Clone)]
pub struct WasmtimeFunction {
    func: Func,
    instance_id: Arc<()>,
}

unsafe impl Runtime for WasmtimeRuntime {
    type Instance = WasmtimeInstance;
    type Function = WasmtimeFunction;

    fn load_plugins<F, D: 'static>(
        &self,
        plugins: &[WasmPlugin],
        provider_hash: &[u8; 32],
        store_data: D,
        imports: Vec<HostImport>,
        relink: F,
    ) -> Result<WasmtimeInstance>
    where
        F: FnOnce(&[WasmPlugin]) -> Result<Box<[u8]>>,
    {
        let plugin = self.resolve_module(plugins, provider_hash, relink)?;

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
            let result_types = results;
            let func = Func::new(&mut store, ty, move |mut caller, args, out| {
                let values = val_args_to_values(args).map_err(wasmtime::Error::from_anyhow)?;
                let outcome = {
                    let mut context = WasmtimeHostContext {
                        caller: &mut caller,
                    };
                    function(&mut context, &values)
                }
                .map_err(wasmtime::Error::from_anyhow)?;
                write_results(out, &result_types, outcome).map_err(wasmtime::Error::from_anyhow)
            });
            externs.push(func.into());
        }
        let instance = Instance::new(&mut store, &plugin, &externs)?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .context("missing main plugin memory")?;
        store.data_mut().memory = Some(memory);
        Ok(WasmtimeInstance {
            store,
            instance,
            memory,
            instance_id: Arc::new(()),
        })
    }

    fn function(&self, instance: &mut WasmtimeInstance, name: &str) -> Result<WasmtimeFunction> {
        let func = instance
            .instance
            .get_func(&mut instance.store, name)
            .with_context(|| format!("missing export {name}"))?;
        Ok(WasmtimeFunction {
            func,
            instance_id: instance.instance_id.clone(),
        })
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
        function: &WasmtimeFunction,
        args: &[Value],
    ) -> Result<Option<Value>> {
        ensure!(
            Arc::ptr_eq(&instance.instance_id, &function.instance_id),
            "Wasm function belongs to a different instance"
        );
        call_func(&mut instance.store, &function.func, args)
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

fn cache_key(provider_hash: &[u8; 32], plugins: &[WasmPlugin]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(ABI_VERSION.to_le_bytes());
    hasher.update(provider_hash);
    hasher.update((plugins.len() as u64).to_le_bytes());
    for plugin in plugins {
        let bytes = plugin.bytes();
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }
    hasher.finalize().into()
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
pub type AstHandle<'inst, 'ast> = swc_next_plugin_runtime::AstHandle<'inst, 'ast, WasmtimeRuntime>;
