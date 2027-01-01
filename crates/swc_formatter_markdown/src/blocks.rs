use std::range::Range;

use crate::document::{Block, BlockExtension, BlockKind, CodeBlock, Heading};
use swc_next_formatter_core::{LabelId, Writer};
use swc_next_formatter_host::{DispatchOutcome, EmbeddedError, InputKind};
use swc_next_markdown_parser::{
    BlockMath, CodeSource, Dialect, Ignore, Inline, InlineExtension, InlineKind, SourceLine, Span,
    span_text,
    syntax::{
        alert_label, front_matter_opener, html_interrupts_paragraph, interrupts_paragraph,
        is_standalone_html_tag, rewrite::html_interrupts_after_reflow,
    },
};

use self::list::{ItemLayout, ListLayout};
use crate::fences::LiteralLayout;
use crate::inline::starts_with_list_marker;
use crate::{
    BlankPrefix, DeferredBlock, EmbeddedBlock, Formatter, MdxJsxContent, Prefix, ProseWrap,
};

mod list;

#[derive(Clone, Copy)]
pub(super) enum Container<'a> {
    Document {
        keep_front_matter_open: bool,
    },
    Quote {
        per_block_indent: bool,
        quote_end: QuoteEnd,
    },
    Footnote {
        lines: &'a [SourceLine],
        preserve_gaps: bool,
    },
    Item(ItemLayout),
}

impl<'a> Container<'a> {
    // Recover the same physical rows before stripping the footnote margin.
    // The definition marker can occupy a line of its own.
    pub(super) fn footnote_rows(self, rows: &[SourceLine]) -> &'a [SourceLine] {
        let (Self::Footnote { lines, .. }, Some(first)) = (self, rows.first()) else {
            return &[];
        };
        lines
            .iter()
            .position(|line| line.raw.start == first.raw.start)
            .and_then(|i| lines.get(i..i + rows.len()))
            .unwrap_or_default()
    }

    fn continuation_indent(self, first: bool) -> &'static str {
        match self {
            Self::Item(item) if !first => item.continuation_indent(),
            _ => "",
        }
    }

    fn prose_placement(self, first: bool, indent: &str) -> InlinePlacement<'_> {
        match self {
            Self::Document { .. } if first => InlinePlacement::DocumentStart,
            Self::Quote { .. } if first => InlinePlacement::QuoteStart,
            Self::Item(item) if first && indent.is_empty() => {
                InlinePlacement::ListItem(item.opening_bullet())
            }
            _ if indent.is_empty() => InlinePlacement::Body,
            _ => InlinePlacement::Hanging(indent),
        }
    }
}

