//! Rust SDK for whole-document SWC Wasm formatters.
//!
//! Implement [`FormatterPlugin`] and export a plugin value with [`export_plugin!`].
//! The host supplies a virtual path, layout and optional syntax configuration.
//! Return a Doc that borrows the input or the formatting session. The SDK
//! encodes it before releasing either, so the host can compose it with other Docs.
//!
//! ```
//! use swc_next_formatter_plugin::prelude::*;
//!
//! struct Words;
//!
//! impl FormatterPlugin for Words {
//!     const NAME: &'static str = "words";
//!     const EXTENSIONS: &'static [&'static str] = &["words"];
//!     type Options = ();
//!
//!     fn format<'a>(
//!         &self,
//!         ctx: PluginContext<'a, '_>,
//!         source: &'a str,
//!         _: &(),
//!     ) -> Result<Doc<'a>, PluginError> {
//!         let mut writer = ctx.writer();
//!         writer.group(false, |writer| {
//!             for (index, word) in source.split_whitespace().enumerate() {
//!                 if index != 0 {
//!                     writer.line();
//!                 }
//!                 writer.text(word);
//!             }
//!         });
//!         Ok(writer.finish())
//!     }
//! }
//!
//! export_plugin!(Words);
//! # let session = swc_next_formatter_plugin::FormatSession::default();
//! # let ctx = PluginContext::new(session.context(), "file.words");
//! # let doc = Words.format(ctx, "one  two", &()).unwrap();
//! # assert_eq!(doc.print(session.print_options()), "one two");
//! ```

#![deny(clippy::all, unused)]

#[cfg(any(test, all(target_arch = "wasm32", target_os = "unknown")))]
#[doc(hidden)]
pub mod guest;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod host;

pub use swc_next_formatter_core::{Doc, PrintOptions, Writer};
pub use swc_next_formatter_host::{
    DispatchOutcome, FormatContext, FormatSession, InputKind,
    protocol::SourceDiagnostic as PluginError,
};

/// Imports for a document plugin.
pub mod prelude {
    pub use crate::{Doc, FormatterPlugin, PluginContext, PluginError, Writer, export_plugin};
}

/// A formatter that produces layout instructions for the host printer.
pub trait FormatterPlugin {
    /// Plugin name reported to the host.
    const NAME: &'static str;
    /// File extensions without leading dots.
    const EXTENSIONS: &'static [&'static str];
    /// Syntax settings for one file. Use `()` for a plugin without options.
    type Options: Default;

    /// Decode a nonempty `set_override_config` payload. The default rejects
    /// overrides. The SDK uses `Options::default()` when there is no payload.
    fn decode_options(&self, _bytes: &[u8]) -> Result<Self::Options, PluginError> {
        Err(PluginError::new(
            0..0,
            "plugin does not support syntax options",
        ))
    }

    /// Produce a document or report an error in UTF-8 byte offsets. Use
    /// `0..0` for errors without a source location.
    fn format<'a>(
        &self,
        ctx: PluginContext<'a, '_>,
        source: &'a str,
        options: &Self::Options,
    ) -> Result<Doc<'a>, PluginError>;
}

/// The request path is transient. Only the source and the session may be
/// borrowed by a returned document.
#[derive(Clone, Copy)]
pub struct PluginContext<'a, 'request> {
    /// Session services for existing Rust document producers and custom fallback.
    pub format: FormatContext<'a, 'request>,
    /// Virtual file path for parser selection.
    pub path: &'request str,
}

impl<'a, 'request> PluginContext<'a, 'request> {
    /// Construct a request directly when exercising a plugin in a native test.
    pub fn new(format: FormatContext<'a, 'request>, path: &'request str) -> Self {
        Self { format, path }
    }

    pub fn writer(self) -> Writer<'a> {
        Writer::new(self.format.allocator())
    }

    /// Ask the host for an unprinted child Doc. Preserve the original lines
    /// when no provider accepts the request. Use [`FormatContext::embed_text`]
    /// directly when the parent syntax needs a different fallback.
    pub fn embed_text(self, language: &str, source: &'a str) -> Result<Doc<'a>, PluginError> {
        let outcome = self
            .format
            .embed_text(language, InputKind::Document, source)
            .map_err(|error| PluginError::new(0..0, error.to_string()))?;
        match outcome {
            DispatchOutcome::Formatted(doc) => Ok(doc),
            DispatchOutcome::Fallback(_) => {
                let mut writer = self.writer();
                writer.literal_text(source);
                Ok(writer.finish())
            }
        }
    }
}

/// Export one SWC v1 formatter from a `wasm32-unknown-unknown` cdylib.
/// Pass an expression that constructs the plugin. On native targets the
/// same source can exercise the trait directly without exporting ABI symbols.
#[macro_export]
macro_rules! export_plugin {
    ($plugin:expr $(,)?) => {
        #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
        const _: () = {
            ::std::thread_local! {
                static STATE: ::std::cell::RefCell<$crate::guest::Guest> = Default::default();
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn swc_formatter_plugin_version_1() -> u32 {
                1
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn clear_shared_bytes(len: usize) -> *mut u8 {
                STATE.with_borrow_mut(|guest| guest.reserve(len))
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn get_shared_bytes_ptr() -> *const u8 {
                STATE.with_borrow(|guest| guest.ptr())
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn get_plugin_info() -> usize {
                STATE.with_borrow_mut(|guest| guest.info(&$plugin))
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn register_config(id: u32) {
                STATE.with_borrow_mut(|guest| guest.register_config(id))
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn set_override_config() {
                STATE.with_borrow_mut(|guest| guest.set_override_config())
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn set_file_path() {
                STATE.with_borrow_mut(|guest| guest.set_file_path())
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn format(id: u32) -> usize {
                STATE.with_borrow_mut(|guest| guest.format(id, &$plugin))
            }
        };
    };
}
