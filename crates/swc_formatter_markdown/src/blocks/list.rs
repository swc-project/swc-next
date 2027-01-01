use std::borrow::Cow;

use crate::document::{Block, BlockExtension, BlockKind, List, ListItem};
use swc_next_formatter_core::{IndentWidth, Writer};
use swc_next_formatter_host::EmbeddedError;
use swc_next_markdown_parser::{BlockMath, Dialect, Ignore, InlineNodes, Task, span_text};

mod spacing;

use self::spacing::ListSpacing;
use super::{
    BlockLayout, Container, InlinePlacement, QuoteEnd, has_blank_line, indentation_before_code,
    inline_math_width,
};
use crate::{Formatter, MdxJsxContent, Prefix, ProseWrap};

fn marker_number(marker: &str) -> Option<u32> {
    marker.trim_end_matches(['.', ')']).parse().ok()
}

pub(super) fn source_marker_len(item: &ListItem) -> usize {
    (item.marker.end - item.marker.start) as usize
}

#[derive(Clone, Copy)]
struct Numbering {
    start: u32,
    offset: usize,
    use_ones: bool,
}

impl Numbering {
    fn new(items: &[ListItem], source: &str, start: u32, offset: usize) -> Self {
        let number = |item: &ListItem| marker_number(span_text(source, item.marker));
        let use_ones = items.get(1).and_then(number) == Some(1)
            && (start != 0 || items.get(2).and_then(number) == Some(1));
        Self {
            start,
            offset,
            use_ones,
        }
    }

    fn at(self, index: usize) -> u32 {
        let index = index - self.offset;
        if self.use_ones && index != 0 {
            1
        } else {
            self.start.saturating_add(index as u32).min(999_999_999)
        }
    }
}

fn ordered_marker_width(number: u32) -> usize {
    // Zero has one digit. The delimiter occupies one more column.
    number.checked_ilog10().unwrap_or(0) as usize + 2
}

fn item_content(item: &ListItem) -> impl Iterator<Item = &Block> {
    item.blocks
        .iter()
        .filter(|block| !matches!(block.kind, BlockKind::Blank))
}

#[derive(Clone, Copy, Default)]
pub(super) struct ListLayout {
    pub(super) alternate_marker: bool,
    source_marker: bool,
    pub(super) minimum_indent: usize,
    empty_item_minimum_indent: usize,
    opening_bullets: BulletRun,
    first_leading_limit: usize,
    hanging: Option<HangingIndent>,
}

impl ListLayout {
    // The enclosing item supplies the outer prefix. A single paragraph or
    // heading after a bullet has no numbering or hanging margin to adjust.
    pub(super) fn fixed_bullets(&self, list: &List) -> bool {
        self.minimum_indent == 0 && is_simple_bullet_list(list)
    }
}

fn is_text_block(block: &Block) -> bool {
    matches!(block.kind, BlockKind::Paragraph(_) | BlockKind::Heading(_))
}

fn is_simple_bullet_list(list: &List) -> bool {
    !list.ordered
        && list
            .items
            .iter()
            .all(|item| matches!(item.blocks.as_slice(), [block] if is_text_block(block)))
}

// A trailing list of simple bullets has a fixed marker column. Its parent
// can supply the hanging margin. Limit lookahead to these immediate children.
fn can_separate_list(list: &List) -> bool {
    list.items.iter().all(|item| match item.blocks.as_slice() {
        [text] => is_text_block(text),
        [text, tail] => {
            is_text_block(text)
                && matches!(&tail.kind, BlockKind::List(child) if is_simple_bullet_list(child))
        }
        _ => false,
    })
}

fn item_paragraph(item: &ListItem) -> Option<(&Block, InlineNodes)> {
    let [paragraph] = item.blocks.as_slice() else {
        return None;
    };
    let BlockKind::Paragraph(nodes) = paragraph.kind else {
        return None;
    };
    item.task.is_none().then_some((paragraph, nodes))
}

#[derive(Clone, Copy)]
pub(crate) struct ItemLayout {
    pub(super) loose: bool,
    pub(super) needs_loose_separator: bool,
    pub(super) quote_end: QuoteEnd,
    pub(super) alternate_marker: bool,
    pub(super) continuation: Continuation,
    // None when the first child starts on its own line.
    opening_bullets: Option<BulletRun>,
    task: Option<Task>,
}

impl ItemLayout {
    pub(super) fn opening_bullet(&self) -> Option<u8> {
        let bullets = self.opening_bullets?;
        (bullets.count != 0).then_some(if bullets.alternate { b'*' } else { b'-' })
    }

