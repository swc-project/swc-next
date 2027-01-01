//! Parse Markdown into source-backed events. [`ParseOptions`] selects the
//! grammar and recovery limits. The [`Sink`] independently chooses which
//! syntax events and inline groups it needs.
//!
//! Call [`parse`] with [`events`] for the syntax stream. A reference can
//! resolve to a definition later in the document, even on early exit.
//!
//! ```
//! use std::ops::ControlFlow::{Break, Continue};
//! use swc_next_markdown_parser::{EventKind, ParseOptions, SyntaxKind, events, parse, span_text};
//!
//! let source = "[guide][docs]\n\n[docs]: /start";
//! let target = parse(source, ParseOptions::default(), events(|event| {
//!     if let EventKind::Start(SyntaxKind::Link { .. }) = event.kind {
//!         let entry = event.reference_definition().unwrap();
//!         return Break(span_text(source, entry.definition.destination));
//!     }
//!     Continue(())
//! }));
//! assert_eq!(target, Break("/start"));
//! ```
//!
//! Use [`parse_selected`] for a range of blocks and [`syntax::rewrite`] to
//! check whether an edit could change the surrounding structure.

mod block;
mod code;
mod footnote;
mod inline;
mod inline_store;
mod link;
#[cfg(feature = "mdx")]
mod mdx;
mod options;
mod reference;
mod source;
pub mod syntax;

pub use block::{extent, trim};
pub use code::{CodeSource, CodeSpan, MappedCode};
pub use inline_store::{InlineNodes, InlineStore, InlineText, LinkId};
pub use options::{
    BlockMath, Dialect, Extensions, FrontMatterStyle, InlineMath, Limits, ParseOptions,
    Strikethrough, Syntax,
};
pub use source::{SourceLine, SourceLines, Span, span_text};
pub use swc_next_event_parser::Response;
pub use syntax::event::{
    BlockEvent, Event, EventKind, Sink, TopLevelBlocks, events, parse, parse_selected,
};
pub use syntax::{SyntaxKind, SyntaxPart, SyntaxRole};

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// Why part of the source was left as a recovery region.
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
struct DefinitionIndex<'a> {
    links: Definitions,
    footnotes: HashSet<Cow<'a, str>>,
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

