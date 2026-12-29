//! Block recognition settles container boundaries, line projections, and all definitions.
//! Drive the sink from that plan, committing inlines one paragraph or cell at a time.

use std::{borrow::Borrow, range::Range};

use super::{
    SyntaxKind as K, SyntaxPart, container_lines, covering_lines,
    fields::{
        block_kind, block_parts, definition_leaves, escape_marker, inline_kind, inline_parts,
        link_leaves, row_parts,
    },
    fragments_in,
};
use crate::{
    Block, CodeSource, Definition, DefinitionEntry, DefinitionIndex, Definitions, Fence,
    FrontMatter, Heading, Ignore, Inline, InlineKind, InlineNodes, LinkTarget, MdxJsxContent,
    ParseOptions, RecoveryReason, SourceLine, SourceLines, Span, Table, TableCell, Task, block,
    inline, inline_store::InlineStore, source,
};

#[derive(Clone, Copy)]
enum Origin<'a> {
    Document,
    Block(&'a Block),
    Inline(&'a Inline),
    Row,
    Cell,
    FieldLeaf,
}

impl Origin<'_> {
    fn write_parts(self, context: &Context<'_>, kind: K, span: Span, output: &mut Vec<SyntaxPart>) {
        let source = context.source;
        match self {
            Origin::Block(block) => {
                block_parts(source, block, span, context.options.syntax.dialect, output)
            }
            Origin::Inline(inline) => inline_parts(source, &context.store, inline, kind, output),
            Origin::Row => row_parts(source, span, output),
            Origin::FieldLeaf if kind == K::Escape => output.push(escape_marker(span)),
            _ => {}
        }
    }
}

/// Structural events carry owned data when each block closes. The number of
/// immediate children refers to previously completed blocks, items or entries.
#[derive(Debug)]
pub enum BlockEvent {
    Paragraph,
    Term,
    Heading(Heading),
    ThematicBreak,
    Quote(usize),
    Item {
        span: Span,
        marker: Span,
        task: Option<Task>,
        children: usize,
    },
    List {
        start: Option<u32>,
        items: usize,
    },
    Fence(Box<Fence>),
    IndentedCode(Box<CodeSource>),
    Definition(std::sync::Arc<Definition>),
    Table(Table),
    FrontMatter(FrontMatter),
    Html,
    Ignore(Ignore),
    Blank,
    Alert {
        label: Span,
        children: usize,
    },
    Footnote {
        label: Span,
        children: usize,
    },
    Description {
        marker: Span,
        span: Span,
        children: usize,
    },
    Entry {
        terms: usize,
        descriptions: usize,
    },
    DescriptionList(usize),
    Math {
        opening_end: u32,
        closing: Option<Span>,
        body: Box<[SourceLine]>,
    },
    Liquid {
        opening: Span,
        closing: Span,
    },
    Recovery(RecoveryReason),
    MdxEsm,
    MdxJsx {
        content: MdxJsxContent,
        /// A JSX parent remains open in this Markdown container after this block.
        has_open_parent: bool,
    },
    MdxExpression,
}

/// Completed blocks and definitions are always available. Disable both
/// outputs to skip inline parsing and consume only block data.
pub trait Sink {
    /// Send block and inline syntax to [`Sink::event`] in source order.
    const SYNTAX_EVENTS: bool = true;

    /// Emit [`SyntaxKind::Entity`](crate::SyntaxKind::Entity) tokens for character
    /// references in text, link destinations and titles when [`Sink::SYNTAX_EVENTS`]
    /// is enabled. Retained inline text stays in a single run.
    const ENTITY_EVENTS: bool = false;

    /// Retain inline groups for [`Sink::inlines`] and deliver their storage
    /// to [`Sink::finish`].
    const INLINE_GROUPS: bool = false;

