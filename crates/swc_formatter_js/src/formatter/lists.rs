//! Comma-separated lists own the punctuation between syntax items and at the closing delimiter.

mod separator;
mod sequence;

pub(super) use sequence::{DelimitedSequence, ListPosition, SequenceHead};

use super::Formatter;
use super::comments::{
    CommentBinding, CommentRunLayout, SourceSeparatorPacket, SourceSeparatorTransition,
};
use super::diagnostics::TerminalCloseBoundary;
use super::line_layout::{FlatSeparator, LineConstraint};
use super::lint_lines::{CommentDirective, LintLineDirective};
use super::source::is_source_horizontal_whitespace;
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
    ModuleSpecifier(Span),
    Elision {
        node: Option<Span>,
        holes: usize,
    },
}

impl FollowingItem {
    fn node(self) -> Option<Span> {
        match self {
            Self::End | Self::ResolvedTerminal(_) => None,
            Self::Node(span) | Self::ModuleSpecifier(span) => Some(span),
            Self::Elision { node, .. } => node,
        }
    }

    fn suppression(
        self,
        formatter: &Formatter<'_, '_>,
        item: Span,
        list_end: u32,
    ) -> Option<DelimitedSuppression> {
        let (end, owner) = match self {
            Self::ResolvedTerminal(source) => return Some(source),
            _ if !formatter.has_suppression => return None,
            Self::End | Self::Elision { node: None, .. } => (list_end, DelimitedFollowing::End),
            Self::Node(node)
            | Self::Elision {
                node: Some(node), ..
            } => (node.start, DelimitedFollowing::Node),
            Self::ModuleSpecifier(node) => (node.start, DelimitedFollowing::ModuleSpecifier),
        };
        formatter.delimited_suppression(item, end, owner)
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
    Terminal(TerminalCloseBoundary),
    SourceComma(TerminalCloseBoundary),
    Fixed(LineConstraint),
}

impl DelimitedClose {
    fn terminal(self) -> Option<TerminalCloseBoundary> {
        match self {
            Self::Terminal(boundary) | Self::SourceComma(boundary) => Some(boundary),
            Self::Source | Self::Fixed(_) => None,
        }
    }

    pub(super) fn constraint(
        self,
        formatter: &Formatter<'_, '_>,
        end: u32,
        close: u32,
    ) -> LineConstraint {
        match self {
            Self::Source => formatter.line_constraint(end, close),
            Self::Terminal(boundary) | Self::SourceComma(boundary) => {
                formatter.terminal_close_constraint(boundary, end)
            }
            Self::Fixed(constraint) => constraint,
        }
    }
}

/// How far a runtime list's source-line constraint reaches into its operands.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RuntimeItemProtection {
    /// Preserve source operands on either side of a protected separator.
    AdjacentOperands,
    /// Preserve an operand that fits wholly on the source line.
    ContainedOperand,
    /// The operand can format independently from its covered separator.
    Separator,
}

pub(super) struct ItemOpening {
    pub(super) head: CommentRunLayout,
    /// The preceding boundary's certificate for borrowing the leading comment packet.
    pub(super) separator_transition: Option<SourceSeparatorTransition>,
    pub(super) protect_lint_lines: bool,
    pub(super) layout: ListLayout,
}

