//! Source-backed Markdown formatting and embedded code fence composition.
//!
//! Experimental and unstable. Use the Markdown parser's source spans to retain
//! constructs that require verbatim output.

#![deny(clippy::all)]
#![deny(unused)]

mod blocks;
mod extensions;
mod fences;
mod front_matter;
mod inline;
mod link_text;
mod range;
mod tables;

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
    /// Returns an error if embedded formatting fails.
    pub fn write<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        syntax: SyntaxOptions,
    ) -> Result<Writer<'a>, EmbeddedError> {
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
    let mut slots = Vec::new();
    let doc = Formatter::new(document, context, options, Some(&mut slots)).document()?;
    Ok((doc, slots))
}

impl<'a, 'services, 'doc> Formatter<'a, 'services, 'doc> {
    fn new(
        document: &'doc Document<'a>,
        context: FormatContext<'a, 'services>,
        options: SyntaxOptions,
        slots: Option<&'doc mut Vec<EmbeddedBlock>>,
    ) -> Self {
        Self {
            document,
            context,
            options,
            slots,
            prefix_columns: 0,
            blank_code_indent: BlankCodeIndent::default(),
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
    slots: Option<&'slots mut Vec<EmbeddedBlock>>,
    prefix_columns: usize,
    blank_code_indent: BlankCodeIndent,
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

#[derive(Clone, Copy, Default)]
struct BlankCodeIndent {
    // Alignment levels starting at the first footnote after the innermost quote.
    scopes: usize,
    retained_spaces: usize,
}

impl BlankCodeIndent {
    fn without_footnote_prefixes<'a>(
        self,
        writer: &mut Writer<'a>,
        write: impl FnOnce(&mut Writer<'a>),
    ) {
        if self.scopes == 0 {
            writer.align(self.retained_spaces, write);
        } else {
            writer.dedent(|writer| {
                Self {
                    scopes: self.scopes - 1,
                    ..self
                }
                .without_footnote_prefixes(writer, write);
            });
        }
    }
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

    fn text(&self, span: Span) -> &'a str {
        &self.document.source[span.start..span.end]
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
        let indent = self.blank_code_indent;
        match prefix {
            Prefix::Footnote => self.blank_code_indent.scopes += 1,
            // A quote marker prevents the row from being blank to outer footnotes.
            Prefix::Quote(_) => self.blank_code_indent = BlankCodeIndent::default(),
            Prefix::Indent(_) if indent.scopes != 0 => {
                self.blank_code_indent.scopes += 1;
                self.blank_code_indent.retained_spaces += text.len();
            }
            Prefix::Indent(_) => {}
        }
        self.prefix_columns += text.len();
        let result = writer.align_text(text, |writer| render(self, writer));
        self.prefix_columns -= text.len();
        self.blank_code_indent = indent;
        result
    }
}

#[cfg(test)]
mod tests;