    pub(super) fn continuation_indent(&self) -> &'static str {
        match self.continuation {
            Continuation::Fixed(n) => &"   "[..usize::from(n)],
            // The wrapper supplies the entire hanging indent when printing.
            Continuation::Hanging(_) => "",
        }
    }

    pub(super) fn block_prefix(
        &self,
        block: &Block,
        source: &str,
        first: bool,
    ) -> (&'static str, &'static str) {
        let kind = &block.kind;
        if first {
            return match self.task {
                Some(task) if matches!(kind, BlockKind::Paragraph(_)) => {
                    (if task.checked { "[x] " } else { "[ ] " }, "    ")
                }
                _ => ("", ""),
            };
        }

        match kind {
            // Verbatim blocks carry their source indent. Indented code, math
            // and footnotes establish their own opening and body columns.
            kind if prints_verbatim(kind) => ("", ""),
            _ if block.preserved_indented_code(source).is_some() => ("", ""),
            BlockKind::Extension(BlockExtension::Math { .. } | BlockExtension::Footnote { .. }) => {
                ("", "")
            }
            _ => {
                let indent = self.continuation_indent();
                (indent, indent)
            }
        }
    }
}

/// Equal bullet markers already printed on the opening line of an item.
#[derive(Clone, Copy, Default)]
struct BulletRun {
    alternate: bool,
    count: usize,
}

impl BulletRun {
    fn push(self, alternate: bool) -> Self {
        let count = if self.alternate == alternate {
            self.count + 1
        } else {
            1
        };
        Self { alternate, count }
    }

    fn forms_thematic_break(self, alternate: bool) -> bool {
        self.count >= 2 && self.alternate == alternate
    }
}

#[derive(Clone, Copy, PartialEq)]
struct ItemSpacing {
    marker: usize,
    leading: usize,
    padding: usize,
    continuation: usize,
}

impl ItemSpacing {
    fn indent(self) -> usize {
        self.leading + self.marker + self.padding
    }
}

// A continuation whose content depends on source columns needs one fixed
// prefix per item variant. Otherwise the child can carry its own alignment.
#[derive(Clone, Copy)]
pub(super) enum Continuation {
    Fixed(u8),
    Hanging(HangingIndent),
}

#[derive(Clone, Copy)]
pub(super) struct HangingIndent {
    // First content column before optional alignment.
    base: u8,
    aligned: u16,
}

impl HangingIndent {
    fn columns(self, tab: usize) -> usize {
        let base = usize::from(self.base);
        hanging_padding(base + alignment_padding(base, self.aligned, tab), tab)
    }
}

fn write_spaces(writer: &mut Writer<'_>, count: usize) {
    if let Some(gap) = "    ".get(..count) {
        writer.text(gap);
    } else {
        writer.text(" ".repeat(count));
    }
}

struct MarkerLayout {
    width: usize,
    source_width: usize,
    minimum_indent: usize,
    max_padding: usize,
    leading_limit: usize,
    aligned: u16,
    starts_with_list: bool,
    needs_continuation: bool,
    wide: bool,
    last: bool,
}

impl MarkerLayout {
    // A marker that reaches the required column with its own padding needs
    // no leading spaces determined by the previous item.
    fn fixed_prefix(&self) -> bool {
        self.aligned == 0
            && !self.starts_with_list
            && self.minimum_indent <= self.width + self.max_padding
    }

    // Moving these blocks changes only their indentation. Literal lines
    // and tabs spanning the margin can require different text at different
    // columns.
    fn can_separate_body(&self, item: &ListItem, source: &str) -> bool {
        let [first, rest @ ..] = item.blocks.as_slice() else {
            return false;
        };
        (self.minimum_indent == 0 || self.fixed_prefix())
            && is_text_block(first)
            && rest.iter().all(|block| match &block.kind {
                BlockKind::Blank | BlockKind::Fence(_) => true,
                BlockKind::Paragraph(_) | BlockKind::Heading(_) => block.lines.len() == 1,
                BlockKind::List(list) => can_separate_list(list),
                BlockKind::BlockQuote(children) => children.iter().all(|b| {
                    matches!(
                        b.kind,
                        BlockKind::Paragraph(_) | BlockKind::Heading(_) | BlockKind::Blank
                    )
                }),
                _ => false,
            })
            && !span_text(source, item.span).contains('\t')
    }

