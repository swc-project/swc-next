//! Build language documents for the Prettier plugin and native range API.
//!
//! The binding converts JavaScript UTF-16 selections to UTF-8 byte ranges.
//! A successful selection carries its actual replacement bounds back in
//! UTF-16. Printing and applying the edit belong to the host.

pub mod css;
mod embedded;
pub mod graphql;
pub mod javascript;
pub mod json;
pub mod markdown;
pub mod markup;
pub mod toml;
pub mod yaml;

use swc_next_formatter::bridge::{FormatDocOutput, utf8_range, utf16_range_record};
use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{
    FormatContext, FormatRangeError, RangeDocument, RangeDocumentProducer,
};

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
