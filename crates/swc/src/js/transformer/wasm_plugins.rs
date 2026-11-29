use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, OnceLock},
};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::AstCtx;
use wasmtime::{Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};

use super::{
    plugin_edits::{MAX_MESSAGE, Snapshot},
    v1::{self, Hooks, Stage},
};
use crate::js::{JsOutput, JsTransformApiOptions};

const MAX_MODULE: usize = 16 * 1024 * 1024;
const FUEL: u64 = 100_000_000;
type CachedModule = Arc<OnceLock<Result<Module, String>>>;

static ENGINE: LazyLock<Result<Engine, String>> = LazyLock::new(|| {
    let mut config = Config::new();
    config.consume_fuel(true).max_wasm_stack(512 * 1024);
    Engine::new(&config).map_err(|error| error.to_string())
});

static MODULES: LazyLock<Mutex<HashMap<PathBuf, CachedModule>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// One pass, addressed by an absolute Wasm module path with opaque UTF-8 options.
pub struct WasmPlugin<P> {
    pub path: P,
    pub config: String,
}

fn load(engine: &Engine, path: &Path) -> Result<Module, String> {
    if !path.is_absolute() {
        return Err("expected an absolute Wasm module path".into());
    }
    let entry = {
        let mut modules = MODULES.lock().unwrap();
        Arc::clone(modules.entry(path.to_owned()).or_default())
    };
    entry
        .get_or_init(|| {
            let file = File::open(path).map_err(|error| error.to_string())?;
            if !file
                .metadata()
                .map_err(|error| error.to_string())?
                .is_file()
            {
                return Err("expected a regular Wasm module file".into());
            }
            let mut bytes = Vec::new();
            file.take(MAX_MODULE as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|error| error.to_string())?;
            if bytes.len() > MAX_MODULE {
                return Err("Wasm module exceeds the 16 MiB limit".into());
            }
            Module::from_binary(engine, &bytes)
                .map_err(|error| format!("compile failed: {error:#}"))
        })
        .clone()
}

fn invoke(
    engine: &Engine,
    module: &Module,
    ast: &[u8],
    config: &[u8],
) -> wasmtime::Result<Vec<u8>> {
    if config.len() > MAX_MESSAGE - ast.len() {
        return Err(wasmtime::Error::msg(
            "combined AST and config exceed the ABI limit",
        ));
    }
    let size = ast.len() + config.len();
    let limits = StoreLimitsBuilder::new()
        .memory_size(128 * 1024 * 1024)
        .table_elements(10_000)
        .instances(1)
        .memories(1)
        .tables(1)
        .build();
    let mut store = Store::new(engine, limits);
    store.limiter(|limits: &mut StoreLimits| limits);
    store.set_fuel(FUEL)?;
    let linker = Linker::<StoreLimits>::new(engine);
    #[cfg(feature = "transform_plugin_timing")]
    let linker = {
        let mut linker = linker;
        linker.func_wrap("swc_next_bench", "clock", super::plugin_timing::now)?;
        linker.func_wrap("swc_next_bench", "record", super::plugin_timing::logic)?;
        linker
    };
    let instance = linker.instantiate(&mut store, module)?;
    let version = instance.get_typed_func::<(), u32>(&mut store, "swc_next_plugin_abi")?;
    if version.call(&mut store, ())? != 1 {
        return Err(wasmtime::Error::msg(
            "unsupported Wasm transform plugin ABI",
        ));
    }
    let memory = instance
        .get_memory(&mut store, "memory")
        .ok_or_else(|| wasmtime::Error::msg("missing Wasm plugin memory export"))?;
    if memory.ty(&store).is_64() {
        return Err(wasmtime::Error::msg("Wasm plugin ABI requires memory32"));
    }
    let allocate = instance.get_typed_func::<u32, u32>(&mut store, "swc_next_plugin_alloc")?;
    let transform =
        instance.get_typed_func::<(u32, u32, u32), u64>(&mut store, "swc_next_plugin_transform")?;
    let input = allocate.call(&mut store, size as u32)?;
    if input == 0 {
        return Err(wasmtime::Error::msg("Wasm plugin could not allocate input"));
    }
    let config_start = (input as usize)
        .checked_add(ast.len())
        .ok_or_else(|| wasmtime::Error::msg("invalid Wasm plugin input pointer"))?;
    memory.write(&mut store, input as usize, ast)?;
    memory.write(&mut store, config_start, config)?;
    let result = transform.call(&mut store, (input, ast.len() as u32, config.len() as u32))?;
    let length = (result >> 32) as usize;
    if length == 0 {
        return Ok(Vec::new());
    }
    let start = (result as u32) as usize;
    let end = start.checked_add(length);
    let data = end
        .filter(|_| length <= MAX_MESSAGE)
        .and_then(|end| memory.data(&store).get(start..end))
        .ok_or_else(|| {
            wasmtime::Error::msg("Wasm plugin output is outside memory or exceeds the ABI limit")
        })?;
    Ok(data.to_vec())
}

struct WasmHooks<'plugins, P>(&'plugins [WasmPlugin<P>]);

impl<P: AsRef<Path>> Hooks for WasmHooks<'_, P> {
    const HAS_BEFORE_CODEGEN: bool = false;
    type Error = String;

    fn run_plugins<'a>(
        &mut self,
        _stage: Stage,
        ast: &mut AstCtx<'a>,
        _allocator: &'a Allocator,
    ) -> Result<bool, String> {
        let mut changed = false;
        for (index, plugin) in self.0.iter().enumerate() {
            let path = plugin.path.as_ref();
            let pass = || -> Result<bool, String> {
                let engine = ENGINE.as_ref().map_err(Clone::clone)?;
                let module = load(engine, path)?;
                let snapshot = Snapshot::collect(ast)?;
                let edits = invoke(engine, &module, &snapshot.bytes, plugin.config.as_bytes())
                    .map_err(|error| format!("{error:#}"))?;
                snapshot.apply(ast, &edits)
            };
            #[cfg(feature = "transform_plugin_timing")]
            let result = super::plugin_timing::stage(pass);
            #[cfg(not(feature = "transform_plugin_timing"))]
            let result = {
                let mut pass = pass;
                pass()
            };
            changed |= result.map_err(|error| {
                format!("Wasm transform plugin #{index} {}: {error}", path.display())
            })?;
        }
        Ok(changed)
    }
}

/// Run isolated Wasm passes in configuration order after parsing and before lowering.
/// Parse and compiler diagnostics are returned in `JsOutput`; plugin failures are `Err`.
pub fn transform_js_with_wasm_plugins<P: AsRef<Path>>(
    source: &str,
    options: JsTransformApiOptions,
    plugins: &[WasmPlugin<P>],
) -> Result<JsOutput, String> {
    v1::transform_with_hooks::<true, _>(source, options, &mut WasmHooks(plugins))
}
