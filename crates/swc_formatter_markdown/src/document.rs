//! The formatter owns this tree and its inline storage.
use std::{borrow::Cow, sync::Arc};
use swc_next_markdown_parser::{
    self as md, Alignment, CodeSource, Definition, DefinitionEntry, Definitions, Dialect, Fence,
    FrontMatter, Ignore, Inline, InlineNodes, InlineStore, InlineText, Link, LinkId, ParseOptions,
    RecoveryReason, SourceLine, SourceLines, Span, Syntax, Task, extent, span_text, trim,
};

mod builder;
#[cfg(test)]
mod events;
#[cfg(test)]
mod tests;
pub(super) use builder::Builder;
pub use builder::{parse_document, parse_document_with_options};

/// A parsed document borrowing the complete source. Block and inline spans
/// refer to this input, including any leading BOM and container prefixes.
#[derive(Debug)]
pub struct Document<'a> {
    pub source: &'a str,
    pub lines: SourceLines,
    pub blocks: Vec<Block>,
    inline_store: InlineStore,
    pub(super) has_html_candidate: bool,
    /// Every occurrence in document order, including duplicate definitions.
    pub definitions: Vec<DefinitionEntry>,
    first_definitions: Definitions,
    syntax: Syntax,
}

impl<'a> Document<'a> {
    /// Return the original input without normalizing line endings.
    pub fn source(&self) -> &'a str {
        self.source
    }
    /// The grammar used to parse this document, including on a second pass.
    pub fn syntax(&self) -> &Syntax {
        &self.syntax
    }
    /// The dialect used to parse this document.
    pub fn dialect(&self) -> Dialect {
        self.syntax.dialect
    }
    /// Read the original UTF-8 bytes covered by a span or a range literal.
    pub fn text(&self, span: impl Into<Span>) -> &'a str {
        span_text(self.source, span)
    }
    /// Resolve a reference using its label or its normalized identifier. The first definition wins.
    pub fn definition(&self, label: &str) -> Option<&DefinitionEntry> {
        self.first_definitions
            .lookup(label)
            .map(|index| &self.definitions[index])
    }
}

#[derive(Debug)]
pub struct Block {
    /// Source lines in order, with enclosing list and quote prefixes removed.
    pub lines: SourceLines,
    pub kind: BlockKind,
}

impl Block {
    /// Text following the opening math delimiter, excluding horizontal whitespace.
    pub fn math_meta(&self, source: &str) -> Option<Span> {
        let BlockKind::Extension(BlockExtension::Math { opening_end, .. }) = self.kind else {
            return None;
        };
        let meta = trim(source, opening_end..self.lines[0].content.end);
        (!meta.is_empty()).then_some(meta)
    }
    /// Physical byte extent of the block, including its internal line endings.
    #[inline]
    pub fn span(&self) -> Span {
        if let BlockKind::Recovery(RecoveryReason::InputSize) = self.kind {
            return Span::from(0..self.lines.last().map_or(0, |l| l.ending().end));
        }
        extent(&self.lines)
    }
    /// Clip the leaf's logical source lines to a physical byte range.
    pub fn fragments(&self, span: impl Into<Span>) -> impl Iterator<Item = SourceLine> + '_ {
        let span = span.into();
        let start = self
            .lines
            .partition_point(|line| line.ending().end <= span.start);
        self.lines[start..]
            .iter()
            .take_while(move |line| line.raw.start < span.end)
            .filter_map(move |line| line.clipped(span))
    }
    /// Read logical contents across physical lines, with line endings normalized to LF.
    pub fn logical_text(&self, source: &str, span: impl Into<Span>) -> String {
        let mut text = String::new();
        for line in self.fragments(span) {
            line.append(source, &mut text);
            if !line.ending().is_empty() {
                text.push('\n');
            }
        }
        text
    }
}

/// A source-backed code block. An edit replaces the logical body without
/// changing the syntax or the source mapping of the original document.
#[derive(Debug)]
pub struct CodeBlock<T> {
    pub syntax: Box<T>,
    pub replacement: Option<String>,
}

impl<T: AsRef<CodeSource>> CodeBlock<T> {
    /// Lines and positions from the original Markdown, even after editing.
    pub fn original(&self) -> &CodeSource {
        self.syntax.as_ref().as_ref()
    }

    /// The current logical body without the final physical terminator.
    pub fn value<'a>(&'a self, source: &'a str) -> Cow<'a, str> {
        match &self.replacement {
            Some(text) => Cow::Borrowed(text),
            None => self.original().value(source),
        }
    }
}

#[derive(Debug)]
pub enum BlockKind {
    Paragraph(InlineNodes),
    Heading(Heading),
    ThematicBreak,
    BlockQuote(Vec<Block>),
    List(List),
    Fence(CodeBlock<Fence>),
    IndentedCode(CodeBlock<CodeSource>),
    Definition(Arc<Definition>),
    Table(Table),
    FrontMatter(FrontMatter),
    Html,
    Ignore(Ignore),
    Blank,
    Extension(BlockExtension),
    Recovery(RecoveryReason),
}

