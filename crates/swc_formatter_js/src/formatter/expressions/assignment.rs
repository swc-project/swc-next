//! Assignment layouts and borrowed operator boundaries prepared before printing.

use super::binary::BinaryLike;
use super::chains::RhsCallChainOwnership;
use super::conditional::ConditionalChain;
use super::parentheses::{
    ExpressionContent, PreparedExpressionPlan, ResolvedExpressionHead, SourceOpeningPacket,
};
use super::targets::SourceTarget;
use super::{
    ExpressionContext, ExpressionHeadStep, ExpressionOutput, ExpressionPosition, Formatter,
    HeadPlacement, MemberLayout, SourceTailOwner,
};
use crate::formatter::bindings::BindingInitializerOwner;
use crate::formatter::comments::{
    CommentBinding, CommentCursor, CommentRunLayout, HeadGapPlacement, NodeHead, PreparedHeadGap,
    PreparedHeadGaps,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::suppression::{ContentMode, DelimitedFollowing, SuppressionPosition};
use crate::formatter::types::generics::CallTypeArgumentLayout;
use crate::{FormatError, document::Writer};
use swc_next_ecma_ast::{
    AssignmentExpression, Comment, CommentKind, Expr, ExprData, GetSpan, MemberExpression,
    PropertyKeyData, Span, UnaryExpression,
};
use swc_next_formatter_core::PrintOptions;

/// Layout sees the prepared packet even when its source owner stops projection.
struct AssignmentExpressionHead<'ast> {
    content: ExpressionContent,
    source_owner: Option<Expr>,
    retains_source_head: bool,
    context: ExpressionContext<'ast>,
}

/// Layout borrows the complete RHS, independently of its source-head owner.
pub(in crate::formatter) struct AssignmentRhs<'content> {
    expression: Expr,
    content: &'content ExpressionContent,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::formatter) enum AssignmentParent {
    Statement,
    Nested,
}

#[derive(Clone, Copy)]
pub(in crate::formatter) enum RhsLayout {
    Fluid,
    Ternary { multiline_comment: bool },
    BreakAfterOperator,
    NeverBreakAfterOperator,
    GenericCall(GenericCallContinuation),
}

/// An operator can keep its value attached when the left side supplies (or
/// cannot supply) the break. Inspect the emitted left side only for these slots.
#[derive(Clone, Copy)]
pub(in crate::formatter) enum RhsByLeft {
    InlineWhenFixed,
    InlineWhenBreakable,
}

impl RhsByLeft {
    pub(in crate::formatter) fn write_left<'ast>(
        self,
        writer: &mut Writer<'ast>,
        left: impl FnOnce(&mut Writer<'ast>) -> Result<(), FormatError>,
    ) -> Result<RhsLayout, FormatError> {
        let (left, ()) = writer.record_with_value(left)?;
        let can_break = left.can_break();
        writer.write_fragment(left);
        Ok(if can_break == matches!(self, Self::InlineWhenBreakable) {
            RhsLayout::NeverBreakAfterOperator
        } else {
            RhsLayout::Fluid
        })
    }
}

#[derive(Clone, Copy)]
pub(in crate::formatter) enum GenericCallContinuation {
    /// A function type can expand before its nested type bodies.
    Flat(PrintOptions),
    /// The call's type and value arguments can wrap on the continuation.
    Grouped,
}

impl RhsLayout {
    pub(in crate::formatter) fn write_separator(self, writer: &mut Writer<'_>) {
        if matches!(self, Self::NeverBreakAfterOperator) {
            writer.space();
        } else {
            writer.line();
        }
    }

    pub(in crate::formatter) fn operand_indent(self) -> super::OperandIndent {
        match self {
            Self::Fluid
            | Self::Ternary { .. }
            | Self::BreakAfterOperator
            | Self::GenericCall(_) => super::OperandIndent::Parent,
            Self::NeverBreakAfterOperator => super::OperandIndent::Expression,
        }
    }

    pub(in crate::formatter) fn write<'ast, T>(
        self,
        writer: &mut Writer<'ast>,
        separator: impl FnOnce(&mut Writer<'ast>),
        right: impl FnOnce(&mut Writer<'ast>) -> T,
    ) -> T {
        match self {
            Self::Fluid | Self::GenericCall(_) => {
                let group = writer.named_group(false, |writer| writer.indent(separator));
                writer.indent_if_break(group, right)
            }
            Self::Ternary { multiline_comment } => {
                let group = writer.named_group(false, |writer| writer.indent(separator));
                writer.indent_if_break(group, |writer| {
                    writer.group(false, |writer| {
                        writer.indent(|writer| {
                            if !multiline_comment {
                                writer.soft_line();
                            }
                            right(writer)
                        })
                    })
                })
            }
            Self::BreakAfterOperator => writer.group(false, |writer| {
                writer.indent(|writer| {
                    separator(writer);
                    right(writer)
                })
            }),
            Self::NeverBreakAfterOperator => {
                separator(writer);
                right(writer)
            }
        }
    }

    /// A fixed operator gap cannot own conditional continuation indentation.
    pub(in crate::formatter) fn write_with_operator_constraint<'ast, T>(
        self,
        writer: &mut Writer<'ast>,
        constraint: LineConstraint,
        separator: impl FnOnce(&mut Writer<'ast>),
        right: impl FnOnce(&mut Writer<'ast>) -> Result<T, FormatError>,
    ) -> Result<T, FormatError> {
        if let Self::GenericCall(continuation) = self {
            let (call, result) = writer.record_with_value(right)?;
            let flat = (!call.preferred_breaks())
                .then(|| call.try_flat())
                .flatten();
            let (layout, call) = match continuation {
                GenericCallContinuation::Flat(print)
                    if !flat.is_some_and(|flat| writer.flat_fits_on_continuation(flat, print)) =>
                {
                    (Self::Fluid, writer.group_fragment(true, call))
                }
                GenericCallContinuation::Grouped if flat.is_none() => (Self::Fluid, call),
                _ => (Self::BreakAfterOperator, call),
            };
            layout.write(writer, separator, |writer| writer.write_fragment(call));
            Ok(result)
        } else if matches!(self, Self::Fluid) && constraint == LineConstraint::SameLine {
            separator(writer);
            right(writer)
        } else {
            self.write(writer, separator, right)
        }
    }
}

#[derive(Clone, Copy)]
enum AssignmentLayout {
    Ordinary(RhsLayout),
    OperatorLine,
    Chain,
    ChainTail,
}

pub(super) struct RhsContent {
    data: ExprData,
    unary_operand: Option<Expr>,
    head_is_framed: bool,
}

struct AssignmentSuppression<'ast> {
    gap: Span,
    opening: Option<SourceOpeningPacket<'ast>>,
    left: ContentMode,
    right: ContentMode,
}

#[derive(Clone, Copy)]
enum AssignmentHeadBreak {
    Preserve,
    Optional,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AssignmentPacketAttachment {
    Inline,
    Detached,
    Protected,
}

#[derive(Clone, Copy)]
struct AssignmentHeadPacket<'ast> {
    comments: &'ast [Comment],
    own_line: bool,
    attachment: AssignmentPacketAttachment,
    last_successor: Option<HeadGapPlacement>,
}

#[derive(Clone, Copy)]
enum AssignmentJoiningGap {
    Source(Span),
    Grouped(Span),
}

struct AssignmentPreparedHeads<'ast> {
    leading: AssignmentHeadPacket<'ast>,
    released: Option<AssignmentHeadPacket<'ast>>,
    joining: Option<AssignmentJoiningGap>,
}

pub(in crate::formatter) struct AssignmentBoundary<'ast> {
    pub(in crate::formatter) before: &'ast [Comment],
    pub(in crate::formatter) operator_line: &'ast [Comment],
    pub(in crate::formatter) leading: &'ast [Comment],
    pub(in crate::formatter) left_end: u32,
    pub(in crate::formatter) operator_span: Span,
    pub(in crate::formatter) right_start: u32,
    pub(in crate::formatter) layout_start: u32,
    pub(in crate::formatter) before_operator: LineConstraint,
    pub(in crate::formatter) after_operator: LineConstraint,
    own_line: bool,
    pub(in crate::formatter) mode: ContentMode,
    released_operand_is_verbatim: bool,
    enclosed_head_binding: Option<CommentBinding>,
    released_head: &'ast [Comment],
    head_placement: HeadPlacement<'ast>,
    prepared_unary_operand: Option<&'ast super::unary::PreparedUnaryOperand<'ast>>,
}