    /// A source-ordered syntax event.
    fn event(&mut self, _event: Event<'_>) {}

    /// Called once with the emitted top-level block count before the first event.
    fn start(&mut self, _blocks: usize) {}

    /// Number of cells in the following table, including the header.
    fn start_table(&mut self, _cells: usize) {}

    /// Final siblings for one paragraph, heading, term or table cell.
    /// Table cells arrive in row order before the table closes. Resolve
    /// the handle with [`InlineStore::nodes`] in [`Sink::finish`].
    fn inlines(&mut self, _nodes: InlineNodes, _cell: Option<&TableCell>) {}

    /// Completed block, after all of its child blocks and inline groups.
    /// Items and descriptions use their own spans within the enclosing list.
    /// They and the grouping [`BlockEvent::Entry`] have no separate line table.
    fn block(&mut self, _lines: SourceLines, _event: BlockEvent) {}

    /// Transfer the source mapping, definitions and any retained inline storage.
    fn finish(
        &mut self,
        _lines: SourceLines,
        _definitions: Vec<DefinitionEntry>,
        _index: Definitions,
        _store: InlineStore,
    ) {
    }
}

impl<F: FnMut(Event<'_>)> Sink for F {
    #[inline]
    fn event(&mut self, event: Event<'_>) {
        self(event);
    }
}

/// Parse Markdown, calling `emit` for each event. Retain kinds and spans across callbacks.
///
/// The closure receives no entity tokens. To receive them, use [`parse_with`]
/// and a custom sink with [`Sink::ENTITY_EVENTS`] enabled.
///
/// # Panics
///
/// Panics before emitting any events if the input exceeds [`u32::MAX`] bytes.
pub fn parse(source: &str, options: ParseOptions, mut emit: impl FnMut(Event<'_>)) {
    parse_with(source, options, &mut emit);
}

/// Parse with a custom [`Sink`]. Block metadata and definitions are buffered for
/// forward references. Unless [`Sink::INLINE_GROUPS`] is set, the parser reuses
/// inline storage after each paragraph, heading, term or cell.
///
/// # Panics
///
/// Panics before emitting any events if the input exceeds [`u32::MAX`] bytes.
pub fn parse_with<S: Sink>(source: &str, options: ParseOptions, sink: &mut S) {
    parse_blocks(source, options, sink, |_| None);
}

/// Top-level blocks in source order, before inline parsing.
/// These are the block recognizer's records. Details found when preparing
/// inline content, such as closing ATX heading markers, are finalized by
/// the time the sink receives [`Sink::block`].
#[derive(Clone, Copy)]
pub struct TopLevelBlocks<'a> {
    chunks: &'a [Vec<Block>],
    last: &'a [Block],
    span: Span,
}

impl<'a> TopLevelBlocks<'a> {
    /// Visit the original extent and type of each top-level block, including blanks.
    pub fn iter(self) -> impl Iterator<Item = (Span, &'a BlockEvent)> + Clone {
        self.chunks
            .iter()
            .map(Vec::as_slice)
            .chain([self.last])
            .flat_map(move |chunk| {
                let mut records = chunk.iter();
                std::iter::from_fn(move || {
                    let block = records.next()?;
                    skip_children(&block.kind, &mut records);
                    let span = match block.kind {
                        BlockEvent::Recovery(RecoveryReason::InputSize) => self.span,
                        _ => block::extent(&block.lines),
                    };
                    Some((span, &block.kind))
                })
            })
    }
}

// A chunk contains complete top-level subtrees in preorder.
fn skip_children(event: &BlockEvent, records: &mut impl Iterator<Item = impl Borrow<Block>>) {
    let mut remaining = event.child_count();
    while remaining != 0 {
        let child = records.next().expect("container child count");
        remaining = remaining - 1 + child.borrow().kind.child_count();
    }
}

impl BlockEvent {
    fn child_count(&self) -> usize {
        match self {
            Self::Quote(n)
            | Self::DescriptionList(n)
            | Self::List { items: n, .. }
            | Self::Item { children: n, .. }
            | Self::Alert { children: n, .. }
            | Self::Footnote { children: n, .. }
            | Self::Description { children: n, .. } => *n,
            Self::Entry {
                terms,
                descriptions,
            } => terms + descriptions,
            _ => 0,
        }
    }
}

/// Emit a contiguous range of complete top-level blocks, using zero-based block
/// indices including blanks. References and source positions still cover the
/// entire input. Only emitted blocks incur inline parsing. The document
/// start and end events still delimit the full source.
///
/// # Panics
///
/// Panics for an invalid block range or an input larger than [`u32::MAX`].
pub fn parse_selected_with<S: Sink>(
    source: &str,
    options: ParseOptions,
    sink: &mut S,
    select: impl FnOnce(TopLevelBlocks<'_>) -> Range<usize>,
) {
    parse_blocks(source, options, sink, |blocks| Some(select(blocks)));
}

fn parse_blocks<S: Sink>(
    source: &str,
    mut options: ParseOptions,
    sink: &mut S,
    select: impl FnOnce(TopLevelBlocks<'_>) -> Option<Range<usize>>,
) {
    let span = source::full_span(source);
    options.limits.max_nesting = options.limits.max_nesting.min(crate::MAX_DEPTH);
    let lines = source::lines(source);
    let mut parser = block::Parser::new(source, &options);
    let blocks = parser.blocks(lines.clone());
    let selection = select(TopLevelBlocks {
        chunks: &parser.chunks,
        last: &parser.records,
        span,
    });
    let count = selection.map_or(blocks, |range| {
        assert!(range.start <= range.end && range.end <= blocks);
        range.end - range.start
    });
    let mut emitter = Emitter {
        cx: Context {
            source,
            options: &options,
            // A single search skips per-token checks on text without ampersands.
            has_ampersand: S::SYNTAX_EVENTS
                && S::ENTITY_EVENTS
                && memchr::memchr(b'&', source.as_bytes()).is_some(),
            index: parser.definition_index,
            definitions: parser.definitions,
            store: if S::INLINE_GROUPS {
                InlineStore::with_capacity(count)
            } else {
                InlineStore::default()
            },
        },
        scratch: inline::Scratch::default(),
        sink,
    };
    emitter.sink.start(count);
    emitter.start(K::Document, span, &lines, Origin::Document);
    let mut index = 0;
    'chunks: for chunk in parser
        .chunks
        .into_iter()
        .chain(std::iter::once(parser.records))
    {
        let mut records = chunk.into_iter();
        while let Some(block) = records.next() {
            if let Some(range) = selection {
                if index == range.end {
                    break 'chunks;
                }
                index += 1;
                if index <= range.start {
                    skip_children(&block.kind, &mut records);
                    continue;
                }
            }
            emitter.block(block, &mut records, &lines);
        }
    }
    emitter.end(K::Document, span);
    let cx = emitter.cx;
    emitter
        .sink
        .finish(lines, cx.definitions, cx.index.links, cx.store);
}

/// Regions include their markers and descendants. Tokens have no children.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    Start(K),
    Token(K),
    End(K),
}

/// A finalized syntax event. The borrowed source mapping is valid during this callback.
#[derive(Clone, Copy)]
pub struct Event<'a> {
    pub kind: EventKind,
    /// The full physical UTF-8 span for a start or token, empty at the end of a region.
    pub span: Span,
    lines: &'a [SourceLine],
    origin: Origin<'a>,
    context: &'a Context<'a>,
}

impl std::fmt::Debug for Event<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Event")
            .field("kind", &self.kind)
            .field("span", &self.span)
            .finish_non_exhaustive()
    }
}

