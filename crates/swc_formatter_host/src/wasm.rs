//! Wasm document producers for the Rust formatter host.
//!
//! [`WasmPlugin::new`] compiles a module and links its imports once using a
//! shared Wasmtime engine. Each [`DocumentProducer::produce`] call gets a fresh
//! instance, including when a guest calls back into the same dispatcher.
//! The returned Doc borrows only the source and session.
//!
//! ```no_run
//! use swc_next_formatter_host::{FormatSession, wasm::WasmPlugin};
//!
//! let plugin = WasmPlugin::new(&std::fs::read("plugin.wasm")?)?;
//! let session = FormatSession::default();
//! let doc = session.produce(&plugin, r#"{"answer":42}"#, "input.json")?;
//! let output = doc.print(session.print_options());
//! # Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
//! ```
//!
//! # Guest ABI
//!
//! Each module exports exactly one [`Protocol`] marker, a function of type
//! `() -> u32`. The host checks its name without executing it. SWC plugins
//! export `memory`, `clear_shared_bytes(len) -> ptr` and `get_shared_bytes_ptr() -> ptr`.
//! Lengths and pointers are unsigned wasm32 byte counts and offsets. The guest
//! owns the shared buffer. The host obtains a fresh view after each guest call.
//!
//! For each row the host asks the guest to reserve space with `clear_shared_bytes`,
//! writes the bytes, then calls the named export. The single configuration in
//! each instance has ID 1.
//!
//! | Export | SWC v1 input |
//! | --- | --- |
//! | `register_config(id)` | Binary `encodePrintConfig` v1, all fields present |
//! | `set_override_config()` (optional) | Guest syntax bytes |
//! | `set_file_path()` | UTF-8 path |
//! | `format(id) -> u32` | UTF-8 source |
//!
//! SWC returns the byte length of the existing SWCD document or SWCE diagnostic.
//! The host copies SWCD into the session, including its string pool and labels,
//! then calls [`Doc::decode`]. The parent can compose that Doc before printing.
//! SWCE produces a [`SourceDiagnostic`] with a checked UTF-8 span.
//!
//! # Embedded documents
//!
//! SWC guests call [`FormatContext::embed_text_with`] on the active context.
//! Applications route the language in their [`EmbeddedDispatcher`](crate::EmbeddedDispatcher).
//! The request uses [`InputKind::Document`](crate::InputKind::Document).
//! Use [`WasmPlugin::produce_embedded`] to let the parent retain the original
//! source if a child plugin fails.
//!
//! * `swc.host_format(language_ptr, language_len, source_ptr, source_len) -> len`
//!   returns the length of the child's SWCD. Zero means fallback. A provider
//!   error aborts the call. Use `swc.host_write_buffer(ptr)` once to copy the bytes.
//!
//! # Limits
//!
//! This prototype handles whole UTF-8 documents. It has no WASI environment,
//! range or template protocol, cancellation service or instance pool.
//! Each instance has a 128 MiB linear memory limit and
//! a configurable [fuel budget](WasmPlugin::with_fuel). Use trusted plugins. These limits
//! do not bound host-side Doc expansion, nested calls or printing.

mod imports;
mod instance;

use std::{error::Error, sync::LazyLock};

use swc_next_allocator::vec::ArenaVec;
use swc_next_formatter_core::Doc;
use wasmtime::{Config, Engine, ExternType, InstancePre, Linker, Module, ValType};

use self::instance::{Guest, State};
pub use crate::protocol::SourceDiagnostic;
use crate::{
    DispatchOutcome, DocumentProducer, FallbackReason, FormatContext,
    protocol::encode_print_options,
};

type Result<T, E = Box<dyn Error + Send + Sync>> = std::result::Result<T, E>;

static ENGINE: LazyLock<wasmtime::Result<Engine>> = LazyLock::new(|| {
    let mut config = Config::new();
    config.consume_fuel(true);
    Engine::new(&config)
});

/// The ABI advertised by a plugin's exported version function.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Protocol {
    /// `swc_formatter_plugin_version_1`. Configuration uses the binary print
    /// options record. `format` returns the length of an SWCD or SWCE buffer.
    SwcV1,
}

