//! Source-backed Markdown formatting and embedded code fence composition.
//!
//! Experimental and unstable. Use the Markdown parser's source spans to retain
//! constructs that require verbatim output.

#![deny(clippy::all)]
#![deny(unused)]

mod blocks;
pub mod bridge;
mod extensions;
mod fences;
mod front_matter;
mod inline;
mod link_text;
mod range;
mod tables;

use bridge::DeferredBlock;
pub use range::{FormatRangeError, ast_range_to_doc, plugin_range_document};
use swc_next_formatter_core::{Doc, Writer};
use swc_next_formatter_host::{DocumentProducer, EmbeddedError, FormatContext};
use swc_next_markdown_parser::{Block, BlockKind, Document, RecoveryReason, Span, parse};

/// Layout of soft breaks within Markdown prose.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ProseWrap {
    /// Keep the existing line breaks within paragraphs.
    #[default]
    Preserve,
    /// Wrap paragraphs to the document printer's line width.
    Always,
    /// Avoid wrapping prose while retaining meaningful source breaks.
    Never,
}

/// Markdown options independent of shared document layout.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SyntaxOptions {
    /// How to wrap paragraphs and other prose.
    pub prose_wrap: ProseWrap,
    /// Prefer single quotes for link titles when both quote styles fit.
    pub single_quote: bool,
}

/// Metadata for a fenced code block whose fallback has a caller-owned label.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FenceSlot {
    /// Start of the source block as a UTF-8 byte offset.
    pub start: usize,
    /// Exclusive end of the source block as a UTF-8 byte offset.
    pub end: usize,
    /// Language name from the info string.
    pub language: String,
    /// Remaining info string, if present.
    pub meta: Option<String>,
    /// Source spelling to print when the decoded info would reparse with different fields.
    pub source_info: Option<String>,
    /// Logical code with LF line endings and no structural terminal newline.
    pub body: String,
}

/// A Markdown block whose surrounding syntax belongs to the parent formatter.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum EmbeddedBlock {
    Fence(FenceSlot),
    FrontMatter {
        start: usize,
        end: usize,
        language: String,
        opening: String,
        closing: String,
        /// Complete guest document between the delimiter lines, with LF line endings.
        body: String,
    },
}

/// Produces Markdown documents within a formatting session.
#[derive(Debug, Default)]
pub struct MarkdownDocumentProducer;

impl MarkdownDocumentProducer {
    /// Parses source and builds its formatting instructions.
    ///
    /// See [`ast_to_writer`] for the writer's lifetime and consumption options.
    ///
    /// # Errors
    ///
    /// Returns an error if the source exceeds [`u32::MAX`] bytes or embedded formatting fails.
    pub fn write<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        syntax: SyntaxOptions,
    ) -> Result<Writer<'a>, EmbeddedError> {
        u32::try_from(source.len()).map_err(EmbeddedError::new)?;
        ast_to_writer(&parse(source), context, syntax)
    }
}

impl DocumentProducer for MarkdownDocumentProducer {
    type Options = SyntaxOptions;
    type Error = EmbeddedError;

    fn produce<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: &SyntaxOptions,
    ) -> Result<Doc<'a>, EmbeddedError> {
        self.write(context, source, *options).map(Writer::finish)
    }
}

/// Builds formatting instructions from a parsed Markdown document.
///
/// The writer borrows the source and session storage. The instructions omit a
/// leading BOM. Use [`Writer::with_doc`] to consume the document immediately or
/// [`Writer::finish`] to retain it.
///
/// # Errors
///
/// Returns an error if embedded formatting fails.
pub fn ast_to_writer<'a>(
    document: &Document<'a>,
    context: FormatContext<'a, '_>,
    options: SyntaxOptions,
) -> Result<Writer<'a>, EmbeddedError> {
    Formatter::new(document, context, options, None).document_writer()
}

/// Produces a fallback Doc and its replaceable blocks in source and label order.
pub fn plugin_document<'a>(
    document: &Document<'a>,
    context: FormatContext<'a, '_>,
    options: SyntaxOptions,
) -> Result<(Doc<'a>, Vec<EmbeddedBlock>), EmbeddedError> {
    let (doc, slots) = bridge::deferred_document(document, context, options)?;
    Ok((doc, slots.into_iter().map(|slot| slot.block).collect()))
}

