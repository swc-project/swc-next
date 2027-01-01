//! Build Markdown and MDX layouts from source or a parsed [`Document`].
//!
//! Use [`MarkdownDocumentProducer`] with a host session for source input.
//! [`ast_to_writer`] and [`ast_range_to_doc`] accept a document that already
//! owns its blocks, references and inline groups.
//!
//! ```
//! use swc_next_formatter_host::FormatSession;
//! use swc_next_formatter_markdown::{MarkdownDocumentProducer, SyntaxOptions};
//!
//! let session = FormatSession::default();
//! let options = SyntaxOptions::default();
//! let doc = session.produce(&MarkdownDocumentProducer, "#  Example\n", &options)?;
//! assert_eq!(doc.print(session.print_options()), "# Example\n");
//! # Ok::<(), swc_next_formatter_host::EmbeddedError>(())
//! ```

#![deny(clippy::all)]
#![deny(unused)]

mod blocks;
pub mod bridge;
mod document;
mod extensions;
mod fences;
mod front_matter;
mod inline;
mod link_text;
mod range;
mod tables;

use bridge::DeferredBlock;
pub use document::{
    Block, BlockExtension, BlockKind, CodeBlock, Description, DescriptionEntry, Document, Heading,
    ItemBlocks, List, ListItem, Table, TableCell, parse_document, parse_document_with_options,
};
pub use range::{FormatRangeError, ast_range_to_doc, plugin_range_document};
pub use swc_next_formatter_core::ProseWrap;
use swc_next_formatter_core::{Doc, Fragment, IndentWidth, Writer};
use swc_next_formatter_host::{DocumentProducer, EmbeddedError, FormatContext};
pub use swc_next_markdown_parser::{
    BlockMath, Dialect, Extensions, FrontMatterStyle, Inline, InlineKind, InlineMath, InlineNodes,
    Limits, Link, LinkTarget, MdxJsxContent, ParseOptions, Strikethrough, Syntax,
};
use swc_next_markdown_parser::{RecoveryReason, Span};

/// Markdown options independent of shared document layout.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct SyntaxOptions {
    /// Input dialect when formatting source. Preparsed documents carry their own.
    pub dialect: Dialect,
    /// `None` selects the dialect's Prettier-style extensions. Both dialects
    /// enable footnotes and require double tildes for strikethrough.
    /// Choose [`Self::dialect`] before calling [`Self::extensions_mut`].
    /// Use `Some(Extensions::default())` to disable all syntax extensions.
    pub extensions: Option<Extensions>,
    /// Determines which soft breaks and layout alternatives the producer
    /// puts in the document. The printer then fits them to the line width.
    /// With [`ProseWrap::Always`], a line can exceed that width when a break
    /// would introduce new syntax, such as a table or a footnote definition.
    ///
    /// With [`ProseWrap::Never`], the printer also removes extra column padding
    /// when an aligned table would exceed the available width. Other modes
    /// keep columns aligned. Every mode uses compact rows if a few long
    /// cells would make padding exceed eight times the compact cell widths.
    /// Table cells never wrap to fit the line width.
    pub prose_wrap: ProseWrap,
    /// Prefer single quotes for link titles when both quote styles fit.
    pub single_quote: bool,
}

impl SyntaxOptions {
    /// Parse with the same grammar used to format source. The resulting
    /// [`Document`] retains its grammar even if later syntax options change.
    pub fn parse(self, source: &str) -> Document<'_> {
        parse_document_with_options(source, self.parse_options())
    }

    /// Customize the current dialect's extensions. The override then applies
    /// until [`SyntaxOptions::extensions`] is reset to `None`.
    ///
    /// ```
    /// use swc_next_formatter_markdown::{InlineMath, SyntaxOptions};
    ///
    /// let mut options = SyntaxOptions::default();
    /// options.extensions_mut().alerts = true;
    /// options.extensions_mut().inline_math = InlineMath::SingleOrMore;
    /// assert!(options.parse_options().syntax.extensions.tables);
    /// ```
    pub fn extensions_mut(&mut self) -> &mut Extensions {
        self.extensions
            .get_or_insert_with(|| prettier_extensions(self.dialect))
    }

    /// Effective grammar for source and range formatting. The formatter
    /// enables extensions beyond the parser's plain Markdown defaults.
    /// For example, only the MDX defaults allow single-dollar inline math.
    pub fn parse_options(self) -> ParseOptions {
        ParseOptions {
            syntax: Syntax {
                dialect: self.dialect,
                extensions: self
                    .extensions
                    .unwrap_or_else(|| prettier_extensions(self.dialect)),
            },
            ..Default::default()
        }
    }
}