    fn spacing(&self, tab_width: usize, previous_limit: usize) -> ItemSpacing {
        // An ordered marker can keep source zeroes to protect a following
        // code block. Extra padding can also signal alignment on reparse.
        let margin = if self.last {
            previous_limit + self.max_padding
        } else {
            self.minimum_indent
        };
        let marker = self
            .minimum_indent
            .saturating_sub(margin)
            .min(self.source_width)
            .max(self.width);
        let aligned_padding = 1 + alignment_padding(marker + 1, self.aligned, tab_width);
        // MDX allows an arbitrary gap after a marker. Empty marker lines
        // have a single separator column, so widen their leading margin instead.
        let max_padding = if self.wide && self.max_padding > 1 {
            self.minimum_indent
        } else {
            self.max_padding
        };
        let padding = self
            .minimum_indent
            .saturating_sub(marker)
            .max(aligned_padding)
            .min(max_padding);
        let limit = if self.wide {
            self.minimum_indent
        } else if self.last {
            self.leading_limit
        } else {
            previous_limit
        };
        let leading = self
            .minimum_indent
            .saturating_sub(marker + padding)
            .min(limit);
        let hanging = hanging_padding(leading + marker + padding, tab_width);
        // A leading child list takes its hanging margin from the marker
        // padding. Other siblings need a separate continuation prefix.
        let (padding, continuation) = if self.starts_with_list {
            ((padding + hanging).min(max_padding), 0)
        } else if self.needs_continuation {
            (padding, hanging)
        } else {
            (padding, 0)
        };
        ItemSpacing {
            marker,
            leading,
            padding,
            continuation,
        }
    }

    fn fixed_spacing(&self) -> Option<ItemSpacing> {
        if self.needs_continuation || !self.fixed_prefix() {
            return None;
        }
        if self.minimum_indent == 0 {
            return Some(ItemSpacing {
                marker: self.width,
                leading: 0,
                padding: 1,
                continuation: 0,
            });
        }
        Some(self.spacing(0, 0))
    }

    fn last_width(&self) -> u8 {
        // Above the last possible marker padding, the three-column hanging
        // margin saturates. Account for leading spaces and retained zeroes
        // only when the following block requires a wider item.
        if self.minimum_indent == 0 {
            (self.width + 5) as u8
        } else {
            ((self.source_width.max(self.width) + 3 + 4).max(self.minimum_indent) + 3)
                .min(IndentWidth::MAX as usize) as u8
        }
    }
}

impl<'a> Formatter<'a, '_, '_> {
    pub(super) fn list_layout(
        &self,
        blocks: &[Block],
        window: std::range::Range<usize>,
        previous: Option<&Block>,
        container: Container<'_>,
        previous_alternate: bool,
        ignored: bool,
    ) -> ListLayout {
        let index = window.start;
        let block = &blocks[index];
        let BlockKind::List(list) = &block.kind else {
            return ListLayout::default();
        };
        let (minimum_indent, empty_item_minimum_indent) = if let Some((next_index, next)) = blocks
            .iter()
            .enumerate()
            .skip(index + 1)
            .find(|(_, block)| !matches!(block.kind, BlockKind::Blank))
        {
            let unformatted = next_index >= window.end;
            let indent = minimum_list_indent_before(
                list,
                &blocks[next_index..],
                self.document.source,
                unformatted,
                matches!(container, Container::Item(_))
                    .then(|| container.continuation_indent(previous.is_none()).len()),
            );
            // A blank line closes an empty item. A range edit leaves the
            // gap before an unselected sibling exactly as it was.
            let separated = || {
                if unformatted {
                    has_blank_line(self.text(block.span().end..next.span().start))
                } else {
                    self.needs_blank_line(block, next, container, false)
                }
            };
            let empty_indent = if indent != 0 && separated() {
                0
            } else {
                indent
            };
            (indent, empty_indent)
        } else {
            (0, 0)
        };
        let opening_bullets = match container {
            Container::Item(item) if previous.is_none() => item.opening_bullets,
            _ => None,
        };
        // On the parent's opening line, leading spaces become part of the
        // parent marker's padding. Between lists, extra indentation can make
        // the second list a child of the first.
        let first_leading_limit = if opening_bullets.is_some() {
            0
        } else if let Some(BlockKind::List(previous)) = previous.map(|block| &block.kind) {
            // Stay short of the preceding list's narrowest possible item.
            1 + usize::from(previous.ordered)
        } else {
            3
        };
        let opening_bullets = opening_bullets.unwrap_or_default();
        let source_marker = !self.html.list_markers.is_empty()
            && self.html.list_markers.contains(&block.span().start);
        let alternate_marker = if ignored || source_marker {
            list.items
                .first()
                .is_some_and(|item| self.text(item.marker).ends_with(['*', ')']))
        } else {
            let alternate = !previous_alternate
                && previous.is_some_and(|before| {
                    matches!(&before.kind, BlockKind::List(other) if other.ordered == list.ordered)
                });
            // An empty first item can complete a thematic break before the
            // parser reaches this list. Choose one marker for the whole list.
            if !list.ordered
                && opening_bullets.forms_thematic_break(alternate)
                && list.items.first().is_some_and(|item| {
                    item.blocks
                        .iter()
                        .all(|block| matches!(block.kind, BlockKind::Blank))
                })
            {
                !alternate
            } else {
                alternate
            }
        };
        ListLayout {
            alternate_marker,
            source_marker,
            minimum_indent,
            empty_item_minimum_indent,
            first_leading_limit,
            opening_bullets,
            hanging: match container {
                Container::Item(ItemLayout {
                    continuation: Continuation::Hanging(indent),
                    ..
                }) if previous.is_some() => Some(indent),
                _ => None,
            },
        }
    }

