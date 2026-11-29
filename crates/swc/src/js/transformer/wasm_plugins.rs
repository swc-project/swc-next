//! Sandboxed Wasmtime host for general-purpose v2 Wasm transform plugins.
//! See `include/wasm-transform-plugins.md` and `crates/swc_plugin`.

use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

use swc_next_allocator::{Allocator, vec::ArenaVec};
use swc_next_ecma_ast::{AstCtx, ffi2};
use swc_next_plugin::abi::{ABI_VERSION, AST_LAYOUT_FINGERPRINT, WASM_ERROR_FLAG};
use wasmtime::{
    Config, Engine, InstanceAllocationStrategy, InstancePre, Linker, Module,
    PoolingAllocationConfig, Store, StoreLimits, StoreLimitsBuilder,
};

pub use swc_next_plugin::Stage as PluginStage;

use super::v1::{self, Hooks, Stage};
use crate::js::{JsOutput, JsTransformApiOptions};

const MAX_MODULE: usize = 16 * 1024 * 1024;
const MAX_MESSAGE: usize = 32 * 1024 * 1024;
const MAX_MEMORY_BYTES: usize = 128 * 1024 * 1024;
const MAX_TABLE_ELEMENTS: usize = 10_000;
const FUEL: u64 = 100_000_000;

static ENGINE: LazyLock<Result<Engine, String>> = LazyLock::new(|| {
    let mut pooling = PoolingAllocationConfig::default();
    pooling
        .total_core_instances(16)
        .total_memories(16)
        .max_memories_per_module(1)
        .max_memory_size(MAX_MEMORY_BYTES)
        .total_tables(16)
        .max_tables_per_module(1)
        .table_elements(MAX_TABLE_ELEMENTS);

    let mut config = Config::new();
    config
        .consume_fuel(true)
        .max_wasm_stack(512 * 1024)
        .allocation_strategy(InstanceAllocationStrategy::Pooling(pooling));
    Engine::new(&config).map_err(|error| error.to_string())
});

struct PreparedPlugin {
    instance_pre: InstancePre<StoreLimits>,
}

static MODULES: LazyLock<Mutex<HashMap<PathBuf, Arc<PreparedPlugin>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// One Wasm transform plugin pass, addressed by an absolute `.wasm` module path.
pub struct WasmPlugin<P> {
    pub path: P,
    pub config: String,
    pub stage: PluginStage,
}

fn load(engine: &Engine, path: &Path) -> Result<Arc<PreparedPlugin>, String> {
    if !path.is_absolute() {
        return Err("expected an absolute Wasm module path".into());
    }
    if let Some(existing) = MODULES.lock().unwrap().get(path) {
        return Ok(Arc::clone(existing));
    }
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
    let module = Module::from_binary(engine, &bytes)
        .map_err(|error| format!("compile failed: {error:#}"))?;
    let linker = Linker::<StoreLimits>::new(engine);
    #[cfg(feature = "transform_plugin_timing")]
    let linker = {
        let mut linker = linker;
        linker
            .func_wrap("swc_next_bench", "clock", super::plugin_timing::now)
            .map_err(|error| format!("linker setup failed: {error:#}"))?;
        linker
            .func_wrap("swc_next_bench", "record", super::plugin_timing::logic)
            .map_err(|error| format!("linker setup failed: {error:#}"))?;
        linker
            .func_wrap(
                "swc_next_bench",
                "record_edits",
                super::plugin_timing::edit_count,
            )
            .map_err(|error| format!("linker setup failed: {error:#}"))?;
        linker
    };
    let instance_pre = linker
        .instantiate_pre(&module)
        .map_err(|error| format!("link failed: {error:#}"))?;
    let prepared = Arc::new(PreparedPlugin { instance_pre });
    let mut modules = MODULES.lock().unwrap();
    Ok(Arc::clone(
        modules.entry(path.to_owned()).or_insert(prepared),
    ))
}

enum PassOutput {
    Unchanged,
    /// Validated AST buffer ready to feed into the next Wasm pass without re-serializing.
    ModifiedBytes(Vec<u8>),
    /// Validated and materialized directly into the host's AST arena (last pass in stage).
    Applied,
}

