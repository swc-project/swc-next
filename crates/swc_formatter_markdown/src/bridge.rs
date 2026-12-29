//! Deferred Markdown documents for the Prettier bridge.
//!
//! A host can keep the encoded fallback while awaiting a guest formatter.
//! A successful fence replacement uses its own locally labeled template.

use crate::document::Document;
use swc_next_formatter_core::{Doc, Writer};
use swc_next_formatter_host::{EmbeddedError, FormatContext, FrontMatterSlot};

use crate::{EmbeddedBlock, Formatter, SyntaxOptions};
pub use crate::{
    fences::{FenceBlankLines, FenceLayout},
    range::{deferred_range_document, deferred_source_range},
};

/// A request for an external printer and the layout to use on success.
/// The original labeled document remains printable on its own as a fallback.
pub struct DeferredBlock<'a> {
    pub block: EmbeddedBlock,
    pub fence: Option<FenceLayout<'a>>,
}

/// Front matter uses the same block record in Markdown, HTML and CSS.
pub fn deferred_front_matter(
    slot: FrontMatterSlot<'_>,
    start: u32,
) -> Result<Option<DeferredBlock<'_>>, EmbeddedError> {
    let Some(header) = slot.request else {
        return Ok(None);
    };
    let end = u32::try_from(start as usize + header.raw.len()).map_err(EmbeddedError::new)?;
    Ok(Some(DeferredBlock {
        block: EmbeddedBlock::FrontMatter {
            start,
            end,
            language: header.language().to_owned(),
            opening: format!("{}{}", header.delimiter, header.tag),
            closing: header.closing.to_owned(),
            body: header.document().into_owned(),
        },
        fence: None,
    }))
}

/// Collect the fallback document and requests in label order.
pub fn deferred_document<'a>(
    document: &Document<'a>,
    context: FormatContext<'a, '_>,
    options: SyntaxOptions,
) -> Result<(Doc<'a>, Vec<DeferredBlock<'a>>), EmbeddedError> {
    let (writer, slots) = deferred_writer(document, context, options)?;
    Ok((writer.finish(), slots))
}

/// Collect requests in label order and leave the fallback in its writer.
/// Use [`Writer::with_doc`] to encode it immediately without copying the root instructions.
pub fn deferred_writer<'a>(
    document: &Document<'a>,
    context: FormatContext<'a, '_>,
    options: SyntaxOptions,
) -> Result<(Writer<'a>, Vec<DeferredBlock<'a>>), EmbeddedError> {
    let mut slots = Vec::new();
    let writer = Formatter::new(document, context, options, Some(&mut slots)).document_writer()?;
    Ok((writer, slots))
}
