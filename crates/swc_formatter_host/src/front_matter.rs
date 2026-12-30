//! Shared document production for a complete front matter block.

use std::borrow::Cow;

use swc_next_formatter_core::{Doc, LabelId, Writer};

use crate::{
    DispatchOutcome, EmbeddedError, FormatContext, FrontMatter, InputKind, write_fenced_body,
};

/// A host can defer the header to an external printer. The label encloses
/// the complete original header so a missing guest requires no reconstruction.
pub struct FrontMatterSlot<'a> {
    label: LabelId,
    pub request: Option<FrontMatter<'a>>,
}

impl FrontMatterSlot<'_> {
    /// Reserve a caller-owned label. The request stays empty until a supported
    /// header is encountered.
    pub fn new(label: LabelId) -> Self {
        Self {
            label,
            request: None,
        }
    }
}

/// Format a YAML or TOML header through the host or leave a labeled request
/// for an external printer. The surrounding producer owns the following gap.
///
/// Keep the original header on fallback or when a guest layout could
/// introduce a closing marker, including inside a quoted string.
pub fn write_front_matter<'a>(
    w: &mut Writer<'a>,
    context: FormatContext<'a, '_>,
    header: FrontMatter<'a>,
    slot: Option<&mut FrontMatterSlot<'a>>,
) -> Result<(), EmbeddedError> {
    let original = |w: &mut Writer<'a>| w.literal_text(header.raw);
    let language = header.language();
    if !matches!(language, "yaml" | "toml") {
        original(w);
        return Ok(());
    }
    if let Some(slot) = slot {
        slot.request = Some(header);
        w.label(slot.label, original);
        return Ok(());
    }
    let outcome = context.embed_text_with(language, InputKind::Document, |arena| {
        match header.document() {
            Cow::Borrowed(body) => body,
            Cow::Owned(body) => arena.alloc_str(&body),
        }
    })?;
    if let DispatchOutcome::Formatted(doc) = outcome
        && !contains_closer(&header, &doc)
    {
        w.text(header.delimiter);
        w.text(header.tag);
        write_fenced_body(w, doc);
        w.text(header.closing);
    } else {
        original(w);
    }
    Ok(())
}

// A guest can split a marker across Doc fragments or expose it in a
// different layout. Prefer the original header even for quoted markers.
fn contains_closer(header: &FrontMatter<'_>, doc: &Doc<'_>) -> bool {
    doc.max_text_run(header.delimiter.as_bytes()[0]) >= 3
        || header.closes("...") && doc.max_text_run(b'.') >= 3
}
