//! Wasmtime runtime for SWC Next AST plugins.
//!
//! Enable the `wasm_plugin` feature on `swc_next`. The AST provider built from
//! `swc_next_ecma_ast_provider` is bundled into this crate; `ast_tools`
//! regenerates `crates/swc/src/js/wasm_plugin/prebuilt/provider.wasm`.
//! Enable the `wasm_plugin` feature on the plugin's `swc_next_ecma_ast` dependency.
//! Build the provider in a separate Cargo invocation using the native AST backend.
//! Build each plugin as a PIC side module with `swc_next_ecma_ast::wasm_plugin!`.
//! Relink each plugin with the provider before compilation. Plugins link local
//! AST code and import shared resources from the provider instance owned by
//! [`WasmPluginRuntime::instantiation`]. Each instance owns one store and all
//! plugins instantiated in it share its memory and a single AST transfer.

use std::{ops::Range, path::Path, sync::Arc};

use swc_next_ecma_ast::AstCtx;
use swc_next_ecma_ast_provider::abi::{ABI_VERSION, DESCRIPTOR_WORDS, SECTION_COUNT, Sections};
use wasmtime::{
    Config, Engine, Global, GlobalType, Inlining, Linker, Memory, Module, Mutability, Ref, Result,
    Store, TypedFunc, Val, ValType, ensure, error::Context,
};

mod cache;
mod compose;

/// Compiles plugins with the bundled AST provider and creates temporary instances.
pub struct WasmPluginRuntime {
    engine: CachedEngine,
    provider: compose::Prepared,
    provider_module: Module,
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
        let provider =
            compose::prepare(provider::get()).context("preparing the bundled AST provider")?;
        Self::build(provider, provider::HASH, cache_dir)
    }

    fn build(
        provider: compose::Prepared,
        provider_hash: [u8; 32],
        cache_dir: Option<&Path>,
    ) -> anyhow::Result<Self> {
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
        let cache = cache::Cache::new(directory, &engine, &provider_hash);
        let provider_wasm =
            compose::relink_provider(&provider).context("relinking the bundled AST provider")?;
        let provider_module = Module::from_binary(&engine, &provider_wasm)
            .context("compiling the relinked AST provider")?;
        Ok(Self {
            engine: CachedEngine { engine, cache },
            provider,
            provider_module,
        })
    }

    /// Compile a single PIC plugin.
    ///
    /// # Safety
    ///
    /// The trust and AST requirements of [`Self::compile_plugins`] apply.
    pub unsafe fn compile(&self, wasm: &[u8]) -> anyhow::Result<WasmPlugin> {
        let layout = compose::allocation(wasm).context("reading layout of plugin")?;
        let key = self.engine.cache.key(wasm);
        // SAFETY: The caller guarantees the cache directory is trusted.
        let module = if let Some(module) =
            unsafe { self.engine.cache.load(&key, &self.engine.engine) }
        {
            module
        } else {
            let wasm = compose::relink_plugin(&self.provider, wasm).context("relinking plugin")?;
            let module = Module::from_binary(&self.engine.engine, &wasm)
                .context("compiling relinked plugin")?;
            self.engine.cache.store(&key, &module);
            module
        };
        Ok(WasmPlugin {
            inner: Arc::new(WasmPluginInner {
                module,
                layout,
                engine: self.engine.engine.clone(),
            }),
        })
    }

    /// Compile a list of PIC plugins.
    ///
    /// # Safety
    ///
    /// All plugins must be trusted, built against the matching SDK, and uphold
    /// AST handle invariants (including enum discriminants, original source
    /// bytes, and a valid program root). Each must return ownership of the live
    /// AST without retaining borrows across calls. Allow only trusted users to
    /// write the compiled-module cache: its files contain executable code
    /// produced by this runtime.
    pub unsafe fn compile_plugins(&self, plugins: &[&[u8]]) -> anyhow::Result<Vec<WasmPlugin>> {
        anyhow::ensure!(!plugins.is_empty(), "expected at least one Wasm plugin");
        plugins
            .iter()
            .map(|&wasm| {
                // SAFETY: The caller guarantees the trust and AST conditions.
                unsafe { self.compile(wasm) }
            })
            .collect()
    }

    /// Create a temporary instance with a fresh store and instantiate plugins in order.
    ///
    /// Each call creates an independent store, so concurrent instantiations and
    /// transforms do not share state.
    pub fn instantiation(&self, plugins: &[WasmPlugin]) -> anyhow::Result<WasmPluginInstance> {
        anyhow::ensure!(!plugins.is_empty(), "expected at least one Wasm plugin");
        for plugin in plugins {
            anyhow::ensure!(
                Engine::same(&plugin.inner.engine, &self.engine.engine),
                "Wasm plugin belongs to a different runtime"
            );
        }

        let mut store = Store::new(self.provider_module.engine(), ());
        let mut linker = Linker::new(self.provider_module.engine());
        let instance = linker.instantiate(&mut store, &self.provider_module)?;
        let abi =
            instance.get_typed_func::<(), u64>(&mut store, "swc_provider_host_abi_version")?;
        let abi_version = abi.call(&mut store, ())?;
        anyhow::ensure!(
            abi_version == ABI_VERSION,
            "incompatible SWC Wasm plugin ABI version {abi_version}, expected {ABI_VERSION}"
        );
        let allocate_descriptor =
            instance.get_typed_func::<(), u32>(&mut store, "swc_provider_host_alloc_descriptor")?;
        let descriptor = allocate_descriptor.call(&mut store, ())?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .context("missing main plugin memory")?;
        let alloc =
            instance.get_typed_func::<(u32, u32), u32>(&mut store, "swc_provider_heap_alloc")?;
        let table = instance
            .get_table(&mut store, "__indirect_function_table")
            .context("missing main plugin table")?;
        let reserve = instance.get_typed_func(&mut store, "swc_provider_host_prepare_input")?;
        let init = instance.get_typed_func(&mut store, "swc_provider_host_commit_input")?;
        let describe = instance.get_typed_func(&mut store, "swc_provider_host_describe_output")?;
        linker.instance(&mut store, compose::PRIMARY, instance)?;
        // Only the two immutable layout bases are rebound per plugin.
        // Already-instantiated plugins retain their original global instances.
        linker.allow_shadowing(true);

        let mut transforms = Vec::with_capacity(plugins.len());
        for (i, plugin) in plugins.iter().enumerate() {
            let inner = &plugin.inner;
            for import in inner.module.imports() {
                if let wasmtime::ExternType::Memory(ty) = import.ty() {
                    let current = memory.size(&store);
                    let minimum = ty.minimum();
                    if current < minimum {
                        memory.grow(&mut store, minimum - current)?;
                    }
                }
            }
            define_bases(&mut linker, &mut store, memory, table, &alloc, inner.layout)?;
            let guest = linker
                .instantiate(&mut store, &inner.module)
                .with_context(|| format!("instantiating plugin {i}"))?;
            transforms.push(guest.get_typed_func(&mut store, "swc_guest_transform")?);
        }

        Ok(WasmPluginInstance {
            store,
            memory,
            descriptor,
            previous_ast: None,
            reserve,
            init,
            describe,
            transforms,
        })
    }
}