impl<'a, 'services, 'doc> Formatter<'a, 'services, 'doc> {
    fn new(
        document: &'doc Document<'a>,
        context: FormatContext<'a, 'services>,
        options: SyntaxOptions,
        slots: Option<&'doc mut Vec<DeferredBlock<'a>>>,
    ) -> Self {
        Self {
            document,
            context,
            options,
            slots,
            prefix_columns: 0,
            blank_prefix: BlankPrefix::Empty,
            lists_aligned: true,
            original_item_widths: true,
            prose_buffers: inline::ProseBuffers::default(),
        }
    }
}

struct Formatter<'a, 'services, 'slots> {
    document: &'slots Document<'a>,
    context: FormatContext<'a, 'services>,
    options: SyntaxOptions,
    slots: Option<&'slots mut Vec<DeferredBlock<'a>>>,
    prefix_columns: usize,
    blank_prefix: BlankPrefix,
    lists_aligned: bool,
    original_item_widths: bool,
    prose_buffers: inline::ProseBuffers,
}

#[derive(Clone, Copy)]
enum Prefix<'a> {
    Indent(&'a str),
    Quote(&'a str),
    Footnote,
}

// A quote makes a blank line physically nonempty. Keep the full footnote
// indent on generated blank rows. A source separator can have just the quote
// marker, in which case the block formatter preserves that boundary.
#[derive(Clone, Copy)]
enum BlankPrefix {
    Empty,
    Quote,
    QuotedFootnote,
}

impl<'a> Formatter<'a, '_, '_> {
    fn document(&mut self) -> Result<Doc<'a>, EmbeddedError> {
        self.document_writer().map(Writer::finish)
    }

    fn document_writer(&mut self) -> Result<Writer<'a>, EmbeddedError> {
        let mut writer = Writer::new(self.context.allocator());
        if matches!(
            self.document.blocks.as_slice(),
            [Block {
                kind: BlockKind::Recovery(RecoveryReason::InputSize),
                ..
            }]
        ) {
            let source = self
                .document
                .source
                .strip_prefix('\u{feff}')
                .unwrap_or(self.document.source);
            if source.starts_with('\u{feff}') {
                // The second code point is content. Keep it away from the BOM position.
                writer.literal_line_with_indent();
            }
            blocks::write_borrowed_lines(&mut writer, source);
            return Ok(writer);
        }
        if self.blocks(
            &self.document.blocks,
            blocks::Container::Document {
                keep_front_matter_open: false,
            },
            &mut writer,
        )? {
            writer.literal_line();
        }
        Ok(writer)
    }

    fn text(&self, span: impl Into<Span>) -> &'a str {
        self.document.text(span)
    }

    fn blank_line(&self, writer: &mut Writer<'_>) {
        match self.blank_prefix {
            BlankPrefix::QuotedFootnote => writer.literal_line_with_indent(),
            BlankPrefix::Empty | BlankPrefix::Quote => writer.hard_line(),
        }
    }

    fn aligned<T>(
        &mut self,
        prefix: Prefix<'a>,
        writer: &mut Writer<'a>,
        render: impl FnOnce(&mut Self, &mut Writer<'a>) -> T,
    ) -> T {
        let text = match prefix {
            Prefix::Indent(text) | Prefix::Quote(text) => text,
            Prefix::Footnote => "    ",
        };
        if text.is_empty() {
            return render(self, writer);
        }
        let outer = self.blank_prefix;
        self.blank_prefix = match prefix {
            Prefix::Quote(_) => BlankPrefix::Quote,
            Prefix::Footnote if matches!(outer, BlankPrefix::Quote) => BlankPrefix::QuotedFootnote,
            _ => outer,
        };
        self.prefix_columns += text.len();
        let result = writer.align_text(text, |writer| render(self, writer));
        self.prefix_columns -= text.len();
        self.blank_prefix = outer;
        result
    }
}

#[cfg(test)]
mod tests;
