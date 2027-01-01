//! Build JavaScript and TypeScript documents. The Prettier host can resolve
//! template guests before choosing the surrounding call layout. Native
//! selections use the built-in dispatcher.

use swc_next::js::parser::JsParserConfig as ParserConfig;
use swc_next_bridge::bridge;
use swc_next_formatter::js::bridge::{
    FormatDocOutput, JsDocOptions, RangeHost, TemplateCallLayout, format_range_doc,
};
use swc_next_formatter_host::InputOrigin;

fn input_origin(code_fence: bool) -> InputOrigin {
    if code_fence {
        InputOrigin::CodeFence
    } else {
        InputOrigin::Unspecified
    }
}

#[bridge(
    ts_args_type = "source: string, parser: number, options: Uint8Array, includeEmbeds: boolean, codeFence: boolean",
    ts_return_type = "Uint8Array"
)]
/// Internal binding API and binary protocol, not covered by semver. Use a matching SWC Next wrapper.
pub fn format_js_doc_buffer_sync(
    source: String,
    parser: Option<ParserConfig>,
    options: Option<JsDocOptions>,
    include_embeds: bool,
    code_fence: bool,
) -> Result<FormatDocOutput, String> {
    swc_next_formatter::js::bridge::format_plugin_doc(
        source,
        parser.map(Into::into),
        options,
        include_embeds,
        input_origin(code_fence),
    )
}

#[bridge(
    ts_args_type = "source: string, parser: number, options: Uint8Array, start: number, end: number, includeEmbeds: boolean, codeFence: boolean",
    ts_return_type = "Uint8Array"
)]
/// Produces a range document for one half-open UTF-16 selection.
pub fn format_js_range_doc_buffer_sync(
    source: String,
    parser: Option<ParserConfig>,
    options: Option<JsDocOptions>,
    start: u32,
    end: u32,
    include_embeds: bool,
    code_fence: bool,
) -> Result<FormatDocOutput, String> {
    format_range_doc(
        source,
        parser.map(Into::into),
        options,
        start..end,
        RangeHost::Prettier {
            input_origin: input_origin(code_fence),
            call_layouts: include_embeds.then_some(&[]),
        },
    )
}

#[bridge(
    ts_args_type = "source: string, parser: number, options: Uint8Array, start: number, end: number, formattedArguments: Uint8Array, codeFence: boolean",
    ts_return_type = "Uint8Array"
)]
/// Resolves call layout for template arguments accepted by the Prettier host.
pub fn format_js_template_call_doc_buffer_sync(
    source: String,
    parser: Option<ParserConfig>,
    options: Option<JsDocOptions>,
    start: u32,
    end: u32,
    formatted_arguments: Vec<u8>,
    code_fence: bool,
) -> Result<FormatDocOutput, String> {
    // One opening backtick offset and two independent decisions per guest.
    let (records, rest) = formatted_arguments.as_chunks::<5>();
    if !rest.is_empty() {
        return Err("invalid template call layouts".into());
    }
    let mut formatted = Vec::with_capacity(records.len());
    for &[a, b, c, d, flags] in records {
        if flags > 3 {
            return Err("invalid template call flags".into());
        }
        formatted.push(TemplateCallLayout {
            start: u32::from_le_bytes([a, b, c, d]),
            release_callee: flags & 1 != 0,
            breaks: Some(flags & 2 != 0),
        });
    }
    formatted.sort_unstable_by_key(|layout| layout.start);
    format_range_doc(
        source,
        parser.map(Into::into),
        options,
        start..end,
        RangeHost::Prettier {
            input_origin: input_origin(code_fence),
            call_layouts: Some(&formatted),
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
    options: Option<JsDocOptions>,
    start: u32,
    end: u32,
) -> Result<FormatDocOutput, String> {
    format_range_doc(
        source,
        parser.map(Into::into),
        options,
        start..end,
        RangeHost::Native,
    )
}