impl<'a> Event<'a> {
    /// Read markers, roles and fields without materializing a syntax tree.
    pub fn parts<'b>(&self, scratch: &'b mut Vec<SyntaxPart>) -> &'b [SyntaxPart] {
        scratch.clear();
        if let EventKind::Start(kind) | EventKind::Token(kind) = self.kind {
            self.origin
                .write_parts(self.context, kind, self.span, scratch);
        }
        scratch
    }

    /// Logical lines covered by this event. Code exposes the guest body.
    pub fn lines(&self) -> &'a [SourceLine] {
        if let Some(code) = self.code() {
            &code.lines
        } else {
            self.surface_lines()
        }
    }

    /// Lines including fence delimiters and excluding outer container prefixes.
    pub fn surface_lines(&self) -> &'a [SourceLine] {
        if matches!(self.origin, Origin::Inline(_))
            || matches!(self.kind, EventKind::Start(K::ListItem | K::Description))
        {
            covering_lines(self.lines, self.span)
        } else {
            self.lines
        }
    }

    /// Original fragments of this event, excluding enclosing prefixes.
    pub fn fragments(&self) -> impl Iterator<Item = Span> + 'a {
        self.fragments_in(self.span)
    }

    /// Original fragments excluding enclosing prefixes. Empty fields retain their offsets.
    pub fn fragments_in(&self, span: impl Into<Span>) -> impl Iterator<Item = Span> + 'a {
        let span = span.into();
        let lines = if self.span.start <= span.start && self.span.end >= span.end {
            self.lines
        } else {
            self.surface_lines()
        };
        fragments_in(lines, span)
    }

    /// Project a quote, alert or list item through its own prefix, including lazy rows.
    pub fn container_lines(&self) -> Option<impl Iterator<Item = SourceLine> + 'a> {
        let EventKind::Start(kind) = self.kind else {
            return None;
        };
        container_lines(
            kind,
            self.lines(),
            self.context.source,
            self.context.options.syntax.dialect,
        )
    }

    /// Code body lines, with optional decoding and source mapping via [`CodeSource`].
    pub fn code(&self) -> Option<&'a CodeSource> {
        let Origin::Block(block) = self.origin else {
            return None;
        };
        match &block.kind {
            BlockEvent::Fence(f) => Some(&f.code),
            BlockEvent::IndentedCode(code) => Some(code),
            _ => None,
        }
    }

    /// First matching definition for a reference link or image, even when it follows the link.
    pub fn reference_definition(&self) -> Option<&'a DefinitionEntry> {
        let Origin::Inline(i) = self.origin else {
            return None;
        };
        let (InlineKind::Link(id) | InlineKind::Image(id)) = i.kind else {
            return None;
        };
        let store = &self.context.store;
        let LinkTarget::Reference { identifier, .. } = store.link(id).target else {
            return None;
        };
        let index = self.context.index.links.get(store.text(identifier))?;
        Some(&self.context.definitions[index])
    }
}

