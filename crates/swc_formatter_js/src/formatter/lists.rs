//! Comma-separated lists own the punctuation between syntax items and at the closing delimiter.

mod separator;
mod sequence;

pub(super) use sequence::{DelimitedSequence, ListPosition, SequenceHead};

use super::Formatter;
use super::comments::{
    CommentRunLayout, GapOwnership, SourceSeparatorPacket, SourceSeparatorTransition,
};
use super::line_layout::{FlatSeparator, LineConstraint};

use super::suppression::{ContentMode, DelimitedFollowing, DelimitedSuppression};
use crate::{
    FormatError,
    document::{ConditionTarget, Writer},
};
use swc_next_ecma_ast::{Comment, CommentKind, Span};

#[derive(Clone, Copy)]
pub(super) enum FollowingItem {
    End,
    /// The enclosing syntax prepared the real owner beyond this closing delimiter.
    ResolvedTerminal(DelimitedSuppression),
    Node(Span),
    Elision {
        node: Option<Span>,
        holes: usize,
    },
}

impl FollowingItem {
    fn node(self) -> Option<Span> {
        match self {
            Self::End | Self::ResolvedTerminal(_) => None,
            Self::Node(span) => Some(span),
            Self::Elision { node, .. } => node,
        }
    }

    fn ownership(
        self,
        formatter: &Formatter<'_, '_>,
        item: Span,
        list_end: u32,
    ) -> Option<GapOwnership> {
        let (end, owner) = match self {
            Self::ResolvedTerminal(_) => return None,
            Self::End | Self::Elision { node: None, .. } => (list_end, DelimitedFollowing::End),
            Self::Node(node)
            | Self::Elision {
                node: Some(node), ..
            } => (node.start, DelimitedFollowing::Node),
        };
        formatter.delimited_ownership(item, end, owner)
    }

    fn suppression(self, item: Span, owners: Option<GapOwnership>) -> Option<DelimitedSuppression> {
        match self {
            Self::ResolvedTerminal(source) => Some(source),
            _ => owners.and_then(|gap| DelimitedSuppression::from_owners(item, gap)),
        }
    }
}

/// The real terminal item owns its comma before the following comments.
#[derive(Clone, Copy)]
pub(super) enum TrailingCommaPolicy {
    Forbidden,
    IfBreak(ConditionTarget),
    Required,
}

impl TrailingCommaPolicy {
    pub(super) fn optional(allowed: bool) -> Self {
        if allowed {
            Self::IfBreak(ConditionTarget::Current)
        } else {
            Self::Forbidden
        }
    }
}

/// The list's real closing owner also governs its optional terminal comma.
#[derive(Clone, Copy)]
pub(super) enum DelimitedClose {
    Source,
    Fixed(LineConstraint),
}

impl DelimitedClose {
    pub(super) fn constraint(self) -> LineConstraint {
        match self {
            Self::Source => LineConstraint::Unconstrained,
            Self::Fixed(constraint) => constraint,
        }
    }
}

pub(super) enum ItemHead {
    First,
    Source,
    Grouped,
}

pub(super) struct ItemOpening {
    pub(super) head: ItemHead,
    /// The preceding boundary's certificate for borrowing the leading comment packet.
    pub(super) separator_transition: Option<SourceSeparatorTransition>,
    pub(super) layout: ListLayout,
}

impl ItemOpening {
    fn source(transition: Option<SourceSeparatorTransition>) -> Self {
        Self {
            head: ItemHead::Source,
            separator_transition: transition,
            layout: ListLayout::Lines,
        }
    }
}

#[derive(Clone, Copy)]
enum SeparatorSpacing {
    SourcePacket,
    Canonical { keep_before_leading_comment: bool },
    ItemEnd { empty_line: bool },
}

impl SeparatorSpacing {
    fn empty_line(
        self,
        has_leading_comment: bool,
        source_owned: impl FnOnce() -> bool,
        source_empty: impl FnOnce() -> bool,
    ) -> bool {
        match self {
            Self::SourcePacket => source_empty(),
            Self::Canonical {
                keep_before_leading_comment,
            } => {
                (keep_before_leading_comment && has_leading_comment || source_owned())
                    && source_empty()
            }
            Self::ItemEnd { empty_line } => empty_line,
        }
    }
}

