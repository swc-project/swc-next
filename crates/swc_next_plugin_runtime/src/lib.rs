//! Generic Wasm plugin runtime for SWC Next AST plugins.
//!
//! The AST provider built from `swc_next_ecma_ast_provider` is bundled into
//! this crate; `ast_tools` regenerates
//! `crates/swc_next_plugin_runtime/src/prebuilt/provider.wasm`.
//! Enable the `wasm_plugin` feature on the plugin's `swc_next_ecma_ast` dependency.
//! Build the provider in a separate Cargo invocation using the native AST backend.
//! Build each plugin as a PIC side module with `swc_next_ecma_ast::wasm_plugin!`.
//! Relink the provider and all plugins in an instance into one self-contained
//! module before compilation. A [`Runtime`] implementation supplies the Wasm
//! engine and instance execution.

#![cfg(target_endian = "little")]

use std::{any::Any, cell::RefCell, ops::Range, sync::Arc};

use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest as _, Sha256};
use swc_next_ecma_ast::AstCtx;
pub use swc_next_ecma_ast_provider::abi::ABI_VERSION;
use swc_next_ecma_ast_provider::abi::{DESCRIPTOR_WORDS, SECTION_COUNT, SOURCE_SECTION, Sections};

mod compose;

fn hash_bytes(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// Marker bound for runtime implementations.
#[cfg(not(target_family = "wasm"))]
pub trait RuntimeMarker: Send + Sync + 'static {}
#[cfg(not(target_family = "wasm"))]
impl<T: Send + Sync + 'static> RuntimeMarker for T {}

#[cfg(target_family = "wasm")]
pub trait RuntimeMarker: 'static {}
#[cfg(target_family = "wasm")]
impl<T: 'static> RuntimeMarker for T {}

/// Marker bound for exported Wasm function handles.
pub trait FunctionMarker: Clone + 'static {}
impl<T: Clone + 'static> FunctionMarker for T {}

/// A Wasm value exchanged with a runtime implementation.
#[derive(Clone, Copy, Debug)]
pub enum Value {
    I32(u32),
    I64(u64),
}

/// A Wasm value type used by host imports.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValueType {
    I32,
    I64,
}

/// Host function signature for imported Wasm functions.
pub type HostCallback = fn(&mut dyn HostContext, &[Value]) -> Result<Option<Value>>;

/// Per-instance context passed to host import callbacks.
pub trait HostContext {
    /// Store data attached to the instance during instantiation.
    fn store_data(&self) -> &dyn Any;
    /// Mutable access to the store data attached during instantiation.
    fn store_data_mut(&mut self) -> &mut dyn Any;
    /// Read bytes from the instance's linear memory.
    fn read_memory(&self, offset: u32, buf: &mut [u8]) -> anyhow::Result<()>;
    /// Write bytes into the instance's linear memory.
    fn write_memory(&mut self, offset: u32, bytes: &[u8]) -> anyhow::Result<()>;
    /// Call an exported Wasm function by name.
    fn call_export(&mut self, name: &str, args: &[Value]) -> anyhow::Result<Option<Value>>;
}

/// A host function supplied to a plugin instance.
pub struct HostImport {
    pub module: String,
    pub name: String,
    pub params: Vec<ValueType>,
    pub results: Vec<ValueType>,
    pub function: HostCallback,
}

/// Runtime abstraction used by [`WasmPluginRuntime`].
///
/// # Safety
///
/// Implementations are trusted by the generic runtime:
/// - `load_plugins` must instantiate the module produced by `relink` (or an
///   equivalent cached module for the same inputs), wire the instance's memory
///   and exports before returning, and reject functions used with the wrong
///   instance.
/// - `function` and `call_function` must preserve Wasm ABI values and only
///   invoke functions belonging to the given instance.
/// - `read_memory_buffer` and `write_memory_buffer` must faithfully access the
///   instance's linear memory with bounds checks.
/// - Host imports must expose only valid memory and exported functions of the
///   current instance.
///
/// Incorrect implementations can cause the generic runtime to trust invalid
/// native AST tables or corrupt host state.
pub unsafe trait Runtime: RuntimeMarker {
    /// Instantiated module state.
    type Instance;
    /// Handle to an exported Wasm function.
    type Function: FunctionMarker;

