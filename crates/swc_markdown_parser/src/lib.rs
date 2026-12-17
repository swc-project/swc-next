//! Parse Markdown with [`parse`] and a closure or [`parse_with`] and a custom [`Sink`].
//! Set [`ParseOptions::dialect`] to `Dialect::Mdx` for MDX input. The `mdx` feature is on by default.
//! The parser buffers block boundaries for forward references and commits one inline group at a time.

mod block;
mod footnote;
mod inline;
mod inline_store;
mod link;
#[cfg(feature = "mdx")]
mod mdx;
mod reference;
mod source;
pub mod syntax;

pub use block::{
    alert_label, can_continue_link_definition, extent, front_matter_opener,
    html_interrupts_paragraph, interrupts_paragraph, is_front_matter_closing_line,
    is_standalone_html_tag, is_table_delimiter_row, liquid_block_delimiter, starts_display_math,
    starts_footnote_definition, trim,
};
pub use inline::{delimiter_flanking, emphasis_runs_match};
pub use inline_store::{InlineNodes, InlineStore, InlineText, LinkId};
pub use link::{link_suffix_fields, link_title_end};
pub use reference::character_reference;
pub use syntax::event::{BlockEvent, Event, EventKind, Sink, parse, parse_with};
pub use syntax::{SyntaxKind, SyntaxPart, SyntaxRole};

use std::{
    collections::{HashMap, HashSet},
    range::Range,
    sync::Arc,
};

pub use source::{SourceLine, SourceLines, Span, span_text};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dialect {
    #[default]
    Markdown,
    /// Includes alerts, description lists, footnote references, inline math and single-tilde strike.
    Extended,
    /// Markdown with JSX, embedded expressions and module declarations.
    #[cfg(feature = "mdx")]
    Mdx,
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
    /// The parser could not safely bound an embedded module within its work limit.
    EmbeddedWork,
    InputSize,
}

// Use the normalized label already owned by the first definition as the map key.
#[derive(Debug)]
struct DefinitionKey(Arc<Definition>);

impl std::borrow::Borrow<str> for DefinitionKey {
    fn borrow(&self) -> &str {
        &self.0.identifier
    }
}

impl std::hash::Hash for DefinitionKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.identifier.hash(state);
    }
}

impl PartialEq for DefinitionKey {
    fn eq(&self, other: &Self) -> bool {
        self.0.identifier == other.0.identifier
    }
}

impl Eq for DefinitionKey {}

/// Index into the definitions delivered to [`Sink::finish`].
#[derive(Debug, Default)]
pub struct Definitions(HashMap<DefinitionKey, usize>);

impl Definitions {
    /// Index of the first definition with this normalized identifier.
    pub fn get(&self, identifier: &str) -> Option<usize> {
        self.0.get(identifier).copied()
    }

    /// Resolve a raw label, including case folding and whitespace normalization.
    pub fn lookup(&self, label: &str) -> Option<usize> {
        if self.0.is_empty() {
            return None;
        }
        self.get(&link::lookup_key(label))
    }
}

#[derive(Default)]
struct DefinitionIndex {
    links: Definitions,
    footnotes: HashSet<String>,
}

#[derive(Debug)]
pub(crate) struct Block {
    /// Source lines in order, with enclosing list and quote prefixes removed.
    pub lines: SourceLines,
    pub kind: BlockEvent,
}

impl Block {
    /// Text following the opening math delimiter, excluding horizontal whitespace.
    pub fn math_meta(&self, source: &str) -> Option<Span> {
        let BlockEvent::Math { opening_end, .. } = self.kind else {
            return None;
        };
        let meta = block::trim(source, opening_end..self.lines[0].content.end);
        (!meta.is_empty()).then_some(meta)
    }
    /// Physical byte extent of the block, including its internal line endings.
    #[inline]
    pub fn span(&self) -> Span {
        if let BlockEvent::Item { span, .. } | BlockEvent::Description { span, .. } = self.kind {
            return span;
        }
        if let BlockEvent::Recovery(RecoveryReason::InputSize) = self.kind {
            return Span::from(0..self.lines.last().map_or(0, |l| l.ending().end));
        }
        block::extent(&self.lines)
    }
}

#[derive(Debug)]
pub struct Heading {
    pub level: u8,
    // An ATX run is nonempty. Its source width is independent of edits to level.
    opening: Span,
    /// Optional ATX closing run, or the setext underline.
    pub closing: Option<Span>,
}