pub(super) struct PreparedItem {
    item_span: Span,
    following: FollowingItem,
    span: Span,
    pub(super) mode: ContentMode,
    trailing_comma: TrailingCommaPolicy,
    omit_source_terminal_comma: bool,
    owners: Option<GapOwnership>,
    separator_spacing: SeparatorSpacing,
    layout: ListLayout,
    /// A source-owned separator also publishes the next item's content mode.
    source_following_mode: Option<ContentMode>,
}

impl PreparedItem {
    fn suppression(&self) -> Option<DelimitedSuppression> {
        self.following.suppression(self.item_span, self.owners)
    }

    pub(super) fn leading_gap(&self) -> Span {
        Span::new(self.span.start, self.item_span.start)
    }

    pub(super) fn trailing_gap(&self) -> Span {
        Span::new(self.item_span.end, self.suffix_end())
    }

    /// A fill owns its entries. A line-separated array gives each element its own group.
    pub(super) fn write_array_element<'a, T>(
        &self,
        writer: &mut Writer<'a>,
        write: impl FnOnce(&mut Writer<'a>) -> T,
    ) -> T {
        match self.layout {
            ListLayout::Lines => writer.group(false, write),
            ListLayout::Fill => write(writer),
        }
    }

    pub(super) fn set_separator_empty_line(&mut self, empty_line: bool) {
        self.separator_spacing = SeparatorSpacing::ItemEnd { empty_line };
    }

    pub(super) fn suffix_end(&self) -> u32 {
        self.following
            .node()
            .map_or(self.span.end, |next| next.start)
    }

    pub(super) fn has_trailing_comments(&self, formatter: &Formatter<'_, '_>) -> bool {
        let gap = self.trailing_gap();
        if let Some(owners) = self.owners
            && matches!(self.following, FollowingItem::Node(_))
        {
            return owners.trailing_end > gap.start;
        }
        let comments = formatter.source_comments_in_range(gap);
        !comments.is_empty()
            && !formatter
                .trailing_list_comments(gap, comments, self.following.node().map(|next| next.start))
                .is_empty()
    }

    pub(super) fn set_canonical_separator_spacing(&mut self) {
        self.separator_spacing = SeparatorSpacing::Canonical {
            keep_before_leading_comment: false,
        };
    }

    pub(super) fn retain_spacing_before_leading_comments(&mut self) {
        self.separator_spacing = SeparatorSpacing::Canonical {
            keep_before_leading_comment: true,
        };
    }

    pub(super) fn set_trailing_comma(&mut self, policy: TrailingCommaPolicy) {
        self.trailing_comma = policy;
    }

    pub(super) fn omit_source_terminal_comma(&mut self) {
        self.omit_source_terminal_comma = true;
    }

    pub(super) fn set_leading_mode(&mut self, mode: ContentMode) {
        self.mode = DelimitedSuppression::item_mode(self.item_span, mode, self.suppression());
    }
}

#[derive(Clone, Copy)]
pub(super) enum ListLayout {
    Lines,
    Fill,
}

#[derive(Clone, Copy)]
pub(super) enum Separator {
    Line,
    EmptyLine,
    HardLine,
    Source(LineConstraint),
}

impl Separator {
    /// An empty line between items expands the enclosing group.
    pub(super) fn write_grouped(self, writer: &mut Writer<'_>) {
        if matches!(self, Self::EmptyLine) {
            writer.break_parent();
        }
        ListLayout::Lines.separator(self, writer);
    }

