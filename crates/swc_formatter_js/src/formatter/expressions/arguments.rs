//! Shared source-ordered argument slots and comma/comment boundaries.

use super::callbacks::{SelectedArgument, TestCallback};
use super::calls::CallCallee;
use super::parentheses::{PreparedExpressionPlan, ResolvedExpressionHead};
use super::typescript::ExpressionTypeArguments;
use super::{
    AccessKind, ExpressionContext, ExpressionPosition, ExpressionRightEdge, Formatter,
    JsxCallbackContext, OperandIndent,
};
use crate::formatter::array_slots::ArrayItem;
use crate::formatter::comments::{
    ArrayCommentOwner, CommentBinding, CommentRoles, CommentRunLayout, ExpressionTail, NodeHead,
    PreparedSeparatorGap, PreparedTrailingRun, SourceSeparatorTransition,
};
use crate::formatter::diagnostics::{TerminalCloseBoundary, TerminalPacketClose};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lint_lines::RuntimeListLint;
use crate::formatter::lint_lines::{CommentDirective, LintLineDirective};
use crate::formatter::suppression::{
    ContentMode, DelimitedFollowing, DelimitedSuppression, SuppressionPosition,
};
use crate::{
    FormatError, TrailingCommas,
    document::{ConditionTarget, FlatFragment, Fragment, Writer},
};
use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrowFunctionExpression, CallExpression, Comment, CommentKind, Expr,
    ExprData, GetSpan, Span, SubRange,
};

#[derive(Clone, Copy)]
pub(in crate::formatter) enum FollowingItem {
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
}

/// The real terminal item owns its comma before the following comments.
#[derive(Clone, Copy)]
pub(in crate::formatter) enum TrailingCommaPolicy {
    Forbidden,
    IfBreak(ConditionTarget),
    Required,
}

/// The list's real closing owner also governs its optional terminal comma.
#[derive(Clone, Copy)]
pub(in crate::formatter) enum DelimitedClose {
    Source,
    Terminal(TerminalCloseBoundary),
    SourceComma(TerminalCloseBoundary),
    Fixed(LineConstraint),
    Lint {
        closing: LineConstraint,
        comma: Option<u32>,
    },
}

impl DelimitedClose {
    pub(in crate::formatter) fn constraint(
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
            Self::Fixed(constraint)
            | Self::Lint {
                closing: constraint,
                ..
            } => constraint,
        }
    }
}

struct ItemComments<'item, 'ast> {
    head: CommentRunLayout,
    array: Option<&'item mut ArrayCommentOwner<'ast>>,
    /// The preceding boundary's certificate for borrowing the leading comment packet.
    separator_transition: Option<SourceSeparatorTransition>,
    runtime: bool,
}

#[derive(Clone, Copy)]
enum SeparatorSpacing {
    SourcePacket,
    Canonical,
    ArgumentEnd { empty_line: bool },
}

impl SeparatorSpacing {
    fn for_attachment(self, ordinary: bool, source_packet: impl FnOnce() -> bool) -> Self {
        match (ordinary, self) {
            (false, _) => Self::SourcePacket,
            (true, Self::Canonical) if source_packet() => Self::SourcePacket,
            (_, spacing) => spacing,
        }
    }

    fn empty_line(self, source_packet: impl FnOnce() -> bool) -> bool {
        match self {
            Self::SourcePacket => source_packet(),
            Self::Canonical => false,
            Self::ArgumentEnd { empty_line } => empty_line,
        }
    }
}

pub(in crate::formatter) struct PreparedItem {
    item_span: Span,
    following: FollowingItem,
    span: Span,
    pub(in crate::formatter) mode: ContentMode,
    trailing_comma: TrailingCommaPolicy,
    omit_source_terminal_comma: bool,
    suppression: Option<DelimitedSuppression>,
    separator_spacing: SeparatorSpacing,
    layout: ArgumentLayout,
    /// The following node's gap retains its source punctuation and spacing.
    source_following: bool,
}

impl PreparedItem {
    pub(in crate::formatter) fn suffix_end(&self) -> u32 {
        self.following
            .node()
            .map_or(self.span.end, |next| next.start)
    }

    /// The comma list keeps its inline line comment when an initializer considers moving another.
    pub(in crate::formatter) fn owns_trailing_line(&self, formatter: &Formatter<'_, '_>) -> bool {
        let gap = Span::new(self.item_span.end, self.suffix_end());
        let comments = formatter.source_comments_in_range(gap);
        if comments.is_empty() {
            return false;
        }
        let following = self.following.node().map(|next| next.start);
        let (owned, _) = formatter.delimited_comment_owners(gap, comments, following);
        owned
            .last()
            .is_some_and(|comment| comment.kind == CommentKind::Line)
    }

    pub(in crate::formatter) fn set_canonical_separator_spacing(&mut self) {
        self.separator_spacing = SeparatorSpacing::Canonical;
    }

    pub(in crate::formatter) fn set_trailing_comma(&mut self, policy: TrailingCommaPolicy) {
        self.trailing_comma = policy;
    }

    pub(in crate::formatter) fn omit_source_terminal_comma(&mut self) {
        self.omit_source_terminal_comma = true;
    }

    pub(in crate::formatter) fn set_leading_mode(&mut self, mode: ContentMode) {
        self.mode = DelimitedSuppression::item_mode(self.item_span, mode, self.suppression);
    }
}

#[derive(Clone, Copy)]
pub(in crate::formatter) enum ArgumentLayout {
    Lines,
    Fill,
}

#[derive(Clone, Copy)]
pub(in crate::formatter) enum Separator {
    Line,
    EmptyLine,
    OwnLineComment,
    TrailingLine,
    Source(LineConstraint),
}

