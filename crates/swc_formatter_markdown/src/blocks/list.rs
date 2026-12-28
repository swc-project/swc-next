use std::{borrow::Cow, num::NonZeroU32};

use crate::document::{Block, BlockExtension, BlockKind, List, ListItem};
use swc_next_formatter_core::{IndentWidth, Writer};
use swc_next_formatter_host::EmbeddedError;
use swc_next_markdown_parser::{
    Dialect, Ignore, Task, interrupts_paragraph, is_table_delimiter_row,
};

mod spacing;

use super::{
    BlockLayout, Container, QuoteEnd, has_blank_line, indentation_before_code, inline_math_width,
    lazy_html_opening,
};
use crate::{Formatter, Prefix, ProseWrap};

pub(super) fn source_marker_len(item: &ListItem) -> usize {
    (item.marker.end - item.marker.start) as usize
}

fn ordered_marker_width(number: u32) -> usize {
    // Zero has one digit. The delimiter occupies one more column.
    number.checked_ilog10().unwrap_or(0) as usize + 2
}

#[derive(Clone, Copy, Default)]
pub(super) struct ListLayout {
    pub(super) alternate_marker: bool,
    pub(super) delimiter: Option<NonZeroU32>,
    pub(super) minimum_indent: usize,
    empty_item_minimum_indent: usize,
    opening_bullets: BulletRun,
    first_leading_limit: usize,
}

