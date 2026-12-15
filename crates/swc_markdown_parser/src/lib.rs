//! Parse Markdown into ordered blocks, inline nodes, and ranges into the original UTF-8 source.

mod block;
mod footnote;
mod inline;
mod inline_store;
pub use inline_store::{InlineNodes, InlineText, LinkId};
mod link;
mod reference;
mod source;
pub use block::{
    alert_label, can_continue_link_definition, front_matter_opener, html_interrupts_paragraph,
    interrupts_paragraph, is_front_matter_closing_line, is_standalone_html_tag,
    is_table_delimiter_row, liquid_block_delimiter, starts_display_math,
    starts_footnote_definition,
};
pub use inline::{delimiter_flanking, emphasis_runs_match};
pub use link::{link_suffix_fields, link_title_end};
pub use reference::character_reference;
mod syntax;
pub use syntax::{SyntaxCursor, SyntaxKind, SyntaxPart, SyntaxRole, SyntaxView};

use std::{
    collections::{HashMap, HashSet},
    range::Range,
    sync::Arc,
};

pub use source::{SourceLine, SourceLines, Span, span_text};

/// Parse a complete document. Malformed and unsupported constructs retain their source text.
///
/// # Panics
///
/// Panics if the input exceeds [`u32::MAX`] bytes.
pub fn parse(source: &str) -> Document<'_> {
    parse_with_options(source, ParseOptions::default())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dialect {
    #[default]
    Markdown,
    /// Includes alerts, description lists, footnote references, inline math and single-tilde strike.
    Extended,
}

#[derive(Clone, Copy, Debug)]
pub struct ParseOptions {
    pub dialect: Dialect,
    /// Maximum nested block or inline levels, up to the library's stack-safe ceiling.
    pub max_nesting: usize,
    /// Limit lookahead per inline paragraph independently of its input-dependent default.
    pub max_inline_steps: Option<usize>,
    /// Return one recoverable source region for documents exceeding this size in bytes.
    pub max_input_bytes: Option<usize>,
}
impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            dialect: Dialect::Markdown,
            max_nesting: MAX_DEPTH,
            max_inline_steps: None,
            max_input_bytes: None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryReason {
    Nesting,
    InlineWork,
    InputSize,
}

#[derive(Default)]
struct DefinitionIndex {
    links: HashMap<String, usize>,
    footnotes: HashSet<String>,
}

/// Parse a complete document with the given dialect and recovery limits.
///
/// # Panics
///
/// Panics if the input exceeds [`u32::MAX`] bytes. [`ParseOptions::max_input_bytes`]
/// controls recovery within that addressable range.
pub fn parse_with_options(source: &str, mut options: ParseOptions) -> Document<'_> {
    source::full_span(source);
    options.max_nesting = options.max_nesting.min(MAX_DEPTH);
    let lines = source::lines(source);
    let mut inline_store = inline_store::InlineStore::default();
    let (mut blocks, definitions, definition_index, needs_lookup) = {
        let mut parser = block::Parser::new(source, options, &mut inline_store);
        let blocks = if options
            .max_input_bytes
            .is_some_and(|limit| source.len() > limit)
        {
            vec![Block {
                lines: lines.clone(),
                kind: BlockKind::Recovery(RecoveryReason::InputSize),
            }]
        } else {
            parser.blocks(lines.clone())
        };
        (
            blocks,
            parser.definitions,
            parser.definition_index,
            parser.needs_reference_lookup.get(),
        )
    };
    if needs_lookup {
        // Forward definitions can change link, emphasis and footnote precedence.
        drop(blocks);
        inline_store = inline_store::InlineStore::default();
        blocks = block::Parser::new(source, options, &mut inline_store)
            .with_definition_index(&definition_index)
            .blocks(lines.clone());
    }
    Document {
        source,
        dialect: options.dialect,
        lines,
        blocks,
        definitions,
        first_definitions: definition_index.links,
        inline_store,
    }
}

#[derive(Debug)]
pub struct Document<'a> {
    pub source: &'a str,
    pub lines: SourceLines,
    pub blocks: Vec<Block>,
    inline_store: inline_store::InlineStore,
    /// Every occurrence in document order, including duplicate definitions.
    pub definitions: Vec<DefinitionEntry>,
    first_definitions: HashMap<String, usize>,
    dialect: Dialect,
}