#[derive(Clone, Copy)]
pub(in crate::formatter) enum ElisionLayout {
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
struct TerminalPacket {
    closing: LineConstraint,
    /// The real comma, when the output policy owns it at this position.
    comma: Option<u32>,
}

struct PreparedElision {
    comma: u32,
    separator: u32,
    before_separator: usize,
}

impl PreparedElision {
    fn layout(self) -> ElisionLayout {
        ElisionLayout::Located {
            comma: self.comma,
            separator: self.separator,
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::formatter) struct ItemBoundary {
    pub(in crate::formatter) end: u32,
    pub(in crate::formatter) separator: Separator,
    pub(in crate::formatter) following_mode: ContentMode,
    pub(in crate::formatter) elisions: ElisionLayout,
    pub(in crate::formatter) transition: Option<SourceSeparatorTransition>,
    /// The closing layout is independent of the consumed source frontier in `end`.
    pub(in crate::formatter) terminal_close: Option<LineConstraint>,
}

impl ArgumentLayout {
    pub(in crate::formatter) fn entry<'a, T>(
        self,
        writer: &mut Writer<'a>,
        write: impl FnOnce(&mut Writer<'a>) -> T,
    ) -> T {
        match self {
            Self::Lines => write(writer),
            Self::Fill => writer.fill_entry(write),
        }
    }

    pub(in crate::formatter) fn separator(
        self,
        separator: Separator,
        constraint: LineConstraint,
        writer: &mut Writer<'_>,
    ) {
        self.entry(writer, |writer| {
            if let Separator::Source(constraint) = separator {
                constraint.write_breakable(writer, FlatSeparator::Space);
                return;
            }
            if matches!(separator, Separator::TrailingLine) {
                // Fill may choose a flat separator even in an expanded array.
                // A pending owned suffix must flush before the following item.
                writer.hard_line();
                return;
            }
            constraint.write(writer, FlatSeparator::Space, |writer| {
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
    pub(super) fn format_argument_item_with_array_comments(
        &mut self,
        slot: ArrayItem<Argument>,
        closing: TerminalCloseBoundary,
        trailing_comma: TrailingCommaPolicy,
        lint: RuntimeListLint,
        mut array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        let closing = matches!(slot.following, FollowingItem::End).then_some(closing);
        let mut item = self.prepare_delimited_item_with_comments(
            slot.span,
            slot.following,
            slot.remaining,
            !matches!(trailing_comma, TrailingCommaPolicy::Forbidden),
            ItemComments {
                head: CommentRunLayout::Source,
                array: array_comments.as_deref_mut(),
                separator_transition: slot.transition,
                runtime: lint.protect_items,
            },
            writer,
        )?;
        item.set_leading_mode(slot.mode);
        if lint.protect_items {
            self.protect_runtime_item(&mut item);
        }
        item.set_trailing_comma(trailing_comma);
        item.layout = slot.layout;
        if lint.protect_items {
            return self.format_runtime_array_item(
                slot.value,
                item,
                closing,
                array_comments,
                writer,
            );
        }
        let tail = self.format_array_item_expression(
            slot.value,
            &item,
            array_comments.as_deref_mut(),
            writer,
        )?;
        self.finish_delimited_item_with_boundary(item, tail, array_comments, None, closing, writer)
    }

    #[inline]
    fn format_array_item_expression(
        &mut self,
        argument: Argument,
        item: &PreparedItem,
        array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let write = |writer: &mut Writer<'ast>| {
            self.format_argument_with_array_comments(argument, item.mode, array_comments, writer)
        };
        // Ordinary elements own their complete expression scope; their comma
        // and separator still observe the array. Concise fill owns its entries.
        match item.layout {
            ArgumentLayout::Lines => writer.group(false, write),
            ArgumentLayout::Fill => write(writer),
        }
    }

    #[cold]
    fn format_runtime_array_item(
        &mut self,
        argument: Argument,
        item: PreparedItem,
        closing: Option<TerminalCloseBoundary>,
        mut array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        let (tail, planned) = if let Some(line) = self.runtime_terminal_line(&item)
            && let ArgumentData::Expr(expression) = self.ast.argument_data(argument)
            && let Some(unary) = self.prepare_lint_unary_operand(expression, line)
        {
            let plan = PreparedExpressionPlan::LintUnary(&unary);
            let span = expression.span(self.ast);
            let mut write = |writer: &mut Writer<'ast>| {
                self.format_expression_leading_with_plan(
                    expression,
                    None,
                    ResolvedExpressionHead {
                        head: NodeHead {
                            comments: &[],
                            content_start: span.start,
                            layout: CommentRunLayout::Leading(span.start),
                            gap_end: None,
                        },
                        binding: CommentBinding::Unbound,
                    },
                    ExpressionContext::at(ExpressionPosition::Nested)
                        .with_arrow_layout(super::arrows::ArrowLayout::Argument),
                    array_comments.as_deref_mut(),
                    &plan,
                    writer,
                )
            };
            let output = match item.layout {
                ArgumentLayout::Lines => writer.group(false, write),
                ArgumentLayout::Fill => write(writer),
            }?;
            if let Some(owner) = array_comments.as_deref_mut() {
                let end = output
                    .pending
                    .as_ref()
                    .map_or(span.end, |tail| tail.source_end);
                owner.finish_source(self, end);
            }
            let placement = match output.right_edge {
                ExpressionRightEdge::CoveredClosing(end) => {
                    self.runtime_terminal_packet(&item, end, line)
                }
                _ => None,
            };
            (output.pending, placement)
        } else {
            (
                self.format_array_item_expression(
                    argument,
                    &item,
                    array_comments.as_deref_mut(),
                    writer,
                )?,
                None,
            )
        };
        let placement = planned
            .or_else(|| {
                closing.and_then(|_| self.covered_runtime_list_close(item.item_span, item.span.end))
            })
            .or_else(|| self.runtime_lint_close(&item, tail.as_ref()));
        let constraint = placement
            .map(|placement| placement.constraint(self, item.item_span.end, item.span.end));
        let mut boundary = self.finish_delimited_item_with_boundary(
            item,
            tail,
            array_comments,
            placement,
            closing,
            writer,
        )?;
        if let Some(constraint) = constraint {
            boundary.terminal_close = Some(constraint);
        }
        Ok(boundary)
    }

    fn delimited_comment_owners(
        &self,
        gap: Span,
        comments: &'ast [Comment],
        following_start: Option<u32>,
    ) -> (&'ast [Comment], &'ast [Comment]) {
        let before_separator = self
            .find_comma(gap, comments)
            .map_or(comments.len(), |comma| {
                comments.partition_point(|comment| comment.span.end <= comma)
            });
        self.split_separator_comments(comments, before_separator, gap.start, following_start)
    }

    pub(in crate::formatter) fn prepare_delimited_item(
        &mut self,
        item_span: Span,
        following: FollowingItem,
        span: Span,
        trailing_comma: bool,
        transition: Option<SourceSeparatorTransition>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedItem, FormatError> {
        self.prepare_delimited_item_with_comments(
            item_span,
            following,
            span,
            trailing_comma,
            ItemComments {
                head: CommentRunLayout::Source,
                array: None,
                separator_transition: transition,
                runtime: false,
            },
            writer,
        )
    }

    pub(in crate::formatter) fn prepare_call_argument_item(
        &mut self,
        item_span: Span,
        following: FollowingItem,
        span: Span,
        trailing_comma: bool,
        transition: Option<SourceSeparatorTransition>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedItem, FormatError> {
        self.prepare_call_argument_item_with_policy(
            item_span,
            following,
            span,
            CallArgumentPolicy {
                trailing_comma,
                protect_runtime_items: true,
            },
            transition,
            writer,
        )
    }

    fn prepare_call_argument_item_with_policy(
        &mut self,
        item_span: Span,
        following: FollowingItem,
        span: Span,
        policy: CallArgumentPolicy,
        transition: Option<SourceSeparatorTransition>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedItem, FormatError> {
        self.prepare_delimited_item_with_comments(
            item_span,
            following,
            span,
            policy.trailing_comma,
            ItemComments {
                head: CommentRunLayout::GroupedLeading(item_span.start),
                array: None,
                separator_transition: transition,
                runtime: policy.protect_runtime_items,
            },
            writer,
        )
    }

    fn prepare_delimited_item_with_comments(
        &mut self,
        item_span: Span,
        following: FollowingItem,
        span: Span,
        trailing_comma: bool,
        comments: ItemComments<'_, 'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedItem, FormatError> {
        let following_span = following.node();
        let suppression = if let FollowingItem::ResolvedTerminal(source) = following {
            Some(source)
        } else {
            self.delimited_suppression(
                item_span,
                following_span.map_or(span.end, |span| span.start),
                match following {
                    FollowingItem::End | FollowingItem::ResolvedTerminal(_) => {
                        DelimitedFollowing::End
                    }
                    FollowingItem::Node(_) => DelimitedFollowing::Node,
                    FollowingItem::ModuleSpecifier(_) => DelimitedFollowing::ModuleSpecifier,
                    FollowingItem::Elision { node: Some(_), .. } => DelimitedFollowing::Node,
                    FollowingItem::Elision { node: None, .. } => DelimitedFollowing::End,
                },
            )
        };
        let leading_gap = Span::new(span.start, item_span.start);
        let leading_mode = self.source_content_mode(leading_gap);
        let leading = self.comments.claim_between(leading_gap)?;
        let has_leading_comments = !leading.is_empty();
        let packet = (has_leading_comments
            && suppression.is_none()
            && leading_mode == ContentMode::Formatted)
            .then(|| {
                self.source_separator_packet(leading, item_span, comments.separator_transition)
            })
            .flatten();
        let item = PreparedItem {
            item_span,
            following,
            span,
            mode: DelimitedSuppression::item_mode(item_span, leading_mode, suppression),
            omit_source_terminal_comma: false,
            trailing_comma: if trailing_comma {
                TrailingCommaPolicy::IfBreak(ConditionTarget::Current)
            } else {
                TrailingCommaPolicy::Forbidden
            },
            suppression,
            separator_spacing: SeparatorSpacing::SourcePacket,
            layout: ArgumentLayout::Lines,
            source_following: false,
        };
        if !has_leading_comments {
            return Ok(item);
        }
        let source_marker = comments.runtime
            && leading.last().is_some_and(|&comment| {
                matches!(
                    self.comment_directive(comment),
                    Some(CommentDirective::LintLine(LintLineDirective::SameLine))
                ) && self.source_line_breaks(comment.span.start, comment.span.end) == 0
            });
        let source_head = source_marker
            || comments.head.is_source()
            || !matches!(
                self.comment_binding(
                    leading,
                    Span::new(span.start, item_span.start),
                    Some(item_span),
                ),
                CommentBinding::Unbound
            );
        let head = NodeHead {
            comments: leading,
            content_start: item_span.start,
            layout: if source_head {
                CommentRunLayout::Source
            } else {
                comments.head
            },
            gap_end: source_head.then_some(item_span.start),
        };
        self.format_comment_run_with_source_packet(
            head.comments,
            head.layout,
            packet.as_ref(),
            comments.array,
            writer,
        )?;
        if let Some(end) = head.gap_end
            && let Some(last) = head.comments.last()
        {
            if source_marker {
                self.source_line_constraint(last.span.end, end).write(
                    writer,
                    FlatSeparator::Space,
                    |_| {},
                );
            } else {
                self.comment_gap_after_with_packet(*last, end, packet.as_ref(), writer);
            }
        }
        Ok(item)
    }

    fn prepare_source_separator_transition(
        &self,
        comments: &[Comment],
        source: Span,
        destination: Span,
        comma: u32,
    ) -> Option<SourceSeparatorTransition> {
        if self.diagnostic_line_is_sensitive(destination.start) {
            let following = comments.partition_point(|comment| comment.span.start <= comma);
            if !self.diagnostic_line_is_sensitive(comma)
                || self
                    .diagnostic_head_reset_coverage(
                        &comments[following..],
                        comma,
                        destination.start,
                    )
                    .is_none()
            {
                return None;
            }
        }
        Some(SourceSeparatorTransition {
            source,
            destination,
            comma,
            pre_packet_empty: false,
            following_gap: None,
        })
    }

    pub(in crate::formatter) fn finish_delimited_item(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        self.finish_delimited_item_with_array_comments(item, tail, None, writer)
    }

    /// A line comment before a declarator's real comma ends before punctuation.
    pub(in crate::formatter) fn finish_declarator_item(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        if let FollowingItem::Node(next) = item.following
            && !item.source_following
            && item
                .suppression
                .as_ref()
                .is_none_or(|source| source.preceding.is_none())
        {
            let start = tail
                .as_ref()
                .map_or(item.item_span.end, |tail| tail.source_end);
            let gap = Span::new(start, next.start);
            let comments = self.comments.in_range(gap);
            if let Some(line) = comments
                .iter()
                .find(|comment| comment.kind == CommentKind::Line)
                && let Some(comma) = self.find_comma(gap, comments)
                && line.span.end <= comma
                && !self.has_line_directive_in(Span::new(start, comma))
                && !comments
                    .iter()
                    .take_while(|comment| comment.span.end <= comma)
                    .any(|&comment| self.comment_is_diagnostic_directive(comment))
            {
                self.format_source_token_gap(start, comma, false, writer)?;
                writer.text(",");
                return Ok(ItemBoundary {
                    end: comma + 1,
                    separator: Separator::Line,
                    following_mode: item
                        .suppression
                        .map_or(ContentMode::Formatted, |source| source.following),
                    elisions: ElisionLayout::Formatted,
                    transition: None,
                    terminal_close: None,
                });
            }
        }
        self.finish_delimited_item(item, tail, writer)
    }

    fn covered_runtime_list_close(&self, last: Span, close: u32) -> Option<DelimitedClose> {
        let line = self.lint_line_at(last.end.checked_sub(1)?)?;
        if line.end <= close || !self.has_line_directive_in(Span::new(close + 1, line.end)) {
            return None;
        }
        Some(DelimitedClose::Lint {
            closing: LineConstraint::SameLine,
            comma: self.find_source_token(Span::new(last.end, close), ","),
        })
    }

    pub(in crate::formatter) fn finish_delimited_item_with_closing(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        closing: DelimitedClose,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        let terminal = match closing {
            DelimitedClose::Terminal(boundary) | DelimitedClose::SourceComma(boundary) => {
                Some(boundary)
            }
            DelimitedClose::Source | DelimitedClose::Fixed(_) | DelimitedClose::Lint { .. } => None,
        };
        self.finish_delimited_item_with_boundary(item, tail, None, Some(closing), terminal, writer)
    }

    #[inline]
    pub(super) fn finish_runtime_argument(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        closing: DelimitedClose,
        protect_runtime_items: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        if protect_runtime_items
            && !matches!(
                closing,
                DelimitedClose::Fixed(_) | DelimitedClose::Lint { .. }
            )
            && let Some(covered) = self.runtime_lint_close(&item, tail.as_ref())
        {
            let constraint = covered.constraint(self, item.item_span.end, item.span.end);
            let mut boundary =
                self.finish_delimited_item_with_closing(item, tail, covered, writer)?;
            boundary.terminal_close = Some(constraint);
            return Ok(boundary);
        }
        self.finish_delimited_item_with_closing(item, tail, closing, writer)
    }

    /// A protected runtime list resolves its physical closing gap after its last value.
    #[cold]
    fn runtime_lint_close(
        &self,
        item: &PreparedItem,
        tail: Option<&ExpressionTail<'ast>>,
    ) -> Option<DelimitedClose> {
        if !matches!(item.following, FollowingItem::End)
            || self.diagnostic_range_is_sensitive(item.span)
        {
            return None;
        }
        let end = tail.map_or(item.item_span.end, |tail| tail.source_end);
        let comments = self.source_comments_in_range(Span::new(end, item.span.end));
        let end = comments.last().map_or(end, |comment| comment.span.end);
        let closing = self.lint_closing_constraint(end, item.span.end)?;
        Some(DelimitedClose::Lint {
            closing,
            comma: self.find_source_token(Span::new(item.item_span.end, item.span.end), ","),
        })
    }

    /// The array requests line affinity only when one of its own tokens is covered.
    #[cold]
    fn runtime_terminal_line(&self, item: &PreparedItem) -> Option<Span> {
        if !matches!(item.following, FollowingItem::End) || item.mode != ContentMode::Formatted {
            return None;
        }
        let end = item.item_span.end;
        let line = self.lint_line_at(end.checked_sub(1)?)?;
        let gap = Span::new(end, item.span.end);
        (gap.end < line.end
            || self
                .find_comma(gap, self.source_comments_in_range(gap))
                .is_some_and(|comma| comma < line.end))
        .then_some(line)
    }

    #[cold]
    fn runtime_terminal_packet(
        &self,
        item: &PreparedItem,
        end: u32,
        line: Span,
    ) -> Option<DelimitedClose> {
        let gap = Span::new(item.item_span.end, item.span.end);
        if !(line.start < end && end <= gap.start) || self.diagnostic_range_is_sensitive(item.span)
        {
            return None;
        }
        let comments = self.source_comments_in_range(gap);
        let comma = self
            .find_comma(gap, comments)
            .filter(|&comma| comma < line.end);
        let end = comments
            .last()
            .map_or(end, |comment| comment.span.end)
            .max(comma.map_or(end, |comma| comma + 1));
        Some(DelimitedClose::Lint {
            closing: self.source_line_constraint(end, gap.end),
            comma,
        })
    }

    fn finish_delimited_item_with_array_comments(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        self.finish_delimited_item_with_boundary(item, tail, array_comments, None, None, writer)
    }

    fn format_empty_delimited_separator(
        &self,
        has_more: bool,
        trailing_comma: TrailingCommaPolicy,
        spacing: SeparatorSpacing,
        comma: impl FnOnce() -> Option<u32>,
        gap_end: u32,
        writer: &mut Writer<'ast>,
    ) -> Separator {
        let mut separator = Separator::Line;
        if has_more || matches!(trailing_comma, TrailingCommaPolicy::Required) {
            writer.text(",");
            if spacing.empty_line(|| {
                comma().is_some_and(|comma| self.next_line_is_empty(comma + 1, gap_end))
            }) {
                separator = Separator::EmptyLine;
            }
        } else if let TrailingCommaPolicy::IfBreak(target) = trailing_comma {
            writer.if_break_for(target, ",");
        }
        separator
    }

    fn prepare_terminal_packet(
        &self,
        boundary: TerminalCloseBoundary,
        item_end: u32,
        packet_end: u32,
        comma: Option<u32>,
        trailing_comma: TrailingCommaPolicy,
        close: u32,
    ) -> Option<TerminalPacket> {
        let placement = self.terminal_packet_close(boundary, item_end, packet_end)?;
        let written_comma =
            comma.filter(|_| !matches!(trailing_comma, TrailingCommaPolicy::Forbidden));
        let closing = match placement {
            TerminalPacketClose::Group => LineConstraint::Unconstrained,
            TerminalPacketClose::Source => {
                let after_packet = comma.filter(|&comma| packet_end <= comma);
                match (after_packet, written_comma) {
                    (Some(comma), Some(_)) => self.source_line_constraint(comma + 1, close),
                    (Some(comma), None) => {
                        self.terminal_comma_close_constraint(boundary, packet_end, comma)
                    }
                    (None, _) => match self.source_line_constraint(packet_end, close) {
                        LineConstraint::NewLine(_)
                            if comma.is_none()
                                && matches!(trailing_comma, TrailingCommaPolicy::IfBreak(_)) =>
                        {
                            LineConstraint::NewLine(1)
                        }
                        constraint => constraint,
                    },
                }
            }
        };
        Some(TerminalPacket {
            closing,
            comma: written_comma,
        })
    }

    fn finish_delimited_item_with_boundary(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        mut array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        closing: Option<DelimitedClose>,
        terminal_closing: Option<TerminalCloseBoundary>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        let PreparedItem {
            item_span,
            following,
            span,
            mode,
            trailing_comma,
            omit_source_terminal_comma,
            suppression,
            separator_spacing,
            source_following,
            layout,
            ..
        } = item;
        let following_span = following.node();
        let has_more = !matches!(
            following,
            FollowingItem::End | FollowingItem::ResolvedTerminal(_)
        );
        let content_end = tail.as_ref().map_or(item_span.end, |tail| tail.source_end);
        let following_start = following_span.map(|span| span.start);
        let gap = Span::new(content_end, following_start.unwrap_or(span.end));
        let following_mode = suppression
            .as_ref()
            .map_or(ContentMode::Formatted, |source| source.following);
        let preceding = suppression.as_ref().and_then(|source| source.preceding);
        if let (true, Some(following_start)) = (source_following, following_start) {
            let gap = Span::new(item_span.end, following_start);
            self.format_expression_tail_with_array_comments(
                tail,
                array_comments.as_deref_mut(),
                writer,
            )?;
            let mut source = self.prepare_delimited_source_gap(gap, DelimitedFollowing::Node);
            source.following = self.source_line_constraint(source.end, gap.end);
            let source = self.format_prepared_delimited_source_gap(source, writer)?;
            return Ok(ItemBoundary {
                end: source.end,
                separator: Separator::Source(source.following),
                following_mode: ContentMode::Verbatim,
                transition: None,
                terminal_close: None,
                elisions: match following {
                    FollowingItem::Elision { holes, .. } => ElisionLayout::Source(holes),
                    _ => ElisionLayout::Formatted,
                },
            });
        }
        if matches!(following, FollowingItem::ResolvedTerminal(_))
            || preceding.is_some()
                && (following_span.is_some() || matches!(following, FollowingItem::Elision { .. }))
        {
            let gap = Span::new(item_span.end, gap.end);
            let own_line = tail.as_ref().is_some_and(|tail| {
                self.comment_run_has_own_line_tail(tail.comments, tail.source_end)
            });
            self.format_expression_tail_with_array_comments(
                tail,
                array_comments.as_deref_mut(),
                writer,
            )?;
            if own_line {
                writer.hard_line();
            }
            let source = self.format_delimited_source_gap(
                gap,
                following_span.map_or(DelimitedFollowing::End, |_| DelimitedFollowing::Node),
                writer,
            )?;
            return Ok(ItemBoundary {
                end: source.end,
                separator: Separator::Source(source.following),
                following_mode,
                transition: None,
                terminal_close: None,
                elisions: match following {
                    FollowingItem::Elision { holes, .. } => ElisionLayout::Source(holes),
                    _ => ElisionLayout::Formatted,
                },
            });
        }
        let comments = self.comments.between(gap)?;
        let source_constrained = self.diagnostic_range_is_sensitive(span);
        // A covered type-list closer on the item's line still governs its
        // optional comma. A broken group alone cannot justify the punctuation.
        let preserve_optional_comma = matches!(closing, Some(DelimitedClose::SourceComma(_)))
            && matches!(following, FollowingItem::End)
            && source_constrained
            && self.diagnostic_range_is_sensitive(item_span)
            && {
                let source_gap = Span::new(item_span.end, span.end);
                self.find_source_token(source_gap, ",").is_none()
            }
            && {
                let end = comments
                    .last()
                    .map_or(content_end, |comment| comment.span.end);
                !matches!(trailing_comma, TrailingCommaPolicy::IfBreak(_))
                    || !closing.is_some_and(|closing| {
                        closing.constraint(self, end, span.end) == LineConstraint::SameLine
                    })
            };
        let closing = if preserve_optional_comma {
            None
        } else {
            closing
        };
        let terminal_closing = if preserve_optional_comma {
            None
        } else {
            terminal_closing
        };
        // Unconstrained plain items need no terminal ownership preparation.
        // Fixed frames can still impose a same-line closing constraint.
        if comments.is_empty()
            && mode == ContentMode::Formatted
            && !source_constrained
            && !matches!(following, FollowingItem::Elision { .. })
            && !matches!(
                closing,
                Some(DelimitedClose::Fixed(_) | DelimitedClose::Lint { .. })
            )
        {
            let spacing = separator_spacing.for_attachment(true, || {
                suppression.is_some() || self.content_mode(comments) == ContentMode::Verbatim
            });
            let separator = self.format_empty_delimited_separator(
                has_more,
                trailing_comma,
                spacing,
                || self.find_comma(gap, comments),
                gap.end,
                writer,
            );
            return Ok(ItemBoundary {
                end: content_end,
                separator,
                following_mode,
                elisions: ElisionLayout::Formatted,
                transition: None,
                terminal_close: None,
            });
        }
        let release_terminal = !source_constrained
            || mode == ContentMode::Formatted
                && suppression.is_none()
                && !matches!(trailing_comma, TrailingCommaPolicy::Required)
                && !self.diagnostic_range_is_sensitive(item_span);
        let terminal_closing = terminal_closing
            .filter(|_| matches!(following, FollowingItem::End) && source_constrained);
        let lint_terminal = match (following, closing) {
            (FollowingItem::End, Some(DelimitedClose::Lint { closing, comma })) => {
                Some(TerminalPacket { closing, comma })
            }
            _ => None,
        };
        // A pending expression tail can start inside the real item's raw range.
        // Only punctuation beyond that range can be the array's optional comma.
        let comma = if terminal_closing.is_some() {
            let after_item = comments.partition_point(|comment| comment.span.end <= item_span.end);
            self.find_comma(Span::new(item_span.end, gap.end), &comments[after_item..])
        } else {
            self.find_comma(gap, comments)
        };
        // A terminal Line already owns its physical newline. An inline Block
        // can share the closer's line, so resolve its punctuation and close as
        // one boundary even if the optional comma is currently on its far side.
        let terminal_packet = if let Some(packet) = lint_terminal {
            Some(packet)
        } else if let (true, Some(boundary), Some(last)) =
            (release_terminal, terminal_closing, comments.last())
            && last.kind == CommentKind::Block
            && !matches!(closing, Some(DelimitedClose::SourceComma(_)))
        {
            self.prepare_terminal_packet(
                boundary,
                item_span.end,
                last.span.end,
                comma,
                trailing_comma,
                gap.end,
            )
        } else {
            None
        };
        let terminal_packet_comma = terminal_packet.as_ref().and_then(|packet| packet.comma);
        let terminal_close = terminal_packet
            .as_ref()
            .map(|packet| packet.closing)
            .or_else(|| {
                terminal_closing.and_then(|closing| {
                    let end = comments
                        .last()
                        .map_or(content_end, |comment| comment.span.end);
                    match comma {
                        Some(comma) if self.diagnostic_line_is_sensitive(comma) => {
                            Some(self.terminal_comma_close_constraint(closing, end, comma))
                        }
                        None => {
                            let constraint = self.terminal_close_constraint(closing, end);
                            // A generated optional comma owns the same terminal exterior
                            // as a real comma on the next pass, even for a covered item.
                            if matches!(trailing_comma, TrailingCommaPolicy::IfBreak(_))
                                && matches!(constraint, LineConstraint::NewLine(_))
                            {
                                Some(LineConstraint::NewLine(1))
                            } else {
                                Some(constraint)
                            }
                        }
                        Some(_) => None,
                    }
                })
            });
        let trailing_comma = if lint_terminal.is_some_and(|packet| packet.comma.is_some()) {
            TrailingCommaPolicy::Required
        } else if (terminal_packet.is_none() || lint_terminal.is_some())
            && (release_terminal || closing.is_some())
            && !has_more
            && matches!(trailing_comma, TrailingCommaPolicy::IfBreak(_))
            && terminal_close
                .or_else(|| {
                    closing.map(|closing| {
                        let end = comments
                            .last()
                            .map_or(content_end, |comment| comment.span.end);
                        closing.constraint(self, end, span.end)
                    })
                })
                .is_some_and(|constraint| constraint == LineConstraint::SameLine)
        {
            TrailingCommaPolicy::Forbidden
        } else {
            trailing_comma
        };
        // A plain slot returns no transition; prepare only its separator.
        if comments.is_empty()
            && mode == ContentMode::Formatted
            && !source_constrained
            && lint_terminal.is_none()
            && !matches!(following, FollowingItem::Elision { .. })
        {
            let spacing = separator_spacing.for_attachment(true, || {
                suppression.is_some() || self.content_mode(comments) == ContentMode::Verbatim
            });
            let separator = self.format_empty_delimited_separator(
                has_more,
                trailing_comma,
                spacing,
                || comma,
                gap.end,
                writer,
            );
            return Ok(ItemBoundary {
                end: content_end,
                separator,
                following_mode,
                elisions: ElisionLayout::Formatted,
                transition: None,
                terminal_close,
            });
        }
        // Prepare the next owner's complete packet before either side claims it.
        // Its head is uncovered or retains independent post-comma coverage.
        let mut transition = match following {
            FollowingItem::Node(next)
                if mode == ContentMode::Formatted
                    && suppression.is_none()
                    && !self.diagnostic_line_is_sensitive(item_span.end)
                    && !self.diagnostic_line_is_sensitive(content_end) =>
            {
                comma.and_then(|comma| {
                    self.prepare_source_separator_transition(comments, gap, next, comma)
                })
            }
            _ => None,
        };
        let separator_coverage_released = transition
            .as_ref()
            .is_some_and(|transition| self.diagnostic_line_is_sensitive(transition.comma));
        let constrained = lint_terminal.is_some()
            || source_constrained
                && !separator_coverage_released
                && (terminal_packet.is_some() || !release_terminal || terminal_close.is_none());
        let elision = if matches!(following, FollowingItem::Elision { .. })
            && suppression.is_none()
            && !constrained
        {
            comma.and_then(|comma| self.prepare_elision_boundary(comments, gap, comma))
        } else {
            None
        };
        let preserve_comma = if let Some(packet) = &terminal_packet {
            packet.comma.is_some()
        } else {
            constrained || matches!(following, FollowingItem::Elision { .. }) && elision.is_none()
        };
        // An option that forbids call or parameter commas also owns a covered
        // terminal comma; other diagnostic boundaries retain their source token.
        let protected_comma = comma.filter(|&position| {
            terminal_packet.is_none()
                && constrained
                && self.diagnostic_line_is_sensitive(position)
                && (has_more
                    || !omit_source_terminal_comma
                    || mode != ContentMode::Formatted
                    || suppression.is_some())
        });
        let trailing_limit = if let Some(comma) = terminal_packet_comma {
            comma
        } else if let Some(elision) = &elision {
            elision.comma
        } else if matches!(following, FollowingItem::Elision { .. }) {
            comma.unwrap_or(gap.end)
        } else {
            gap.end
        };
        let ordinary_attachment = mode == ContentMode::Formatted
            && !constrained
            && (!matches!(following, FollowingItem::Elision { .. }) || elision.is_some());
        let separator_spacing = separator_spacing.for_attachment(ordinary_attachment, || {
            suppression.is_some() || self.content_mode(comments) == ContentMode::Verbatim
        });
        if comments.is_empty() && ordinary_attachment {
            let separator = self.format_empty_delimited_separator(
                has_more,
                trailing_comma,
                separator_spacing,
                || comma,
                gap.end,
                writer,
            );
            return Ok(ItemBoundary {
                end: elision.as_ref().map_or(content_end, |elision| {
                    content_end.max(elision.separator + 1)
                }),
                separator,
                following_mode,
                terminal_close,
                elisions: elision.map_or(ElisionLayout::Formatted, PreparedElision::layout),
                transition: None,
            });
        }
        // Partition by the real separator once, before either owner selects a run.
        let before_separator = elision.as_ref().map_or_else(
            || {
                comma.map_or(comments.len(), |comma| {
                    comments.partition_point(|comment| comment.span.end <= comma)
                })
            },
            |elision| elision.before_separator,
        );
        let (trailing_count, physical_break, inline_line) = if elision.is_some() {
            // The source separator divides the packet; comments on its
            // before side stay before punctuation rather than becoming suffixes.
            (0, false, false)
        } else if ordinary_attachment {
            let (trailing, leading) = self.split_separator_comments(
                comments,
                before_separator,
                content_end,
                following_start,
            );
            let end = trailing
                .last()
                .map_or(content_end, |comment| comment.span.end);
            let physical_break = leading
                .first()
                .is_some_and(|comment| self.line_breaks(end, comment.span.start) != 0);
            let inline_line = trailing
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Line);
            (trailing.len(), physical_break, inline_line)
        } else {
            let mut inline_end = content_end;
            let mut trailing_count = 0;
            let mut physical_break = false;
            let mut inline_line = false;
            for (index, comment) in comments.iter().enumerate() {
                if comment.span.start >= trailing_limit
                    || following_span.is_some()
                        && self.separator_comment_starts_following(
                            *comment,
                            index,
                            before_separator,
                        )
                {
                    break;
                }
                if self.line_breaks(inline_end, comment.span.start) != 0 {
                    physical_break = true;
                    break;
                }
                inline_end = comment.span.end;
                if comment.kind == CommentKind::Line {
                    trailing_count = index + 1;
                    inline_line = true;
                    break;
                }
                if following_span.is_none()
                    || comma.is_none_or(|position| comment.span.start < position)
                {
                    trailing_count = index + 1;
                }
            }
            (trailing_count, physical_break, inline_line)
        };
        let prepare_run = (physical_break || inline_line) && ordinary_attachment;
        let optimizer_run = (ordinary_attachment && elision.is_none())
            .then(|| self.prepare_delimited_optimizer_run(comments, tail.as_ref(), comma))
            .flatten();
        let prepared_run = optimizer_run.map(|run| (&comments[..0], run)).or_else(|| {
            if prepare_run {
                self.prepare_delimited_trailing_run(
                    comments,
                    content_end,
                    trailing_limit,
                    following_span.is_some(),
                    array_comments.as_deref_mut(),
                )
                .map(PreparedTrailingRun::split_at_line)
            } else {
                None
            }
        });
        let canonical_run = prepared_run.is_some();
        let boundary_count = match (elision.as_ref(), prepared_run.as_ref()) {
            (Some(elision), _) => elision.before_separator,
            (None, Some((blocks, run))) => {
                debug_assert!(
                    blocks.len() + run.len() >= trailing_count,
                    "a canonical trailing run must include the complete legacy inline prefix",
                );
                blocks.len() + run.len()
            }
            (None, None) => comma
                .filter(|_| preserve_comma)
                .map_or(trailing_count, |_| before_separator.max(trailing_count)),
        };
        let boundary_end = comments[..boundary_count]
            .last()
            .map_or(content_end, |comment| comment.span.end);
        // The real list owner chooses spacing before this packet is claimed.
        // Calls inspect the original argument end; type lists use canonical spacing.
        let pre_packet_empty = separator_spacing.empty_line(|| {
            let before_packet_empty = transition.is_some()
                && ordinary_attachment
                && !canonical_run
                && comments
                    .get(boundary_count)
                    .is_some_and(|first| self.next_line_is_empty(boundary_end, first.span.start));
            before_packet_empty
                || comma.is_some_and(|comma| {
                    let after_comma =
                        comments.partition_point(|comment| comment.span.start <= comma);
                    let next = comments
                        .get(boundary_count.max(after_comma))
                        .map_or(gap.end, |comment| comment.span.start);
                    let start = (comma + 1).max(boundary_end);
                    start < next && self.next_line_is_empty(start, next)
                })
        });
        let required_comma = has_more
            || protected_comma.is_some()
            || matches!(trailing_comma, TrailingCommaPolicy::Required);
        let mut end = boundary_end;
        if (required_comma || terminal_packet_comma.is_some())
            && let Some(comma) = comma
            && (preserve_comma || separator_coverage_released || elision.is_some())
            && comments
                .get(boundary_count)
                .is_none_or(|comment| comment.span.start >= comma)
        {
            end = end.max(comma + 1);
        }
        if let Some(transition) = transition.as_mut() {
            transition.pre_packet_empty = pre_packet_empty;
            let owner_start = comments
                .get(boundary_count)
                .map_or(transition.destination.start, |comment| comment.span.start);
            let bare_gap = separator_coverage_released
                && boundary_count == comments.len()
                && !canonical_run
                && !inline_line
                && !pre_packet_empty
                && boundary_end <= transition.comma
                && !self.next_line_is_empty(boundary_end, transition.comma);
            let layout = if bare_gap {
                LineConstraint::Unconstrained
            } else {
                // A moved comma does not consume the gap after its queued Line.
                let gap_start = if separator_coverage_released && inline_line {
                    boundary_end
                } else {
                    end
                };
                self.source_separator_constraint(gap_start, owner_start, Some(transition))
            };
            transition.following_gap = Some(PreparedSeparatorGap {
                owner_start,
                layout,
            });
        }
        let boundary = self.comments.take(boundary_count);
        let (trailing, before_comma) = if let Some((blocks, _)) = &prepared_run {
            (*blocks, &boundary[..0])
        } else {
            boundary.split_at(trailing_count)
        };
        let trailing_end = trailing
            .last()
            .map_or(content_end, |comment| comment.span.end);
        // A trailing run ends at its first Line; a following source packet
        // consumes the intervening boundary before the comma.
        let mut trailing_suffix_pending = before_comma.is_empty()
            && trailing
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Line);
        self.format_inline_trailing_comments_with_array_comments(
            trailing,
            array_comments.as_deref_mut(),
            writer,
        )?;
        if let Some(first) = before_comma.first() {
            let layout = if elision.is_some() {
                self.comment_gap(trailing_end, first.span.start, writer);
                // A pending Line suffix would flush after the comma. This
                // complete source-side packet must finish before it instead.
                CommentRunLayout::Source
            } else {
                CommentRunLayout::SourceAfter(trailing_end)
            };
            self.format_comment_run_with_array_comments(
                before_comma,
                layout,
                array_comments.as_deref_mut(),
                writer,
            )?;
        }
        // The leading side of a real comma can occupy a separate line even
        // when the comma precedes its first Block on that line. Carry that
        // ownership into fill so its separator cannot flatten the packet.
        let leading = &comments[boundary_count..];
        let own_line = leading.iter().any(|comment| {
            comment.kind == CommentKind::Line || self.layout_line_starts_line(comment.span.start)
        });
        let detached_fill_block = !own_line
            && matches!(layout, ArgumentLayout::Fill)
            && ordinary_attachment
            && physical_break
            && boundary_count >= before_separator
            && following_start
                .zip(leading.last())
                .is_some_and(|(next, last)| self.line_breaks(last.span.end, next) != 0);
        let mut separator = if own_line || detached_fill_block {
            Separator::OwnLineComment
        } else {
            Separator::Line
        };
        let suffix_precedes_comma =
            comma.is_none_or(|comma| boundary.last().is_some_and(|last| last.span.end <= comma));
        if required_comma || terminal_packet_comma.is_some() {
            // Source gaps that need a physical line force the group to emit
            // its conditional comma. Flat gaps need no visible punctuation.
            let source_comma = protected_comma.or(terminal_packet_comma);
            if let Some(comma) = source_comma
                && boundary.is_empty()
            {
                self.source_line_constraint(content_end, comma).write(
                    writer,
                    FlatSeparator::Empty,
                    |_| {},
                );
            }
            if !separator_coverage_released
                && let Some(comma) = comma
                && let Some(last) = boundary.last()
                && last.span.end <= comma
            {
                let comma_gap = if terminal_packet_comma.is_some() {
                    self.source_line_constraint(last.span.end, comma)
                } else {
                    self.line_constraint(last.span.end, comma)
                };
                // A constrained source break flushes the suffix before the comma.
                if matches!(comma_gap, LineConstraint::NewLine(_)) {
                    trailing_suffix_pending = false;
                }
                comma_gap.write(writer, FlatSeparator::Empty, |writer| {
                    if before_comma
                        .last()
                        .is_some_and(|comment| comment.kind == CommentKind::Line)
                    {
                        writer.hard_line();
                    }
                });
            }
            if matches!(following, FollowingItem::Elision { .. })
                && trailing_suffix_pending
                && suffix_precedes_comma
            {
                writer.hard_line();
                trailing_suffix_pending = false;
            }
            if required_comma {
                writer.text(",");
                if pre_packet_empty {
                    separator = Separator::EmptyLine;
                }
            } else if let TrailingCommaPolicy::IfBreak(target) = trailing_comma {
                writer.if_break_for(target, ",");
            }
        } else if let TrailingCommaPolicy::IfBreak(target) = trailing_comma {
            if before_comma
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Line)
            {
                writer.hard_line();
                trailing_suffix_pending = false;
            }
            writer.if_break_for(target, ",");
        }
        if let Some((_, run)) = prepared_run {
            // The next real separator owns its mandatory suffix termination.
            self.format_prepared_trailing_run(run, array_comments.as_deref_mut(), writer)?;
            trailing_suffix_pending = true;
        }
        if trailing_suffix_pending && !matches!(separator, Separator::EmptyLine) {
            separator = Separator::TrailingLine;
        }
        if !has_more
            || !preserve_comma
                && following_span.is_none()
                && !matches!(following, FollowingItem::Elision { .. })
        {
            let own_line = self.comments.between(Span::new(end, span.end))?;
            let own_line = self.comments.take(own_line.len());
            if let Some(first) = own_line.first() {
                let has_separator = !constrained
                    || required_comma
                    || matches!(trailing_comma, TrailingCommaPolicy::IfBreak(_));
                let gap_start = comma
                    .filter(|&comma| has_separator && comma < first.span.start)
                    .map_or(end, |comma| end.max(comma + 1));
                if constrained {
                    // An omitted comma leaves the preceding emitted comment as
                    // the packet's frontier, including its line termination.
                    if let Some(&previous) =
                        boundary.last().filter(|last| last.span.end == gap_start)
                    {
                        self.comment_gap_after(previous, first.span.start, writer);
                    } else {
                        self.comment_gap(gap_start, first.span.start, writer);
                    }
                } else {
                    writer.hard_line();
                    if self.previous_line_is_empty(gap_start, first.span.start) {
                        writer.hard_line();
                    }
                }
                self.format_comment_run_with_array_comments(
                    own_line,
                    if constrained {
                        CommentRunLayout::Source
                    } else if own_line
                        .iter()
                        .any(|comment| comment.kind == CommentKind::Line)
                    {
                        CommentRunLayout::SourceDangling
                    } else {
                        CommentRunLayout::OwnLineTrailing
                    },
                    array_comments,
                    writer,
                )?;
            }
            if let Some(last) = own_line.last() {
                end = last.span.end;
            }
        }
        Ok(ItemBoundary {
            end,
            separator,
            following_mode,
            elisions: elision.map_or(ElisionLayout::Formatted, PreparedElision::layout),
            transition,
            terminal_close,
        })
    }

    fn prepare_elision_boundary(
        &self,
        comments: &[Comment],
        gap: Span,
        separator: u32,
    ) -> Option<PreparedElision> {
        let before_separator = comments.partition_point(|comment| comment.span.end <= separator);
        let comma = self.find_comma(
            Span::new(separator + 1, gap.end),
            &comments[before_separator..],
        )?;
        let before_hole = comments.partition_point(|comment| comment.span.end <= comma);
        let packet = &comments[before_separator..before_hole];
        if !packet
            .iter()
            .all(|&comment| self.comment_roles(comment).is_empty())
        {
            return None;
        }
        // Both commas are source syntax. The real item owns only its
        // before-separator packet; the hole owns the packet after that comma.
        Some(PreparedElision {
            comma,
            separator,
            before_separator,
        })
    }
}

/// An actual source argument list and its borrowed pre-opener comment owner.
pub(super) struct SourceArguments<'ast> {
    arguments: SubRange<Argument>,
    first: Option<SourceFirstArgument>,
    delimiters: Span,
    closing: TerminalCloseBoundary,
    pub(super) callee: Expr,
    callee_span: Span,
    type_arguments: Option<ExpressionTypeArguments<'ast>>,
    source_opening: Option<SourceArgumentOpening>,
    prefix: SourceArgumentPrefix<'ast>,
    prefix_mode: ContentMode,
    pub(super) callee_mode: ContentMode,
    /// An ignore inside an empty list owns the complete call, not an argument.
    pub(super) call_mode: ContentMode,
    pub(super) group: ArgumentGroup,
    pub(super) frame: CallArgumentFrame,
    pub(super) curried_callee: Option<CallExpression>,
    pub(super) allow_composition: bool,
    pub(super) jsx_call: Option<CallExpression>,
    pub(super) binary_indent: OperandIndent,
    pub(super) constructor: bool,
}

struct ArgumentPunctuation {
    operator: Option<Span>,
    opening: u32,
}

fn argument_opening_gap(prefix_start: u32, first: Option<Span>, end: u32) -> Span {
    Span::new(prefix_start, first.map_or(end - 1, |span| span.start))
}

#[derive(Clone, Copy)]
struct SourceFirstArgument {
    node: Argument,
    mode: ContentMode,
}

struct CallArgumentSlot {
    node: Argument,
    following: Option<Argument>,
}

#[derive(Clone, Copy)]
pub(super) struct CallArgumentPolicy {
    pub(super) trailing_comma: bool,
    pub(super) protect_runtime_items: bool,
}

pub(super) struct SelectedArgumentSequence {
    pub(super) protect_runtime_items: bool,
    pub(super) arguments: SubRange<Argument>,
    pub(super) content: Span,
}

pub(super) struct ArgumentHead {
    pub(super) first_mode: ContentMode,
    pub(super) source_opening: Option<SourceArgumentOpening>,
    pub(super) ordinary_group: ArgumentGroup,
    /// Ordinary and selected layouts consume the same prepared list closer.
    pub(super) closing: DelimitedClose,
    pub(super) jsx_call: Option<CallExpression>,
    pub(super) independent_callback: Option<ArrowFunctionExpression>,
    pub(super) constructor: bool,
    pub(super) binary_indent: OperandIndent,
}

#[derive(Clone, Copy)]
pub(super) struct SourceArgumentOpening {
    pub(super) span: Span,
    pub(super) following: LineConstraint,
}

#[derive(Clone, Copy)]
pub(super) enum CallArgumentFrame {
    Ordinary,
    /// The selected block arrow retains its complete signature's own groups.
    DecoratedFunction(ArrowFunctionExpression),
    Fixed {
        role: CallFrameRole,
        closing: LineConstraint,
    },
}

#[derive(Clone, Copy)]
pub(super) enum CallFrameRole {
    Module {
        commented_first: bool,
    },
    TestCallback(TestCallback),
    TestWrapper {
        expression: Expr,
        call: CallExpression,
    },
    AngularWrapper,
    MultilineTemplate,
    CallbackDependencies,
}

impl CallArgumentFrame {
    pub(super) fn fixed(role: CallFrameRole) -> Self {
        Self::Fixed {
            role,
            closing: LineConstraint::Unconstrained,
        }
    }

    fn is_fixed(self) -> bool {
        matches!(self, Self::Fixed { .. })
    }

    fn with_borrowed_argument_prefix(self) -> Self {
        match self {
            Self::Fixed {
                role:
                    CallFrameRole::Module {
                        commented_first: true,
                    },
                ..
            } => self,
            Self::Fixed { .. } => Self::Ordinary,
            _ => self,
        }
    }

    fn independent_callback(self) -> Option<ArrowFunctionExpression> {
        match self {
            Self::DecoratedFunction(callback) => Some(callback),
            Self::Ordinary | Self::Fixed { .. } => None,
        }
    }

    fn angular_wrapper(self) -> Option<(Expr, CallExpression)> {
        match self {
            Self::Fixed {
                role: CallFrameRole::TestWrapper { expression, call },
                ..
            } => Some((expression, call)),
            _ => None,
        }
    }

    fn test_callback(self) -> Option<TestCallback> {
        match self {
            Self::Fixed {
                role: CallFrameRole::TestCallback(callback),
                ..
            } => Some(callback),
            _ => None,
        }
    }

    fn separator(self, separator: Separator, constraint: LineConstraint, writer: &mut Writer<'_>) {
        match self {
            Self::Ordinary | Self::DecoratedFunction(_) => {
                // The resolved boundary, rather than the source gap alone,
                // decides whether an empty separator actually reaches the group.
                if matches!(separator, Separator::EmptyLine)
                    && matches!(constraint, LineConstraint::Unconstrained)
                {
                    writer.break_parent();
                }
                ArgumentLayout::Lines.separator(separator, constraint, writer)
            }
            Self::Fixed { .. } => match separator {
                Separator::Source(source) => {
                    source.write_breakable(writer, FlatSeparator::Space);
                }
                Separator::OwnLineComment | Separator::TrailingLine => writer.hard_line(),
                _ => constraint.write(writer, FlatSeparator::Space, Writer::space),
            },
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum ArgumentGroup {
    Local,
    ParentCall,
}

impl ArgumentGroup {
    pub(super) fn write<'a, T>(
        self,
        expand: bool,
        writer: &mut Writer<'a>,
        write: impl FnOnce(&mut Writer<'a>) -> T,
    ) -> T {
        match (self, expand) {
            (Self::ParentCall, false) => write(writer),
            _ => writer.group(expand, write),
        }
    }
}

impl<'ast> SourceArguments<'ast> {
    pub(super) fn arguments(&self) -> SubRange<Argument> {
        self.arguments
    }

    /// An empty call has no first argument that could own this ordinary packet.
    pub(super) fn empty_call_head(&self) -> Option<NodeHead<'ast>> {
        if !self.arguments.is_empty()
            || self.type_arguments.is_some()
            || self.callee_mode != ContentMode::Formatted
            || self.call_mode != ContentMode::Formatted
            || self.frame.is_fixed()
        {
            return None;
        }
        let comments = match &self.prefix {
            SourceArgumentPrefix::Empty { comments, .. } => *comments,
            SourceArgumentPrefix::Direct(prefix) if prefix.comments().is_empty() => {
                prefix.comments()
            }
            SourceArgumentPrefix::Optional { before, after, .. }
                if before.is_empty() && after.comments().is_empty() =>
            {
                after.comments()
            }
            _ => return None,
        };
        Some(NodeHead {
            comments,
            content_start: self.delimiters.start,
            layout: CommentRunLayout::GroupedLeading(self.delimiters.start),
            gap_end: None,
        })
    }

    /// Move the prepared packet without claiming it; the chain keeps its source order.
    pub(super) fn take_empty_call_head(&mut self) -> Option<NodeHead<'ast>> {
        let head = self.empty_call_head()?;
        let operator = match self.prefix {
            SourceArgumentPrefix::Empty { operator, .. } => operator,
            SourceArgumentPrefix::Optional { operator, .. } => Some(operator),
            SourceArgumentPrefix::Direct(_) => None,
        };
        self.prefix = match operator {
            Some(operator) => SourceArgumentPrefix::Optional {
                operator,
                before: &[],
                after: ArgumentPrefix::Outside(&[]),
            },
            None => SourceArgumentPrefix::Direct(ArgumentPrefix::Outside(&[])),
        };
        Some(head)
    }

    pub(super) fn empty_argument_content(&self) -> Option<Span> {
        (self.arguments.is_empty() && self.call_mode == ContentMode::Formatted)
            .then(|| Span::new(self.delimiters.start + 1, self.delimiters.end - 1))
    }

    pub(super) fn access(&self) -> AccessKind {
        if let Some(types) = &self.type_arguments {
            return types.access;
        }
        match self.prefix {
            SourceArgumentPrefix::Direct(_) => AccessKind::Ordinary,
            SourceArgumentPrefix::Optional { .. } => AccessKind::Optional,
            SourceArgumentPrefix::Empty { operator, .. } => {
                if operator.is_some() {
                    AccessKind::Optional
                } else {
                    AccessKind::Ordinary
                }
            }
        }
    }

    /// The selected argument frame preserves the callee's independent break.
    pub(super) fn has_fixed_argument_frame(&self) -> bool {
        self.frame.is_fixed()
    }

    pub(super) fn has_outside_prefix(&self) -> bool {
        if self
            .type_arguments
            .as_ref()
            .is_some_and(ExpressionTypeArguments::has_comments)
        {
            return true;
        }
        match &self.prefix {
            SourceArgumentPrefix::Direct(prefix) => {
                !prefix.belongs_to_arguments() && !prefix.comments().is_empty()
            }
            SourceArgumentPrefix::Optional { before, after, .. } => {
                !before.is_empty() || !after.belongs_to_arguments() && !after.comments().is_empty()
            }
            SourceArgumentPrefix::Empty { .. } => true,
        }
    }

    pub(super) fn callee_head(&self) -> CallCallee {
        CallCallee {
            expression: self.callee,
            access: self.access(),
            curried_call: self.curried_callee,
            mode: if self.call_mode == ContentMode::Verbatim {
                self.call_mode
            } else {
                self.callee_mode
            },
        }
    }

    pub(super) fn callee_context(
        &self,
        context: ExpressionContext<'ast>,
    ) -> ExpressionContext<'ast> {
        self.callee_head().context(context)
    }
}

#[derive(Default)]
pub(super) struct ChainArgumentFacts {
    pub(super) has_function: bool,
    /// An argument contains source-expanded objects without intrinsic newlines.
    pub(super) source_expanded_object: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CallAlternatives {
    Omit,
    Record,
}

/// Both fragments use the opener and comments emitted by the same call.
pub(super) struct CallArgumentAlternative<'ast> {
    pub(super) prefix: Option<Fragment<'ast>>,
    pub(super) expansion: ChainArgumentExpansion<'ast>,
}

pub(super) struct RecordedChainArguments<'ast> {
    pub(super) arguments: FormattedArguments<'ast>,
    pub(super) facts: ChainArgumentFacts,
    pub(super) alternative: Option<CallArgumentAlternative<'ast>>,
}

struct ChainRecording<'ast> {
    alternatives: CallAlternatives,
    facts: ChainArgumentFacts,
    candidate: Option<CallArgumentAlternative<'ast>>,
}

pub(super) enum ChainArgumentExpansion<'ast> {
    Array(Fragment<'ast>),
    Object {
        flat: FlatFragment<'ast>,
        expanded: Fragment<'ast>,
    },
}

/// The actual prefix owner reports its emitted boundary after receiving a tail.
/// Its ordinary caller only needs the tail; a chain also consumes the layout fact.
pub(super) struct FormattedArguments<'ast> {
    pub(super) tail: Option<ExpressionTail<'ast>>,
    pub(super) has_outside_prefix: bool,
}

enum ArgumentPrefix<'ast> {
    Outside(&'ast [Comment]),
    Arguments(&'ast [Comment]),
}

impl<'ast> ArgumentPrefix<'ast> {
    fn comments(&self) -> &'ast [Comment] {
        match self {
            Self::Outside(comments) | Self::Arguments(comments) => comments,
        }
    }

    fn belongs_to_arguments(&self) -> bool {
        matches!(self, Self::Arguments(_))
    }

    fn can_relocate(
        comments: &[Comment],
        binding: CommentBinding,
        target: Option<Span>,
        starts_line: impl Fn(u32) -> bool,
    ) -> bool {
        binding.allows_relocation(target)
            && comments.iter().all(|comment| {
                comment.kind != CommentKind::Line
                    || matches!(binding, CommentBinding::Unbound) && starts_line(comment.span.start)
            })
    }
}

enum SourceArgumentPrefix<'ast> {
    Direct(ArgumentPrefix<'ast>),
    Optional {
        operator: Span,
        before: &'ast [Comment],
        after: ArgumentPrefix<'ast>,
    },
    Empty {
        operator: Option<Span>,
        comments: &'ast [Comment],
    },
}

impl SourceArgumentPrefix<'_> {
    fn has_comments(&self) -> bool {
        match self {
            Self::Direct(prefix) => !prefix.comments().is_empty(),
            Self::Optional { before, after, .. } => {
                !before.is_empty() || !after.comments().is_empty()
            }
            Self::Empty { .. } => true,
        }
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn source_arguments(
        &self,
        arguments: SubRange<Argument>,
        callee: Expr,
        end: u32,
        access: AccessKind,
    ) -> Option<SourceArguments<'ast>> {
        self.prepare_source_arguments(arguments, callee, end, access, None)
    }

    pub(super) fn source_arguments_after_types(
        &self,
        arguments: SubRange<Argument>,
        callee: Expr,
        end: u32,
        types: ExpressionTypeArguments<'ast>,
    ) -> Option<SourceArguments<'ast>> {
        self.prepare_source_arguments(arguments, callee, end, AccessKind::Ordinary, Some(types))
    }

