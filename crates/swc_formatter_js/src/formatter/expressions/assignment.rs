//! Assignment layouts and borrowed operator boundaries prepared before printing.

use std::ops::ControlFlow;

use super::arrows::{ArrowHeadGap, ArrowLayout};
use super::binary::BinaryLike;
use super::chains::RhsCallChainOwnership;
use super::conditional::ConditionalChain;
use super::parentheses::{
    EmittedHeadAnnotation, ExpressionContent, PreparedExpressionPlan, PreparedReleasedRhsPair,
    ResolvedExpressionHead, SourceOpeningPacket,
};
use super::targets::SourceTarget;
use super::{
    ExpressionContext, ExpressionHeadStep, ExpressionOutput, ExpressionPosition, Formatter,
    HeadPlacement, MemberLayout, SourceTailOwner,
};
use crate::formatter::bindings::BindingInitializerOwner;
use crate::formatter::comments::{
    CommentBinding, CommentCursor, CommentOpening, CommentRoles, CommentRunLayout, ExpressionTail,
    HeadGapPlacement, NodeHead, PreparedHeadGap, PreparedHeadGaps, PunctuationDestination,
    PunctuationTail,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lists::PreparedItem;
use crate::formatter::source::is_source_whitespace;
use crate::formatter::suppression::{ContentMode, DelimitedFollowing, SuppressionPosition};
use crate::formatter::types::generics::CallTypeArgumentLayout;
use crate::{
    FormatError,
    document::{Fragment, GroupRequest, Writer},
};
use swc_next_ecma_ast::{
    AssignmentExpression, Comment, CommentKind, Expr, ExprData, GetSpan, MemberExpression,
    PropertyKeyData, Span, TaggedTemplateExpression, UnaryExpression,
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
    list_item: Option<&'content PreparedItem>,
}

impl<'content> AssignmentRhs<'content> {
    pub(in crate::formatter) fn in_list_item(mut self, item: &'content PreparedItem) -> Self {
        self.list_item = Some(item);
        self
    }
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
enum AssignmentHeadOrigin {
    Source,
    Released,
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
    annotation: Option<EmittedHeadAnnotation>,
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

#[derive(Clone, Copy)]
enum CastLeadingLayout {
    Flat,
    Break,
}

/// The operator uses its own line layout unless an operand enclosure owns it.
enum AssignmentHeadEnclosure {
    None,
    Operand,
    Moved,
}

pub(in crate::formatter) struct AssignmentBoundary<'ast> {
    pub(in crate::formatter) before: &'ast [Comment],
    pub(in crate::formatter) moved: &'ast [Comment],
    pub(in crate::formatter) operator_line: &'ast [Comment],
    pub(in crate::formatter) leading: &'ast [Comment],
    pub(in crate::formatter) trailing: &'ast [Comment],
    pub(in crate::formatter) left_end: u32,
    pub(in crate::formatter) operator_span: Span,
    pub(in crate::formatter) right_start: u32,
    pub(in crate::formatter) layout_start: u32,
    pub(in crate::formatter) before_operator: LineConstraint,
    pub(in crate::formatter) after_operator: LineConstraint,
    own_line: bool,
    pub(in crate::formatter) mode: ContentMode,
    released_operand_is_verbatim: bool,
    cast_leading: Option<CastLeadingLayout>,
    enclosed_head_binding: Option<CommentBinding>,
    released_head: &'ast [Comment],
    binding_head_end: u32,
    head_placement: HeadPlacement<'ast>,
    head_enclosure: AssignmentHeadEnclosure,
    value_tail_operator_prefix: bool,
    keeps_operator_comment: bool,
    punctuation_destination: PunctuationDestination,
    prepared_unary_operand: Option<&'ast super::unary::PreparedUnaryOperand<'ast>>,
    released_source: Option<&'ast PreparedReleasedRhsPair>,
}

impl<'ast> AssignmentBoundary<'ast> {
    fn set_enclosed_head(&mut self, binding: Option<CommentBinding>, diagnostic: bool) {
        self.enclosed_head_binding =
            binding.or_else(|| diagnostic.then_some(CommentBinding::SourceBound));
        self.head_enclosure = if diagnostic || matches!(binding, Some(CommentBinding::Unbound)) {
            AssignmentHeadEnclosure::Operand
        } else {
            AssignmentHeadEnclosure::None
        };
    }

    /// The initializer's layout and operand modes were chosen from the whole packet.
    pub(in crate::formatter) fn retain_pending_comments(&mut self, cursor: &CommentCursor<'ast>) {
        if cursor.has_claimed_after(self.left_end) {
            self.before = cursor.pending_suffix(self.before);
            self.operator_line = cursor.pending_suffix(self.operator_line);
            self.moved = cursor.pending_suffix(self.moved);
            self.leading = cursor.pending_suffix(self.leading);
            self.trailing = cursor.pending_suffix(self.trailing);
            self.released_head = cursor.pending_suffix(self.released_head);
        }
    }

    pub(in crate::formatter) fn has_value_tail_operator_prefix(&self) -> bool {
        self.value_tail_operator_prefix
    }

    pub(in crate::formatter) fn with_punctuation_destination(
        mut self,
        destination: PunctuationDestination,
    ) -> Self {
        self.punctuation_destination = destination;
        self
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
                self.rhs_starts_on_own_line()
                    || !self.operator_line.is_empty()
                    || self.left_ends_in_line_comment()
            }
        }
    }

    pub(in crate::formatter) fn permits_left_layout(&self) -> bool {
        self.mode == ContentMode::Formatted
            && !self.rhs_requires_line()
            && self.trailing.is_empty()
            && !self.released_operand_is_verbatim
            && !self.left_ends_in_line_comment()
    }

    fn rhs_starts_on_own_line(&self) -> bool {
        self.own_line
            && !(self.mode == ContentMode::Formatted
                && match self.head_enclosure {
                    AssignmentHeadEnclosure::None => false,
                    AssignmentHeadEnclosure::Operand => self.moved.is_empty(),
                    AssignmentHeadEnclosure::Moved => true,
                })
    }

    pub(in crate::formatter) fn resolved_right_head(&self) -> Option<ResolvedExpressionHead<'ast>> {
        self.enclosed_head_binding
            .map(|binding| ResolvedExpressionHead {
                head: self.right_head(),
                binding,
            })
    }

    /// Transfer a complete unbound packet to the default binding. Its prepared
    /// RHS placement must not survive after the comments acquire their new owner.
    pub(in crate::formatter) fn take_binding_head(
        &mut self,
        comments: &[Comment],
        source_own_line: bool,
    ) -> bool {
        if comments.is_empty()
            || self.enclosed_head_binding.is_some()
            || self.released_operand_is_verbatim
            || !(self.own_line || source_own_line)
            || !self
                .moved
                .iter()
                .chain(self.leading)
                .chain(self.released_head)
                .eq(comments)
        {
            return false;
        }
        self.moved = &[];
        self.leading = &[];
        self.released_head = &[];
        self.own_line = false;
        self.head_placement = HeadPlacement::default();
        true
    }

    pub(in crate::formatter) fn binding_head_end(&self) -> u32 {
        self.binding_head_end
    }

    pub(in crate::formatter) fn head_gap_requires_group(&self) -> bool {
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
        if matches!(self.after_operator, LineConstraint::NewLine(_))
            && self.leading.is_empty()
            && self.released_head.is_empty()
            && context.arrow_layout == ArrowLayout::Assignment(ArrowHeadGap::Expression)
        {
            context.arrow_layout = ArrowLayout::AssignmentContinuation;
        }
        context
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

/// The original RHS endpoint stays separate from its parent's prepared tail owner.
enum AssignmentSourceEnd<'ast> {
    Expression(u32),
    /// The real parent keeps an already prepared trailing packet bound to this value.
    ValueWithBoundTail(u32),
    /// The actual contextual renderer releases this source envelope's ordinary tail.
    ReleasedEnvelope(&'ast PreparedReleasedRhsPair),
}

impl AssignmentSourceEnd<'_> {
    fn end(&self) -> u32 {
        match self {
            Self::Expression(end) | Self::ValueWithBoundTail(end) => *end,
            Self::ReleasedEnvelope(plan) => plan.source_end(),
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
        let mut content = self.expression_content(right);
        if self.has_type_casts
            && let ExprData::SequenceExpression(sequence) = content.data
            && let Some(removed) = content.parentheses
            && (self.sequence_first_member_keeps_cast_pair(sequence)
                || removed.head.has_comments
                    && self.assignment_cast_prefix_needs_source_pair(
                        target.operator_span.end,
                        Span::new(removed.source.outer.start, removed.source.inner.start),
                    )
                    && self.sequence_head_has_source_cast(sequence))
        {
            // Keep the RHS opener in front of the sequence's exterior head.
            content = ExpressionContent {
                expression: right,
                data: self.ast.expr_data(right),
                parentheses: None,
            };
        }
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
            self.comments.claim(boundary.operator_line)?;
            self.format_comment_run(
                boundary.operator_line,
                CommentRunLayout::SourceAfter(boundary.operator_span.end),
                writer,
            )?;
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
            if !boundary.trailing.is_empty() {
                let (right, mut tail) = writer.record_with_value(write_right)?;
                let rhs_layout = match layout {
                    AssignmentLayout::Ordinary(rhs_layout) => rhs_layout,
                    AssignmentLayout::OperatorLine | AssignmentLayout::ChainTail => {
                        RhsLayout::BreakAfterOperator
                    }
                    AssignmentLayout::Chain => RhsLayout::Fluid,
                };
                tail.punctuation_tail =
                    self.format_operator_comment_tail(&boundary, rhs_layout, right, writer)?;
                return Ok(tail);
            }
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
        self.comments.claim(boundary.moved)?;
        self.comments.claim(boundary.leading)?;
        self.comments.claim(boundary.trailing)?;
        if boundary.layout_start > boundary.right_start
            && content
                .as_ref()
                .is_some_and(|content| matches!(content.data, ExprData::ConditionalExpression(_)))
        {
            context.claimed_head_end = boundary.layout_start;
        }
        let content = if boundary.moved.is_empty() {
            content
        } else {
            match self
                .format_moved_assignment_head_output(right, content, boundary, &context, writer)?
            {
                ControlFlow::Break(output) => return Ok(output),
                ControlFlow::Continue(content) => content,
            }
        };
        match content {
            Some(content) => {
                if let Some(pair) = boundary.released_source {
                    let plan = PreparedExpressionPlan::Released {
                        pair,
                        following_unary: boundary.prepared_unary_operand,
                    };
                    return self.format_assignment_right_with_plan(
                        right, content, boundary, context, &plan, writer,
                    );
                }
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

    /// Complete an enclosing JSX frame or leave the RHS after its moved head.
    fn format_moved_assignment_head_output(
        &mut self,
        right: Expr,
        content: Option<ExpressionContent>,
        boundary: &AssignmentBoundary<'ast>,
        context: &ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ControlFlow<ExpressionOutput<'ast>, Option<ExpressionContent>>, FormatError> {
        let prefix = |formatter: &mut Self, writer: &mut Writer<'ast>| {
            formatter.format_comment_run(
                boundary.moved,
                if boundary.own_line {
                    CommentRunLayout::Source
                } else {
                    CommentRunLayout::FlatLeading(boundary.layout_start)
                },
                writer,
            )?;
            if boundary.own_line
                && let Some(last) = boundary.moved.last()
            {
                let next = boundary
                    .leading
                    .first()
                    .map_or(boundary.layout_start, |comment| comment.span.start);
                let breaks = formatter
                    .line_breaks(last.span.end, boundary.operator_span.start)
                    .max(formatter.line_breaks(boundary.operator_span.end, next));
                // The displaced operator line contributes a separator, not a blank line.
                match breaks {
                    0 if last.kind == CommentKind::Block => writer.space(),
                    0 | 1 => writer.hard_line(),
                    _ => {
                        writer.hard_line();
                        writer.hard_line();
                    }
                }
            }
            Ok(())
        };
        if matches!(boundary.head_enclosure, AssignmentHeadEnclosure::Moved)
            && context.content_mode == ContentMode::Formatted
        {
            return self
                .format_optional_jsx_head_frame(
                    super::parentheses::OptionalJsxHeadFrame {
                        span: Span::new(boundary.moved[0].span.start, right.span(self.ast).end),
                        expression: right,
                        content,
                        head: boundary
                            .resolved_right_head()
                            .unwrap_or(ResolvedExpressionHead {
                                head: boundary.right_head(),
                                binding: CommentBinding::Unbound,
                            }),
                    },
                    *context,
                    writer,
                    prefix,
                )
                .map(|tail| ControlFlow::Break(ExpressionOutput::closed(tail)));
        }
        prefix(self, writer)?;
        Ok(ControlFlow::Continue(content))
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

    pub(in crate::formatter) fn format_operator_comment_tail(
        &self,
        boundary: &AssignmentBoundary<'ast>,
        layout: RhsLayout,
        right: Fragment<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<&'ast PunctuationTail<'ast>>, FormatError> {
        let Some((line, prefix)) = boundary.trailing.split_last() else {
            writer.write_fragment(right);
            return Ok(None);
        };
        let (prefix, ()) = writer.record_with_value(|writer| {
            self.format_comment_run(
                prefix,
                CommentRunLayout::FlatLeading(boundary.layout_start),
                writer,
            )
        })?;
        let (suffix, ()) = writer.record_with_value(|writer| {
            writer.text(self.source(line.span).trim_end());
            Ok::<_, FormatError>(())
        })?;
        let layout = if boundary.keeps_operator_comment {
            RhsLayout::Fluid
        } else {
            layout
        };
        if matches!(layout, RhsLayout::NeverBreakAfterOperator)
            && boundary.punctuation_destination != PunctuationDestination::Local
        {
            writer.space();
            writer.write_fragment(prefix);
            writer.write_fragment(right);
            return Ok(Some(self.allocator.alloc(PunctuationTail::operator_line(
                &boundary.trailing[boundary.trailing.len() - 1..],
                boundary.punctuation_destination,
                None,
                suffix,
            ))));
        }
        let write_suffix = |opening: CommentOpening, writer: &mut Writer<'ast>| {
            writer.group(false, |writer| {
                writer.line_suffix_boundary();
                opening.line_suffix(writer, |writer| writer.write_fragment(suffix));
            });
        };
        if matches!(layout, RhsLayout::NeverBreakAfterOperator) {
            writer.space();
            writer.write_fragment(prefix);
            writer.write_fragment(right);
            write_suffix(CommentOpening::Needed, writer);
            return Ok(None);
        }
        let (fallback, ()) = writer.record_with_value(|writer| {
            writer.space();
            writer.write_fragment(prefix);
            write_suffix(CommentOpening::Provided, writer);
            writer.indent(|writer| {
                writer.hard_line();
                writer.write_fragment(right);
            });
            Ok::<_, FormatError>(())
        })?;
        if matches!(layout, RhsLayout::Fluid) {
            writer.write_fragment(fallback);
            return Ok(None);
        }
        let (Some(prefix), Some(right)) = (prefix.try_flat(), right.try_flat()) else {
            writer.write_fragment(fallback);
            return Ok(None);
        };
        let deferred = boundary.punctuation_destination == PunctuationDestination::ControlledBody;
        let (flat, ()) = writer.record_with_value(|writer| {
            writer.space();
            writer.write_flat_fragment(prefix);
            writer.write_flat_fragment(right);
            if !deferred {
                write_suffix(CommentOpening::Needed, writer);
            }
            Ok::<_, FormatError>(())
        })?;
        // The operator's line comment requires an enclosing break even when
        // its value fits beside the operator. Candidate groups isolate their
        // own break requests, so this belongs to the assignment boundary.
        writer.break_parent();
        if deferred {
            let group = writer.next_group_id();
            // Prettier's mapDoc takes the primary layout from the first state in an embed.
            writer.write_group_with_states(
                GroupRequest::Auto,
                Some(group),
                flat,
                flat,
                &[fallback],
            );
            return Ok(Some(self.allocator.alloc(PunctuationTail::operator_line(
                &boundary.trailing[boundary.trailing.len() - 1..],
                boundary.punctuation_destination,
                Some(group),
                suffix,
            ))));
        }
        writer.write_alternatives(&[flat], fallback);
        Ok(None)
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
            list_item: None,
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
                    .prepare_leading_comment_gap(comment.span, comment.kind, next, false)
                    .gap
                    .requires_line()
        })
    }

    fn assignment_released_tag_cast_requires_line(
        &self,
        template: TaggedTemplateExpression,
        context: ExpressionContext<'ast>,
    ) -> Result<bool, FormatError> {
        let (tag, context) = self.template_tag_head_operand(template, context)?;
        if context.content_mode != ContentMode::Formatted {
            return Ok(false);
        }
        let content = self.expression_content(tag);
        Ok(self
            .prepare_released_source_cast_head(tag, &content, context)
            .is_some_and(|cast| {
                let head = cast.head();
                self.released_head_requires_line(head.comments, head.content_start)
            }))
    }

    /// Source packet internals and source-owner attachment are summarized once.
    fn assignment_head_packet(
        &self,
        comments: &'ast [Comment],
        origin: AssignmentHeadOrigin,
        cast_leading: Option<CastLeadingLayout>,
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
            annotation: None,
        };
        let mut previous: Option<Comment> = None;
        for (index, &comment) in comments.iter().enumerate() {
            // The newest JSDoc owns emitted adjacency; ordinary trivia is transparent.
            if self.source(comment.span).starts_with("/**") {
                packet.annotation = self.emitted_head_annotation(std::slice::from_ref(&comment));
            }
            let alignable = self.comment_is_alignable(comment)?;
            let starts_line = (index != 0 || matches!(origin, AssignmentHeadOrigin::Source))
                && self.layout_line_starts_line(comment.span.start);
            packet.own_line |= comment.kind == CommentKind::Line
                || starts_line && !matches!(cast_leading, Some(CastLeadingLayout::Flat))
                || alignable;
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
            if !self.comment_roles(comment).is_empty() {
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
                && self.line_constraint(gap.start, gap.end) == LineConstraint::Unconstrained
            {
                AssignmentJoiningGap::Grouped(gap)
            } else {
                AssignmentJoiningGap::Source(gap)
            },
        )
    }

    fn assignment_gap_needs_group(
        &self,
        comments: &[Comment],
        next: u32,
        placement: HeadGapPlacement,
    ) -> bool {
        comments.last().is_some_and(|last| {
            last.kind == CommentKind::Block
                && matches!(placement, HeadGapPlacement::Inline)
                && last.span.end <= next
                && self.line_breaks(last.span.end, next) == 1
                && self.line_constraint(last.span.end, next) == LineConstraint::Unconstrained
        })
    }

    fn assignment_head_gaps(
        &self,
        boundary: &AssignmentBoundary<'ast>,
        heads: &AssignmentPreparedHeads<'ast>,
        content: &ExpressionContent,
        mode: ContentMode,
        context: ExpressionContext<'ast>,
    ) -> Option<&'ast PreparedHeadGaps> {
        if mode != ContentMode::Formatted
            || boundary.mode != ContentMode::Formatted
            || boundary.enclosed_head_binding.is_some()
            || self.diagnostic_head_has_frame(content, context)
        {
            return None;
        }
        let packet = heads.released.unwrap_or(heads.leading);
        if let Some(removed) = content.parentheses
            && let Some(annotation) = packet.annotation
            && !matches!(content.data, ExprData::SequenceExpression(sequence) if !self.sequence_head_has_source_cast(sequence))
            && self
                .emitted_head_enclosure_owner(
                    content.expression,
                    content,
                    annotation,
                    removed.head.binding,
                    context,
                )
                .is_some()
        {
            // This packet prints inside the selected operand enclosure. Its
            // final gap cannot request a group from the exterior operator.
            // Refuse both exports together before the operator layout is chosen.
            return None;
        }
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
                && !matches!(content.data, ExprData::ParenthesizedExpression(_))
            {
                (
                    PreparedHeadGap::new(packet.comments, placement),
                    boundary.layout_start,
                )
            } else {
                return None;
            }
        };
        let mut grouped = self.assignment_gap_needs_group(packet.comments, next, placement);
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
            let source = match initializer.tail {
                InitializerTail::Value => AssignmentSourceEnd::Expression(value.end),
                InitializerTail::ThroughComment(end) => AssignmentSourceEnd::Expression(end),
                InitializerTail::Bound => AssignmentSourceEnd::ValueWithBoundTail(value.end),
            };
            let source_right_end = source.end();
            let value_tail_bound = matches!(source, AssignmentSourceEnd::ValueWithBoundTail(_));
            if value_tail_bound {
                debug_assert!(context.content_mode == ContentMode::Verbatim);
            }
            let content = rhs.content;
            let context = self.with_head_scope(context, content);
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
            let clear_rhs_source = !has_source_packet
                && context.content_mode == ContentMode::Formatted
                && !self.diagnostic_range_is_sensitive(Span::new(left_end, source_right_end));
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
            let span = Span::new(left_end, right_start);
            let mut inline_test_head = false;
            let (exposed, released_tag_cast_line) = if !clear_rhs_source
                && projected.is_none()
                && before_mode == ContentMode::Formatted
                && after_mode == ContentMode::Formatted
                && content
                    .parentheses
                    .is_none_or(|removed| !removed.head.has_comments)
                && self
                    .comment_binding(comments, span, None)
                    .allows_relocation(None)
            {
                let source = &remaining[comments.len()..];
                if let ExprData::TaggedTemplateExpression(template) = content.data {
                    // The tag selects its actual emitted head. The assignment
                    // only owns the continuation required by that released run.
                    let head = self.relocatable_released_expression_head(
                        rhs.expression,
                        content,
                        context,
                        source,
                    )?;
                    let cast_line = head.is_none()
                        && self.has_type_casts
                        && self.assignment_released_tag_cast_requires_line(template, context)?;
                    (
                        head.filter(|head| {
                            self.released_head_requires_line(head.comments, head.content_start)
                        }),
                        cast_line,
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
                moved: &[],
                operator_line: &[],
                leading: &[],
                trailing: &[],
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
                    ContentMode::Formatted
                },
                released_operand_is_verbatim: false,
                cast_leading: None,
                enclosed_head_binding: None,
                released_head: &[],
                binding_head_end: if retains_source_head {
                    right_start
                } else {
                    content.expression.span(self.ast).start
                },
                head_placement: HeadPlacement::in_scope(context.head_placement.scope),
                head_enclosure: AssignmentHeadEnclosure::None,
                value_tail_operator_prefix: false,
                keeps_operator_comment: false,
                punctuation_destination: context.punctuation_destination,
                prepared_unary_operand: None,
                released_source: None,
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
            let sensitive = !clear_rhs_source && self.diagnostic_range_is_sensitive(span);
            // A surrounding marker can cover the entire assignment even
            // when the initializer has no source packet of its own.
            let keeps_lint_line = if clear_rhs_source {
                self.lint_line_at(left.start)
                    .is_some_and(|line| right_start < line.end)
            } else {
                self.lint_gap_is_covered(span.start, span.end)
            };
            let keeps_coverage_gap = self
                .coverage_lines
                .retains_gap(Span::new(left_end.saturating_sub(1), right_start));
            let keeps_source_line = keeps_lint_line || keeps_coverage_gap;
            if comments.is_empty() && !sensitive && !keeps_source_line {
                // Only an actual released packet needs an emitted owner or gap.
                // Retained heads have already contributed their own-line constraint.
                let Some(head) = released_head.filter(|head| !head.is_empty()) else {
                    boundary.cast_leading =
                        self.assignment_released_sequence_cast_layout(content.data, *head_context);
                    break 'prepared boundary;
                };
                let released =
                    self.assignment_head_packet(head, AssignmentHeadOrigin::Released, None)?;
                boundary.own_line |= released.own_line;
                boundary.released_head = released.comments;
                let heads = AssignmentPreparedHeads {
                    leading: self.assignment_head_packet(
                        &[],
                        AssignmentHeadOrigin::Source,
                        None,
                    )?,
                    released: Some(released),
                    joining: None,
                };
                boundary.cast_leading = boundary.cast_leading.or_else(|| {
                    self.assignment_generated_cast_layout(content, &heads, *head_context)
                });
                boundary.head_placement.gaps =
                    self.assignment_head_gaps(&boundary, &heads, content, head_mode, *head_context);
                break 'prepared boundary;
            }
            let operator_start = operator_span.start;
            let (before, after) = comments.split_at(before_count);
            let hugs_comments = matches!(
                content.data,
                ExprData::ArrayExpression(_)
                    | ExprData::ObjectExpression(_)
                    | ExprData::TemplateLiteral(_)
                    | ExprData::TaggedTemplateExpression(_)
            );
            let before_line = before
                .last()
                .is_some_and(|last| last.kind == CommentKind::Line);
            let retains_operator_gap = hugs_comments && before_line;
            let promoted = !sensitive
                && !keeps_source_line
                && !retains_operator_gap
                && matches!(
                    self.comment_binding(before, span, None),
                    CommentBinding::Unbound
                )
                && before.first().is_some_and(|first| {
                    self.line_breaks(left_end, first.span.start) != 0
                        || before.last().is_some_and(|last| {
                            last.kind == CommentKind::Block
                                && self.line_breaks(last.span.end, operator_start) != 0
                        })
                });
            if promoted {
                boundary.moved = before;
            } else {
                boundary.before = before;
            }
            let jsx_head = matches!(
                content.data,
                ExprData::JsxElement(_) | ExprData::JsxFragment(_)
            );
            let mut line_count = 0;
            if !before_line && !hugs_comments {
                // A physical head frame owns the comments inside its source opener.
                let operator_tail_end = content
                    .parentheses
                    .filter(|_| {
                        jsx_head
                            || sensitive && self.diagnostic_head_has_frame(content, *head_context)
                    })
                    .map_or_else(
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
                    if comment.kind == CommentKind::Line {
                        line_count = index + 1;
                        break;
                    }
                    end = comment.span.end;
                }
            }
            let (operator_line, leading) = after.split_at(line_count);
            let right_mode = if verbatim_rhs || promoted && before_mode == ContentMode::Verbatim {
                ContentMode::Verbatim
            } else {
                after_mode
            };
            let moved_head_binding = (promoted
                && self.expression_head_has_optional_jsx_frame(
                    true,
                    || rhs.content.data,
                    CommentBinding::Unbound,
                    head_context.with_content_mode(right_mode),
                )
                && !self.diagnostic_head_has_frame(rhs.content, *head_context))
            .then(|| {
                self.enclosed_expression_head_binding(content, after)
                    .unwrap_or_else(|| {
                        content
                            .parentheses
                            .map_or(CommentBinding::Unbound, |removed| removed.head.binding)
                    })
            });
            let rhs_comments = &remaining[comments.len()..];
            let source_clear_right = rhs_comments
                .first()
                .is_none_or(|comment| comment.span.start >= source_right_end);
            let left_tail = !sensitive
                && !keeps_coverage_gap
                && !promoted
                && !retains_operator_gap
                && before_line
                && after.is_empty()
                && self
                    .prepare_delimited_trailing_run(before, left_end, operator_start, true)
                    .is_some_and(|run| run.len() == before.len());
            // A movable left suffix and an operator-line suffix have the same
            // emitted owner. Resolve both before choosing the complete RHS layout.
            let tail = if left_tail { before } else { operator_line };
            // Record a promoted RHS packet before claiming the later operator suffix.
            // An operator prefix shares the RHS owner and must keep its source order.
            let tail_preserves_packet_order =
                !promoted || head_mode == ContentMode::Formatted && operator_line.len() == 1;
            let ordinary_tail_eligible = !tail.is_empty()
                && !keeps_source_line
                && !matches!(moved_head_binding, Some(CommentBinding::Unbound))
                && tail_preserves_packet_order
                && leading.is_empty()
                && !matches!(
                    content.data,
                    ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
                )
                && content
                    .parentheses
                    .is_none_or(|removed| matches!(removed.head.binding, CommentBinding::Unbound));
            // A tail candidate is not a release permission. The actual source-pair
            // plan below must certify the complete normalized RHS and its own tail.
            let release_candidate = ordinary_tail_eligible
                && !source_clear_right
                && matches!(source, AssignmentSourceEnd::Expression(_))
                && rhs.expression.span(self.ast).end == source_right_end
                && rhs
                    .content
                    .parentheses
                    .is_some_and(|removed| removed.tail.is_some())
                && rhs_comments.first().is_some_and(|comment| {
                    comment.span.start >= rhs.content.expression.span(self.ast).end
                });
            let release_candidate = release_candidate && {
                let count =
                    rhs_comments.partition_point(|comment| comment.span.end <= source_right_end);
                let completion = self.prepare_operator_tail_completion(Some(ExpressionTail {
                    source_end: rhs.content.expression.span(self.ast).end,
                    comments: &rhs_comments[..count],
                }));
                let value_bound_line = completion.following.as_ref().is_some_and(|following| {
                    following.comments.first().is_some_and(|comment| {
                        comment.kind == CommentKind::Line
                            && self.line_breaks(following.source_end, comment.span.start) == 0
                    })
                });
                // An inline suffix still belongs to the value. Removing its pair
                // does not make that suffix part of the operator's following run.
                !value_bound_line
                    && completion.prefix.is_none_or(|prefix| {
                        // The projected head does not own the complete value's inline
                        // packet. Its real terminal still decides that packet's fit.
                        projected.is_none()
                            && prefix.comments.iter().all(|comment| {
                                self.line_breaks(comment.span.start, comment.span.end) == 0
                            })
                    })
            };
            let ordinary_tail_candidate = ordinary_tail_eligible
                && (source_clear_right || release_candidate)
                && matches!(
                    self.comment_binding(tail, span, None),
                    CommentBinding::Unbound
                )
                && !rhs
                    .list_item
                    .is_some_and(|item| item.owns_trailing_line(self));
            let source = if ordinary_tail_candidate && release_candidate {
                self.prepare_released_rhs_pair(
                    rhs.expression,
                    rhs.content,
                    context.with_content_mode(right_mode),
                )
                .filter(|plan| plan.source_end() == source_right_end)
                .map_or(source, AssignmentSourceEnd::ReleasedEnvelope)
            } else {
                source
            };
            let source_clear_right = source_clear_right
                || matches!(&source, AssignmentSourceEnd::ReleasedEnvelope(plan)
                    if rhs_comments.first().is_none_or(|comment| comment.span.start >= plan.value_end()));
            let ordinary_tail = ordinary_tail_candidate && source_clear_right;
            if ordinary_tail && let AssignmentSourceEnd::ReleasedEnvelope(plan) = &source {
                boundary.released_source = Some(*plan);
            }
            // This value already owns a source packet at its trailing edge.
            // Keep the ordinary operator run before that value and its packet.
            boundary.value_tail_operator_prefix = ordinary_tail && value_tail_bound;
            let ordinary_tail = ordinary_tail && !value_tail_bound;
            let leading = if ordinary_tail {
                if left_tail {
                    boundary.before = &[];
                }
                boundary.trailing = tail;
                // A released head or tail still belongs to its RHS frame.
                // Declaration suffixes before the operator belong to the binding.
                boundary.keeps_operator_comment = right_mode == ContentMode::Formatted
                    && !release_candidate
                    && tail
                        .last()
                        .is_some_and(|comment| comment.span.end <= value.start)
                    && match context.position {
                        ExpressionPosition::AssignmentRight(_) => true,
                        ExpressionPosition::Initializer(_) => !left_tail,
                        _ => false,
                    }
                    && self.rhs_keeps_operator_comment(rhs.content.data);
                leading
            } else if promoted {
                // The pending RHS packet still precedes this complete source run.
                after
            } else {
                boundary.operator_line = operator_line;
                leading
            };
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
            boundary.mode = right_mode;
            boundary.own_line |= promoted
                && before.iter().any(|comment| {
                    comment.kind == CommentKind::Line
                        || self.layout_line_starts_line(comment.span.start)
                        || self.line_breaks(comment.span.start, comment.span.end) != 0
                });
            if jsx_head
                || source_right_end
                    == content
                        .parentheses
                        .map_or(content.expression.span(self.ast).end, |removed| {
                            removed.source.outer.end
                        })
            {
                let diagnostic_jsx_head = jsx_head
                    && !promoted
                    && self
                        .prepare_diagnostic_jsx_initializer_head(
                            content,
                            leading,
                            head_context.with_content_mode(right_mode),
                        )
                        .is_some();
                boundary.set_enclosed_head(
                    moved_head_binding
                        .or_else(|| self.enclosed_expression_head_binding(content, leading)),
                    diagnostic_jsx_head,
                );
            }
            if !leading.is_empty()
                && matches!(
                    self.exterior_cast_head_gap(content.data, head_context, boundary.mode),
                    Some(LineConstraint::NewLine(_))
                )
            {
                // Layout sees the complete head before its source envelope is
                // released. The real cast still owns and claims its annotation.
                boundary.cast_leading = Some(CastLeadingLayout::Break);
                boundary.own_line = true;
            }
            if !leading.is_empty() && self.parenthesis_has_type_cast(right_start) {
                let breaks = leading.iter().enumerate().any(|(index, comment)| {
                    let next = leading
                        .get(index + 1)
                        .map_or(right_start, |next| next.span.start);
                    comment.kind == CommentKind::Line
                        || self.line_breaks(comment.span.end, next) != 0
                });
                boundary.cast_leading = Some(if breaks {
                    CastLeadingLayout::Break
                } else {
                    CastLeadingLayout::Flat
                });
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
                        && !boundary.trailing.ends_with(head)
                })
            });
            let leading_packet = self.assignment_head_packet(
                leading,
                if inline_test_head {
                    AssignmentHeadOrigin::Released
                } else {
                    AssignmentHeadOrigin::Source
                },
                boundary.cast_leading,
            )?;
            let released = released_head
                .map(|head| self.assignment_head_packet(head, AssignmentHeadOrigin::Released, None))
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
            if sensitive || keeps_source_line {
                let previous = before.last().map_or(left_end, |last| last.span.end);
                boundary.before_operator = if keeps_coverage_gap {
                    self.source_line_constraint(previous, operator_start)
                } else {
                    self.lint_gap_constraint(previous, operator_start)
                        .unwrap_or_else(|| self.line_constraint(previous, operator_start))
                };
                // The separator follows the emitted operator suffix. The RHS
                // owns gaps inside an opener that still follows the suffix.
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
                boundary.after_operator = if keeps_coverage_gap {
                    self.source_line_constraint(previous, next)
                } else {
                    self.lint_gap_constraint(previous, next).unwrap_or_else(|| {
                        self.line_constraint_after_comments(
                            suffix,
                            boundary.operator_span.end,
                            next,
                        )
                    })
                };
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
            if boundary.before_operator == LineConstraint::Unconstrained {
                if let Some(&last) = before.last().filter(|_| retains_operator_gap) {
                    boundary.before_operator =
                        self.comment_gap_after_constraint(last, operator_start);
                } else if self.comment_run_has_own_line_tail(boundary.before, left_end) {
                    // Own-line comments are emitted directly, unlike deferred line suffixes.
                    boundary.before_operator = LineConstraint::NewLine(1);
                }
            }
            if !boundary.moved.is_empty()
                && boundary.operator_line.is_empty()
                && boundary.trailing.is_empty()
                && self.expression_head_has_optional_jsx_frame(
                    true,
                    || rhs.content.data,
                    boundary
                        .enclosed_head_binding
                        .unwrap_or(CommentBinding::Unbound),
                    head_context.with_content_mode(boundary.mode),
                )
            {
                // A frame for the moved packet takes over the operand's line layout.
                boundary.head_enclosure = AssignmentHeadEnclosure::Moved;
            }
            let heads = AssignmentPreparedHeads {
                leading: leading_packet,
                released,
                joining,
            };
            boundary.cast_leading = boundary
                .cast_leading
                .or_else(|| self.assignment_generated_cast_layout(content, &heads, *head_context));
            boundary.head_placement.gaps =
                self.assignment_head_gaps(&boundary, &heads, content, head_mode, *head_context);
            boundary
        };
        if initializer.suppressed_before_equals
            && let Some(comment) = boundary.before.last()
        {
            boundary.before_operator =
                self.source_line_constraint(comment.span.end, operator_span.start);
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
            let exterior_break = boundary.leading.last().is_some_and(|&comment| {
                comment.span.end <= boundary.layout_start
                    && matches!(
                        self.comment_gap_after_constraint(comment, boundary.layout_start),
                        LineConstraint::NewLine(_)
                    )
            });
            boundary.own_line |= exterior_break
                || self.layout_line_starts_line(first.span.start)
                    && self.source_line_breaks(first.span.end, operand.span(self.ast).start) != 0;
        }
        // A unary operand needs the final mode chosen by its actual initializer owner.
        if let ExprData::UnaryExpression(unary) = rhs.content.data
            && context.content_mode == ContentMode::Formatted
            && boundary.mode == ContentMode::Formatted
            && (self.has_suppression
                || self.has_target_annotations
                || self.has_file_directives
                || !self.diagnostic_lines.is_empty())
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

    fn assignment_cast_prefix_needs_source_pair(&self, operator_end: u32, span: Span) -> bool {
        self.comments
            .in_range(span)
            .split_first()
            .is_some_and(|(&prefix, following)| {
                self.comment_roles(prefix).is_empty()
                    && (self.layout_position_starts_line(prefix.span.start)
                        || prefix.kind == CommentKind::Block
                            && following.first().is_some_and(|&annotation| {
                                self.comment_is_type_cast(annotation)
                                    && self.layout_position_starts_line(annotation.span.start)
                            })
                        || self
                            .comments
                            .in_range(Span::new(operator_end, span.start))
                            .last()
                            .is_some_and(|exterior| {
                                self.line_breaks(exterior.span.end, span.start) != 0
                            }))
            })
    }

    fn assignment_generated_cast_layout(
        &self,
        content: &ExpressionContent,
        heads: &AssignmentPreparedHeads<'ast>,
        context: ExpressionContext<'ast>,
    ) -> Option<CastLeadingLayout> {
        let packet = heads.released.unwrap_or(heads.leading);
        let Some(annotation) = packet.annotation else {
            return self.assignment_released_sequence_cast_layout(content.data, context);
        };
        let ExprData::SequenceExpression(sequence) = content.data else {
            return None;
        };
        if self.sequence_head_has_source_cast(sequence) {
            return None;
        }
        let binding = self.expression_head_binding(packet.comments, content.expression);
        self.emitted_head_enclosure_owner(
            content.expression,
            content,
            annotation,
            content
                .parentheses
                .map_or(binding, |removed| binding.combine(removed.head.binding)),
            context,
        )?;
        let last = packet.comments.last()?;
        Some(
            if self.line_breaks(last.span.end, content.expression.span(self.ast).start) != 0 {
                CastLeadingLayout::Break
            } else {
                CastLeadingLayout::Flat
            },
        )
    }

    fn assignment_released_sequence_cast_layout(
        &self,
        data: ExprData,
        context: ExpressionContext<'ast>,
    ) -> Option<CastLeadingLayout> {
        let ExprData::SequenceExpression(sequence) = data else {
            return None;
        };
        let gap = self.released_sequence_cast_gap(sequence, context)?;
        Some(if self.line_breaks(gap.start, gap.end) != 0 {
            CastLeadingLayout::Break
        } else {
            CastLeadingLayout::Flat
        })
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
        if boundary.value_tail_operator_prefix
            || boundary.head_gap_requires_group()
            || boundary.rhs_starts_on_own_line()
            || boundary.operator_line_has_suffix()
            || matches!(boundary.cast_leading, Some(CastLeadingLayout::Break))
        {
            return RhsLayout::BreakAfterOperator;
        }
        if boundary.cast_leading.is_some()
            && boundary.enclosed_head_binding.is_none()
            && matches!(data, ExprData::SequenceExpression(_))
        {
            return RhsLayout::Fluid;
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
            && boundary.trailing.is_empty()
            && boundary.moved.is_empty()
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

    /// A lookup or a plain call in the value keeps the operator's comment on
    /// its own line. Short method-call values can still carry an ordinary suffix.
    fn rhs_keeps_operator_comment(&self, mut data: ExprData) -> bool {
        let ast = self.ast;
        let mut right_operands = Vec::new();
        loop {
            let child = match data {
                ExprData::MemberExpression(_) => return true,
                ExprData::CallExpression(call) => {
                    let callee = call.callee(ast);
                    if matches!(
                        self.expression_data(callee),
                        ExprData::IdentifierReference(_)
                    ) && !self.is_require_callee(callee)
                    {
                        return true;
                    }
                    None
                }
                ExprData::ChainExpression(chain) => Some(chain.expression(ast)),
                ExprData::TsNonNullExpression(non_null) => Some(non_null.expression(ast)),
                ExprData::UnaryExpression(unary) => Some(unary.argument(ast)),
                ExprData::AwaitExpression(awaited) => Some(awaited.argument(ast)),
                ExprData::YieldExpression(yielded) => yielded.argument(ast),
                _ => BinaryLike::from_data(data, ast).map(|binary| {
                    right_operands.push(binary.right);
                    binary.left
                }),
            };
            let Some(next) = child.or_else(|| right_operands.pop()) else {
                return false;
            };
            data = self.expression_data(next);
        }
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
            && !self.rhs_head_is_inspectable(prefix_start, operand, false)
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
                    if !self.rhs_head_is_inspectable(
                        unary.span(self.ast).start,
                        operand.expression,
                        false,
                    ) {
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
                        && !self.rhs_head_is_inspectable(
                            prefix_start,
                            Expr::CallExpression(call),
                            !chain && !call.optional(self.ast),
                        )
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

    fn rhs_head_is_inspectable(&self, start: u32, operand: Expr, whole_call: bool) -> bool {
        if !self.has_suppression
            && !self.has_target_annotations
            && !self.has_file_directives
            && self.diagnostic_lines.is_empty()
        {
            return true;
        }
        // Keep the actual head's binding opaque before width-driven printing.
        // Unary may generate a source pair around these comments on the next pass.
        let span = operand.span(self.ast);
        let comments = self.source_comments_in_range(Span::new(start, span.start));
        if self
            .expression_head_binding(comments, operand)
            .allows_relocation(Some(span))
        {
            return true;
        }
        // An operator break moves a direct call and its leading packet as a
        // unit. An intervening token or another bound annotation needs its own
        // owner and cannot use that layout decision.
        if !whole_call || !self.has_target_annotations {
            return false;
        }
        let mut end = start;
        for &comment in comments {
            let roles = self.comment_roles(comment);
            if comment.kind != CommentKind::Block
                || !self
                    .source(Span::new(end, comment.span.start))
                    .chars()
                    .all(is_source_whitespace)
                || !(roles.is_empty()
                    || roles == CommentRoles::OPTIMIZER
                        && (self.source(comment.span).contains("#__PURE__")
                            || self.source(comment.span).contains("@__PURE__")))
            {
                return false;
            }
            end = comment.span.end;
        }
        self.source(Span::new(end, span.start))
            .chars()
            .all(is_source_whitespace)
    }
}