impl ItemOpening {
    fn source(transition: Option<SourceSeparatorTransition>) -> Self {
        Self {
            head: CommentRunLayout::Source,
            separator_transition: transition,
            protect_lint_lines: false,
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
    suppression: Option<DelimitedSuppression>,
    separator_spacing: SeparatorSpacing,
    layout: ListLayout,
    /// A source-owned separator also publishes the next item's content mode.
    source_following_mode: Option<ContentMode>,
}

impl PreparedItem {
    pub(super) fn item_end(&self) -> u32 {
        self.item_span.end
    }

    pub(super) fn retain_coverage_gap(&mut self) {
        self.source_following_mode.get_or_insert_with(|| {
            self.suppression
                .map_or(ContentMode::Formatted, |source| source.following)
        });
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

    /// The comma list keeps its inline line comment when an initializer considers moving another.
    pub(super) fn owns_trailing_line(&self, formatter: &Formatter<'_, '_>) -> bool {
        let gap = self.trailing_gap();
        let comments = formatter.source_comments_in_range(gap);
        if comments.is_empty() {
            return false;
        }
        let following = self.following.node().map(|next| next.start);
        formatter
            .trailing_list_comments(gap, comments, following)
            .last()
            .is_some_and(|comment| comment.kind == CommentKind::Line)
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
        self.mode = DelimitedSuppression::item_mode(self.item_span, mode, self.suppression);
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
    OwnLineComment,
    TrailingLine,
    Source(LineConstraint),
}

impl Separator {
    fn line_constraint(self, fallback: LineConstraint) -> LineConstraint {
        match self {
            Self::Source(constraint) => constraint,
            // An owned line suffix must flush before the next item, even in a fill.
            Self::TrailingLine => LineConstraint::NewLine(1),
            _ => fallback,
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
    /// The closing layout is independent of the consumed source frontier in `end`.
    pub(super) terminal_close: Option<LineConstraint>,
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

    pub(super) fn separator(
        self,
        separator: Separator,
        constraint: LineConstraint,
        writer: &mut Writer<'_>,
    ) {
        self.entry(writer, |writer| {
            separator
                .line_constraint(constraint)
                .write(writer, FlatSeparator::Space, |writer| {
                    match (self, separator) {
                        (Self::Fill, Separator::EmptyLine) => {
                            writer.hard_line();
                            writer.hard_line();
                        }
                        (Self::Fill, Separator::OwnLineComment) => writer.hard_line(),
                        (_, Separator::EmptyLine) => {
                            writer.line();
                            writer.soft_line();
                        }
                        _ => writer.line(),
                    }
                })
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
            && self.line_constraint(start, end).allows_inline()
    }

    /// A plain list has a soft opening. If a lint line keeps its first
    /// comment beside the opener, separate the two tokens on that line.
    pub(super) fn write_list_opening(
        &self,
        content: Span,
        covered: Option<LineConstraint>,
        writer: &mut Writer<'ast>,
    ) {
        let opening = match covered {
            Some(LineConstraint::SameLine) => {
                return self.write_inline_list_comment_space(content, writer);
            }
            Some(line) => line,
            None => self.opening_line_constraint(content),
        };
        opening.write_breakable(writer, FlatSeparator::Empty);
    }

    #[cold]
    fn write_inline_list_comment_space(&self, content: Span, writer: &mut Writer<'ast>) {
        let Some(comment) = self.source_comments_in_range(content).first() else {
            return;
        };
        let gap = self.source(Span::new(content.start, comment.span.start));
        // A directly adjacent block can hug the opener.
        if (comment.kind == CommentKind::Line || !gap.is_empty())
            && gap.chars().all(is_source_horizontal_whitespace)
        {
            writer.space();
        }
    }

    /// With no list items, the delimiters themselves own both sides of the
    /// directive packet. A block marker can govern the line of either delimiter.
    pub(super) fn format_empty_list_comments(
        &self,
        content: Span,
        comments: &'ast [Comment],
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let Some((first, last)) = comments.first().zip(comments.last()) else {
            self.opening_line_constraint(content)
                .write(writer, FlatSeparator::Empty, |_| {});
            return Ok(());
        };
        let lint = self.has_line_directive_in(content);
        let gap = |start, end, spacing, writer: &mut Writer<'ast>| {
            if lint && self.lint_gap_is_covered(start - 1, end) {
                self.write_coverage_gap(Span::new(start, end), spacing, writer);
            } else {
                self.line_constraint(start, end)
                    .write_breakable(writer, FlatSeparator::Empty);
            }
        };
        writer.indent(|writer| {
            let spacing = FlatSeparator::space_if(
                first.kind == CommentKind::Line || first.span.start != content.start,
            );
            gap(content.start, first.span.start, spacing, writer);
            let layout = if lint || self.diagnostic_range_is_sensitive(content) {
                CommentRunLayout::Source
            } else {
                CommentRunLayout::Lines
            };
            self.format_comment_run(comments, layout, writer)
        })?;
        gap(last.span.end, content.end, FlatSeparator::Empty, writer);
        if comments
            .iter()
            .any(|comment| comment.kind == CommentKind::Line)
        {
            writer.break_parent();
        }
        Ok(())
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

    fn prepare_list_item(
        &self,
        item_span: Span,
        following: FollowingItem,
        span: Span,
        trailing_comma: TrailingCommaPolicy,
        leading_mode: ContentMode,
        layout: ListLayout,
    ) -> PreparedItem {
        let suppression = following.suppression(self, item_span, span.end);
        PreparedItem {
            item_span,
            following,
            span,
            mode: DelimitedSuppression::item_mode(item_span, leading_mode, suppression),
            omit_source_terminal_comma: false,
            trailing_comma,
            suppression,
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
        if item.suppression.is_some()
            || self.source_content_mode(item.leading_gap()) == ContentMode::Verbatim
        {
            return None;
        }
        self.source_separator_packet(comments, item.item_span, opening.separator_transition)
    }

    pub(super) fn write_delimited_item_comments(
        &mut self,
        item: &PreparedItem,
        opening: ItemOpening,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let gap = item.leading_gap();
        let leading = self.comments.claim_between(gap)?;
        if !leading.is_empty() {
            let packet = self.delimited_item_comment_packet(item, leading, &opening);
            self.format_list_item_opening(
                gap,
                item.item_span,
                leading,
                packet.as_ref(),
                opening,
                writer,
            )?;
        }
        Ok(())
    }

    pub(super) fn format_list_item_opening(
        &self,
        spacing: Span,
        item: Span,
        leading: &'ast [Comment],
        packet: Option<&SourceSeparatorPacket<'ast>>,
        opening: ItemOpening,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let source_marker = opening.protect_lint_lines
            && leading.last().is_some_and(|&comment| {
                matches!(
                    self.comment_directive(comment),
                    Some(CommentDirective::LintLine(LintLineDirective::SameLine))
                ) && self.source_line_breaks(comment.span.start, comment.span.end) == 0
            });
        let source_head = source_marker
            || opening.head.is_source()
            || !matches!(
                self.comment_binding(leading, spacing, Some(item)),
                CommentBinding::Unbound
            );
        let layout = if source_head {
            CommentRunLayout::Source
        } else {
            opening.head
        };
        self.format_comment_run_with_source_packet(leading, layout, packet, writer)?;
        if source_head && let Some(last) = leading.last() {
            let end = item.start;
            if source_marker {
                self.source_line_constraint(last.span.end, end).write(
                    writer,
                    FlatSeparator::Space,
                    |_| {},
                );
            } else {
                self.comment_gap_after_with_packet(*last, end, packet, writer);
            }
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
            let before = item.owns_trailing_line(formatter);
            formatter.comments.claim(formatter.ast.comments()).unwrap();
            (before, item.owns_trailing_line(formatter))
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
