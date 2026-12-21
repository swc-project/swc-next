//! Wasmtime runtime for SWC Next AST plugins.
//!
//! Enable the `wasm_plugin` feature on `swc_next`. The AST provider built from
//! `swc_next_ecma_ast_provider` is bundled into this crate; `ast_tools`
//! regenerates `crates/swc/src/js/wasm_plugin/prebuilt/provider.wasm`.
//! Enable the `wasm_plugin` feature on the plugin's `swc_next_ecma_ast` dependency.
//! Build the provider in a separate Cargo invocation using the native AST backend.
//! Build each plugin as a PIC side module with `swc_next_ecma_ast::wasm_plugin!`.
//! Relink the provider and all plugins in an instance into one self-contained
//! module before compilation. Each instance owns one store and one linear memory.

use std::{
    cell::RefCell,
    collections::HashMap,
    ops::Range,
    path::Path,
    sync::{Arc, Mutex},
};

use sha2::{Digest, Sha256};
use swc_next_ecma_ast::AstCtx;
use swc_next_ecma_ast_provider::abi::{ABI_VERSION, DESCRIPTOR_WORDS, SECTION_COUNT, Sections};
use wasmtime::{
    Config, Engine, Func, Inlining, Instance, Memory, Module, Result, Store, TypedFunc, ensure,
    error::Context,
};

mod cache;
mod compose;

/// Validates plugins with the bundled AST provider and creates temporary instances.
pub struct WasmPluginRuntime {
    engine: CachedEngine,
    provider: compose::Prepared,
    modules: Mutex<HashMap<[u8; 32], Module>>,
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
        Ok(Self {
            engine: CachedEngine { engine, cache },
            provider,
            modules: Mutex::new(HashMap::new()),
        })
    }

    /// Validate a single PIC plugin.
    ///
    /// The plugin is relinked with the provider and the other plugins passed to
    /// [`WasmPluginRuntime::instantiation`].
    ///
    /// # Safety
    ///
    /// The plugin must be trusted, built against the matching SDK, and uphold
    /// AST handle invariants (including enum discriminants, original source
    /// bytes, and a valid program root). It must return ownership of the live
    /// AST without retaining borrows across calls. Allow only trusted users to
    /// write the compiled-module cache: its files contain executable code
    /// produced by this runtime.
    pub unsafe fn compile(&self, wasm: &[u8]) -> anyhow::Result<WasmPlugin> {
        compose::validate_plugin(&self.provider, wasm).context("preparing Wasm plugin")?;
        let hash: [u8; 32] = Sha256::digest(wasm).into();
        Ok(WasmPlugin {
            inner: Arc::new(WasmPluginInner {
                wasm: wasm.into(),
                hash,
                engine: self.engine.engine.clone(),
            }),
        })
    }

    fn linked_module(&self, key: &[u8; 32], plugins: &[WasmPlugin]) -> anyhow::Result<Module> {
        if let Some(module) = self
            .modules
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(key)
            .cloned()
        {
            return Ok(module);
        }
        // SAFETY: The caller guarantees the cache directory is trusted.
        let module = if let Some(module) =
            unsafe { self.engine.cache.load(key, &self.engine.engine) }
        {
            module
        } else {
            let bytes = plugins
                .iter()
                .map(|plugin| &*plugin.inner.wasm)
                .collect::<Vec<_>>();
            let wasm = compose::link(&self.provider, &bytes).context("relinking Wasm plugins")?;
            let module = Module::from_binary(&self.engine.engine, &wasm)
                .context("compiling linked Wasm plugins")?;
            self.engine.cache.store(key, &module);
            module
        };
        self.modules
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(*key, module.clone());
        Ok(module)
    }

    /// Create a temporary instance with a fresh store and the relinked plugin chain.
    ///
    /// `options` holds one options string per plugin in `plugins`.
    /// Each call creates an independent store, so concurrent instantiations and
    /// transforms do not share state.
    pub fn instantiation(
        &self,
        plugins: &[WasmPlugin],
        options: Vec<String>,
    ) -> anyhow::Result<WasmPluginInstance> {
        anyhow::ensure!(!plugins.is_empty(), "expected at least one Wasm plugin");
        anyhow::ensure!(
            options.len() == plugins.len(),
            "expected one options string per Wasm plugin"
        );
        for plugin in plugins {
            anyhow::ensure!(
                Engine::same(&plugin.inner.engine, &self.engine.engine),
                "Wasm plugin belongs to a different runtime"
            );
        }

        let hashes = plugins
            .iter()
            .map(|plugin| plugin.inner.hash)
            .collect::<Vec<_>>();
        let key = self.engine.cache.key(&hashes);
        let module = self.linked_module(&key, plugins)?;

        let mut store = Store::new(
            &self.engine.engine,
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
        let instance = Instance::new(&mut store, &module, &[options_func.into()])?;
        let heap_alloc: TypedFunc<(u32, u32), u32> =
            instance.get_typed_func(&mut store, "swc_provider_heap_alloc")?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .context("missing main plugin memory")?;
        store.data_mut().heap_alloc = Some(heap_alloc);
        store.data_mut().memory = Some(memory);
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
        let reserve: TypedFunc<ReserveAstParams, u64> =
            instance.get_typed_func(&mut store, "swc_provider_host_prepare_input")?;
        let describe: TypedFunc<(u32, u32), ()> =
            instance.get_typed_func(&mut store, "swc_provider_host_describe_output")?;
        let drop_ast: TypedFunc<(u32,), ()> =
            instance.get_typed_func(&mut store, "swc_provider_ast_ctx_drop")?;
        let mut transforms = Vec::with_capacity(plugins.len());
        for (i, plugin) in plugins.iter().enumerate() {
            let name = compose::transform_export(i);
            let transform = instance.get_typed_func::<(u32, u32), u32>(&mut store, &name)?;
            transforms.push((plugin.clone(), transform));
        }

        Ok(WasmPluginInstance {
            inner: RefCell::new(InstanceInner {
                store,
                memory,
                descriptor,
                reserve,
                describe,
                drop_ast,
                transforms,
            }),
        })
    }
}