    /// The enclosing chain has already proved that this argument boundary is
    /// comment- and diagnostic-clear. Preserve the actual source token geometry.
    pub(super) fn source_clear_argument_opening(
        &self,
        arguments: SubRange<Argument>,
        callee: Expr,
        end: u32,
        access: AccessKind,
    ) -> bool {
        let ast = self.ast;
        let first = arguments.first().map(|id| {
            let argument: Argument = ast.get_node_in_sub_range(id);
            argument.span(ast)
        });
        let gap = argument_opening_gap(callee.span(ast).end, first, end);
        self.source_argument_punctuation(gap, access, &[]).is_some()
    }

    /// A packet moves into an empty call only if that prefix can own it again.
    pub(super) fn empty_call_prefix_can_relocate(
        &self,
        callee: Expr,
        opening: u32,
        comments: &[Comment],
    ) -> bool {
        let callee_start = callee.span(self.ast).start;
        let start = comments
            .first()
            .map_or(callee_start, |comment| callee_start.min(comment.span.start));
        self.comment_binding(comments, Span::new(start, opening + 1), None)
            .allows_relocation(None)
            && self.source_cast_head(callee).is_none()
    }

    fn source_argument_punctuation(
        &self,
        gap: Span,
        access: AccessKind,
        comments: &[Comment],
    ) -> Option<ArgumentPunctuation> {
        let operator = match access {
            AccessKind::Ordinary => None,
            AccessKind::Optional => {
                let start = self.find_token(gap, comments, "?.")?;
                Some(Span::new(start, start + 2))
            }
        };
        let opening_start = operator.map_or(gap.start, |operator| operator.end);
        let opening_gap = Span::new(opening_start, gap.end);
        let opening = self.find_token(opening_gap, comments, "(")?;
        Some(ArgumentPunctuation { operator, opening })
    }