impl ListLayout {
    // The enclosing item supplies the outer prefix. A single paragraph or
    // heading after a bullet has no numbering or hanging margin to adjust.
    pub(super) fn fixed_bullets(&self, list: &List) -> bool {
        !list.ordered
            && self.minimum_indent == 0
            && list.items.iter().all(|item| {
                let [block] = item.blocks.as_slice() else {
                    return false;
                };
                matches!(block.kind, BlockKind::Paragraph(_) | BlockKind::Heading(_))
            })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ItemLayout {
    pub(super) loose: bool,
    pub(super) needs_loose_separator: bool,
    pub(super) quote_end: QuoteEnd,
    pub(super) alternate_marker: bool,
    pub(super) continuation_indent: &'static str,
    // None when the first child starts on its own line.
    opening_bullets: Option<BulletRun>,
    task: Option<Task>,
}

impl ItemLayout {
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
            _ => (self.continuation_indent, self.continuation_indent),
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

struct MarkerLayout {
    width: usize,
    source_width: usize,
    minimum_indent: usize,
    max_padding: usize,
    leading_limit: usize,
    aligned: u16,
    starts_with_list: bool,
    needs_continuation: bool,
    needs_delimiter: bool,
    last: bool,
}

impl MarkerLayout {
    fn spacing(&self, tab_width: usize, previous_limit: usize) -> ItemSpacing {
        // An ordered marker can keep source zeroes to protect a following
        // code block. Extra padding can also signal alignment on reparse.
        let margin = if self.needs_delimiter {
            1
        } else if self.last {
            previous_limit + self.max_padding
        } else {
            self.minimum_indent
        };
        let marker = self
            .minimum_indent
            .saturating_sub(margin)
            .min(self.source_width)
            .max(self.width);
        let aligned_padding =
            if tab_width < u16::BITS as usize && self.aligned & (1 << tab_width) != 0 {
                marker_padding(marker, tab_width)
            } else {
                1
            };
        let padding = self
            .minimum_indent
            .saturating_sub(marker)
            .max(aligned_padding)
            .min(self.max_padding);
        let limit = if self.last {
            self.leading_limit
        } else {
            previous_limit
        };
        let leading = self
            .minimum_indent
            .saturating_sub(marker + padding)
            .min(limit);
        let hanging = tab_width.saturating_sub(leading + marker + padding).min(3);
        // A leading child list takes its hanging margin from the marker
        // padding. Other siblings need a separate continuation prefix.
        let (padding, continuation) = if self.starts_with_list {
            ((padding + hanging).min(self.max_padding), 0)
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
        if self.aligned != 0 || self.starts_with_list || self.needs_continuation {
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
        // If marker padding alone reaches the minimum, no leading spaces
        // depend on the previous item's content column.
        (self.minimum_indent <= self.width + self.max_padding).then(|| self.spacing(0, 0))
    }

    fn last_width(&self) -> u8 {
        // Above the last possible marker padding, the three-column hanging
        // margin saturates. Account for leading spaces and retained zeroes
        // only when the following block requires a wider item.
        if self.minimum_indent == 0 {
            (self.width + 5) as u8
        } else {
            (self.source_width.max(self.width) + 3 + 4 + 3).min(IndentWidth::MAX as usize) as u8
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
            let indent = minimum_list_indent_before(
                list,
                &blocks[next_index..],
                self.document.source,
                next_index >= window.end,
                container.continuation_indent(previous.is_none()).len(),
            );
            // A blank line closes an empty item before the following block.
            let empty_indent = if indent != 0
                && self.needs_blank_line(&blocks[..next_index], block, next, container, false)
            {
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
        let delimiter = if matches!(container, Container::Item(_))
            && self.options.prose_wrap == ProseWrap::Preserve
            && let Some(before) = previous
            && matches!(before.kind, BlockKind::Paragraph(_))
        {
            self.list_delimiter(&blocks[index..], before)
        } else {
            None
        };
        let alternate_marker = if ignored {
            list.items
                .first()
                .is_some_and(|item| self.text(item.marker).ends_with(['*', ')']))
        } else if delimiter.is_some() && !list.ordered {
            // A bare dash would underline the preceding paragraph.
            true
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
            delimiter,
            minimum_indent,
            empty_item_minimum_indent,
            first_leading_limit,
            opening_bullets,
        }
    }

    // A marker that cannot interrupt a paragraph may still start a nested
    // list when a table delimiter makes the parser end that paragraph.
    #[cold]
    fn list_delimiter(&self, blocks: &[Block], previous: &Block) -> Option<NonZeroU32> {
        let block = &blocks[0];
        let row = block
            .lines
            .get(1)
            .or_else(|| blocks.get(1)?.lines.first())?;
        if is_table_delimiter_row(self.text(row.content))
            && !has_blank_line(self.text(previous.span().end..block.span().start))
            && !interrupts_paragraph(self.text(block.lines.first()?.content))
        {
            // The delimiter follows the opening line, so its offset cannot be zero.
            NonZeroU32::new(row.raw.start)
        } else {
            None
        }
    }

    fn item_number(&self, item: &ListItem) -> Option<u32> {
        self.text(item.marker)
            .trim_end_matches(['.', ')'])
            .parse::<u32>()
            .ok()
    }

    pub(super) fn list(
        &mut self,
        list: &List,
        block: BlockLayout,
        before_marker: usize,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let start = list.start().unwrap_or(1);
        let item_number = |item: &ListItem| self.item_number(item);
        let use_ones = list.ordered
            && list.items.get(1).and_then(item_number) == Some(1)
            && (start != 0 || list.items.get(2).and_then(item_number) == Some(1));
        let number_at = |index: usize| {
            if use_ones && index != 0 {
                1
            } else {
                start.saturating_add(index as u32).min(999_999_999)
            }
        };
        let parent_aligned = self.lists_aligned;
        if block.list.minimum_indent != 0 || list.ordered {
            self.lists_aligned = 0;
        }
        if block.list.minimum_indent == 0 && list.ordered {
            // Even the widest marker cannot reach a tab stop beyond its
            // digits, delimiter and four allowed padding spaces.
            let largest = start.max(number_at(list.items.len().saturating_sub(1)));
            let max_marker = ordered_marker_width(largest) as u8;
            for width in
                (*self.tab_widths.start()).max(2)..=(*self.tab_widths.end()).min(max_marker + 4)
            {
                let bit = 1 << width;
                if parent_aligned & bit != 0 && self.is_aligned_list(list, number_at, width.into())
                {
                    self.lists_aligned |= bit;
                }
            }
        }
        // Only a list whose opening depends on a delimiter needs a root
        // boundary. Keep its first-item rules out of the ordinary item loop.
        let result = if block.list.delimiter.is_some() {
            writer.mark_as_root(|writer| {
                self.list_items::<true>(list, block, before_marker, number_at, writer)
            })
        } else {
            self.list_items::<false>(list, block, before_marker, number_at, writer)
        };
        self.lists_aligned = parent_aligned;
        result
    }

    fn list_items<const PRESERVE_OPENING: bool>(
        &mut self,
        list: &List,
        block: BlockLayout,
        before_marker: usize,
        number_at: impl Fn(usize) -> u32,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let layout = block.list;
        // An ordinary item writes a marker, space, alignment pair, paragraph
        // and line break. Reserve once for the list, including recorded lists.
        writer.reserve_instructions(6 * list.items.len());
        let mut separated = false;
        let leading_limit = 3usize.saturating_sub(before_marker);
        let mut max_leading =
            [layout.first_leading_limit.min(leading_limit) as u8; IndentWidth::MAX as usize + 1];
        for (index, item) in list.items.iter().enumerate() {
            let blocks = item.blocks.as_slice();
            let needs_delimiter = index == 0 && PRESERVE_OPENING;
            let marker_len = source_marker_len(item);
            let mut children = blocks
                .iter()
                .filter(|block| !matches!(block.kind, BlockKind::Blank));
            let first = children.next();
            let next = list.items.get(index + 1);
            let blank_after =
                next.is_some_and(|next| has_blank_line(self.text(item.span.end..next.span.start)));
            let mut loose = blank_after;
            let mut adjacent_lists = false;
            let mut minimum_indent = if first.is_some() {
                layout.minimum_indent
            } else {
                layout.empty_item_minimum_indent
            };
            if needs_delimiter
                && let Some(row) = first.and_then(|block| block.lines.get(1))
                && row.lazy
            {
                // Keep a lazy delimiter outside the item even if numbering
                // shortens the marker. Its spaces can be part of a code span.
                minimum_indent = minimum_indent.max(row.indent(self.document.source) + 1);
            }
            let mut definition_indent = 0;
            let mut may_replay_html = first.is_some_and(|child| formats_children(&child.kind));
            if let Some(mut before) = first {
                for child in children {
                    adjacent_lists |= matches!(before.kind, BlockKind::List(_))
                        && matches!(child.kind, BlockKind::List(_));
                    loose =
                        loose || has_blank_line(self.text(before.span().end..child.span().start));
                    if matches!(child.kind, BlockKind::Html)
                        && let Some(line) = lazy_html_opening(before, child)
                    {
                        if line.starts_lazy_html(self.document.source) {
                            // The opening must fall short of the item's continuation indent.
                            let indent = line.indent(self.document.source) + 1;
                            if matches!(before.kind, BlockKind::Definition(_)) {
                                definition_indent = definition_indent.max(indent);
                            } else {
                                minimum_indent = minimum_indent.max(indent);
                            }
                        } else {
                            may_replay_html = true;
                        }
                    } else if formats_children(&child.kind) {
                        may_replay_html = true;
                    }
                    before = child;
                }
            }
            // Loose items already separate a definition from HTML with a blank line.
            if !loose {
                minimum_indent = minimum_indent.max(definition_indent);
            }
            let (max_padding, starts_on_next_line) = match first {
                None => (1, false),
                Some(_) if needs_delimiter && matches!(blocks[0].kind, BlockKind::Blank) => {
                    (1, true)
                }
                Some(_) if needs_separate_marker(blocks, self.document.source) => (1, true),
                Some(block)
                    if block
                        .preserved_indented_code(self.document.source)
                        .is_some() =>
                {
                    (1, false)
                }
                Some(Block { kind, lines, .. })
                    if prints_verbatim(kind)
                        && !matches!(kind, BlockKind::Extension(BlockExtension::Liquid { .. }))
                        && lines
                            .first()
                            .is_some_and(|line| line.indent(self.document.source) != 0) =>
                {
                    // On the marker line, verbatim indentation would count as item padding.
                    (1, true)
                }
                Some(Block {
                    kind: BlockKind::Extension(BlockExtension::Math { body, .. }),
                    ..
                }) if self.document.dialect() == Dialect::Extended => {
                    let padding = self.math_padding(body);
                    let widest_marker = if list.ordered {
                        marker_len.max(ordered_marker_width(number_at(index)))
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
            let number = list.ordered.then(|| number_at(index));
            let marker = MarkerLayout {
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
                needs_continuation: blocks.len() > 1,
                needs_delimiter,
                last: next.is_none(),
            };
            let delimiter = if layout.alternate_marker { ')' } else { '.' };
            let original_marker = number.and_then(|n| {
                let source = self.text(item.marker);
                (source.ends_with(delimiter) && self.item_number(item) == Some(n)).then_some(source)
            });
            let write = |formatter: &mut Self, writer: &mut Writer<'a>, columns: ItemSpacing| {
                let ItemSpacing {
                    marker: width,
                    leading,
                    padding,
                    continuation,
                } = columns;
                let indent = columns.indent();
                let marker = if let Some(number) = number {
                    if let Some(original) = original_marker.filter(|s| s.len() == width) {
                        Cow::Borrowed(original)
                    } else {
                        let digits = width - 1;
                        Cow::Owned(format!("{number:0digits$}{delimiter}"))
                    }
                } else if layout.alternate_marker {
                    Cow::Borrowed("*")
                } else {
                    Cow::Borrowed("-")
                };
                writer.text(&"   "[..leading]);
                writer.text(marker);
                if let Some(first) = first {
                    if !starts_on_next_line {
                        writer.text(&"    "[..padding]);
                    }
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
                    let mut item_layout = ItemLayout {
                        loose,
                        needs_loose_separator: false,
                        quote_end: if next.is_none() {
                            block.quote_end
                        } else {
                            QuoteEnd::None
                        },
                        alternate_marker: layout.alternate_marker,
                        opening_bullets: (!starts_on_next_line).then_some(opening_bullets),
                        continuation_indent: &"   "[..continuation],
                        task: item.task,
                    };
                    // A blank anywhere in the list preserves its paragraph wrappers.
                    // Only the last item can need a gap between two child lists.
                    if adjacent_lists && loose && !separated && next.is_none() {
                        item_layout.needs_loose_separator =
                            !formatter.has_item_separator(blocks, item_layout);
                    }
                    let container = Container::Item(item_layout);
                    let changed_width = may_replay_html
                        && formatter.original_item_widths
                        && !formatter.item_width_matches(item, first, before_marker + indent);
                    if changed_width {
                        formatter.original_item_widths = false;
                    }
                    let result =
                        formatter.aligned(Prefix::Columns(indent), writer, |formatter, writer| {
                            if starts_on_next_line {
                                writer.hard_line();
                            }
                            let delimiter = if index == 0 {
                                layout.delimiter.or(block.inherited_delimiter)
                            } else {
                                None
                            };
                            formatter.nested_blocks(blocks, container, delimiter, writer)
                        });
                    if changed_width {
                        formatter.original_item_widths = true;
                    }
                    result?;
                }
                Ok(())
            };
            self.item_variants(writer, marker, &mut max_leading, write)?;
            if next.is_some() {
                writer.literal_line_with_indent();
                // At the parent margin a blank after the opening item can
                // turn a paragraph continuation into a second list.
                if loose && (!needs_delimiter || blank_after) {
                    separated = true;
                    self.blank_line(writer);
                }
            }
        }
        Ok(())
    }

    fn has_item_separator(&self, blocks: &[Block], item: ItemLayout) -> bool {
        let mut previous = None;
        let mut ignored = false;
        for (index, block) in blocks.iter().enumerate() {
            if matches!(block.kind, BlockKind::Blank) {
                continue;
            }
            if let Some(before) = previous
                && self.needs_blank_line(
                    &blocks[..index],
                    before,
                    block,
                    Container::Item(item),
                    ignored,
                )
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
        number_at: impl Fn(usize) -> u32,
        tab_width: usize,
    ) -> bool {
        let marker_width = |index| ordered_marker_width(number_at(index));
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
        for (index, item) in list.items.iter().enumerate() {
            let width = marker_width(index);
            let padding = marker_padding(width, tab_width);
            if padding == 1 {
                continue;
            }
            let Some(first) = item
                .blocks
                .iter()
                .find(|b| !matches!(b.kind, BlockKind::Blank))
            else {
                continue;
            };
            if matches!(first.kind, BlockKind::IndentedCode(_)) {
                continue;
            }
            let gap = self.text(item.marker.end..first.span().start);
            let padded = gap
                .as_bytes()
                .get(..2)
                .is_some_and(|bytes| bytes.iter().all(u8::is_ascii_whitespace));
            // A child list forces the outer marker to the first tab stop.
            // Only an explicit gap on the marker line that can be carried
            // over to another item can signal alignment on the next pass.
            if matches!(first.kind, BlockKind::List(_))
                && width + 1 < tab_width
                && (list.items.len() == 1
                    || !padded
                    || gap.len() == padding
                    || gap.contains(['\r', '\n']))
            {
                continue;
            }
            return padded;
        }
        false
    }
}

fn marker_padding(width: usize, tab_width: usize) -> usize {
    if tab_width == 0 {
        return 1;
    }
    let extra = (tab_width - (width + 1) % tab_width) % tab_width;
    if extra <= 3 { 1 + extra } else { 1 }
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
                BlockExtension::Liquid { .. }
                    | BlockExtension::Alert { .. }
                    | BlockExtension::DescriptionList { .. }
            )
    )
}

// Preserve a marker-only line when the nested list needs its own leading
// spaces to keep a following block outside the list.
fn needs_separate_marker(blocks: &[Block], source: &str) -> bool {
    let [opening, first, rest @ ..] = blocks else {
        return false;
    };
    matches!(opening.kind, BlockKind::Blank)
        && matches!(&first.kind, BlockKind::List(inner)
            if minimum_list_indent_before(inner, rest, source, false, 0) != 0)
}

fn minimum_list_indent_before(
    list: &List,
    following: &[Block],
    source: &str,
    unformatted: bool,
    before_marker: usize,
) -> usize {
    let mut siblings = following
        .iter()
        .filter(|b| !matches!(b.kind, BlockKind::Blank));
    let Some(block) = siblings.next() else {
        return 0;
    };
    let required = if unformatted || prints_verbatim(&block.kind) {
        block.lines.first().map_or(0, |line| line.indent(source)) + 1
    } else if let BlockKind::List(next) = &block.kind
        && let [item] = next.items.as_slice()
        && let Some(after) = siblings.next()
    {
        // A single-item list may itself need leading spaces to clear a code
        // block. Keep those spaces outside the preceding item's body.
        let padding = match item
            .blocks
            .iter()
            .find(|b| !matches!(b.kind, BlockKind::Blank))
        {
            Some(first) if first.preserved_indented_code(source).is_some() => 1,
            _ => 4,
        };
        indentation_before_code(after, source).saturating_sub(source_marker_len(item) + padding) + 1
    } else {
        indentation_before_code(block, source)
    };
    let shortest_item = if list.ordered { 3 } else { 2 };
    let indent = required.saturating_sub(before_marker);
    if indent > shortest_item { indent } else { 0 }
}