/// A validated plugin that can be instantiated by [`WasmPluginRuntime::instantiation`].
#[derive(Clone)]
pub struct WasmPlugin {
    inner: Arc<WasmPluginInner>,
}

struct WasmPluginInner {
    wasm: Box<[u8]>,
    hash: [u8; 32],
    engine: Engine,
}

type ReserveAstParams = (u32, u32, u32, u32, u32, u32, u32, u32);

/// A handle to an AST stored in a [`WasmPluginInstance`].
///
/// `handle` is the address of the provider-owned `OwnedAst` in wasm linear memory.
/// Dropping the handle releases the AST through the provider.
pub struct AstHandle<'a> {
    instance: &'a WasmPluginInstance,
    handle: u32,
    arena: u32,
}

impl std::fmt::Debug for AstHandle<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AstHandle")
            .field("instance", &(self.instance as *const _))
            .field("handle", &self.handle)
            .field("arena", &self.arena)
            .finish()
    }
}

impl Drop for AstHandle<'_> {
    fn drop(&mut self) {
        self.instance.release_ast(self.handle);
    }
}

struct InstanceInner {
    store: Store<StoreData>,
    memory: Memory,
    // Both handles refer to allocations in this store's linear memory.
    descriptor: u32,
    reserve: TypedFunc<ReserveAstParams, u64>,
    describe: TypedFunc<(u32, u32), ()>,
    drop_ast: TypedFunc<(u32,), ()>,
    transforms: Vec<(WasmPlugin, TypedFunc<(u32, u32), u32>)>,
}

/// A temporary store with plugins instantiated for serial transforms.
pub struct WasmPluginInstance {
    inner: RefCell<InstanceInner>,
}

impl WasmPluginInstance {
    /// Write a parsed program into shared guest memory.
    ///
    /// Each call creates a new guest AST; multiple ASTs can live in the same
    /// instance simultaneously. The returned handle releases the AST on drop.
    pub fn read_ast<'a>(&'a self, ast: &AstCtx<'_>) -> anyhow::Result<AstHandle<'a>> {
        let mut inner = self.inner.borrow_mut();
        self.read_ast_inner(&mut inner, ast).map_err(Into::into)
    }

