//! Build language documents for the Prettier plugin and native range API.
//!
//! The binding converts JavaScript UTF-16 selections to UTF-8 byte ranges.
//! A successful selection carries its actual replacement bounds back in
//! UTF-16. Printing and applying the edit belong to the host.

pub mod css;
pub mod graphql;
pub mod javascript;
pub mod json;
pub mod markdown;
pub mod markup;
pub mod yaml;

use swc_next_formatter::bridge::{FormatDocOutput, utf8_range, utf16_range_record};
use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{
    FormatContext, FormatRangeError, FormatSession, FrontMatterSlot, RangeDocument,
    RangeDocumentProducer,
};

/// Complete CSS and HTML inputs can have one deferred header at the root.
fn encode_with_front_matter<'a>(
    session: &'a FormatSession,
    source: &str,
    writer: Writer<'a>,
    slot: FrontMatterSlot<'a>,
) -> Result<FormatDocOutput, String> {
    let start = if source.starts_with('\u{feff}') { 3 } else { 0 };
    let block = swc_next_formatter_markdown::bridge::deferred_front_matter(slot, start)
        .map_err(|error| error.to_string())?;
    writer.with_doc(|doc| {
        let Some(block) = block else {
            return Ok(FormatDocOutput::Document(doc.encode()));
        };
        let record = markdown::encode_block(block, session)?;
        doc.encode_with_label_data(&[record])
            .map(FormatDocOutput::Document)
            .map_err(|error| error.to_string())
    })
}

fn format_range<P, E: std::fmt::Display>(
    context: FormatContext<'_, '_>,
    source: &str,
    requested: impl Into<std::range::Range<u32>>,
    producer: &P,
    syntax: &P::Options,
    format_error: impl FnOnce(E) -> Result<FormatDocOutput, String>,
) -> Result<FormatDocOutput, String>
where
    P: RangeDocumentProducer<RangeError = FormatRangeError<E>>,
{
    let requested = utf8_range(source, requested)?;
    match context.produce_range(producer, source, requested, syntax) {
        Ok(selected) => encode_range(context, source, selected),
        Err(FormatRangeError::Format(error)) => format_error(error),
        Err(error) => Err(error.to_string()),
    }
}

fn encode_range(
    context: FormatContext<'_, '_>,
    source: &str,
    selected: Option<RangeDocument<'_>>,
) -> Result<FormatDocOutput, String> {
    let Some(selected) = selected else {
        return Ok(FormatDocOutput::Document(
            Writer::new(context.allocator()).finish().encode(),
        ));
    };
    let bounds = utf16_range_record(source, selected.source_range());
    selected
        .into_document()
        .encode_with_label_data(&[bounds])
        .map(FormatDocOutput::Document)
        .map_err(|error| error.to_string())
}
