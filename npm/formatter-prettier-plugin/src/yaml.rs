//! Native and Wasm YAML document production.

use swc_next_bridge::bridge;
use swc_next_formatter::{
    bridge::FormatDocOutput,
    yaml::{Error, ProseWrap, SyntaxOptions, YamlDocumentProducer},
};
use swc_next_formatter_core::{IndentWidth, PrintOptions};
use swc_next_formatter_host::FormatSession;

#[bridge(
    ts_args_type = "source: string, indentWidth: number, proseWrap: number, singleQuote: boolean, bracketSpacing: boolean, trailingCommas: boolean",
    ts_return_type = "Uint8Array"
)]
/// Produces a YAML document with space-only indentation.
pub fn format_yaml_doc_buffer_sync(
    source: String,
    indent_width: u32,
    prose_wrap: u32,
    single_quote: bool,
    bracket_spacing: bool,
    trailing_commas: bool,
) -> Result<FormatDocOutput, String> {
    let (session, options) = yaml_options(
        indent_width,
        prose_wrap,
        single_quote,
        bracket_spacing,
        trailing_commas,
    )?;
    Ok(
        match YamlDocumentProducer.write(session.context(), &source, options) {
            Ok(writer) => FormatDocOutput::Document(writer.with_doc(|doc| doc.encode())),
            Err(error) => parse_error(error),
        },
    )
}

#[bridge(
    ts_args_type = "source: string, indentWidth: number, proseWrap: number, singleQuote: boolean, bracketSpacing: boolean, trailingCommas: boolean, start: number, end: number",
    ts_return_type = "Uint8Array"
)]
/// Produces a YAML selection with its actual UTF-16 bounds.
#[allow(
    clippy::too_many_arguments,
    reason = "The binding passes scalar options across the native and Wasm ABIs."
)]
pub fn format_yaml_range_doc_buffer_sync(
    source: String,
    indent_width: u32,
    prose_wrap: u32,
    single_quote: bool,
    bracket_spacing: bool,
    trailing_commas: bool,
    start: u32,
    end: u32,
) -> Result<FormatDocOutput, String> {
    let (session, options) = yaml_options(
        indent_width,
        prose_wrap,
        single_quote,
        bracket_spacing,
        trailing_commas,
    )?;
    crate::format_range(
        session.context(),
        &source,
        start..end,
        &YamlDocumentProducer,
        &options,
        |error| Ok(parse_error(error)),
    )
}

fn yaml_options(
    indent_width: u32,
    prose_wrap: u32,
    single_quote: bool,
    bracket_spacing: bool,
    trailing_commas: bool,
) -> Result<(FormatSession, SyntaxOptions), String> {
    let indent_width = u8::try_from(indent_width).map_err(|_| "invalid YAML indent width")?;
    let session = FormatSession::new(PrintOptions {
        indent_width: IndentWidth::try_from(indent_width).map_err(|error| error.to_string())?,
        ..Default::default()
    });
    let options = SyntaxOptions {
        prose_wrap: match prose_wrap {
            0 => ProseWrap::Preserve,
            1 => ProseWrap::Always,
            2 => ProseWrap::Never,
            _ => return Err("invalid YAML prose wrap option".into()),
        },
        single_quote,
        bracket_spacing,
        trailing_commas,
    };
    Ok((session, options))
}

fn parse_error(error: Error) -> FormatDocOutput {
    FormatDocOutput::Error {
        start: error.span.start,
        end: error.span.end,
        message: error.message.to_owned(),
    }
}