    fn read_ast_inner<'a>(
        &'a self,
        inner: &mut InstanceInner,
        ast: &AstCtx<'_>,
    ) -> Result<AstHandle<'a>> {
        let input = Sections::from_ast(ast).context("Wasm plugin input must be a program")?;
        let (nodes, extra, source_len, strings, comments) = input
            .dimensions()
            .context("AST exceeds Wasm plugin ABI limits")?;
        let handles = inner
            .reserve
            .call(
                &mut inner.store,
                (
                    inner.descriptor,
                    nodes,
                    extra,
                    source_len,
                    strings,
                    comments,
                    input.root,
                    input.flags,
                ),
            )
            .context("reserving plugin AST memory")?;
        let memory = inner.memory.data_mut(&mut inner.store);
        let (_, _, reserved) = read_descriptor(memory, inner.descriptor)?;
        for (range, bytes) in reserved.into_iter().zip(input.bytes) {
            ensure!(
                range.len() == bytes.len(),
                "incorrect plugin input section size"
            );
            if !bytes.is_empty() {
                memory[range].copy_from_slice(bytes);
            }
        }
        Ok(AstHandle {
            instance: self,
            handle: handles as u32,
            arena: (handles >> 32) as u32,
        })
    }

    /// Run one instantiated plugin on a guest AST.
    ///
    /// On failure the original host AST is preserved; discard this instance.
    pub fn transform(&self, plugin: &WasmPlugin, ast_handle: &AstHandle<'_>) -> anyhow::Result<()> {
        let mut inner = self.inner.borrow_mut();
        self.transform_inner(&mut inner, plugin, ast_handle)
            .map_err(Into::into)
    }

    fn transform_inner(
        &self,
        inner: &mut InstanceInner,
        plugin: &WasmPlugin,
        ast_handle: &AstHandle<'_>,
    ) -> Result<()> {
        ensure!(
            std::ptr::eq(self, ast_handle.instance),
            "Wasm AST handle belongs to a different instance"
        );
        let transform = inner
            .transforms
            .iter()
            .find(|(instantiated, _)| Arc::ptr_eq(&instantiated.inner, &plugin.inner))
            .map(|(_, transform)| transform.clone())
            .context("Wasm plugin is not instantiated in this instance")?;
        let result = transform.call(&mut inner.store, (ast_handle.handle, ast_handle.arena))?;
        ensure!(
            result == ast_handle.handle,
            "Wasm plugin changed the AST handle"
        );
        Ok(())
    }

    /// Copy the guest AST back into the host AST.
    pub fn write_ast(
        &self,
        ast: &mut AstCtx<'_>,
        ast_handle: &AstHandle<'_>,
    ) -> anyhow::Result<()> {
        let mut inner = self.inner.borrow_mut();
        self.write_ast_inner(&mut inner, ast, ast_handle)
            .map_err(Into::into)
    }

    fn write_ast_inner(
        &self,
        inner: &mut InstanceInner,
        ast: &mut AstCtx<'_>,
        ast_handle: &AstHandle<'_>,
    ) -> Result<()> {
        ensure!(
            std::ptr::eq(self, ast_handle.instance),
            "Wasm AST handle belongs to a different instance"
        );
        inner
            .describe
            .call(&mut inner.store, (ast_handle.handle, inner.descriptor))?;

        let memory = inner.memory.data(&inner.store);
        let (root, flags, sections) = read_descriptor(memory, inner.descriptor)?;
        let result = Sections {
            root,
            flags,
            bytes: sections.map(|section| &memory[section]),
        };
        // SAFETY: Trusted plugins must preserve the AST invariants. The
        // descriptor ranges were checked against linear memory above.
        unsafe { result.apply(ast) };
        Ok(())
    }

    fn release_ast(&self, handle: u32) {
        if let Ok(mut inner) = self.inner.try_borrow_mut() {
            let drop_ast = inner.drop_ast.clone();
            let _ = drop_ast.call(&mut inner.store, (handle,));
        }
    }
}

struct StoreData {
    options: Vec<String>,
    heap_alloc: Option<TypedFunc<(u32, u32), u32>>,
    memory: Option<Memory>,
}

fn plugin_options(mut caller: wasmtime::Caller<'_, StoreData>, index: u32) -> anyhow::Result<u64> {
    let (options, alloc, memory) = {
        let data = caller.data();
        let Some(alloc) = &data.heap_alloc else {
            anyhow::bail!("Wasm plugin options imports are not initialized");
        };
        let Some(memory) = data.memory else {
            anyhow::bail!("Wasm plugin options imports are not initialized");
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
        anyhow::bail!("invalid plugin options allocation");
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