impl<'ast> AssignmentBoundary<'ast> {
    fn set_enclosed_head(&mut self, binding: Option<CommentBinding>) {
        self.enclosed_head_binding = binding;
    }

    /// The initializer's layout and operand modes were chosen from the whole packet.
    pub(in crate::formatter) fn retain_pending_comments(&mut self, cursor: &CommentCursor<'ast>) {
        if cursor.has_claimed_after(self.left_end) {
            self.before = cursor.pending_suffix(self.before);
            self.operator_line = cursor.pending_suffix(self.operator_line);
            self.leading = cursor.pending_suffix(self.leading);
            self.released_head = cursor.pending_suffix(self.released_head);
        }
    }

    fn left_ends_in_line_comment(&self) -> bool {
        self.before
            .last()
            .is_some_and(|comment| comment.kind == CommentKind::Line)
    }

    fn operator_line_has_suffix(&self) -> bool {
        !self.operator_line.is_empty()
            || self.left_ends_in_line_comment()
                && !matches!(self.before_operator, LineConstraint::NewLine(_))
    }

    /// The explicit operator gap takes precedence over the head's layout.
    pub(in crate::formatter) fn rhs_requires_line(&self) -> bool {
        match self.after_operator {
            LineConstraint::SameLine => false,
            LineConstraint::NewLine(_) => true,
            LineConstraint::Unconstrained => {
                self.rhs_starts_on_own_line() || self.operator_line_has_suffix()
            }
        }
    }

    /// Reserve the continuation indent for forced and conditional breaks alike.
    pub(in crate::formatter) fn rhs_needs_group(&self) -> bool {
        self.rhs_requires_line() || self.head_gap_requires_group()
    }

    pub(in crate::formatter) fn compact_rhs_layout(&self) -> RhsLayout {
        if self.rhs_needs_group() {
            RhsLayout::BreakAfterOperator
        } else {
            RhsLayout::NeverBreakAfterOperator
        }
    }

    pub(in crate::formatter) fn permits_left_layout(&self) -> bool {
        self.mode == ContentMode::Formatted
            && !self.rhs_requires_line()
            && !self.released_operand_is_verbatim
            && !self.left_ends_in_line_comment()
    }

    fn rhs_starts_on_own_line(&self) -> bool {
        self.own_line
            && !(self.mode == ContentMode::Formatted
                && self
                    .enclosed_head_binding
                    .is_some_and(|binding| !matches!(binding, CommentBinding::SourceBound)))
    }

    pub(in crate::formatter) fn resolved_right_head(&self) -> Option<ResolvedExpressionHead<'ast>> {
        self.enclosed_head_binding
            .map(|binding| ResolvedExpressionHead {
                head: self.right_head(),
                binding,
            })
    }

    fn head_gap_requires_group(&self) -> bool {
        self.head_placement
            .gaps
            .is_some_and(|gap| gap.requires_group())
    }

    pub(in crate::formatter) fn operand_context(
        &self,
        context: ExpressionContext<'ast>,
    ) -> ExpressionContext<'ast> {
        let mut context = context.with_content_mode(self.mode);
        context.head_placement = self.head_placement;
        context.with_arrow_assignment_gap(
            self.after_operator,
            !self.leading.is_empty() || !self.released_head.is_empty(),
        )
    }

    pub(in crate::formatter) fn right_head(&self) -> NodeHead<'ast> {
        // This complete borrowed source packet keeps its internal gaps and the
        // final gap to its actual head, including a generated grammar opener.
        // RHS grouping and semantic enclosure ownership are independent facts.
        let source_gap = self.mode == ContentMode::Formatted
            || self.own_line
            || self
                .leading
                .iter()
                .any(|comment| comment.kind == CommentKind::Line);
        NodeHead {
            comments: self.leading,
            content_start: self.right_start,
            layout: if source_gap {
                CommentRunLayout::Source
            } else {
                CommentRunLayout::FlatLeading(self.layout_start)
            },
            gap_end: source_gap.then_some(self.layout_start),
        }
    }
}

pub(in crate::formatter) struct InitializerSource {
    /// An ignore before the equals sign binds the value and its preceding source line.
    pub(in crate::formatter) suppressed_before_equals: bool,
    tail: InitializerTail,
}

enum InitializerTail {
    Value,
    /// A list owns a comment beyond the value that occupies its trailing edge.
    ThroughComment(u32),
    /// A class-field terminator binds the original value tail.
    Bound,
}

impl InitializerSource {
    pub(in crate::formatter) const VALUE: Self = Self {
        suppressed_before_equals: false,
        tail: InitializerTail::Value,
    };

    pub(in crate::formatter) const BOUND_VALUE: Self = Self {
        tail: InitializerTail::Bound,
        ..Self::VALUE
    };

    pub(in crate::formatter) fn with_following_comment(end: Option<u32>) -> Self {
        Self {
            tail: end.map_or(InitializerTail::Value, InitializerTail::ThroughComment),
            ..Self::VALUE
        }
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter) fn assignment_right_operand(
        &self,
        assignment: AssignmentExpression,
        enclosing_mode: Option<ContentMode>,
    ) -> Option<(Expr, ContentMode)> {
        let target = self.assignment_source_target(assignment).ok()?;
        let right = assignment.right(self.ast);
        if let Some(source) = self.assignment_suppression(&target, right) {
            return (source.opening.is_none()
                && (source.right == ContentMode::Verbatim || enclosing_mode.is_some()))
            .then_some((right, source.right));
        }
        let context = ExpressionContext::at(ExpressionPosition::AssignmentRight(
            AssignmentParent::Nested,
        ))
        .with_source_tail_owner(SourceTailOwner::Enclosure);
        // An own-line directive after the operator belongs to the ordinary
        // initializer boundary, even when the suppression path leaves it alone.
        let gap = Span::new(target.left_end(), right.span(self.ast).start);
        let mode = if self.source_content_mode(gap) == ContentMode::Verbatim {
            let content = self.expression_content(right);
            let rhs = self.assignment_rhs(right, &content);
            let boundary = self
                .assignment_value_boundary(&target, &rhs, context)
                .ok()?;
            (boundary.mode == ContentMode::Verbatim || enclosing_mode.is_some())
                .then_some(boundary.mode)
        } else {
            enclosing_mode
        };
        if let ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(right) {
            let context = context.with_content_mode(mode.unwrap_or(ContentMode::Formatted));
            let (inner, printed) = self.source_parentheses_head_operand(pair, context)?;
            return (printed == ContentMode::Verbatim || mode.is_some())
                .then_some((inner, printed));
        }
        mode.map(|mode| (right, mode))
    }

