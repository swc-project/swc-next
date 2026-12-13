//! Deferred Markdown documents for the Prettier bridge.
//!
//! A host can keep the encoded fallback while awaiting a guest formatter.
//! A successful fence replacement uses its own locally labeled template.

use swc_next_formatter_core::Doc;
use swc_next_formatter_host::{EmbeddedError, FormatContext};
use swc_next_markdown_parser::Document;

use crate::{EmbeddedBlock, Formatter, SyntaxOptions};
pub use crate::{
    fences::{FenceBlankLines, FenceLayout},
    range::deferred_range_document,
};

/// A request for an external printer and the layout to use on success.
/// The original labeled document remains printable on its own as a fallback.
pub struct DeferredBlock<'a> {
    pub block: EmbeddedBlock,
    pub fence: Option<FenceLayout<'a>>,
}

/// Collect the fallback document and requests in label order.
pub fn deferred_document<'a>(
    document: &Document<'a>,
    context: FormatContext<'a, '_>,
    options: SyntaxOptions,
) -> Result<(Doc<'a>, Vec<DeferredBlock<'a>>), EmbeddedError> {
    let mut slots = Vec::new();
    let doc = Formatter::new(document, context, options, Some(&mut slots)).document()?;
    Ok((doc, slots))
}
