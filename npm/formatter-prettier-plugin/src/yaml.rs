//! Native and Wasm YAML document production.

use swc_next_bridge::bridge;
use swc_next_formatter::{
    bridge::FormatDocOutput,
    yaml::{Error, ProseWrap, SyntaxOptions, YamlDocumentProducer},
};
use swc_next_formatter_host::FormatSession;

#[bridge(
    ts_args_type = "source: string, proseWrap: number, singleQuote: boolean, bracketSpacing: boolean, trailingCommas: boolean",
    ts_return_type = "Uint8Array"
)]
/// Produces a YAML document with space-only indentation.
pub fn format_yaml_doc_buffer_sync(
    source: String,
    prose_wrap: u32,
    single_quote: bool,
    bracket_spacing: bool,
    trailing_commas: bool,
) -> Result<FormatDocOutput, String> {
    let options = yaml_options(prose_wrap, single_quote, bracket_spacing, trailing_commas)?;
    let session = FormatSession::default();
    Ok(
        match YamlDocumentProducer.write(session.context(), &source, options) {
            Ok(writer) => FormatDocOutput::Document(writer.with_doc(|doc| doc.encode())),
            Err(error) => parse_error(error),
        },
    )
}

#[bridge(
    ts_args_type = "source: string, proseWrap: number, singleQuote: boolean, bracketSpacing: boolean, trailingCommas: boolean, start: number, end: number",
    ts_return_type = "Uint8Array"
)]
/// Produces a YAML selection with its actual UTF-16 bounds.
pub fn format_yaml_range_doc_buffer_sync(
    source: String,
    prose_wrap: u32,
    single_quote: bool,
    bracket_spacing: bool,
    trailing_commas: bool,
    start: u32,
    end: u32,
) -> Result<FormatDocOutput, String> {
    let options = yaml_options(prose_wrap, single_quote, bracket_spacing, trailing_commas)?;
    let session = FormatSession::default();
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
    prose_wrap: u32,
    single_quote: bool,
    bracket_spacing: bool,
    trailing_commas: bool,
) -> Result<SyntaxOptions, String> {
    Ok(SyntaxOptions {
        prose_wrap: match prose_wrap {
            0 => ProseWrap::Preserve,
            1 => ProseWrap::Always,
            2 => ProseWrap::Never,
            _ => return Err("invalid YAML prose wrap option".into()),
        },
        single_quote,
        bracket_spacing,
        trailing_commas,
    })
}

fn parse_error(error: Error) -> FormatDocOutput {
    FormatDocOutput::Error {
        start: error.span.start,
        end: error.span.end,
        message: error.message.to_owned(),
    }
}
