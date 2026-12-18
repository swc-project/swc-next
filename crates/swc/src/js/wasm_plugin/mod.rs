//! Wasmtime runtime for SWC Next AST plugins.
//!
//! Enable the `wasm_plugin` feature on `swc_next`. The AST provider built from
//! `swc_next_ecma_ast_provider` is bundled into this crate; `ast_tools`
//! regenerates `crates/swc/src/js/wasm_plugin/prebuilt/provider.wasm`.
//! Enable the `wasm_plugin` feature on the plugin's `swc_next_ecma_ast` dependency.
//! Build the provider in a separate Cargo invocation using the native AST backend.
//! Build each plugin as a PIC side module with `swc_next_ecma_ast::wasm_plugin!`.
//! Relink each plugin with the provider before compilation. The first module owns
//! the provider state; secondary modules link local AST code and import shared
//! resources from the first through Wasmtime's linker. Each worker has one store,
//! one instance per plugin, and a single AST transfer in and out of the chain.

use std::{ops::Range, path::Path, sync::Arc};

use swc_next_ecma_ast::AstCtx;
use swc_next_ecma_ast_provider::abi::{ABI_VERSION, DESCRIPTOR_WORDS, SECTION_COUNT, Sections};
use wasmtime::{
    Config, Engine, Global, GlobalType, Inlining, Linker, Memory, Module, Mutability, Ref, Result,
    Store, TypedFunc, Val, ValType, ensure, error::Context,
};

mod cache;
mod compose;

const MAX_FULL_INLINING_BYTES: usize = 1 << 20;

/// Compiles plugins with the bundled AST provider and caches the compiled modules.
pub struct WasmPluginRuntime {
    small: CachedEngine,
    large: CachedEngine,
    provider: compose::Prepared,
    host_stack: HostStack,
}

struct CachedEngine {
    engine: Engine,
    cache: cache::Cache,
}

mod provider {
    const PROVIDER_WASM: &[u8] = include_bytes!("prebuilt/provider.wasm");
    pub(super) const HASH: [u8; 32] = decode_hex(include_bytes!("prebuilt/provider.wasm.sha2sum"));

    const fn decode_hex(hex: &[u8; 64]) -> [u8; 32] {
        let mut bytes = [0u8; 32];
        let mut index = 0;
        while index < 32 {
            bytes[index] = (hex_nibble(hex[index * 2]) << 4) | hex_nibble(hex[index * 2 + 1]);
            index += 1;
        }
        bytes
    }

    const fn hex_nibble(byte: u8) -> u8 {
        match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            b'A'..=b'F' => byte - b'A' + 10,
            _ => panic!("invalid hexadecimal digit"),
        }
    }

    #[inline]
    pub(super) fn get() -> &'static [u8] {
        #[cfg(debug_assertions)]
        {
            use sha2::Digest as _;

            static PROVIDER_HASH_CHECK: std::sync::Once = std::sync::Once::new();

            PROVIDER_HASH_CHECK.call_once(|| {
                debug_assert_eq!(
                    sha2::Sha256::digest(PROVIDER_WASM).as_slice(),
                    HASH.as_slice(),
                    "bundled AST provider does not match provider.wasm.sha2sum"
                );
            });
        }

        PROVIDER_WASM
    }
}

impl WasmPluginRuntime {
    /// Prepare the bundled AST provider and SWC's cache of compiled plugins.
    ///
    /// Writes compiled modules directly to `cache_dir`. With `None`, uses
    /// the `wasm-plugins` subdirectory of the platform's SWC Next cache directory.
    pub fn new(cache_dir: Option<&Path>) -> anyhow::Result<Self> {
        Self::with_stack(cache_dir, None)
    }

    /// Prepare a runtime for recursive plugins with a larger Wasmtime call stack
    /// (in bytes). Reserve enough native stack around every guest entry; raising
    /// the VM limit alone can exhaust the caller's thread stack. This is separate
    /// from Rust guest frames stored in Wasm linear memory.
    pub fn with_stack_size(cache_dir: Option<&Path>, bytes: usize) -> anyhow::Result<Self> {
        Self::with_stack(cache_dir, Some(bytes))
    }

    fn with_stack(cache_dir: Option<&Path>, bytes: Option<usize>) -> anyhow::Result<Self> {
        let provider =
            compose::prepare(provider::get()).context("preparing the bundled AST provider")?;
        Self::build(provider, provider::HASH, cache_dir, bytes)
    }

