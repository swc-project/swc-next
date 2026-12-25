//! Generic Wasm plugin runtime for SWC Next AST plugins.
//!
//! The AST provider built from `swc_next_ecma_ast_provider` is bundled into
//! this crate; `ast_tools` regenerates
//! `crates/swc_plugin_runtime/src/prebuilt/provider.wasm`.
//! Enable the `wasm_plugin` feature on the plugin's `swc_next_ecma_ast` dependency.
//! Build the provider in a separate Cargo invocation using the native AST backend.
//! Build each Wasm plugin as a position-independent side module with `swc_next_ecma_ast::wasm_plugin!`.
//! Relink the provider and all plugins in an instance into one self-contained
//! module, instantiate it with the host options import, then bind the resulting
//! [`TrustedInstance`] with [`instantiation`].

#![cfg(target_endian = "little")]

use std::{cell::RefCell, ops::Range};

use anyhow::{Context, Result, bail, ensure};
use swc_next_ecma_ast::{AstCtx, Diagnostic, NodeKind};
pub use swc_next_ecma_ast_provider::abi::ABI_VERSION;
use swc_next_ecma_ast_provider::abi::{
    INPUT_HEADER_BYTES, InputHeader, KINDS_SECTION, NO_ROOT, SECTION_COUNT, SOURCE_SECTION,
    Sections,
};

pub mod compose;

/// Wasm import module of the fixed plugin options host import.
pub const PLUGIN_OPTIONS_IMPORT_MODULE: &str = "env";
/// Wasm import name of the fixed plugin options host import.
pub const PLUGIN_OPTIONS_IMPORT_NAME: &str = "swc_plugin_get_options";

/// A Wasm value exchanged with a runtime implementation.
#[derive(Clone, Copy, Debug)]
pub enum Value {
    I32(u32),
    I64(u64),
}

/// A slot in one backend instance's function array. It does not keep the instance alive.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FunctionIndex(usize);

impl FunctionIndex {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0
    }
}

/// Execution and linear memory of a single WebAssembly instance.
///
/// The instance owns its resolved functions. Indices are local to its array and
/// remain valid until the instance is dropped. Calls must reject out-of-bounds
/// indices and preserve ABI values; memory access must be bounds-checked.
pub trait BaseInstance {
    /// Return the transform indices in the order supplied to relinking.
    fn plugins(&self) -> Vec<FunctionIndex>;

    /// Resolve an exported function by name and return its slot.
    fn function(&mut self, name: &str) -> anyhow::Result<FunctionIndex>;

    /// Read bytes from the instance's linear memory at `offset` into `buf`.
    fn read_memory_buffer(&self, offset: u32, buf: &mut [u8]) -> anyhow::Result<()>;

    /// Copy bytes into the instance's linear memory at `offset`.
    fn write_memory_buffer(&mut self, offset: u32, bytes: &[u8]) -> anyhow::Result<()>;

    /// Call an exported function with `args`.
    fn call_function(
        &mut self,
        function: FunctionIndex,
        args: &[Value],
    ) -> anyhow::Result<Option<Value>>;
}

mod provider {
    const PROVIDER_WASM: &[u8] = include_bytes!("prebuilt/provider.wasm");
    const HASH: [u8; 32] = decode_hex(include_bytes!("prebuilt/provider.wasm.sha2sum"));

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
        if cfg!(debug_assertions) {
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

/// A trusted, validated Wasm plugin ready to relink with the provider.
pub struct WasmPlugin {
    wasm: Box<[u8]>,
}

impl WasmPlugin {
    /// Return the validated plugin Wasm bytes.
    pub fn bytes(&self) -> &[u8] {
        &self.wasm
    }
}

/// A handle to an AST stored in an [`Instance`].
///
/// `handle` is the address of the provider-owned `Input` in wasm linear memory.
/// Dropping the handle releases the input through the provider.
pub struct AstHandle<'inst, 'ast, B: BaseInstance> {
    instance: &'inst Instance<B>,
    handle: u32,
    source: &'ast str,
    guest_source: Range<u32>,
    diagnostics_offset: usize,
    poisoned: bool,
}

impl<B: BaseInstance> std::fmt::Debug for AstHandle<'_, '_, B> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AstHandle")
            .field("instance", &(self.instance as *const _))
            .field("handle", &self.handle)
            .field("guest_source", &self.guest_source)
            .field("source", &(self.source.as_ptr() as usize))
            .field("poisoned", &self.poisoned)
            .finish()
    }
}

impl<B: BaseInstance> Drop for AstHandle<'_, '_, B> {
    fn drop(&mut self) {
        self.instance.release_ast(self.handle);
    }
}

