//! Native and Wasm JSON document production.

use swc_next_bridge::bridge;
use swc_next_formatter::{
    bridge::FormatDocOutput,
    json::{Error, JsonDocumentProducer, SourceKind, SyntaxOptions},
};
use swc_next_formatter_host::FormatSession;

#[bridge(
    ts_args_type = "source: string, jsonc: boolean, bracketSpacing: boolean, preserveObjectBreaks: boolean, trailingCommas: boolean",
    ts_return_type = "Uint8Array"
)]
/// Produces a JSON or JSONC document with normalized decimal numbers.
pub fn format_json_doc_buffer_sync(
    source: String,
    jsonc: bool,
    bracket_spacing: bool,
    preserve_object_breaks: bool,
    trailing_commas: bool,
) -> Result<FormatDocOutput, String> {
    // The host chooses the final layout when printing the document.
    let session = FormatSession::default();
    let (producer, syntax) = json_options(
        jsonc,
        bracket_spacing,
        preserve_object_breaks,
        trailing_commas,
    );
    match producer.write(session.context(), &source, syntax) {
        Ok(writer) => Ok(FormatDocOutput::Document(
            writer.with_doc(|doc| doc.encode()),
        )),
        Err(error) => Ok(parse_error(error)),
    }
}

fn json_options(
    jsonc: bool,
    bracket_spacing: bool,
    preserve_object_breaks: bool,
    trailing_commas: bool,
) -> (JsonDocumentProducer, SyntaxOptions) {
    let kind = if jsonc {
        SourceKind::Jsonc
    } else {
        SourceKind::Json
    };
    let syntax = SyntaxOptions {
        bracket_spacing,
        preserve_object_breaks,
        trailing_commas,
    };
    (JsonDocumentProducer::new(kind), syntax)
}

fn parse_error(error: Error) -> FormatDocOutput {
    FormatDocOutput::Error {
        start: error.span.start,
        end: error.span.end,
        message: error.kind.to_string(),
    }
}