/// The block's position when its inline content begins.
#[derive(Clone, Copy)]
pub(super) enum InlinePlacement<'a> {
    DocumentStart,
    QuoteStart,
    Body,
    // The first paragraph without a task marker. Only a bullet on the
    // opening line can combine with the text to form a thematic break.
    ListItem(Option<u8>),
    Hanging(&'a str),
    AfterTable(&'a str),
    AfterDefinition { indent: &'a str, blank: bool },
}

impl<'a> InlinePlacement<'a> {
    pub(super) fn hanging_indent(self) -> &'a str {
        match self {
            Self::DocumentStart | Self::QuoteStart | Self::Body | Self::ListItem(_) => "",
            Self::Hanging(indent)
            | Self::AfterTable(indent)
            | Self::AfterDefinition { indent, .. } => indent,
        }
    }

    pub(super) fn bullet(self) -> Option<u8> {
        match self {
            Self::ListItem(bullet) => bullet,
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct BlockLayout {
    list: ListLayout,
    quote_end: QuoteEnd,
    keep_attached: bool,
}

#[derive(Clone, Copy, Default)]
pub(super) enum QuoteEnd {
    #[default]
    None,
    Preserve,
    Separate,
}

fn needs_block_layout(block: &Block, previous: Option<&Block>) -> bool {
    matches!(block.kind, BlockKind::List(_) | BlockKind::BlockQuote(_))
        || matches!(block.kind, BlockKind::Paragraph(_) | BlockKind::Heading(_))
            && previous.is_some_and(|before| matches!(before.kind, BlockKind::Definition(_)))
}

impl Block {
    // List markers and continuation lines must account for the printed form.
    // A mix of spaces and a tab in the opening indent produces a fence.
    fn preserved_indented_code(&self, source: &str) -> Option<&CodeBlock<CodeSource>> {
        let BlockKind::IndentedCode(code) = &self.kind else {
            return None;
        };
        let spelling = span_text(source, self.span());
        (spelling.starts_with("    ") || spelling.starts_with('\t')).then_some(code)
    }
}

// Only an open paragraph can take a line without its quote prefix. Keep an
// existing separator, or supply one when the boundary can disappear.
fn needs_quote_marker(mut blocks: &[Block], end: QuoteEnd) -> bool {
    if matches!(end, QuoteEnd::None) {
        return false;
    }
    let has_marker = blocks
        .last()
        .is_some_and(|b| matches!(b.kind, BlockKind::Blank));
    if !has_marker && matches!(end, QuoteEnd::Preserve) {
        return false;
    }
    while let Some(last) = blocks.iter().rfind(|b| !matches!(b.kind, BlockKind::Blank)) {
        match &last.kind {
            // Leave a new marker to the innermost open quote.
            BlockKind::BlockQuote(children) if has_marker => blocks = children,
            BlockKind::List(list) => {
                let Some(item) = list.items.last() else {
                    return false;
                };
                blocks = &item.blocks;
            }
            BlockKind::Paragraph(_) | BlockKind::Definition(_) => return true,
            // Extensions such as Liquid can be plain text to another renderer.
            BlockKind::Recovery(_) | BlockKind::Extension(_) => return has_marker,
            _ => return false,
        }
    }
    false
}

// Some readers close a container at an omitted prefix and see a type 7
// HTML block. GFM also admits extra type 6 tags inside a paragraph.
// In either interpretation the literal rows can cross siblings, items
// and ancestors. Plan their extent once, before choosing list markers.
#[derive(Default)]
pub(super) struct HtmlRanges {
    rows: Vec<HtmlRange>,
    list_markers: std::collections::HashSet<u32>,
}

pub(super) struct HtmlRange {
    pub(super) span: Span,
    // Start of the block as seen at the opener's actual container margin.
    block_start: u32,
}

struct HtmlScope<'a> {
    blocks: &'a [Block],
    parent: Option<&'a HtmlScope<'a>>,
}

impl HtmlRanges {
    pub(super) fn new(document: &crate::Document<'_>) -> Self {
        let mut ranges = Self::default();
        if document.dialect() == Dialect::Markdown && document.has_html_candidate {
            ranges.collect(document, &document.blocks, None);
        }
        ranges
    }

    fn collect(
        &mut self,
        doc: &crate::Document<'_>,
        blocks: &[Block],
        parent: Option<&HtmlScope<'_>>,
    ) {
        let mut list_start = 0;
        for (index, block) in blocks.iter().enumerate() {
            let scope = HtmlScope {
                blocks: &blocks[index..],
                parent,
            };
            if let BlockKind::List(list) = &block.kind {
                for item in &list.items {
                    self.collect(doc, &item.blocks, Some(&scope));
                }
                if self
                    .rows
                    .last()
                    .is_some_and(|range| range.span.end > block.span().start)
                {
                    // Adjacent lists alternate delimiters. Keep the original
                    // run up to a fixed marker, so no two lists coalesce.
                    self.list_markers.extend(
                        blocks[list_start..=index]
                            .iter()
                            .filter(|b| matches!(b.kind, BlockKind::List(_)))
                            .map(|b| b.span().start),
                    );
                    list_start = index + 1;
                }
                continue;
            }
            if matches!(block.kind, BlockKind::Blank) {
                continue;
            }
            list_start = index + 1;
            match &block.kind {
                BlockKind::BlockQuote(children)
                | BlockKind::Extension(
                    BlockExtension::Alert {
                        blocks: children, ..
                    }
                    | BlockExtension::Footnote {
                        blocks: children, ..
                    },
                ) => self.collect(doc, children, Some(&scope)),
                BlockKind::Extension(BlockExtension::DescriptionList { entries }) => {
                    for entry in entries {
                        self.collect(doc, &entry.terms, Some(&scope));
                        for description in &entry.descriptions {
                            self.collect(doc, &description.blocks, Some(&scope));
                        }
                    }
                }
                _ => {
                    if let Some(opening) = Self::opening(doc, block) {
                        self.collect_rows(doc, opening, &scope);
                    }
                }
            }
        }
    }

    fn opening(doc: &crate::Document<'_>, block: &Block) -> Option<SourceLine> {
        match &block.kind {
            BlockKind::Html => block.lines.first().filter(|line| line.lazy),
            BlockKind::Paragraph(_) => block.lines.iter().find(|line| {
                let text = doc.text(line.content).trim_start_matches([' ', '\t']);
                // After leading definitions some readers start a new
                // block, while others resume the original paragraph.
                text.starts_with('<')
                    && line.indent(doc.source) < 4
                    && (line.raw.start == block.lines[0].raw.start && is_standalone_html_tag(text)
                        || html_interrupts_after_reflow(text) && !html_interrupts_paragraph(text))
            }),
            _ => None,
        }
        .copied()
    }

    fn collect_rows(
        &mut self,
        doc: &crate::Document<'_>,
        opening: SourceLine,
        mut scope: &HtmlScope<'_>,
    ) {
        let start = opening.raw.start;
        if self
            .rows
            .last()
            .is_some_and(|range| range.span.end >= start)
        {
            return;
        }
        // A lazy line is missing at least one container prefix. Use the
        // nearest projection that actually owns the opening tag. Its lines
        // already account for nested quote markers, list padding and tabs.
        let first = loop {
            let lines = &scope.blocks[0].lines;
            let index = lines.partition_point(|line| line.raw.start < start);
            if lines.get(index).is_some_and(|line| !line.lazy) {
                break &lines[index + 1..];
            }
            let Some(parent) = scope.parent else { return };
            scope = parent;
        };
        let mut end = opening.raw.end;
        let tail = scope.blocks[1..].iter().map(|block| &block.lines[..]);
        'blocks: for lines in std::iter::once(first).chain(tail) {
            let mut after_blank = false;
            for &line in lines {
                if line.lazy {
                    break 'blocks;
                }
                if doc.text(line.content).trim_matches([' ', '\t']).is_empty() {
                    after_blank = true;
                    continue;
                }
                // When HTML consumes a list marker, a continuation after
                // a blank can be indented code at the outer margin.
                if after_blank && line.indent(doc.source) < 4 {
                    break 'blocks;
                }
                end = line.raw.end;
            }
            if after_blank {
                break;
            }
        }
        self.rows.push(HtmlRange {
            span: (start..end).into(),
            block_start: scope.blocks[0].span().start,
        });
    }

    pub(super) fn overlap(&self, span: Span) -> Option<&HtmlRange> {
        let index = self
            .rows
            .partition_point(|range| range.span.end <= span.start);
        self.rows
            .get(index)
            .filter(|range| range.span.start < span.end)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    fn contains_start(&self, block: &Block) -> bool {
        !self.is_empty() && self.contains(block.span().start)
    }

    fn contains(&self, offset: u32) -> bool {
        let index = self.rows.partition_point(|range| range.span.end < offset);
        self.rows
            .get(index)
            .is_some_and(|range| range.span.start <= offset)
    }

    // A block or item can lose its opening marker to HTML even when
    // ordinary prose resumes before the end. Conversely, HTML confined to
    // the item's own margin cannot interrupt the surrounding list.
    fn interrupts(&self, span: Span) -> bool {
        self.overlap(span)
            .is_some_and(|range| range.block_start <= span.start)
    }
}

impl<'a> Formatter<'a, '_, '_> {
    fn quote_end_before(&self, next: &Block, selected: bool) -> QuoteEnd {
        match &next.kind {
            // An interrupted pair may span this boundary. Reflow on either
            // side can remove the interrupt or expose a new closer.
            BlockKind::Paragraph(_) => QuoteEnd::Separate,
            // Setext headings and tables start with ordinary paragraph text.
            BlockKind::Heading(heading) if heading.opening().is_some() => QuoteEnd::None,
            BlockKind::Html
                if next.lines.first().is_some_and(|line| {
                    html_interrupts_paragraph(
                        self.text(line.content).trim_start_matches([' ', '\t']),
                    )
                }) =>
            {
                QuoteEnd::None
            }
            BlockKind::IndentedCode(_)
                if selected && next.preserved_indented_code(self.document.source).is_none() =>
            {
                QuoteEnd::None
            }
            BlockKind::List(_)
            | BlockKind::BlockQuote(_)
            | BlockKind::Fence(_)
            | BlockKind::ThematicBreak
            | BlockKind::Ignore(_) => QuoteEnd::None,
            _ => QuoteEnd::Preserve,
        }
    }

    fn block_layout(
        &self,
        blocks: &[Block],
        window: Range<usize>,
        previous: Option<&Block>,
        container: Container<'_>,
        alternate: bool,
        ignored: bool,
    ) -> BlockLayout {
        let index = window.start;
        let block = &blocks[index];
        if matches!(block.kind, BlockKind::Paragraph(_) | BlockKind::Heading(_)) {
            // An attached paragraph cannot start a new term. Separating it
            // from its definition can admit a marker across a blank line,
            // even if the marker is outside a selected range.
            let keep_attached = match &block.kind {
                // Adjacent definitions share the Setext paragraph's range.
                BlockKind::Heading(heading) => {
                    heading.opening().is_none()
                        && (self.setext_needs_definition(block, heading)
                            || matches!(&blocks[..index], [.., before, _] if matches!(before.kind, BlockKind::Definition(_))))
                }
                _ => {
                    self.document.syntax().extensions.description_lists
                        && blocks[index + 1..]
                            .iter()
                            .find(|b| !matches!(b.kind, BlockKind::Blank))
                            .and_then(|b| b.lines.first())
                            .is_some_and(|line| line.has_description_marker(self.document.source))
                }
            };
            return BlockLayout {
                keep_attached,
                ..BlockLayout::default()
            };
        }
        // With no intervening blank, a marker-only line can be the sole
        // barrier to lazy continuation. Pass the boundary down the final
        // container chain so the quote prints it at its actual indentation.
        let quote_end = match blocks.get(index + 1) {
            Some(next) if matches!(next.kind, BlockKind::Blank) => QuoteEnd::None,
            Some(next) => {
                // A range edit doesn't own the following separator or paragraph.
                let selected = index + 1 < window.end;
                if selected && self.needs_blank_line(block, next, container, false) {
                    QuoteEnd::None
                } else {
                    self.quote_end_before(next, selected)
                }
            }
            None => match container {
                Container::Quote { quote_end, .. } => quote_end,
                Container::Item(item) => item.quote_end,
                _ => QuoteEnd::None,
            },
        };
        let list = self.list_layout(blocks, window, previous, container, alternate, ignored);
        BlockLayout {
            list,
            quote_end,
            ..BlockLayout::default()
        }
    }

    pub(super) fn blocks(
        &mut self,
        blocks: &[Block],
        container: Container<'_>,
        writer: &mut Writer<'a>,
    ) -> Result<bool, EmbeddedError> {
        self.write_blocks(blocks, (0..blocks.len()).into(), None, container, writer)
    }

    pub(super) fn block_window(
        &mut self,
        blocks: &[Block],
        window: Range<usize>,
        starts_with_front_matter: bool,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        // Selection starts on a printable top-level block. Its untouched predecessor
        // affects layout, but the gap between them belongs to the original source.
        let index = window.start;
        let first = &blocks[index];
        let before = blocks[..index]
            .iter()
            .rfind(|block| !matches!(block.kind, BlockKind::Blank));

        // A normalized divider must not close an untouched front-matter opener.
        let keep_front_matter_open = index != 0
            && !starts_with_front_matter
            && self.document.lines.first().is_some_and(|line| {
                matches!(
                    front_matter_opener(
                        self.text(line.content),
                        self.document.syntax().extensions.front_matter
                    ),
                    Some(("---", _))
                )
            });
        let container = Container::Document {
            keep_front_matter_open,
        };
        let layout = if needs_block_layout(first, before) {
            let alternate = before.is_some_and(|block| match &block.kind {
                BlockKind::List(list) => list
                    .items
                    .first()
                    .is_some_and(|item| self.text(item.marker).ends_with(['*', ')'])),
                _ => false,
            });
            self.block_layout(blocks, window, before, container, alternate, false)
        } else {
            BlockLayout::default()
        };
        if self.html.contains_start(first) {
            self.html_block(first, &layout, writer)?;
        } else if matches!(first.kind, BlockKind::ThematicBreak)
            && before.is_some_and(|before| {
                matches!(before.kind, BlockKind::Paragraph(_))
                    && !has_blank_line(self.text(before.span().end..first.span().start))
            })
        {
            // The untouched paragraph would absorb dashes as a Setext underline.
            writer.text("***");
        } else {
            self.present_block(first, container, before, &layout, writer)?;
        }
        self.write_blocks(
            blocks,
            (index + 1..window.end).into(),
            Some((first, layout.list.alternate_marker)),
            container,
            writer,
        )?;
        Ok(())
    }

    fn write_blocks<'b>(
        &mut self,
        blocks: &'b [Block],
        window: Range<usize>,
        preceding: Option<(&'b Block, bool)>,
        mut container: Container<'_>,
        writer: &mut Writer<'a>,
    ) -> Result<bool, EmbeddedError> {
        let mut index = window.start;
        let selected = &blocks[..window.end];
        let (mut previous, mut alternate_list) = match preceding {
            Some((block, alternate)) => (Some(block), alternate),
            None => (None, false),
        };
        let mut quote_prefix = "";
        let mut ignore_next = false;
        let mut can_close_ignore = matches!(container, Container::Document { .. });
        let plain_layout = BlockLayout::default();

        while let Some(block) = selected.get(index) {
            if matches!(block.kind, BlockKind::Blank) {
                index += 1;
                continue;
            }

            let nested;
            let layout = if needs_block_layout(block, previous) {
                nested = self.block_layout(
                    blocks,
                    (index..window.end).into(),
                    previous,
                    container,
                    alternate_list,
                    ignore_next,
                );
                &nested
            } else {
                &plain_layout
            };
            alternate_list = layout.list.alternate_marker;
            if matches!(
                container,
                Container::Quote {
                    per_block_indent: true,
                    ..
                }
            ) {
                // Keep the sibling code on the same quote margin as its list.
                if quote_prefix.is_empty()
                    || block
                        .preserved_indented_code(self.document.source)
                        .is_none()
                {
                    quote_prefix = self.quote_prefix(block, layout.list.minimum_indent);
                }
            }
            if self.html.contains_start(block) {
                if let Some(before) = previous {
                    // The gap can contain literal quote markers or list padding.
                    writer.literal_text(self.text(before.span().end..block.span().start));
                }
                self.html_block(block, layout, writer)?;
                previous = Some(block);
                index += 1;
                continue;
            }
            if let Some(before) = previous {
                let blank = !self.html.is_empty() && self.html.interrupts(before.span())
                    || self.needs_blank_line(before, block, container, ignore_next);
                if blank && let Container::Item(item) = &mut container {
                    item.needs_loose_separator = false;
                }
                // Liquid is ordinary paragraph text to Markdown renderers.
                // Keep a hard break that falls on this block boundary.
                if !blank
                    && matches!(before.kind, BlockKind::Paragraph(_))
                    && matches!(
                        block.kind,
                        BlockKind::Extension(BlockExtension::Liquid { .. })
                    )
                    && self.text(before.span()).ends_with("  ")
                {
                    writer.text("  ");
                }
                let empty_separator = if let Container::Footnote { lines, .. } = &mut container {
                    advance_footnote(lines, before, block)
                } else {
                    false
                };
                writer.literal_line_with_indent();
                if blank {
                    if let Some(marker) = quote_prefix.strip_suffix(' ') {
                        writer.text(marker);
                    }
                    // A quote marker alone and a full footnote indent can put
                    // the next block on different sides of the definition.
                    if empty_separator && matches!(self.blank_prefix, BlankPrefix::QuotedFootnote) {
                        writer.hard_line();
                    } else {
                        self.blank_line(writer);
                    }
                }
            }

            if !ignore_next
                && matches!(block.kind, BlockKind::Ignore(Ignore::Start))
                && can_close_ignore
            {
                if let Some(end) = blocks[index + 1..]
                    .iter()
                    .position(|block| matches!(block.kind, BlockKind::Ignore(Ignore::End)))
                {
                    let last = index + 1 + end;
                    write_borrowed_lines(
                        writer,
                        self.text(block.span().start..blocks[last].span().end),
                    );
                    previous = Some(&blocks[last]);
                    index = last + 1;
                    continue;
                }
                // Later openers share this suffix, which contains no closer.
                can_close_ignore = false;
            }
            if ignore_next {
                writer.text(quote_prefix);
                self.aligned(Prefix::Quote(quote_prefix), writer, |formatter, writer| {
                    formatter.raw_block(block, container, writer);
                    if matches!(container, Container::Quote { .. })
                        && formatter.prose_wrap == ProseWrap::Always
                        && matches!(block.kind, BlockKind::List(_))
                        && matches!(&blocks[index + 1..], [last] if matches!(last.kind, BlockKind::Blank))
                    {
                        writer.hard_line();
                        writer.trim();
                    }
                });
            } else if quote_prefix.is_empty() {
                self.present_block(block, container, previous, layout, writer)?;
            } else {
                writer.text(quote_prefix);
                self.aligned(Prefix::Quote(quote_prefix), writer, |formatter, writer| {
                    formatter.present_block(block, container, previous, layout, writer)
                })?;
            }
            ignore_next = !ignore_next && matches!(block.kind, BlockKind::Ignore(Ignore::Next));
            previous = Some(block);
            index += 1;
        }
        Ok(previous.is_some())
    }

    fn present_block(
        &mut self,
        block: &Block,
        container: Container<'_>,
        previous: Option<&Block>,
        layout: &BlockLayout,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let mut write = |writer: &mut Writer<'a>| match container {
            Container::Item(item) => {
                if let list::Continuation::Hanging(hanging) = item.continuation
                    && previous.is_some()
                {
                    let (content, ()) = writer.record_with_value(|w| {
                        self.block(block, container, previous, layout, "", w)
                    })?;
                    return self.hanging_block(writer, hanging, content);
                }
                let (opening, alignment) =
                    item.block_prefix(block, self.document.source, previous.is_none());
                writer.text(opening);
                self.aligned(
                    Prefix::Columns(alignment.len()),
                    writer,
                    |formatter, writer| {
                        formatter.block(block, container, previous, layout, alignment, writer)
                    },
                )
            }
            Container::Footnote {
                lines,
                preserve_gaps: false,
            } if previous.is_none() => {
                // The marker consumes leading spaces. Keep an indented code
                // block or a raw MDX opening on its own line.
                let must_break = matches!(block.kind, BlockKind::IndentedCode(_))
                    || self.document.dialect() == Dialect::Mdx
                        && block.lines[0].raw.start != lines[0].raw.start
                        && (list::prints_verbatim(&block.kind)
                            || matches!(
                                block.kind,
                                BlockKind::Extension(BlockExtension::MdxJsx { .. })
                            ));
                writer.group(must_break, |writer| {
                    writer.soft_line();
                    self.block(block, container, previous, layout, "", writer)
                })
            }
            _ => self.block(block, container, previous, layout, "", writer),
        };
        // Literal lines in JSX attributes need the container prefix, without
        // the extra hanging indent of a later block in a list item. Keep the
        // root outside the label so deferred guests inherit the same margin.
        if !matches!(container, Container::Document { .. })
            && matches!(
                block.kind,
                BlockKind::Extension(BlockExtension::MdxJsx { .. })
            )
        {
            writer.mark_as_root(write)
        } else {
            write(writer)
        }
    }

    #[inline(always)]
    fn block(
        &mut self,
        block: &Block,
        container: Container<'_>,
        previous: Option<&Block>,
        layout: &BlockLayout,
        alignment: &str,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        // List alternatives share blocks whose contents do not depend on
        // the enclosing item's spacing. Dispatch each guest only once.
        const ALL_WIDTHS: std::ops::RangeInclusive<u8> =
            0..=swc_next_formatter_core::IndentWidth::MAX;
        let shared = self.tab_widths != ALL_WIDTHS
            && match &block.kind {
                BlockKind::Fence(_)
                | BlockKind::Extension(
                    BlockExtension::MdxEsm
                    | BlockExtension::MdxJsx {
                        content: MdxJsxContent::Flow | MdxJsxContent::InlineText,
                        ..
                    },
                ) => true,
                BlockKind::Paragraph(_) | BlockKind::Heading(_) => {
                    alignment.is_empty() && !self.text(block.span()).contains('\t')
                }
                BlockKind::List(list) => {
                    layout.list.fixed_bullets(list) && !self.text(block.span()).contains('\t')
                }
                _ => false,
            };
        if !shared {
            return self.block_contents(block, container, previous, layout, alignment, writer);
        }
        let start = block.span().start;
        if let Some(&fragment) = self.shared_blocks.get(&start) {
            writer.write_fragment(fragment);
            return Ok(());
        }
        // Record a fixed list as one unit without caching each child.
        let widths = std::mem::replace(&mut self.tab_widths, ALL_WIDTHS);
        let recorded = writer.record_with_value(|writer| {
            self.block_contents(block, container, previous, layout, alignment, writer)
        });
        self.tab_widths = widths;
        let (fragment, ()) = recorded?;
        self.shared_blocks.insert(start, fragment);
        writer.write_fragment(fragment);
        Ok(())
    }

    fn paragraph_wrap(
        &self,
        block: &Block,
        previous: Option<&Block>,
        nodes: &[Inline],
    ) -> ProseWrap {
        let wrap = self.prose_wrap;
        if wrap == ProseWrap::Preserve || block.lines.len() == 1 {
            return wrap;
        }
        // A simple text element or prose around a self-closing tag can
        // join the preceding JSX block once the paragraph fits on a line.
        if let Some(before) = previous
            && let BlockKind::Extension(BlockExtension::MdxJsx {
                has_open_parent, ..
            }) = before.kind
            && !has_blank_line(self.text(before.span().end..block.span().start))
        {
            let jsx =
                |node: &Inline| matches!(node.kind, InlineKind::Extension(InlineExtension::MdxJsx));
            let leading_jsx = nodes.first().is_some_and(jsx);
            if (has_open_parent || leading_jsx)
                && nodes.iter().filter(|node| jsx(node)).any(|node| {
                    let tag = self.text(node.span);
                    has_open_parent && tag.ends_with("/>")
                        || leading_jsx
                            && node.span.start >= block.lines[0].content.end
                            && tag.starts_with("</")
                })
            {
                return ProseWrap::Preserve;
            }
        }
        wrap
    }

    fn block_contents(
        &mut self,
        block: &Block,
        container: Container<'_>,
        previous: Option<&Block>,
        layout: &BlockLayout,
        alignment: &str,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        // Between blocks a tab can be normalized as a separator. Within
        // a block it can be literal text. Keep the enclosing list or quote
        // indent, and replay just this block's original footnote margin.
        if let [_, rest @ ..] = container.footnote_rows(&block.lines)
            && rest.iter().any(|&line| self.irregular_footnote_blank(line))
        {
            self.footnote_source(&block.lines[..1], writer);
            writer.dedent(|writer| {
                writer.literal_line_with_indent();
                self.footnote_source(rest, writer);
            });
            return Ok(());
        }
        let first = previous.is_none();
        let prose_placement = |nodes: &[Inline]| {
            if let Some(before) = previous
                && matches!(before.kind, BlockKind::Definition(_))
                && !has_blank_line(self.text(before.span().end..block.span().start))
            {
                // The printed continuation lines can expose more openers.
                // Let the inline layout make the final separator decision.
                let html = nodes
                    .first()
                    .is_some_and(|first| matches!(first.kind, InlineKind::Html));
                let tight = matches!(container, Container::Item(ItemLayout { loose: false, .. }));
                InlinePlacement::AfterDefinition {
                    indent: alignment,
                    blank: !html && !tight && !layout.keep_attached,
                }
            } else if let Some(before) = previous
                && matches!(before.kind, BlockKind::Table(_))
                && !self.needs_blank_line(before, block, container, false)
            {
                InlinePlacement::AfterTable(alignment)
            } else {
                container.prose_placement(first, alignment)
            }
        };
        match &block.kind {
            BlockKind::Paragraph(inlines) => {
                let nodes = self.document.inlines(*inlines);
                // Restoring the container prefix makes a lazy colon marker
                // eligible for the preceding term, even across a blank row.
                if previous.is_some_and(|before| {
                    matches!(
                        before.kind,
                        BlockKind::Extension(BlockExtension::DescriptionList { .. })
                    )
                }) && block.lines[0].has_description_marker(self.document.source)
                {
                    writer.text("\\");
                }
                let placement = prose_placement(nodes);
                let wrap = self.paragraph_wrap(block, previous, nodes);
                self.inlines(block, nodes, wrap, placement, writer);
            }
            BlockKind::Heading(heading) => self.heading(
                block,
                heading,
                if heading.opening().is_none() {
                    prose_placement(self.document.inlines(heading.children))
                } else {
                    container.prose_placement(false, alignment)
                },
                writer,
            ),
            BlockKind::ThematicBreak => {
                let follows_paragraph =
                    previous.is_some_and(|block| matches!(block.kind, BlockKind::Paragraph(_)));
                let follows_liquid = previous.is_some_and(|before| {
                    matches!(
                        before.kind,
                        BlockKind::Extension(BlockExtension::Liquid { .. })
                    ) && !has_blank_line(self.text(before.span().end..block.span().start))
                });
                writer.text(match container {
                    Container::Document {
                        keep_front_matter_open,
                    } if first || keep_front_matter_open => "***",
                    Container::Item(ItemLayout {
                        alternate_marker: false,
                        ..
                    }) => "***",
                    // Dashes after a paragraph in a tight item would form a Setext heading.
                    Container::Item(ItemLayout { loose: false, .. }) if follows_paragraph => "***",
                    // Avoid creating a Setext underline after Liquid, but keep
                    // one the author already wrote for plain Markdown readers.
                    _ if follows_liquid
                        && !self.text(block.span()).trim().bytes().all(|b| b == b'-') =>
                    {
                        "***"
                    }
                    _ => "---",
                });
            }
            BlockKind::BlockQuote(children) => {
                if let Some(first) = children
                    .iter()
                    .find(|block| !matches!(block.kind, BlockKind::Blank))
                {
                    let syntax = self.document.syntax();
                    // A leading empty quote line prevents a literal alert label from being consumed.
                    if syntax.extensions.alerts && self.starts_with_alert_label(first) {
                        writer.text(">");
                        writer.hard_line();
                    }
                    let per_block_indent = syntax.extensions.block_math == BlockMath::Paired
                        && self.text(block.span()).contains('\t')
                        && self.text(block.span()).contains("$$")
                        && self.needs_variable_quote_indent(children);
                    let prefix = if per_block_indent { "" } else { "> " };
                    let quote = Container::Quote {
                        per_block_indent,
                        quote_end: layout.quote_end,
                    };
                    writer.text(prefix);
                    self.aligned(Prefix::Quote(prefix), writer, |formatter, writer| {
                        formatter.blocks(children, quote, writer)
                    })?;
                    let literal_marker = children.last().is_some_and(|last| {
                        matches!(last.kind, BlockKind::Blank) && self.html.contains(last.span().end)
                    });
                    if literal_marker || needs_quote_marker(children, layout.quote_end) {
                        writer.hard_line();
                        writer.text(">");
                    }
                } else {
                    writer.text(">");
                }
            }
            BlockKind::List(list) => self.list(list, *layout, alignment.len(), writer)?,
            BlockKind::Fence(fence) => self.fence(block, fence, container, writer)?,
            BlockKind::IndentedCode(code) => {
                if block
                    .preserved_indented_code(self.document.source)
                    .is_some()
                {
                    let bullet = container.prose_placement(first, alignment).bullet();
                    self.indented_code(code, bullet, writer);
                } else {
                    self.unlabelled_fence(code, writer);
                }
            }
            BlockKind::Definition(definition) => {
                self.definition(block, definition, alignment, writer)
            }
            BlockKind::Table(table) => self.table(block, table, writer),
            BlockKind::Extension(BlockExtension::Liquid { opening, .. })
                if matches!(container, Container::Item(_)) =>
            {
                // The item supplies the opening column. Keep all whitespace
                // inside the tag relative to the item's content margin.
                let span = opening.start..block.span().end;
                write_source_lines(writer, &block.logical_text(self.document.source, span));
            }
            BlockKind::Extension(BlockExtension::Footnote { label, blocks }) => {
                self.footnote(
                    *label,
                    blocks,
                    &block.lines,
                    container.continuation_indent(first),
                    matches!(container, Container::Item(_)),
                    writer,
                )?;
            }
            BlockKind::Extension(BlockExtension::Math { body, .. }) => {
                self.block_math(
                    block,
                    block.math_meta(self.document.source),
                    body,
                    container.continuation_indent(first),
                    writer,
                );
            }
            BlockKind::Extension(BlockExtension::MdxEsm) => {
                self.mdx(block, container, previous, "mdx-esm", writer)?;
            }
            BlockKind::Extension(BlockExtension::MdxJsx { content, .. }) => match content {
                MdxJsxContent::Flow => self.mdx(block, container, previous, "mdx-jsx", writer)?,
                MdxJsxContent::InlineText => {
                    self.mdx(block, container, previous, "mdx-jsx-text", writer)?
                }
                MdxJsxContent::SignificantWhitespace => self.raw_block(block, container, writer),
            },
            BlockKind::FrontMatter(matter) => self.front_matter(block, matter, writer)?,
            BlockKind::Html
            | BlockKind::Ignore(_)
            | BlockKind::Extension(_)
            | BlockKind::Recovery(_) => {
                self.raw_block(block, container, writer);
            }
            BlockKind::Blank => {}
        }
        Ok(())
    }

    fn heading(
        &mut self,
        block: &Block,
        heading: &Heading,
        placement: InlinePlacement<'_>,
        writer: &mut Writer<'a>,
    ) {
        let children = self.document.inlines(heading.children);
        if heading.opening().is_none() {
            self.inlines(block, children, self.prose_wrap, placement, writer);
            if let Some(underline) = heading.closing {
                writer.hard_line();
                writer.text(self.text(underline));
            }
            return;
        }

        let level = usize::from(heading.level);
        if let Some(marker) = "######".get(..level) {
            writer.text(marker);
        } else {
            // An edited AST can request more markers than the parser accepts.
            writer.text("#".repeat(level));
        }
        let Some(last) = children.last() else {
            return;
        };
        writer.space();
        self.inlines(block, children, ProseWrap::Never, placement, writer);

        // A final, space-separated run of literal hashes would become the closer.
        if let Some(closing) = heading.closing
            && let Some(before_hash) = self.text(0..last.span.end).strip_suffix('#')
            && before_hash.trim_end_matches('#').ends_with([' ', '\t'])
        {
            writer.space();
            writer.text(self.text(closing));
        }
    }

    // Separating a Setext heading from a definition can expose a block opener.
    #[cold]
    fn setext_needs_definition(&self, block: &Block, heading: &Heading) -> bool {
        let Some(line) = block.lines.first() else {
            return false;
        };
        let text = self.text(line.content).trim_matches([' ', '\t']);
        starts_with_list_marker(text)
            || interrupts_paragraph(text, self.document.syntax())
            || self
                .document
                .inlines(heading.children)
                .first()
                .is_some_and(|first| matches!(first.kind, InlineKind::Html))
    }

    fn needs_blank_line(
        &self,
        previous: &Block,
        next: &Block,
        container: Container<'_>,
        ignored: bool,
    ) -> bool {
        let source_blank = || has_blank_line(self.text(previous.span().end..next.span().start));
        if matches!(
            container,
            Container::Footnote {
                preserve_gaps: true,
                ..
            }
        ) {
            return source_blank();
        }
        if ignored {
            // An ignored target keeps its source gap inside a list item.
            return matches!(container, Container::Item(_)) && source_blank();
        }
        if matches!(previous.kind, BlockKind::Definition(_)) {
            match &next.kind {
                BlockKind::Definition(_) => return false,
                // Attached prose chooses its separator after reflow.
                BlockKind::Paragraph(_) => return source_blank(),
                BlockKind::Heading(heading) if heading.opening().is_none() => {
                    return source_blank();
                }
                _ => {}
            }
        }
        let preserve_gap = |block: &Block| {
            matches!(
                block.kind,
                BlockKind::Extension(
                    BlockExtension::Liquid { .. }
                        | BlockExtension::MdxJsx { .. }
                        | BlockExtension::MdxExpression
                )
            )
        };
        // The separator after a description changes the required
        // continuation column, even outside a list item. Readers can
        // also keep unmarked prose in the last description.
        if preserve_gap(previous)
            || preserve_gap(next)
            || matches!(
                previous.kind,
                BlockKind::Extension(BlockExtension::DescriptionList { .. })
            )
        {
            return source_blank();
        }
        if matches!(&next.kind, BlockKind::Html | BlockKind::Ignore(_))
            && matches!(
                &previous.kind,
                BlockKind::Html | BlockKind::Ignore(_) | BlockKind::Paragraph(_)
            )
        {
            return source_blank();
        }
        if let Container::Item(item) = container {
            if matches!(next.kind, BlockKind::List(_)) {
                // Compact adjacent lists once another blank preserves the
                // paragraph wrappers in their parent list.
                return source_blank()
                    && (item.needs_loose_separator
                        || !matches!(previous.kind, BlockKind::List(_)));
            }
            if !item.loose {
                return source_blank();
            }
        }
        true
    }

    #[inline(never)]
    fn mdx(
        &mut self,
        block: &Block,
        container: Container<'_>,
        previous: Option<&Block>,
        language: &'static str,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let span = block.span();
        // Project the container once for both the guest and its fallback.
        let source =
            if matches!(container, Container::Document { .. }) && !self.text(span).contains('\r') {
                self.text(span)
            } else {
                self.context
                    .allocator()
                    .alloc_str(&block.logical_text(self.document.source, span))
            };
        let body = source.trim_start_matches([' ', '\t']);
        let fallback = |writer: &mut Writer<'a>| {
            if matches!(container, Container::Item(_)) {
                // The item supplies the opening column. Retain subsequent
                // lines relative to its margin even when the guest declines.
                writer.literal_text(body);
            } else if previous.is_some_and(|block| matches!(block.kind, BlockKind::List(_))) {
                // A shorter list prefix can capture an indented sibling,
                // including a closing tag, as part of the last item.
                write_borrowed_lines(writer, body);
            } else {
                write_borrowed_lines(writer, source);
            }
        };
        if let Some(slots) = self.slots.as_mut() {
            let id = LabelId(u32::try_from(slots.len()).map_err(EmbeddedError::new)?);
            slots.push(DeferredBlock {
                block: EmbeddedBlock::Mdx {
                    start: span.start,
                    end: span.end,
                    language,
                    body: body.to_owned(),
                },
                fence: None,
            });
            writer.label(id, fallback);
        } else {
            // Breaking JSX text can insert explicit space expressions or
            // turn an inline element into a flow element with a paragraph.
            let mixed = language == "mdx-jsx-text";
            match self.context.embed_text(
                if mixed { "mdx-jsx" } else { language },
                InputKind::Fragment,
                body,
            )? {
                DispatchOutcome::Formatted(doc) => {
                    let doc = doc.replace_end_of_line();
                    let doc = if mixed { doc.unwrapped() } else { doc };
                    writer.write_doc(&doc);
                }
                DispatchOutcome::Fallback(_) => fallback(writer),
            }
        }
        Ok(())
    }

    fn html_block(
        &mut self,
        block: &Block,
        layout: &BlockLayout,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        // A list can outlive its protected prefix. Resume normal formatting
        // at the first item beyond the blank.
        if let BlockKind::List(list) = &block.kind {
            return self.list(list, *layout, 0, writer);
        }
        writer.literal_text(self.text(block.span()));
        Ok(())
    }

    fn raw_block(&self, block: &Block, container: Container<'_>, writer: &mut Writer<'a>) {
        if matches!(container, Container::Document { .. }) {
            write_borrowed_lines(writer, self.text(block.span()));
            return;
        }
        let source = self.document.source;
        let lines = block.lines.iter().enumerate().map(|(index, &line)| {
            let text = self.text(line.content);
            if !text.trim_start_matches(' ').starts_with('\t') {
                return (line.virtual_spaces, text);
            }
            let indent = line.indent(source);
            if !line.lazy && line.with_column(self.prefix_columns).indent(source) == indent {
                return (line.virtual_spaces, text);
            }
            // Moving a tab across a stop can turn ignored code into HTML
            // or vice versa. Restore only the syntax, leaving payload tabs intact.
            if let BlockKind::IndentedCode(code) = &block.kind {
                let body = code.original().lines[index];
                return (4 + body.virtual_spaces, self.text(body.content));
            }
            if index == 0 && list::prints_verbatim(&block.kind) && indent < 4 {
                return (indent as u8, text.trim_start_matches([' ', '\t']));
            }
            (line.virtual_spaces, text)
        });
        self.write_literal_lines(writer, lines, LiteralLayout::Verbatim(&block.lines));
    }

    // Replay the physical margin unless it included an item whose marker
    // changed width. In that case retain the new outer indent and omit the
    // innermost prefix. A row with no prefix starts outside all containers.
    pub(super) fn lazy_line(&self, line: SourceLine, writer: &mut Writer<'a>) {
        if self.original_item_widths || line.prefix().is_empty() {
            writer.literal_line();
            writer.text(self.text(line.raw));
        } else {
            writer.dedent(Writer::literal_line_with_indent);
            writer.text(&"   "[..usize::from(line.virtual_spaces)]);
            writer.text(self.text(line.content));
        }
    }

    fn starts_with_alert_label(&self, block: &Block) -> bool {
        let Some(line) = block.lines.first() else {
            return false;
        };
        let content = self.text(line.content);
        let opening = match block.kind {
            BlockKind::Paragraph(_) | BlockKind::Heading(_) => {
                content.trim_start_matches([' ', '\t'])
            }
            BlockKind::Extension(BlockExtension::DescriptionList { .. })
            | BlockKind::Recovery(_)
                if line.virtual_spaces == 0 =>
            {
                content
            }
            _ => return false,
        };
        alert_label(opening).is_some()
    }

    fn needs_variable_quote_indent(&self, children: &[Block]) -> bool {
        let mut next_indent = 0;
        for child in children
            .iter()
            .rev()
            .filter(|b| !matches!(b.kind, BlockKind::Blank))
        {
            if self.quote_prefix(child, next_indent) != "> " {
                return true;
            }
            next_indent = indentation_before_code(child, self.document.source);
        }
        false
    }

    fn quote_prefix(&self, block: &Block, minimum_indent: usize) -> &'static str {
        if let BlockKind::List(list) = &block.kind
            && let Some(item) = list.items.last()
            && minimum_indent > 3 + list::source_marker_len(item) + 1
            && let Some(first) = item
                .blocks
                .iter()
                .find(|b| !matches!(b.kind, BlockKind::Blank))
            && let BlockKind::Extension(BlockExtension::Math { body, .. }) = &first.kind
        {
            // The quote margin changes the tab stops of the enclosed math body.
            let padding = self.math_padding(body);
            if let Some(leading) = (0..4).find(|leading| {
                let column = self.prefix_columns + leading + 2;
                inline_math_width(
                    padding,
                    column,
                    minimum_indent,
                    list::source_marker_len(item),
                )
                .is_some()
            }) {
                return &"   > "[3 - leading..];
            }
        }
        "> "
    }
}