struct InstanceInner<B: BaseInstance> {
    base: B,
    input_alloc: FunctionIndex,
    prepare_input_ast: FunctionIndex,
    prepare_input_metadata: FunctionIndex,
    commit_input: FunctionIndex,
    sync_input: FunctionIndex,
    drop_input: FunctionIndex,
    failure: Option<String>,
}

impl<B: BaseInstance> InstanceInner<B> {
    fn ensure_usable(&self) -> Result<()> {
        if let Some(failure) = &self.failure {
            bail!("The Wasm plugin batch is unavailable after a previous failure: {failure}");
        }
        Ok(())
    }

    fn invoke<T>(&mut self, call: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        call(self).inspect_err(|error| self.failure = Some(format!("{error:#}")))
    }

    fn release_input(&mut self, handle: u32) {
        let _ = self.invoke(|inner| {
            call_unit(&mut inner.base, inner.drop_input, &[Value::I32(handle)])
                .context("releasing plugin input")
        });
    }
}

/// An initialized provider for importing, transforming and exporting ASTs.
pub struct Instance<B: BaseInstance> {
    plugins: Vec<FunctionIndex>,
    inner: RefCell<InstanceInner<B>>,
}

/// A fresh backend instance that the host has authorized to produce native ASTs.
pub struct TrustedInstance<B: BaseInstance>(B);

impl<B: BaseInstance> TrustedInstance<B> {
    /// Attest that this backend can be used to import and export native ASTs.
    ///
    /// # Safety
    /// The base must be a fresh, unpublished instance of the module returned by
    /// [`compose::Prepared::relink`], with the matching options import. It must
    /// return the corresponding plugin functions in order, execute only the named
    /// exports of that instance, and faithfully copy its bounds-checked memory.
    /// These guarantees must hold for its lifetime: AST export trusts the guest's output.
    pub unsafe fn new(base: B) -> Self {
        Self(base)
    }
}

/// Initialize the provider and retain its ordered plugin indices for subsequent transforms.
pub fn instantiation<B: BaseInstance>(
    TrustedInstance(mut base): TrustedInstance<B>,
) -> Result<Instance<B>> {
    let init_fn = base.function("swc_provider_host_init")?;
    call_unit(&mut base, init_fn, &[]).context("initializing plugin instance")?;

    let abi_version_fn = base.function("swc_provider_host_abi_version")?;
    let abi_version = call_u64(&mut base, abi_version_fn, &[])?;
    ensure!(
        abi_version == ABI_VERSION,
        "incompatible SWC Wasm plugin ABI version {abi_version}, expected {ABI_VERSION}"
    );
    let input_alloc = base.function("swc_provider_host_input_alloc")?;
    let prepare_input_ast = base.function("swc_provider_host_prepare_input_ast")?;
    let prepare_input_metadata = base.function("swc_provider_host_prepare_input_metadata")?;
    let commit_input = base.function("swc_provider_input_commit")?;
    let sync_input = base.function("swc_provider_input_sync")?;
    let drop_input = base.function("swc_provider_host_input_drop")?;
    Ok(Instance {
        plugins: base.plugins(),
        inner: RefCell::new(InstanceInner {
            base,
            input_alloc,
            prepare_input_ast,
            prepare_input_metadata,
            commit_input,
            sync_input,
            drop_input,
            failure: None,
        }),
    })
}

impl<B: BaseInstance> Instance<B> {
    /// Whether this instance is available for further calls.
    pub fn is_usable(&self) -> bool {
        self.inner.borrow().failure.is_none()
    }

    /// Import a parsed program into shared guest memory.
    ///
    /// `filename` is exposed to plugins through the transform metadata.
    /// Each call creates a new guest AST; multiple ASTs can live in the same
    /// instance simultaneously. The returned handle releases the AST on drop.
    pub fn import_ast<'inst, 'ast>(
        &'inst self,
        ast: &AstCtx<'ast>,
        filename: &str,
    ) -> anyhow::Result<AstHandle<'inst, 'ast, B>> {
        let mut inner = self.inner.borrow_mut();
        self.import_ast_inner(&mut inner, ast, filename)
    }