    fn assignment_value_boundary(
        &self,
        target: &SourceTarget,
        rhs: &AssignmentRhs<'_>,
        context: ExpressionContext<'ast>,
    ) -> Result<AssignmentBoundary<'ast>, FormatError> {
        self.prepare_initializer_boundary(
            Span::new(target.span().start, target.left_end()),
            rhs,
            target.operator_span,
            InitializerSource::VALUE,
            context,
        )
    }

    pub(super) fn assignment_head_operand(
        &self,
        assignment: AssignmentExpression,
        context: ExpressionContext<'ast>,
    ) -> Result<Option<(Expr, ExpressionContext<'ast>)>, FormatError> {
        let target = self.assignment_source_target(assignment)?;
        let suppression = self.assignment_suppression(&target, assignment.right(self.ast));
        let mode = suppression.map_or(ContentMode::Formatted, |source| source.left);
        Ok(target.statement_head_operand(context.assignment_left(mode)))
    }

    pub(super) fn format_assignment_with_raw_end(
        &mut self,
        assignment: AssignmentExpression,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let mut target = self.assignment_source_target(assignment)?;
        let right = assignment.right(self.ast);
        let simple = target
            .simple()
            .map(|target| self.ast.expr_data(target.expression()));
        let identifier_target = matches!(simple, Some(ExprData::IdentifierReference(_)));
        let decorated_function = match simple {
            Some(ExprData::MemberExpression(member)) if self.is_module_exports_target(member) => {
                self.decorated_function_call(right)
            }
            _ => None,
        };
        let parent = match context.position {
            ExpressionPosition::Statement(_) => AssignmentParent::Statement,
            _ => AssignmentParent::Nested,
        };
        let mut right_context = ExpressionContext::at(ExpressionPosition::AssignmentRight(parent))
            .with_source_tail_owner(SourceTailOwner::Enclosure)
            .with_tail_owner(context.tail_owner)
            .with_tail_boundary(context.tail_boundary)
            .with_decorated_function_call(decorated_function);
        if !identifier_target {
            right_context = right_context.with_member_layout(MemberLayout::RhsNonIdentifierTarget);
        }
        if let Some(source) = self.assignment_suppression(&target, right) {
            if source.left == ContentMode::Formatted
                && let Some(pattern) = target.binding()
            {
                target.set_binding_group(self.bound_initializer_binding_group(pattern));
            }
            return writer.group(false, |writer| {
                let leading = self.comments.between(Span::new(
                    assignment.span(self.ast).start,
                    target.span().start,
                ))?;
                self.comments.claim(leading)?;
                self.format_comment_run(
                    leading,
                    CommentRunLayout::Leading(target.span().start),
                    writer,
                )?;
                let tail = self.format_source_target(
                    &target,
                    context.assignment_left(source.left),
                    writer,
                )?;
                self.format_expression_tail(tail, writer)?;
                let gap =
                    self.format_delimited_source_gap(source.gap, DelimitedFollowing::Node, writer)?;
                gap.following
                    .write(writer, FlatSeparator::Space, Writer::space);
                let right_context = right_context.with_content_mode(source.right);
                match source.opening {
                    Some(opening) => self
                        .format_source_opening_packet(opening, right_context, writer)
                        .map(ExpressionOutput::closed),
                    None => self.format_expression_with_leading_comments_and_raw_end(
                        right,
                        NodeHead {
                            comments: &[],
                            content_start: right.span(self.ast).start,
                            layout: CommentRunLayout::Leading(right.span(self.ast).start),
                            gap_end: None,
                        },
                        right_context,
                        writer,
                    ),
                }
            });
        }
        let content = self.expression_content(right);

        let data = content.data;
        let operator = target.operator();
        let right_context =
            right_context.with_punctuation_destination(context.punctuation_destination);
        let rhs = self.assignment_rhs(right, &content);
        let boundary = self.assignment_value_boundary(&target, &rhs, right_context)?;
        let right_context = boundary.operand_context(right_context);
        let mut layout = self.assignment_layout(&rhs, context.position, right_context, &boundary);
        let binding = target.binding();
        let mut keeps_rhs_inline = false;
        if let Some(pattern) = binding {
            let group = if matches!(layout, AssignmentLayout::Ordinary(_)) {
                let (group, inline) = self.binding_initializer_layout(
                    pattern,
                    BindingInitializerOwner::Assignment,
                    data,
                    &boundary,
                );
                if inline {
                    layout = AssignmentLayout::Ordinary(RhsLayout::NeverBreakAfterOperator);
                    keeps_rhs_inline = true;
                }
                group
            } else {
                self.nested_binding_group(pattern)
            };
            target.set_binding_group(group);
        }
        let write_left = |formatter: &mut Self, writer: &mut Writer<'ast>| {
            let leading = formatter.comments.between(Span::new(
                assignment.span(formatter.ast).start,
                target.span().start,
            ))?;
            formatter.comments.claim(leading)?;
            formatter.format_comment_run(
                leading,
                CommentRunLayout::Leading(target.span().start),
                writer,
            )?;
            let tail = formatter.format_source_target(
                &target,
                context.assignment_left(ContentMode::Formatted),
                writer,
            )?;
            formatter.format_expression_tail(tail, writer)?;
            formatter.comments.claim(boundary.before)?;
            formatter.format_comment_run(
                boundary.before,
                CommentRunLayout::SourceAfter(boundary.left_end),
                writer,
            )
        };
        let fixed = match layout {
            AssignmentLayout::Ordinary(layout) if !keeps_rhs_inline => {
                self.fixed_left_rhs_layout(data, &boundary, layout)
            }
            _ => None,
        };
        let fixed_identifier = identifier_target
            && !target.has_retained_parentheses()
            && assignment.span(self.ast).start == target.span().start
            && boundary.before.is_empty();
        let write = |writer: &mut Writer<'ast>| {
            let layout = match fixed {
                Some(layout) if fixed_identifier => {
                    write_left(self, writer)?;
                    AssignmentLayout::Ordinary(layout)
                }
                Some(_) => AssignmentLayout::Ordinary(
                    RhsByLeft::InlineWhenFixed
                        .write_left(writer, |writer| write_left(self, writer))?,
                ),
                None => {
                    write_left(self, writer)?;
                    layout
                }
            };
            boundary
                .before_operator
                .write(writer, FlatSeparator::Space, Writer::space);
            writer.text(operator);
            self.format_operator_line_comments(boundary.operator_line, writer)?;
            let mut right_context = right_context;
            if matches!(layout, AssignmentLayout::ChainTail) {
                right_context = right_context
                    .with_arrow_layout(super::arrows::ArrowLayout::AssignmentContinuation);
            }
            if right_context.is_formatted_conditional_rhs(data) {
                let operand_indent = match layout {
                    AssignmentLayout::Ordinary(rhs_layout) => rhs_layout.operand_indent(),
                    AssignmentLayout::OperatorLine | AssignmentLayout::ChainTail => {
                        super::OperandIndent::Parent
                    }
                    AssignmentLayout::Chain => super::OperandIndent::Expression,
                };
                right_context = right_context.with_operand_indent(operand_indent);
            }
            let write_right = |writer: &mut Writer<'ast>| {
                self.format_assignment_right_output(
                    right,
                    Some(content),
                    &boundary,
                    right_context,
                    writer,
                )
            };
            let separator = |writer: &mut Writer<'ast>| {
                boundary
                    .after_operator
                    .write(writer, FlatSeparator::Space, |writer| {
                        if boundary.rhs_requires_line() {
                            writer.hard_line();
                        } else if let AssignmentLayout::Ordinary(layout) = layout {
                            layout.write_separator(writer);
                        } else {
                            writer.line();
                        }
                    });
            };
            let tail = match layout {
                AssignmentLayout::Ordinary(rhs_layout)
                    if binding.is_some()
                        && matches!(rhs_layout, RhsLayout::NeverBreakAfterOperator) =>
                {
                    writer.group(false, |writer| {
                        rhs_layout.write_with_operator_constraint(
                            writer,
                            boundary.after_operator,
                            separator,
                            write_right,
                        )
                    })
                }
                AssignmentLayout::Ordinary(rhs_layout) => rhs_layout
                    .write_with_operator_constraint(
                        writer,
                        boundary.after_operator,
                        separator,
                        write_right,
                    ),
                AssignmentLayout::OperatorLine | AssignmentLayout::ChainTail => {
                    writer.indent(|writer| {
                        separator(writer);
                        write_right(writer)
                    })
                }
                AssignmentLayout::Chain => {
                    separator(writer);
                    write_right(writer)
                }
            }?;
            Ok(tail)
        };
        match layout {
            AssignmentLayout::Chain | AssignmentLayout::ChainTail => write(writer),
            _ => writer.group(false, write),
        }
    }

    /// Emit the prepared operator packet and complete RHS in their shared frame.
    pub(in crate::formatter) fn format_assignment_right_output(
        &mut self,
        right: Expr,
        content: Option<ExpressionContent>,
        boundary: &AssignmentBoundary<'ast>,
        mut context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.comments.claim(boundary.leading)?;
        if boundary.layout_start > boundary.right_start
            && content
                .as_ref()
                .is_some_and(|content| matches!(content.data, ExprData::ConditionalExpression(_)))
        {
            context.claimed_head_end = boundary.layout_start;
        }
        match content {
            Some(content) => {
                if let Some(unary) = boundary.prepared_unary_operand {
                    let plan = PreparedExpressionPlan::Unary(unary);
                    return self.format_assignment_right_with_plan(
                        right, content, boundary, context, &plan, writer,
                    );
                }
                match boundary.resolved_right_head() {
                    Some(head) => self.format_prepared_expression_with_resolved_head_and_raw_end(
                        right, content, head, context, writer,
                    ),
                    None => self.format_prepared_expression_with_leading_comments_and_raw_end(
                        right,
                        content,
                        boundary.right_head(),
                        context,
                        writer,
                    ),
                }
            }
            None => {
                // A parent can select raw mode after preparing these facts.
                // The lazy binding entry expires them in its final raw context.
                debug_assert!(context.content_mode == ContentMode::Verbatim);
                self.format_expression_with_leading_comments_and_raw_end(
                    right,
                    boundary.right_head(),
                    context,
                    writer,
                )
            }
        }
    }

    fn format_assignment_right_with_plan(
        &mut self,
        right: Expr,
        content: ExpressionContent,
        boundary: &AssignmentBoundary<'ast>,
        context: ExpressionContext<'ast>,
        plan: &PreparedExpressionPlan<'_, 'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        match boundary.resolved_right_head() {
            Some(head) => self.format_expression_leading_with_plan(
                right,
                Some(content),
                head,
                context,
                plan,
                writer,
            ),
            None => self.format_prepared_expression_with_plan_and_leading_comments(
                right,
                content,
                boundary.right_head(),
                context,
                plan,
                writer,
            ),
        }
    }

    fn is_module_exports_target(&self, member: MemberExpression) -> bool {
        let ast = self.ast;
        if member.computed(ast) || member.optional(ast) {
            return false;
        }
        matches!(
            (ast.expr_data(member.object(ast)), ast.property_key_data(member.property(ast))),
            (ExprData::IdentifierReference(object), PropertyKeyData::IdentifierName(property))
                if ast.get_utf8(object.name(ast)) == "module"
                    && ast.get_utf8(property.name(ast)) == "exports"
        )
    }

    #[inline(always)]
    fn assignment_suppression(
        &self,
        target: &SourceTarget,
        right: Expr,
    ) -> Option<AssignmentSuppression<'ast>> {
        if !self.has_suppression {
            return None;
        }
        let gap = Span::new(target.span().end, right.span(self.ast).start);
        self.prepare_assignment_suppression(gap, target.operator_span, right)
    }

    fn prepare_assignment_suppression(
        &self,
        gap: Span,
        operator: Span,
        right: Expr,
    ) -> Option<AssignmentSuppression<'ast>> {
        let opening = self.source_opening_packet(right);
        let inspection_end = opening.map_or(gap.end, |packet| packet.content_span.start);
        let comments = self.source_comments_in_range(gap);
        let enclosed = opening.map_or(&[][..], |packet| packet.comments);
        if self.content_mode(comments) != ContentMode::Verbatim && enclosed.is_empty() {
            return None;
        }
        let mut inner = opening.map_or(right, |packet| packet.content);
        while let ExprData::ParenthesizedExpression(node) = self.ast.expr_data(inner) {
            inner = node.expression(self.ast);
        }
        let complex = matches!(
            self.ast.expr_data(inner),
            ExprData::ArrayExpression(_) | ExprData::ObjectExpression(_)
        );
        let mut source = AssignmentSuppression {
            gap,
            opening,
            left: ContentMode::Formatted,
            right: ContentMode::Formatted,
        };
        let runs = self
            .suppressed_comment_runs(comments, gap.end)
            .chain(self.suppressed_comment_runs(enclosed, inspection_end));
        for (run, position) in runs {
            // Only a post-operator packet can reach the existing RHS head.
            // Pre-operator and enclosed packets resolve their own raw RHS owner.
            if matches!(position, SuppressionPosition::OwnLine)
                && operator.end <= run[0].span.start
                && run[0].span.start < gap.end
            {
                continue;
            }
            for &comment in run {
                if !self.has_suppression_in(comment.span) {
                    continue;
                }
                let left = match position {
                    SuppressionPosition::OwnLine => false,
                    SuppressionPosition::EndOfLine => comment.kind == CommentKind::Line && !complex,
                    SuppressionPosition::Inline => comment.span.end <= operator.start,
                };
                if left {
                    source.left = ContentMode::Verbatim;
                } else {
                    source.right = ContentMode::Verbatim;
                }
            }
        }
        (source.left == ContentMode::Verbatim || source.right == ContentMode::Verbatim)
            .then_some(source)
    }

    pub(in crate::formatter) fn assignment_rhs<'content>(
        &self,
        expression: Expr,
        content: &'content ExpressionContent,
    ) -> AssignmentRhs<'content> {
        AssignmentRhs {
            expression,
            content,
        }
    }

    fn assignment_expression_head(
        &self,
        content: &ExpressionContent,
        mut context: ExpressionContext<'ast>,
        opaque_type_head: bool,
    ) -> Result<Option<AssignmentExpressionHead<'ast>>, FormatError> {
        let mut data = content.data;
        let mut operand_owner = None;
        let mut legacy_projection = None;
        loop {
            if !matches!(
                data,
                ExprData::ChainExpression(_)
                    | ExprData::MemberExpression(_)
                    | ExprData::CallExpression(_)
                    | ExprData::TsInstantiationExpression(_)
                    | ExprData::TsAsExpression(_)
                    | ExprData::TsSatisfiesExpression(_)
            ) {
                return Ok(None);
            }
            let (expression, operand_context) = match self.expression_head_step(data, context)? {
                ExpressionHeadStep::Operand(child, next) => (child, next),
                ExpressionHeadStep::Verbatim(owner) => {
                    (owner, context.with_content_mode(ContentMode::Verbatim))
                }
                ExpressionHeadStep::Leaf => return Ok(None),
            };
            let annotation = match data {
                ExprData::TsAsExpression(node) => Some(node.type_annotation(self.ast)),
                ExprData::TsSatisfiesExpression(node) => Some(node.type_annotation(self.ast)),
                _ => None,
            };
            if annotation.is_some()
                && (opaque_type_head || context.content_mode == ContentMode::Verbatim)
            {
                return Ok(legacy_projection);
            }
            if let Some(annotation) = annotation.filter(|_| self.has_suppression) {
                let end = expression.span(self.ast).end;
                if !self
                    .source_comments_overlapping(Span::new(end, annotation.span(self.ast).start))
                    .is_empty()
                {
                    return Ok(legacy_projection);
                }
            }
            context = if annotation.is_some() {
                operand_context
                    .with_tail_owner(super::TailOwner::ParentOperation)
                    .with_conditional_envelope(context.conditional_envelope.terminal_head())
            } else {
                operand_context
            };
            let head = self.expression_content(expression);
            if self.commented_operand_parentheses(&head, context).is_some() {
                return Ok(legacy_projection);
            }
            let retains_source_head = head
                .parentheses
                .is_some_and(|removed| removed.head.has_comments)
                && expression
                    .as_parenthesized_expression(self.ast)
                    .is_some_and(|pair| {
                        !self.source_parentheses_head_is_removable(pair, &head, context)
                    });
            if context.content_mode == ContentMode::Verbatim
                || retains_source_head
                || head.parentheses.is_some_and(|removed| {
                    !removed.head.binding.allows_relocation(None)
                        || self.expression_has_generated_head_frame(&head, context)
                })
            {
                if annotation.is_some() {
                    return Ok(legacy_projection);
                }
                // A packet or physical frame belongs to this operand, not the
                // complete RHS. Keep its normalized packet for layout inspection.
                return Ok(Some(AssignmentExpressionHead {
                    content: head,
                    source_owner: Some(expression),
                    retains_source_head,
                    context,
                }));
            }
            if annotation.is_some() && operand_owner.is_none() {
                operand_owner = Some(expression);
            }
            if operand_owner.is_some()
                && head
                    .parentheses
                    .is_some_and(|removed| removed.head.has_comments)
            {
                return Ok(Some(AssignmentExpressionHead {
                    content: head,
                    source_owner: operand_owner,
                    retains_source_head: false,
                    context,
                }));
            }
            data = match head.data {
                data @ (ExprData::ChainExpression(_)
                | ExprData::MemberExpression(_)
                | ExprData::CallExpression(_)
                | ExprData::TsInstantiationExpression(_)
                | ExprData::TsAsExpression(_)
                | ExprData::TsSatisfiesExpression(_)) => {
                    if operand_owner.is_none()
                        && matches!(
                            data,
                            ExprData::TsAsExpression(_) | ExprData::TsSatisfiesExpression(_)
                        )
                    {
                        // Keep the existing transparent-head result if the new
                        // type edge turns out to own an opaque source frame.
                        legacy_projection = Some(AssignmentExpressionHead {
                            content: head,
                            source_owner: None,
                            retains_source_head: false,
                            context,
                        });
                    }
                    data
                }
                _ => {
                    return Ok(Some(AssignmentExpressionHead {
                        content: head,
                        source_owner: operand_owner,
                        retains_source_head: false,
                        context,
                    }));
                }
            };
        }
    }

    pub(super) fn released_head_requires_line(&self, comments: &[Comment], start: u32) -> bool {
        comments.iter().enumerate().any(|(index, comment)| {
            let next = comments
                .get(index + 1)
                .map_or(start, |next| next.span.start);
            self.line_breaks(comment.span.start, comment.span.end) != 0
                || self
                    .prepare_leading_comment_gap(comment.span, comment.kind, next)
                    .gap
                    .requires_line()
        })
    }

    /// A JSDoc comment immediately attached to a retained pair can move with
    /// the pair. Keep a blank line or a break between the comment and its target.
    fn assignment_annotation_can_join(
        &self,
        operator_end: u32,
        comments: &[Comment],
        value: ExprData,
    ) -> bool {
        let ([comment], ExprData::ParenthesizedExpression(pair)) = (comments, value) else {
            return false;
        };
        let opening = pair.span(self.ast).start;
        self.is_jsdoc(*comment)
            && !self.has_suppression_in(comment.span)
            && comment.span.end <= opening
            && self.line_breaks(operator_end, comment.span.start) == 1
            && self.line_breaks(comment.span.start, opening) == 0
    }

    /// Source packet internals and source-owner attachment are summarized once.
    fn assignment_head_packet(
        &self,
        comments: &'ast [Comment],
        first_break: AssignmentHeadBreak,
    ) -> Result<AssignmentHeadPacket<'ast>, FormatError> {
        let mut packet = AssignmentHeadPacket {
            comments,
            own_line: false,
            attachment: comments
                .first()
                .map_or(AssignmentPacketAttachment::Detached, |first| {
                    if self.layout_position_starts_line(first.span.start) {
                        AssignmentPacketAttachment::Detached
                    } else {
                        AssignmentPacketAttachment::Inline
                    }
                }),
            last_successor: None,
        };
        let mut previous: Option<Comment> = None;
        for (index, &comment) in comments.iter().enumerate() {
            let alignable = self.comment_is_alignable(comment)?;
            let starts_line = (index != 0 || matches!(first_break, AssignmentHeadBreak::Preserve))
                && self.layout_line_starts_line(comment.span.start);
            packet.own_line |= comment.kind == CommentKind::Line || starts_line || alignable;
            if let Some(previous) = previous {
                let separated = self.line_breaks(previous.span.end, comment.span.start) != 0;
                packet.last_successor = Some(if separated {
                    HeadGapPlacement::OwnLine
                } else {
                    HeadGapPlacement::Inline
                });
                if separated && packet.attachment == AssignmentPacketAttachment::Inline {
                    packet.attachment = AssignmentPacketAttachment::Detached;
                }
            }
            if self.has_suppression_in(comment.span) {
                packet.attachment = AssignmentPacketAttachment::Protected;
            } else if (comment.kind == CommentKind::Line || alignable)
                && packet.attachment == AssignmentPacketAttachment::Inline
            {
                packet.attachment = AssignmentPacketAttachment::Detached;
            }
            previous = Some(comment);
        }
        Ok(packet)
    }

    fn assignment_joining_gap(
        &self,
        boundary: &AssignmentBoundary<'ast>,
        leading: AssignmentHeadPacket<'ast>,
        released: Option<AssignmentHeadPacket<'ast>>,
    ) -> Option<AssignmentJoiningGap> {
        let released = released?;
        let last = leading.comments.last()?;
        if released.comments.is_empty() {
            return None;
        }
        let gap = Span::new(last.span.end, boundary.layout_start);
        Some(
            if boundary.mode == ContentMode::Formatted
                && boundary.enclosed_head_binding.is_none()
                && leading.attachment == AssignmentPacketAttachment::Inline
                && released.attachment == AssignmentPacketAttachment::Inline
                && self.line_breaks(gap.start, gap.end) <= 1
            {
                AssignmentJoiningGap::Grouped(gap)
            } else {
                AssignmentJoiningGap::Source(gap)
            },
        )
    }

    fn assignment_head_gaps(
        &self,
        boundary: &AssignmentBoundary<'ast>,
        heads: &AssignmentPreparedHeads<'ast>,
        content: &ExpressionContent,
        mode: ContentMode,
    ) -> Option<&'ast PreparedHeadGaps> {
        if mode != ContentMode::Formatted
            || boundary.mode != ContentMode::Formatted
            || boundary.enclosed_head_binding.is_some()
        {
            return None;
        }
        let packet = heads.released.unwrap_or(heads.leading);

        let placement = packet
            .last_successor
            .unwrap_or(if boundary.rhs_requires_line() {
                HeadGapPlacement::OwnLine
            } else {
                HeadGapPlacement::Inline
            });
        let (head, next) = if heads.released.is_some() {
            (
                PreparedHeadGap::new(packet.comments, placement),
                content.expression.span(self.ast).start,
            )
        } else {
            let last = packet.comments.last()?;
            let adjacent = boundary
                .head_placement
                .destination
                .is_some_and(|owner| owner.keeps_source_token())
                && boundary.layout_start == boundary.right_start
                && last.span.end <= boundary.right_start
                && self
                    .source(Span::new(last.span.end, boundary.right_start))
                    .chars()
                    .all(super::super::source::is_source_whitespace);
            if adjacent {
                (
                    PreparedHeadGap::source_adjacent(
                        packet.comments,
                        placement,
                        boundary.right_start,
                    ),
                    boundary.right_start,
                )
            } else if content
                .parentheses
                .is_none_or(|removed| removed.head.binding.allows_relocation(None))
            {
                // The gap ends at the outer opener even if another pair survives.
                (
                    PreparedHeadGap::new(packet.comments, placement),
                    boundary.layout_start,
                )
            } else {
                return None;
            }
        };
        let mut grouped = matches!(placement, HeadGapPlacement::Inline)
            && self.can_join_child(packet.comments, next);
        let prefix = if let Some(AssignmentJoiningGap::Grouped(gap)) = heads.joining {
            grouped |= self.line_breaks(gap.start, gap.end) != 0;
            PreparedHeadGap::new(heads.leading.comments, HeadGapPlacement::Inline)
        } else {
            None
        };
        PreparedHeadGaps::new(prefix, head, grouped).map(|gaps| &*self.allocator.alloc(gaps))
    }

    pub(in crate::formatter) fn prepare_initializer_boundary(
        &self,
        left: Span,
        rhs: &AssignmentRhs<'_>,
        operator_span: Span,
        initializer: InitializerSource,
        context: ExpressionContext<'ast>,
    ) -> Result<AssignmentBoundary<'ast>, FormatError> {
        let left_end = left.end;
        let mut boundary = 'prepared: {
            let value = rhs.expression.span(self.ast);
            let source_right_end = match initializer.tail {
                InitializerTail::ThroughComment(end) => end,
                _ => value.end,
            };
            let content = rhs.content;
            let enclosing = content.expression;
            let source_opening = content
                .parentheses
                .map(|removed| removed.source.outer.start);
            let (previous, remaining) = self.split_source_comments_by_start(left_end);
            let original_right_start = content.expression.span(self.ast).start;
            let (original_count, original_before_count) = if self.has_suppression {
                let count =
                    remaining.partition_point(|comment| comment.span.end <= original_right_start);
                let before = remaining[..count]
                    .partition_point(|comment| comment.span.end <= operator_span.start);
                (count, before)
            } else {
                (0, 0)
            };
            let mut before_mode = ContentMode::Formatted;
            let mut first_after_suppression = None;
            if self.has_suppression {
                for (index, &comment) in remaining[..original_count].iter().enumerate() {
                    if !self.has_suppression_in(comment.span) {
                        continue;
                    }
                    if index < original_before_count {
                        before_mode = ContentMode::Verbatim;
                    } else if first_after_suppression.is_none() {
                        first_after_suppression = Some(index);
                    }
                }
            }
            let verbatim_rhs = initializer.suppressed_before_equals
                || context.is_verbatim()
                || first_after_suppression
                    .is_some_and(|index| remaining[index].span.end <= value.start);
            let overlaps_left = previous
                .last()
                .is_some_and(|comment| comment.span.end > left_end);
            let has_source_packet = overlaps_left
                || remaining
                    .first()
                    .is_some_and(|comment| comment.span.start < source_right_end);
            // A clear complete RHS has no source head to rebind. The advancing
            // comment cursor and the smaller operator gap cannot establish this.
            let clear_rhs_source =
                !has_source_packet && context.content_mode == ContentMode::Formatted;
            let projected = if clear_rhs_source || verbatim_rhs {
                // Projecting through a call or member head would include that
                // descendant's comments in the immutable initializer's prefix.
                None
            } else {
                self.assignment_expression_head(
                    content,
                    context,
                    overlaps_left
                        || before_mode == ContentMode::Verbatim
                        || first_after_suppression.is_some(),
                )?
            };
            let content = projected.as_ref().map_or(content, |head| &head.content);
            let right_start = projected
                .as_ref()
                .and_then(|head| head.source_owner)
                .unwrap_or(content.expression)
                .span(self.ast)
                .start;
            let comments = remaining;
            let count = if clear_rhs_source {
                0
            } else if self.has_suppression && right_start == original_right_start {
                original_count
            } else {
                comments.partition_point(|comment| comment.span.end <= right_start)
            };
            let comments = &comments[..count];
            let before_count = if self.has_suppression {
                original_before_count
            } else {
                comments.partition_point(|comment| comment.span.end <= operator_span.start)
            };
            if self.has_suppression && first_after_suppression.is_none() && count > original_count {
                first_after_suppression = comments[original_count..]
                    .iter()
                    .position(|&comment| self.has_suppression_in(comment.span))
                    .map(|index| original_count + index);
            }
            let after_mode = if first_after_suppression.is_some_and(|index| index < count) {
                ContentMode::Verbatim
            } else {
                ContentMode::Formatted
            };
            // The verbatim RHS owns the comments inside its source opener.
            let verbatim_opening = source_opening.filter(|&opening| {
                (verbatim_rhs || after_mode == ContentMode::Verbatim) && opening < right_start
            });
            let (right_start, comments) = if let Some(opening) = verbatim_opening {
                let count = comments.partition_point(|comment| comment.span.end <= opening);
                (opening, &comments[..count])
            } else {
                (right_start, comments)
            };

            let mut inline_test_head = false;
            let (exposed, released_tag_cast_line) = if !clear_rhs_source
                && projected.is_none()
                && before_mode == ContentMode::Formatted
                && after_mode == ContentMode::Formatted
                && content
                    .parentheses
                    .is_none_or(|removed| !removed.head.has_comments)
                && self.comment_binding(comments, None).allows_relocation(None)
            {
                let source = &remaining[comments.len()..];
                if let ExprData::TaggedTemplateExpression(_template) = content.data {
                    // The tag selects its actual emitted head. The assignment
                    // only owns the continuation required by that released run.
                    let head = self.relocatable_released_expression_head(
                        rhs.expression,
                        content,
                        context,
                        source,
                    )?;

                    (
                        head.filter(|head| {
                            self.released_head_requires_line(head.comments, head.content_start)
                        }),
                        false,
                    )
                } else if let ExprData::ConditionalExpression(conditional) = content.data
                    && comments.is_empty()
                    && self.resolve_conditional_chain(context.conditional_chain, conditional)
                        == ConditionalChain::Standard
                {
                    let head = self
                        .released_conditional_test_head(
                            rhs.expression,
                            content,
                            context,
                            source,
                            true,
                        )?
                        .filter(|head| {
                            head.comments.last().is_some_and(|last| {
                                self.line_breaks(last.span.end, head.content_start) <= 1
                            }) || head.comments.iter().any(|comment| {
                                comment.kind == CommentKind::Line
                                    || self.line_breaks(comment.span.start, comment.span.end) != 0
                            })
                        });
                    inline_test_head = head
                        .as_ref()
                        .is_some_and(|head| self.released_test_head_can_share_line(head));
                    (head, false)
                } else {
                    (
                        self.ordinary_released_expression_head(
                            rhs.expression,
                            content,
                            context,
                            source,
                        )?,
                        false,
                    )
                }
            } else {
                (None, false)
            };
            // Inline logical collections already own their continuation.
            // The operator-leading packet belongs to the breaking RHS path.
            let exposed = exposed.filter(|_| {
                !matches!(content.data, ExprData::LogicalExpression(_))
                    || self.assignment_right_fluid_content(content.data).is_none()
            });
            let comments = exposed.as_ref().map_or(comments, |head| {
                &remaining[..comments.len() + head.comments.len()]
            });
            let retains_source_head = projected
                .as_ref()
                .is_some_and(|head| head.retains_source_head);
            let mut boundary = AssignmentBoundary {
                before: &[],
                operator_line: &[],
                leading: &[],
                left_end,
                operator_span,
                right_start,
                layout_start: exposed
                    .as_ref()
                    .map_or(right_start, |head| head.content_start),
                before_operator: LineConstraint::Unconstrained,
                after_operator: LineConstraint::Unconstrained,
                own_line: released_tag_cast_line,
                mode: if verbatim_rhs {
                    ContentMode::Verbatim
                } else {
                    after_mode
                },
                released_operand_is_verbatim: false,
                enclosed_head_binding: None,
                released_head: &[],
                head_placement: HeadPlacement::in_scope(context.head_placement.scope),
                prepared_unary_operand: None,
            };
            let head_context = projected.as_ref().map_or(&context, |head| &head.context);
            let head_mode = head_context.content_mode;
            let mut released_head = None;
            if let Some(removed) = content.parentheses
                && removed.head.has_comments
            {
                let movable = verbatim_opening.is_none()
                    && head_mode == ContentMode::Formatted
                    && removed.head.binding.allows_relocation(None)
                    && !retains_source_head;
                // Adjacent heads from erased pairs form one packet at the
                // assignment. Stop at the first retained operand opener.
                let mut end = content.expression.span(self.ast).start;
                if movable
                    && let Some(inner) =
                        self.released_operand_head(content.expression, *head_context)?
                {
                    end = inner.content_start;
                }
                let head =
                    self.source_comments_in_range(Span::new(removed.source.outer.start, end));
                if movable {
                    released_head = Some(head);
                } else {
                    boundary.own_line =
                        head.iter().any(|comment| comment.kind == CommentKind::Line);
                }
            }
            if let ExprData::ParenthesizedExpression(pair) = content.data
                && let Some(head) = self.initializer_ignored_parentheses_head(pair)
            {
                boundary.own_line = self
                    .source_comments_in_range(head)
                    .iter()
                    .any(|comment| comment.kind == CommentKind::Line);
            }

            if self.has_suppression
                && boundary.mode == ContentMode::Formatted
                && let ExprData::ParenthesizedExpression(pair) = rhs.content.data
                && let Some((operand, ContentMode::Verbatim)) =
                    self.source_parentheses_head_operand(pair, context)
                && let Some(first) = self
                    .source_comments_in_range(Span::new(
                        pair.span(self.ast).start,
                        operand.span(self.ast).start,
                    ))
                    .first()
            {
                // Keep the exterior comments with the ignored value. Their final
                // gap ends at the source opener, which owns the line inside the pair.
                boundary.released_operand_is_verbatim = true;
                boundary.own_line |= self.layout_line_starts_line(first.span.start)
                    && self.source_line_breaks(first.span.end, operand.span(self.ast).start) != 0;
            }
            if comments.is_empty() {
                // Only an actual released packet needs an emitted owner or gap.
                // Retained heads have already contributed their own-line constraint.
                let Some(head) = released_head.filter(|head| !head.is_empty()) else {
                    break 'prepared boundary;
                };
                let released = self.assignment_head_packet(head, AssignmentHeadBreak::Optional)?;
                boundary.own_line |= released.own_line;
                boundary.released_head = released.comments;
                let heads = AssignmentPreparedHeads {
                    leading: self.assignment_head_packet(&[], AssignmentHeadBreak::Preserve)?,
                    released: Some(released),
                    joining: None,
                };
                boundary.head_placement.gaps =
                    self.assignment_head_gaps(&boundary, &heads, content, head_mode);
                break 'prepared boundary;
            }
            let (before, after) = comments.split_at(before_count);
            let before_line = before
                .last()
                .is_some_and(|&comment| self.comment_ends_line(comment));
            boundary.before = before;
            let jsx_head = matches!(
                content.data,
                ExprData::JsxElement(_) | ExprData::JsxFragment(_)
            );
            let mut line_count = 0;
            if !after.is_empty() {
                // A physical head frame owns the comments inside its source opener.
                let operator_tail_end = content.parentheses.filter(|_| jsx_head).map_or_else(
                    || {
                        // A breaking RHS normally places its head within
                        // the continuation. Only an inline RHS exposes
                        // the released head on the operator's source line.
                        if exposed.is_some()
                            && self.assignment_right_fluid_content(content.data).is_some()
                        {
                            boundary.layout_start
                        } else {
                            right_start
                        }
                    },
                    |removed| removed.source.outer.start,
                );
                let mut end = boundary.operator_span.end;
                for (index, comment) in after.iter().enumerate() {
                    if comment.span.start >= operator_tail_end
                        || self.line_breaks(end, comment.span.start) != 0
                    {
                        break;
                    }
                    if self.comment_ends_line(*comment) && !self.has_suppression_in(comment.span) {
                        let prefix = &after[..=index];
                        let next = after
                            .get(index + 1)
                            .map_or(value.start, |next| next.span.start.min(value.start));
                        // A delimited list takes the introduction into its own
                        // continuation. Other values can keep it on the operator line.
                        let list_head = matches!(
                            content.data,
                            ExprData::ArrayExpression(_) | ExprData::ObjectExpression(_)
                        ) && self.child_has_line_comment_prefix(prefix);
                        if boundary.mode == ContentMode::Verbatim
                            || boundary.released_operand_is_verbatim
                            || !(list_head || self.can_join_child(prefix, next))
                            || !self.expression_head_can_start_line(prefix, rhs.expression)
                        {
                            line_count = prefix.len();
                        }
                        break;
                    }
                    end = comment.span.end;
                }
            }
            let (operator_line, leading) = after.split_at(line_count);
            boundary.operator_line = operator_line;
            boundary.leading = leading;
            let rhs_opening = source_opening.or_else(|| {
                content
                    .parentheses
                    .map(|removed| removed.source.outer.start)
            });
            if exposed.is_none()
                && let Some(opening) = rhs_opening
                && leading
                    .last()
                    .is_none_or(|comment| comment.span.end <= opening)
            {
                // A delimiter before the head owns its inner source line breaks.
                boundary.layout_start = opening;
            }
            if boundary.released_operand_is_verbatim
                && leading.last().is_some_and(|&comment| {
                    comment.span.end <= boundary.layout_start
                        && matches!(
                            self.comment_gap_after_constraint(comment, boundary.layout_start),
                            LineConstraint::NewLine(_)
                        )
                })
            {
                boundary.own_line = true;
            }
            if jsx_head
                || source_right_end
                    == content
                        .parentheses
                        .map_or(content.expression.span(self.ast).end, |removed| {
                            removed.source.outer.end
                        })
            {
                let enclosed = if self.has_jsdoc
                    && leading.iter().any(|&comment| self.is_jsdoc(comment))
                    && self.expression_is_parenthesized(content.data, *head_context)
                {
                    Some(self.expression_head_binding(leading, content.expression))
                } else {
                    self.enclosed_expression_head_binding(content, leading)
                };
                boundary.set_enclosed_head(enclosed);
            }

            if !leading.is_empty()
                && boundary.mode == ContentMode::Formatted
                && boundary.enclosed_head_binding.is_none()
                && boundary.layout_start == boundary.right_start
                && leading.last().is_some_and(|last| {
                    last.span.end <= right_start
                        && self
                            .source(Span::new(last.span.end, right_start))
                            .chars()
                            .all(super::super::source::is_source_whitespace)
                })
            {
                boundary.head_placement.destination = self.prepare_head_destination(
                    content,
                    *head_context,
                    projected
                        .as_ref()
                        .is_some_and(|head| head.source_owner.is_none()),
                    enclosing,
                    context,
                )?;
            }
            // A normalized root head may already be part of the actual leading run.
            // A transferred operator tail no longer contributes an RHS head gap.
            // Only disjoint exterior/released packets have a separate joining gap.
            let released_head = released_head.filter(|head| {
                head.first().is_some_and(|first| {
                    leading
                        .last()
                        .is_none_or(|last| last.span.end <= first.span.start)
                })
            });
            let leading_packet = self.assignment_head_packet(
                leading,
                if inline_test_head
                    || self.assignment_annotation_can_join(operator_span.end, leading, content.data)
                {
                    AssignmentHeadBreak::Optional
                } else {
                    AssignmentHeadBreak::Preserve
                },
            )?;
            let released = released_head
                .map(|head| self.assignment_head_packet(head, AssignmentHeadBreak::Optional))
                .transpose()?;
            boundary.released_head = released.map_or(&[], |head| head.comments);
            let joining = self.assignment_joining_gap(&boundary, leading_packet, released);
            boundary.own_line |= !leading.is_empty()
                && (before_line || exposed.is_some() && !inline_test_head)
                || leading_packet.own_line;
            if let Some(head) = released {
                boundary.own_line |= if boundary.mode == ContentMode::Formatted {
                    head.own_line
                } else {
                    head.comments
                        .iter()
                        .any(|comment| comment.kind == CommentKind::Line)
                };
            }
            if let Some(AssignmentJoiningGap::Source(gap)) = joining {
                boundary.own_line |= self.line_breaks(gap.start, gap.end) != 0;
            }
            if !boundary.operator_line.is_empty() {
                let suffix = boundary.operator_line;
                let next = after
                    .get(suffix.len())
                    .map_or(right_start, |first| first.span.start);
                let previous = suffix
                    .last()
                    .map_or(boundary.operator_span.end, |last| last.span.end);
                let next = rhs_opening
                    .filter(|&opening| previous <= opening)
                    .map_or(next, |opening| next.min(opening));
                boundary.after_operator = self.line_constraint_after_comments(suffix, next);
            }
            if let (Some(last), Some(first)) =
                (boundary.operator_line.last(), boundary.leading.first())
                && self
                    .source(Span::new(last.span.end, first.span.start))
                    .chars()
                    .all(super::super::source::is_source_whitespace)
            {
                // Splitting one source comment run between the operator suffix
                // and RHS head transfers their gap to the separator's owner.
                // An intervening source opener still owns its internal gap.
                boundary.after_operator =
                    self.comment_gap_after_constraint(*last, first.span.start);
            }
            if before_line || self.comment_run_has_own_line_tail(before, left_end) {
                boundary.before_operator = LineConstraint::NewLine(1);
            }
            let heads = AssignmentPreparedHeads {
                leading: leading_packet,
                released,
                joining,
            };
            boundary.head_placement.gaps =
                self.assignment_head_gaps(&boundary, &heads, content, head_mode);
            boundary
        };
        if initializer.suppressed_before_equals
            && let Some(comment) = boundary.before.last()
        {
            boundary.before_operator =
                self.source_line_constraint(comment.span.end, operator_span.start);
        }
        // A unary operand needs the final mode chosen by its actual initializer owner.
        if let ExprData::UnaryExpression(unary) = rhs.content.data
            && context.content_mode == ContentMode::Formatted
            && boundary.mode == ContentMode::Formatted
            && !self.ast.comments().is_empty()
        {
            self.prepare_assignment_unary_rhs(unary, &mut boundary, &context)?;
        }
        Ok(boundary)
    }

    #[inline(never)]
    fn prepare_assignment_unary_rhs(
        &self,
        unary: UnaryExpression,
        boundary: &mut AssignmentBoundary<'ast>,
        context: &ExpressionContext<'ast>,
    ) -> Result<(), FormatError> {
        let context = boundary.operand_context(*context);
        boundary.prepared_unary_operand = self.prepare_unary_operand(unary, context)?;
        Ok(())
    }

    fn assignment_layout(
        &self,
        rhs: &AssignmentRhs<'_>,
        position: ExpressionPosition,
        right_context: ExpressionContext<'ast>,
        boundary: &AssignmentBoundary<'ast>,
    ) -> AssignmentLayout {
        if boundary.head_gap_requires_group() {
            return AssignmentLayout::Ordinary(RhsLayout::BreakAfterOperator);
        }
        let tail = !matches!(rhs.content.data, ExprData::AssignmentExpression(_));
        if let ExpressionPosition::AssignmentRight(parent) | ExpressionPosition::Initializer(parent) =
            position
            && (!tail || matches!(parent, AssignmentParent::Nested))
        {
            return if tail {
                AssignmentLayout::ChainTail
            } else {
                AssignmentLayout::Chain
            };
        }
        if !boundary.operator_line.is_empty()
            || boundary
                .before
                .iter()
                .any(|comment| comment.kind == CommentKind::Line)
        {
            return AssignmentLayout::OperatorLine;
        }
        AssignmentLayout::Ordinary(self.ordinary_rhs_layout(rhs, right_context, boundary))
    }

    pub(in crate::formatter) fn ordinary_rhs_layout(
        &self,
        rhs: &AssignmentRhs<'_>,
        context: ExpressionContext<'ast>,
        boundary: &AssignmentBoundary<'ast>,
    ) -> RhsLayout {
        let data = rhs.content.data;
        if boundary.head_gap_requires_group()
            || boundary.rhs_starts_on_own_line()
            || boundary.operator_line_has_suffix()
        {
            return RhsLayout::BreakAfterOperator;
        }
        // A removable ignored source pair prints its child in this RHS scope.
        let data = self
            .source_parentheses_head_content(data, context.with_content_mode(boundary.mode))
            .data;
        if self.is_require_call(data)
            || matches!(
                data,
                ExprData::BooleanLiteral(_) | ExprData::NumericLiteral(_)
            )
        {
            return RhsLayout::NeverBreakAfterOperator;
        }
        if let ExprData::CallExpression(call) = data
            && let Some(types) = call.type_arguments(self.ast)
            && rhs.content.expression == Expr::CallExpression(call)
            && boundary.mode == ContentMode::Formatted
            && boundary.before.is_empty()
            && boundary.operator_line.is_empty()
            && boundary.leading.is_empty()
            && boundary.released_head.is_empty()
            && boundary.after_operator == LineConstraint::Unconstrained
            && !boundary.rhs_requires_line()
            && let Some(layout) = self.call_rhs_layout(call, types)
        {
            return match layout {
                CallTypeArgumentLayout::Noncompact => RhsLayout::Fluid,
                CallTypeArgumentLayout::Function => {
                    RhsLayout::GenericCall(self.standalone_layout().map_or(
                        GenericCallContinuation::Grouped,
                        GenericCallContinuation::Flat,
                    ))
                }
                CallTypeArgumentLayout::TypeBody => {
                    // Once the type body expands on a continuation, it acquires a
                    // source-preferred break. Keep that continuation on the next pass.
                    if self.line_breaks(boundary.operator_span.end, boundary.right_start) != 0 {
                        RhsLayout::BreakAfterOperator
                    } else {
                        RhsLayout::GenericCall(GenericCallContinuation::Grouped)
                    }
                }
            };
        }
        let prefix_start = boundary
            .leading
            .first()
            .map_or(boundary.right_start, |comment| comment.span.start);
        if let Some(body) = boundary
            .prepared_unary_operand
            .and_then(|operand| operand.formatted_layout_body())
        {
            return self.rhs_content_layout(
                RhsContent {
                    data: body.data,
                    unary_operand: Some(body.expression),
                    head_is_framed: true,
                },
                prefix_start,
            );
        }
        if let ExprData::ConditionalExpression(conditional) = data
            && self.options.experimental_ternaries
        {
            return self.ternary_rhs_layout(conditional);
        }
        self.assignment_right_fluid_content(data)
            .map_or(RhsLayout::BreakAfterOperator, |content| {
                self.rhs_content_layout(content, prefix_start)
            })
    }

    pub(super) fn rhs_content_layout(&self, content: RhsContent, prefix_start: u32) -> RhsLayout {
        if self.assignment_right_prefers_operator_break(content, prefix_start) {
            return RhsLayout::BreakAfterOperator;
        }
        RhsLayout::Fluid
    }

    /// Select a fixed-left replacement only when the prepared boundary cannot
    /// force a physical RHS continuation.
    pub(in crate::formatter) fn fixed_left_rhs_layout(
        &self,
        data: ExprData,
        boundary: &AssignmentBoundary<'ast>,
        layout: RhsLayout,
    ) -> Option<RhsLayout> {
        let inline_if_fixed = match (layout, data) {
            (
                RhsLayout::NeverBreakAfterOperator,
                ExprData::BooleanLiteral(_) | ExprData::NumericLiteral(_),
            )
            | (
                RhsLayout::Fluid,
                ExprData::TemplateLiteral(_) | ExprData::TaggedTemplateExpression(_),
            ) => true,
            (RhsLayout::Fluid, ExprData::Class(class)) => class.decorators(self.ast).is_empty(),
            _ => false,
        };
        (inline_if_fixed && boundary.permits_left_layout())
            .then_some(RhsLayout::NeverBreakAfterOperator)
    }

    /// Return the inspected operand unless the existing RHS rule requires an outer break.
    /// Callers can continue classifying it without walking the unary prefix again.
    pub(super) fn assignment_right_fluid_content(&self, mut data: ExprData) -> Option<RhsContent> {
        let mut content = RhsContent {
            data,
            unary_operand: None,
            head_is_framed: false,
        };
        match data {
            ExprData::Class(class) if !class.decorators(self.ast).is_empty() => return None,
            ExprData::SequenceExpression(_) => return None,
            ExprData::AssignmentExpression(assignment) => {
                return (!matches!(
                    self.expression_data(assignment.right(self.ast)),
                    ExprData::AssignmentExpression(_)
                ))
                .then_some(content);
            }
            ExprData::ConditionalExpression(conditional) => {
                if self.options.experimental_ternaries {
                    return (!self.has_conditional_branch(conditional)).then_some(content);
                }
                let test = self.expression_data(conditional.test(self.ast));
                let break_after = BinaryLike::from_data(test, self.ast).is_some_and(|binary| {
                    !self.inline_logical_operand(binary.operator, binary.right)
                });
                return (!break_after).then_some(content);
            }
            _ => {}
        }
        if let Some(binary) = BinaryLike::from_data(data, self.ast) {
            return self
                .inline_logical_operand(binary.operator, binary.right)
                .then_some(content);
        }
        while let ExprData::UnaryExpression(unary) = data {
            let operand = self.expression_content(unary.argument(self.ast));
            content.unary_operand = Some(operand.expression);
            data = operand.data;
        }
        content.data = data;
        Some(content)
    }

    /// Strings and compact member/call spines favor the enclosing operator break.
    /// Fluent chains retain their own operation and argument groups.
    fn assignment_right_prefers_operator_break(
        &self,
        content: RhsContent,
        prefix_start: u32,
    ) -> bool {
        if !content.head_is_framed
            && let Some(operand) = content.unary_operand
            && !self.rhs_head_is_inspectable(prefix_start, operand)
        {
            return false;
        }
        let mut data = content.data;
        let mut chain = false;
        let mut outer_span = match data {
            ExprData::MemberExpression(member) => Some(member.span(self.ast)),
            ExprData::CallExpression(call) => Some(call.span(self.ast)),
            _ => None,
        };
        loop {
            let receiver = match data {
                ExprData::UnaryExpression(unary) if !chain => {
                    let operand = self.expression_content(unary.argument(self.ast));
                    if !self.rhs_head_is_inspectable(unary.span(self.ast).start, operand.expression)
                    {
                        return false;
                    }
                    data = operand.data;
                    continue;
                }
                ExprData::AwaitExpression(awaited) if !chain => awaited.argument(self.ast),
                ExprData::YieldExpression(yielded) if !chain => {
                    let Some(argument) = yielded.argument(self.ast) else {
                        return false;
                    };
                    argument
                }
                ExprData::MemberExpression(access) => {
                    outer_span.get_or_insert(access.span(self.ast));
                    chain = true;
                    access.object(self.ast)
                }
                ExprData::CallExpression(call) => {
                    let covered_span = *outer_span.get_or_insert(call.span(self.ast));
                    if !content.head_is_framed
                        && content.unary_operand.is_none()
                        && !self.rhs_head_is_inspectable(prefix_start, Expr::CallExpression(call))
                    {
                        return false;
                    }
                    return self.rhs_call_chain_ownership(call, covered_span, None)
                        == Some(RhsCallChainOwnership::Compact);
                }
                ExprData::StringLiteral(_) if !chain => return true,
                ExprData::ChainExpression(chain) => chain.expression(self.ast),
                ExprData::TsNonNullExpression(assertion) => assertion.expression(self.ast),
                _ => {
                    if !chain
                        || !matches!(
                            data,
                            ExprData::IdentifierReference(_) | ExprData::ThisExpression(_)
                        )
                    {
                        return false;
                    }
                    return true;
                }
            };
            data = self.expression_data(receiver);
        }
    }

    fn rhs_head_is_inspectable(&self, start: u32, operand: Expr) -> bool {
        if !self.has_suppression {
            return true;
        }
        // Keep the actual head's binding opaque before width-driven printing.
        // Unary may generate a source pair around these comments on the next pass.
        let span = operand.span(self.ast);
        let comments = self.source_comments_in_range(Span::new(start, span.start));
        self.expression_head_binding(comments, operand)
            .allows_relocation(Some(span))
    }
}
