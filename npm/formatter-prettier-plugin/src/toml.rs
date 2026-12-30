//! Native and Wasm TOML document production.

use swc_next_bridge::bridge;
use swc_next_formatter::{
    bridge::FormatDocOutput,
    toml::{Error, SyntaxOptions, TomlDocumentProducer},
};
use swc_next_formatter_host::FormatSession;

#[bridge(
    ts_args_type = "source: string, singleQuote: boolean, bracketSpacing: boolean",
    ts_return_type = "Uint8Array"
)]
/// Produces a TOML document in source order.
pub fn format_toml_doc_buffer_sync(
    source: String,
    single_quote: bool,
    bracket_spacing: bool,
) -> Result<FormatDocOutput, String> {
    let session = FormatSession::default();
    let syntax = SyntaxOptions::prettier(single_quote, bracket_spacing);
    Ok(
        match TomlDocumentProducer.write(session.context(), &source, syntax) {
            Ok(writer) => FormatDocOutput::Document(writer.with_doc(|doc| doc.encode())),
            Err(error) => parse_error(error),
        },
    )
}

#[bridge(
    ts_args_type = "source: string, singleQuote: boolean, bracketSpacing: boolean, start: number, end: number",
    ts_return_type = "Uint8Array"
)]
/// Produces a TOML selection with its actual UTF-16 bounds.
pub fn format_toml_range_doc_buffer_sync(
    source: String,
    single_quote: bool,
    bracket_spacing: bool,
    start: u32,
    end: u32,
) -> Result<FormatDocOutput, String> {
    crate::format_range(
        FormatSession::default().context(),
        &source,
        start..end,
        &TomlDocumentProducer,
        &SyntaxOptions::prettier(single_quote, bracket_spacing),
        |error| Ok(parse_error(error)),
    )
}

fn parse_error(error: Error) -> FormatDocOutput {
    FormatDocOutput::Error {
        start: error.span.start,
        end: error.span.end,
        message: error.message.to_owned(),
    }
}
