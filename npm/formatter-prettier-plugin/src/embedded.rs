//! Host records attached to SWCD labels in source order.

use swc_next_formatter::bridge::FormatDocOutput;
use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{EmbeddedError, FrontMatterSlot};

/// CSS and HTML can defer a single header at the document root.
pub(super) fn encode_with_front_matter(
    source: &str,
    writer: Writer<'_>,
    slot: FrontMatterSlot<'_>,
) -> Result<FormatDocOutput, String> {
    writer.with_doc(|doc| {
        let Some(header) = slot.request else {
            return Ok(FormatDocOutput::Document(doc.encode()));
        };
        let start = if source.starts_with('\u{feff}') { 3 } else { 0 };
        let record = FrontMatterRecord {
            start,
            end: u32::try_from(start as usize + header.raw.len())
                .map_err(|error| EmbeddedError::new(error).to_string())?,
            language: header.language(),
            body: &header.document(),
            opening: &header.opening(),
            closing: header.closing,
        }
        .encode()?;
        doc.encode_with_label_data(&[record])
            .map(FormatDocOutput::Document)
            .map_err(|error| error.to_string())
    })
}

/// The same record represents a root header and a header among other blocks.
pub(super) struct FrontMatterRecord<'a> {
    pub start: u32,
    pub end: u32,
    pub language: &'a str,
    pub body: &'a str,
    pub opening: &'a str,
    pub closing: &'a str,
}

impl FrontMatterRecord<'_> {
    pub fn encode(self) -> Result<Vec<u8>, String> {
        block_record(
            1,
            self.start,
            self.end,
            &[self.language, self.body, self.opening, self.closing],
        )
    }
}

pub(super) fn block_record(
    kind: u32,
    start: u32,
    end: u32,
    fields: &[&str],
) -> Result<Vec<u8>, String> {
    let mut record = Vec::new();
    record.extend(kind.to_le_bytes());
    record.extend(start.to_le_bytes());
    record.extend(end.to_le_bytes());
    for field in fields {
        write_text(&mut record, field)?;
    }
    Ok(record)
}

fn write_text(output: &mut Vec<u8>, text: &str) -> Result<(), String> {
    write_word(output, text.len())?;
    output.extend_from_slice(text.as_bytes());
    Ok(())
}

pub(super) fn write_word(output: &mut Vec<u8>, value: usize) -> Result<(), String> {
    let value = u32::try_from(value).map_err(|_| "Markdown document exceeds bridge size limit")?;
    output.extend(value.to_le_bytes());
    Ok(())
}