    pub(super) fn list(
        &mut self,
        list: &List,
        block: BlockLayout,
        before_marker: usize,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let start = list.start().unwrap_or(1);
        let numbering = Numbering::new(&list.items, self.document.source, start, 0);
        let parent_aligned = self.lists_aligned;
        if block.list.minimum_indent != 0 || list.ordered {
            self.lists_aligned = 0;
        }
        if block.list.minimum_indent == 0 && list.ordered {
            // Even the widest marker cannot reach a tab stop beyond its
            // digits, delimiter and four allowed padding spaces.
            let largest = start.max(numbering.at(list.items.len().saturating_sub(1)));
            let max_marker = ordered_marker_width(largest) as u8;
            for width in
                (*self.tab_widths.start()).max(2)..=(*self.tab_widths.end()).min(max_marker + 4)
            {
                let bit = 1 << width;
                let margin = self.prefix_columns
                    + block.list.hanging.map_or(0, |indent| {
                        alignment_padding(usize::from(indent.base), indent.aligned, width.into())
                            + indent.columns(width.into())
                    });
                if parent_aligned & bit != 0
                    && self.is_aligned_list(list, numbering, width.into(), margin)
                {
                    self.lists_aligned |= bit;
                }
            }
        }
        let result = self.list_items(list, block, before_marker, numbering, writer);
        self.lists_aligned = parent_aligned;
        result
    }