impl Protocol {
    fn detect(module: &Module) -> Result<Self> {
        let mut protocol = None;
        for export in module.exports() {
            let name = export.name();
            let kind = match name {
                "swc_formatter_plugin_version_1" => Self::SwcV1,
                _ if name.starts_with("swc_formatter_plugin_version_") => {
                    return Err(format!("unsupported formatter plugin version: {name}").into());
                }
                _ => continue,
            };
            if !matches!(export.ty(), ExternType::Func(f) if f.params().len() == 0
                && f.results().len() == 1 && matches!(f.result(0), Some(ValType::I32)))
            {
                return Err(format!("invalid formatter plugin marker: {name}").into());
            }
            if protocol.replace(kind).is_some() {
                return Err("ambiguous formatter plugin version".into());
            }
        }
        protocol.ok_or_else(|| "missing formatter plugin version".into())
    }
}

/// A compiled formatter. Pass a UTF-8 file path as its producer options.
/// Paths are sent to the guest for syntax selection and never opened by the host.
pub struct WasmPlugin {
    pre: InstancePre<State>,
    protocol: Protocol,
    overrides: Vec<u8>,
    fuel: u64,
}

impl WasmPlugin {
    /// Compiles a binary WebAssembly module and resolves its protocol's imports.
    /// The module's start function runs only when creating an instance.
    pub fn new(bytes: &[u8]) -> Result<Self> {
        let engine = ENGINE
            .as_ref()
            .map_err(|error| format!("initializing Wasmtime: {error:#}"))?;
        let module = Module::from_binary(engine, bytes)?;
        let protocol = Protocol::detect(&module)?;
        let mut linker = Linker::new(engine);
        imports::link(&mut linker, protocol)?;
        Ok(Self {
            pre: linker.instantiate_pre(&module)?,
            protocol,
            overrides: Vec::new(),
            fuel: 1_000_000_000,
        })
    }

    pub fn protocol(&self) -> Protocol {
        self.protocol
    }

    /// Sets the Wasmtime fuel budget for each invocation, including module
    /// initialization. The default is one billion units. A guest that exhausts
    /// the budget fails the request. Nested producers have their own budgets.
    #[must_use]
    pub fn with_fuel(mut self, fuel: u64) -> Self {
        self.fuel = fuel;
        self
    }

    /// Supplies per-file syntax overrides to `set_override_config`.
    pub fn with_overrides(mut self, bytes: Vec<u8>) -> Result<Self> {
        self.overrides = bytes;
        Ok(self)
    }

    /// Run a child plugin with the context supplied to an embedded dispatcher.
    /// Any failure, including a guest trap, asks the parent to use its source
    /// layout. A successful empty document still replaces the source.
    /// Use [`FormatContext::produce`] to propagate errors instead.
    pub fn produce_embedded<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        path: &str,
    ) -> DispatchOutcome<Doc<'a>> {
        match context.produce(self, source, path) {
            Ok(doc) => DispatchOutcome::Formatted(doc),
            Err(_) => DispatchOutcome::Fallback(FallbackReason::Unsupported),
        }
    }

    fn configured_guest<'a, 'services>(
        &self,
        context: FormatContext<'a, 'services>,
    ) -> Result<Guest<'a, 'services>> {
        let mut guest = Guest::instantiate(self, context)?;
        let layout = context.print_options();
        match self.protocol {
            Protocol::SwcV1 => guest.send(&encode_print_options(layout))?,
        }
        guest.call::<_, ()>("register_config", 1_u32)?;
        Ok(guest)
    }
}

impl DocumentProducer for WasmPlugin {
    type Options = str;
    type Error = Box<dyn Error + Send + Sync>;

    fn produce<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        path: &str,
    ) -> Result<Doc<'a>> {
        let mut guest = self.configured_guest(context)?;
        if !self.overrides.is_empty() {
            guest.send(&self.overrides)?;
            guest.call::<_, ()>("set_override_config", ())?;
        }
        guest.send(path.as_bytes())?;
        guest.call::<_, ()>("set_file_path", ())?;
        guest.send(source.as_bytes())?;
        let result = guest.call::<_, u32>("format", 1_u32)?;
        match self.protocol {
            Protocol::SwcV1 => decode(context, source, guest.receive(result)?),
        }
    }
}

fn decode<'a>(context: FormatContext<'a, '_>, source: &str, bytes: &[u8]) -> Result<Doc<'a>> {
    if bytes.starts_with(b"SWCE") {
        let error =
            SourceDiagnostic::decode(source, bytes).ok_or("invalid formatter diagnostic")?;
        return Err(Box::new(error));
    }
    // Decoding borrows the string pool and label records. Copy the frame once
    // before the instance and its linear memory are released.
    let mut frame = ArenaVec::with_capacity_in(bytes.len(), context.allocator());
    frame.extend_from_slice_copy(bytes);
    Ok(Doc::decode(context.allocator(), frame.into_bump_slice())?)
}

#[cfg(test)]
mod tests;