    fn build(
        provider: compose::Prepared,
        provider_hash: [u8; 32],
        cache_dir: Option<&Path>,
        bytes: Option<usize>,
    ) -> anyhow::Result<Self> {
        let directory = match cache_dir {
            Some(dir) => dir.to_path_buf(),
            None => directories::ProjectDirs::from("rs", "SWC", "SWC Next")
                .context("could not determine the SWC Next cache directory")?
                .cache_dir()
                .join("wasm-plugins"),
        };
        let mut config = Config::new();
        let host_stack = if let Some(bytes) = bytes {
            let reserve = bytes
                .checked_add(1 << 20)
                .context("plugin stack size overflow")?;
            config.max_wasm_stack(bytes).async_stack_size(reserve);
            HostStack(Some(reserve))
        } else {
            HostStack(None)
        };
        let mut engine = |inlining| -> anyhow::Result<CachedEngine> {
            let engine = Engine::new(config.compiler_inlining(inlining))?;
            // The cache key includes this engine's inlining policy.
            let cache = cache::Cache::new(directory.clone(), &engine, &provider_hash);
            Ok(CachedEngine { engine, cache })
        };
        Ok(Self {
            small: engine(Inlining::Yes)?,
            large: engine(Inlining::Intrinsics)?,
            provider,
            host_stack,
        })
    }

    fn compiler(&self, guest_bytes: usize) -> &CachedEngine {
        if guest_bytes <= MAX_FULL_INLINING_BYTES {
            &self.small
        } else {
            &self.large
        }
    }

    /// Compile a single PIC plugin. Equivalent to `compile_plugins(&[wasm])`.
    ///
    /// # Safety
    ///
    /// The trust and AST requirements of [`Self::compile_plugins`] apply.
    pub unsafe fn compile(&self, wasm: &[u8]) -> anyhow::Result<WasmPluginModule> {
        // SAFETY: The caller guarantees the same conditions for this one plugin.
        unsafe { self.compile_plugins(&[wasm]) }
    }

    /// Relink and compile each PIC guest independently. The first artifact owns
    /// the provider heap, memory, stack and table; later artifacts import these
    /// from it. Cache entries depend on the guest, its role, provider, ABI and
    /// engine, not on the other plugins in the list. Reordering only secondary
    /// plugins reuses their modules under the same engine policy.
    /// Up to 1 MiB of combined guest bytes use full Wasmtime inlining; larger
    /// chains use intrinsic-only inlining. Link-time accessor inlining is independent.
    ///
    /// # Safety
    ///
    /// All plugins share memory and must be trusted, built against the matching SDK,
    /// and uphold AST handle invariants (including enum discriminants, original source
    /// bytes, and a valid program root). Each must return ownership of the live AST
    /// without retaining borrows across calls. Allow only trusted users to write the
    /// compiled-module cache: its files contain executable code produced by this runtime.
    pub unsafe fn compile_plugins(&self, plugins: &[&[u8]]) -> anyhow::Result<WasmPluginModule> {
        anyhow::ensure!(!plugins.is_empty(), "expected at least one Wasm plugin");
        let size = plugins
            .iter()
            .fold(0usize, |n, g| n.saturating_add(g.len()));
        let CachedEngine { engine, cache } = self.compiler(size);
        let mut modules = Vec::with_capacity(plugins.len());
        for (i, &bytes) in plugins.iter().enumerate() {
            let role = compose::Role::at(i);
            let key = cache.key(role, bytes);
            let layout = compose::allocation(bytes)
                .with_context(|| format!("reading layout of plugin {i}"))?;
            // SAFETY: The caller guarantees the cache directory is trusted.
            let module = if let Some(module) = unsafe { cache.load(&key, engine) } {
                module
            } else {
                let wasm = compose::relink(&self.provider, bytes, role)
                    .with_context(|| format!("relinking plugin {i}"))?;
                let module = Module::from_binary(engine, &wasm)
                    .with_context(|| format!("compiling relinked plugin {i}"))?;
                cache.store(&key, &module);
                module
            };
            modules.push((module, layout));
        }
        Ok(WasmPluginModule {
            modules: modules.into(),
            host_stack: self.host_stack,
        })
    }

    /// Return one core `.wasm` binary per guest in chain order, without JIT or
    /// disk writes. A secondary binary imports `swc_main` from the first module
    /// and its immutable `env` layout bases from the loader. Its `dylink.0`
    /// header gives the required static memory and table ranges. Only combine
    /// binaries relinked against the same provider build.
    pub fn relink_plugins(&self, plugins: &[&[u8]]) -> anyhow::Result<Vec<Vec<u8>>> {
        anyhow::ensure!(!plugins.is_empty(), "expected at least one Wasm plugin");
        plugins
            .iter()
            .enumerate()
            .map(|(i, guest)| {
                let role = compose::Role::at(i);
                Ok(compose::relink(&self.provider, guest, role)
                    .with_context(|| format!("relinking plugin {i}"))?)
            })
            .collect()
    }
}

/// A compiled plugin that can instantiate independent workers.
#[derive(Clone)]
pub struct WasmPluginModule {
    modules: Arc<[(Module, compose::Allocation)]>,
    host_stack: HostStack,
}