impl<'a> Document<'a> {
    pub fn source(&self) -> &'a str {
        self.source
    }
    /// The dialect used to parse this document.
    pub fn dialect(&self) -> Dialect {
        self.dialect
    }
    /// Read the original UTF-8 bytes covered by a span or a range literal.
    pub fn text(&self, span: impl Into<Span>) -> &'a str {
        span_text(self.source, span)
    }
    /// Resolve a reference using its label or its normalized identifier. The first definition wins.
    pub fn definition(&self, label: &str) -> Option<&DefinitionEntry> {
        self.first_definitions
            .get(&link::identifier(label))
            .map(|&index| &self.definitions[index])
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
        let meta = block::trim(source, opening_end..self.lines[0].content.end);
        (!meta.is_empty()).then_some(meta)
    }
    /// Physical byte extent of the block, including its internal line endings.
    #[inline]
    pub fn span(&self) -> Span {
        if let BlockKind::Recovery(RecoveryReason::InputSize) = self.kind {
            return Span::from(0..self.lines.last().map_or(0, |l| l.ending().end));
        }
        block::extent(&self.lines)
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

#[derive(Debug)]
pub enum BlockKind {
    Paragraph(InlineNodes),
    Heading(Heading),
    ThematicBreak,
    BlockQuote(Vec<Block>),
    List(List),
    Fence(Box<Fence>),
    IndentedCode(Box<Code>),
    Definition(Arc<Definition>),
    Table(Table),
    FrontMatter(FrontMatter),
    Html,
    Ignore(Ignore),
    Blank,
    Raw,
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
    /// Display math. Use [`Block::math_meta`] for metadata and [`SyntaxRole::Marker`]
    /// in [`SyntaxCursor::read`] for the original delimiter spans.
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
#[derive(Debug, Clone, Copy)]
pub struct Task {
    pub marker: Span,
    pub checked: bool,
}

#[derive(Debug)]
pub struct Fence {
    /// Opening and closing marker runs, excluding indentation and trailing whitespace.
    pub opening: Span,
    pub closing: Option<Span>,
    pub info: Option<Span>,
    pub lang: Option<Span>,
    pub meta: Option<Span>,
    pub code: Code,
}

#[derive(Debug)]
pub struct Code {
    /// Logical lines joined by LF, excluding the last physical line terminator.
    pub value: String,
    pub lines: SourceLines,
    line_starts: smallvec::SmallVec<[usize; 4]>,
    empty_origin: u32,
}

impl Code {
    fn from_lines(source: &str, lines: SourceLines, empty_origin: u32) -> Self {
        if let Some(span) = source::contiguous_content(source, &lines) {
            let line_starts = lines
                .iter()
                .map(|line| (line.content.start - span.start) as usize)
                .collect();
            return Self {
                value: span_text(source, span).to_owned(),
                lines,
                line_starts,
                empty_origin,
            };
        }
        let mut value = String::new();
        let mut line_starts = smallvec::SmallVec::with_capacity(lines.len());
        for (index, line) in lines.iter().enumerate() {
            if index != 0 {
                value.push('\n');
            }
            line_starts.push(value.len());
            line.append(source, &mut value);
        }
        Self {
            value,
            lines,
            line_starts,
            empty_origin,
        }
    }
    /// Original contiguous code, including its physical final terminator, suitable for borrowing.
    /// Container-prefix gaps and partially consumed tabs require mapping instead.
    pub fn contiguous_range(&self) -> Option<Span> {
        let start = self.lines.first()?.content.start;
        let mut end = start;
        for line in &self.lines {
            if line.virtual_spaces != 0 || line.content.start != end {
                return None;
            }
            end = line.ending().end;
        }
        (start < end).then_some(Span { start, end })
    }
    /// Translate a cooked UTF-8 byte offset to the original file. Residual spaces map to their tab.
    pub fn source_offset(&self, offset: usize) -> Option<u32> {
        if !self.value.is_char_boundary(offset) || offset > self.value.len() {
            return None;
        }
        if self.lines.is_empty() {
            return Some(self.empty_origin);
        }
        let index = self.line_starts.partition_point(|&n| n <= offset) - 1;
        let within = offset - self.line_starts[index];
        let line = self.lines[index];
        let spaces = usize::from(line.virtual_spaces);
        Some(if within < spaces {
            line.content.start - 1
        } else {
            line.content.start + (within - spaces) as u32
        })
    }

    /// Map a byte range in [`Self::value`] to spans in the original source.
    /// Offsets in the normalized buffer can grow when tabs expand to spaces.
    /// A logical LF selects the complete original line ending. Any residual spaces select their tab.
    pub fn source_fragments(&self, range: impl Into<Range<usize>>) -> Option<Vec<Span>> {
        let range = range.into();
        if range.start > range.end
            || !self.value.is_char_boundary(range.end)
            || range.end > self.value.len()
        {
            return None;
        }
        let start = self.source_offset(range.start)?;
        if range.is_empty() {
            return Some(vec![Span::from(start..start)]);
        }
        let first = self.line_starts.partition_point(|&n| n <= range.start) - 1;
        let mut spans = Vec::new();
        for i in first..self.lines.len() {
            let base = self.line_starts[i];
            if base >= range.end {
                break;
            }
            let line = self.lines[i];
            let virtual_end = base + usize::from(line.virtual_spaces);
            let content_end = virtual_end + line.content_len();
            let from = if line.virtual_spaces != 0 && range.start < virtual_end {
                line.content.start - 1
            } else {
                line.content.start + range.start.saturating_sub(virtual_end) as u32
            };
            let to = if range.end > content_end {
                line.ending().end
            } else {
                line.content.start + range.end.saturating_sub(virtual_end) as u32
            };
            if from < to {
                spans.push(Span::from(from..to));
            }
        }
        Some(spans)
    }
}

#[derive(Debug, Clone)]
pub struct Definition {
    pub brackets: [Span; 2],
    pub separator: Span,
    pub label: Span,
    pub identifier: String,
    pub destination: Span,
    pub title: Option<Span>,
}
#[derive(Debug)]
pub struct DefinitionEntry {
    pub span: Span,
    pub definition: Arc<Definition>,
}

/// A table's [rows](Self::rows) include the header. The delimiter is the second
/// source line of the enclosing block and has [`SyntaxRole::Separator`].
#[derive(Debug)]
pub struct Table {
    cells: Box<[TableCell]>,
    row_ends: Box<[u32]>,
}

impl Table {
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alignment {
    None,
    Left,
    Right,
    Center,
}

#[derive(Debug)]
pub struct FrontMatter {
    pub opening: Span,
    pub closing: Span,
    pub body: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ignore {
    Next,
    Start,
    End,
}

#[derive(Debug, Clone, Copy)]
pub struct Inline {
    pub span: Span,
    pub kind: InlineKind,
}
#[derive(Debug, Clone, Copy)]
pub enum InlineKind {
    Text,
    Escape,
    CodeSpan {
        /// Byte length of each bounding backtick run.
        width: u32,
        value: InlineText,
    },
    Emphasis(InlineNodes),
    Strong(InlineNodes),
    Delete(InlineNodes),
    Link(LinkId),
    Image(LinkId),
    Autolink,
    Html,
    SoftBreak,
    HardBreak,
    Raw,
    Extension(InlineExtension),
    Recovery(RecoveryReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineExtension {
    Entity,
    /// A double-bracket link on a single source line.
    WikiLink,
    /// An inline template tag or output expression.
    Liquid,
    Footnote {
        label: Span,
    },
    Math {
        display: bool,
    },
}

#[derive(Debug)]
pub struct Link {
    pub brackets: [Span; 2],
    pub target_delimiters: Option<[Span; 2]>,
    pub label: Span,
    pub children: InlineNodes,
    pub target: LinkTarget,
}
#[derive(Debug)]
pub enum LinkTarget {
    /// Raw destination and title include their angle or quote delimiters when present.
    Inline {
        destination: Span,
        title: Option<Span>,
    },
    Reference {
        label: Option<Span>,
        identifier: InlineText,
        kind: ReferenceKind,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceKind {
    Full,
    Collapsed,
    Shortcut,
}

const MAX_DEPTH: usize = 48;

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_extended(source: &str) -> Document<'_> {
        parse_with_options(
            source,
            ParseOptions {
                dialect: Dialect::Extended,
                ..Default::default()
            },
        )
    }

    fn fence(block: &Block) -> &Fence {
        let BlockKind::Fence(value) = &block.kind else {
            panic!("expected fence")
        };
        value
    }

    fn paragraph<'a>(doc: &'a Document<'_>, block: &Block) -> &'a [Inline] {
        let BlockKind::Paragraph(nodes) = &block.kind else {
            panic!("expected paragraph")
        };
        doc.inlines(*nodes)
    }

    impl SyntaxCursor<'_> {
        fn children(self) -> Vec<Self> {
            let mut children = Vec::new();
            self.for_each_child(|node| children.push(node));
            children
        }

        fn descendants(self) -> impl Iterator<Item = Self> {
            let mut nodes = Vec::new();
            self.walk(&mut |node| nodes.push(node));
            nodes.into_iter()
        }
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn node_layout() {
        assert_eq!(size_of::<Block>(), 64);
        assert_eq!(size_of::<Inline>(), 24);
    }

    #[test]
    fn source_lines() {
        let mut document = parse("one\ntwo\n\nthree");
        document.blocks[0].lines[1].lazy = true;
        assert!(!document.lines[1].lazy);
        assert_eq!(document.blocks[0].lines.len(), 2);

        let doc = parse("\u{feff}λ\r\n> one\r> two\n");
        assert_eq!(doc.text(doc.lines[0].raw), "\u{feff}λ");
        assert_eq!(doc.text(doc.blocks[0].span()), "λ");
        assert_eq!(doc.text(3..5), "λ");
        assert_eq!(doc.text(doc.lines[0].ending()), "\r\n");
        assert_eq!(doc.text(doc.lines[1].ending()), "\r");
        let fragment = doc.blocks[0].fragments(6..7).next().unwrap();
        assert_eq!(doc.text(fragment.ending()), "\n");

        let BlockKind::BlockQuote(children) = &doc.blocks[1].kind else {
            panic!()
        };
        assert_eq!(
            children[0].logical_text(doc.source, children[0].span()),
            "one\ntwo"
        );

        let source = format!("> [start\r\n{}> end](/guide)", "> *α*\r\n".repeat(300));
        let doc = parse(&source);
        let tree = doc.syntax();
        let link = tree
            .descendants()
            .find(|node| matches!(node.kind, SyntaxKind::Link { .. }))
            .unwrap();
        let emphasis: Vec<_> = link
            .descendants()
            .filter(|node| node.kind == SyntaxKind::Emphasis)
            .map(|node| node.span)
            .collect();
        let expected: Vec<_> = source
            .match_indices("*α*")
            .map(|(start, text)| Span::from(start as u32..(start + text.len()) as u32))
            .collect();
        assert_eq!(emphasis, expected);
    }

    #[test]
    fn containers_and_fences() {
        fn offset(source: &str, needle: char) -> Option<u32> {
            source.find(needle).map(|n| n as u32)
        }

        let doc = parse("> - [x] task\r\n>   ~~~ts linenums\r\n>   const π = 1;\r\n>   ~~~~\n");
        let BlockKind::BlockQuote(quote) = &doc.blocks[0].kind else {
            panic!()
        };
        let BlockKind::List(list) = &quote[0].kind else {
            panic!()
        };
        let item = &list.items[0];
        assert!(item.task.unwrap().checked);
        assert_eq!(doc.text(item.marker), "-");
        let fenced = fence(&item.blocks[1]);
        assert_eq!(doc.text(fenced.lang.unwrap()), "ts");
        assert_eq!(doc.text(fenced.meta.unwrap()), "linenums");
        assert_eq!(doc.text(fenced.closing.unwrap()), "~~~~");
        assert_eq!(fenced.code.value, "const π = 1;");
        assert_eq!(fenced.code.source_offset(6), offset(doc.source, 'π'));
        assert_eq!(fenced.code.source_offset(7), None);

        let doc = parse("> \t~~~\r\n>\t\tλ\r\n");
        let BlockKind::BlockQuote(quote) = &doc.blocks[0].kind else {
            panic!()
        };
        let fenced = fence(&quote[0]);
        assert_eq!(fenced.closing, None);
        assert_eq!(fenced.code.value, "\tλ");

        let doc = parse("  ~~~\r\n\tλ\n  ~~~");
        let fenced = fence(&doc.blocks[0]);
        assert_eq!(fenced.code.value, "  λ");
        assert_eq!(fenced.code.source_offset(0), offset(doc.source, '\t'));
        assert_eq!(fenced.code.source_offset(2), offset(doc.source, 'λ'));

        let doc = parse("- ~~~\r\n  body\r\n\r\n\r\n- next");
        let BlockKind::List(list) = &doc.blocks[0].kind else {
            panic!("expected a list");
        };
        let code = &fence(&list.items[0].blocks[0]).code;
        assert_eq!(code.value, "body\n\n");
        assert_eq!(
            code.source_offset(code.value.len()),
            Some(list.items[0].span.end)
        );

        let doc = parse_extended("[^n]: - ~~~\n      body\n\n");
        let tree = doc.syntax();
        let code = tree
            .descendants()
            .find(|node| node.kind == SyntaxKind::Code { fenced: true })
            .unwrap();
        assert_eq!(code.lines().len(), 2);
    }

    #[test]
    fn list_markers() {
        fn start(source: &str) -> Option<u32> {
            let doc = parse(source);
            let BlockKind::List(list) = &doc.blocks[0].kind else {
                panic!()
            };
            list.start()
        }

        assert_eq!(start("- item"), None);
        assert_eq!(start("0. item"), Some(0));
        assert_eq!(start("999999999) item"), Some(999_999_999));
    }

    #[test]
    fn task_lists() {
        fn items<'a>(doc: &'a Document<'_>) -> &'a [ListItem] {
            let BlockKind::List(list) = &doc.blocks[0].kind else {
                panic!()
            };
            &list.items
        }

        let doc = parse("-\n  [ ] Install.\n-\n  [x] Configure.");
        let [unchecked, checked] = items(&doc) else {
            panic!()
        };
        let task = unchecked.task.unwrap();
        assert!(!task.checked);
        assert_eq!(doc.text(task.marker), "[ ]");
        let task = checked.task.unwrap();
        assert!(task.checked);
        assert_eq!(doc.text(task.marker), "[x]");
        assert!(matches!(checked.blocks[0].kind, BlockKind::Blank));
        assert_eq!(doc.text(checked.blocks[1].span()), "Configure.");

        let doc = parse("- Read the guide.\n\n  [x] Configure.");
        assert!(items(&doc)[0].task.is_none());

        let doc = parse("-");
        assert!(items(&doc)[0].task.is_none());
    }

    #[test]
    fn container_lines() {
        fn body(source: &str, kind: SyntaxKind) -> Vec<(&str, bool, u8)> {
            let document = parse_extended(source);
            let syntax = document.syntax();
            let node = syntax.descendants().find(|node| node.kind == kind).unwrap();
            node.container_lines()
                .unwrap()
                .map(|line| (line.content_text(source), line.lazy, line.virtual_spaces))
                .collect()
        }

        let lines = body("> - a\n> b\n>\n> c", SyntaxKind::Quote);
        assert_eq!(
            lines,
            [
                ("- a", false, 0),
                ("b", false, 0),
                ("", false, 0),
                ("c", false, 0)
            ]
        );

        let lines = body("> - a\n> b", SyntaxKind::ListItem);
        assert_eq!(lines, [("a", false, 0), ("b", true, 0)]);

        let lines = body("> a\r\nb", SyntaxKind::Quote);
        assert_eq!(lines, [("a", false, 0), ("b", true, 0)]);

        let doc = parse("> a\n   > b\n    > c");
        let quote = doc.syntax().children()[0];
        let mut parts = Vec::new();
        quote.read(&mut parts);
        let markers: Vec<_> = parts.iter().map(|part| part.span).collect();
        assert_eq!(markers, [Span::from(0..1), Span::from(7..8)]);

        let lines = body("- [x]\n  task\n  ~~~\n\tbody\n  ~~~", SyntaxKind::ListItem);
        assert_eq!(
            lines,
            [
                ("[x]", false, 0),
                ("task", false, 0),
                ("~~~", false, 0),
                ("body", false, 2),
                ("~~~", false, 0)
            ]
        );

        let lines = body("> [!NOTE]\n> text", SyntaxKind::Alert);
        assert_eq!(lines, [("[!NOTE]", false, 0), ("text", false, 0)]);
    }

    #[test]
    fn references() {
        fn emphasis(source: &str) -> &str {
            let doc = parse(source);
            assert!(
                !doc.syntax()
                    .descendants()
                    .any(|node| matches!(node.kind, SyntaxKind::Link { .. }))
            );
            let node = paragraph(&doc, &doc.blocks[0])
                .iter()
                .find(|node| matches!(node.kind, InlineKind::Emphasis(_) | InlineKind::Strong(_)))
                .unwrap();
            span_text(source, node.span)
        }

        assert_eq!(emphasis("*x [a *b] c*"), "*b] c*");

        assert_eq!(emphasis("![a **b][] c**"), "**b][] c**");

        assert_eq!(emphasis("[a _b][ref] c_"), "_b][ref] c_");

        let doc = parse("[a *b] c **d**");
        assert!(matches!(
            paragraph(&doc, &doc.blocks[0])[0].kind,
            InlineKind::Link(_)
        ));

        let doc = parse("[a *b] c*\n\n[a *b]: /u");
        assert!(matches!(
            paragraph(&doc, &doc.blocks[0])[0].kind,
            InlineKind::Link(_)
        ));

        let doc = parse(
            "[A b]: <somewhere> 'title'\n[a B]: other\n\n[hello][a b] and ![](link) and [missing]",
        );
        assert_eq!(doc.definitions.len(), 2);
        let first = &doc.definition("  a   B ").unwrap().definition;
        assert_eq!(doc.text(first.destination), "<somewhere>");
        assert_eq!(doc.text(first.title.unwrap()), "'title'");
        let nodes = paragraph(&doc, doc.blocks.last().unwrap());
        let InlineKind::Link(reference) = &nodes[0].kind else {
            panic!()
        };
        let LinkTarget::Reference {
            label: Some(label),
            kind,
            ..
        } = &doc.link(*reference).target
        else {
            panic!()
        };
        assert_eq!(*kind, ReferenceKind::Full);
        assert_eq!(doc.text(*label), "a b");
        let InlineKind::Image(image) = &nodes[2].kind else {
            panic!()
        };
        assert_eq!(doc.text(doc.link(*image).label), "");
        assert!(matches!(nodes[4].kind, InlineKind::Link(_)));
        assert!(doc.definition("missing").is_none());

        let doc = parse("[ẞ]\n\n[SS]: /first\n[ß]: /second");
        let first = doc.definition("ẞ").unwrap();
        assert_eq!(doc.text(first.definition.destination), "/first");

        let doc = parse("[I]: /url");
        assert!(doc.definition("ı").is_none());

        // Beria Erfe case pairs require Unicode 17 or later.
        let doc = parse("[\u{16ea0}]: /url");
        assert!(doc.definition("\u{16ebb}").is_some());

        let doc = parse("*text [label* tail]");
        let nodes = paragraph(&doc, &doc.blocks[0]);
        assert!(matches!(nodes[0].kind, InlineKind::Emphasis(_)));
        assert_eq!(doc.text(nodes[0].span), "*text [label*");
        assert_eq!(doc.text(nodes[1].span), " tail]");

        let doc = parse("*text [label* tail]\n\n[label* tail]: /url");
        let nodes = paragraph(&doc, &doc.blocks[0]);
        assert!(matches!(nodes[0].kind, InlineKind::Text));
        assert!(matches!(nodes[1].kind, InlineKind::Link(_)));
        assert_eq!(doc.text(nodes[1].span), "[label* tail]");

        let doc = parse("*outer [*label*] text*");
        let InlineKind::Emphasis(children) = &paragraph(&doc, &doc.blocks[0])[0].kind else {
            panic!()
        };
        assert!(matches!(
            doc.inlines(*children)[1].kind,
            InlineKind::Link(_)
        ));
    }

    #[test]
    fn reference_precedence() {
        fn links(source: &str, options: ParseOptions) -> Vec<(&str, Option<&str>)> {
            let doc = parse_with_options(source, options);
            paragraph(&doc, &doc.blocks[0])
                .iter()
                .filter_map(|node| {
                    let (InlineKind::Link(id) | InlineKind::Image(id)) = node.kind else {
                        return None;
                    };
                    let destination = match doc.link(id).target {
                        LinkTarget::Inline { destination, .. } => Some(destination),
                        LinkTarget::Reference { identifier, .. } => doc
                            .reference_definition(identifier)
                            .map(|entry| entry.definition.destination),
                    };
                    Some((
                        span_text(source, node.span),
                        destination.map(|span| span_text(source, span)),
                    ))
                })
                .collect()
        }

        for dialect in [Dialect::Markdown, Dialect::Extended] {
            let options = ParseOptions {
                dialect,
                ..Default::default()
            };
            let parsed = links("See [1][Test Text](/guide).", options);
            assert_eq!(parsed, [("[Test Text](/guide)", Some("/guide"))]);

            let parsed = links(
                "See [intro][guide][handbook].\n\n[intro]: /intro\n[handbook]: /docs",
                options,
            );
            assert_eq!(parsed, [("[guide][handbook]", Some("/docs"))]);

            let parsed = links("See ![overview][API](/guide).", options);
            assert_eq!(parsed, [("[API](/guide)", Some("/guide"))]);

            let parsed = links(
                "See [intro][guide][handbook].\n\n[guide]: /guide\n[handbook]: /docs",
                options,
            );
            assert_eq!(
                parsed,
                [
                    ("[intro][guide]", Some("/guide")),
                    ("[handbook]", Some("/docs"))
                ]
            );

            let parsed = links("See [overview][guide](draft link).", options);
            assert_eq!(parsed, [("[overview][guide]", None)]);

            let parsed = links("See [r].\n\n[r]: /u\n:---:\n\n[r]: /later", options);
            assert_eq!(parsed, [("[r]", Some("/later"))]);
        }
    }

    #[test]
    fn reference_labels() {
        let doc = parse("[guide\u{a0}!]: /french\n[guide !]: /plain");
        assert_eq!(
            doc.text(
                doc.definition("Guide\u{a0}!")
                    .unwrap()
                    .definition
                    .destination
            ),
            "/french"
        );
        assert_eq!(
            doc.text(doc.definition("Guide !").unwrap().definition.destination),
            "/plain"
        );

        let label = "🌱".repeat(999);
        let source = format!("[{label}]: /url\n\n[{label}]");
        let doc = parse(&source);
        assert!(doc.definition(&label).is_some());

        let label = "🌱".repeat(1000);
        let source = format!("[{label}]: /url");
        assert!(parse(&source).definitions.is_empty());

        let padding = " ".repeat(998);
        let source = format!("[a{padding}b][]\n\n[a b]: /url");
        let doc = parse(&source);
        assert!(
            !doc.syntax()
                .descendants()
                .any(|node| matches!(node.kind, SyntaxKind::Link { .. }))
        );

        let source = format!("[read][a{padding}b]\n\n[read]: /fallback\n[a b]: /url");
        let doc = parse(&source);
        let first = paragraph(&doc, &doc.blocks[0])[0];
        assert!(matches!(first.kind, InlineKind::Link(_)));
        assert_eq!(doc.text(first.span), "[read]");

        let source = format!("[{label}][guide]\n\n[guide]: /url");
        let doc = parse(&source);
        assert!(matches!(
            paragraph(&doc, &doc.blocks[0])[0].kind,
            InlineKind::Link(_)
        ));
    }

    #[test]
    fn inline_values() {
        let doc = parse("` first ` [x][ẞ] `second\nline`");
        let nodes = paragraph(&doc, &doc.blocks[0]);
        let InlineKind::CodeSpan { value: first, .. } = nodes[0].kind else {
            panic!()
        };
        let InlineKind::Link(link) = nodes[2].kind else {
            panic!()
        };
        let LinkTarget::Reference { identifier, .. } = doc.link(link).target else {
            panic!()
        };
        let InlineKind::CodeSpan { value: second, .. } = nodes[4].kind else {
            panic!()
        };
        assert_eq!(doc.inline_text(first), "first");
        assert_eq!(doc.inline_text(identifier), "ss");
        assert_eq!(doc.inline_text(second), "second line");

        let doc = parse("| Type |\n| --- |\n| `string \\| number` |");
        let BlockKind::Table(table) = &doc.blocks[0].kind else {
            panic!()
        };
        let Some([cell]) = table.body().next() else {
            panic!()
        };
        let node = doc.inlines(cell.children)[0];
        let InlineKind::CodeSpan { width: 1, value } = node.kind else {
            panic!()
        };
        assert_eq!(doc.text(node.span), r"`string \| number`");
        assert_eq!(doc.inline_text(value), "string | number");

        let doc = parse(r"`string \| number`");
        let InlineKind::CodeSpan { value, .. } = paragraph(&doc, &doc.blocks[0])[0].kind else {
            panic!()
        };
        assert_eq!(doc.inline_text(value), r"string \| number");
    }

    #[test]
    fn code_spans() {
        fn after_escape<'a>(doc: &'a Document<'_>, nodes: &[Inline]) -> (u32, &'a str) {
            let [escape, span, ..] = nodes else { panic!() };
            assert!(matches!(escape.kind, InlineKind::Escape));
            let InlineKind::CodeSpan { width, value } = span.kind else {
                panic!()
            };
            (width, doc.inline_text(value))
        }

        let doc = parse(r"Run \``*--help*` to inspect the options.");
        assert_eq!(
            after_escape(&doc, &paragraph(&doc, &doc.blocks[0])[1..]),
            (1, "*--help*")
        );

        let doc = parse(r#"Show \``printf "``%s``"`."#);
        assert_eq!(
            after_escape(&doc, &paragraph(&doc, &doc.blocks[0])[1..]),
            (1, r#"printf "``%s``""#)
        );

        let doc = parse(r"Use the [\``]`](/tokens) character.");
        let InlineKind::Link(link) = paragraph(&doc, &doc.blocks[0])[1].kind else {
            panic!()
        };
        assert_eq!(
            after_escape(&doc, doc.inlines(doc.link(link).children)),
            (1, "]")
        );

        let doc = parse(r"Read ``\`` middle`` after the command.");
        let InlineKind::CodeSpan { width: 2, value } = paragraph(&doc, &doc.blocks[0])[1].kind
        else {
            panic!()
        };
        assert_eq!(doc.inline_text(value), "\\");
    }

    #[test]
    fn link_targets() {
        fn assert_shortcut(source: &str, options: ParseOptions, expected: &str, tail: &str) {
            let doc = parse_with_options(source, options);
            let [first, rest] = paragraph(&doc, &doc.blocks[0]) else {
                panic!()
            };
            let (InlineKind::Link(link) | InlineKind::Image(link)) = &first.kind else {
                panic!()
            };
            let LinkTarget::Reference {
                kind: ReferenceKind::Shortcut,
                identifier,
                ..
            } = doc.link(*link).target
            else {
                panic!()
            };
            assert!(doc.reference_definition(identifier).is_some());
            assert_eq!(
                matches!(first.kind, InlineKind::Image(_)),
                expected.starts_with('!')
            );
            assert_eq!(doc.text(first.span), expected);
            assert!(matches!(rest.kind, InlineKind::Text));
            assert_eq!(doc.text(rest.span), tail);
        }

        for dialect in [Dialect::Markdown, Dialect::Extended] {
            let options = ParseOptions {
                dialect,
                ..Default::default()
            };
            assert_shortcut(
                "[foo](not a link)\n\n[foo]: /url",
                options,
                "[foo]",
                "(not a link)",
            );

            assert_shortcut("![alt][broken\n\n[alt]: /img", options, "![alt]", "[broken");

            let doc = parse_with_options("[ ](x y)", options);
            assert!(matches!(
                paragraph(&doc, &doc.blocks[0]),
                [Inline {
                    kind: InlineKind::Text,
                    ..
                }]
            ));

            let doc = parse_with_options("[[WIP] Title](/dest)", options);
            let [
                Inline {
                    kind: InlineKind::Link(link),
                    ..
                },
            ] = paragraph(&doc, &doc.blocks[0])
            else {
                panic!()
            };
            let link = doc.link(*link);
            let LinkTarget::Inline { destination, .. } = link.target else {
                panic!()
            };
            assert_eq!(doc.text(link.label), "[WIP] Title");
            assert_eq!(doc.text(destination), "/dest");

            let doc = parse_with_options("[[Page]]", options);
            assert!(matches!(
                paragraph(&doc, &doc.blocks[0])[0].kind,
                InlineKind::Extension(InlineExtension::WikiLink)
            ));
        }
    }

    #[test]
    fn link_fields() {
        fn inline_target(source: &str) -> Option<(&str, Option<&str>)> {
            let doc = parse(source);
            paragraph(&doc, &doc.blocks[0]).iter().find_map(|node| {
                let InlineKind::Link(id) = node.kind else {
                    return None;
                };
                let LinkTarget::Inline { destination, title } = doc.link(id).target else {
                    return None;
                };
                Some((doc.text(destination), title.map(|span| doc.text(span))))
            })
        }

        assert_eq!(inline_target(r"[guide](Getting\ Started.md)"), None);

        assert_eq!(
            inline_target(r#"[guide](docs\ "Install")"#),
            Some((r"docs\", Some(r#""Install""#)))
        );

        assert_eq!(inline_target("[guide](docs (Install (Windows)))"), None);

        assert_eq!(
            inline_target(r"[guide](docs (Install \(Windows\)))"),
            Some(("docs", Some(r"(Install \(Windows\))")))
        );

        let doc = parse("[guide]: <Getting Started.md> \"Install on\nWindows\"");
        let definition = &doc.definition("guide").unwrap().definition;
        assert_eq!(
            doc.text(definition.title.unwrap()),
            "\"Install on\nWindows\""
        );

        let doc = parse("[guide]: docs (Install (Windows)");
        assert!(doc.definitions.is_empty());

        let doc = parse("[guide]: docs\n(Install (Windows)");
        assert!(doc.definition("guide").unwrap().definition.title.is_none());
        assert!(matches!(doc.blocks[1].kind, BlockKind::Paragraph(_)));
    }

    #[test]
    fn nested_links() {
        fn links(source: &str) -> Vec<&str> {
            let document = parse(source);
            let syntax = document.syntax();
            syntax
                .descendants()
                .filter(|node| matches!(node.kind, SyntaxKind::Link { .. }))
                .map(|node| span_text(source, node.span))
                .collect()
        }

        let spans = links("[outer *[inner](/i)*](/o)");
        assert_eq!(spans, ["[inner](/i)"]);

        let spans = links("[outer [inner][r]](/o)\n\n[r]: /i");
        assert_eq!(spans, ["[inner][r]"]);

        let spans = links("[outer ![alt](/img)](/o)");
        assert_eq!(spans, ["[outer ![alt](/img)](/o)", "![alt](/img)"]);

        let spans = links("![alt [inner](/i)](/img)");
        assert_eq!(spans, ["![alt [inner](/i)](/img)", "[inner](/i)"]);

        let spans = links("[outer [missing]](/o)");
        assert_eq!(spans.first(), Some(&"[outer [missing]](/o)"));

        let doc = parse("[a <i title=\"]\"> b](/target)");
        let InlineKind::Link(link) = &paragraph(&doc, &doc.blocks[0])[0].kind else {
            panic!()
        };
        let link = doc.link(*link);
        assert_eq!(doc.text(link.label), "a <i title=\"]\"> b");
        assert!(matches!(
            doc.inlines(link.children)[1].kind,
            InlineKind::Html
        ));

        let doc = parse("[x <https://example.org/?q=](x)>");
        let nodes = paragraph(&doc, &doc.blocks[0]);
        assert!(matches!(nodes[0].kind, InlineKind::Text));
        assert!(matches!(nodes[1].kind, InlineKind::Autolink));
        assert_eq!(doc.text(nodes[1].span), "<https://example.org/?q=](x)>");
    }

    #[test]
    fn autolinks() {
        fn links(source: &str, options: ParseOptions) -> Vec<&str> {
            let doc = parse_with_options(source, options);
            doc.syntax()
                .descendants()
                .filter(|node| node.kind == SyntaxKind::Autolink)
                .map(|node| span_text(source, node.span))
                .collect()
        }

        for dialect in [Dialect::Markdown, Dialect::Extended] {
            let options = ParseOptions {
                dialect,
                ..Default::default()
            };
            assert_eq!(links("http://localhost", options), ["http://localhost"]);

            assert_eq!(links("git+https://ci/repo", options), ["https://ci/repo"]);

            assert!(links("abchttp://ci", options).is_empty());

            assert_eq!(
                links("Server\nhttps://ci:8443/job", options),
                ["https://ci:8443/job"]
            );

            assert!(links("http:///path", options).is_empty());

            assert!(links("http://*host*", options).is_empty());

            assert_eq!(
                links("'https://build/docs(v1)'", options),
                ["https://build/docs(v1)"]
            );

            assert_eq!(links("__https://内网__", options), ["https://内网"]);

            assert_eq!(links("_https://a.b/c_", options), ["https://a.b/c"]);

            assert_eq!(links("_www.a.b_", options), ["www.a.b"]);

            assert!(links("__https://a.b__", options).is_empty());

            assert!(links("See www.build_preview.local.", options).is_empty());

            let url = "https://build_preview.apps.example.test";
            assert_eq!(
                links("https://build_preview.apps.example.test.", options),
                [url]
            );

            assert!(links("x/www.a.b", options).is_empty());

            assert_eq!(links("(www.a.b)", options), ["www.a.b"]);

            assert!(links("The hostname begins with www.", options).is_empty());

            assert_eq!(links("www./docs", options), ["www./docs"]);

            assert_eq!(
                links("See https://example.org/docs&nbsp;", options),
                ["https://example.org/docs"]
            );

            assert_eq!(
                links("See https://example.org/docs&madeup;", options),
                ["https://example.org/docs"]
            );

            assert_eq!(
                links("See https://example.org/docs?q=ru&hl=en", options),
                ["https://example.org/docs?q=ru&hl=en"]
            );

            assert_eq!(
                links("<https://example.org/docs&nbsp;>", options),
                ["<https://example.org/docs&nbsp;>"]
            );

            assert!(links("Clone ssh://git@github.com/org/repo.git", options).is_empty());

            assert!(links("See /home/user@example.com/file", options).is_empty());
            assert_eq!(
                links("scyther@pokemon.com/beedrill@pokemon.com", options),
                ["scyther@pokemon.com", "beedrill@pokemon.com"]
            );

            assert_eq!(
                links("Mail user@example.com", options),
                ["user@example.com"]
            );

            assert!(links("[https://a.b/c](guide)", options).is_empty());

            assert!(links("[see https://a.b/c]", options).is_empty());

            assert!(links("[see www.a.b]", options).is_empty());

            assert_eq!(links("[see user@a.b]", options), ["user@a.b"]);

            assert_eq!(links("[see user@a.b][missing]", options), ["user@a.b"]);

            assert!(links("[see user@a.b][ref]\n\n[ref]: /guide", options).is_empty());

            assert!(links("[see [user@a.b]](guide)", options).is_empty());

            assert_eq!(links("![user@a.b](icon)", options), ["user@a.b"]);

            assert!(links("![see www.a.b](icon)", options).is_empty());

            assert!(links("[![www.a.b](icon)](guide)", options).is_empty());

            assert_eq!(
                links("(see https://a.b/(doc).)", options),
                ["https://a.b/(doc)"]
            );

            assert!(links("install typescript@4.9.5", options).is_empty());

            assert_eq!(links("mail user@a.1b.", options), ["user@a.1b"]);

            assert_eq!(
                links("Contact -alerts@example.org.", options),
                ["-alerts@example.org"]
            );

            assert_eq!(
                links("Contact +alerts@example.org.", options),
                ["+alerts@example.org"]
            );

            assert_eq!(
                links("Contact alerts+deploy@example.org.", options),
                ["alerts+deploy@example.org"]
            );

            assert!(links(r"Contact \+alerts@example.org.", options).is_empty());

            assert_eq!(
                links("(.archive@example.org)", options),
                [".archive@example.org"]
            );

            assert_eq!(links("<admin@localhost>", options), ["<admin@localhost>"]);

            assert!(links(r"<admin\+tag@example.test>", options).is_empty());

            let uri = "<https://example.test/Coût\u{a0}total.pdf>";
            assert_eq!(links(uri, options), [uri]);

            assert!(links("<urn:product\u{1f}id>", options).is_empty());

            assert!(links("<urn:product\u{7f}id>", options).is_empty());
        }
    }

    #[test]
    fn inline_html() {
        fn inline_kinds(source: &str, options: ParseOptions) -> Vec<SyntaxKind> {
            let doc = parse_with_options(source, options);
            doc.syntax().children()[0]
                .children()
                .into_iter()
                .map(|node| node.kind)
                .collect()
        }

        for dialect in [Dialect::Markdown, Dialect::Extended] {
            let options = ParseOptions {
                dialect,
                ..Default::default()
            };

            let kinds = inline_kinds("a<!>b", options);
            assert_eq!(kinds, [SyntaxKind::Text]);

            let kinds = inline_kinds("Use <! before [the name](#name) and > after it.", options);
            assert_eq!(
                kinds,
                [
                    SyntaxKind::Text,
                    SyntaxKind::Link {
                        image: false,
                        reference: None,
                    },
                    SyntaxKind::Text,
                ]
            );

            let kinds = inline_kinds("a <!d> b", options);
            assert_eq!(
                kinds,
                [SyntaxKind::Text, SyntaxKind::InlineHtml, SyntaxKind::Text]
            );
        }
    }

    #[test]
    fn inline_delimiters() {
        let doc = parse("a <!--> b <!---> c");
        let comments: Vec<_> = paragraph(&doc, &doc.blocks[0])
            .iter()
            .filter(|node| matches!(node.kind, InlineKind::Html))
            .map(|node| doc.text(node.span))
            .collect();
        assert_eq!(comments, ["<!-->", "<!--->"]);

        let doc = parse("*£*word");
        let nodes = paragraph(&doc, &doc.blocks[0]);
        assert_eq!(nodes.len(), 1);
        assert!(matches!(nodes[0].kind, InlineKind::Text));

        let doc = parse("*\u{20dd}*word");
        assert!(matches!(
            paragraph(&doc, &doc.blocks[0])[0].kind,
            InlineKind::Emphasis(_)
        ));

        let doc = parse("Copy *\u{2028}heading* from the export.");
        assert!(matches!(
            paragraph(&doc, &doc.blocks[0])[1].kind,
            InlineKind::Emphasis(_)
        ));

        let doc = parse("Copy a\u{2028}_summary_ from the export.");
        assert!(matches!(
            paragraph(&doc, &doc.blocks[0]),
            [Inline {
                kind: InlineKind::Text,
                ..
            }]
        ));

        let doc = parse("Copy *\u{b}heading* from the export.");
        assert!(matches!(
            paragraph(&doc, &doc.blocks[0])[1].kind,
            InlineKind::Emphasis(_)
        ));

        let doc = parse("Copy *\u{a0}heading* from the export.");
        assert!(matches!(
            paragraph(&doc, &doc.blocks[0]),
            [Inline {
                kind: InlineKind::Text,
                ..
            }]
        ));
    }

    #[test]
    fn definition_paragraphs() {
        let doc = parse("[a]: /b\n    code");
        assert!(matches!(doc.blocks[1].kind, BlockKind::Paragraph(_)));

        let doc = parse("[a]: /b\n\n    code");
        assert!(matches!(doc.blocks[2].kind, BlockKind::IndentedCode(_)));

        let doc = parse("[a]: /b\n    [b]: /c");
        assert_eq!(
            doc.text(doc.definition("b").unwrap().definition.destination),
            "/c"
        );

        let doc = parse("[a\n> b]: /c");
        assert!(doc.definitions.is_empty());
        assert!(matches!(doc.blocks[1].kind, BlockKind::BlockQuote(_)));

        let doc = parse("[a]:\n|name|value|\n|-|-|");
        assert!(doc.definitions.is_empty());
        assert_eq!(doc.blocks.len(), 2);
        assert!(matches!(doc.blocks[0].kind, BlockKind::Paragraph(_)));
        assert!(matches!(doc.blocks[1].kind, BlockKind::Table(_)));

        let doc = parse("- [a]:\n  |name|value|\n  |-|-|");
        assert!(doc.definitions.is_empty());
        let BlockKind::List(list) = &doc.blocks[0].kind else {
            panic!()
        };
        let blocks = &list.items[0].blocks;
        assert_eq!(blocks.len(), 2);
        assert!(matches!(blocks[0].kind, BlockKind::Paragraph(_)));
        assert!(matches!(blocks[1].kind, BlockKind::Table(_)));

        let doc = parse("[a]: /u\n|name|value|\n|-|-|");
        assert!(doc.definition("a").is_some());
        assert_eq!(doc.blocks.len(), 2);
        assert!(matches!(doc.blocks[0].kind, BlockKind::Definition(_)));
        assert!(matches!(doc.blocks[1].kind, BlockKind::Table(_)));

        let doc = parse("[r]: /u \"t\"\n:---:");
        assert!(matches!(doc.blocks[0].kind, BlockKind::Table(_)));
        assert!(doc.definitions.is_empty());

        let doc = parse("[a]: /first\n[b]: /second\n|---|");
        assert!(doc.definition("a").is_some());
        assert!(doc.definition("b").is_none());
        assert!(matches!(doc.blocks[1].kind, BlockKind::Table(_)));

        let doc = parse("[r]: /u\n:---: | ---");
        assert!(doc.definition("r").is_some());
        assert!(matches!(doc.blocks[1].kind, BlockKind::Paragraph(_)));
    }

    #[test]
    fn delimited_blocks() {
        let doc = parse("  $$  math  \nx\n  $$");
        let meta = doc.blocks[0].math_meta(doc.source).unwrap();
        assert_eq!(doc.text(meta), "math");

        let doc = parse("Install\n{{ site.version\n}} today.");
        assert!(matches!(doc.blocks[0].kind, BlockKind::Paragraph(_)));
        assert_eq!(doc.text(doc.blocks[0].span()), doc.source());

        let doc = parse("> Install\n> {% if enabled\n> continued");
        let children = doc.syntax().children()[0].children();
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].kind, SyntaxKind::Paragraph);

        let doc = parse("Install\n{% if enabled\n%}");
        assert!(matches!(
            doc.blocks[1].kind,
            BlockKind::Extension(BlockExtension::Liquid { .. })
        ));

        let doc = parse_extended("Cost\n$$ per service\nvaries.");
        assert!(matches!(doc.blocks[0].kind, BlockKind::Paragraph(_)));
        assert_eq!(doc.text(doc.blocks[0].span()), doc.source());

        let doc = parse_extended("First\n$$\nx\n\n$$");
        assert!(matches!(doc.blocks[0].kind, BlockKind::Paragraph(_)));
        assert_eq!(doc.text(doc.blocks[0].span()), "First\n$$\nx");

        let doc = parse_extended("First\n$$\nx\n$$");
        assert!(matches!(
            doc.blocks[1].kind,
            BlockKind::Extension(BlockExtension::Math {
                closing: Some(_),
                ..
            })
        ));

        let doc = parse("First\n$$\nx");
        assert!(matches!(
            doc.blocks[1].kind,
            BlockKind::Extension(BlockExtension::Math { closing: None, .. })
        ));
    }

    #[test]
    fn delimited_containers() {
        fn quoted_paragraph<'a>(doc: &'a Document<'_>) -> &'a Block {
            let [quote] = doc.blocks.as_slice() else {
                panic!();
            };
            let BlockKind::BlockQuote(children) = &quote.kind else {
                panic!();
            };
            let [block] = children.as_slice() else {
                panic!();
            };
            assert!(matches!(block.kind, BlockKind::Paragraph(_)));
            block
        }

        fn leaf<'a>(doc: &'a Document<'_>) -> &'a BlockKind {
            let [container, outside] = doc.blocks.as_slice() else {
                panic!();
            };
            assert!(matches!(outside.kind, BlockKind::Paragraph(_)));
            assert_eq!(doc.text(outside.span()), "Outside.");
            let children = match &container.kind {
                BlockKind::BlockQuote(children) => children.as_slice(),
                BlockKind::List(list) => list.items[0].blocks.as_slice(),
                _ => panic!(),
            };
            let [block] = children else { panic!() };
            &block.kind
        }

        let doc = parse_extended("> Pricing\n$$ per service");
        assert_eq!(quoted_paragraph(&doc).lines.len(), 2);

        let doc = parse_extended("- Pricing\n$$ per service");
        let BlockKind::List(list) = &doc.blocks[0].kind else {
            panic!()
        };
        assert_eq!(list.items[0].blocks[0].lines.len(), 2);

        let doc = parse("> $$$\n> x^2\n> $$\nOutside.");
        let BlockKind::Extension(BlockExtension::Math { body, closing, .. }) = leaf(&doc) else {
            panic!();
        };
        assert!(closing.is_none());
        assert_eq!(body.len(), 2);
        assert_eq!(doc.text(body[1].content), "$$");

        let doc = parse("- $$\n  x^2\nOutside.");
        assert!(matches!(
            leaf(&doc),
            BlockKind::Extension(BlockExtension::Math { body, closing: None, .. })
                if body.len() == 1 && doc.text(body[0].content) == "x^2"
        ));

        let doc = parse("> $$\n> x^2\n> $$$\nOutside.");
        assert!(matches!(
            leaf(&doc),
            BlockKind::Extension(BlockExtension::Math { closing: Some(span), .. })
                if doc.text(*span) == "$$$"
        ));

        let doc = parse_extended("> $$\n> x^2\n> $$\nOutside.");
        assert!(matches!(
            leaf(&doc),
            BlockKind::Extension(BlockExtension::Math { body, closing: Some(_), .. })
                if body.len() == 1 && doc.text(body[0].content) == "x^2"
        ));

        let doc = parse_extended("> $$\n> x^2\nOutside.\n> $$");
        let [quote, outside, _] = doc.blocks.as_slice() else {
            panic!();
        };
        let BlockKind::BlockQuote(children) = &quote.kind else {
            panic!();
        };
        assert!(matches!(children[0].kind, BlockKind::Paragraph(_)));
        assert!(matches!(outside.kind, BlockKind::Paragraph(_)));
        assert_eq!(doc.text(outside.span()), "Outside.");

        let doc = parse_extended("> Intro.\n> $$\nInside.");
        let block = quoted_paragraph(&doc);
        assert!(block.lines[2].lazy);
        assert_eq!(doc.text(block.lines[2].content), "Inside.");

        for dialect in [Dialect::Markdown, Dialect::Extended] {
            let options = ParseOptions {
                dialect,
                ..Default::default()
            };

            let doc = parse_with_options("> {% assign\n> name = 'Guide' %}\nOutside.", options);
            assert!(matches!(
                leaf(&doc),
                BlockKind::Extension(BlockExtension::Liquid { .. })
            ));

            let doc = parse_with_options("- {{ page.title\n  | escape }}\nOutside.", options);
            assert!(matches!(
                leaf(&doc),
                BlockKind::Extension(BlockExtension::Liquid { .. })
            ));

            let doc = parse_with_options("> {{ page.title\n> | escape }} again\nInside.", options);
            let block = quoted_paragraph(&doc);
            assert!(block.lines[2].lazy);

            let doc = parse_with_options("> {{ page.title\n| escape }} in the sidebar.", options);
            let block = quoted_paragraph(&doc);
            assert!(block.lines[1].lazy);
            assert!(
                paragraph(&doc, block).iter().any(|node| matches!(
                    node.kind,
                    InlineKind::Extension(InlineExtension::Liquid)
                ))
            );

            let doc = parse_with_options("> Intro.\n{{ title\n| escape }} here.", options);
            let block = quoted_paragraph(&doc);
            assert!(block.lines[1].lazy && block.lines[2].lazy);
            assert!(matches!(
                paragraph(&doc, block)[2].kind,
                InlineKind::Extension(InlineExtension::Liquid)
            ));

            let doc = parse_with_options("> Intro.\n{{ title\n| escape }}", options);
            let [quote, outside] = doc.blocks.as_slice() else {
                panic!()
            };
            assert!(matches!(quote.kind, BlockKind::BlockQuote(_)));
            assert!(matches!(
                outside.kind,
                BlockKind::Extension(BlockExtension::Liquid { .. })
            ));

            let doc = parse_with_options("> {{ page.title\n| escape }}", options);
            let [quote, outside] = doc.blocks.as_slice() else {
                panic!()
            };
            assert!(matches!(quote.kind, BlockKind::BlockQuote(_)));
            assert!(matches!(outside.kind, BlockKind::Paragraph(_)));
            assert_eq!(doc.text(outside.span()), "| escape }}");

            let doc = parse_with_options("> {{ page.title\n| escape\n> }}", options);
            let [quote, outside, later_quote] = doc.blocks.as_slice() else {
                panic!()
            };
            assert!(matches!(quote.kind, BlockKind::BlockQuote(_)));
            assert!(matches!(outside.kind, BlockKind::Paragraph(_)));
            assert_eq!(doc.text(outside.span()), "| escape");
            assert!(matches!(later_quote.kind, BlockKind::BlockQuote(_)));

            let doc = parse_with_options("> {{ first\nOutside.\n> {{ second\n> }}", options);
            let [first, outside, second] = doc.blocks.as_slice() else {
                panic!()
            };
            assert!(matches!(first.kind, BlockKind::BlockQuote(_)));
            assert!(matches!(outside.kind, BlockKind::Paragraph(_)));
            assert_eq!(doc.text(outside.span()), "Outside.");
            let BlockKind::BlockQuote(children) = &second.kind else {
                panic!()
            };
            assert!(matches!(
                children[0].kind,
                BlockKind::Extension(BlockExtension::Liquid { .. })
            ));
        }
    }

    #[test]
    fn footnote_paragraphs() {
        fn footnote_blocks<'a>(doc: &'a Document<'_>, expected_label: &str) -> &'a [Block] {
            let BlockKind::Extension(BlockExtension::Footnote { label, blocks }) =
                &doc.blocks[0].kind
            else {
                panic!();
            };
            assert_eq!(doc.text(*label), expected_label);
            blocks
        }

        let doc = parse_extended("[^n]: first\ncontinued\n\noutside");
        let tree = doc.syntax();
        let note = tree.children()[0];
        assert_eq!(note.kind, SyntaxKind::FootnoteDefinition);
        assert_eq!(doc.text(note.children()[0].span), "first\ncontinued");
        assert_eq!(doc.text(tree.children()[2].span), "outside");

        let doc = parse_extended("[^n]: first\n\n    second\ncontinued");
        let tree = doc.syntax();
        assert_eq!(
            doc.text(tree.children()[0].children()[2].span),
            "second\ncontinued"
        );

        for dialect in [Dialect::Markdown, Dialect::Extended] {
            let options = ParseOptions {
                dialect,
                ..Default::default()
            };

            let doc = parse_with_options("[^café]: -\tItem\n      > Quote", options);
            let [list, quote] = footnote_blocks(&doc, "café") else {
                panic!();
            };
            assert!(matches!(list.kind, BlockKind::List(_)));
            assert!(matches!(quote.kind, BlockKind::BlockQuote(_)));

            let doc = parse_with_options("[^café]: -\tItem\n       > Quote", options);
            let [list] = footnote_blocks(&doc, "café") else {
                panic!();
            };
            let BlockKind::List(list) = &list.kind else {
                panic!();
            };
            assert!(matches!(
                list.items[0].blocks[1].kind,
                BlockKind::BlockQuote(_)
            ));

            let doc = parse_with_options("[^n]: One\n  \n    two", options);
            assert_eq!(footnote_blocks(&doc, "n").len(), 3);
            assert_eq!(doc.blocks.len(), 1);

            let doc = parse_with_options("[^n]: ```\n  \n    \n      \n    ```", options);
            let [code] = footnote_blocks(&doc, "n") else {
                panic!();
            };
            let BlockKind::Fence(fence) = &code.kind else {
                panic!();
            };
            assert!(fence.closing.is_some());
            assert_eq!(fence.code.value, "  \n\n  ");

            let doc = parse_with_options("[^abc🙂]: -\tItem\n      > Quote", options);
            let [list, quote] = footnote_blocks(&doc, "abc🙂") else {
                panic!();
            };
            assert!(matches!(list.kind, BlockKind::List(_)));
            assert!(matches!(quote.kind, BlockKind::BlockQuote(_)));
        }
    }

    #[test]
    fn footnote_references() {
        fn link_fields(source: &str) -> (&str, &str) {
            let doc = parse_extended(source);
            let [_, node, _] = paragraph(&doc, &doc.blocks[0]) else {
                panic!()
            };
            let InlineKind::Link(id) = node.kind else {
                panic!()
            };
            let link = doc.link(id);
            let LinkTarget::Inline { destination, .. } = link.target else {
                panic!()
            };
            (
                span_text(source, link.label),
                span_text(source, destination),
            )
        }

        let fields = link_fields("See [^operator [a-z]](/regex) for details.");
        assert_eq!(fields, ("^operator [a-z]", "/regex"));

        let fields = link_fields("See [^ and $](/anchors) for details.");
        assert_eq!(fields, ("^ and $", "/anchors"));

        let fields = link_fields("See [^](/anchors) for details.");
        assert_eq!(fields, ("^", "/anchors"));

        let fields = link_fields("See [^top](#toc) for details.");
        assert_eq!(fields, ("^top", "#toc"));

        let fields = link_fields("See [^1](#fn-1).\n\n[^2]: Another note.");
        assert_eq!(fields, ("^1", "#fn-1"));

        let doc = parse_extended("[^TOP](#toc)\n\n[^top]: The note.");
        let nodes = paragraph(&doc, &doc.blocks[0]);
        assert!(matches!(
            nodes[0].kind,
            InlineKind::Extension(InlineExtension::Footnote { .. })
        ));
        assert_eq!(doc.text(nodes[1].span), "(#toc)");

        let doc = parse_extended("[^top]: The note.\n\n[^TOP](#toc)");
        let nodes = paragraph(&doc, &doc.blocks[2]);
        assert!(matches!(
            nodes[0].kind,
            InlineKind::Extension(InlineExtension::Footnote { .. })
        ));

        let doc = parse_extended("[^top](<unterminated)");
        let nodes = paragraph(&doc, &doc.blocks[0]);
        assert!(matches!(
            nodes[0].kind,
            InlineKind::Extension(InlineExtension::Footnote { .. })
        ));

        let doc = parse_extended("[^top]");
        let nodes = paragraph(&doc, &doc.blocks[0]);
        assert!(matches!(
            nodes[0].kind,
            InlineKind::Extension(InlineExtension::Footnote { .. })
        ));

        let doc = parse_extended("Read the note[^error\\]code].\n\n[^error\\]code]: A note.");
        let nodes = paragraph(&doc, &doc.blocks[0]);
        let InlineKind::Extension(InlineExtension::Footnote { label }) = nodes[1].kind else {
            panic!()
        };
        assert_eq!(doc.text(label), "error\\]code");
        assert!(
            doc.syntax()
                .descendants()
                .any(|n| n.kind == SyntaxKind::FootnoteDefinition)
        );
    }

    #[test]
    fn description_paragraphs() {
        let doc = parse_extended("Term\n: first\n\n    second\n\n  outside");
        let tree = doc.syntax();
        let description = tree.children()[0].children()[1];
        assert_eq!(description.kind, SyntaxKind::Description);
        assert_eq!(description.children()[2].kind, SyntaxKind::Paragraph);
        assert_eq!(doc.text(description.children()[2].span), "second");
        assert_eq!(doc.text(tree.children()[2].span).trim_start(), "outside");
    }

    #[test]
    fn html_blocks() {
        fn kinds(node: SyntaxCursor<'_>) -> Vec<SyntaxKind> {
            node.children()
                .into_iter()
                .map(|child| child.kind)
                .collect()
        }

        let heading = SyntaxKind::Heading {
            level: 1,
            setext: false,
        };
        for dialect in [Dialect::Markdown, Dialect::Extended] {
            let options = ParseOptions {
                dialect,
                ..Default::default()
            };

            let doc = parse_with_options("<SCRIPT/>\n\n# Heading", options);
            assert_eq!(
                kinds(doc.syntax()),
                [SyntaxKind::Paragraph, SyntaxKind::Blank, heading]
            );
            assert_eq!(kinds(doc.syntax().children()[0]), [SyntaxKind::InlineHtml]);

            let doc = parse_with_options("text\n<script/>\nmore", options);
            assert_eq!(kinds(doc.syntax()), [SyntaxKind::Paragraph]);

            let doc = parse_with_options("<div/x>\n\n# Heading", options);
            assert_eq!(
                kinds(doc.syntax()),
                [SyntaxKind::Paragraph, SyntaxKind::Blank, heading]
            );

            let doc = parse_with_options("text\n<div/>\nmore", options);
            assert_eq!(
                kinds(doc.syntax()),
                [SyntaxKind::Paragraph, SyntaxKind::Html]
            );

            let doc = parse_with_options("<script defer/>\n\n# Heading", options);
            assert_eq!(kinds(doc.syntax()), [SyntaxKind::Html]);

            let doc = parse_with_options("<pre><script></script>\n\n*text*\n</pre>", options);
            assert_eq!(
                kinds(doc.syntax()),
                [SyntaxKind::Html, SyntaxKind::Blank, SyntaxKind::Paragraph]
            );
            assert_eq!(doc.text(doc.blocks[0].span()), "<pre><script></script>");

            let doc = parse_with_options("> <pre>\n> </SCRIPT>\n> text\ncontinued", options);
            assert_eq!(kinds(doc.syntax()), [SyntaxKind::Quote]);
            assert_eq!(
                kinds(doc.syntax().children()[0]),
                [SyntaxKind::Html, SyntaxKind::Paragraph]
            );
        }
    }

    #[test]
    fn continuation_boundaries() {
        let doc = parse("[^a]: text\n\n    more\n\n[^b]: next");
        assert_eq!(doc.text(doc.blocks[0].span()), "[^a]: text\n\n    more");

        let doc = parse("> - first\nlazy continuation");
        let BlockKind::BlockQuote(children) = &doc.blocks[0].kind else {
            panic!()
        };
        let BlockKind::List(list) = &children[0].kind else {
            panic!()
        };
        let body = &list.items[0].blocks[0];
        assert_eq!(
            body.logical_text(doc.source(), body.span()),
            "first\nlazy continuation"
        );

        let doc = parse("> <div>\n> >\n> body\noutside");
        assert!(matches!(doc.blocks[1].kind, BlockKind::Paragraph(_)));
        assert_eq!(doc.text(doc.blocks[1].span()), "outside");

        let doc = parse("- <!-- open\n  comment\noutside");
        assert_eq!(doc.text(doc.blocks[1].span()), "outside");

        let doc = parse("> - a\n2. b");
        assert!(matches!(doc.blocks[1].kind, BlockKind::List(_)));

        let doc = parse("> - item\n\t~~~\noutside");
        let tree = doc.syntax();
        let [item] = tree.children()[0].children()[0].children()[..] else {
            panic!("expected one list item");
        };
        let [body] = item.children()[..] else {
            panic!("expected one paragraph");
        };
        assert_eq!(body.kind, SyntaxKind::Paragraph);
        assert_eq!(doc.text(body.span), "item\n\t~~~\noutside");

        let doc = parse("> [^n]: note\n> continued\n> 2. item\nnext");
        let tree = doc.syntax();
        let list = tree.children()[0].children()[1];
        assert_eq!(list.kind, SyntaxKind::List { ordered: true });
        assert_eq!(doc.text(list.span), "2. item\nnext");

        let doc = parse("> > a\n> +");
        let tree = doc.syntax();
        assert_eq!(
            tree.children()[0].children()[1].kind,
            SyntaxKind::List { ordered: false }
        );

        let doc = parse("> a\n> 2. text\ncontinued");
        let tree = doc.syntax();
        assert_eq!(tree.children()[0].children().len(), 1);
        assert_eq!(doc.text(tree.children()[0].span), doc.source());

        let doc = parse("> > <pre>\n> > code\n> paragraph\ncontinued");
        let BlockKind::BlockQuote(children) = &doc.blocks[0].kind else {
            panic!()
        };
        assert_eq!(
            children[1].logical_text(doc.source(), children[1].span()),
            "paragraph\ncontinued"
        );

        let doc = parse("Read https://example.com/a_(b). Then a@b.example!");
        let nodes = paragraph(&doc, &doc.blocks[0]);
        assert_eq!(doc.text(nodes[1].span), "https://example.com/a_(b)");
        assert_eq!(doc.text(nodes[3].span), "a@b.example");
    }

    #[test]
    fn table_rows() {
        let doc = parse("a | b\n:--- | ---:\nc\nd | | e\n");
        let BlockKind::Table(table) = &doc.blocks[0].kind else {
            panic!()
        };
        assert_eq!(table.header().len(), 2);
        assert_eq!(doc.text(table.header()[0].span), "a");
        assert_eq!(table.body().len(), 2);
        assert_eq!(doc.text(table.body().next().unwrap()[0].span), "c");
        assert_eq!(table.alignment(0), Alignment::Left);
        assert_eq!(table.alignment(1), Alignment::Right);
        assert_eq!(table.alignment(2), Alignment::None);
        let mut rows = table.rows().map(|row| {
            row.iter()
                .map(|cell| doc.text(cell.span))
                .collect::<Vec<_>>()
        });
        assert_eq!(rows.len(), 3);
        assert_eq!(rows.next().unwrap(), ["a", "b"]);
        assert_eq!(rows.next().unwrap(), ["c"]);
        assert_eq!(rows.next().unwrap(), ["d", "", "e"]);

        let doc = parse("a|b\n---|---");
        let BlockKind::Table(table) = &doc.blocks[0].kind else {
            panic!()
        };
        assert_eq!(table.header().len(), 2);
        assert_eq!(table.body().len(), 0);
        assert_eq!(table.rows().len(), 1);
    }

    #[test]
    fn table_boundaries() {
        fn assert_only_paragraph(blocks: &[Block]) {
            assert_eq!(blocks.len(), 1);
            assert!(matches!(blocks[0].kind, BlockKind::Paragraph(_)));
        }

        let doc = parse("Key\n:---:\nValue\n");
        let BlockKind::Table(table) = &doc.blocks[0].kind else {
            panic!()
        };
        assert_eq!(table.alignments().collect::<Vec<_>>(), [Alignment::Center]);
        assert_eq!(table.rows().len(), 2);

        let doc = parse("Key\n---\n");
        assert!(matches!(doc.blocks[0].kind, BlockKind::Heading(_)));

        let doc = parse("> a | b\n> - | -\nc | d");
        let tree = doc.syntax();
        assert_eq!(
            tree.children()[0].children()[1].kind,
            SyntaxKind::List { ordered: false }
        );

        let doc = parse("- |a|\n  |-|\n  |b|\n|c|");
        assert_eq!(doc.text(doc.blocks[1].span()), "|c|");
        let tree = doc.syntax();
        let table = tree
            .descendants()
            .find(|node| node.kind == SyntaxKind::Table)
            .unwrap();
        assert_eq!(table.children().len(), 2);

        let doc = parse("> a | b\n-|-\nc | d");
        assert_eq!(
            doc.syntax().children()[0].children()[0].kind,
            SyntaxKind::Paragraph
        );

        let doc = parse("first\n|a|\n|-|\n2. b");
        assert!(matches!(doc.blocks[0].kind, BlockKind::Paragraph(_)));
        assert!(matches!(doc.blocks[1].kind, BlockKind::Table(_)));
        assert!(matches!(doc.blocks[2].kind, BlockKind::List(_)));

        let extended = ParseOptions {
            dialect: Dialect::Extended,
            ..Default::default()
        };
        for options in [ParseOptions::default(), extended] {
            let doc = parse_with_options("x\n    |a|b|\n|-|-|", options);
            assert_only_paragraph(&doc.blocks);

            let doc = parse_with_options("x\n\t|a|b|\n|-|-|", options);
            assert_only_paragraph(&doc.blocks);

            let doc = parse_with_options("> x\n>     |a|b|\n> |-|-|", options);
            assert_eq!(doc.blocks.len(), 1);
            let BlockKind::BlockQuote(blocks) = &doc.blocks[0].kind else {
                panic!()
            };
            assert_only_paragraph(blocks);

            let doc = parse_with_options("- x\n      |a|b|\n  |-|-|\ncontinued", options);
            assert_eq!(doc.blocks.len(), 1);
            let BlockKind::List(list) = &doc.blocks[0].kind else {
                panic!()
            };
            assert_only_paragraph(&list.items[0].blocks);

            let doc = parse_with_options("[a]: /u\n    |a|b|\n|-|-|", options);
            assert!(matches!(doc.blocks[0].kind, BlockKind::Definition(_)));
            assert_only_paragraph(&doc.blocks[1..]);

            let doc = parse_with_options("x\n   |a|b|\n|-|-|", options);
            assert_eq!(doc.blocks.len(), 2);
            assert!(matches!(doc.blocks[0].kind, BlockKind::Paragraph(_)));
            assert!(matches!(doc.blocks[1].kind, BlockKind::Table(_)));
        }
    }

    #[test]
    fn lexical_fields() {
        let doc = parse("# *first* and last ##");
        let heading = doc.syntax().children()[0];
        assert_eq!(
            doc.text(heading.heading_content().unwrap()),
            "*first* and last"
        );

        let doc = parse("#");
        assert!(doc.syntax().children()[0].heading_content().is_none());

        let doc = parse("> [](< > \"\")\r\n> ![][id]");
        let view = doc.syntax();
        let links: Vec<_> = view
            .descendants()
            .filter(|n| matches!(n.kind, SyntaxKind::Link { .. }))
            .collect();
        assert_eq!(links.len(), 2);
        let mut fields = Vec::new();
        let empty = links[0]
            .read(&mut fields)
            .parts
            .iter()
            .find(|p| p.role == SyntaxRole::Title)
            .unwrap();
        assert_eq!(empty.span, Span::from(10..10));
        assert_eq!(
            links[0].fragments_in(empty.span).collect::<Vec<_>>(),
            [empty.span]
        );
        view.walk(&mut |node| {
            let mut ranges = Vec::new();
            node.for_each_gap(|gap| ranges.push(gap));
            node.for_each_child(|child| ranges.push(child.span));
            ranges.sort_by_key(|s| (s.start, s.end));
            let combined: String = ranges.into_iter().map(|r| doc.text(r)).collect();
            assert_eq!(combined, doc.text(node.span));
        });

        let doc = parse("> ~~~text\r\n> 一\r\n> two\r\n> ~~~");
        let node = doc.syntax().children()[0].children()[0];
        assert_eq!(node.lines().len(), 2);
        let surface: String = node.fragments().map(|span| doc.text(span)).collect();
        assert_eq!(surface, "~~~text\r\n一\r\ntwo\r\n~~~");

        let BlockKind::BlockQuote(children) = &doc.blocks[0].kind else {
            panic!()
        };
        let code = &fence(&children[0]).code;
        let parts = code.source_fragments(0..code.value.len()).unwrap();
        assert_eq!(
            parts.into_iter().map(|s| doc.text(s)).collect::<Vec<_>>(),
            ["一\r\n", "two"]
        );
        assert!(code.contiguous_range().is_none());
        assert_eq!(code.source_fragments(1..3), None);
        assert_eq!(code.source_fragments(0..2), None);
        assert_eq!(code.source_fragments(0..code.value.len() + 1), None);
        let start = code.lines[0].content.start;
        assert_eq!(
            code.source_fragments(0..0),
            Some(vec![Span::from(start..start)])
        );

        let doc = parse("> *one*\r\n> two");
        let emphasis = doc
            .syntax()
            .descendants()
            .find(|n| n.kind == SyntaxKind::Emphasis)
            .unwrap();
        let entire = doc.syntax().span;
        let fragments: Vec<_> = emphasis.fragments_in(entire).map(|s| doc.text(s)).collect();
        assert_eq!(fragments, ["*one*", "\r\n"]);
    }

    #[test]
    fn link_field_escapes() {
        fn escapes(source: &str) -> Vec<Span> {
            let document = parse(source);
            let syntax = document.syntax();
            syntax
                .descendants()
                .filter(|node| node.kind == SyntaxKind::Escape)
                .map(|node| {
                    assert_eq!(node.fragments().collect::<Vec<_>>(), [node.span]);
                    assert_eq!(
                        node.read(&mut Vec::new()).parts,
                        [SyntaxPart {
                            role: SyntaxRole::Marker,
                            span: Span::from(node.span.start..node.span.start + 1),
                        }]
                    );
                    node.span
                })
                .collect()
        }

        let ranges = escapes(r#"[x\!](<π\*> "t\?")"#);
        assert_eq!(
            ranges,
            [Span::from(2..4), Span::from(9..11), Span::from(15..17)]
        );

        let ranges = escapes(r"![x](/a\\\*\q)");
        assert_eq!(ranges, [Span::from(7..9), Span::from(9..11)]);

        let ranges = escapes("> [i\\*]: /π\\!\r\n>   \"a\r\n>    b\\?\"");
        assert_eq!(
            ranges,
            [Span::from(4..6), Span::from(12..14), Span::from(30..32)]
        );

        let ranges = escapes(r"[x][id\!]");
        assert_eq!(ranges, [Span::from(6..8)]);

        assert!(escapes(r"<https://example.com/a\*>").is_empty());
    }

    #[test]
    fn link_field_entities() {
        fn entities(source: &str) -> Vec<&str> {
            let document = parse(source);
            let syntax = document.syntax();
            syntax
                .descendants()
                .filter(|node| node.kind == SyntaxKind::Entity)
                .map(|node| span_text(source, node.span))
                .collect()
        }

        let fields = entities(r#"[x](<π&amp;> "&quot;\&amp;&#34;&unknown;")"#);
        assert_eq!(fields, ["&amp;", "&quot;", "&#34;"]);

        let fields = entities("> [a&amp;]: /&#x21;\r\n>   \"&quot;\"");
        assert_eq!(fields, ["&#x21;", "&quot;"]);

        assert!(entities("[x][a&amp;]").is_empty());
        assert!(entities("<https://example.com/?x&amp;y>").is_empty());
    }

    #[test]
    fn inline_math() {
        let source = format!(
            "Prices: {}see *details* at [rates](/rates).",
            "$5, $10, $20, ".repeat(20)
        );
        let doc = parse_extended(&source);
        let nodes = paragraph(&doc, &doc.blocks[0]);
        assert!(
            !nodes
                .iter()
                .any(|node| matches!(node.kind, InlineKind::Recovery(_)))
        );
        assert!(
            nodes
                .iter()
                .any(|node| matches!(node.kind, InlineKind::Emphasis(_)))
        );
        assert!(
            nodes
                .iter()
                .any(|node| matches!(node.kind, InlineKind::Link(_)))
        );

        let source = "[$5](/prices), ".repeat(48);
        let doc = parse_extended(&source);
        let nodes = paragraph(&doc, &doc.blocks[0]);
        assert_eq!(
            nodes
                .iter()
                .filter(|node| matches!(node.kind, InlineKind::Link(_)))
                .count(),
            48
        );
        assert!(
            !nodes
                .iter()
                .any(|node| matches!(node.kind, InlineKind::Recovery(_)))
        );

        let doc = parse_extended("[$5](/prices) then $x$");
        let last = paragraph(&doc, &doc.blocks[0]).last().unwrap();
        assert!(matches!(
            last.kind,
            InlineKind::Extension(InlineExtension::Math { display: false })
        ));
        assert_eq!(doc.text(last.span), "$x$");

        let links = (1..=48)
            .map(|n| format!("[Plan ${n}](/plans/{n})"))
            .collect::<Vec<_>>()
            .join(", ");
        for tail in [String::new(), " and further details".repeat(256)] {
            let source = format!("{links}, then calculate $x$.{tail}");
            let doc = parse_extended(&source);
            let nodes = paragraph(&doc, &doc.blocks[0]);
            assert_eq!(
                nodes
                    .iter()
                    .filter(|node| matches!(node.kind, InlineKind::Link(_)))
                    .count(),
                48
            );
            assert!(nodes.iter().any(|node| matches!(
                node.kind,
                InlineKind::Extension(InlineExtension::Math { display: false })
            ) && doc.text(node.span) == "$x$"));
            assert!(
                !nodes
                    .iter()
                    .any(|node| matches!(node.kind, InlineKind::Recovery(_)))
            );
        }

        let doc = parse_extended("[$5](/a) [$x[$y](/b)");
        let nodes = paragraph(&doc, &doc.blocks[0]);
        let InlineKind::Link(id) = nodes[2].kind else {
            panic!()
        };
        let math = &doc.inlines(doc.link(id).children)[0];
        assert!(matches!(
            math.kind,
            InlineKind::Extension(InlineExtension::Math { display: false })
        ));
        assert_eq!(doc.text(math.span), "$x[$");

        let doc = parse_extended(r"Costs $5 or \$10 with $$x$$.");
        let nodes = paragraph(&doc, &doc.blocks[0]);
        assert!(nodes.iter().any(|node| matches!(
            node.kind,
            InlineKind::Extension(InlineExtension::Math { display: true })
        )));
    }

    #[test]
    fn extension_link_labels() {
        fn label<'a>(doc: &'a Document<'_>, expected: &str) -> &'a [Inline] {
            let nodes = paragraph(doc, &doc.blocks[0]);
            let InlineKind::Link(id) = nodes[0].kind else {
                panic!()
            };
            let link = doc.link(id);
            let LinkTarget::Inline { destination, .. } = link.target else {
                panic!()
            };
            assert_eq!(doc.text(destination), expected);
            doc.inlines(link.children)
        }

        let doc = parse("[the interval $$[0,1)$$](/intervals)");
        let nodes = label(&doc, "/intervals");
        assert!(matches!(nodes[1].kind, InlineKind::Raw));
        assert_eq!(doc.text(nodes[1].span), "$$[0,1)$$");

        let doc = parse_extended("[the interval $(0,1]$](/intervals)");
        let nodes = label(&doc, "/intervals");
        assert!(matches!(
            nodes[1].kind,
            InlineKind::Extension(InlineExtension::Math { display: false })
        ));
        assert_eq!(doc.text(nodes[1].span), "$(0,1]$");

        let doc = parse_extended("[$[0,1)$ costs $5](/prices) then $x$");
        let nodes = label(&doc, "/prices");
        assert!(matches!(
            nodes[0].kind,
            InlineKind::Extension(InlineExtension::Math { display: false })
        ));
        assert_eq!(doc.text(nodes[1].span), " costs $5");
        assert!(matches!(
            paragraph(&doc, &doc.blocks[0]).last().unwrap().kind,
            InlineKind::Extension(InlineExtension::Math { display: false })
        ));

        let doc = parse_extended("[Basic $5][PRICING] or use $n$ seats.\n\n[pricing]: /prices");
        let nodes = paragraph(&doc, &doc.blocks[0]);
        let InlineKind::Link(id) = nodes[0].kind else {
            panic!()
        };
        let link = doc.link(id);
        let LinkTarget::Reference {
            identifier,
            kind: ReferenceKind::Full,
            ..
        } = link.target
        else {
            panic!()
        };
        let definition = doc.reference_definition(identifier).unwrap();
        assert_eq!(doc.text(definition.definition.destination), "/prices");
        assert_eq!(doc.text(link.label), "Basic $5");
        assert!(matches!(
            nodes[2].kind,
            InlineKind::Extension(InlineExtension::Math { display: false })
        ));
        assert_eq!(doc.text(nodes[2].span), "$n$");

        for dialect in [Dialect::Markdown, Dialect::Extended] {
            let options = ParseOptions {
                dialect,
                ..Default::default()
            };

            let doc = parse_with_options(r#"[{{ name | replace: "[", "" }}](/guide)"#, options);
            let nodes = label(&doc, "/guide");
            assert!(matches!(
                nodes[0].kind,
                InlineKind::Extension(InlineExtension::Liquid)
            ));
            assert_eq!(doc.text(nodes[0].span), r#"{{ name | replace: "[", "" }}"#);

            let doc = parse_with_options(
                r#"[{% assign name = "](/old)" %}{{ name }}](/guide)"#,
                options,
            );
            let nodes = label(&doc, "/guide");
            assert_eq!(nodes.len(), 2);
            assert!(
                nodes.iter().all(|node| matches!(
                    node.kind,
                    InlineKind::Extension(InlineExtension::Liquid)
                ))
            );

            let doc = parse_with_options("[{{ name](/guide)", options);
            let nodes = label(&doc, "/guide");
            assert!(matches!(nodes[0].kind, InlineKind::Text));
        }
    }

    #[test]
    fn recovery() {
        let short_input = ParseOptions {
            max_input_bytes: Some(1),
            ..Default::default()
        };
        let doc = parse_with_options("\u{feff}text\r\n", short_input);
        assert_eq!(doc.text(doc.blocks[0].span()), doc.source());

        let limited = ParseOptions {
            max_inline_steps: Some(22),
            ..Default::default()
        };

        let doc = parse_with_options("https://example.org/日本", limited);
        let nodes = paragraph(&doc, &doc.blocks[0]);
        assert!(matches!(nodes[0].kind, InlineKind::Text));
        assert!(matches!(
            nodes[1].kind,
            InlineKind::Recovery(RecoveryReason::InlineWork)
        ));

        let doc = parse_with_options("editor@markdown.example.org", limited);
        let nodes = paragraph(&doc, &doc.blocks[0]);
        assert!(matches!(
            nodes.last().unwrap().kind,
            InlineKind::Recovery(RecoveryReason::InlineWork)
        ));

        let doc = parse_with_options(
            "é一",
            ParseOptions {
                max_inline_steps: Some(1),
                ..Default::default()
            },
        );
        let root = doc.syntax();
        let recovered = root
            .descendants()
            .find(|n| n.kind == SyntaxKind::Recovery(RecoveryReason::InlineWork))
            .unwrap();
        assert_eq!(doc.text(recovered.span), "一");

        let doc = parse("~~~guest\n**untouched\n  [unterminated(");
        assert!(fence(&doc.blocks[0]).closing.is_none());
        assert_eq!(
            fence(&doc.blocks[0]).code.value,
            "**untouched\n  [unterminated("
        );

        let source = format!("{}x\n", "> ".repeat(4096));
        let doc = parse(&source);
        let mut block = &doc.blocks[0];
        while let BlockKind::BlockQuote(children) = &block.kind {
            block = &children[0];
        }
        assert!(matches!(
            block.kind,
            BlockKind::Recovery(RecoveryReason::Nesting)
        ));

        let source = format!("{}text\n> more\nlast", "> ".repeat(MAX_DEPTH + 2));
        let doc = parse(&source);
        let tree = doc.syntax();
        let recovered = tree
            .descendants()
            .find(|node| node.kind == SyntaxKind::Recovery(RecoveryReason::Nesting))
            .unwrap();
        assert_eq!(doc.text(recovered.span), "> > text\n> more\nlast");
    }
}