#[allow(clippy::too_many_arguments)]
fn invoke<'a>(
    engine: &Engine,
    prepared: &PreparedPlugin,
    ast_bytes: &[u8],
    ast: &mut AstCtx<'a>,
    allocator: &'a Allocator,
    filename: &[u8],
    config: &[u8],
    stage: u32,
    has_next_pass: bool,
) -> Result<PassOutput, String> {
    let total = ast_bytes
        .len()
        .checked_add(filename.len())
        .and_then(|size| size.checked_add(config.len()))
        .filter(|&size| size <= MAX_MESSAGE)
        .ok_or_else(|| "combined AST, filename, and config exceed the ABI limit".to_owned())?;

    let limits = StoreLimitsBuilder::new()
        .memory_size(MAX_MEMORY_BYTES)
        .table_elements(MAX_TABLE_ELEMENTS)
        .instances(1)
        .memories(1)
        .tables(1)
        .build();
    let mut store = Store::new(engine, limits);
    store.limiter(|limits: &mut StoreLimits| limits);
    store
        .set_fuel(FUEL)
        .map_err(|error| format!("{error:#}"))?;

    let instance = prepared
        .instance_pre
        .instantiate(&mut store)
        .map_err(|error| format!("{error:#}"))?;
    let version = instance
        .get_typed_func::<(), u32>(&mut store, "swc_next_plugin_abi")
        .map_err(|error| format!("{error:#}"))?;
    if version
        .call(&mut store, ())
        .map_err(|error| format!("{error:#}"))?
        != ABI_VERSION
    {
        return Err("unsupported Wasm transform plugin ABI".into());
    }
    let fingerprint = instance
        .get_typed_func::<(), u64>(&mut store, "swc_next_plugin_ast_fingerprint")
        .map_err(|error| format!("{error:#}"))?;
    if fingerprint
        .call(&mut store, ())
        .map_err(|error| format!("{error:#}"))?
        != AST_LAYOUT_FINGERPRINT
    {
        return Err("incompatible Wasm transform plugin AST layout".into());
    }
    let memory = instance
        .get_memory(&mut store, "memory")
        .ok_or_else(|| "missing Wasm plugin memory export".to_owned())?;
    if memory.ty(&store).is_64() {
        return Err("Wasm plugin ABI requires memory32".into());
    }
    let allocate = instance
        .get_typed_func::<u32, u32>(&mut store, "swc_next_plugin_alloc")
        .map_err(|error| format!("{error:#}"))?;
    let transform = instance
        .get_typed_func::<(u32, u32, u32, u32, u32), u64>(&mut store, "swc_next_plugin_transform")
        .map_err(|error| format!("{error:#}"))?;

    let input = allocate
        .call(&mut store, total as u32)
        .map_err(|error| format!("{error:#}"))?;
    if input == 0 {
        return Err("Wasm plugin could not allocate input".into());
    }
    let filename_start = (input as usize)
        .checked_add(ast_bytes.len())
        .ok_or_else(|| "invalid Wasm plugin input pointer".to_owned())?;
    let config_start = filename_start
        .checked_add(filename.len())
        .ok_or_else(|| "invalid Wasm plugin input pointer".to_owned())?;

    memory
        .write(&mut store, input as usize, ast_bytes)
        .map_err(|error| format!("{error:#}"))?;
    if !filename.is_empty() {
        memory
            .write(&mut store, filename_start, filename)
            .map_err(|error| format!("{error:#}"))?;
    }
    if !config.is_empty() {
        memory
            .write(&mut store, config_start, config)
            .map_err(|error| format!("{error:#}"))?;
    }

    let result = transform
        .call(
            &mut store,
            (
                input,
                ast_bytes.len() as u32,
                filename.len() as u32,
                config.len() as u32,
                stage,
            ),
        )
        .map_err(|error| format!("{error:#}"))?;

    if result == 0 {
        return Ok(PassOutput::Unchanged);
    }

    let raw_length = (result >> 32) as u32;
    let is_error = (raw_length & WASM_ERROR_FLAG) != 0;
    let length = (raw_length & !WASM_ERROR_FLAG) as usize;
    let start = (result as u32) as usize;
    let end = start.checked_add(length);
    let data = end
        .filter(|_| length <= MAX_MESSAGE)
        .and_then(|end| memory.data(&store).get(start..end))
        .ok_or_else(|| {
            "Wasm plugin output is outside memory or exceeds the ABI limit".to_owned()
        })?;

    if is_error {
        let message = std::str::from_utf8(data).map_err(|_| "invalid diagnostic UTF-8")?;
        return Err(format!("guest diagnostic: {message}"));
    }

    let temporary = Allocator::default();
    let borrowed = ffi2::deserialize(data, &[], &temporary)
        .map_err(|error| format!("invalid AST output: {error}"))?;
    if borrowed.source().as_bytes() != ast.source().as_bytes() {
        return Err("invalid AST output: AST source does not match host source".into());
    }

    if has_next_pass {
        return Ok(PassOutput::ModifiedBytes(data.to_vec()));
    }

    replace_host_ast(ast, allocator, &borrowed)?;
    Ok(PassOutput::Applied)
}

