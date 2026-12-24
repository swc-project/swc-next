//! Native and Wasm bindings for the SWC Next Prettier plugin.
//!
//! Experimental and unstable. APIs, document formats, and formatting output may
//! change without notice.

pub mod css;
pub mod graphql;
pub mod javascript;
pub mod json;
pub mod markdown;
pub mod markup;
pub mod yaml;

use swc_next_formatter::bridge::{FormatDocOutput, utf8_range, utf16_range_record};
use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{FormatContext, FormatRangeError, RangeDocumentProducer};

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
    let selected = match context.produce_range(producer, source, requested, syntax) {
        Ok(Some(selected)) => selected,
        Ok(None) => {
            return Ok(FormatDocOutput::Document(
                Writer::new(context.allocator()).finish().encode(),
            ));
        }
        Err(FormatRangeError::Format(error)) => return format_error(error),
        Err(error) => return Err(error.to_string()),
    };
    let bounds = utf16_range_record(source, selected.source_range());
    selected
        .into_document()
        .encode_with_label_data(&[bounds])
        .map(FormatDocOutput::Document)
        .map_err(|error| error.to_string())
}