    fn prepare_source_arguments(
        &self,
        arguments: SubRange<Argument>,
        callee: Expr,
        end: u32,
        access: AccessKind,
        mut type_arguments: Option<ExpressionTypeArguments<'ast>>,
    ) -> Option<SourceArguments<'ast>> {
        let ast = self.ast;
        let callee_span = callee.span(ast);
        let prefix_start = type_arguments
            .as_ref()
            .map_or(callee_span.end, |types| types.node.span(ast).end);
        let mut first = arguments.iter().next().map(|id| SourceFirstArgument {
            node: ast.get_node_in_sub_range(id),
            mode: ContentMode::Formatted,
        });
        let first_span = first.map(|argument| argument.node.span(ast));
        let gap = argument_opening_gap(prefix_start, first_span, end);
        let boundary_comments = self.source_comments_in_range(gap);
        let ArgumentPunctuation { operator, opening } =
            self.source_argument_punctuation(gap, access, boundary_comments)?;
        let prefix_count = boundary_comments.partition_point(|comment| comment.span.end <= opening);
        let prefix_comments = &boundary_comments[..prefix_count];
        let (prefix, mut callee_mode) = match operator {
            None => {
                let span = Span::new(prefix_start, opening);
                let (prefix, mode) = self.argument_prefix(first.as_mut(), span, prefix_comments);
                (SourceArgumentPrefix::Direct(prefix), mode)
            }
            Some(operator) => {
                let before_count =
                    prefix_comments.partition_point(|comment| comment.span.end <= operator.start);
                let (before, after) = prefix_comments.split_at(before_count);
                let before_span = Span::new(prefix_start, operator.start);
                self.prepare_first_argument_suppression(first.as_mut(), before, operator.start);
                let before_mode = self.trailing_content_mode(before_span, false);
                let after_span = Span::new(operator.end, opening);
                let (after, after_mode) = self.argument_prefix(first.as_mut(), after_span, after);
                let mode = if before_mode == ContentMode::Verbatim
                    || after_mode == ContentMode::Verbatim
                {
                    ContentMode::Verbatim
                } else {
                    ContentMode::Formatted
                };
                let prefix = SourceArgumentPrefix::Optional {
                    operator,
                    before,
                    after,
                };
                (prefix, mode)
            }
        };
        let mut prefix =
            if first.is_none() && prefix.has_comments() && callee_mode == ContentMode::Formatted {
                let comments = prefix_comments;
                if !comments.is_empty()
                    && self.empty_call_prefix_can_relocate(
                        callee,
                        opening,
                        self.source_comments_in_range(Span::new(callee_span.start, opening)),
                    )
                {
                    SourceArgumentPrefix::Empty { operator, comments }
                } else {
                    prefix
                }
            } else {
                prefix
            };
        // The packet after the angle list can protect that list independently
        // of the mode selected for its callee.
        let prefix_mode = callee_mode;
        let mut source_opening = None;
        if let Some(types) = &mut type_arguments {
            let empty_prefix_mode = if first.is_none() && self.has_suppression {
                self.content_mode(prefix_comments)
            } else {
                ContentMode::Formatted
            };
            if callee_mode == ContentMode::Verbatim || empty_prefix_mode == ContentMode::Verbatim {
                types.mode = ContentMode::Verbatim;
            }
            if self.has_suppression
                && let Some(first) = &mut first
            {
                let inside = &boundary_comments[prefix_count..];
                let mut trailing_types = false;
                for position in self.suppression_positions(inside, gap.end) {
                    match position {
                        SuppressionPosition::EndOfLine => {
                            types.mode = ContentMode::Verbatim;
                            trailing_types = true;
                        }
                        SuppressionPosition::OwnLine | SuppressionPosition::Inline => {
                            first.mode = ContentMode::Verbatim;
                        }
                    }
                }
                if trailing_types && let Some(last) = inside.last() {
                    // The actual angle owner precedes this end-of-line packet.
                    // Carry only the opener and leading comments; argument values
                    // and their selected layouts keep their independent modes.
                    source_opening = Some(SourceArgumentOpening {
                        span: Span::new(opening, last.span.end),
                        following: self.source_line_constraint(last.span.end, gap.end),
                    });
                }
            }
            callee_mode = types.callee_mode;
        }
        if source_opening.is_some() {
            // The retained opener starts at the source `(`. Its exterior
            // prefix must be consumed before either argument layout emits it.
            let exterior = match &mut prefix {
                SourceArgumentPrefix::Direct(prefix) => Some(prefix),
                SourceArgumentPrefix::Optional { after, .. } => Some(after),
                SourceArgumentPrefix::Empty { .. } => None,
            };
            if let Some(prefix) = exterior {
                *prefix = ArgumentPrefix::Outside(prefix.comments());
            }
        }
        let content = Span::new(opening + 1, end - 1);
        let closing = self.terminal_close_boundary(content, || {
            let mut arguments = arguments.iter().rev();
            let last: Argument = ast.get_node_in_sub_range(arguments.next()?);
            let head_start = arguments.next().map_or(content.start, |id| {
                let argument: Argument = ast.get_node_in_sub_range(id);
                argument.span(ast).end
            });
            Some((self.terminal_argument_content_span(last), head_start))
        });
        let mut list = SourceArguments {
            arguments,
            first,
            delimiters: Span::new(opening, end),
            closing,
            callee,
            callee_span,
            type_arguments,
            source_opening,
            prefix,
            prefix_mode,
            callee_mode,
            call_mode: if first.is_none() {
                self.content_mode(&boundary_comments[prefix_count..])
            } else {
                ContentMode::Formatted
            },
            group: ArgumentGroup::Local,
            frame: CallArgumentFrame::Ordinary,
            allow_composition: true,
            curried_callee: None,
            jsx_call: None,
            binary_indent: OperandIndent::Expression,
            constructor: false,
        };
        list.frame = self.structural_argument_frame(&list);
        Some(list)
    }