fn replace_host_ast<'a>(
    ast: &mut AstCtx<'a>,
    allocator: &'a Allocator,
    borrowed: &ffi2::BorrowedAst<'_>,
) -> Result<(), String> {
    let mut replacement = borrowed
        .to_owned_with_source(ast.source(), allocator)
        .map_err(|error| format!("invalid AST output: {error}"))?;
    let mut comments = ArenaVec::with_capacity_in(ast.comments().len(), allocator);
    comments.extend_from_slice_copy(ast.comments());
    unsafe { replacement.ast_mut() }.set_attached_comments(comments);
    *ast = replacement;
    Ok(())
}

struct WasmHooks<'a, P> {
    plugins: &'a [WasmPlugin<P>],
    filename: Option<String>,
}

impl<P: AsRef<Path>> Hooks for WasmHooks<'_, P> {
    const HAS_BEFORE_CODEGEN: bool = true;
    type Error = String;

    fn run_plugins<'a>(
        &mut self,
        stage: Stage,
        ast: &mut AstCtx<'a>,
        allocator: &'a Allocator,
    ) -> Result<bool, String> {
        let target_stage = match stage {
            Stage::AfterParse => PluginStage::AfterParse,
            Stage::BeforeCodegen => PluginStage::BeforeCodegen,
        };
        let matching: Vec<(usize, &WasmPlugin<P>)> = self
            .plugins
            .iter()
            .enumerate()
            .filter(|(_, plugin)| plugin.stage == target_stage)
            .collect();
        if matching.is_empty() {
            return Ok(false);
        }

        let filename = self.filename.as_deref().unwrap_or("").as_bytes();
        let mut cached_bytes: Option<Vec<u8>> = None;
        let mut pending_apply = false;
        let mut changed = false;

        for (pos, &(index, plugin)) in matching.iter().enumerate() {
            let has_next = pos + 1 < matching.len();
            let path = plugin.path.as_ref();
            let run = || -> Result<PassOutput, String> {
                let engine = ENGINE.as_ref().map_err(Clone::clone)?;
                let prepared = load(engine, path)?;
                if cached_bytes.is_none() {
                    ffi2::split_export_specifier_names(unsafe { ast.ast_mut() });
                    cached_bytes = Some(
                        ffi2::serialize_ast(unsafe { ast.ast() })
                            .map_err(|error| error.to_string())?,
                    );
                }
                let input_bytes = cached_bytes.as_deref().unwrap();
                let outcome = invoke(
                    engine,
                    &prepared,
                    input_bytes,
                    ast,
                    allocator,
                    filename,
                    plugin.config.as_bytes(),
                    target_stage as u32,
                    has_next,
                )?;
                if let PassOutput::ModifiedBytes(next_bytes) = outcome {
                    cached_bytes = Some(next_bytes);
                    pending_apply = true;
                    return Ok(PassOutput::ModifiedBytes(Vec::new()));
                }
                if matches!(outcome, PassOutput::Applied) {
                    pending_apply = false;
                }
                if !has_next && pending_apply {
                    let temporary = Allocator::default();
                    let final_bytes = cached_bytes.as_deref().unwrap();
                    // SAFETY: `final_bytes` was validated by `ffi2::deserialize` when produced.
                    let borrowed = unsafe { ffi2::deserialize_unchecked(final_bytes, &[], &temporary) }
                        .map_err(|error| format!("invalid AST output: {error}"))?;
                    replace_host_ast(ast, allocator, &borrowed)?;
                    pending_apply = false;
                }
                Ok(outcome)
            };
            #[cfg(feature = "transform_plugin_timing")]
            let result = super::plugin_timing::stage(run);
            #[cfg(not(feature = "transform_plugin_timing"))]
            let result = {
                let mut run = run;
                run()
            };
            match result.map_err(|error| {
                format!("Wasm transform plugin #{index} {}: {error}", path.display())
            })? {
                PassOutput::Unchanged => {}
                PassOutput::ModifiedBytes(_) | PassOutput::Applied => changed = true,
            }
        }
        Ok(changed)
    }
}

/// Run isolated Wasm passes in configuration order using the v2 general-purpose full-AST ABI.
/// Parse and compiler diagnostics are returned in `JsOutput`; plugin failures are `Err`.
pub fn transform_js_with_wasm_plugins<P: AsRef<Path>>(
    source: &str,
    options: JsTransformApiOptions,
    plugins: &[WasmPlugin<P>],
) -> Result<JsOutput, String> {
    let filename = options
        .transformer
        .as_ref()
        .and_then(|transformer| transformer.filename.clone())
        .or_else(|| options.filename.clone());
    v1::transform_with_hooks::<true, _>(
        source,
        options,
        &mut WasmHooks { plugins, filename },
    )
}
