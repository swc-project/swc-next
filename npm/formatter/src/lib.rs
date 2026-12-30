//! Print encoded formatting documents in native and Wasm hosts.
//!
//! The JavaScript wrapper supplies print settings and any source context
//! needed for a replacement. The binary protocol is internal to matching
//! wrappers and bindings.

use swc_next_bridge::bridge;
use swc_next_formatter::PrintConfig;

#[bridge(ts_args_type = "buffer: Uint8Array, options: Uint8Array")]
/// Internal binding API and binary protocol, not covered by semver. Use a matching SWC Next wrapper.
pub fn print_doc_buffer_sync(
    buffer: &[u8],
    options: Option<PrintConfig>,
) -> Result<String, String> {
    swc_next_formatter::bridge::print_doc(buffer, options)
}

#[bridge(
    ts_args_type = "buffer: Uint8Array, linePrefix: string, indent: string, options: Uint8Array"
)]
/// Prints a range Doc using the original source line's prefix and indentation.
pub fn print_range_doc_buffer_sync(
    buffer: &[u8],
    line_prefix: String,
    indent: String,
    options: Option<PrintConfig>,
) -> Result<String, String> {
    swc_next_formatter::bridge::print_range_doc(buffer, &line_prefix, &indent, options)
}

#[bridge(ts_args_type = "buffer: Uint8Array, options: Uint8Array")]
/// Internal binding API and binary protocol, not covered by semver. Use a matching SWC Next wrapper.
pub fn print_doc_buffer_with_cursor_sync(
    buffer: &[u8],
    options: Option<PrintConfig>,
) -> Result<Vec<u8>, String> {
    swc_next_formatter::bridge::print_doc_with_cursor(buffer, options)
}
