//! Native and Wasm JSON document production.

use swc_next_bridge::bridge;
use swc_next_formatter::{
    bridge::{FormatDocOutput, utf8_range, utf16_range_record},
    json::{Error, FormatRangeError, JsonDocumentProducer, SourceKind, SyntaxOptions},
};
use swc_next_formatter_core::Writer;
use swc_next_formatter_host::FormatSession;

#[bridge(
    ts_args_type = "source: string, sourceKind: number, bracketSpacing: boolean, preserveObjectBreaks: boolean, trailingCommas: boolean, sortPackageJson: boolean",
    ts_return_type = "Uint8Array"
)]
/// Produces a JSON, JSONC or JSON.stringify document.
pub fn format_json_doc_buffer_sync(
    source: String,
    source_kind: u32,
    bracket_spacing: bool,
    preserve_object_breaks: bool,
    trailing_commas: bool,
    sort_package_json: bool,
) -> Result<FormatDocOutput, String> {
    // The host chooses the final layout when printing the document.
    let session = FormatSession::default();
    let (producer, syntax) = json_options(
        source_kind,
        bracket_spacing,
        preserve_object_breaks,
        trailing_commas,
        sort_package_json,
    )?;
    match producer.write(session.context(), &source, syntax) {
        Ok(writer) => Ok(FormatDocOutput::Document(
            writer.with_doc(|doc| doc.encode()),
        )),
        Err(error) => Ok(parse_error(error)),
    }
}

#[bridge(
    ts_args_type = "source: string, sourceKind: number, bracketSpacing: boolean, preserveObjectBreaks: boolean, trailingCommas: boolean, sortPackageJson: boolean, start: number, end: number",
    ts_return_type = "Uint8Array"
)]
/// Produces a JSON selection with its actual UTF-16 bounds.
#[allow(
    clippy::too_many_arguments,
    reason = "The binding passes scalar options across the native and Wasm ABIs."
)]
pub fn format_json_range_doc_buffer_sync(
    source: String,
    source_kind: u32,
    bracket_spacing: bool,
    preserve_object_breaks: bool,
    trailing_commas: bool,
    sort_package_json: bool,
    start: u32,
    end: u32,
) -> Result<FormatDocOutput, String> {
    let session = FormatSession::default();
    let requested = utf8_range(&source, start..end)?;
    let (producer, syntax) = json_options(
        source_kind,
        bracket_spacing,
        preserve_object_breaks,
        trailing_commas,
        sort_package_json,
    )?;
    let selected = match session.produce_range(&producer, &source, requested, &syntax) {
        Ok(Some(selected)) => selected,
        Ok(None) => {
            return Ok(FormatDocOutput::Document(
                Writer::new(session.allocator()).finish().encode(),
            ));
        }
        Err(FormatRangeError::Format(error)) => return Ok(parse_error(error)),
        Err(error) => return Err(error.to_string()),
    };
    let bounds = utf16_range_record(&source, selected.source_range());
    selected
        .into_document()
        .encode_with_label_data(&[bounds])
        .map(FormatDocOutput::Document)
        .map_err(|error| error.to_string())
}

fn json_options(
    source_kind: u32,
    bracket_spacing: bool,
    preserve_object_breaks: bool,
    trailing_commas: bool,
    sort_package_json: bool,
) -> Result<(JsonDocumentProducer, SyntaxOptions), String> {
    let kind = match source_kind {
        0 => SourceKind::Json,
        1 => SourceKind::Jsonc,
        2 => SourceKind::JsonStringify,
        3 => SourceKind::PackageJson,
        _ => return Err("Invalid JSON source kind".into()),
    };
    let syntax = SyntaxOptions {
        bracket_spacing,
        preserve_object_breaks,
        trailing_commas,
        sort_package_json,
    };
    Ok((JsonDocumentProducer::new(kind), syntax))
}

fn parse_error(error: Error) -> FormatDocOutput {
    FormatDocOutput::Error {
        start: error.span.start,
        end: error.span.end,
        message: error.kind.to_string(),
    }
}