/// The children and separators of a JSX block in MDX.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MdxJsxContent {
    /// Adjacent flow tags and expressions, possibly on separate lines.
    Flow,
    /// Inline text or a gap after a closing or self-closing sibling.
    InlineText,
    /// A space expression, or a gap after an expression, after an opening
    /// tag or before a closing tag.
    /// In MDX flow, only the explicit expression contributes a child.
    SignificantWhitespace,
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
        /// Number of dollar signs in each delimiter.
        width: u32,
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
        parse(
            source,
            options,
            crate::events(|event| {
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
            }),
        );
        assert_eq!(previous as usize, source.len());
        assert!(stack.is_empty());
    }

    fn options(extensions: Extensions) -> ParseOptions {
        ParseOptions {
            syntax: Syntax {
                extensions,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn gfm_with_notes() -> ParseOptions {
        options(Extensions {
            footnotes: true,
            alerts: true,
            description_lists: true,
            ..Extensions::GFM
        })
    }

    #[test]
    fn early_termination() {
        use std::ops::ControlFlow::{self, Break, Continue};

        #[derive(Default)]
        struct FirstEntity {
            last: Option<EventKind>,
            blocks: usize,
            finished: bool,
        }

        impl Sink<ControlFlow<Span>> for FirstEntity {
            const ENTITY_EVENTS: bool = true;

            fn event(&mut self, event: Event<'_>) -> ControlFlow<Span> {
                self.last = Some(event.kind);
                if event.kind == EventKind::Token(SyntaxKind::Entity) {
                    return Break(event.span);
                }
                Continue(())
            }

            fn block(&mut self, _: SourceLines, _: BlockEvent) -> ControlFlow<Span> {
                self.blocks += 1;
                Continue(())
            }

            fn finish(
                &mut self,
                _: SourceLines,
                _: Vec<DefinitionEntry>,
                _: Definitions,
                _: InlineStore,
            ) -> ControlFlow<Span> {
                self.finished = true;
                Continue(())
            }
        }

        let source = "[a](/x&amp;y)\n\nnext";
        let mut sink = FirstEntity::default();
        let result = parse_selected(source, ParseOptions::default(), &mut sink, |_| {
            (0..1).into()
        });
        assert_eq!(result, Break((6..11).into()));
        assert_eq!(sink.last, Some(EventKind::Token(SyntaxKind::Entity)));
        assert_eq!(sink.blocks, 0);
        assert!(!sink.finished);

        let mut sink = FirstEntity::default();
        let result = parse("text", ParseOptions::default(), &mut sink);
        assert_eq!(result, Continue(()));
        assert_eq!(sink.blocks, 1);
        assert!(sink.finished);
    }

    #[test]
    fn events() {
        let markdown = ParseOptions::default();
        let notes = gfm_with_notes();
        for options in [markdown, notes] {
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
            limits: Limits {
                max_nesting: 2,
                ..Default::default()
            },
            ..markdown
        };
        assert_events("> > > nested", nesting);

        let work = ParseOptions {
            limits: Limits {
                max_inline_steps: Some(2),
                ..Default::default()
            },
            ..markdown
        };
        assert_events("αβ**🙂**", work);

        let size = ParseOptions {
            limits: Limits {
                max_input_bytes: Some(2),
                ..Default::default()
            },
            ..markdown
        };
        assert_events("\u{feff}α\r\n", size);
    }

    #[cfg(feature = "mdx")]
    fn mdx_options() -> ParseOptions {
        ParseOptions {
            syntax: Syntax {
                dialect: Dialect::Mdx,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[cfg(feature = "mdx")]
    #[test]
    fn mdx_events() {
        fn destinations(source: &str) -> Vec<&str> {
            let mut destinations = Vec::new();
            parse(
                source,
                mdx_options(),
                crate::events(|event| {
                    if let EventKind::Start(SyntaxKind::Link { .. }) = event.kind {
                        let entry = event.reference_definition().unwrap();
                        destinations.push(span_text(source, entry.definition.destination));
                    }
                }),
            );
            destinations
        }

        let mdx = mdx_options();
        let source = "\u{feff}import A from 'a'\r\n\r\n> <A key={/}/.test(x)}/>\r\n\r\n😀 {/* note */ x * y * z} {/*ok*/}";
        assert_events(source, mdx);
        let mut tokens = Vec::new();
        parse(
            source,
            mdx,
            crate::events(|event| {
                if let EventKind::Token(
                    kind @ (SyntaxKind::MdxEsm
                    | SyntaxKind::MdxJsx
                    | SyntaxKind::MdxExpression
                    | SyntaxKind::MdxComment),
                ) = event.kind
                {
                    tokens.push((kind, span_text(source, event.span)));
                }
            }),
        );
        assert_eq!(
            tokens,
            [
                (SyntaxKind::MdxEsm, "import A from 'a'"),
                (SyntaxKind::MdxJsx, "<A key={/}/.test(x)}/>"),
                (SyntaxKind::MdxExpression, "{/* note */ x * y * z}"),
                (SyntaxKind::MdxComment, "{/*ok*/}"),
            ]
        );

        let source = "[x][id]\n\nexport const note = `first\n\n[id]: /wrong\n`\n\n[id]: /right";
        assert_eq!(destinations(source), ["/right"]);

        let source = "<Foo />\n<Bar>*x* [docs]</Bar>\n\n[docs]: /docs";
        assert_eq!(
            spans(source, mdx, SyntaxKind::MdxJsx),
            ["<Foo />", "<Bar>", "</Bar>"]
        );
        assert_eq!(
            spans(source, mdx, SyntaxKind::Paragraph),
            ["<Bar>*x* [docs]</Bar>"]
        );
        assert_eq!(spans(source, mdx, SyntaxKind::Emphasis), ["*x*"]);
        assert_eq!(destinations(source), ["/docs"]);

        let source = "> <Box>\n> <X\n>   value={x+y} /> </Box>\n> <After/>";
        assert_eq!(
            spans(source, mdx, SyntaxKind::MdxJsx),
            ["<Box>", "<X\n>   value={x+y} /> </Box>", "<After/>"]
        );

        let source = "<Box>\n{\" \"}\n</Box>";
        assert_eq!(spans(source, mdx, SyntaxKind::MdxJsx), ["<Box>", "</Box>"]);
        assert_eq!(spans(source, mdx, SyntaxKind::MdxExpression), ["{\" \"}"]);
    }

    #[cfg(feature = "mdx")]
    #[test]
    fn mdx_paragraphs() {
        let mdx = mdx_options();
        let source = "<Box>\nHello <Icon />\n</Box>";
        assert_eq!(
            spans(source, mdx, SyntaxKind::Paragraph),
            ["Hello <Icon />"]
        );

        let source = "<Box>\n<i>x</i>\n<b>y</b>\n</Box>";
        assert_eq!(
            spans(source, mdx, SyntaxKind::Paragraph),
            ["<i>x</i>\n<b>y</b>"]
        );
        assert_eq!(spans(source, mdx, SyntaxKind::SoftBreak), ["\n"]);

        let source = "<Box>\n<i>x</i>  \n<b>y</b>\n</Box>";
        assert_eq!(spans(source, mdx, SyntaxKind::HardBreak), ["  \n"]);

        let source = "<Box>\n<i>x</i>\n---\n</Box>";
        let heading = SyntaxKind::Heading {
            level: 2,
            setext: true,
        };
        assert_eq!(spans(source, mdx, heading), ["<i>x</i>\n---"]);

        let source = "<Box>\n<i>hello world</i>\n</Box>";
        assert_eq!(spans(source, mdx, SyntaxKind::MdxJsx), [source]);

        let source = "<Icon />\n{count} *items*\n{value} <Badge />";
        assert_eq!(
            spans(source, mdx, SyntaxKind::Paragraph),
            ["{count} *items*"]
        );
        assert_eq!(
            spans(source, mdx, SyntaxKind::MdxExpression),
            ["{count}", "{value} <Badge />"]
        );
    }

    #[cfg(feature = "mdx")]
    #[test]
    fn mdx_inline_jsx() {
        fn tags(source: &str) -> Vec<&str> {
            let mdx = mdx_options();
            assert_events(source, mdx);
            let mut tags = Vec::new();
            parse(
                source,
                mdx,
                crate::events(|event| {
                    if event.kind == EventKind::Token(SyntaxKind::MdxJsx) {
                        tags.push(span_text(source, event.span));
                    }
                }),
            );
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
            parse(
                source,
                mdx_options(),
                crate::events(|event| {
                    if event.kind == EventKind::Token(SyntaxKind::MdxEsm) {
                        modules.push(span_text(source, event.span));
                    }
                }),
            );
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

        let source = "export\tconst x = 1";
        assert!(modules(source).is_empty());

        let source = "  import A from 'a'";
        assert!(modules(source).is_empty());

        let source = "export const x\n\n= 1\n\n# Title";
        assert_eq!(modules(source), ["export const x\n\n= 1"]);

        let source = "export const x = 1,\n\ny = 2\n\n# Title";
        assert_eq!(modules(source), ["export const x = 1,\n\ny = 2"]);

        let source = "export const data = [\n\n  /]/,\n\n  `a\n\nb`\n]\n\n[link](url)";
        assert_eq!(
            modules(source),
            ["export const data = [\n\n  /]/,\n\n  `a\n\nb`\n]"]
        );

        let source = "export {a as b}\n\n/* source */\n\nfrom 'lib'\n\n# Title";
        assert_eq!(
            modules(source),
            ["export {a as b}\n\n/* source */\n\nfrom 'lib'"]
        );

        let source = "import {a as b} from 'lib'\n\nexport {b}\n\nfrom 'docs'";
        assert_events(source, mdx_options());
        assert_eq!(
            modules(source),
            ["import {a as b} from 'lib'", "export {b}"]
        );

        let headings = "# Heading\n".repeat(1024);
        let first = "import a from 'lib'";
        let local = "export {a}";
        let second = "import b from 'pkg'";
        let both = "export {a as c, b}";
        let source = format!("{first}\n\n{headings}\n{local}\n\n{second}\n\n{both}\n\nfrom 'docs'");
        assert_eq!(modules(&source), [first, local, second, both]);

        let source = "import a from 'lib'\n\nexport {a, b}\n\nfrom 'other'";
        assert_eq!(
            modules(source),
            ["import a from 'lib'", "export {a, b}\n\nfrom 'other'"]
        );

        let source = "export const a = 1\n\nexport {a as b}\n\nfrom 'pkg'";
        assert_eq!(
            modules(source),
            ["export const a = 1", "export {a as b}\n\nfrom 'pkg'"]
        );

        let source = "export const {id: a} = data\nexport {\n\n a\n\n as b\n\n}\n\nfrom 'docs'";
        assert_eq!(
            modules(source),
            ["export const {id: a} = data\nexport {\n\n a\n\n as b\n\n}"]
        );

        let source = "export {a as b}\n\nimport a from 'lib'";
        assert_eq!(modules(source), [source]);

        let source = "export {a}\n\n# Title";
        assert_eq!(modules(source), ["export {a}"]);

        let source = "import {\n\n A,\n\n B\n} from 'lib'\n\n{/* prettier-ignore */}";
        assert_eq!(modules(source), ["import {\n\n A,\n\n B\n} from 'lib'"]);
    }

    #[cfg(feature = "mdx")]
    #[test]
    fn mdx_module_work() {
        let mdx = mdx_options();
        let items = "  1,\n\n".repeat(80);
        let module = format!("export const items = [\n{items}]");
        let source = format!("{module}\n\n# Title\n\n[link][id]\n\n[id]: /ok");
        assert_events(&source, mdx);
        assert_eq!(spans(&source, mdx, SyntaxKind::MdxEsm), [module]);
        let output = record::<true, false>(&source, mdx);
        assert!(matches!(
            output.blocks.as_slice(),
            [
                BlockEvent::MdxEsm,
                BlockEvent::Blank,
                BlockEvent::Heading(_),
                BlockEvent::Blank,
                BlockEvent::Paragraph,
                BlockEvent::Blank,
                BlockEvent::Definition(_),
            ]
        ));
        assert!(output.events.iter().any(|e| matches!(
            e,
            EventKind::Start(SyntaxKind::Link {
                reference: Some(_),
                ..
            })
        )));

        let names = (0..40)
            .map(|i| format!("  name{i},\n\n"))
            .collect::<String>();
        let module = format!("import {{\n{names}}} from 'lib'");
        let source = format!("{module}\n\n# Title");
        assert_eq!(spans(&source, mdx, SyntaxKind::MdxEsm), [module]);

        let lines = "  * note\r\n\r\n".repeat(80);
        let module = format!("export const n = 1 /*\r\n{lines}*/");
        let source = format!("{module}\r\n\r\n- item");
        assert_eq!(spans(&source, mdx, SyntaxKind::MdxEsm), [module]);

        // Each '[' may continue an expression at the top level. Here the
        // conditional expression is never completed, even at the last one.
        let accesses = "\n\n[key]".repeat(80);
        let source = format!("export const x = enabled ? data{accesses}\n\n# Next");
        let recovery = SyntaxKind::Recovery(RecoveryReason::EmbeddedWork);
        assert_eq!(spans(&source, mdx, recovery), [source.as_str()]);

        let mut limited = mdx;
        limited.limits.max_input_bytes = Some(64);
        let recovery = SyntaxKind::Recovery(RecoveryReason::InputSize);
        assert_eq!(spans(&source, limited, recovery), [source.as_str()]);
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
        let notes = gfm_with_notes();
        let limited = ParseOptions {
            limits: Limits {
                max_inline_steps: Some(9),
                max_nesting: 2,
                ..Default::default()
            },
            ..notes
        };
        for options in [
            markdown,
            notes,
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
        parse(source, options, &mut sink);
        sink
    }

    fn blocks(source: &str, options: ParseOptions) -> Recording<false, false> {
        record(source, options)
    }

    fn spans(source: &str, options: ParseOptions, kind: SyntaxKind) -> Vec<&str> {
        let mut matches = Vec::new();
        parse(
            source,
            options,
            crate::events(|event| {
                if matches!(event.kind, EventKind::Start(k) | EventKind::Token(k) if k == kind) {
                    matches.push(span_text(source, event.span));
                }
            }),
        );
        matches
    }

    #[test]
    fn extensions() {
        fn check(mut input: ParseOptions) {
            let source = "> a | b\n> --- | ---\n> x | y";
            assert!(spans(source, input, SyntaxKind::Table).is_empty());
            assert!(spans("~x~ ~~y~~", input, SyntaxKind::Delete).is_empty());
            assert!(spans("www.example.org", input, SyntaxKind::Autolink).is_empty());

            input.syntax.extensions = Extensions::GFM;
            assert_eq!(spans(source, input, SyntaxKind::Table).len(), 1);
            assert_eq!(
                spans("~x~ ~~y~~", input, SyntaxKind::Delete),
                ["~x~", "~~y~~"]
            );
            assert_eq!(
                spans("www.example.org", input, SyntaxKind::Autolink),
                ["www.example.org"]
            );
            assert!(spans("[^a]", input, SyntaxKind::FootnoteReference).is_empty());
            assert!(spans("> [!NOTE]\n> text", input, SyntaxKind::Alert).is_empty());

            input.syntax.extensions = Extensions {
                footnotes: true,
                alerts: true,
                description_lists: true,
                ..Default::default()
            };
            assert_eq!(
                spans("[^a]", input, SyntaxKind::FootnoteReference),
                ["[^a]"]
            );
            assert_eq!(
                spans("> [!NOTE]\n> text", input, SyntaxKind::Alert).len(),
                1
            );
            assert_eq!(
                spans("Term\n: definition", input, SyntaxKind::DescriptionList).len(),
                1
            );
            assert!(spans(source, input, SyntaxKind::Table).is_empty());
        }

        check(ParseOptions::default());
        #[cfg(feature = "mdx")]
        check(mdx_options());
    }

    #[test]
    fn gfm() {
        let plain = ParseOptions::default();
        let gfm = options(Extensions::GFM);
        let source = "- [x] task";
        let normal = blocks(source, plain);
        assert!(matches!(
            normal.blocks[1],
            BlockEvent::Item { task: None, .. }
        ));

        let checked = blocks(source, gfm);
        assert!(matches!(
            checked.blocks[1],
            BlockEvent::Item {
                task: Some(Task { checked: true, .. }),
                ..
            }
        ));

        let mut custom = gfm;
        custom.syntax.extensions.strikethrough = Strikethrough::Double;
        custom.syntax.extensions.autolink_literals = false;
        assert_eq!(spans("~x~ ~~y~~", custom, SyntaxKind::Delete), ["~~y~~"]);
        assert_eq!(
            spans(
                "www.example.org <https://example.org>",
                custom,
                SyntaxKind::Autolink
            ),
            ["<https://example.org>"]
        );
    }

    #[test]
    fn description_lists() {
        let notes = gfm_with_notes();
        let source = "Term\n: first\n\n: second\n\noutside";
        assert_eq!(
            spans(source, notes, SyntaxKind::DescriptionList),
            ["Term\n: first\n\n: second"]
        );
        assert_eq!(
            spans(source, notes, SyntaxKind::Description),
            [": first", ": second"]
        );

        let source = "Term\r\n\r\n: first\r\n\r\n    continuation";
        assert_eq!(
            spans(source, notes, SyntaxKind::Description),
            [": first\r\n\r\n    continuation"]
        );

        let source = "Term\n: first\n\n[id]: /url\n\n: text";
        assert_eq!(
            spans(source, notes, SyntaxKind::DescriptionList),
            ["Term\n: first"]
        );
        assert_eq!(
            spans(source, notes, SyntaxKind::LinkDefinition),
            ["[id]: /url"]
        );
    }

    #[test]
    fn alerts() {
        let notes = gfm_with_notes();
        let source = "> [!nOtE]\n> text";
        let output = blocks(source, notes);
        let [
            BlockEvent::Paragraph,
            BlockEvent::Alert { label, children: 1 },
        ] = &output.blocks[..]
        else {
            panic!();
        };
        assert_eq!(span_text(source, *label), "nOtE");

        let source = "> [!TIP]\n>\n> text";
        let output = blocks(source, notes);
        assert!(matches!(
            output.blocks.as_slice(),
            [
                BlockEvent::Blank,
                BlockEvent::Paragraph,
                BlockEvent::Alert { children: 2, .. }
            ]
        ));

        let source = "- > [!CAUTION]\n  > - item";
        assert!(spans(source, notes, SyntaxKind::Blank).is_empty());

        let source = "> [!INFO]\n> text";
        assert_eq!(spans(source, notes, SyntaxKind::Quote), [source]);
    }

    #[test]
    fn container_continuations() {
        let markdown = ParseOptions::default();
        let notes = gfm_with_notes();
        for options in [markdown, notes] {
            let source = "> -\n>\n>     code\noutside";
            assert_eq!(
                spans(source, options, SyntaxKind::Quote),
                ["> -\n>\n>     code"]
            );

            let source = "> -\n>     text\ncontinued";
            assert_eq!(spans(source, options, SyntaxKind::Quote), [source]);

            let source = "> [docs]: /guide\n> ===\ncontinued";
            assert_eq!(spans(source, options, SyntaxKind::Quote), [source]);

            let source = "- [a]:\n  /url\n  [b]: /docs\n  ===\ncontinued";
            assert_eq!(spans(source, options, SyntaxKind::ListItem), [source]);

            let source = "> [docs]: /guide\n> Title\n> ===\noutside";
            assert_eq!(
                spans(source, options, SyntaxKind::Quote),
                ["> [docs]: /guide\n> Title\n> ==="]
            );
        }

        let source = "> - [^a]: text\ncontinued";
        assert_eq!(
            spans(source, notes, SyntaxKind::FootnoteDefinition),
            ["[^a]: text\ncontinued"]
        );

        let source = "> [^a]:\noutside";
        assert_eq!(spans(source, notes, SyntaxKind::Quote), ["> [^a]:"]);
    }

    #[test]
    fn templates_and_wiki_links() {
        let plain = ParseOptions::default();
        let templates = options(Extensions {
            liquid: true,
            ..Default::default()
        });
        let wiki = options(Extensions {
            wiki_links: true,
            ..Default::default()
        });
        let source = "See [[page]] and {{ page.title }}";
        assert!(spans(source, plain, SyntaxKind::Raw).is_empty());
        assert_eq!(
            spans(source, templates, SyntaxKind::Raw),
            ["{{ page.title }}"]
        );
        assert_eq!(spans(source, wiki, SyntaxKind::Raw), ["[[page]]"]);

        let inline = SyntaxKind::Link {
            image: false,
            reference: None,
        };
        let source = "[[guide]](/docs \"Quick start\")";
        assert_eq!(spans(source, wiki, inline), [source]);
        assert_eq!(spans(source, plain, inline), [source]);

        let source = "Type [[ then `]]` to close. See `a` and `b`.";
        assert!(spans(source, wiki, SyntaxKind::Raw).is_empty());
        assert_eq!(
            spans(source, wiki, SyntaxKind::CodeSpan),
            ["`]]`", "`a`", "`b`"]
        );

        let source = "See [[run `cargo`]] here.";
        assert_eq!(spans(source, wiki, SyntaxKind::Raw), ["[[run `cargo`]]"]);

        let source = "[[guide]](not a link)";
        assert_eq!(spans(source, wiki, SyntaxKind::Raw), ["[[guide]]"]);

        let source = "[[a\\]](url)";
        assert_eq!(spans(source, wiki, inline), ["[a\\]](url)"]);

        let source = "> {% assign name = 'Guide' %}";
        assert!(spans(source, plain, SyntaxKind::Raw).is_empty());
        assert_eq!(
            spans(source, templates, SyntaxKind::Raw),
            ["{% assign name = 'Guide' %}"]
        );
    }

    #[cfg(feature = "mdx")]
    #[test]
    fn mdx_extensions() {
        let mut mdx = mdx_options();
        let source = "See $x^{a*b*c}$ and {value}";
        assert!(spans(source, mdx, SyntaxKind::Math { block: false }).is_empty());

        mdx.syntax.extensions.inline_math = InlineMath::SingleOrMore;
        assert_eq!(
            spans(source, mdx, SyntaxKind::Math { block: false }),
            ["$x^{a*b*c}$"]
        );
        assert_eq!(spans(source, mdx, SyntaxKind::MdxExpression), ["{value}"]);

        mdx.syntax.extensions.liquid = true;
        let source = "Use {{ label: '}' }} and {% include page %} next to {value}";
        assert_eq!(
            spans(source, mdx, SyntaxKind::MdxExpression),
            ["{{ label: '}' }}", "{value}"]
        );
        assert_eq!(spans(source, mdx, SyntaxKind::Raw), ["{% include page %}"]);

        let source = "- [ ] label\n      | --- |";
        assert!(spans(source, mdx, SyntaxKind::Table).is_empty());

        mdx.syntax.extensions = Extensions::GFM;
        assert_eq!(spans(source, mdx, SyntaxKind::Cell), ["[ ] label"]);

        let source = "| a |\n    --";
        assert!(spans(source, mdx, SyntaxKind::Table).is_empty());
    }

    #[test]
    fn math_delimiters() {
        let mut options = ParseOptions::default();
        let source = "a $x$ and $$y$$ and $$$x $$ y$$$";
        let inline = SyntaxKind::Math { block: false };
        let block = SyntaxKind::Math { block: true };
        assert!(spans(source, options, inline).is_empty());
        assert!(spans(source, options, block).is_empty());

        options.syntax.extensions.inline_math = InlineMath::DoubleOrMore;
        assert_eq!(spans(source, options, inline), ["$$y$$", "$$$x $$ y$$$"]);
        assert!(spans(source, options, block).is_empty());

        options.syntax.extensions.inline_math = InlineMath::SingleOrMore;
        assert_eq!(
            spans(source, options, inline),
            ["$x$", "$$y$$", "$$$x $$ y$$$"]
        );

        let mut markers = Vec::new();
        parse(
            "see $$$x$$$",
            options,
            crate::events(|event| {
                if event.kind == EventKind::Token(inline) {
                    for part in event.parts(&mut Vec::new()) {
                        markers.push(part.span);
                    }
                }
            }),
        );
        assert_eq!(markers, [Span::from(4..7), Span::from(8..11)]);

        let source = "$$\na\n$$";
        let parsed = blocks(source, options);
        assert!(matches!(parsed.blocks[0], BlockEvent::Paragraph));

        options.syntax.extensions.block_math = BlockMath::Paired;
        assert_eq!(spans(source, options, block), [source]);

        let mixed = "> see $$x$$\n>\n> $$\n> y\n> $$";
        assert_eq!(spans(mixed, options, inline), ["$$x$$"]);
        assert_eq!(spans(mixed, options, block), ["$$\n> y\n> $$"]);

        options.syntax.extensions.inline_math = InlineMath::Off;
        assert!(spans("a $$x$$", options, inline).is_empty());
        assert!(spans("$$ title\nx", options, block).is_empty());

        options.syntax.extensions.block_math = BlockMath::Fenced;
        assert_eq!(spans("$$ title\nx", options, block), ["$$ title\nx"]);
    }

    #[test]
    fn front_matter() {
        fn header(style: FrontMatterStyle, source: &str) -> bool {
            let options = options(Extensions {
                front_matter: style,
                ..Default::default()
            });
            !spans(source, options, SyntaxKind::FrontMatter).is_empty()
        }
        let yaml = "---\na: 1\n...";
        let toml = "+++\na = 1\n+++";
        let tagged = "---json\n{}\n---";
        assert!(!header(FrontMatterStyle::Off, yaml));
        assert!(header(FrontMatterStyle::Yaml, yaml));
        assert!(!header(FrontMatterStyle::Yaml, toml));
        assert!(header(FrontMatterStyle::Toml, toml));
        assert!(!header(FrontMatterStyle::Toml, yaml));
        assert!(header(FrontMatterStyle::YamlAndToml, yaml));
        assert!(header(FrontMatterStyle::YamlAndToml, toml));
        assert!(!header(FrontMatterStyle::YamlAndToml, tagged));
        assert!(header(FrontMatterStyle::Tagged, tagged));
        assert!(header(FrontMatterStyle::Tagged, "---custom-lang\nx\n---"));
        assert!(!header(FrontMatterStyle::Tagged, "--- --\n\ntext\n\n---"));
    }

    #[test]
    fn selected_blocks() {
        let source = "> - before\n\n# [see][id] ##\n\n[id]: /first\n[id]: /second";
        let mut sink = Recording::<true, true>::default();
        parse_selected(source, ParseOptions::default(), &mut sink, |blocks| {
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
        parse_selected(source, ParseOptions::default(), &mut sink, |_| {
            (0..0).into()
        });
        assert!(sink.blocks.is_empty());
        assert_eq!(sink.definitions.lookup("id"), Some(0));
    }

    #[test]
    fn inline_text() {
        fn tokens(source: &str, options: ParseOptions) -> Vec<(SyntaxKind, &str)> {
            let mut tokens = Vec::new();
            parse(
                source,
                options,
                crate::events(|event| {
                    if let EventKind::Token(kind) = event.kind {
                        tokens.push((kind, span_text(source, event.span)));
                    }
                }),
            );
            tokens
        }

        let markdown = ParseOptions::default();
        let result = tokens("a&amp;b", markdown);
        assert_eq!(result, [(SyntaxKind::Text, "a&amp;b")]);

        let result = tokens("[x](/&amp;)", markdown);
        assert_eq!(result, [(SyntaxKind::Text, "x")]);

        let result = tokens("Read file_name.txt", markdown);
        assert_eq!(result, [(SyntaxKind::Text, "Read file_name.txt")]);

        let result = tokens("foo \r\nbar", markdown);
        assert_eq!(
            result,
            [
                (SyntaxKind::Text, "foo"),
                (SyntaxKind::SoftBreak, " \r\n"),
                (SyntaxKind::Text, "bar"),
            ]
        );

        let result = spans("> *foo* \n> bar", markdown, SyntaxKind::Text);
        assert_eq!(result, ["foo", "bar"]);

        let source = "*first* \t   \r\nsecond";
        assert_eq!(spans(source, markdown, SyntaxKind::HardBreak), ["   \r\n"]);
        #[cfg(feature = "mdx")]
        assert_eq!(
            spans(source, mdx_options(), SyntaxKind::SoftBreak),
            ["\r\n"]
        );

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

        let gfm = options(Extensions::GFM);
        let result = tokens("Write to me@example.org", gfm);
        assert_eq!(
            result,
            [
                (SyntaxKind::Text, "Write to "),
                (SyntaxKind::Autolink, "me@example.org")
            ]
        );

        let result = tokens("See www.example.com", gfm);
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
            limits: Limits {
                max_inline_steps: Some(8),
                ..Default::default()
            },
            ..gfm
        };
        let recovery = SyntaxKind::Recovery(RecoveryReason::InlineWork);
        let result = tokens("`cargo test`", limited);
        assert_eq!(result, [(SyntaxKind::Text, "`"), (recovery, "cargo test`")]);

        let result = tokens("``a `b` c``", limited);
        assert_eq!(result, [(SyntaxKind::Text, "``"), (recovery, "a `b` c``")]);

        let result = tokens("``a`b``", limited);
        assert_eq!(result, [(SyntaxKind::CodeSpan, "``a`b``")]);

        let short = ParseOptions {
            limits: Limits {
                max_inline_steps: Some(6),
                ..Default::default()
            },
            ..markdown
        };
        let result = tokens("`中文示例`", short);
        assert_eq!(result, [(SyntaxKind::CodeSpan, "`中文示例`")]);

        // Crossing the threshold for a mixed-width lookahead must not
        // consume work already available for the suffix.
        for limit in 13..=24 {
            let bounded = ParseOptions {
                limits: Limits {
                    max_inline_steps: Some(limit),
                    ..Default::default()
                },
                ..markdown
            };
            let result = tokens("``a`b`` *ok*", bounded);
            assert_eq!(
                result,
                [
                    (SyntaxKind::CodeSpan, "``a`b``"),
                    (SyntaxKind::Text, " "),
                    (SyntaxKind::Text, "ok")
                ]
            );
        }

        let result = tokens("Send mail@example.org", limited);
        assert_eq!(
            result,
            [(SyntaxKind::Text, "Sen"), (recovery, "d mail@example.org")]
        );

        let result = tokens("Résumé 😀`x`", limited);
        assert_eq!(result, [(SyntaxKind::Text, "Résumé 😀"), (recovery, "`x`")]);

        let limited = ParseOptions {
            limits: Limits {
                max_inline_steps: Some(17),
                ..Default::default()
            },
            ..gfm
        };
        let result = tokens("https://a.com/文書", limited);
        assert_eq!(result, [(SyntaxKind::Autolink, "https://a.com/文書")]);

        let result = tokens("https://a.com/文書集", limited);
        assert_eq!(
            result,
            [(SyntaxKind::Text, "h"), (recovery, "ttps://a.com/文書集")]
        );

        // Move the email marker across vector boundaries and stop at the
        // same character boundary when the work limit ends before the email.
        for len in 1..=32 {
            let prefix = format!("{} ", "文".repeat(len));
            let source = format!("{prefix}mail@example.org today");
            let result = tokens(&source, gfm);
            assert_eq!(
                result,
                [
                    (SyntaxKind::Text, prefix.as_str()),
                    (SyntaxKind::Autolink, "mail@example.org"),
                    (SyntaxKind::Text, " today"),
                ]
            );

            let limited = ParseOptions {
                limits: Limits {
                    max_inline_steps: Some(len + 1),
                    ..Default::default()
                },
                ..gfm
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
            limits: Limits {
                max_inline_steps: Some(64),
                ..Default::default()
            },
            ..ParseOptions::default()
        };
        let events = record::<true, false>("x [<? <?](url) <!--hi--> *ok*", limited).events;
        assert!(events.contains(&EventKind::Token(SyntaxKind::InlineHtml)));
        assert!(events.contains(&EventKind::Start(SyntaxKind::Emphasis)));
    }

    #[test]
    fn inline_groups() {
        let options = options(Extensions::GFM);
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
        let markdown = options(Extensions::GFM);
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

        let notes = gfm_with_notes();
        let output = blocks("Term\n: definition", notes);
        assert!(matches!(output.blocks.first(), Some(BlockEvent::Term)));

        let limited = ParseOptions {
            limits: Limits {
                max_nesting: 1,
                ..Default::default()
            },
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
        let mdx = mdx_options();
        let source = "    >     ~~~txt\n    >       body\n    >     ~~~";
        let output = blocks(source, mdx);
        let [BlockEvent::Fence(fence), BlockEvent::Quote(1)] = &output.blocks[..] else {
            panic!()
        };
        assert!(fence.closing.is_some());
        assert_eq!(fence.code.value(source), "  body");

        let source = "export const s = `start\n\n~~~txt\nhidden\n~~~\nend`\n\n~~~js\nx\n~~~";
        let output = blocks(source, mdx);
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
            parse(
                source,
                ParseOptions::default(),
                crate::events(|event| {
                    if let Some(body) = event.code() {
                        code = Some(body.clone());
                    }
                }),
            );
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
        let source = "\u{feff}   * * *  \r\n";
        let mut parts = Vec::new();
        let mut document = String::new();
        let mut markers = Vec::new();
        parse(
            source,
            ParseOptions::default(),
            crate::events(|event| match event.kind {
                EventKind::Start(SyntaxKind::Document) => {
                    document.extend(event.fragments().map(|span| span_text(source, span)));
                }
                EventKind::Token(SyntaxKind::ThematicBreak) => {
                    for part in event.parts(&mut parts) {
                        if part.role == SyntaxRole::Marker {
                            markers.push(span_text(source, part.span));
                        }
                    }
                }
                _ => {}
            }),
        );
        assert_eq!(document, source);
        assert_eq!(markers, ["* * *"]);

        let source = "- first\n- ~~~\n  code\n\n";
        let mut items = Vec::new();
        parse(
            source,
            ParseOptions::default(),
            crate::events(|event| {
                if let EventKind::Start(SyntaxKind::ListItem) = event.kind {
                    items.push((
                        event.lines().len(),
                        event.container_lines().unwrap().count(),
                    ));
                }
            }),
        );
        assert_eq!(items, [(1, 1), (3, 3)]);

        let source = "[see][ID](/fallback)\n\n> [id]: /first\n\n[ID]: /second";
        let mut links = Vec::new();
        crate::parse(
            source,
            ParseOptions::default(),
            crate::events(|event| {
                if let EventKind::Start(SyntaxKind::Link { .. }) = event.kind {
                    let first = event.reference_definition().unwrap();
                    links.push((
                        span_text(source, event.span),
                        span_text(source, first.definition.destination),
                    ));
                }
            }),
        );
        assert_eq!(links, [("[see][ID]", "/first")]);

        let source = "> ~~~ts\r\n> α\r\n> 🦀\r\n> ~~~";
        let mut fragments = Vec::new();
        crate::parse(
            source,
            ParseOptions::default(),
            crate::events(|event| {
                if let Some(code) = event.code() {
                    let code = code.mapped(source);
                    assert_eq!(code.value, "α\n🦀");
                    assert_eq!(code.source_offset(1), None);
                    let spans = code.source_fragments(0..code.value.len()).unwrap();
                    fragments.extend(spans.into_iter().map(|span| span_text(source, span)));
                }
            }),
        );
        assert_eq!(fragments, ["α\r\n", "🦀"]);
    }
}