    fn import_ast_inner<'inst, 'ast>(
        &'inst self,
        inner: &mut InstanceInner<B>,
        ast: &AstCtx<'ast>,
        filename: &str,
    ) -> Result<AstHandle<'inst, 'ast, B>> {
        inner.ensure_usable()?;
        let input = Sections::from_ctx(ast).context("Wasm plugin input must be a program")?;
        let (nodes, extra, source_len, strings, comments) = input
            .dimensions()
            .context("AST exceeds Wasm plugin ABI limits")?;
        let root = input.root;
        let flags = input.flags;
        let bytes = input.bytes;
        let filename_len = u32::try_from(filename.len())
            .ok()
            .filter(|len| *len <= i32::MAX as u32)
            .context("Wasm plugin filename exceeds ABI limits")?;
        let handle = inner.invoke(|inner| {
            call_u32(&mut inner.base, inner.input_alloc, &[]).context("allocating plugin input")
        })?;
        let result = (|| -> Result<AstHandle<'inst, 'ast, B>> {
            inner.invoke(|inner| {
                call_unit(
                    &mut inner.base,
                    inner.prepare_input_ast,
                    &[
                        Value::I32(handle),
                        Value::I32(nodes),
                        Value::I32(extra),
                        Value::I32(source_len),
                        Value::I32(strings),
                        Value::I32(comments),
                        Value::I32(root),
                        Value::I32(flags),
                    ],
                )
                .context("preparing plugin AST input")
            })?;
            inner.invoke(|inner| {
                call_unit(
                    &mut inner.base,
                    inner.prepare_input_metadata,
                    &[Value::I32(handle), Value::I32(filename_len)],
                )
                .context("preparing plugin metadata")
            })?;
            let header = read_input_header(&inner.base, handle)?;
            let source_section = header.ast.sections[SOURCE_SECTION];
            let source_end = source_section
                .addr
                .checked_add(source_section.len)
                .context("plugin source range overflow")?;
            let guest_source = source_section.addr..source_end;
            for (section, bytes) in header.ast.sections.into_iter().zip(bytes) {
                ensure!(
                    section.len as usize == bytes.len(),
                    "incorrect plugin input section size"
                );
                if !bytes.is_empty() {
                    ensure!(section.addr != 0, "invalid plugin input section address");
                    inner.base.write_memory_buffer(section.addr, bytes)?;
                }
            }
            if filename_len != 0 {
                ensure!(
                    header.metadata.filename.len == filename_len,
                    "incorrect plugin filename size"
                );
                ensure!(
                    header.metadata.filename.addr != 0,
                    "invalid plugin filename address"
                );
                inner
                    .base
                    .write_memory_buffer(header.metadata.filename.addr, filename.as_bytes())?;
            } else {
                ensure!(
                    header.metadata.filename.len == 0,
                    "unexpected plugin filename"
                );
            }
            inner.invoke(|inner| {
                call_unit(&mut inner.base, inner.commit_input, &[Value::I32(handle)])
                    .context("committing plugin input")
            })?;
            Ok(AstHandle {
                instance: self,
                handle,
                source: ast.source(),
                guest_source,
                diagnostics_offset: 0,
                poisoned: false,
            })
        })();
        if result.is_err() && inner.failure.is_none() {
            inner.release_input(handle);
        }
        result
    }

    /// Run the plugin at its index in the relinked chain and return new diagnostics.
    ///
    /// On failure the original host AST is preserved; discard this instance.
    pub fn transform(
        &self,
        index: u32,
        ast_handle: &mut AstHandle<'_, '_, B>,
    ) -> anyhow::Result<Vec<Diagnostic>> {
        let mut inner = self.inner.borrow_mut();
        self.transform_inner(&mut inner, index, ast_handle)
    }

    fn transform_inner(
        &self,
        inner: &mut InstanceInner<B>,
        index: u32,
        ast_handle: &mut AstHandle<'_, '_, B>,
    ) -> Result<Vec<Diagnostic>> {
        inner.ensure_usable()?;
        ensure!(
            std::ptr::eq(self, ast_handle.instance),
            "Wasm AST handle belongs to a different instance"
        );
        ensure!(
            !ast_handle.poisoned,
            "Wasm AST handle is in an inconsistent state"
        );
        let &plugin = self
            .plugins
            .get(index as usize)
            .context("unknown Wasm plugin index")?;
        ast_handle.poisoned = true;
        let args = [Value::I32(ast_handle.handle)];
        inner.invoke(|inner| {
            call_unit(&mut inner.base, plugin, &args)
                .with_context(|| format!("running Wasm plugin transform at batch index {index}"))
        })?;
        inner.invoke(|inner| {
            call_unit(&mut inner.base, inner.sync_input, &args)
                .context("synchronizing Wasm plugin input")
        })?;
        ast_handle.poisoned = false;
        self.take_diagnostics(inner, ast_handle)
    }