    /// Load the linked plugin module for `plugins` and instantiate it with
    /// store data and host imports.
    ///
    /// `provider_hash` identifies the AST provider used for relinking.
    /// `relink` lazily produces the linked module bytes; implementations may
    /// skip calling it when a cached module for the plugin chain exists.
    fn load_plugins<F, D: 'static>(
        &self,
        plugins: &[WasmPlugin],
        provider_hash: &[u8; 32],
        store_data: D,
        imports: Vec<HostImport>,
        relink: F,
    ) -> anyhow::Result<Self::Instance>
    where
        F: FnOnce(&[WasmPlugin]) -> anyhow::Result<Box<[u8]>>;

    /// Resolve an exported function by name.
    fn function(&self, instance: &mut Self::Instance, name: &str)
    -> anyhow::Result<Self::Function>;

    /// Read bytes from the instance's linear memory at `offset` into `buf`.
    fn read_memory_buffer(
        &self,
        instance: &Self::Instance,
        offset: u32,
        buf: &mut [u8],
    ) -> anyhow::Result<()>;

    /// Copy bytes into the instance's linear memory at `offset`.
    fn write_memory_buffer(
        &self,
        instance: &mut Self::Instance,
        offset: u32,
        bytes: &[u8],
    ) -> anyhow::Result<()>;

    /// Call an exported function with `args`.
    fn call_function(
        &self,
        instance: &mut Self::Instance,
        function: &Self::Function,
        args: &[Value],
    ) -> anyhow::Result<Option<Value>>;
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

/// Validates plugins with the bundled AST provider and creates temporary instances.
pub struct WasmPluginRuntime<R: Runtime> {
    runtime: Arc<R>,
    provider: compose::Prepared,
    provider_hash: [u8; 32],
}

impl<R: Runtime> WasmPluginRuntime<R> {
    /// Prepare the bundled AST provider with `runtime`.
    pub fn new(runtime: R) -> anyhow::Result<Self> {
        let provider_bytes = provider::get();
        let provider_hash = hash_bytes(provider_bytes);
        let provider =
            compose::prepare(provider_bytes).context("preparing the bundled AST provider")?;
        Ok(Self {
            runtime: Arc::new(runtime),
            provider,
            provider_hash,
        })
    }

