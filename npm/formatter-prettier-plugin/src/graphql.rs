//! Native and Wasm GraphQL document production.

use swc_next_bridge::bridge;
use swc_next_formatter::{
    bridge::FormatDocOutput,
    graphql::{Error, GraphqlDocumentProducer, SyntaxOptions},
};
use swc_next_formatter_host::FormatSession;

#[bridge(
    ts_args_type = "source: string, bracketSpacing: boolean",
    ts_return_type = "Uint8Array"
)]
/// Produces a GraphQL document.
pub fn format_graphql_doc_buffer_sync(
    source: String,
    bracket_spacing: bool,
) -> Result<FormatDocOutput, String> {
    let session = FormatSession::default();
    let syntax = SyntaxOptions { bracket_spacing };
    Ok(
        match GraphqlDocumentProducer.write(session.context(), &source, syntax) {
            Ok(writer) => FormatDocOutput::Document(writer.with_doc(|doc| doc.encode())),
            Err(error) => parse_error(error),
        },
    )
}

#[bridge(
    ts_args_type = "source: string, bracketSpacing: boolean, start: number, end: number",
    ts_return_type = "Uint8Array"
)]
/// Produces a GraphQL selection with its actual UTF-16 bounds.
pub fn format_graphql_range_doc_buffer_sync(
    source: String,
    bracket_spacing: bool,
    start: u32,
    end: u32,
) -> Result<FormatDocOutput, String> {
    crate::format_range(
        FormatSession::default().context(),
        &source,
        start..end,
        &GraphqlDocumentProducer,
        &SyntaxOptions { bracket_spacing },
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