    fn list_items(
        &mut self,
        list: &List,
        block: BlockLayout,
        before_marker: usize,
        mut numbering: Numbering,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let layout = block.list;
        // An ordinary item writes a marker, space, alignment pair, paragraph
        // and line break. Reserve once for the list, including recorded lists.
        writer.reserve_instructions(6 * list.items.len());
        // Even a multiline paragraph has a fixed two-column prefix here.
        // Nested alternatives need the full block path.
        let bullet = (!list.ordered
            && !layout.source_marker
            && layout.minimum_indent == 0
            && self.tab_widths == (0..=IndentWidth::MAX))
            .then_some(if layout.alternate_marker { "* " } else { "- " });
        // A marker can gain content during formatting. Only the last marker
        // printed with content and any trailing bare markers need to clear
        // a deeply indented MDX sibling.
        let wide_from = (layout.minimum_indent > 4 && self.document.dialect() == Dialect::Mdx)
            .then(|| {
                list.items
                    .iter()
                    .rposition(|item| {
                        item_content(item).next().is_some_and(|first| {
                            !needs_separate_marker(&item.blocks, first, self.document.source)
                        })
                    })
                    .unwrap_or(0)
            });
        let mut separated = false;
        let mut blank_before = false;
        let leading_limit = 3usize.saturating_sub(before_marker);
        let mut spacing = ListSpacing::new(layout.first_leading_limit.min(leading_limit));
        for (index, item) in list.items.iter().enumerate() {
            let next = list.items.get(index + 1);
            let blank_after =
                next.is_some_and(|next| has_blank_line(self.text(item.span.end..next.span.start)));
            let html = self.html.overlap(item.span);
            let literal_marker = html.is_some_and(|range| range.span.start <= item.marker.start);
            if literal_marker {
                let start = if index == 0 {
                    item.span.start
                } else {
                    list.items[index - 1].span.end
                };
                if html.is_some_and(|range| range.span.end >= item.span.end) {
                    writer.literal_text(self.text(start..item.span.end));
                    blank_before = blank_after;
                    continue;
                }
                writer.literal_text(self.text(start..item.span.start));
            } else if index != 0 {
                if self.html.interrupts(list.items[index - 1].span) {
                    // The first item beyond the HTML can start a new list.
                    blank_before = true;
                    if list.ordered
                        && let Some(start) = marker_number(self.text(item.marker))
                    {
                        numbering = Numbering::new(
                            &list.items[index..],
                            self.document.source,
                            start,
                            index,
                        );
                    }
                }
                writer.literal_line_with_indent();
                if blank_before {
                    separated = true;
                    self.blank_line(writer);
                }
            }
            let blocks = item.blocks.as_slice();
            if let Some(prefix) = bullet
                && let Some((paragraph, nodes)) = item_paragraph(item)
            {
                writer.text(prefix);
                self.aligned(
                    Prefix::Columns(prefix.len()),
                    writer,
                    |formatter, writer| {
                        formatter.inlines(
                            paragraph,
                            formatter.document.inlines(nodes),
                            formatter.prose_wrap,
                            InlinePlacement::ListItem(Some(prefix.as_bytes()[0])),
                            writer,
                        );
                    },
                );
                spacing.fixed_limit((prefix.len() - 1).min(leading_limit) as u8);
                blank_before = blank_after;
                continue;
            }

            let marker_len = source_marker_len(item);
            let mut children = item_content(item);
            let first = children.next();
            let mut loose = blank_after;
            let mut adjacent_lists = false;
            let mut needs_continuation = blocks.len() > 1;
            let mut minimum_indent = if wide_from.is_some_and(|start| index < start) {
                0
            } else if first.is_some() {
                layout.minimum_indent
            } else {
                layout.empty_item_minimum_indent
            };
            let mut may_have_lazy_lines = first.is_some_and(|child| formats_children(&child.kind));
            if let Some(mut before) = first {
                // Only a rendered child can end in a blank line. Carry its
                // gap across definitions until another child or item follows
                // (CommonMark 317). Measure only adjacent source blocks.
                let mut blank_after_content = false;
                for child in children {
                    adjacent_lists |= matches!(before.kind, BlockKind::List(_))
                        && matches!(child.kind, BlockKind::List(_));
                    let gap = has_blank_line(self.text(before.span().end..child.span().start));
                    if !matches!(before.kind, BlockKind::Definition(_)) {
                        blank_after_content = gap;
                    }
                    loose |= blank_after_content
                        && (next.is_some() || !matches!(child.kind, BlockKind::Definition(_)));
                    // Siblings share a continuation column. Immediately after a
                    // description two extra columns nest the next block. Across
                    // a blank it takes four, beyond the maximum hanging indent.
                    if !gap
                        && matches!(
                            before.kind,
                            BlockKind::Extension(BlockExtension::DescriptionList { .. })
                        )
                    {
                        needs_continuation = false;
                    }
                    may_have_lazy_lines |= formats_children(&child.kind);
                    before = child;
                }
            }
            let (max_padding, starts_on_next_line) = match first {
                None => (1, false),
                Some(first) if needs_separate_marker(blocks, first, self.document.source) => {
                    (1, true)
                }
                Some(block)
                    if block
                        .preserved_indented_code(self.document.source)
                        .is_some() =>
                {
                    (1, false)
                }
                Some(Block {
                    kind: BlockKind::Extension(BlockExtension::Math { body, .. }),
                    ..
                }) if self.document.syntax().extensions.block_math == BlockMath::Paired => {
                    let padding = self.math_padding(body);
                    let widest_marker = if list.ordered {
                        marker_len.max(ordered_marker_width(numbering.at(index)))
                    } else {
                        1
                    };
                    if padding == [0; 4] {
                        (4, false)
                    } else if index + 1 == list.items.len()
                        && minimum_indent > 3 + widest_marker + 1
                        && let Some(indent) = inline_math_width(
                            padding,
                            self.prefix_columns,
                            minimum_indent,
                            widest_marker,
                        )
                    {
                        // An empty marker gets one separator column. Keep the opener
                        // on its marker line at a width that protects literal "$$" lines.
                        minimum_indent = indent;
                        (4, false)
                    } else {
                        (1, true)
                    }
                }
                _ => (4, false),
            };
            let number = list.ordered.then(|| numbering.at(index));
            let mut marker = MarkerLayout {
                width: number.map_or(1, ordered_marker_width),
                source_width: if list.ordered && first.is_some() {
                    marker_len
                } else {
                    1
                },
                minimum_indent,
                max_padding,
                leading_limit,
                aligned: if list.ordered { self.lists_aligned } else { 0 },
                starts_with_list: first
                    .is_some_and(|child| matches!(child.kind, BlockKind::List(_))),
                needs_continuation,
                wide: wide_from.is_some() && minimum_indent > 4,
                last: next.is_none(),
            };
            let delimiter = if layout.alternate_marker { ')' } else { '.' };
            let original_marker = number.and_then(|n| {
                let source = self.text(item.marker);
                (source.ends_with(delimiter) && marker_number(source) == Some(n)).then_some(source)
            });
            let bullet_marker = self.text(item.marker);
            let marker_text = |width: usize| {
                if let Some(number) = number {
                    if let Some(original) = original_marker.filter(|s| s.len() == width) {
                        Cow::Borrowed(original)
                    } else {
                        let digits = width - 1;
                        Cow::Owned(format!("{number:0digits$}{delimiter}"))
                    }
                } else if layout.source_marker {
                    Cow::Borrowed(bullet_marker)
                } else if layout.alternate_marker {
                    Cow::Borrowed("*")
                } else {
                    Cow::Borrowed("-")
                }
            };
            let source_margin = layout.source_marker && html.is_some();
            let separate_body = !source_margin
                && (marker.needs_continuation || marker.aligned != 0)
                && !starts_on_next_line
                && !adjacent_lists
                && marker.can_separate_body(item, self.document.source);
            let hanging = (separate_body && marker.needs_continuation).then_some(HangingIndent {
                base: (marker.width + 1).max(marker.minimum_indent) as u8,
                aligned: marker.aligned,
            });
            // The child's own scope makes this choice, so an extra hanging
            // column does not create another variant of the whole item.
            if hanging.is_some() {
                marker.needs_continuation = false;
            }
            let item_layout = |continuation: usize| {
                let preceding_bullets = if index == 0 {
                    layout.opening_bullets
                } else {
                    BulletRun::default()
                };
                let opening_bullets = if list.ordered {
                    BulletRun::default()
                } else {
                    preceding_bullets.push(layout.alternate_marker)
                };
                ItemLayout {
                    loose,
                    needs_loose_separator: false,
                    quote_end: if next.is_none() {
                        block.quote_end
                    } else {
                        QuoteEnd::None
                    },
                    alternate_marker: layout.alternate_marker,
                    opening_bullets: (!starts_on_next_line).then_some(opening_bullets),
                    continuation: hanging.map_or(
                        Continuation::Fixed(continuation as u8),
                        Continuation::Hanging,
                    ),
                    task: item.task,
                }
            };
            blank_before = loose;
            if source_margin && let Some(first) = first {
                // The literal rows retain every ancestor's physical margin.
                // Keep this marker's width, but still format its other blocks.
                let start = item
                    .task
                    .map_or(first.span().start, |task| task.marker.start);
                let head = self.text(item.span.start..start);
                if head.contains(['\t', '\r', '\n']) {
                    writer.literal_text(self.text(item.span));
                } else {
                    if literal_marker {
                        writer.literal_text(self.text(item.span.start..first.span().start));
                    } else {
                        writer.text(head);
                    }
                    self.aligned(Prefix::Columns(head.len()), writer, |formatter, writer| {
                        formatter.item_body(blocks, item_layout(0), writer)
                    })?;
                }
                spacing.fixed_limit(head.len().saturating_sub(1).min(leading_limit) as u8);
            } else if separate_body && marker.aligned != 0 {
                writer.text(marker_text(marker.width));
                // A single unbreakable paragraph needs only the marker gap.
                if self.prose_wrap != ProseWrap::Always
                    && let Some((paragraph, nodes)) = item_paragraph(item)
                    && let Some(text) =
                        self.source_inline_line(paragraph, self.document.inlines(nodes))
                {
                    self.aligned_gap(writer, marker, &mut spacing)?;
                    writer.text(text);
                    continue;
                }
                // Fences distinguish a nested column from the document margin.
                // The exact padding is left to the alignment around this fragment.
                self.prefix_columns += marker.width + 1;
                let body = writer.record_with_value(|w| self.item_body(blocks, item_layout(0), w));
                self.prefix_columns -= marker.width + 1;
                let (body, ()) = body?;
                self.aligned_item(writer, marker, &mut spacing, body)?;
            } else {
                let write =
                    |formatter: &mut Self, writer: &mut Writer<'a>, columns: ItemSpacing| {
                        write_spaces(writer, columns.leading);
                        writer.text(marker_text(columns.marker));
                        let Some(first) = first else {
                            return Ok(());
                        };
                        if !starts_on_next_line {
                            write_spaces(writer, columns.padding);
                        }
                        let mut item_layout = item_layout(columns.continuation);
                        // A blank anywhere in the list preserves its paragraph wrappers.
                        // Only the last item can need a gap between two child lists.
                        if adjacent_lists && loose && !separated && next.is_none() {
                            item_layout.needs_loose_separator =
                                !formatter.has_item_separator(blocks, item_layout);
                        }
                        let changed_width = may_have_lazy_lines
                            && formatter.original_item_widths
                            && !formatter.item_width_matches(
                                item,
                                first,
                                before_marker + columns.indent(),
                            );
                        if changed_width {
                            formatter.original_item_widths = false;
                        }
                        let result = formatter.aligned(
                            Prefix::Columns(columns.indent()),
                            writer,
                            |formatter, writer| {
                                if starts_on_next_line {
                                    writer.hard_line();
                                }
                                formatter.item_body(blocks, item_layout, writer)
                            },
                        );
                        if changed_width {
                            formatter.original_item_widths = true;
                        }
                        result
                    };
                self.item_variants(writer, marker, &mut spacing, write)?;
            }
        }
        Ok(())
    }

    fn item_body(
        &mut self,
        blocks: &[Block],
        layout: ItemLayout,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let container = Container::Item(layout);
        if let [block] = blocks
            && is_text_block(block)
        {
            // A single text block has neither sibling gaps nor container state.
            let layout = BlockLayout::default();
            return self.present_block(block, container, None, &layout, writer);
        }
        self.blocks(blocks, container, writer).map(|_| ())
    }

    fn has_item_separator(&self, blocks: &[Block], item: ItemLayout) -> bool {
        let mut previous = None;
        let mut ignored = false;
        for block in blocks {
            if matches!(block.kind, BlockKind::Blank) {
                continue;
            }
            if let Some(before) = previous
                && self.needs_blank_line(before, block, Container::Item(item), ignored)
            {
                return true;
            }
            ignored = !ignored && matches!(block.kind, BlockKind::Ignore(Ignore::Next));
            previous = Some(block);
        }
        false
    }

    fn item_width_matches(&self, item: &ListItem, first: &Block, width: usize) -> bool {
        let Some(body) = first.lines.first() else {
            return false;
        };
        let end = item
            .task
            .map_or(body.content.start, |task| task.marker.start);
        // A tab can straddle the original container boundary. Rebuild the
        // prefix when its column width cannot be read from the marker's bytes.
        body.raw.start <= item.marker.start
            && self
                .document
                .source
                .as_bytes()
                .get(item.span.start as usize..end as usize)
                .is_some_and(|prefix| prefix.len() == width && !prefix.contains(&b'\t'))
    }

    fn is_aligned_list(
        &self,
        list: &List,
        numbering: Numbering,
        tab_width: usize,
        margin: usize,
    ) -> bool {
        let marker_width = |index| ordered_marker_width(numbering.at(index));
        // Two markers reaching the same tab stop already form an aligned
        // column. Compare the numbers we will print, including a change of
        // digit count, so a later item doesn't decide the layout for them.
        let first_width = marker_width(0);
        if tab_width != 0 && (first_width + 1).is_multiple_of(tab_width) {
            // A list repeating "1." after a wider start can reach that
            // column with padding. In that case use the next item's gap.
            if list.items.len() == 1 {
                return true;
            }
            let next_width = marker_width(1);
            if next_width >= first_width {
                return next_width == first_width;
            }
        }
        let mut pending_alignment = false;
        for (index, item) in list.items.iter().enumerate() {
            let base = marker_width(index) + 1;
            if extra_padding(base, tab_width) == 0 {
                continue;
            }
            let Some(first) = item_content(item).next() else {
                continue;
            };
            if matches!(first.kind, BlockKind::IndentedCode(_)) {
                continue;
            }
            let (start, column) = self.item_content_start(item, first);
            // Count a physical newline once and include any tab partially
            // consumed by the list prefix on the continuation line.
            let gap = self.text(item.marker.end..start);
            let gap = if gap.starts_with("\r\n") {
                &gap[1..]
            } else {
                gap
            };
            let padded = gap
                .as_bytes()
                .get(..2)
                .is_some_and(|bytes| bytes.iter().all(u8::is_ascii_whitespace));
            // Nested lists force this gap to the first tab stop. Its original
            // padding can survive only on a later, unconstrained item.
            let forced = hanging_padding(base, tab_width);
            if matches!(first.kind, BlockKind::List(_)) && forced != 0 {
                pending_alignment |=
                    padded && gap.len() != forced + 1 && !gap.contains(['\r', '\n']);
                continue;
            }
            if pending_alignment || padded {
                return true;
            }
            // A leading indent can place content at a tab stop with just one
            // separator. Ignore columns explained by the printed margin
            // so that normalizing a parent cannot add alignment on reparse.
            return column != margin + source_marker_len(item) + 1
                && column.is_multiple_of(tab_width)
                && list.items.get(index + 1).is_none_or(|next| {
                    item_content(next)
                        .next()
                        .is_some_and(|block| self.item_content_start(next, block).1 == column)
                });
        }
        false
    }

    fn item_content_start(&self, item: &ListItem, first: &Block) -> (u32, usize) {
        let line = first.lines[0];
        let start = item.task.map_or_else(
            || {
                let text = self.text(line.content);
                line.content.end - text.trim_start_matches([' ', '\t']).len() as u32
            },
            |task| task.marker.start,
        );
        // A task checkbox can occupy a row of its own that is no longer
        // part of the paragraph's projected lines.
        let column = if start < line.raw.start {
            self.document.source[..start as usize]
                .rsplit(['\r', '\n'])
                .next()
                .unwrap_or_default()
                .len()
        } else {
            (start - line.raw.start) as usize
        };
        (start, column)
    }
}

