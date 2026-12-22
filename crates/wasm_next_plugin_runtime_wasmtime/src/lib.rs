use std::{collections::HashMap, path::Path, sync::Mutex};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use swc_next_plugin_runtime::{Memory as PluginMemory, Runtime, Value};
use wasmtime::{
    Config, Engine, Func, Inlining, Instance, Memory as WasmMemory, Module, Store, TypedFunc, Val,
    ValType,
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

pub struct WasmtimeMemory<'a> {
    memory: WasmMemory,
    store: &'a Store<StoreData>,
}

impl PluginMemory for WasmtimeMemory<'_> {
    fn read(&self, offset: u32, buf: &mut [u8]) -> Result<()> {
        let end = offset
            .checked_add(u32::try_from(buf.len()).context("memory read overflow")?)
            .context("memory read overflow")?;
        let range = offset as usize..end as usize;
        let bytes = self
            .memory
            .data(self.store)
            .get(range)
            .context("memory read out of bounds")?;
        buf.copy_from_slice(bytes);
        Ok(())
    }
}

impl Runtime for WasmtimeRuntime {
    type Plugin = Module;
    type Instance = WasmtimeInstance;
    type Function = Func;
    type Memory<'a> = WasmtimeMemory<'a>;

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

    fn inject_imports(&self, plugin: &Module, options: Vec<String>) -> Result<WasmtimeInstance> {
        let mut store = Store::new(
            &self.engine,
            StoreData {
                options,
                heap_alloc: None,
                memory: None,
            },
        );
        let options_func = Func::wrap(
            &mut store,
            |caller: wasmtime::Caller<'_, StoreData>, index: u32| {
                plugin_options(caller, index).map_err(wasmtime::Error::from_anyhow)
            },
        );
        let instance = Instance::new(&mut store, plugin, &[options_func.into()])?;
        let heap_alloc: TypedFunc<(u32, u32), u32> =
            instance.get_typed_func(&mut store, "swc_provider_heap_alloc")?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .context("missing main plugin memory")?;
        store.data_mut().heap_alloc = Some(heap_alloc);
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

    fn memory<'a>(&self, instance: &'a WasmtimeInstance) -> WasmtimeMemory<'a> {
        WasmtimeMemory {
            memory: instance.memory,
            store: &instance.store,
        }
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
        let params = args
            .iter()
            .map(|value| match *value {
                Value::I32(value) => Val::I32(value as i32),
                Value::I64(value) => Val::I64(value as i64),
            })
            .collect::<Vec<_>>();
        let result_types = function.ty(&instance.store).results().collect::<Vec<_>>();
        let mut results = result_types
            .into_iter()
            .map(|ty| match ty {
                ValType::I32 => Ok(Val::I32(0)),
                ValType::I64 => Ok(Val::I64(0)),
                _ => bail!("unsupported Wasm ABI result type"),
            })
            .collect::<Result<Vec<_>>>()?;
        function.call(&mut instance.store, &params, &mut results)?;
        match results.as_slice() {
            [] => Ok(None),
            [Val::I32(value)] => Ok(Some(Value::I32(*value as u32))),
            [Val::I64(value)] => Ok(Some(Value::I64(*value as u64))),
            [_] => bail!("unsupported Wasm ABI result type"),
            _ => bail!("Wasm ABI function returned multiple values"),
        }
    }
}

struct StoreData {
    options: Vec<String>,
    heap_alloc: Option<TypedFunc<(u32, u32), u32>>,
    memory: Option<WasmMemory>,
}

fn plugin_options(mut caller: wasmtime::Caller<'_, StoreData>, index: u32) -> Result<u64> {
    let (options, alloc, memory) = {
        let data = caller.data();
        let Some(alloc) = &data.heap_alloc else {
            bail!("Wasm plugin options imports are not initialized");
        };
        let Some(memory) = data.memory else {
            bail!("Wasm plugin options imports are not initialized");
        };
        let options =
            anyhow::Context::with_context(data.options.get(index as usize).cloned(), || {
                format!("unknown Wasm plugin index {index}")
            })?;
        (options, alloc.clone(), memory)
    };
    let len = anyhow::Context::context(
        u32::try_from(options.len())
            .ok()
            .filter(|len| *len <= i32::MAX as u32),
        "Wasm plugin options exceed ABI limits",
    )?;
    let ptr = alloc.call(&mut caller, (len.max(1), 1))?;
    if ptr == 0 {
        bail!("invalid plugin options allocation");
    }
    if len != 0 {
        let range = ptr as usize..ptr as usize + len as usize;
        let buffer = anyhow::Context::context(
            memory.data_mut(&mut caller).get_mut(range),
            "plugin options allocation is out of bounds",
        )?;
        buffer.copy_from_slice(options.as_bytes());
    }
    Ok(u64::from(ptr) | (u64::from(len) << 32))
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
    ) -> Result<WasmPluginInstance> {
        self.inner.instantiation(plugins, options)
    }
}

pub type WasmPluginInstance = swc_next_plugin_runtime::WasmPluginInstance<WasmtimeRuntime>;
pub type AstHandle<'a> = swc_next_plugin_runtime::AstHandle<'a, WasmtimeRuntime>;
