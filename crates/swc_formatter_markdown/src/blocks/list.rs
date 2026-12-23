use std::{borrow::Cow, num::NonZeroU32};

use crate::document::{Block, BlockExtension, BlockKind, List, ListItem};
use swc_next_formatter_core::Writer;
use swc_next_formatter_host::EmbeddedError;
use swc_next_markdown_parser::{
    Dialect, Ignore, Task, interrupts_paragraph, is_table_delimiter_row,
};

use super::{
    BlockLayout, Container, QuoteEnd, has_blank_line, indentation_before_code, inline_math_width,
    lazy_html_opening,
};
use crate::{Formatter, Prefix, ProseWrap};

pub(super) fn source_marker_len(item: &ListItem) -> usize {
    (item.marker.end - item.marker.start) as usize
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

    pub(super) fn list(
        &mut self,
        list: &List,
        block: BlockLayout,
        before_marker: usize,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let start = list.start().unwrap_or(1);
        let item_number = |item: &ListItem| {
            self.text(item.marker)
                .trim_end_matches(['.', ')'])
                .parse::<u32>()
                .ok()
        };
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
        self.lists_aligned = parent_aligned
            && block.list.minimum_indent == 0
            && self.is_aligned_list(list, number_at);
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
        let tab_width = usize::from(self.context.print_options().indent_width.value());
        let mut separated = false;
        let leading_limit = 3usize.saturating_sub(before_marker);
        let mut max_leading = layout.first_leading_limit.min(leading_limit);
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
                        marker_len.max(number_at(index).checked_ilog10().unwrap_or(0) as usize + 2)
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
            let marker = if list.ordered {
                let number = number_at(index);
                let delimiter = if layout.alternate_marker { ')' } else { '.' };
                // Only the final nonempty item can absorb a following code block.
                // Keep enough digits when the available leading spaces, delimiter,
                // and the permitted separator still fall short.
                let digits = if needs_delimiter {
                    // Extra padding would signal an aligned list on the next pass.
                    minimum_indent
                        .saturating_sub(2)
                        .min(marker_len.saturating_sub(1))
                } else if index + 1 == list.items.len() && first.is_some() {
                    minimum_indent
                        .saturating_sub(max_leading + 1 + max_padding)
                        .min(marker_len.saturating_sub(1))
                } else {
                    0
                };
                Cow::Owned(format!("{number:0digits$}{delimiter}"))
            } else if layout.alternate_marker {
                Cow::Borrowed("*")
            } else {
                Cow::Borrowed("-")
            };
            let aligned_padding = if list.ordered && self.lists_aligned {
                marker_padding(marker.len(), tab_width)
            } else {
                1
            };
            let padding = minimum_indent
                .saturating_sub(marker.len())
                .max(aligned_padding)
                .min(max_padding);
            // Only the last item needs the full margin protecting the next block.
            let limit = if next.is_none() {
                leading_limit
            } else {
                max_leading
            };
            let leading = minimum_indent
                .saturating_sub(marker.len() + padding)
                .min(limit);
            let marker_end = leading + marker.len();
            let hanging = tab_width.saturating_sub(marker_end + padding).min(3);
            let starts_with_list =
                first.is_some_and(|child| matches!(child.kind, BlockKind::List(_)));
            let (padding, continuation) = if starts_with_list {
                // The opening child list sets the column for its siblings. Only
                // spaces that fit in the outer marker padding belong to that column.
                ((padding + hanging).min(max_padding), 0)
            } else {
                (padding, hanging)
            };
            let indent = marker_end + padding;
            // Keep the next marker outside this item's content column.
            max_leading = indent.saturating_sub(1).min(leading_limit);
            writer.text(&"   "[..leading]);
            writer.text(marker);
            if let Some(first) = first {
                if !starts_on_next_line {
                    writer.text(&"    "[..padding]);
                }
                // Parsed items fit three leading spaces, nine digits, a delimiter and four
                // spaces of padding. A caller-edited marker can require a wider prefix.
                const ITEM_INDENT: &str = "                 ";
                let prefix = ITEM_INDENT
                    .get(..indent)
                    .unwrap_or_else(|| self.context.allocator().alloc_str(&" ".repeat(indent)));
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
                        !self.has_item_separator(blocks, item_layout);
                }
                let container = Container::Item(item_layout);
                let changed_width = may_replay_html
                    && self.original_item_widths
                    && !self.item_width_matches(item, first, before_marker + indent);
                if changed_width {
                    self.original_item_widths = false;
                }
                let result = self.aligned(Prefix::Indent(prefix), writer, |formatter, writer| {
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
                    self.original_item_widths = true;
                }
                result?;
            }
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

    fn is_aligned_list(&self, list: &List, number_at: impl Fn(usize) -> u32) -> bool {
        if !list.ordered {
            return true;
        }
        let tab_width = usize::from(self.context.print_options().indent_width.value());
        let marker_width = |index| number_at(index).checked_ilog10().unwrap_or(0) as usize + 2;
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