    fn take_diagnostics(
        &self,
        inner: &InstanceInner<B>,
        ast_handle: &mut AstHandle<'_, '_, B>,
    ) -> Result<Vec<Diagnostic>> {
        let header = read_input_header(&inner.base, ast_handle.handle)?;
        let region = header.metadata.diagnostics;
        let mut bytes = vec![0; region.len as usize];
        if region.len != 0 {
            ensure!(region.addr != 0, "invalid plugin diagnostics address");
            inner.base.read_memory_buffer(region.addr, &mut bytes)?;
        }
        let offset = ast_handle.diagnostics_offset.min(bytes.len());
        ast_handle.diagnostics_offset = bytes.len();
        let text = std::str::from_utf8(&bytes[offset..])
            .context("Wasm plugin diagnostics are not valid UTF-8")?;
        let mut diagnostics = Vec::new();
        for line in text.lines().filter(|line| !line.is_empty()) {
            diagnostics.push(
                serde_json::from_str(line)
                    .with_context(|| format!("invalid Wasm plugin diagnostic JSON: {line}"))?,
            );
        }
        Ok(diagnostics)
    }

    /// Export the guest AST back into the host AST.
    pub fn export_ast<'inst, 'ast>(
        &self,
        ast: &mut AstCtx<'ast>,
        ast_handle: &AstHandle<'inst, 'ast, B>,
    ) -> anyhow::Result<()> {
        let mut inner = self.inner.borrow_mut();
        self.export_ast_inner(&mut inner, ast, ast_handle)
    }

    fn export_ast_inner<'inst, 'ast>(
        &self,
        inner: &mut InstanceInner<B>,
        ast: &mut AstCtx<'ast>,
        ast_handle: &AstHandle<'inst, 'ast, B>,
    ) -> Result<()> {
        inner.ensure_usable()?;
        ensure!(
            std::ptr::eq(self, ast_handle.instance),
            "Wasm AST handle belongs to a different instance"
        );
        ensure!(
            !ast_handle.poisoned,
            "Wasm AST handle is in an inconsistent state"
        );
        ensure!(
            std::ptr::eq(ast.source().as_ptr(), ast_handle.source.as_ptr())
                && ast.source().len() == ast_handle.source.len(),
            "Wasm AST handle belongs to a different AST"
        );
        let header = read_input_header(&inner.base, ast_handle.handle)?;
        let source_section = header.ast.sections[SOURCE_SECTION];
        let source_end = source_section
            .addr
            .checked_add(source_section.len)
            .context("Wasm plugin source range overflow")?;
        ensure!(
            (source_section.addr..source_end) == ast_handle.guest_source,
            "Wasm plugin changed the AST source"
        );
        let mut buffers: [Vec<u8>; SECTION_COUNT] = std::array::from_fn(|_| Vec::new());
        for (buffer, section) in buffers.iter_mut().zip(header.ast.sections) {
            let len = section.len as usize;
            buffer.resize(len, 0);
            if len != 0 {
                ensure!(section.addr != 0, "invalid plugin output section address");
                inner.base.read_memory_buffer(section.addr, buffer)?;
            }
        }
        let root = header.ast.root;
        let kinds = &buffers[KINDS_SECTION];
        ensure!(root != NO_ROOT, "Wasm plugin must return a program");
        ensure!(
            (root as usize) < kinds.len() && kinds[root as usize] == NodeKind::Program as u8,
            "Wasm plugin must return a program"
        );
        let result = Sections {
            root,
            flags: header.ast.flags,
            bytes: buffers.each_ref().map(Vec::as_slice),
        };
        // SAFETY: Trusted plugins must preserve the AST invariants. The section
        // ranges were read from linear memory above.
        unsafe { result.apply(ast) };
        Ok(())
    }

    fn release_ast(&self, handle: u32) {
        if let Ok(mut inner) = self.inner.try_borrow_mut() {
            if inner.failure.is_some() {
                return;
            }
            inner.release_input(handle);
        }
    }
}

fn call_u32<B: BaseInstance>(
    instance: &mut B,
    function: FunctionIndex,
    args: &[Value],
) -> Result<u32> {
    match instance
        .call_function(function, args)?
        .context("Wasm function returned no value")?
    {
        Value::I32(value) => Ok(value),
        Value::I64(_) => bail!("expected i32 result from Wasm function"),
    }
}

fn call_u64<B: BaseInstance>(
    instance: &mut B,
    function: FunctionIndex,
    args: &[Value],
) -> Result<u64> {
    match instance
        .call_function(function, args)?
        .context("Wasm function returned no value")?
    {
        Value::I64(value) => Ok(value),
        Value::I32(_) => bail!("expected i64 result from Wasm function"),
    }
}

fn call_unit<B: BaseInstance>(
    instance: &mut B,
    function: FunctionIndex,
    args: &[Value],
) -> Result<()> {
    match instance.call_function(function, args)? {
        None => Ok(()),
        Some(_) => bail!("expected no result from Wasm function"),
    }
}

fn read_input_header<B: BaseInstance>(instance: &B, input: u32) -> Result<InputHeader> {
    let mut bytes = [0u8; INPUT_HEADER_BYTES];
    instance.read_memory_buffer(input, &mut bytes)?;
    Ok(InputHeader::from_bytes(&bytes))
}