fn inline_math_width(
    padding: [usize; 4],
    column: usize,
    minimum: usize,
    marker_width: usize,
) -> Option<usize> {
    (minimum..=3 + marker_width + 4).find(|&width| padding[(column + width) % 4] == 0)
}

fn indentation_before_code(block: &Block, source: &str) -> usize {
    let Some(code) = block.preserved_indented_code(source) else {
        return 0;
    };
    // A following code block must stay at a smaller column than the item body;
    // otherwise a second parse would consume it as part of the list.
    let (residual, line) = match &code.replacement {
        Some(text) => (0, text.as_str()),
        None => {
            let Some(line) = code.syntax.lines.first() else {
                return 0;
            };
            (
                usize::from(line.virtual_spaces),
                span_text(source, line.content),
            )
        }
    };
    let extra = line
        .bytes()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .map(|byte| if byte == b'\t' { 4 } else { 1 })
        .sum::<usize>();
    5 + residual + extra
}

// Consult the lines before the parser stripped the footnote's four columns.
// Advance the slice as we go so each source line is visited at most once.
fn advance_footnote(lines: &mut &[SourceLine], before: &Block, next: &Block) -> bool {
    let mut empty = false;
    while let Some((line, rest)) = lines.split_first()
        && line.raw.end < next.span().start
    {
        *lines = rest;
        empty |= line.raw.start > before.span().end && line.raw_content().is_empty();
    }
    empty
}