// A hanging indent reaches at most the first tab stop. Alignment can
// instead target any tab stop that fits the marker's padding budget.
fn hanging_padding(base: usize, tab_width: usize) -> usize {
    tab_width.saturating_sub(base).min(3)
}

fn alignment_padding(base: usize, aligned: u16, tab_width: usize) -> usize {
    if tab_width < u16::BITS as usize && aligned & (1 << tab_width) != 0 {
        extra_padding(base, tab_width)
    } else {
        0
    }
}

fn extra_padding(base: usize, tab_width: usize) -> usize {
    if tab_width == 0 {
        return 0;
    }
    let extra = (tab_width - base % tab_width) % tab_width;
    if extra <= 3 { extra } else { 0 }
}

fn formats_children(kind: &BlockKind) -> bool {
    matches!(
        kind,
        BlockKind::List(_)
            | BlockKind::BlockQuote(_)
            | BlockKind::Extension(BlockExtension::Footnote { .. })
    )
}

pub(super) fn prints_verbatim(kind: &BlockKind) -> bool {
    matches!(
        kind,
        BlockKind::Html
            | BlockKind::Ignore(_)
            | BlockKind::Recovery(_)
            | BlockKind::Extension(
                BlockExtension::MdxExpression
                    | BlockExtension::MdxJsx {
                        content: MdxJsxContent::SignificantWhitespace,
                        ..
                    }
                    | BlockExtension::Liquid { .. }
                    | BlockExtension::Alert { .. }
                    | BlockExtension::DescriptionList { .. }
            )
    )
}