struct Context<'a> {
    source: &'a str,
    options: &'a ParseOptions,
    index: DefinitionIndex<'a>,
    has_ampersand: bool,
    definitions: Vec<DefinitionEntry>,
    store: InlineStore,
}

impl Context<'_> {
    fn options<'s>(&mut self, scratch: &'s mut inline::Scratch) -> inline::Options<'_, 's> {
        inline::Options {
            parse: self.options,
            store: &mut self.store,
            scratch,
            table_cell: false,
            references: &self.index,
        }
    }
}

struct Emitter<'a, 's, S> {
    cx: Context<'a>,
    scratch: inline::Scratch,
    sink: &'s mut S,
}

impl<S: Sink> Emitter<'_, '_, S> {
    const PARSE_INLINES: bool = S::SYNTAX_EVENTS || S::INLINE_GROUPS;

    #[inline]
    fn start(&mut self, kind: K, span: Span, lines: &[SourceLine], origin: Origin<'_>) {
        if S::SYNTAX_EVENTS {
            self.sink.event(Event {
                kind: EventKind::Start(kind),
                span,
                lines,
                origin,
                context: &self.cx,
            });
        }
    }

    #[inline]
    fn end(&mut self, kind: K, span: Span) {
        if S::SYNTAX_EVENTS {
            self.sink.event(end(&self.cx, kind, span));
        }
    }