    /// Prepare an explicit provider module with `runtime`.
    ///
    /// # Safety
    ///
    /// `provider_bytes` must be a trusted provider module built with the
    /// matching provider ABI, and `runtime` must uphold [`Runtime`]'s contract.
    #[cfg(test)]
    pub(crate) unsafe fn new_with_provider(
        provider_bytes: &'static [u8],
        runtime: R,
    ) -> anyhow::Result<Self> {
        let provider_hash = hash_bytes(provider_bytes);
        let provider = compose::prepare(provider_bytes).context("preparing the AST provider")?;
        Ok(Self {
            runtime: Arc::new(runtime),
            provider,
            provider_hash,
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
        Ok(WasmPlugin { wasm: wasm.into() })
    }

    /// Create a temporary instance with a fresh store and the relinked plugin chain.
    ///
    /// `options` holds one options string per plugin in `plugins`.
    /// Each call creates an independent instance, so concurrent instantiations and
    /// transforms do not share state. The returned handles are bound to the
    /// returned instance and avoid looking up plugins during transforms.
    pub fn instantiation(
        &self,
        plugins: &[WasmPlugin],
        options: Vec<String>,
    ) -> anyhow::Result<(WasmPluginInstance<R>, Vec<InstantiatedWasmPlugin<R>>)> {
        ensure!(!plugins.is_empty(), "expected at least one Wasm plugin");
        ensure!(
            options.len() == plugins.len(),
            "expected one options string per Wasm plugin"
        );

        let mut instance = self.runtime.load_plugins(
            plugins,
            &self.provider_hash,
            options,
            plugin_imports(),
            |plugins| {
                let bytes = plugins
                    .iter()
                    .map(|plugin| &*plugin.wasm)
                    .collect::<Vec<_>>();
                compose::link(&self.provider, &bytes)
                    .map(Vec::into_boxed_slice)
                    .context("relinking Wasm plugins")
            },
        )?;
        let init_fn = self
            .runtime
            .function(&mut instance, "swc_provider_host_init")?;
        call_unit(&*self.runtime, &mut instance, &init_fn, &[])
            .context("initializing plugin instance")?;

        let abi_version_fn = self
            .runtime
            .function(&mut instance, "swc_provider_host_abi_version")?;
        let abi_version = call_u64(&*self.runtime, &mut instance, &abi_version_fn, &[])?;
        ensure!(
            abi_version == ABI_VERSION,
            "incompatible SWC Wasm plugin ABI version {abi_version}, expected {ABI_VERSION}"
        );
        let allocate_descriptor_fn = self
            .runtime
            .function(&mut instance, "swc_provider_host_alloc_descriptor")?;
        let descriptor = call_u32(&*self.runtime, &mut instance, &allocate_descriptor_fn, &[])?;
        let reserve = self
            .runtime
            .function(&mut instance, "swc_provider_host_prepare_input")?;
        let commit = self
            .runtime
            .function(&mut instance, "swc_provider_host_commit_input")?;
        let describe = self
            .runtime
            .function(&mut instance, "swc_provider_host_describe_output")?;
        let drop_ast = self
            .runtime
            .function(&mut instance, "swc_provider_ast_ctx_drop")?;
        let mut transforms = Vec::with_capacity(plugins.len());
        for i in 0..plugins.len() {
            let name = compose::transform_export(i);
            let transform = self.runtime.function(&mut instance, &name)?;
            transforms.push(InstantiatedWasmPlugin { transform });
        }

        Ok((
            WasmPluginInstance {
                runtime: self.runtime.clone(),
                inner: RefCell::new(InstanceInner {
                    instance,
                    descriptor,
                    reserve,
                    commit,
                    describe,
                    drop_ast,
                }),
            },
            transforms,
        ))
    }
}

/// A validated plugin that can be instantiated by [`WasmPluginRuntime::instantiation`].
pub struct WasmPlugin {
    wasm: Box<[u8]>,
}

impl WasmPlugin {
    /// Return the validated plugin Wasm bytes.
    pub fn bytes(&self) -> &[u8] {
        &self.wasm
    }
}

/// A plugin instantiated in a [`WasmPluginInstance`].
pub struct InstantiatedWasmPlugin<R: Runtime> {
    transform: R::Function,
}

/// A handle to an AST stored in a [`WasmPluginInstance`].
///
/// `handle` is the address of the provider-owned `OwnedAst` in wasm linear memory.
/// Dropping the handle releases the AST through the provider.
pub struct AstHandle<'a, R: Runtime> {
    instance: &'a WasmPluginInstance<R>,
    handle: u32,
    arena: u32,
    source: Range<u32>,
}

impl<R: Runtime> std::fmt::Debug for AstHandle<'_, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AstHandle")
            .field("instance", &(self.instance as *const _))
            .field("handle", &self.handle)
            .field("arena", &self.arena)
            .field("source", &self.source)
            .finish()
    }
}

impl<R: Runtime> Drop for AstHandle<'_, R> {
    fn drop(&mut self) {
        self.instance.release_ast(self.handle);
    }
}

struct InstanceInner<R: Runtime> {
    instance: R::Instance,
    descriptor: u32,
    reserve: R::Function,
    commit: R::Function,
    describe: R::Function,
    drop_ast: R::Function,
}

/// A temporary store with plugins instantiated for serial transforms.
pub struct WasmPluginInstance<R: Runtime> {
    runtime: Arc<R>,
    inner: RefCell<InstanceInner<R>>,
}

impl<R: Runtime> WasmPluginInstance<R> {
    /// Write a parsed program into shared guest memory.
    ///
    /// Each call creates a new guest AST; multiple ASTs can live in the same
    /// instance simultaneously. The returned handle releases the AST on drop.
    pub fn read_ast<'a>(&'a self, ast: &AstCtx<'_>) -> anyhow::Result<AstHandle<'a, R>> {
        let mut inner = self.inner.borrow_mut();
        self.read_ast_inner(&mut inner, ast)
    }