impl Heading {
    /// Return the ATX marker, if present.
    pub fn opening(&self) -> Option<Span> {
        (!self.opening.is_empty()).then_some(self.opening)
    }
}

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
    /// Move the exclusive row boundaries into a consumer.
    pub fn into_row_ends(self) -> Box<[u32]> {
        self.row_ends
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
    pub alignment: Alignment,
    pub span: Span,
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
    /// A JSX tag, including its attributes.
    MdxJsx,
    /// An opaque JavaScript expression in braces.
    MdxExpression,
    MdxComment,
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

    fn assert_events(source: &str, options: ParseOptions) {
        let mut stack = Vec::new();
        let mut fields = Vec::new();
        let mut previous = 0;
        parse(source, options, |event| {
            let span = event.span;
            assert!(source.get(span.start as usize..span.end as usize).is_some());
            assert!(previous <= span.start);
            previous = span.start;
            if let Some(&(_, end)) = stack.last() {
                assert!(span.end <= end);
            }
            match event.kind {
                EventKind::End(kind) => {
                    assert!(span.is_empty());
                    assert_eq!(stack.pop(), Some((kind, span.start)));
                }
                EventKind::Start(kind) => stack.push((kind, span.end)),
                EventKind::Token(_) => {}
            }
            for part in event.parts(&mut fields) {
                assert!(span.start <= part.span.start && part.span.end <= span.end);
                let _ = span_text(source, part.span);
                for fragment in event.fragments_in(part.span) {
                    let _ = span_text(source, fragment);
                }
            }
            if let Some(code) = event.code() {
                for fragment in code.source_fragments(0..code.value.len()).unwrap() {
                    let _ = span_text(source, fragment);
                }
            }
            for fragment in event.fragments_in(span) {
                let _ = span_text(source, fragment);
            }
        });
        assert_eq!(previous as usize, source.len());
        assert!(stack.is_empty());
    }

    #[test]
    fn events() {
        let markdown = ParseOptions::default();
        let extended = ParseOptions {
            dialect: Dialect::Extended,
            ..markdown
        };
        for options in [markdown, extended] {
            assert_events("", options);
            assert_events("> - [x] a\r\nlazy *続き*\r\n>   more", options);
            assert_events("before\na | [b][d]\n:- | -:\nα | `\\|`\n\n[d]: /u", options);
            assert_events("> Title [a][b](/u)\r\n> ===\r\n\r\n[b]: /first", options);
            assert_events("# [a *link*](<a&amp;b> \"x\\!\") ##", options);
            assert_events("[^TOP](#toc)\n\n[^top]: The note.", options);
            assert_events("Term\n: [text][a]\n\n[a]: <b&amp;c>", options);
            assert_events("> [!NOTE]\n> - **bold** and ~~strike~~", options);
            assert_events("- ~~~ts\r\n  π\r\n  💡", options);
        }

        let nesting = ParseOptions {
            max_nesting: 2,
            ..markdown
        };
        assert_events("> > > nested", nesting);

        let work = ParseOptions {
            max_inline_steps: Some(2),
            ..markdown
        };
        assert_events("αβ**🙂**", work);

        let size = ParseOptions {
            max_input_bytes: Some(2),
            ..markdown
        };
        assert_events("\u{feff}α\r\n", size);
    }

    #[cfg(feature = "mdx")]
    fn mdx_options() -> ParseOptions {
        ParseOptions {
            dialect: Dialect::Mdx,
            ..Default::default()
        }
    }

    #[cfg(feature = "mdx")]
    #[test]
    fn mdx_events() {
        let mdx = mdx_options();
        let source = "\u{feff}import A from 'a'\r\n\r\n> <A key={/}/.test(x)}/>\r\n\r\n😀 {x * y * z} {/*ok*/}";
        assert_events(source, mdx);
        let mut tokens = Vec::new();
        parse(source, mdx, |event| {
            if let EventKind::Token(
                kind @ (SyntaxKind::MdxEsm
                | SyntaxKind::MdxJsx
                | SyntaxKind::MdxExpression
                | SyntaxKind::MdxComment),
            ) = event.kind
            {
                tokens.push((kind, span_text(source, event.span)));
            }
        });
        assert_eq!(
            tokens,
            [
                (SyntaxKind::MdxEsm, "import A from 'a'"),
                (SyntaxKind::MdxJsx, "<A key={/}/.test(x)}/>"),
                (SyntaxKind::MdxExpression, "{x * y * z}"),
                (SyntaxKind::MdxComment, "{/*ok*/}"),
            ]
        );

        let source = "[x][id]\n\nexport const note = `first\n\n[id]: /wrong\n`\n\n[id]: /right";
        let mut destinations = Vec::new();
        parse(source, mdx, |event| {
            if let EventKind::Start(SyntaxKind::Link { .. }) = event.kind {
                let entry = event.reference_definition().unwrap();
                destinations.push(span_text(source, entry.definition.destination));
            }
        });
        assert_eq!(destinations, ["/right"]);
    }

    #[cfg(feature = "mdx")]
    #[test]
    fn mdx_inline_jsx() {
        fn tags(source: &str) -> Vec<&str> {
            let mdx = mdx_options();
            assert_events(source, mdx);
            let mut tags = Vec::new();
            parse(source, mdx, |event| {
                if event.kind == EventKind::Token(SyntaxKind::MdxJsx) {
                    tags.push(span_text(source, event.span));
                }
            });
            tags
        }

        let source = "Inline <X value={a > b ? '>' : '}'} /> and `{code}`.\n\n```mdx\n<Y/>\n```";
        assert_eq!(tags(source), ["<X value={a > b ? '>' : '}'} />"]);

        let source = "Try <X a='one\n[^x]: hi' /> <Y\n b='two\n#   label' />.\n# Title";
        assert_eq!(
            tags(source),
            ["<X a='one\n[^x]: hi' />", "<Y\n b='two\n#   label' />"]
        );

        let source = "> 文 <Demo\r\n>   label=\"first\r\n> [^a]: 文\r\n> tail\" />.";
        assert_eq!(
            tags(source),
            ["<Demo\r\n>   label=\"first\r\n> [^a]: 文\r\n> tail\" />"]
        );
    }

    #[cfg(feature = "mdx")]
    #[test]
    fn mdx_modules() {
        fn modules(source: &str) -> Vec<&str> {
            let mut modules = Vec::new();
            parse(source, mdx_options(), |event| {
                if event.kind == EventKind::Token(SyntaxKind::MdxEsm) {
                    modules.push(span_text(source, event.span));
                }
            });
            modules
        }

        let source = "export const 名 = {\r\n \t\r\n  n: 1,\r\n}\r\n\t\r\n- first";
        assert_events(source, mdx_options());
        assert_eq!(
            modules(source),
            ["export const 名 = {\r\n \t\r\n  n: 1,\r\n}"]
        );

        let source = "import A from 'a'\n{/* prettier-ignore */}\n<A  />";
        assert_eq!(modules(source), ["import A from 'a'"]);

        let items = "  1,\n\n".repeat(80);
        let source = format!("export const items = [\n{items}]\n\n- first");
        assert_events(&source, mdx_options());
        let mut recovery = None;
        parse(&source, mdx_options(), |event| {
            if let EventKind::Token(SyntaxKind::Recovery(why)) = event.kind {
                recovery = Some((why, span_text(&source, event.span)));
            }
        });
        assert_eq!(
            recovery,
            Some((RecoveryReason::EmbeddedWork, source.as_str()))
        );
    }

    #[test]
    fn event_ranges() {
        let markdown = ParseOptions::default();
        let extended = ParseOptions {
            dialect: Dialect::Extended,
            ..markdown
        };
        let limited = ParseOptions {
            max_inline_steps: Some(9),
            max_nesting: 2,
            ..extended
        };
        for options in [
            markdown,
            extended,
            limited,
            #[cfg(feature = "mdx")]
            mdx_options(),
        ] {
            for newline in ["\n", "\r", "\r\n"] {
                for depth in 0..=4 {
                    let quote = "> ".repeat(depth);
                    let source = format!(
                        "{quote}- [x] [*α*][ref](/u){newline}lazy 💡{newline}{newline}[ref]: /a"
                    );
                    assert_events(&source, options);

                    let source =
                        format!("{quote}~~~js{newline}{quote}\tλ{newline}{quote}~~~{newline}");
                    assert_events(&source, options);

                    let source =
                        format!("{quote}a | β{newline}{quote}- | -{newline}{quote}😀 | [^f]");
                    assert_events(&source, options);
                }
            }
        }
    }

    #[test]
    fn event_sources() {
        let source = "[see][ID](/fallback)\n\n> [id]: /first\n\n[ID]: /second";
        let mut links = Vec::new();
        crate::parse(source, ParseOptions::default(), |event| {
            if let EventKind::Start(SyntaxKind::Link { .. }) = event.kind {
                let first = event.reference_definition().unwrap();
                links.push((
                    span_text(source, event.span),
                    span_text(source, first.definition.destination),
                ));
            }
        });
        assert_eq!(links, [("[see][ID]", "/first")]);

        let source = "> ~~~ts\r\n> α\r\n> 🦀\r\n> ~~~";
        let mut fragments = Vec::new();
        crate::parse(source, ParseOptions::default(), |event| {
            if let Some(code) = event.code() {
                assert_eq!(code.value, "α\n🦀");
                assert_eq!(code.source_offset(1), None);
                let spans = code.source_fragments(0..code.value.len()).unwrap();
                fragments.extend(spans.into_iter().map(|span| span_text(source, span)));
            }
        });
        assert_eq!(fragments, ["α\r\n", "🦀"]);
    }
}