    fn open(&mut self, block: &Block, lines: &[SourceLine]) -> Option<(K, Span)> {
        if !S::SYNTAX_EVENTS {
            return None;
        }
        let kind = block_kind(block)?;
        let span = match block.kind {
            BlockEvent::Item { span, .. } | BlockEvent::Description { span, .. } => span,
            BlockEvent::Recovery(RecoveryReason::InputSize) => source::full_span(self.cx.source),
            _ => block::extent(lines),
        };
        self.sink.event(Event {
            kind,
            span,
            lines,
            origin: Origin::Block(block),
            context: &self.cx,
        });
        if let BlockEvent::Definition(d) = &block.kind {
            definition_leaves(
                self.cx.source,
                lines,
                d,
                S::ENTITY_EVENTS,
                |kind, span, row| {
                    self.sink.event(field(&self.cx, kind, span, row));
                },
            );
        }
        match kind {
            EventKind::Start(kind) => Some((kind, span)),
            _ => None,
        }
    }

    fn blocks(
        &mut self,
        records: &mut std::vec::IntoIter<Block>,
        count: usize,
        parent: &[SourceLine],
    ) {
        for _ in 0..count {
            self.block(
                records.next().expect("container child count"),
                records,
                parent,
            );
        }
    }

    fn block(
        &mut self,
        mut block: Block,
        records: &mut std::vec::IntoIter<Block>,
        parent: &[SourceLine],
    ) {
        use BlockEvent as B;
        let source = self.cx.source;
        let lines = match block.lines.as_slice() {
            [] => parent,
            lines => lines,
        };
        let atx = match &mut block.kind {
            B::Heading(h) if h.opening().is_some() => Some(atx_body(source, lines[0], h)),
            _ => None,
        };
        let close = self.open(&block, lines);
        match &block.kind {
            B::Paragraph | B::Term if Self::PARSE_INLINES => {
                let group =
                    block::paragraph_inline(source, lines, self.cx.options(&mut self.scratch));
                send_group(self.sink, &mut self.cx, lines, group, None);
            }
            B::Heading(_) if Self::PARSE_INLINES => {
                let options = self.cx.options(&mut self.scratch);
                let group = match atx {
                    Some(line) => inline::parse(source, &[line], options),
                    None => block::paragraph_inline(source, &lines[..lines.len() - 1], options),
                };
                send_group(self.sink, &mut self.cx, lines, group, None);
            }
            B::Table(table) => self.table(lines, table),
            _ => {
                let count = block.kind.child_count();
                if count != 0 {
                    self.blocks(records, count, lines);
                }
            }
        }
        if let Some((kind, span)) = close {
            self.end(kind, span);
        }
        self.sink.block(block.lines, block.kind);
    }

    fn table(&mut self, lines: &[SourceLine], table: &Table) {
        self.sink.start_table(table.cells.len());
        if !Self::PARSE_INLINES {
            return;
        }
        for (i, (line, cells)) in lines[..1]
            .iter()
            .chain(&lines[2..])
            .zip(table.rows())
            .enumerate()
        {
            let row = K::Row { header: i == 0 };
            let lines = std::slice::from_ref(line);
            self.start(row, line.content, lines, Origin::Row);
            for cell in cells {
                self.start(K::Cell, cell.span, lines, Origin::Cell);
                self.cell(line, cell);
                self.end(K::Cell, cell.span);
            }
            self.end(row, line.content);
        }
    }

    fn cell(&mut self, line: &SourceLine, cell: &TableCell) {
        let input = SourceLine {
            content: cell.span,
            virtual_spaces: 0,
            ..*line
        };
        let source = self.cx.source;
        let mut options = self.cx.options(&mut self.scratch);
        options.table_cell = true;
        let group = inline::parse(source, &[input], options);
        send_group(
            self.sink,
            &mut self.cx,
            std::slice::from_ref(line),
            group,
            Some(cell),
        );
    }
}

