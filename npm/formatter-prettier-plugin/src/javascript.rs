//! Native and Wasm JavaScript and TypeScript formatting document production.
//!
//! Experimental and unstable. APIs, document formats, and formatting output may
//! change without notice.

use swc_next::js::parser::JsParserConfig as ParserConfig;
use swc_next_bridge::bridge;
use swc_next_formatter::js::{
    FormatOptions, JsFormatterConfig,
    bridge::{FormatDocOutput, RangeHost, format_range_doc},
};

#[bridge(
    ts_args_type = "source: string, parser: number, options: Uint8Array, includeEmbeds: boolean",
    ts_return_type = "Uint8Array"
)]
/// Internal binding API and binary protocol, not covered by semver. Use a matching SWC Next wrapper.
pub fn format_js_doc_buffer_sync(
    source: String,
    parser: Option<ParserConfig>,
    options: Option<JsFormatterConfig>,
    include_embeds: bool,
) -> Result<FormatDocOutput, String> {
    swc_next_formatter::js::bridge::format_plugin_doc(
        source,
        parser.map(Into::into),
        options,
        include_embeds,
    )
}

#[bridge(
    ts_args_type = "source: string, parser: number, options: Uint8Array, start: number, end: number, includeEmbeds: boolean",
    ts_return_type = "Uint8Array"
)]
/// Produces a range document for one half-open UTF-16 selection.
pub fn format_js_range_doc_buffer_sync(
    source: String,
    parser: Option<ParserConfig>,
    options: Option<JsFormatterConfig>,
    start: u32,
    end: u32,
    include_embeds: bool,
) -> Result<FormatDocOutput, String> {
    format_range_doc(
        source,
        parser.map(Into::into),
        options,
        start..end,
        FormatOptions::default(),
        RangeHost::Prettier {
            formatted_arguments: include_embeds.then_some(&[]),
        },
    )
}

#[bridge(
    ts_args_type = "source: string, parser: number, options: Uint8Array, start: number, end: number, formattedArguments: Uint8Array",
    ts_return_type = "Uint8Array"
)]
/// Resolves call layout for template arguments accepted by the Prettier host.
pub fn format_js_template_call_doc_buffer_sync(
    source: String,
    parser: Option<ParserConfig>,
    options: Option<JsFormatterConfig>,
    start: u32,
    end: u32,
    formatted_arguments: Vec<u8>,
) -> Result<FormatDocOutput, String> {
    let (words, rest) = formatted_arguments.as_chunks::<4>();
    if !rest.is_empty() {
        return Err("invalid template argument offsets".into());
    }
    let mut formatted: Vec<_> = words.iter().copied().map(u32::from_le_bytes).collect();
    formatted.sort_unstable();
    format_range_doc(
        source,
        parser.map(Into::into),
        options,
        start..end,
        FormatOptions::default(),
        RangeHost::Prettier {
            formatted_arguments: Some(&formatted),
        },
    )
}

#[bridge(
    ts_args_type = "source: string, parser: number, options: Uint8Array, start: number, end: number",
    ts_return_type = "Uint8Array"
)]
/// Produces the native layout and actual bounds of one UTF-16 selection.
pub fn format_js_native_range_doc_buffer_sync(
    source: String,
    parser: Option<ParserConfig>,
    options: Option<JsFormatterConfig>,
    start: u32,
    end: u32,
) -> Result<FormatDocOutput, String> {
    format_range_doc(
        source,
        parser.map(Into::into),
        options,
        start..end,
        FormatOptions::from_parts(Default::default(), Default::default()),
        RangeHost::Native,
    )
}