fn has_blank_line(gap: &str) -> bool {
    let mut carriage_return = false;
    let mut lines = 0;
    for byte in gap.bytes() {
        if byte == b'\r' || (byte == b'\n' && !carriage_return) {
            lines += 1;
            if lines == 2 {
                return true;
            }
        }
        carriage_return = byte == b'\r';
    }
    false
}

pub(super) fn write_source_lines(writer: &mut Writer<'_>, source: &str) {
    write_lines(writer, source, "", Writer::text_copied);
}

pub(super) fn write_inline_lines(writer: &mut Writer<'_>, source: &str, alignment: &str) {
    write_lines(writer, source, alignment, Writer::text_copied);
}

pub(super) fn write_borrowed_lines<'a>(writer: &mut Writer<'a>, source: &'a str) {
    write_lines(writer, source, "", |writer, text| writer.text(text));
}

fn write_lines<'text, 'doc>(
    writer: &mut Writer<'doc>,
    mut source: &'text str,
    alignment: &str,
    text: impl Fn(&mut Writer<'doc>, &'text str),
) {
    while let Some(index) = memchr::memchr2(b'\r', b'\n', source.as_bytes()) {
        text(writer, &source[..index]);
        // A verbatim line keeps the container prefix but skips the current
        // block's hanging indent, which would become part of the content.
        if alignment.is_empty() {
            writer.literal_line_with_indent();
        } else {
            writer.dedent(Writer::literal_line_with_indent);
        }
        let rest = &source[index..];
        source = &rest[1 + usize::from(rest.starts_with("\r\n"))..];
    }
    text(writer, source);
}
