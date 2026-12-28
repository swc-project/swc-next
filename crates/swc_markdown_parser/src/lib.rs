//! Parse Markdown with [`parse`] and a closure or [`parse_with`] and a custom [`Sink`].
//! Set [`ParseOptions::dialect`] to `Dialect::Mdx` for MDX input. The `mdx` feature is on by default.
//! The parser buffers block boundaries for forward references and commits one inline group at a time.

mod block;
mod code;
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
pub use code::{CodeSource, CodeSpan, MappedCode};
pub use inline::{delimiter_flanking, emphasis_runs_match};
pub use inline_store::{InlineNodes, InlineStore, InlineText, LinkId};
pub use link::{link_suffix_fields, link_title_end};
pub use reference::character_reference;
pub use syntax::event::{
    BlockEvent, Event, EventKind, Sink, TopLevelBlocks, parse, parse_selected_with, parse_with,
};
pub use syntax::{SyntaxKind, SyntaxPart, SyntaxRole};

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub use source::{SourceLine, SourceLines, Span, span_text};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Dialect {
    #[default]
    Markdown,
    /// Includes alerts, description lists, footnote references, inline math and single-tilde strike.
    Extended,
    /// Markdown with JSX, embedded expressions and module declarations.
    #[cfg(feature = "mdx")]
    Mdx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    pub code: CodeSource,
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
    CodeSpan(CodeSpan),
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
                let code = code.mapped(source);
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
    fn line_endings() {
        // Move mixed line endings across batch boundaries and long lines.
        for len in 0..=256 {
            let text = "a".repeat(len);
            let source = format!("{text}\r\n{text}\rβ\nγ");
            let lines = source::lines(&source);
            assert_eq!(lines.len(), 4);
            assert_eq!(span_text(&source, lines[0].raw), text);
            assert_eq!(span_text(&source, lines[0].ending()), "\r\n");
            assert_eq!(span_text(&source, lines[1].raw), text);
            assert_eq!(span_text(&source, lines[1].ending()), "\r");
            assert_eq!(span_text(&source, lines[2].physical()), "β\n");
            assert_eq!(span_text(&source, lines[3].physical()), "γ");
        }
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

    #[derive(Default)]
    struct Recording<const EVENTS: bool, const GROUPS: bool> {
        events: Vec<EventKind>,
        blocks: Vec<BlockEvent>,
        definitions: Definitions,
        cells: usize,
        groups: Vec<(InlineNodes, Option<Span>)>,
        store: InlineStore,
    }

    impl<const EVENTS: bool, const GROUPS: bool> Sink for Recording<EVENTS, GROUPS> {
        const SYNTAX_EVENTS: bool = EVENTS;
        const INLINE_GROUPS: bool = GROUPS;

        fn event(&mut self, event: Event<'_>) {
            self.events.push(event.kind);
        }

        fn inlines(&mut self, nodes: InlineNodes, cell: Option<&TableCell>) {
            assert!(GROUPS);
            self.groups.push((nodes, cell.map(|c| c.span)));
        }

        fn start_table(&mut self, cells: usize) {
            self.cells += cells;
        }

        fn block(&mut self, _: SourceLines, block: BlockEvent) {
            self.blocks.push(block);
        }

        fn finish(
            &mut self,
            _: SourceLines,
            _: Vec<DefinitionEntry>,
            index: Definitions,
            store: InlineStore,
        ) {
            self.definitions = index;
            self.store = store;
        }
    }

    fn record<const EVENTS: bool, const GROUPS: bool>(
        source: &str,
        options: ParseOptions,
    ) -> Recording<EVENTS, GROUPS> {
        let mut sink = Recording::default();
        parse_with(source, options, &mut sink);
        sink
    }

    fn blocks(source: &str, options: ParseOptions) -> Recording<false, false> {
        record(source, options)
    }

    #[test]
    fn selected_blocks() {
        let source = "> - before\n\n# [see][id] ##\n\n[id]: /first\n[id]: /second";
        let mut sink = Recording::<true, true>::default();
        parse_selected_with(source, ParseOptions::default(), &mut sink, |blocks| {
            let mut roots = blocks.iter();
            assert!(matches!(roots.next(), Some((_, BlockEvent::Quote(_)))));
            let index = blocks
                .iter()
                .position(|(_, kind)| matches!(kind, BlockEvent::Heading(_)))
                .unwrap();
            (index..index + 1).into()
        });
        let [BlockEvent::Heading(heading)] = sink.blocks.as_slice() else {
            panic!()
        };
        assert_eq!(span_text(source, heading.closing.unwrap()), "##");
        assert_eq!(sink.definitions.lookup("id"), Some(0));
        let [(group, None)] = sink.groups.as_slice() else {
            panic!()
        };
        let [link] = sink.store.nodes(*group) else {
            panic!()
        };
        assert!(matches!(link.kind, InlineKind::Link(_)));
        assert_eq!(span_text(source, link.span), "[see][id]");

        let mut sink = Recording::<false, false>::default();
        parse_selected_with(source, ParseOptions::default(), &mut sink, |_| {
            (0..0).into()
        });
        assert!(sink.blocks.is_empty());
        assert_eq!(sink.definitions.lookup("id"), Some(0));
    }

    #[test]
    fn inline_text() {
        fn tokens(source: &str, options: ParseOptions) -> Vec<(SyntaxKind, &str)> {
            let mut tokens = Vec::new();
            parse(source, options, |event| {
                if let EventKind::Token(kind) = event.kind {
                    tokens.push((kind, span_text(source, event.span)));
                }
            });
            tokens
        }

        let markdown = ParseOptions::default();
        let result = tokens("a&amp;b", markdown);
        assert_eq!(result, [(SyntaxKind::Text, "a&amp;b")]);

        let result = tokens("[x](/&amp;)", markdown);
        assert_eq!(result, [(SyntaxKind::Text, "x")]);

        let result = tokens("Read file_name.txt", markdown);
        assert_eq!(result, [(SyntaxKind::Text, "Read file_name.txt")]);

        let result = tokens("> α  \r\n> β\r\n> see `x`", markdown);
        assert_eq!(
            result,
            [
                (SyntaxKind::Text, "α"),
                (SyntaxKind::HardBreak, "  \r\n"),
                (SyntaxKind::Text, "β"),
                (SyntaxKind::SoftBreak, "\r\n"),
                (SyntaxKind::Text, "see "),
                (SyntaxKind::CodeSpan, "`x`"),
            ]
        );

        let result = tokens("Write to me@example.org", markdown);
        assert_eq!(
            result,
            [
                (SyntaxKind::Text, "Write to "),
                (SyntaxKind::Autolink, "me@example.org")
            ]
        );

        let result = tokens("See www.example.com", markdown);
        assert_eq!(
            result,
            [
                (SyntaxKind::Text, "See "),
                (SyntaxKind::Autolink, "www.example.com")
            ]
        );

        let result = tokens("See [`items[0]`](api) and `next`", markdown);
        assert_eq!(
            result,
            [
                (SyntaxKind::Text, "See "),
                (SyntaxKind::CodeSpan, "`items[0]`"),
                (SyntaxKind::Text, " and "),
                (SyntaxKind::CodeSpan, "`next`"),
            ]
        );

        let limited = ParseOptions {
            max_inline_steps: Some(8),
            ..markdown
        };
        let recovery = SyntaxKind::Recovery(RecoveryReason::InlineWork);
        let result = tokens("Send mail@example.org", limited);
        assert_eq!(
            result,
            [(SyntaxKind::Text, "Sen"), (recovery, "d mail@example.org")]
        );

        let result = tokens("Résumé 😀`x`", limited);
        assert_eq!(result, [(SyntaxKind::Text, "Résumé 😀"), (recovery, "`x`")]);

        // Move the email marker across vector boundaries and stop at the
        // same character boundary when the work limit ends before the email.
        for len in 1..=32 {
            let prefix = format!("{} ", "文".repeat(len));
            let source = format!("{prefix}mail@example.org today");
            let result = tokens(&source, markdown);
            assert_eq!(
                result,
                [
                    (SyntaxKind::Text, prefix.as_str()),
                    (SyntaxKind::Autolink, "mail@example.org"),
                    (SyntaxKind::Text, " today"),
                ]
            );

            let limited = ParseOptions {
                max_inline_steps: Some(len + 1),
                ..markdown
            };
            let result = tokens(&source, limited);
            assert_eq!(
                result,
                [
                    (SyntaxKind::Text, prefix.as_str()),
                    (recovery, "mail@example.org today")
                ]
            );
        }
    }

    #[test]
    fn inline_html() {
        let limited = ParseOptions {
            max_inline_steps: Some(64),
            ..ParseOptions::default()
        };
        let events = record::<true, false>("x [<? <?](url) <!--hi--> *ok*", limited).events;
        assert!(events.contains(&EventKind::Token(SyntaxKind::InlineHtml)));
        assert!(events.contains(&EventKind::Start(SyntaxKind::Emphasis)));
    }

    #[test]
    fn inline_groups() {
        let options = ParseOptions::default();
        let source = "# *a*\n\n| b |\n| --- |\n| [c][d] |\n\n[d]: /url";
        let syntax = record::<true, false>(source, options);
        assert!(syntax.groups.is_empty());
        assert!(
            syntax
                .events
                .contains(&EventKind::Start(SyntaxKind::Emphasis))
        );

        let both = record::<true, true>(source, options);
        assert_eq!(both.events, syntax.events);

        let output = record::<false, true>(source, options);
        assert!(output.events.is_empty());
        assert_eq!(output.groups.len(), both.groups.len());

        let [(heading, None), (header, Some(key)), (body, Some(value))] = output.groups[..] else {
            panic!()
        };
        let store = &output.store;
        let InlineKind::Emphasis(children) = store.nodes(heading)[0].kind else {
            panic!()
        };
        assert_eq!(span_text(source, store.nodes(children)[0].span), "a");
        assert_eq!(span_text(source, key), "b");
        assert_eq!(store.nodes(header)[0].span, key);
        assert_eq!(span_text(source, value), "[c][d]");
        let InlineKind::Link(link) = store.nodes(body)[0].kind else {
            panic!()
        };
        assert_eq!(
            span_text(source, store.nodes(store.link(link).children)[0].span),
            "c"
        );
    }

    #[test]
    fn block_parsing() {
        let markdown = ParseOptions::default();
        let source = "[x][d]\n\n[d]: /target";
        let output = blocks(source, markdown);
        assert!(output.events.is_empty());
        assert_eq!(output.definitions.lookup("D"), Some(0));
        assert!(matches!(
            output.blocks.as_slice(),
            [
                BlockEvent::Paragraph,
                BlockEvent::Blank,
                BlockEvent::Definition(_)
            ]
        ));

        let source = "# *Title* ##";
        let output = blocks(source, markdown);
        let [BlockEvent::Heading(heading)] = &output.blocks[..] else {
            panic!()
        };
        assert_eq!(span_text(source, heading.closing.unwrap()), "##");
        assert!(output.events.is_empty());

        let source = "| key |\n| --- |\n| *value* |";
        let output = record::<true, false>(source, markdown);
        let [BlockEvent::Table(table)] = &output.blocks[..] else {
            panic!()
        };
        assert_eq!(output.cells, 2);
        assert_eq!(table.rows().len(), 2);
        assert_eq!(
            output
                .events
                .iter()
                .filter(|e| **e == EventKind::Start(SyntaxKind::Cell))
                .count(),
            2
        );
        assert!(
            output
                .events
                .contains(&EventKind::Start(SyntaxKind::Emphasis))
        );

        let output = blocks(source, markdown);
        assert_eq!(output.cells, 2);
        assert!(matches!(output.blocks.as_slice(), [BlockEvent::Table(_)]));

        let extended = ParseOptions {
            dialect: Dialect::Extended,
            ..markdown
        };
        let output = blocks("Term\n: definition", extended);
        assert!(matches!(output.blocks.first(), Some(BlockEvent::Term)));

        let limited = ParseOptions {
            max_nesting: 1,
            ..markdown
        };
        let output = blocks("> > nested", limited);
        assert!(matches!(
            output.blocks.first(),
            Some(BlockEvent::Recovery(RecoveryReason::Nesting))
        ));

        let output = blocks("- text", limited);
        assert!(matches!(
            output.blocks.as_slice(),
            [
                BlockEvent::Recovery(RecoveryReason::Nesting),
                BlockEvent::Item { children: 1, .. },
                BlockEvent::List { items: 1, .. }
            ]
        ));

        let source = "> ~~~ts\r\n> body\r\n> ~~~";
        let output = blocks(source, markdown);
        let [BlockEvent::Fence(fence), BlockEvent::Quote(1)] = &output.blocks[..] else {
            panic!()
        };
        assert_eq!(span_text(source, fence.lang.unwrap()), "ts");
        assert_eq!(
            span_text(source, fence.code.contiguous_range().unwrap()),
            "body\r\n"
        );
    }

    #[cfg(feature = "mdx")]
    #[test]
    fn mdx_blocks() {
        let source = "export const s = `start\n\n~~~txt\nhidden\n~~~\nend`\n\n~~~js\nx\n~~~";
        let output = blocks(source, mdx_options());
        let [
            BlockEvent::MdxEsm,
            BlockEvent::Blank,
            BlockEvent::Fence(fence),
        ] = &output.blocks[..]
        else {
            panic!()
        };
        assert_eq!(span_text(source, fence.lang.unwrap()), "js");
    }

    #[test]
    fn code_sources() {
        use std::borrow::Cow;

        fn body(source: &str) -> CodeSource {
            let mut code = None;
            parse(source, ParseOptions::default(), |event| {
                if let Some(body) = event.code() {
                    code = Some(body.clone());
                }
            });
            code.unwrap()
        }

        let source = "~~~txt\none\ntwo\n~~~";
        let code = body(source);
        assert!(matches!(code.value(source), Cow::Borrowed("one\ntwo")));
        assert!(matches!(code.document(source), Cow::Borrowed("one\ntwo\n")));

        let source = "~~~\r\none\r\ntwo\r\n~~~";
        let code = body(source);
        assert_eq!(
            span_text(source, code.contiguous_range().unwrap()),
            "one\r\ntwo\r\n"
        );
        assert_eq!(code.value(source), "one\ntwo");
        assert_eq!(code.document(source), "one\ntwo\n");

        let source = "  ~~~\n\tλ\n  ~~~";
        let code = body(source);
        assert!(code.contiguous_range().is_none());
        assert_eq!(code.document(source), "  λ\n");
        assert_eq!(code.mapped(source).source_offset(1), Some(6));

        let source = "~~~\n~~~";
        let code = body(source);
        assert!(code.contiguous_range().is_none());
        assert_eq!(code.document(source), "");
        assert_eq!(code.mapped(source).source_offset(0), Some(4));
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
                let code = code.mapped(source);
                assert_eq!(code.value, "α\n🦀");
                assert_eq!(code.source_offset(1), None);
                let spans = code.source_fragments(0..code.value.len()).unwrap();
                fragments.extend(spans.into_iter().map(|span| span_text(source, span)));
            }
        });
        assert_eq!(fragments, ["α\r\n", "🦀"]);
    }
}