    pub(super) fn format_argument_with_chain_facts(
        &mut self,
        argument: Argument,
        mode: ContentMode,
        binary_indent: OperandIndent,
        jsx_call: Option<CallExpression>,
        chain_facts: &mut Option<&mut ChainArgumentFacts>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        if binary_indent == OperandIndent::Expression
            && chain_facts.is_none()
            && (jsx_call.is_none() || mode == ContentMode::Verbatim)
        {
            return self.format_argument(argument, mode, writer);
        }
        let data = self.ast.argument_data(argument);
        let content = match data {
            ArgumentData::Expr(expression) => Some(self.expression_content(expression)),
            ArgumentData::SpreadElement(_) => None,
        };
        let has_function = matches!(
            content.as_ref().map(|content| content.data),
            Some(ExprData::Function(_) | ExprData::ArrowFunctionExpression(_))
        );
        if let Some(facts) = chain_facts.as_deref_mut() {
            facts.has_function |= has_function;
        }
        let jsx_callback = content
            .as_ref()
            .map_or(JsxCallbackContext::Ordinary, |content| {
                JsxCallbackContext::argument(
                    jsx_call.filter(|_| mode == ContentMode::Formatted),
                    content.data,
                )
            });
        let operand_indent = match content.as_ref().map(|content| content.data) {
            Some(
                ExprData::BinaryExpression(_)
                | ExprData::LogicalExpression(_)
                | ExprData::ParenthesizedExpression(_),
            ) => binary_indent,
            _ => OperandIndent::Expression,
        };
        let context = ExpressionContext::at(ExpressionPosition::Nested)
            .with_operand_indent(operand_indent)
            .with_content_mode(mode)
            .with_arrow_layout(super::arrows::ArrowLayout::Argument)
            .with_jsx_callback(jsx_callback);
        let source_generation = self.source_object_layout.generation;
        let write = |writer: &mut Writer<'ast>| match data {
            ArgumentData::Expr(expression) => self.format_expression_prepared_with_array_comments(
                expression, content, context, None, writer,
            ),
            ArgumentData::SpreadElement(_) => {
                self.format_argument_data_with_array_comments(data, mode, None, writer)
            }
        };
        if let Some(facts) = chain_facts.as_deref_mut() {
            let (tail, intrinsic_lines) = writer.write_with_intrinsic_lines(write)?;
            // Required body/comment breaks must not become source-only facts
            // when the formatted argument is parsed for a second pass.
            facts.source_expanded_object |=
                !intrinsic_lines && source_generation != self.source_object_layout.generation;
            Ok(tail)
        } else {
            write(writer)
        }
    }

    fn argument_prefix(
        &self,
        first: Option<&mut SourceFirstArgument>,
        span: Span,
        comments: &'ast [Comment],
    ) -> (ArgumentPrefix<'ast>, ContentMode) {
        let Some(first) = first else {
            return (
                ArgumentPrefix::Outside(comments),
                self.trailing_content_mode(span, false),
            );
        };
        let first_span = first.node.span(self.ast);
        let last_line_break = if self.has_suppression && !comments.is_empty() {
            self.source(Span::new(span.start, first_span.start))
                .rfind(['\n', '\r', '\u{2028}', '\u{2029}'])
                .map(|offset| span.start + offset as u32)
        } else {
            None
        };
        let mut callee_mode = ContentMode::Formatted;
        let mut first_mode = ContentMode::Formatted;
        for (run, position) in self.suppressed_comment_runs(comments, span.end) {
            // The complete opening gap decides the target before relocation.
            // A same-line marker followed by a source line break trails the callee,
            // including when the break is inside the argument opening packet.
            if !matches!(position, SuppressionPosition::OwnLine)
                && last_line_break.is_some_and(|end| run[run.len() - 1].span.end <= end)
            {
                callee_mode = ContentMode::Verbatim;
            } else {
                first_mode = ContentMode::Verbatim;
            }
        }
        if first_mode == ContentMode::Verbatim {
            first.mode = first_mode;
        }
        let target = self.has_suppression.then_some(first_span);
        let boundary = Span::new(span.start, span.end + 1);
        let binding = if first_mode == ContentMode::Verbatim {
            // An opaque argument carries the complete annotation packet with it.
            // Line directives still retain their source boundary.
            let binding = self.comment_run_binding(comments.iter().copied(), |comment| {
                let roles = self.comment_roles(comment);
                if roles.intersects(CommentRoles::DIAGNOSTIC | CommentRoles::FILE_DIRECTIVE) {
                    CommentBinding::SourceBound
                } else if roles.is_empty() {
                    CommentBinding::Unbound
                } else {
                    CommentBinding::BoundTo(first_span)
                }
            });
            if self.diagnostic_range_is_sensitive(boundary) {
                CommentBinding::SourceBound
            } else {
                binding
            }
        } else {
            self.comment_binding(comments, boundary, target)
        };
        let prefix = if !comments.is_empty()
            && callee_mode == ContentMode::Formatted
            && ArgumentPrefix::can_relocate(comments, binding, target, |start| {
                self.layout_line_starts_line(start)
            }) {
            ArgumentPrefix::Arguments(comments)
        } else {
            ArgumentPrefix::Outside(comments)
        };
        (prefix, callee_mode)
    }

    fn prepare_first_argument_suppression(
        &self,
        first: Option<&mut SourceFirstArgument>,
        comments: &[Comment],
        following_start: u32,
    ) {
        if !self.has_suppression {
            return;
        }
        let Some(first) = first else {
            return;
        };
        // Relocation and consumption are separate: an own-line marker before
        // the opener still targets this actual argument when it stays outside.
        if self
            .suppression_positions(comments, following_start)
            .any(|position| matches!(position, SuppressionPosition::OwnLine))
        {
            first.mode = ContentMode::Verbatim;
        }
    }

    pub(super) fn format_empty_argument_prefix(
        &self,
        comments: &'ast [Comment],
        operator: Option<Span>,
        source_end: u32,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let mut previous_end = source_end;
        let mut pending_line = false;
        for comment in comments {
            let own_line = if self.comment_roles(*comment).is_empty() {
                self.layout_position_starts_line(comment.span.start)
            } else {
                self.source_position_starts_line(comment.span.start)
            };
            let gap_start = operator
                .filter(|operator| {
                    previous_end <= operator.start && operator.end <= comment.span.start
                })
                .map_or(previous_end, |operator| operator.end);
            let starts_line = pending_line || own_line;
            if starts_line {
                writer.hard_line();
                if self.next_line_is_empty(gap_start, comment.span.start) {
                    writer.hard_line();
                }
            } else {
                writer.space();
            }
            self.format_comment_run(
                std::slice::from_ref(comment),
                CommentRunLayout::Source,
                writer,
            )?;
            pending_line = starts_line || comment.kind == CommentKind::Line;
            previous_end = comment.span.end;
        }
        if pending_line {
            writer.hard_line();
        }
        Ok(())
    }

    fn structural_argument_frame(&self, list: &SourceArguments<'ast>) -> CallArgumentFrame {
        let Some(first) = list.first else {
            return CallArgumentFrame::Ordinary;
        };
        if list.source_opening.is_some()
            || list.callee_mode != ContentMode::Formatted
            || first.mode != ContentMode::Formatted
        {
            return CallArgumentFrame::Ordinary;
        }
        let ast = self.ast;
        if list.arguments.len() == 1 {
            let ArgumentData::Expr(expression) = ast.argument_data(first.node) else {
                return CallArgumentFrame::Ordinary;
            };
            let content = Span::new(list.delimiters.start + 1, list.delimiters.end - 1);
            if self.sole_multiline_template(expression, content) {
                return CallArgumentFrame::fixed(CallFrameRole::MultilineTemplate);
            }
        } else if self.callback_dependency_arguments(list.arguments)
            && self.argument_boundaries_are_clear(list)
        {
            return CallArgumentFrame::fixed(CallFrameRole::CallbackDependencies);
        }
        CallArgumentFrame::Ordinary
    }

    /// Raw template quasis retain their source lines; interpolation documents
    /// keep their independent groups inside the fixed argument frame.
    pub(super) fn sole_multiline_template(&self, expression: Expr, content: Span) -> bool {
        let ast = self.ast;
        let prepared = self.expression_content(expression);
        let template = match prepared.data {
            ExprData::TemplateLiteral(template) => template,
            ExprData::TaggedTemplateExpression(tagged) => tagged.quasi(ast),
            _ => return false,
        };
        if self.layout_position_starts_line(prepared.expression.span(ast).start) {
            return false;
        }
        let multiline = self
            .template_raw_parts(template)
            .any(|raw| raw.contains(['\r', '\n']));
        if !multiline || self.diagnostic_range_is_sensitive(content) {
            return false;
        }
        let span = prepared.expression.span(ast);
        !self.source_has_comment_in_range(Span::new(content.start, span.start))
            && !self.source_has_comment_in_range(Span::new(span.end, content.end))
    }

    /// Only the list boundaries belong to the call frame. Comments inside an
    /// argument (including a callback body) remain that expression's concern.
    pub(super) fn argument_boundaries_are_clear(&self, list: &SourceArguments<'ast>) -> bool {
        if list.source_opening.is_some()
            || list.callee_mode != ContentMode::Formatted
            || list
                .first
                .is_some_and(|first| first.mode != ContentMode::Formatted)
            || list.has_outside_prefix()
        {
            return false;
        }
        let mut previous = list.callee_span.end;
        for id in list.arguments.iter() {
            let argument: Argument = self.ast.get_node_in_sub_range(id);
            let span = argument.span(self.ast);
            if !self.call_span_is_source_clear(Span::new(previous, span.start)) {
                return false;
            }
            previous = span.end;
        }
        self.call_span_is_source_clear(Span::new(previous, list.delimiters.end - 1))
    }

    /// The module frame owns delimiters; each argument retains its document
    /// and source/comment boundaries, including an AMD dependency array.
    pub(super) fn module_argument_frame(
        &self,
        list: &SourceArguments<'ast>,
        commented_first: bool,
    ) -> CallArgumentFrame {
        let Some(first) = list.first else {
            return CallArgumentFrame::Ordinary;
        };
        if list.source_opening.is_some()
            || list.callee_mode == ContentMode::Verbatim
            || first.mode == ContentMode::Verbatim
        {
            return CallArgumentFrame::Ordinary;
        }
        let ast = self.ast;
        if !commented_first {
            if matches!(&list.prefix, SourceArgumentPrefix::Direct(prefix)
            if prefix.belongs_to_arguments() && !prefix.comments().is_empty())
            {
                return CallArgumentFrame::Ordinary;
            }
            let span = first.node.span(ast);
            if self.source_has_comment_in_range(Span::new(list.delimiters.start + 1, span.start)) {
                return CallArgumentFrame::Ordinary;
            }
            let mut remaining = list.arguments;
            let following = remaining
                .split_off(1)
                .first()
                .map(|id| ast.get_node_in_sub_range(id));
            let following_start = following.map(|argument: Argument| argument.span(ast).start);
            let gap = Span::new(span.end, following_start.unwrap_or(list.delimiters.end - 1));
            let trailing = self.source_comments_in_range(gap);
            if !trailing.is_empty() {
                let (owned, _) = self.delimited_comment_owners(gap, trailing, following_start);
                if following.is_none() || !owned.is_empty() {
                    return CallArgumentFrame::Ordinary;
                }
            }
        }
        let mut closing = LineConstraint::Unconstrained;
        if !self.ast.comments().is_empty()
            && let Some(last) = list.arguments.last()
        {
            let last: Argument = ast.get_node_in_sub_range(last);
            let trailing = self
                .source_comments_in_range(Span::new(last.span(ast).end, list.delimiters.end - 1));
            if let Some(comment) = trailing.last()
                && comment.kind == CommentKind::Line
            {
                closing = self.source_line_constraint(comment.span.end, list.delimiters.end - 1);
            }
        }
        CallArgumentFrame::Fixed {
            role: CallFrameRole::Module { commented_first },
            closing,
        }
    }

    pub(super) fn format_source_arguments(
        &mut self,
        list: SourceArguments<'ast>,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_observed_source_arguments(list, tail, None, writer)
            .map(|output| output.tail)
    }

    pub(super) fn format_chain_arguments(
        &mut self,
        list: SourceArguments<'ast>,
        tail: Option<ExpressionTail<'ast>>,
        alternatives: CallAlternatives,
        writer: &mut Writer<'ast>,
    ) -> Result<RecordedChainArguments<'ast>, FormatError> {
        let mut recording = ChainRecording {
            alternatives,
            facts: ChainArgumentFacts::default(),
            candidate: None,
        };
        let observing = self.source_object_layout.observing;
        self.source_object_layout.observing = true;
        let result =
            self.format_observed_source_arguments(list, tail, Some(&mut recording), writer);
        self.source_object_layout.observing = observing;
        Ok(RecordedChainArguments {
            arguments: result?,
            facts: recording.facts,
            alternative: recording.candidate,
        })
    }

    fn format_observed_source_arguments(
        &mut self,
        list: SourceArguments<'ast>,
        tail: Option<ExpressionTail<'ast>>,
        recording: Option<&mut ChainRecording<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<FormattedArguments<'ast>, FormatError> {
        let ast = self.ast;
        let items = list
            .arguments
            .iter()
            .map(|id| Some(ast.get_node_in_sub_range(id)));
        self.with_comparison_list(items, list.delimiters.end - 1, |formatter| {
            formatter.format_source_argument_list(list, tail, recording, writer)
        })
    }

    fn format_source_argument_list(
        &mut self,
        list: SourceArguments<'ast>,
        tail: Option<ExpressionTail<'ast>>,
        recording: Option<&mut ChainRecording<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<FormattedArguments<'ast>, FormatError> {
        let (mut chain_facts, candidate) = match recording {
            Some(recording) => (
                Some(&mut recording.facts),
                (recording.alternatives == CallAlternatives::Record)
                    .then_some(&mut recording.candidate),
            ),
            None => (None, None),
        };
        let ast = self.ast;
        let SourceArguments {
            arguments,
            first,
            delimiters,
            closing,
            callee_span,
            callee_mode,
            call_mode,
            prefix_mode,
            type_arguments,
            source_opening,
            prefix,
            group,
            mut frame,
            jsx_call,
            binary_indent,
            constructor,
            allow_composition,
            ..
        } = list;
        let first_mode = first.map_or(ContentMode::Formatted, |argument| argument.mode);
        let opening = delimiters.start;
        let carries_operator =
            type_arguments.is_some() || matches!(prefix, SourceArgumentPrefix::Optional { .. });
        let write_prefix = |formatter: &mut Self, writer: &mut Writer<'ast>| {
            let mut has_outside_prefix = false;
            let (prefix_start, tail) = if let Some(types) = type_arguments {
                // The angle owner prints this pending tail before its opener.
                has_outside_prefix = types.has_comments()
                    || tail.as_ref().is_some_and(|tail| !tail.comments.is_empty());
                let end = types.node.span(ast).end;
                formatter.format_expression_type_arguments(types, tail, writer)?;
                (end, None)
            } else {
                (callee_span.end, tail)
            };
            let source_end = tail.as_ref().map_or(prefix_start, |tail| tail.source_end);
            let content_start = match prefix {
                SourceArgumentPrefix::Empty { operator, comments } => {
                    let comments = if tail.is_some() {
                        formatter.comments.between(Span::new(source_end, opening))?
                    } else {
                        comments
                    };
                    has_outside_prefix |= !comments.is_empty();
                    formatter.comments.claim(comments)?;
                    formatter
                        .format_empty_argument_prefix(comments, operator, source_end, writer)?;
                    if operator.is_some() {
                        writer.text("?.");
                    }
                    opening + 1
                }
                SourceArgumentPrefix::Direct(prefix) => {
                    let before = formatter.comments.between(Span::new(source_end, opening))?;
                    let prefix_belongs_to_arguments = prefix.belongs_to_arguments();
                    let move_tail = first.is_some()
                        && (prefix.comments().is_empty() || prefix_belongs_to_arguments)
                        && tail.as_ref().is_some_and(|tail| {
                            let binding = formatter.comment_binding(
                                tail.comments,
                                Span::new(source_end, opening + 1),
                                None,
                            );
                            // The formatter's visual line placement ignores
                            // indentation that will disappear with the source pair.
                            ArgumentPrefix::can_relocate(tail.comments, binding, None, |start| {
                                formatter.layout_position_starts_line(start)
                            })
                        });
                    let outside_count = if move_tail {
                        // A borrowed callee tail becomes part of the first argument
                        // boundary, including for frames that require it to be clear.
                        frame = frame.with_borrowed_argument_prefix();
                        0
                    } else if prefix_belongs_to_arguments {
                        tail.as_ref().map_or(0, |tail| tail.comments.len())
                    } else {
                        before.len()
                    };
                    let (outside, inside) = before.split_at(outside_count);
                    has_outside_prefix |= !outside.is_empty();
                    let boundary = formatter.prepare_comment_boundary(outside, source_end, opening);
                    formatter.format_comment_boundary(&boundary, writer)?;
                    if prefix_mode == ContentMode::Verbatim
                        && formatter.content_mode(outside) == ContentMode::Verbatim
                        && (first.is_some() || !formatter.diagnostic_line_is_covered(opening))
                    {
                        // A line break keeps this marker attached to the callee.
                        // With no first argument to receive it, the opener can
                        // stay on a covered source line with the rest of the call.
                        writer.hard_line();
                    } else {
                        boundary
                            .line_constraint()
                            .write(writer, FlatSeparator::Empty, |_| {});
                    }
                    if inside.is_empty() {
                        opening + 1
                    } else if move_tail {
                        source_end
                    } else {
                        prefix_start
                    }
                }
                SourceArgumentPrefix::Optional {
                    operator,
                    before,
                    after,
                } => {
                    let before = if tail.is_some() {
                        formatter
                            .comments
                            .between(Span::new(source_end, operator.start))?
                    } else {
                        before
                    };
                    has_outside_prefix |= !before.is_empty();
                    let boundary =
                        formatter.prepare_comment_boundary(before, source_end, operator.start);
                    formatter.format_comment_boundary(&boundary, writer)?;
                    boundary
                        .line_constraint()
                        .write(writer, FlatSeparator::Empty, |_| {});
                    writer.text("?.");
                    if after.belongs_to_arguments() {
                        operator.end
                    } else {
                        let after = after.comments();
                        has_outside_prefix |= !after.is_empty();
                        let boundary =
                            formatter.prepare_comment_boundary(after, operator.end, opening);
                        formatter.format_comment_boundary(&boundary, writer)?;
                        if first.is_some()
                            && prefix_mode == ContentMode::Verbatim
                            && formatter.content_mode(after) == ContentMode::Verbatim
                        {
                            writer.hard_line();
                        } else {
                            boundary
                                .line_constraint()
                                .write(writer, FlatSeparator::Empty, |_| {});
                        }
                        opening + 1
                    }
                }
            };
            Ok::<_, FormatError>((content_start, has_outside_prefix))
        };
        let ((content_start, has_outside_prefix), call_prefix) =
            if carries_operator && candidate.is_some() {
                let (prefix, opening) =
                    writer.record_with_value(|writer| write_prefix(self, writer))?;
                writer.write_fragment(prefix);
                (opening, Some(prefix))
            } else {
                (write_prefix(self, writer)?, None)
            };
        let content_start = source_opening.map_or(content_start, |opening| opening.span.end);
        let content = Span::new(content_start, delimiters.end - 1);
        if first.is_none() {
            if call_mode == ContentMode::Verbatim {
                self.format_verbatim(delimiters, writer)?;
                return Ok(FormattedArguments {
                    tail: None,
                    has_outside_prefix,
                });
            }
            if self.comments.between(content)?.is_empty() {
                writer.text("(");
                writer.text(")");
                return Ok(FormattedArguments {
                    tail: None,
                    has_outside_prefix,
                });
            }
        }
        let (lint, covered_opening) = first.map_or_else(Default::default, |argument| {
            self.runtime_call_lint(
                Span::new(content.start.min(opening), delimiters.end),
                content,
                callee_span.end,
                source_opening
                    .is_none()
                    .then(|| Span::new(opening + 1, argument.node.span(ast).start)),
            )
        });
        let protect_runtime_items = lint.protect_items;
        let fixed_frame = frame.is_fixed();
        // An emitted empty separator expands the actual call group below.
        let expand =
            !fixed_frame && allow_composition && self.arguments_are_function_composition(arguments);
        let closing = if protect_runtime_items
            && !fixed_frame
            && let Some(last) = arguments.iter().next_back()
            && let Some(covered) = self
                .covered_runtime_list_close(ast.get_node_in_sub_range(last).span(ast), content.end)
        {
            covered
        } else if fixed_frame || source_opening.is_some() || callee_mode != ContentMode::Formatted {
            DelimitedClose::Source
        } else {
            DelimitedClose::Terminal(closing)
        };
        let format_selected = |formatter: &mut Self,
                               selected: SelectedArgument,
                               chain_facts: Option<&mut ChainArgumentFacts>,
                               writer: &mut Writer<'ast>| {
            let expansion = formatter.format_selected_arguments(
                SelectedArgumentSequence {
                    arguments,
                    content,
                    protect_runtime_items,
                },
                ArgumentHead {
                    first_mode,
                    source_opening,
                    ordinary_group: group,
                    closing,
                    jsx_call,
                    independent_callback: frame.independent_callback(),
                    constructor,
                    binary_indent,
                },
                selected,
                chain_facts,
                if candidate.is_some() {
                    CallAlternatives::Record
                } else {
                    CallAlternatives::Omit
                },
                writer,
            )?;
            if let (Some(slot), Some(expansion)) = (candidate, expansion) {
                *slot = Some(CallArgumentAlternative {
                    prefix: call_prefix,
                    expansion,
                });
            }
            Ok(FormattedArguments {
                tail: None,
                has_outside_prefix,
            })
        };
        let formatted_selection = !fixed_frame
            && covered_opening.is_none()
            && !expand
            && first_mode == ContentMode::Formatted
            && callee_mode == ContentMode::Formatted
            && prefix_mode == ContentMode::Formatted;
        if formatted_selection && let Some(selected) = self.select_argument_layout(arguments) {
            return format_selected(self, selected, chain_facts, writer);
        }
        let hugged = fixed_frame
            || source_opening.is_none()
                && arguments.len() == 1
                && self.comments.in_range(content).is_empty()
                && !self.diagnostic_range_is_sensitive(content)
                && first.is_some_and(|argument| match ast.argument_data(argument.node) {
                    ArgumentData::Expr(expression) => self.call_argument_is_collection(expression),
                    ArgumentData::SpreadElement(_) => false,
                });
        if !fixed_frame
            && covered_opening.is_none()
            && !expand
            && !formatted_selection
            && !hugged
            && let Some(selected) = self.select_argument_layout(arguments)
        {
            return format_selected(self, selected, chain_facts, writer);
        }
        let policy = CallArgumentPolicy {
            trailing_comma: !hugged && self.options.trailing_commas == TrailingCommas::All,
            protect_runtime_items,
        };
        let tail = group.write(expand, writer, |writer| {
            if let Some(opening) = source_opening {
                self.format_verbatim(opening.span, writer)?;
            } else {
                writer.text("(");
            }
            let mut write_items = |writer: &mut Writer<'ast>| {
                if !hugged && (first.is_some() || !self.comments.in_range(content).is_empty()) {
                    if let Some(opening) = source_opening {
                        opening
                            .following
                            .write_breakable(writer, FlatSeparator::Empty);
                    } else {
                        let opening = covered_opening
                            .unwrap_or_else(|| self.opening_line_constraint(content));
                        opening.write_breakable(writer, FlatSeparator::Empty);
                    }
                }
                let mut arguments = arguments
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id))
                    .peekable();
                let mut previous = None;
                while let Some(argument) = arguments.next() {
                    let slot = CallArgumentSlot {
                        node: argument,
                        following: arguments.peek().copied(),
                    };
                    let mut item = self.prepare_argument_slot_with_frame(
                        slot,
                        previous,
                        content,
                        frame,
                        policy,
                        writer,
                    )?;
                    if previous.is_none() && first_mode == ContentMode::Verbatim {
                        item.set_leading_mode(first_mode);
                    }
                    let tail = if let Some(callback) = frame.test_callback()
                        && callback.argument == argument && item.mode == ContentMode::Formatted
                    {
                        self.format_test_callback(callback, jsx_call, &mut chain_facts, writer)?
                    } else if let Some((wrapper_expression, wrapper)) = frame.angular_wrapper()
                        && matches!(ast.argument_data(argument), ArgumentData::Expr(expression) if expression == wrapper_expression)
                    {
                        self.format_expression(
                            wrapper_expression,
                            ExpressionContext::at(ExpressionPosition::Nested)
                                .with_content_mode(item.mode)
                                .with_angular_test_wrapper(wrapper),
                            writer,
                        )?
                    } else {
                        self.format_argument_with_chain_facts(
                            argument,
                            item.mode,
                            binary_indent,
                            jsx_call,
                            &mut chain_facts,
                            writer,
                        )?
                    };
                    previous = Some(self.finish_runtime_argument(
                        item,
                        tail,
                        closing,
                        protect_runtime_items,
                        writer,
                    )?);
                }
                let end = previous.map_or(content.start, |boundary| boundary.end);
                let end = self.format_argument_dangling(Span::new(end, content.end), writer)?;
                Ok((end, previous.and_then(|boundary| boundary.terminal_close)))
            };
            let (end, terminal_close) = if hugged {
                write_items(writer)?
            } else {
                writer.indent(write_items)?
            };
            if !hugged && (first.is_some() || end != content.start) {
                terminal_close.unwrap_or_else(|| closing.constraint(self, end, content.end))
                    .write_breakable(writer, FlatSeparator::Empty);
            }
            if let CallArgumentFrame::Fixed { closing, .. } = frame {
                closing.write(writer, FlatSeparator::Empty, |_| {});
            }
            writer.text(")");
            Ok(None)
        })?;
        // A fixed or structurally expanded argument frame already owns its
        // collection preferences; they must not expand the enclosing chain.
        if (fixed_frame || expand)
            && let Some(facts) = chain_facts
        {
            facts.source_expanded_object = false;
        }
        Ok(FormattedArguments {
            tail,
            has_outside_prefix,
        })
    }
    pub(super) fn prepare_argument_slot(
        &mut self,
        argument: Argument,
        following: Option<Argument>,
        previous: Option<ItemBoundary>,
        content: Span,
        policy: CallArgumentPolicy,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedItem, FormatError> {
        let slot = CallArgumentSlot {
            node: argument,
            following,
        };
        self.prepare_argument_slot_with_frame(
            slot,
            previous,
            content,
            CallArgumentFrame::Ordinary,
            policy,
            writer,
        )
    }

    fn prepare_argument_slot_with_frame(
        &mut self,
        slot: CallArgumentSlot,
        previous: Option<ItemBoundary>,
        content: Span,
        frame: CallArgumentFrame,
        policy: CallArgumentPolicy,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedItem, FormatError> {
        let CallArgumentSlot { node, following } = slot;
        let span = node.span(self.ast);
        let separator_spacing = if frame.is_fixed() {
            SeparatorSpacing::SourcePacket
        } else {
            following.map_or(SeparatorSpacing::SourcePacket, |following| {
                SeparatorSpacing::ArgumentEnd {
                    empty_line: self.call_argument_has_empty_line_after(Span::new(
                        span.end,
                        following.span(self.ast).start,
                    )),
                }
            })
        };
        let end = previous.map_or(content.start, |boundary| boundary.end);
        if let Some(previous) = previous {
            let leading = self.comments.between(Span::new(end, span.start))?;
            let next = leading
                .first()
                .map_or(span.start, |comment| comment.span.start);
            let separator = if matches!(frame, CallArgumentFrame::Fixed { .. })
                && (matches!(previous.separator, Separator::EmptyLine)
                    && leading
                        .iter()
                        .any(|comment| comment.kind == CommentKind::Line)
                    || leading.first().is_some_and(|comment| {
                        self.layout_position_starts_line(comment.span.start)
                    }) && leading
                        .last()
                        .is_some_and(|comment| self.line_breaks(comment.span.end, span.start) != 0))
            {
                Separator::OwnLineComment
            } else {
                previous.separator
            };
            frame.separator(
                separator,
                self.source_separator_constraint(end, next, previous.transition.as_ref()),
                writer,
            );
        }
        let following = following.map_or(FollowingItem::End, |argument| {
            FollowingItem::Node(argument.span(self.ast))
        });
        let mut item = self.prepare_call_argument_item_with_policy(
            span,
            following,
            Span::new(end, content.end),
            policy,
            previous.and_then(|boundary| boundary.transition),
            writer,
        )?;
        item.separator_spacing = separator_spacing;
        if self.options.trailing_commas != TrailingCommas::All {
            item.omit_source_terminal_comma();
        }
        if let Some(previous) = previous {
            item.set_leading_mode(previous.following_mode);
        }
        if policy.protect_runtime_items {
            self.protect_runtime_item(&mut item);
        }
        Ok(item)
    }

    /// Runtime items retain their covered source line and punctuation.
    /// A line-scoped marker also owns its adjoining source gap.
    pub(in crate::formatter) fn protect_runtime_item(&self, item: &mut PreparedItem) {
        let left = item.item_span.end;
        let covered_line = left.checked_sub(1).and_then(|end| self.lint_line_at(end));
        if item.item_span.start < left
            && covered_line.is_some_and(|line| line.start <= item.item_span.start)
        {
            item.set_leading_mode(ContentMode::Verbatim);
        }
        let Some(next) = item.following.node() else {
            return;
        };
        let right = next.start;
        if left == 0 || left > right || right as usize >= self.ast.source().len() {
            return;
        }
        let gap = Span::new(left, right);
        // Covered-line spans exclude terminators, so containment also proves
        // that this source gap has no semantic line break.
        let covered = covered_line.is_some_and(|line| right <= line.end);
        let semantic_gap = !covered && self.has_line_directive_in(gap);
        if covered || semantic_gap {
            item.set_leading_mode(ContentMode::Verbatim);
            item.source_following = true;
        } else if self
            .lint_line_at(right)
            .is_some_and(|line| left <= line.start)
        {
            // Keep an uncovered predecessor off the following covered line.
            item.source_following = true;
        }
    }

    /// Inline comments belong to the argument's final line; an own-line packet ends it.
    fn call_argument_has_empty_line_after(&self, gap: Span) -> bool {
        let mut end = gap.start;
        for comment in self.source_comments_in_range(gap) {
            if self.line_breaks(end, comment.span.start) != 0 {
                break;
            }
            end = comment.span.end;
        }
        self.next_line_is_empty(end, gap.end)
    }

    /// Only the source gaps outside this argument belong to its slot.
    /// Object-internal comments remain owned by the value formatter.
    pub(super) fn argument_has_boundary_comments(&self, item: &PreparedItem) -> bool {
        if self.source_has_comment_in_range(Span::new(item.span.start, item.item_span.start)) {
            return true;
        }
        self.source_has_comment_in_range(Span::new(item.item_span.end, item.suffix_end()))
    }

    /// Inline blocks after the comma may stay with the following argument.
    /// Effective trailing ignore targets are already excluded by the item's mode;
    /// mandatory line breaks are checked on the recorded fragments.
    pub(super) fn first_callback_has_boundary_comments(&self, item: &PreparedItem) -> bool {
        if self.source_has_comment_in_range(Span::new(item.span.start, item.item_span.start)) {
            return true;
        }
        let gap = Span::new(item.item_span.end, item.suffix_end());
        let comments = self.source_comments_in_range(gap);
        let Some(comment) = comments.first() else {
            return false;
        };
        let comma = self.find_comma(gap, comments);
        comma.is_none_or(|comma| comment.span.start < comma)
    }

    pub(super) fn format_argument_dangling(
        &mut self,
        span: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<u32, FormatError> {
        let dangling = self.comments.between(span)?;
        self.comments.claim(dangling)?;
        if dangling
            .iter()
            .any(|comment| comment.kind == CommentKind::Line)
        {
            writer.break_parent();
        }
        self.format_comment_run(dangling, CommentRunLayout::Lines, writer)?;
        Ok(dangling
            .last()
            .map_or(span.start, |comment| comment.span.end))
    }
}

#[cfg(test)]
mod tests {
    use swc_next_ecma_ast::{ExprData, GetSpan, Span};

    use super::{CallArgumentFrame, CallFrameRole, FollowingItem, SelectedArgument};
    use crate::document::Writer;
    use crate::formatter::expressions::{ExpressionContext, ExpressionPosition, StringStatement};
    use crate::formatter::line_layout::LineConstraint;
    use crate::formatter::suppression::ContentMode;
    use crate::formatter::{with_call_claims, with_first_expression};

    #[test]
    fn covered_terminal_comments() {
        let context = ExpressionContext::at(ExpressionPosition::Nested);
        with_call_claims("// @ts-ignore\nrun<T>(value /* tail */);", |f, call| {
            let list = f.source_call(call, &context).unwrap();
            let end = list.first.unwrap().node.span(f.ast).end;
            assert!(matches!(
                f.terminal_close_constraint(list.closing, end),
                LineConstraint::SameLine
            ));
        });

        with_call_claims("// @ts-ignore\nrun<T>(value);", |f, call| {
            let list = f.source_call(call, &context).unwrap();
            let end = list.first.unwrap().node.span(f.ast).end;
            assert!(matches!(
                f.terminal_close_constraint(list.closing, end),
                LineConstraint::Unconstrained
            ));
        });
    }

    #[test]
    fn terminal_argument_diagnostic_head() {
        let source = "run<T>((// @ts-ignore\nvalue));";
        with_call_claims(source, |f, call| {
            let item = f
                .ast
                .get_node_in_sub_range(call.arguments(f.ast).first().unwrap());
            assert_eq!(f.source(f.terminal_argument_content_span(item)), "value");
        });
    }

    fn assert_call_frame(source: &str, check: impl Fn(CallArgumentFrame) -> bool) {
        let context = ExpressionContext::at(ExpressionPosition::Statement(StringStatement::Bare));
        with_call_claims(source, |f, call| {
            assert!(check(f.source_call(call, &context).unwrap().frame));
        });
    }

    #[test]
    fn callback_dependency_frame() {
        assert_call_frame("useEffect(() => {}, /* deps */ []);", |frame| {
            matches!(frame, CallArgumentFrame::Ordinary)
        });

        assert_call_frame("useEffect(() => { /* body */ }, []);", |frame| {
            matches!(
                frame,
                CallArgumentFrame::Fixed {
                    role: CallFrameRole::CallbackDependencies,
                    ..
                }
            )
        });
    }

    #[test]
    fn multiline_template_frame() {
        assert_call_frame("run(tag`a\nb` /* tail */);", |frame| {
            matches!(frame, CallArgumentFrame::Ordinary)
        });

        assert_call_frame("run(/* head */ tag`a\nb`);", |frame| {
            matches!(frame, CallArgumentFrame::Ordinary)
        });

        assert_call_frame("run(tag`a\nb`);", |frame| {
            matches!(
                frame,
                CallArgumentFrame::Fixed {
                    role: CallFrameRole::MultilineTemplate,
                    ..
                }
            )
        });
    }

    #[test]
    fn module_argument_comments() {
        assert_call_frame("require(/* head */ 'path');", |frame| {
            matches!(frame, CallArgumentFrame::Ordinary)
        });

        assert_call_frame("require('path' /* tail */);", |frame| {
            matches!(frame, CallArgumentFrame::Ordinary)
        });

        assert_call_frame("define([], factory // note\n);", |frame| {
            matches!(
                frame,
                CallArgumentFrame::Fixed {
                    role: CallFrameRole::Module { .. },
                    closing: LineConstraint::NewLine(_)
                }
            )
        });

        assert_call_frame("require('path');", |frame| {
            matches!(
                frame,
                CallArgumentFrame::Fixed {
                    role: CallFrameRole::Module { .. },
                    ..
                }
            )
        });
    }

    fn assert_argument_edges(source: &str, callback_owns: bool) {
        with_call_claims(source, |f, call| {
            let mut args = call
                .arguments(f.ast)
                .iter()
                .map(|id| f.ast.get_node_in_sub_range(id));
            let first: swc_next_ecma_ast::Argument = args.next().unwrap();
            let second: swc_next_ecma_ast::Argument = args.next().unwrap();
            let end = second.span(f.ast).start;
            let opening = call.callee(f.ast).span(f.ast).end + 1;
            let head_gap = Span::new(opening, first.span(f.ast).start);
            let source_head = f.source_comments_in_range(head_gap);
            let pending = f.comments.in_range(head_gap);
            let mut writer = Writer::new(f.allocator);
            let item = f
                .prepare_call_argument_item(
                    first.span(f.ast),
                    FollowingItem::Node(second.span(f.ast)),
                    Span::new(opening, end),
                    false,
                    None,
                    &mut writer,
                )
                .unwrap();
            let printed = writer.finish().print(f.options.into());
            for comment in source_head {
                assert_eq!(
                    printed.matches(f.source(comment.span)).count(),
                    usize::from(pending.iter().any(|c| c.span == comment.span))
                );
            }
            assert!(f.argument_has_boundary_comments(&item));
            assert_eq!(f.first_callback_has_boundary_comments(&item), callback_owns);
        });
    }

    #[test]
    fn argument_slot_comment_edges() {
        assert_argument_edges("run(/* head */ /* label */ first, second);", true);
        assert_argument_edges("run(first /* before */, second);", true);
        assert_argument_edges("run(first, /* after */ second);", false);
    }

    #[test]
    fn callback_parentheses_comments() {
        assert_call_frame("test(('name' /* label */), () => {});", |frame| {
            matches!(frame, CallArgumentFrame::Ordinary)
        });

        assert_call_frame("test('name', (/* callback */ () => {}));", |frame| {
            matches!(frame, CallArgumentFrame::Ordinary)
        });

        assert_call_frame("test('name', () => { /* body */ });", |frame| {
            matches!(
                frame,
                CallArgumentFrame::Fixed {
                    role: CallFrameRole::TestCallback(_),
                    ..
                }
            )
        });
    }

    fn assert_selection(source: &str, check: impl Fn(Option<SelectedArgument>) -> bool) {
        with_call_claims(source, |f, call| {
            assert!(check(f.select_argument_layout(call.arguments(f.ast))));
        });
    }

    #[test]
    fn collection_argument_content() {
        assert_selection("run(first, { /* body */ });", |item| {
            matches!(item, Some(SelectedArgument::FinalObject(_)))
        });

        assert_selection("run(first, [ /* body */ ]);", |item| {
            matches!(item, Some(SelectedArgument::FinalArray(_)))
        });

        assert_selection("run([ /* body */ ] as const);", |item| {
            matches!(item, Some(SelectedArgument::TypeWrapped(_)))
        });

        assert_selection("run(first, { /* body */ } satisfies Shape);", |item| {
            matches!(item, Some(SelectedArgument::TypeWrapped(_)))
        });

        assert_selection("run(function work() {}, { /* neighbor */ });", |item| {
            matches!(item, Some(SelectedArgument::FinalObject(_)))
        });

        assert_selection("run(first, {});", |item| item.is_none());
    }

    fn empty_call_is_protected(source: &str) -> (bool, bool) {
        with_first_expression(source, |formatter, expression| {
            let ast = formatter.ast;
            let expression = match ast.expr_data(expression) {
                ExprData::ChainExpression(chain) => chain.expression(ast),
                _ => expression,
            };
            let ExprData::CallExpression(call) = ast.expr_data(expression) else {
                panic!("expected a call")
            };
            let context = ExpressionContext::at(ExpressionPosition::Nested);
            let before = formatter.source_call(call, &context).unwrap().call_mode;
            formatter.comments.claim(ast.comments()).unwrap();
            let after = formatter.source_call(call, &context).unwrap().call_mode;
            (
                before == ContentMode::Verbatim,
                after == ContentMode::Verbatim,
            )
        })
    }

    fn list_owns_line(source: &str) -> (bool, bool) {
        with_first_expression(source, |formatter, _| {
            let first = source.find("first").unwrap() as u32;
            let second = source.find("second").unwrap() as u32;
            let item = formatter
                .prepare_delimited_item(
                    Span::new(first, first + 5),
                    FollowingItem::Node(Span::new(second, second + 6)),
                    Span::new(first, second),
                    false,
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

    #[test]
    fn empty_call_ownership() {
        assert_eq!(
            empty_call_is_protected("run(/* prettier-ignore */);"),
            (true, true)
        );

        assert_eq!(
            empty_call_is_protected("run?.<T>(/* prettier-ignore */);"),
            (true, true)
        );

        assert_eq!(
            empty_call_is_protected("factory(/* prettier-ignore */)();"),
            (false, false)
        );
    }
}