    fn read_ast_inner<'a>(
        &'a self,
        inner: &mut InstanceInner<R>,
        ast: &AstCtx<'_>,
    ) -> Result<AstHandle<'a, R>> {
        let input = Sections::from_ast(ast).context("Wasm plugin input must be a program")?;
        let (nodes, extra, source_len, strings, comments) = input
            .dimensions()
            .context("AST exceeds Wasm plugin ABI limits")?;
        let root = input.root;
        let flags = input.flags;
        let reserved_handle = call_u32(
            &*self.runtime,
            &mut inner.instance,
            &inner.reserve,
            &[
                Value::I32(inner.descriptor),
                Value::I32(nodes),
                Value::I32(extra),
                Value::I32(source_len),
                Value::I32(strings),
                Value::I32(comments),
            ],
        )
        .context("reserving plugin AST memory")?;
        let reserved = read_descriptor(&*self.runtime, &inner.instance, inner.descriptor)?.2;
        let source = reserved[SOURCE_SECTION].clone();
        for (range, bytes) in reserved.into_iter().zip(input.bytes) {
            ensure!(
                (range.end - range.start) as usize == bytes.len(),
                "incorrect plugin input section size"
            );
            if !bytes.is_empty() {
                self.runtime
                    .write_memory_buffer(&mut inner.instance, range.start, bytes)?;
            }
        }
        let handles = call_u64(
            &*self.runtime,
            &mut inner.instance,
            &inner.commit,
            &[
                Value::I32(reserved_handle),
                Value::I32(root),
                Value::I32(flags),
            ],
        )
        .context("committing plugin AST memory")?;
        let handle = handles as u32;
        let arena = (handles >> 32) as u32;
        Ok(AstHandle {
            instance: self,
            handle,
            arena,
            source,
        })
    }

    /// Run one instantiated plugin on a guest AST.
    ///
    /// On failure the original host AST is preserved; discard this instance.
    pub fn transform(
        &self,
        plugin: &InstantiatedWasmPlugin<R>,
        ast_handle: &AstHandle<'_, R>,
    ) -> anyhow::Result<()> {
        let mut inner = self.inner.borrow_mut();
        self.transform_inner(&mut inner, plugin, ast_handle)
    }

    fn transform_inner(
        &self,
        inner: &mut InstanceInner<R>,
        plugin: &InstantiatedWasmPlugin<R>,
        ast_handle: &AstHandle<'_, R>,
    ) -> Result<()> {
        ensure!(
            std::ptr::eq(self, ast_handle.instance),
            "Wasm AST handle belongs to a different instance"
        );
        let result = call_u32(
            &*self.runtime,
            &mut inner.instance,
            &plugin.transform,
            &[Value::I32(ast_handle.handle), Value::I32(ast_handle.arena)],
        )?;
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
        ast_handle: &AstHandle<'_, R>,
    ) -> anyhow::Result<()> {
        let mut inner = self.inner.borrow_mut();
        self.write_ast_inner(&mut inner, ast, ast_handle)
    }

    fn write_ast_inner(
        &self,
        inner: &mut InstanceInner<R>,
        ast: &mut AstCtx<'_>,
        ast_handle: &AstHandle<'_, R>,
    ) -> Result<()> {
        ensure!(
            std::ptr::eq(self, ast_handle.instance),
            "Wasm AST handle belongs to a different instance"
        );
        call_unit(
            &*self.runtime,
            &mut inner.instance,
            &inner.describe,
            &[Value::I32(ast_handle.handle), Value::I32(inner.descriptor)],
        )?;

        let (root, flags, sections) = {
            let (root, flags, ranges) =
                read_descriptor(&*self.runtime, &inner.instance, inner.descriptor)?;
            ensure!(
                ranges[SOURCE_SECTION] == ast_handle.source,
                "Wasm plugin changed the AST source"
            );
            let mut buffers: [Vec<u8>; SECTION_COUNT] = std::array::from_fn(|_| Vec::new());
            for (buffer, range) in buffers.iter_mut().zip(ranges) {
                let len = (range.end - range.start) as usize;
                buffer.resize(len, 0);
                if len != 0 {
                    self.runtime
                        .read_memory_buffer(&inner.instance, range.start, buffer)?;
                }
            }
            (root, flags, buffers)
        };
        let result = Sections {
            root,
            flags,
            bytes: sections.each_ref().map(Vec::as_slice),
        };
        // SAFETY: Trusted plugins must preserve the AST invariants. The
        // descriptor ranges were read from linear memory above.
        unsafe { result.apply(ast) };
        Ok(())
    }

    fn release_ast(&self, handle: u32) {
        if let Ok(mut inner) = self.inner.try_borrow_mut() {
            let drop_ast = inner.drop_ast.clone();
            let _ = call_unit(
                &*self.runtime,
                &mut inner.instance,
                &drop_ast,
                &[Value::I32(handle)],
            );
        }
    }
}