    pub(super) fn write_fixed(self, writer: &mut Writer<'_>) {
        match self {
            Self::Line | Self::EmptyLine => writer.space(),
            _ => ListLayout::Lines.separator(self, writer),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum ElisionLayout {
    Formatted,
    /// The preceding real separator has already been emitted. Comments before
    /// it can still belong to this slot, so retain a separate token frontier.
    Located {
        comma: u32,
        separator: u32,
    },
    Source(usize),
}

#[derive(Clone, Copy)]
pub(super) struct ItemBoundary {
    pub(super) end: u32,
    pub(super) separator: Separator,
    pub(super) following_mode: ContentMode,
    pub(super) elisions: ElisionLayout,
    pub(super) transition: Option<SourceSeparatorTransition>,
}

impl ListLayout {
    pub(super) fn entry<'a, T>(
        self,
        writer: &mut Writer<'a>,
        write: impl FnOnce(&mut Writer<'a>) -> T,
    ) -> T {
        match self {
            Self::Lines => write(writer),
            Self::Fill => writer.fill_entry(write),
        }
    }

    pub(super) fn separator(self, separator: Separator, writer: &mut Writer<'_>) {
        self.entry(writer, |writer| match separator {
            Separator::Line => writer.line(),
            Separator::EmptyLine => match self {
                Self::Fill => {
                    writer.hard_line();
                    writer.hard_line();
                }
                Self::Lines => {
                    writer.line();
                    writer.soft_line();
                }
            },
            Separator::HardLine => writer.hard_line(),
            Separator::Source(line) => line.write_breakable(writer, FlatSeparator::Space),
        });
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    /// A compact layout joins both sides of any intervening comma.
    /// Leave boundaries with comments to the ordinary list layout.
    pub(super) fn list_boundary_allows_inline(&self, start: u32, end: u32) -> bool {
        if start == end {
            return true;
        }
        !self.source_has_comment_in_range(Span::new(start, end))
    }

    pub(super) fn write_list_opening(&self, gap: Span, writer: &mut Writer<'ast>) {
        self.child_opening_constraint(gap)
            .write(writer, FlatSeparator::Space, Writer::soft_line);
    }

    pub(super) fn format_empty_list_comments(
        &self,
        content: Span,
        comments: &'ast [Comment],
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if comments.is_empty() {
            return Ok(());
        }
        // With no item, the only required break is the one terminating a
        // line comment. A protected run keeps its source constraints.
        let bound = !self.comment_binding(comments, None).allows_relocation(None);
        writer.indent(|writer| {
            if bound {
                self.opening_comment_constraint(content).write(
                    writer,
                    FlatSeparator::Space,
                    Writer::soft_line,
                );
            } else {
                writer.soft_line();
            }
            self.format_comment_run(comments, CommentRunLayout::Lines, writer)
        })?;
        writer.soft_line();
        if comments
            .iter()
            .any(|&c| c.kind == CommentKind::Line || bound && self.comment_ends_line(c))
        {
            writer.break_parent();
        }
        Ok(())
    }

    pub(super) fn format_list_dangling(
        &self,
        previous_end: Option<u32>,
        comments: &[Comment],
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let Some(first) = comments.first() else {
            return Ok(());
        };
        let gap = previous_end.map(|end| self.comment_gap_constraint(end, first.span.start));
        if let Some(gap) = gap {
            gap.write_breakable(writer, FlatSeparator::Space);
        }
        // A hard line before the run already expands the closing delimiter.
        if !matches!(gap, Some(LineConstraint::NewLine(_)))
            && comments
                .iter()
                .any(|comment| comment.kind == CommentKind::Line)
        {
            writer.break_parent();
        }
        self.format_comment_run(comments, CommentRunLayout::Lines, writer)
    }

    pub(super) fn trailing_list_comments(
        &self,
        gap: Span,
        comments: &'ast [Comment],
        following_start: Option<u32>,
    ) -> &'ast [Comment] {
        let before_separator = self
            .find_comma(gap, comments)
            .map_or(comments.len(), |comma| {
                comments.partition_point(|comment| comment.span.end <= comma)
            });
        self.split_separator_comments(comments, before_separator, gap.start, following_start)
            .0
    }

    pub(super) fn prepare_delimited_item(
        &mut self,
        item_span: Span,
        following: FollowingItem,
        span: Span,
        trailing_comma: TrailingCommaPolicy,
        transition: Option<SourceSeparatorTransition>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedItem, FormatError> {
        self.prepare_delimited_item_with_comments(
            item_span,
            following,
            span,
            trailing_comma,
            ItemOpening::source(transition),
            writer,
        )
    }

    pub(super) fn prepare_delimited_item_with_comments(
        &mut self,
        item_span: Span,
        following: FollowingItem,
        span: Span,
        trailing_comma: TrailingCommaPolicy,
        opening: ItemOpening,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedItem, FormatError> {
        let mode = self.source_content_mode(Span::new(span.start, item_span.start));
        let item = self.prepare_list_item(
            item_span,
            following,
            span,
            trailing_comma,
            mode,
            opening.layout,
        );
        self.write_delimited_item_comments(&item, opening, writer)?;
        Ok(item)
    }

    #[cold]
    fn prepare_list_ownership(
        &self,
        item: Span,
        following: FollowingItem,
        end: u32,
        leading: ContentMode,
    ) -> (Option<GapOwnership>, ContentMode) {
        let owners = following.ownership(self, item, end);
        let suppression = following.suppression(item, owners);
        (
            owners,
            DelimitedSuppression::item_mode(item, leading, suppression),
        )
    }

    fn prepare_list_item(
        &self,
        item_span: Span,
        following: FollowingItem,
        span: Span,
        trailing_comma: TrailingCommaPolicy,
        leading_mode: ContentMode,
        layout: ListLayout,
    ) -> PreparedItem {
        // Only a directive needs the answer before the child is printed.
        // Ordinary gaps are resolved from the same source when emitting the separator.
        let (owners, mode) = if self.has_suppression {
            self.prepare_list_ownership(item_span, following, span.end, leading_mode)
        } else {
            (None, leading_mode)
        };
        PreparedItem {
            item_span,
            following,
            span,
            mode,
            omit_source_terminal_comma: false,
            trailing_comma,
            owners,
            separator_spacing: SeparatorSpacing::SourcePacket,
            layout,
            source_following_mode: None,
        }
    }

    pub(super) fn delimited_item_comment_packet(
        &self,
        item: &PreparedItem,
        comments: &'ast [Comment],
        opening: &ItemOpening,
    ) -> Option<SourceSeparatorPacket<'ast>> {
        if item.suppression().is_some()
            || self.source_content_mode(item.leading_gap()) == ContentMode::Verbatim
        {
            return None;
        }
        self.source_separator_packet(comments, item.item_span, opening.separator_transition)
    }

    #[inline]
    pub(super) fn write_delimited_item_comments(
        &mut self,
        item: &PreparedItem,
        opening: ItemOpening,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let leading = self.comments.claim_between(item.leading_gap())?;
        if leading.is_empty() {
            return Ok(());
        }
        self.format_delimited_item_head(item, leading, opening, writer)
    }

    #[cold]
    fn format_delimited_item_head(
        &self,
        item: &PreparedItem,
        leading: &'ast [Comment],
        opening: ItemOpening,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let packet = self.delimited_item_comment_packet(item, leading, &opening);
        self.format_list_item_opening(item.item_span, leading, packet.as_ref(), opening, writer)
    }

    pub(super) fn format_list_item_opening(
        &self,
        item: Span,
        leading: &'ast [Comment],
        packet: Option<&SourceSeparatorPacket<'ast>>,
        opening: ItemOpening,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let layout = match opening.head {
            ItemHead::Source => CommentRunLayout::Source,
            _ if !self.comment_binding(leading, None).allows_relocation(None) => {
                CommentRunLayout::Source
            }
            ItemHead::First => self.source_leading_layout(leading, item.start),
            ItemHead::Grouped => CommentRunLayout::GroupedLeading(item.start),
        };
        self.format_comment_run_with_source_packet(leading, layout, packet, writer)?;
        if layout.is_source()
            && let Some(last) = leading.last()
        {
            let end = item.start;
            self.comment_gap_after_with_packet(*last, end, packet, writer);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{FollowingItem, TrailingCommaPolicy};
    use crate::{document::Writer, formatter::test_support::with_first_expression};
    use swc_next_ecma_ast::Span;

    fn list_owns_line(source: &str) -> (bool, bool) {
        with_first_expression(source, |formatter, _| {
            let first = source.find("first").unwrap() as u32;
            let second = source.find("second").unwrap() as u32;
            let item = formatter
                .prepare_delimited_item(
                    Span::new(first, first + 5),
                    FollowingItem::Node(Span::new(second, second + 6)),
                    Span::new(first, second),
                    TrailingCommaPolicy::Forbidden,
                    None,
                    &mut Writer::new(formatter.allocator),
                )
                .unwrap();
            let before = item.has_trailing_comments(formatter);
            formatter.comments.claim(formatter.ast.comments()).unwrap();
            (before, item.has_trailing_comments(formatter))
        })
    }

    #[test]
    fn list_item_line_ownership() {
        assert_eq!(
            list_owns_line("run(first, // value\nsecond);"),
            (true, true)
        );

        assert_eq!(
            list_owns_line("run(first,\n// next\nsecond);"),
            (false, false)
        );
    }
}
