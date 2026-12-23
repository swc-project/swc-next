#![cfg(all(not(target_family = "wasm"), target_endian = "little"))]

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    num::NonZeroUsize,
    path::Path,
    sync::{Arc, Mutex},
};

use anyhow::{Context, Result, bail, ensure};
use lru::LruCache;
use sha2::{Digest, Sha256};
use swc_next_plugin_runtime::{
    ABI_VERSION, PLUGIN_OPTIONS_IMPORT_MODULE, PLUGIN_OPTIONS_IMPORT_NAME, Runtime, Value,
    compose::Prepared,
};
use wasmtime::{
    AsContextMut, Config, Engine, Extern, ExternType, Func, Inlining, Instance,
    Memory as WasmMemory, Module, Store, Val, ValType,
};

mod cache;

pub use swc_next_plugin_runtime::WasmPlugin;

const MODULE_CACHE_CAPACITY: usize = 16;

fn new_module_cache() -> LruCache<[u8; 32], Module> {
    LruCache::new(NonZeroUsize::new(MODULE_CACHE_CAPACITY).unwrap())
}

/// Wasmtime-backed runtime for SWC Next Wasm plugins.
pub struct WasmtimeRuntime {
    engine: Engine,
    compatibility: u64,
    cache: Option<cache::Cache>,
    modules: Mutex<LruCache<[u8; 32], Module>>,
}

impl WasmtimeRuntime {
    pub fn new() -> Result<Self> {
        Self::new_inner(None)
    }

    /// Create a runtime that persists compiled modules in `cache_dir`.
    ///
    /// # Safety
    ///
    /// `cache_dir` must be trusted: files in it may contain serialized Wasmtime
    /// modules that are loaded and executed.
    pub unsafe fn with_cache(cache_dir: &Path) -> Result<Self> {
        Self::new_inner(Some(cache::Cache::new(cache_dir.to_path_buf())))
    }

    fn new_inner(cache: Option<cache::Cache>) -> Result<Self> {
        let engine = create_engine()?;
        let mut compatibility = DefaultHasher::new();
        engine
            .precompile_compatibility_hash()
            .hash(&mut compatibility);
        Ok(Self {
            engine,
            compatibility: compatibility.finish(),
            cache,
            modules: Mutex::new(new_module_cache()),
        })
    }

    fn resolve_module(&self, provider: &Arc<Prepared>, plugins: &[WasmPlugin]) -> Result<Module> {
        let key = cache_key(self.compatibility, provider.provider_hash(), plugins);
        if let Some(module) = self
            .modules
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&key)
            .cloned()
        {
            return Ok(module);
        }
        if let Some(cache) = &self.cache
            && let Some(module) = unsafe {
                // SAFETY: `with_cache` requires the caller to trust the cache directory.
                cache.load(&key, &self.engine)
            }
        {
            self.modules
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .put(key, module.clone());
            return Ok(module);
        }
        let wasm = provider.relink(plugins)?;
        let module = Module::from_binary(&self.engine, &wasm)?;
        if let Some(cache) = &self.cache {
            cache.store(&key, &module);
        }
        self.modules
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .put(key, module.clone());
        Ok(module)
    }
}

