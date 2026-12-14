//! Wasmtime runtime for SWC Next AST plugins.
//!
//! Enable the `wasm_plugin` feature on `swc_next`. The AST provider built from
//! `swc_next_ecma_ast_provider` is bundled into this crate; `ast_tools`
//! regenerates `crates/swc/src/js/wasm_plugin/prebuilt/provider.wasm`.
//! Enable the `wasm_plugin` feature on the plugin's `swc_next_ecma_ast` dependency.
//! Build the provider in a separate Cargo invocation using the native AST backend.
//! Compile the plugin as a `wasm32-unknown-unknown` cdylib using
//! `swc_next_ecma_ast::wasm_plugin!(transform)` and pass
//! `-C link-arg=--global-base=1114112` to rustc.
//!
//! The runtime links both core modules at load time with one linear memory,
//! one stack and the guest allocator. Provider calls become local Wasm calls
//! eligible for inlining. Create a worker per concurrent caller with
//! [`WasmPluginModule::instantiate`].

mod cache;
mod compose;

use std::{ops::Range, path::Path};
use swc_next_ecma_ast::AstCtx;
use swc_next_ecma_ast_provider::abi::{ABI_VERSION, DESCRIPTOR_WORDS, SECTION_COUNT, Sections};
use wasmtime::{
    Config, Engine, Inlining, Instance, Memory, Module, Result, Store, TypedFunc, ensure,
    error::Context,
};

/// Compiles plugins with the bundled AST provider and caches the compiled modules.
pub struct WasmPluginRuntime {
    engine: Engine,
    provider: compose::Prepared,
    cache: cache::Cache,
}

mod provider {
    const PROVIDER_WASM: &[u8] = include_bytes!("wasm_plugin/prebuilt/provider.wasm");
    pub(super) const HASH: [u8; 32] =
        decode_hex(include_bytes!("wasm_plugin/prebuilt/provider.wasm.sha2sum"));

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
            use sha2::{Digest, Sha256};
            use std::sync::Once;

            static PROVIDER_HASH_CHECK: Once = Once::new();

            PROVIDER_HASH_CHECK.call_once(|| {
                debug_assert_eq!(
                    Sha256::digest(PROVIDER_WASM).as_slice(),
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
            engine,
            provider,
            cache,
        })
    }

    /// Compose and compile a plugin built with the SWC Next Wasm AST API.
    ///
    /// The cache can load a compiled module before linking the provider and guest.
    ///
    /// # Safety
    ///
    /// Load trusted modules built against the matching provider and SDK.
    /// The plugin shares the provider's memory and must uphold the AST handle
    /// invariants, including retaining the original source bytes and a valid
    /// program root, and passing valid enum discriminants to the provider.
    /// The guest entry point consumes the input AST handle and returns an owned
    /// handle to the resulting AST.
    /// Allocator callbacks must respect any AST borrow active in the provider.
    /// Allow only trusted users to write the compiled-module cache. Its files
    /// contain executable code and must be produced by this runtime.
    pub unsafe fn compile(&self, wasm: &[u8]) -> anyhow::Result<WasmPluginModule> {
        let key = self.cache.key(wasm);
        // SAFETY: The caller guarantees the cache directory is trusted.
        if let Some(module) = unsafe { self.cache.load(&key, &self.engine) } {
            return Ok(WasmPluginModule { module });
        }
        let bytes = compose::compose(&self.provider, wasm)?;
        let module = Module::from_binary(&self.engine, &bytes)
            .context("compiling the linked Wasm plugin")?;
        self.cache.store(&key, &module);
        Ok(WasmPluginModule { module })
    }
}

/// A compiled plugin that can instantiate independent workers.
#[derive(Clone)]
pub struct WasmPluginModule {
    module: Module,
}

impl WasmPluginModule {
    /// Create a worker with its own store and shared linear memory.
    pub fn instantiate(&self) -> anyhow::Result<WasmPlugin> {
        Ok(WasmPlugin {
            module: self.clone(),
            instance: Some(PluginInstance::new(&self.module)?),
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
        if self.instance.is_none() {
            self.instance = Some(PluginInstance::new(&self.module.module)?);
        }
        let result = self.instance.as_mut().unwrap().transform(ast);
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
    init_from_input_tables: TypedFunc<(u32, u32, u32), u32>,
    transform: TypedFunc<u32, u32>,
    write_result_descriptor: TypedFunc<(u32, u32), ()>,
}

impl PluginInstance {
    fn new(module: &Module) -> Result<Self> {
        let mut store = Store::new(module.engine(), ());
        let instance = Instance::new(&mut store, module, &[])?;
        let abi = instance.get_typed_func::<(), u64>(&mut store, "swc_ast_abi")?;
        let abi_version = abi.call(&mut store, ())?;
        ensure!(
            abi_version == ABI_VERSION,
            "incompatible SWC AST provider transfer ABI version {abi_version}, expected {ABI_VERSION}"
        );
        let allocate_descriptor =
            instance.get_typed_func::<(), u32>(&mut store, "swc_ast_allocate_descriptor")?;
        let descriptor = allocate_descriptor.call(&mut store, ())?;
        Ok(Self {
            descriptor,
            previous_ast: None,
            reserve: instance.get_typed_func(&mut store, "swc_ast_reserve")?,
            init_from_input_tables: instance
                .get_typed_func(&mut store, "swc_ast_init_from_input_tables")?,
            transform: instance
                .get_typed_func(&mut store, "swc_ast_transform")
                .context("expected swc_ast_transform to take and return an AST handle")?,
            write_result_descriptor: instance
                .get_typed_func(&mut store, "swc_ast_write_result_descriptor")?,
            memory: instance
                .get_memory(&mut store, "memory")
                .context("missing plugin memory")?,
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

        let input_handle = self
            .init_from_input_tables
            .call(&mut self.store, (reserved_input, input.root, input.flags))?;
        let result_handle = self
            .transform
            .call(&mut self.store, input_handle)
            .context("executing Wasm plugin")?;

        self.write_result_descriptor
            .call(&mut self.store, (result_handle, self.descriptor))
            .context("writing the Wasm AST result descriptor")?;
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
    let word = |index| u32::from_le_bytes(words.as_chunks::<4>().0[index]);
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