#[derive(Clone, Copy)]
struct HostStack(Option<usize>);

impl HostStack {
    fn run<R>(self, f: impl FnOnce() -> R) -> R {
        match self.0 {
            Some(bytes) => stacker::maybe_grow(bytes, bytes, f),
            None => f(),
        }
    }
}

impl WasmPluginModule {
    /// Create a worker with its own store and shared linear memory.
    pub fn instantiate(&self) -> anyhow::Result<WasmPlugin> {
        Ok(WasmPlugin {
            module: self.clone(),
            instance: Some(self.host_stack.run(|| PluginInstance::new(self))?),
        })
    }
}

/// A plugin worker with a reusable Wasmtime store and AST provider.
pub struct WasmPlugin {
    module: WasmPluginModule,
    instance: Option<PluginInstance>,
}

impl WasmPlugin {
    /// Run this plugin on a parsed program, preserving source bytes and offsets.
    ///
    /// Obtain new node and string handles from the AST after a successful call.
    /// On guest traps or invalid descriptors, the original AST is preserved.
    /// The next invocation starts with a fresh Wasmtime store after a failure.
    pub fn transform(&mut self, ast: &mut AstCtx<'_>) -> anyhow::Result<()> {
        self.module.host_stack.run(|| self.transform_on_stack(ast))
    }

    fn transform_on_stack(&mut self, ast: &mut AstCtx<'_>) -> anyhow::Result<()> {
        let instance = match &mut self.instance {
            Some(instance) => instance,
            None => self.instance.insert(PluginInstance::new(&self.module)?),
        };
        let result = instance.transform(ast);
        if result.is_err() {
            self.instance = None;
        }
        result.map_err(Into::into)
    }
}

type ReserveAstParams = (u32, u32, u32, u32, u32, u32, u32);

struct PluginInstance {
    store: Store<()>,
    memory: Memory,
    // Both handles refer to allocations in this store's linear memory.
    descriptor: u32,
    previous_ast: Option<u32>,
    reserve: TypedFunc<ReserveAstParams, u32>,
    init: TypedFunc<(u32, u32, u32), u64>,
    transforms: Vec<TypedFunc<(u32, u32), u32>>,
    describe: TypedFunc<(u32, u32), ()>,
}

impl PluginInstance {
    fn new(chain: &WasmPluginModule) -> Result<Self> {
        let ((main, _), rest) = chain.modules.split_first().context("missing main plugin")?;
        let mut store = Store::new(main.engine(), ());
        let mut linker = Linker::new(main.engine());
        let instance = linker.instantiate(&mut store, main)?;
        let abi =
            instance.get_typed_func::<(), u64>(&mut store, "swc_provider_host_abi_version")?;
        let abi_version = abi.call(&mut store, ())?;
        ensure!(
            abi_version == ABI_VERSION,
            "incompatible SWC Wasm plugin ABI version {abi_version}, expected {ABI_VERSION}"
        );
        let allocate_descriptor =
            instance.get_typed_func::<(), u32>(&mut store, "swc_provider_host_alloc_descriptor")?;
        let descriptor = allocate_descriptor.call(&mut store, ())?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .context("missing main plugin memory")?;
        let mut transforms = Vec::with_capacity(chain.modules.len());
        transforms.push(instance.get_typed_func(&mut store, "swc_guest_transform")?);
        if !rest.is_empty() {
            linker.instance(&mut store, compose::PRIMARY, instance)?;
            // Only the two immutable layout bases are rebound per side module.
            // Already-instantiated guests retain their original global instances.
            linker.allow_shadowing(true);
            let alloc = instance
                .get_typed_func::<(u32, u32), u32>(&mut store, "swc_provider_heap_alloc")?;
            let table = instance
                .get_table(&mut store, "__indirect_function_table")
                .context("missing main plugin table")?;
            for (i, (module, layout)) in rest.iter().enumerate() {
                for import in module.imports() {
                    if let wasmtime::ExternType::Memory(ty) = import.ty() {
                        let current = memory.size(&store);
                        let minimum = ty.minimum();
                        if current < minimum {
                            memory.grow(&mut store, minimum - current)?;
                        }
                    }
                }
                define_bases(&mut linker, &mut store, memory, table, &alloc, *layout)?;
                let guest = linker
                    .instantiate(&mut store, module)
                    .with_context(|| format!("instantiating relinked plugin {}", i + 1))?;
                transforms.push(guest.get_typed_func(&mut store, "swc_guest_transform")?);
            }
        }
        Ok(Self {
            descriptor,
            previous_ast: None,
            reserve: instance.get_typed_func(&mut store, "swc_provider_host_prepare_input")?,
            init: instance.get_typed_func(&mut store, "swc_provider_host_commit_input")?,
            describe: instance.get_typed_func(&mut store, "swc_provider_host_describe_output")?,
            transforms,
            memory,
            store,
        })
    }