#[derive(Debug)]
pub enum BlockExtension {
    Alert {
        label: Span,
        blocks: Vec<Block>,
    },
    Footnote {
        label: Span,
        blocks: Vec<Block>,
    },
    DescriptionList {
        entries: Vec<DescriptionEntry>,
    },
    /// Math block. Use [`Block::math_meta`] for metadata.
    Math {
        /// Byte offset immediately after the opening run of dollar signs.
        opening_end: u32,
        closing: Option<Span>,
        /// Content lines with container prefixes and opening indentation removed.
        body: Box<[SourceLine]>,
    },
    /// A standalone template tag or output expression.
    Liquid {
        opening: Span,
        closing: Span,
    },
    MdxEsm,
    MdxJsx {
        content: md::MdxJsxContent,
        has_open_parent: bool,
    },
    MdxExpression,
}
#[derive(Debug)]
pub struct DescriptionEntry {
    pub terms: Vec<Block>,
    pub descriptions: Vec<Description>,
}
#[derive(Debug)]
pub struct Description {
    pub marker: Span,
    pub span: Span,
    pub blocks: Vec<Block>,
}

#[derive(Debug)]
pub struct Heading {
    pub level: u8,
    // An ATX run is nonempty. Its source width is independent of edits to level.
    opening: Span,
    /// Optional ATX closing run, or the setext underline.
    pub closing: Option<Span>,
    pub children: InlineNodes,
}

impl Heading {
    /// Return the ATX marker, if present.
    pub fn opening(&self) -> Option<Span> {
        (!self.opening.is_empty()).then_some(self.opening)
    }
}

#[derive(Debug)]
pub struct List {
    pub ordered: bool,
    // List markers have at most nine digits. Zero is a valid first number.
    start: u32,
    pub items: Vec<ListItem>,
}

impl List {
    /// The first number in an ordered list, or `None` for a bullet list.
    pub fn start(&self) -> Option<u32> {
        self.ordered.then_some(self.start)
    }
}

#[derive(Debug)]
pub struct ListItem {
    pub span: Span,
    pub marker: Span,
    pub task: Option<Task>,
    pub blocks: ItemBlocks,
}

/// A list item commonly contains a single paragraph.
pub type ItemBlocks = smallvec::SmallVec<[Block; 1]>;
/// A table's [rows](Self::rows) include the header. The delimiter is the second
/// source line of the enclosing block.
#[derive(Debug)]
pub struct Table {
    cells: Box<[TableCell]>,
    row_ends: Box<[u32]>,
}

impl Table {
    pub(super) fn cell_count(&self) -> usize {
        self.cells.len()
    }

    /// Header cells in source order. Every parsed table has a header.
    pub fn header(&self) -> &[TableCell] {
        &self.cells[..self.row_ends[0] as usize]
    }

    /// Data rows in source order, excluding the header and delimiter.
    pub fn body(&self) -> impl ExactSizeIterator<Item = &[TableCell]> {
        self.rows().skip(1)
    }

    /// Column alignments in header order.
    pub fn alignments(&self) -> impl ExactSizeIterator<Item = Alignment> + '_ {
        self.header().iter().map(|cell| cell.alignment)
    }

    /// An additional cell beyond the declared columns has no alignment.
    pub fn alignment(&self, column: usize) -> Alignment {
        self.header()
            .get(column)
            .map_or(Alignment::None, |cell| cell.alignment)
    }

    /// Rows in source order, starting with the header and excluding the delimiter.
    /// Each row contains exactly the cells present in the source.
    pub fn rows(&self) -> impl ExactSizeIterator<Item = &[TableCell]> {
        let mut start = 0;
        self.row_ends.iter().map(move |&end| {
            let end = end as usize;
            let row = &self.cells[start..end];
            start = end;
            row
        })
    }
}

#[derive(Debug)]
pub struct TableCell {
    // Only populated on header cells.
    alignment: Alignment,
    pub span: Span,
    pub children: InlineNodes,
}
impl Document<'_> {
    /// Borrow an ordered group of inline children from this document.
    ///
    /// ```
    /// use swc_next_formatter_markdown::{parse_document, BlockKind, InlineKind};
    ///
    /// let doc = parse_document("*hello*");
    /// let BlockKind::Paragraph(group) = doc.blocks[0].kind else { panic!() };
    /// let InlineKind::Emphasis(children) = doc.inlines(group)[0].kind else { panic!() };
    /// assert_eq!(doc.text(doc.inlines(children)[0].span), "hello");
    /// ```
    pub fn inlines(&self, group: InlineNodes) -> &[Inline] {
        self.inline_store.nodes(group)
    }

    /// Borrow the payload of a link or image from this document.
    pub fn link(&self, id: LinkId) -> &Link {
        self.inline_store.link(id)
    }

    /// Read the normalized code span value or reference identifier from this document.
    pub fn inline_text(&self, value: InlineText) -> &str {
        self.inline_store.text(value)
    }

    /// Resolve the normalized identifier stored on a reference link or image.
    pub fn reference_definition(&self, identifier: InlineText) -> Option<&DefinitionEntry> {
        self.first_definitions
            .get(self.inline_text(identifier))
            .map(|index| &self.definitions[index])
    }
}