fn create_engine() -> Result<Engine> {
    let mut config = Config::new();
    config.compiler_inlining(Inlining::Yes);
    Ok(Engine::new(&config)?)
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

    fn load_plugins(
        &self,
        provider: Arc<Prepared>,
        plugins: &[WasmPlugin],
        datas: Vec<String>,
    ) -> Result<WasmtimeInstance> {
        ensure!(
            datas.len() == plugins.len(),
            "expected one data string per Wasm plugin"
        );
        let mut store = Store::new(
            &self.engine,
            StoreData {
                provider,
                datas,
                memory: None,
            },
        );
        let plugin = self.resolve_module(&store.data().provider, plugins)?;
        let mut externs = Vec::new();
        for import in plugin.imports() {
            let module = import.module();
            let name = import.name();
            let ExternType::Func(ty) = import.ty() else {
                bail!("unsupported import type for `{module}.{name}`");
            };
            ensure!(
                module == PLUGIN_OPTIONS_IMPORT_MODULE && name == PLUGIN_OPTIONS_IMPORT_NAME,
                "unsupported host import `{module}.{name}`"
            );
            ensure!(
                matches!(ty.params().collect::<Vec<_>>().as_slice(), [ValType::I32])
                    && matches!(ty.results().collect::<Vec<_>>().as_slice(), [ValType::I64]),
                "host import `{module}.{name}` signature mismatch"
            );
            let func = Func::new(&mut store, ty, |mut caller, args, out| {
                call_plugin_options(&mut caller, args, out).map_err(wasmtime::Error::from_anyhow)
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
    provider: Arc<Prepared>,
    datas: Vec<String>,
    memory: Option<WasmMemory>,
}

fn call_plugin_options(
    caller: &mut wasmtime::Caller<'_, StoreData>,
    args: &[Val],
    out: &mut [Val],
) -> Result<()> {
    let [Val::I32(index)] = args else {
        bail!("expected plugin options index");
    };
    let value = plugin_options(caller, *index as u32)?;
    ensure!(out.len() == 1, "host function result count mismatch");
    out[0] = Val::I64(value as i64);
    Ok(())
}

fn plugin_options(caller: &mut wasmtime::Caller<'_, StoreData>, index: u32) -> Result<u64> {
    let option = caller
        .data()
        .datas
        .get(index as usize)
        .cloned()
        .with_context(|| format!("unknown Wasm plugin index {index}"))?;
    let len = u32::try_from(option.len())
        .ok()
        .filter(|len| *len <= i32::MAX as u32)
        .context("Wasm plugin options exceed ABI limits")?;
    let Some(Extern::Func(alloc)) = caller.get_export("swc_provider_heap_alloc") else {
        bail!("missing export `swc_provider_heap_alloc`");
    };
    let mut results = [Val::I32(0)];
    alloc.call(
        &mut *caller,
        &[Val::I32(len.max(1) as i32), Val::I32(1)],
        &mut results,
    )?;
    let Val::I32(pointer) = results[0] else {
        bail!("expected i32 result from Wasm function");
    };
    let pointer = pointer as u32;
    if pointer == 0 {
        bail!("invalid plugin options allocation");
    }
    if len != 0 {
        let memory = caller
            .data()
            .memory
            .context("Wasm plugin memory is not initialized")?;
        let end = pointer.checked_add(len).context("memory write overflow")?;
        let range = pointer as usize..end as usize;
        let dest = memory
            .data_mut(&mut *caller)
            .get_mut(range)
            .context("memory write out of bounds")?;
        dest.copy_from_slice(option.as_bytes());
    }
    Ok(u64::from(pointer) | (u64::from(len) << 32))
}

fn cache_key(compatibility: u64, provider_hash: &[u8; 32], plugins: &[WasmPlugin]) -> [u8; 32] {
    let mut plugin_hasher = Sha256::new();
    plugin_hasher.update(ABI_VERSION.to_le_bytes());
    plugin_hasher.update(provider_hash);
    plugin_hasher.update((plugins.len() as u64).to_le_bytes());
    for plugin in plugins {
        let bytes = plugin.bytes();
        plugin_hasher.update((bytes.len() as u64).to_le_bytes());
        plugin_hasher.update(bytes);
    }
    let plugin_key: [u8; 32] = plugin_hasher.finalize().into();
    let mut hasher = Sha256::new();
    hasher.update(compatibility.to_le_bytes());
    hasher.update(plugin_key);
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

fn value_to_val(value: Value) -> Result<Val> {
    match value {
        Value::I32(value) => Ok(Val::I32(value as i32)),
        Value::I64(value) => Ok(Val::I64(value as i64)),
    }
}

pub type WasmPluginRuntime = swc_next_plugin_runtime::WasmPluginRuntime<WasmtimeRuntime>;
pub type WasmPluginInstance = swc_next_plugin_runtime::WasmPluginInstance<WasmtimeRuntime>;
pub type InstantiatedWasmPlugin = swc_next_plugin_runtime::InstantiatedWasmPlugin<WasmtimeRuntime>;
pub type AstHandle<'inst, 'ast> = swc_next_plugin_runtime::AstHandle<'inst, 'ast, WasmtimeRuntime>;