fn needs_separate_marker(blocks: &[Block], first: &Block, source: &str) -> bool {
    // On the marker line, verbatim indentation would count as item padding.
    if prints_verbatim(&first.kind)
        && !matches!(
            first.kind,
            BlockKind::Extension(BlockExtension::Liquid { .. })
        )
        && first
            .lines
            .first()
            .is_some_and(|line| line.indent(source) != 0)
    {
        return true;
    }
    // A nested list may need its own leading spaces to clear a following block.
    let [opening, child, rest @ ..] = blocks else {
        return false;
    };
    matches!(opening.kind, BlockKind::Blank)
        && matches!(&child.kind, BlockKind::List(inner)
            if minimum_list_indent_before(inner, rest, source, false, Some(0)) != 0)
}

fn minimum_list_indent_before(
    list: &List,
    following: &[Block],
    source: &str,
    unformatted: bool,
    item_indent: Option<usize>,
) -> usize {
    let mut siblings = following
        .iter()
        .filter(|b| !matches!(b.kind, BlockKind::Blank));
    let Some(block) = siblings.next() else {
        return 0;
    };
    // Inside an item the Liquid printer starts at the opening delimiter,
    // regardless of the leading spaces in the original first line.
    if item_indent.is_some()
        && !unformatted
        && matches!(
            block.kind,
            BlockKind::Extension(BlockExtension::Liquid { .. })
        )
    {
        return 0;
    }
    let required = if unformatted || prints_verbatim(&block.kind) {
        block.lines.first().map_or(0, |line| line.indent(source)) + 1
    } else if let BlockKind::List(next) = &block.kind
        && let [item] = next.items.as_slice()
        && let Some(after) = siblings.next()
    {
        // A single-item list may itself need leading spaces to clear a code
        // block. Keep those spaces outside the preceding item's body.
        let padding = match item_content(item).next() {
            Some(first) if first.preserved_indented_code(source).is_some() => 1,
            _ => 4,
        };
        indentation_before_code(after, source).saturating_sub(source_marker_len(item) + padding) + 1
    } else {
        indentation_before_code(block, source)
    };
    let shortest_item = if list.ordered { 3 } else { 2 };
    let indent = required.saturating_sub(item_indent.unwrap_or(0));
    if indent > shortest_item { indent } else { 0 }
}