#[inline]
fn send_group<S: Sink>(
    sink: &mut S,
    cx: &mut Context<'_>,
    lines: &[SourceLine],
    group: &[Inline],
    cell: Option<&TableCell>,
) {
    if S::SYNTAX_EVENTS {
        emit_inlines(sink, cx, lines, group);
    }
    if S::INLINE_GROUPS {
        let nodes = if group.is_empty() {
            InlineNodes::default()
        } else {
            cx.store.append(group)
        };
        sink.inlines(nodes, cell);
    } else {
        cx.store.clear();
    }
}

fn atx_body(source: &str, mut line: SourceLine, heading: &mut Heading) -> SourceLine {
    line.virtual_spaces = 0;
    line.content = block::trim(source, heading.opening.end..line.content.end);
    let value = line.content_text(source);
    let rest = value.trim_end_matches('#');
    if rest.len() != value.len() && (rest.is_empty() || rest.ends_with([' ', '\t'])) {
        let start = line.content.start + rest.len() as u32;
        heading.closing = Some(Span::from(start..line.content.end));
        line.content = block::trim(source, line.content.start..start);
    }
    line
}

fn end<'a>(cx: &'a Context<'_>, kind: K, span: Span) -> Event<'a> {
    Event {
        kind: EventKind::End(kind),
        span: (span.end..span.end).into(),
        lines: &[],
        origin: Origin::FieldLeaf,
        context: cx,
    }
}

fn field<'a>(cx: &'a Context<'_>, kind: K, span: Span, lines: &'a [SourceLine]) -> Event<'a> {
    Event {
        kind: EventKind::Token(kind),
        span,
        lines,
        origin: Origin::FieldLeaf,
        context: cx,
    }
}

#[cold]
fn emit_entities(sink: &mut impl Sink, mut event: Event<'_>, first: usize) {
    let text = crate::span_text(event.context.source, event.span);
    let base = event.span.start;
    let rest = memchr::memchr_iter(b'&', &text.as_bytes()[first + 1..]);
    for offset in std::iter::once(first).chain(rest.map(|at| first + 1 + at)) {
        let Some(width) = crate::reference::length(&text[offset..]) else {
            continue;
        };
        let start = base + offset as u32;
        if event.span.start < start {
            sink.event(Event {
                span: (event.span.start..start).into(),
                ..event
            });
        }
        let end = start + width as u32;
        sink.event(Event {
            kind: EventKind::Token(K::Entity),
            span: (start..end).into(),
            ..event
        });
        event.span.start = end;
    }
    if !event.span.is_empty() {
        sink.event(event);
    }
}

fn emit_inlines<S: Sink>(sink: &mut S, cx: &Context<'_>, lines: &[SourceLine], group: &[Inline]) {
    let store = &cx.store;
    for node in group {
        let kind = inline_kind(store, node);
        let children = match node.kind {
            InlineKind::Emphasis(g) | InlineKind::Strong(g) | InlineKind::Delete(g) => Some(g),
            InlineKind::Link(id) | InlineKind::Image(id) => Some(store.link(id).children),
            _ => None,
        };
        let event = Event {
            kind: if children.is_some() {
                EventKind::Start(kind)
            } else {
                EventKind::Token(kind)
            },
            span: node.span,
            lines,
            origin: Origin::Inline(node),
            context: cx,
        };
        if S::ENTITY_EVENTS
            && cx.has_ampersand
            && kind == K::Text
            && let Some(first) = memchr::memchr(b'&', source::span_bytes(cx.source, node.span))
        {
            emit_entities(sink, event, first);
        } else {
            sink.event(event);
        }
        if let Some(children) = children {
            emit_inlines(sink, cx, lines, store.nodes(children));
            if let InlineKind::Link(id) | InlineKind::Image(id) = node.kind {
                link_leaves(
                    cx.source,
                    lines,
                    store.link(id),
                    S::ENTITY_EVENTS,
                    |kind, span, row| {
                        sink.event(field(cx, kind, span, row));
                    },
                );
            }
            sink.event(end(cx, kind, node.span));
        }
    }
}