fn call_u32<R: Runtime>(
    runtime: &R,
    instance: &mut R::Instance,
    function: &R::Function,
    args: &[Value],
) -> Result<u32> {
    match runtime
        .call_function(instance, function, args)?
        .context("Wasm function returned no value")?
    {
        Value::I32(value) => Ok(value),
        Value::I64(_) => bail!("expected i32 result from Wasm function"),
    }
}

fn call_u64<R: Runtime>(
    runtime: &R,
    instance: &mut R::Instance,
    function: &R::Function,
    args: &[Value],
) -> Result<u64> {
    match runtime
        .call_function(instance, function, args)?
        .context("Wasm function returned no value")?
    {
        Value::I64(value) => Ok(value),
        Value::I32(_) => bail!("expected i64 result from Wasm function"),
    }
}

fn call_unit<R: Runtime>(
    runtime: &R,
    instance: &mut R::Instance,
    function: &R::Function,
    args: &[Value],
) -> Result<()> {
    match runtime.call_function(instance, function, args)? {
        None => Ok(()),
        Some(_) => bail!("expected no result from Wasm function"),
    }
}

fn plugin_imports() -> Vec<HostImport> {
    vec![HostImport {
        module: compose::HOST_IMPORT_MODULE.to_owned(),
        name: compose::HOST_GET_OPTIONS.to_owned(),
        params: vec![ValueType::I32],
        results: vec![ValueType::I64],
        function: plugin_options,
    }]
}

fn plugin_options(ctx: &mut dyn HostContext, args: &[Value]) -> Result<Option<Value>> {
    let [Value::I32(index)] = args else {
        bail!("expected plugin options index");
    };
    let options = ctx
        .store_data()
        .downcast_ref::<Vec<String>>()
        .context("missing plugin options store data")?;
    let option = options
        .get(*index as usize)
        .cloned()
        .with_context(|| format!("unknown Wasm plugin index {index}"))?;
    let len = u32::try_from(option.len())
        .ok()
        .filter(|len| *len <= i32::MAX as u32)
        .context("Wasm plugin options exceed ABI limits")?;
    let pointer = ctx
        .call_export(
            "swc_provider_heap_alloc",
            &[Value::I32(len.max(1)), Value::I32(1)],
        )?
        .context("Wasm plugin heap allocation returned no value")?;
    let Value::I32(pointer) = pointer else {
        bail!("expected i32 result from Wasm function");
    };
    if pointer == 0 {
        bail!("invalid plugin options allocation");
    }
    if len != 0 {
        ctx.write_memory(pointer, option.as_bytes())?;
    }
    Ok(Some(Value::I64(
        u64::from(pointer) | (u64::from(len) << 32),
    )))
}

fn read_descriptor<R: Runtime>(
    runtime: &R,
    instance: &R::Instance,
    offset: u32,
) -> Result<(u32, u32, [Range<u32>; SECTION_COUNT])> {
    let mut bytes = [0u8; DESCRIPTOR_WORDS * 4];
    runtime.read_memory_buffer(instance, offset, &mut bytes)?;
    let (chunks, _) = bytes.as_slice().as_chunks::<4>();
    let word = |index: usize| u32::from_le_bytes(chunks[index]);
    let mut sections = std::array::from_fn(|_| 0..0);
    for (index, section) in sections.iter_mut().enumerate() {
        let start = word(2 + index * 2);
        let len = word(3 + index * 2);
        let end = start
            .checked_add(len)
            .context("plugin AST section overflow")?;
        *section = start..end;
    }
    Ok((word(0), word(1), sections))
}