/// A compiled plugin that can be instantiated by [`WasmPluginRuntime::instantiation`].
#[derive(Clone)]
pub struct WasmPlugin {
    inner: Arc<WasmPluginInner>,
}

struct WasmPluginInner {
    module: Module,
    layout: compose::Allocation,
    engine: Engine,
}

type ReserveAstParams = (u32, u32, u32, u32, u32, u32, u32);

/// A temporary store with plugins instantiated for serial transforms.
pub struct WasmPluginInstance {
    store: Store<()>,
    memory: Memory,
    // Both handles refer to allocations in this store's linear memory.
    descriptor: u32,
    previous_ast: Option<u32>,
    reserve: TypedFunc<ReserveAstParams, u32>,
    init: TypedFunc<(u32, u32, u32), u64>,
    describe: TypedFunc<(u32, u32), ()>,
    transforms: Vec<TypedFunc<(u32, u32), u32>>,
}

impl WasmPluginInstance {
    /// Run the instantiated plugins on one parsed program in order.
    ///
    /// The AST is exported to the shared guest memory once, each plugin's
    /// `swc_guest_transform` runs in order, and the result is applied back
    /// once. On failure the original AST is preserved; discard this instance.
    pub fn transform(&mut self, ast: &mut AstCtx<'_>) -> anyhow::Result<()> {
        self.transform_inner(ast).map_err(Into::into)
    }

    fn transform_inner(&mut self, ast: &mut AstCtx<'_>) -> Result<()> {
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

// The provider owns all long-lived state. Only these two immutable globals
// differ between instances of independently compiled plugins.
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

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}