// The two Prettier parsers differ on single-dollar inline math.
fn prettier_extensions(dialect: Dialect) -> Extensions {
    Extensions {
        tables: true,
        task_lists: true,
        autolink_literals: true,
        footnotes: true,
        alerts: false,
        description_lists: false,
        wiki_links: true,
        liquid: true,
        strikethrough: Strikethrough::Double,
        inline_math: match dialect {
            Dialect::Markdown => InlineMath::DoubleOrMore,
            Dialect::Mdx => InlineMath::SingleOrMore,
        },
        block_math: BlockMath::Fenced,
        front_matter: FrontMatterStyle::Tagged,
    }
}

/// Metadata for a fenced code block whose fallback has a caller-owned label.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FenceSlot {
    /// Start of the source block as a UTF-8 byte offset.
    pub start: u32,
    /// Exclusive end of the source block as a UTF-8 byte offset.
    pub end: u32,
    /// Language name from the info string.
    pub language: String,
    /// Remaining info string, if present.
    pub meta: Option<String>,
    /// Source spelling to print when the decoded info would reparse with different fields.
    pub source_info: Option<String>,
    /// Complete guest document between the delimiter lines, with LF line endings.
    pub body: String,
}

/// A Markdown block whose surrounding syntax belongs to the parent formatter.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum EmbeddedBlock {
    Fence(FenceSlot),
    Mdx {
        start: u32,
        end: u32,
        language: &'static str,
        body: String,
    },
    FrontMatter {
        start: u32,
        end: u32,
        language: String,
        opening: String,
        closing: String,
        /// Complete guest document between the delimiter lines, with LF line endings.
        body: String,
    },
}

/// Produces Markdown documents within a formatting session.
///
/// Markdown owns fence delimiters, container prefixes and the gap after
/// front matter. Guests receive LF-normalized content and control significant
/// whitespace within it. A declined guest keeps its original content.
/// Choose the fence length to exceed the longest possible run of its
/// marker across all layouts of the formatted body.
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
        ast_to_writer(&syntax.parse(source), context, syntax)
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
            prose_wrap: options.prose_wrap,
            single_quote: options.single_quote,
            slots,
            prefix_columns: 0,
            blank_prefix: BlankPrefix::Empty,
            tab_widths: 0..=IndentWidth::MAX,
            lists_aligned: u16::MAX,
            shared_blocks: Default::default(),
            original_item_widths: true,
            html: blocks::HtmlRanges::new(document),
            prose_buffers: inline::ProseBuffers::default(),
        }
    }
}

struct Formatter<'a, 'services, 'slots> {
    document: &'slots Document<'a>,
    context: FormatContext<'a, 'services>,
    prose_wrap: ProseWrap,
    single_quote: bool,
    slots: Option<&'slots mut Vec<DeferredBlock<'a>>>,
    prefix_columns: usize,
    blank_prefix: BlankPrefix,
    // Nested list branches only need choices still reachable in their parent.
    tab_widths: std::ops::RangeInclusive<u8>,
    // Bit n enables ordered marker padding at a tab width of n.
    lists_aligned: u16,
    shared_blocks: std::collections::HashMap<u32, Fragment<'a>>,
    original_item_widths: bool,
    html: blocks::HtmlRanges,
    prose_buffers: inline::ProseBuffers,
}

#[derive(Clone, Copy)]
enum Prefix<'a> {
    Columns(usize),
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
        )? && !self.context.is_embedded()
        {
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
        let columns = match prefix {
            Prefix::Columns(width) => width,
            Prefix::Quote(text) => text.len(),
            Prefix::Footnote => 4,
        };
        if columns == 0 {
            return render(self, writer);
        }
        let outer = self.blank_prefix;
        self.blank_prefix = match prefix {
            Prefix::Quote(_) => BlankPrefix::Quote,
            Prefix::Footnote if matches!(outer, BlankPrefix::Quote) => BlankPrefix::QuotedFootnote,
            _ => outer,
        };
        self.prefix_columns += columns;
        // Markdown counts marker columns independently of the printer's
        // indent style. A nested quote or code block must keep those columns.
        let write = |writer: &mut Writer<'a>| render(self, writer);
        let result = match prefix {
            Prefix::Quote(text) => writer.align_text(text, write),
            Prefix::Columns(_) | Prefix::Footnote => writer.align_spaces(columns, write),
        };
        self.prefix_columns -= columns;
        self.blank_prefix = outer;
        result
    }
}

#[cfg(test)]
mod tests;
