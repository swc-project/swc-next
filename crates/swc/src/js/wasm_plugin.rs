//! Wasmtime runtime for SWC Next AST plugins.
//!
//! Enable the `wasm_plugin` feature on `swc_next`. Build the AST provider
//! with `cargo build -p swc_next_ecma_ast_provider --target wasm32-unknown-unknown --profile wasm-release`.
//! Compile the plugin as a `wasm32-unknown-unknown` cdylib using
//! `swc_next_ecma_ast_plugin::wasm_plugin!(transform)` and pass
//! `-C link-arg=--global-base=1114112` to rustc.
//!
//! The runtime composes both modules into a component with one linear memory,
//! one stack and the guest allocator. It compiles the component with
//! inlining enabled within and across modules. Create a worker per concurrent caller with
//! [`WasmPluginModule::instantiate`].

mod compose;

use std::{ops::Range, path::Path};

use swc_next_ecma_ast::{
    AstCtx,
    wasm_plugin::{ABI_VERSION, DESCRIPTOR_WORDS, SECTION_COUNT, SOURCE, Sections},
};
use wasmtime::{
    Cache, Config, Engine, Inlining, Result, Store,
    component::{Component, Func, InstancePre, Linker, TypedFunc, WasmList},
    ensure,
    error::Context,
};

/// Compiles plugins with the same AST provider and caches native artifacts.
pub struct WasmPluginRuntime {
    engine: Engine,
    provider: compose::Prepared,
    template: Vec<u8>,
}

impl WasmPluginRuntime {
    /// Prepare the SWC AST provider and configure Wasmtime's disk cache.
    pub fn new(ast_wasm: &[u8], cache_config: Option<&Path>) -> anyhow::Result<Self> {
        let mut config = Config::new();
        config.cache(Some(Cache::from_file(cache_config)?));
        config.compiler_inlining(Inlining::Yes);
        Ok(Self {
            engine: Engine::new(&config)?,
            provider: compose::prepare(ast_wasm).context("preparing the AST provider")?,
            template: compose::template()?,
        })
    }

    /// Compose and compile a plugin built with the SWC Next Wasm AST API.
    ///
    /// # Safety
    ///
    /// Load trusted modules built against the matching provider and SDK.
    /// The plugin shares the provider's memory and must uphold the AST handle
    /// invariants, including retaining the original source bytes and a valid
    /// program root, and passing valid enum discriminants to the provider.
    /// Allocator callbacks must respect any AST borrow active in the provider.
    pub unsafe fn compile(&self, wasm: &[u8]) -> anyhow::Result<WasmPluginModule> {
        let bytes = compose::compose(&self.template, &self.provider, wasm)?;
        let component = Component::from_binary(&self.engine, &bytes)
            .context("compiling the composed Wasm plugin")?;
        let pre = Linker::new(&self.engine).instantiate_pre(&component)?;
        Ok(WasmPluginModule { pre })
    }
}

/// A compiled plugin that can instantiate independent workers.
#[derive(Clone)]
pub struct WasmPluginModule {
    pre: InstancePre<()>,
}

impl WasmPluginModule {
    /// Create a worker with its own store and shared linear memory.
    pub fn instantiate(&self) -> anyhow::Result<WasmPlugin> {
        Ok(WasmPlugin {
            module: self.clone(),
            instance: Some(PluginInstance::new(&self.pre)?),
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
            self.instance = Some(PluginInstance::new(&self.module.pre)?);
        }
        let result = self.instance.as_mut().unwrap().transform(ast);
        if result.is_err() {
            self.instance = None;
        }
        result.map_err(Into::into)
    }
}

struct PluginInstance {
    store: Store<()>,
    // Both handles refer to allocations in this store's linear memory.
    descriptor: u32,
    previous_ast: Option<u32>,
    reserve: TypedFunc<(u32, u32, u32, u32, u32, u32, u32), (u32,)>,
    begin: TypedFunc<(u32, u32, u32), (u32,)>,
    transform: TypedFunc<(u32,), ()>,
    describe: TypedFunc<(u32, u32), ()>,
    view: TypedFunc<(), (WasmList<u8>,)>,
    select: TypedFunc<(u32, u32), ()>,
    write: Func,
}

impl PluginInstance {
    fn new(pre: &InstancePre<()>) -> Result<Self> {
        let mut store = Store::new(pre.component().engine(), ());
        let instance = pre.instantiate(&mut store)?;
        let abi = instance.get_typed_func::<(), (u64,)>(&mut store, "abi")?;
        let (abi_version,) = abi.call(&mut store, ())?;
        ensure!(
            abi_version == ABI_VERSION,
            "incompatible SWC AST provider transfer ABI version {abi_version}, expected {ABI_VERSION}"
        );
        let allocate_descriptor =
            instance.get_typed_func::<(), (u32,)>(&mut store, "allocate-descriptor")?;
        let (descriptor,) = allocate_descriptor.call(&mut store, ())?;
        Ok(Self {
            descriptor,
            previous_ast: None,
            reserve: instance.get_typed_func(&mut store, "reserve")?,
            begin: instance.get_typed_func(&mut store, "begin")?,
            transform: instance.get_typed_func(&mut store, "transform")?,
            describe: instance.get_typed_func(&mut store, "describe")?,
            view: instance.get_typed_func(&mut store, "view")?,
            select: instance.get_typed_func(&mut store, "select")?,
            write: instance
                .get_func(&mut store, "write")
                .context("missing write function")?,
            store,
        })
    }

    fn transform(&mut self, ast: &mut AstCtx<'_>) -> Result<()> {
        let input = Sections::from_ast(ast).context("Wasm plugin input must be a program")?;
        let (nodes, extra, source_len, strings, comments) = input
            .dimensions()
            .context("AST exceeds Wasm plugin ABI limits")?;
        let previous = self.previous_ast.take().unwrap_or(0);
        let (input_handle,) = self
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
        let (memory,) = self.view.call(&mut self.store, ())?;
        let (_, _, reserved) = read_descriptor(memory.as_le_slice(&self.store), self.descriptor)?;
        let source = reserved[SOURCE].clone();
        let write = self.write.typed::<(&[u8],), ()>(&self.store)?;
        for (range, bytes) in reserved.into_iter().zip(input.bytes) {
            ensure!(
                range.len() == bytes.len(),
                "incorrect plugin input section size"
            );
            if !bytes.is_empty() {
                self.select
                    .call(&mut self.store, (range.start as u32, bytes.len() as u32))?;
                write.call(&mut self.store, (bytes,))?;
            }
        }

        let (handle,) = self
            .begin
            .call(&mut self.store, (input_handle, input.root, input.flags))?;
        self.transform
            .call(&mut self.store, (handle,))
            .context("executing Wasm plugin")?;

        self.describe
            .call(&mut self.store, (handle, self.descriptor))
            .context("reading the Wasm AST result")?;
        let (memory,) = self.view.call(&mut self.store, ())?;
        let memory = memory.as_le_slice(&self.store);
        let (root, flags, sections) = read_descriptor(memory, self.descriptor)?;
        ensure!(
            sections[SOURCE] == source,
            "Wasm plugin replaced the original source"
        );
        let result = Sections {
            root,
            flags,
            bytes: sections.map(|section| &memory[section]),
        };
        // SAFETY: Trusted plugins must preserve the AST invariants. The
        // descriptor ranges were checked against linear memory above.
        unsafe { result.apply(ast) }.context("invalid Wasm plugin AST layout")?;

        self.previous_ast = Some(handle);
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