    fn transform(&mut self, ast: &mut AstCtx<'_>) -> Result<()> {
        let input = Sections::from_ast(ast).context("Wasm plugin input must be a program")?;
        let (nodes, extra, source_len, strings, comments) = input
            .dimensions()
            .context("AST exceeds Wasm plugin ABI limits")?;
        let previous = self.previous_ast.take().unwrap_or(0);
        let reserved_input = self
            .reserve
            .call(
                &mut self.store,
                (
                    previous,
                    self.descriptor,
                    nodes,
                    extra,
                    source_len,
                    strings,
                    comments,
                ),
            )
            .context("reserving plugin AST memory")?;
        let memory = self.memory.data_mut(&mut self.store);
        let (_, _, reserved) = read_descriptor(memory, self.descriptor)?;
        for (range, bytes) in reserved.into_iter().zip(input.bytes) {
            ensure!(
                range.len() == bytes.len(),
                "incorrect plugin input section size"
            );
            if !bytes.is_empty() {
                memory[range].copy_from_slice(bytes);
            }
        }

        let handles = self
            .init
            .call(&mut self.store, (reserved_input, input.root, input.flags))?;
        let (mut result_handle, arena) = (handles as u32, (handles >> 32) as u32);
        for (i, transform) in self.transforms.iter().enumerate() {
            result_handle = transform
                .call(&mut self.store, (result_handle, arena))
                .with_context(|| format!("executing plugin {i}"))?;
        }
        self.describe
            .call(&mut self.store, (result_handle, self.descriptor))?;

        let memory = self.memory.data(&self.store);
        let (root, flags, sections) = read_descriptor(memory, self.descriptor)?;
        let result = Sections {
            root,
            flags,
            bytes: sections.map(|section| &memory[section]),
        };
        // SAFETY: Trusted plugins must preserve the AST invariants. The
        // descriptor ranges were checked against linear memory above.
        unsafe { result.apply(ast) };

        self.previous_ast = Some(result_handle);
        Ok(())
    }
}

// The first module provides all long-lived state. Only these two immutable
// globals differ between instances of independently compiled secondary modules.
fn define_bases(
    linker: &mut Linker<()>,
    store: &mut Store<()>,
    memory: Memory,
    table: wasmtime::Table,
    alloc: &TypedFunc<(u32, u32), u32>,
    layout: compose::Allocation,
) -> Result<()> {
    let base = if layout.memory_size == 0 {
        0
    } else {
        let ptr = alloc.call(&mut *store, (layout.memory_size, layout.memory_align))?;
        ensure!(
            ptr != 0 && ptr.is_multiple_of(layout.memory_align),
            "invalid plugin allocation"
        );
        let end = ptr
            .checked_add(layout.memory_size)
            .context("plugin allocation overflow")?;
        memory
            .data_mut(&mut *store)
            .get_mut(ptr as usize..end as usize)
            .context("plugin allocation out of bounds")?
            .fill(0);
        ptr
    };
    let size = u32::try_from(table.size(&*store))?;
    let table_base = size
        .max(1)
        .checked_next_multiple_of(layout.table_align)
        .context("plugin table alignment overflow")?;
    if layout.table_size != 0 {
        let end = table_base
            .checked_add(layout.table_size)
            .context("plugin table overflow")?;
        table.grow(&mut *store, u64::from(end - size), Ref::Func(None))?;
    }
    for (name, n) in [("__memory_base", base), ("__table_base", table_base)] {
        let value = Global::new(
            &mut *store,
            GlobalType::new(ValType::I32, Mutability::Const),
            Val::I32(n as i32),
        )?;
        linker.define(&*store, "env", name, value)?;
    }
    Ok(())
}

fn read_descriptor(
    memory: &[u8],
    offset: u32,
) -> Result<(u32, u32, [Range<usize>; SECTION_COUNT])> {
    let offset = offset as usize;
    let end = offset
        .checked_add(DESCRIPTOR_WORDS * 4)
        .context("plugin AST descriptor overflow")?;
    let words = memory
        .get(offset..end)
        .context("plugin AST descriptor is out of bounds")?;
    let (chunks, _) = words.as_chunks::<4>();
    let word = |index: usize| u32::from_le_bytes(chunks[index]);
    let mut sections = std::array::from_fn(|_| 0..0);
    for (index, section) in sections.iter_mut().enumerate() {
        let start = word(2 + index * 2) as usize;
        let len = word(3 + index * 2) as usize;
        let end = start
            .checked_add(len)
            .context("plugin AST section overflow")?;
        ensure!(end <= memory.len(), "plugin AST section is out of bounds");
        *section = start..end;
    }
    Ok((word(0), word(1), sections))
}
