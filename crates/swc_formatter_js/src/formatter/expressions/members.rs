//! Member receivers and source-owned lookup boundaries.

use swc_next_ecma_ast::{
    Comment, CommentKind, Expr, ExprData, GetSpan, IdentifierName, MemberExpression,
    PrivateIdentifier, PropertyKeyData, Span,
};

use super::AccessKind;
use super::chains::ChainEmptyLine;
use super::parentheses::ResolvedExpressionHead;
use super::{
    ExpressionContext, ExpressionHeadStep, ExpressionPosition, Formatter, MemberLayout,
    MemberReceiverSuffix, OperandIndent, TailOwner,
};
use crate::formatter::comments::{
    CommentBoundary, CommentGap, CommentRunLayout, ExpressionTail, NodeHead,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::source::{is_source_horizontal_whitespace, split_line};
use crate::formatter::suppression::{ContentMode, DelimitedFollowing, SuppressionPosition};
use crate::{
    FormatError,
    document::{GroupId, Writer},
};

#[derive(Clone, Copy)]
enum MemberKey {
    Static(StaticMemberKey),
    Computed(Expr),
}

#[derive(Clone, Copy)]
enum StaticMemberKey {
    Public(IdentifierName),
    Private(PrivateIdentifier),
}

enum MemberPunctuation {
    Static {
        key: StaticMemberKey,
        operator: Span,
        key_gap: Option<Span>,
    },
    Computed {
        key: Expr,
        optional: Option<Span>,
        brackets: Span,
        opening: LineConstraint,
    },
}

impl MemberPunctuation {
    fn operator(&self) -> Span {
        match *self {
            Self::Static { operator, .. } => operator,
            Self::Computed {
                optional: Some(operator),
                ..
            } => operator,
            Self::Computed {
                optional: None,
                brackets,
                ..
            } => Span::new(brackets.start, brackets.start + 1),
        }
    }
}

enum MemberContent {
    Verbatim,
    Formatted {
        receiver: ContentMode,
        key: ContentMode,
    },
}

pub(super) enum PreparedMember<'ast> {
    Verbatim(VerbatimMember<'ast>),
    Formatted(SourceMember),
}

pub(super) struct VerbatimMember<'ast> {
    pub(super) node: MemberExpression,
    pub(super) frame: MemberCalleeFrame<'ast>,
}

#[derive(Clone, Copy)]
pub(super) enum MemberCalleeFrame<'ast> {
    Inline,
    Lookup(GroupId),
    SourceContinuation(&'ast str),
}

impl<'ast> MemberCalleeFrame<'ast> {
    pub(super) fn write<T>(
        self,
        writer: &mut Writer<'ast>,
        arguments: impl FnOnce(&mut Writer<'ast>) -> T,
    ) -> T {
        match self {
            Self::Inline => arguments(writer),
            Self::Lookup(group) => writer.indent_if_break(group, arguments),
            Self::SourceContinuation(prefix) => {
                writer.dedent_to_root(|writer| writer.align_text(prefix, arguments))
            }
        }
    }

    pub(super) fn write_chain_tail<T>(
        self,
        writer: &mut Writer<'ast>,
        tail: impl FnOnce(&mut Writer<'ast>) -> T,
    ) -> T {
        match self {
            Self::SourceContinuation(prefix) => {
                writer.dedent_to_root(|writer| writer.align_text(prefix, tail))
            }
            Self::Inline | Self::Lookup(_) => writer.indent(tail),
        }
    }
}

/// The actual member's key and receiver facts, before punctuation or modes.
pub(super) struct MemberHead {
    node: MemberExpression,
    pub(super) object: Expr,
    property_span: Span,
    gap: Span,
    key: MemberKey,
    access: AccessKind,
}

impl MemberHead {
    pub(super) fn is_computed(&self) -> bool {
        matches!(self.key, MemberKey::Computed(_))
    }

    pub(super) fn key(&self) -> Option<Expr> {
        match self.key {
            MemberKey::Computed(key) => Some(key),
            MemberKey::Static(_) => None,
        }
    }

    pub(super) fn name(&self) -> Option<IdentifierName> {
        match self.key {
            MemberKey::Static(StaticMemberKey::Public(name)) => Some(name),
            MemberKey::Static(StaticMemberKey::Private(_)) | MemberKey::Computed(_) => None,
        }
    }

    /// Used after the source-clear query has established formatted content.
    pub(super) fn receiver_context<'ast>(
        &self,
        context: ExpressionContext<'ast>,
    ) -> ExpressionContext<'ast> {
        member_receiver_context(
            context,
            self.access,
            ContentMode::Formatted,
            self.is_computed(),
            self.object,
        )
    }
}

fn member_receiver_context<'ast>(
    context: ExpressionContext<'ast>,
    access: AccessKind,
    mode: ContentMode,
    computed: bool,
    object: Expr,
) -> ExpressionContext<'ast> {
    let position = if matches!(
        context.position,
        ExpressionPosition::AssignmentTarget | ExpressionPosition::MemberAssignmentObject
    ) {
        ExpressionPosition::MemberAssignmentObject
    } else {
        ExpressionPosition::MemberObject(access)
    };
    let mut receiver = ExpressionContext::at(position)
        .with_parent_head(context)
        .with_tail_owner(TailOwner::ParentOperation)
        .with_content_mode(mode);
    receiver.member_layout = context.member_layout;
    receiver.member_chain_layout = context.member_chain_layout;
    receiver.conditional_envelope = context.conditional_envelope.chain_head();
    receiver.member_suffix = if computed {
        MemberReceiverSuffix::Computed
    } else {
        MemberReceiverSuffix::Static
    };
    if computed
        && access == AccessKind::Ordinary
        && matches!(
            context.expression_head,
            super::ExpressionHead::Statement | super::ExpressionHead::ForInitializer
        )
    {
        receiver.computed_receiver = Some(object);
    }
    receiver
}

pub(super) struct SourceMember {
    pub(super) object: Expr,
    property_span: Span,
    punctuation: MemberPunctuation,
    pub(super) access: AccessKind,
    pub(super) receiver_mode: ContentMode,
    key_mode: ContentMode,
}

#[derive(Clone, Copy)]
pub(super) struct CoveredLookupContinuation {
    receiver: Span,
    lookup: Span,
}

pub(super) struct MemberBoundary<'ast> {
    before: CommentBoundary<'ast>,
    after: &'ast [Comment],
    pub(super) owns_lookup_comments: bool,
    next_start: u32,
    pub(super) has_boundary_comments: bool,
}

impl MemberBoundary<'_> {
    pub(super) fn has_before_comments(&self) -> bool {
        !self.before.is_empty()
    }

    pub(super) fn gap(&self) -> CommentGap {
        self.before.gap()
    }

    pub(super) fn lookup_gap(&self) -> Span {
        Span::new(self.before.end(), self.next_start)
    }
}

#[derive(Clone, Copy)]
pub(super) enum MemberLookupOwner {
    InlineContext,
    Receiver,
    Rhs,
    Expression,
}
impl MemberLookupOwner {
    pub(super) fn from_context(context: ExpressionContext<'_>) -> Self {
        if matches!(context.position, ExpressionPosition::MemberAssignmentObject)
            || matches!(
                context.member_layout,
                MemberLayout::Tight | MemberLayout::RhsNonIdentifierTarget
            )
        {
            Self::InlineContext
        } else if matches!(context.position, ExpressionPosition::MemberObject(_)) {
            Self::Receiver
        } else if context.member_layout == MemberLayout::Rhs {
            Self::Rhs
        } else {
            Self::Expression
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum MemberLookupLayout {
    Inline,
    Grouped,
}

impl MemberLookupLayout {
    fn write_with_group_reference<'ast>(
        self,
        gap: Option<CommentGap>,
        writer: &mut Writer<'ast>,
        access: impl FnOnce(&mut Writer<'ast>) -> Result<(), FormatError>,
    ) -> Result<Option<GroupId>, FormatError> {
        let write = |writer: &mut Writer<'ast>| {
            if let Some(gap) = gap {
                gap.constraint()
                    .write(writer, FlatSeparator::Empty, |writer| {
                        if matches!(self, Self::Grouped) {
                            writer.soft_line();
                        }
                    });
            }
            access(writer)
        };
        match self {
            Self::Inline => {
                write(writer)?;
                Ok(None)
            }
            Self::Grouped => {
                let mut result = Ok(());
                let group = writer.named_group(false, |writer| {
                    result = writer.indent(write);
                });
                result?;
                Ok(Some(group))
            }
        }
    }

    pub(super) fn write<'ast>(
        self,
        gap: CommentGap,
        writer: &mut Writer<'ast>,
        access: impl FnOnce(&mut Writer<'ast>) -> Result<(), FormatError>,
    ) -> Result<(), FormatError> {
        // The receiver's trailing comment ends before the lookup's indent scope.
        // Comments owned by the lookup enter through `write_contents` instead.
        if matches!(gap, CommentGap::LineComment) {
            writer.hard_line();
            return self.write_contents(writer, access);
        }
        self.write_contents(writer, |writer| {
            gap.constraint()
                .write(writer, FlatSeparator::Empty, |writer| {
                    if matches!(self, Self::Grouped) {
                        writer.soft_line();
                    }
                });
            access(writer)
        })
    }

    pub(super) fn write_contents<'ast>(
        self,
        writer: &mut Writer<'ast>,
        write: impl FnOnce(&mut Writer<'ast>) -> Result<(), FormatError>,
    ) -> Result<(), FormatError> {
        match self {
            Self::Inline => write(writer),
            Self::Grouped => writer.group(false, |writer| writer.indent(write)),
        }
    }
}

impl PreparedMember<'_> {
    pub(super) fn key_mode(&self) -> ContentMode {
        match self {
            Self::Verbatim(_) => ContentMode::Verbatim,
            Self::Formatted(member) => member.key_mode,
        }
    }
}

impl SourceMember {
    pub(super) fn operator_span(&self) -> Span {
        self.punctuation.operator()
    }

    pub(super) fn is_computed(&self) -> bool {
        matches!(self.punctuation, MemberPunctuation::Computed { .. })
    }

    pub(super) fn key(&self) -> Option<Expr> {
        match self.punctuation {
            MemberPunctuation::Computed { key, .. } => Some(key),
            MemberPunctuation::Static { .. } => None,
        }
    }

    pub(super) fn name(&self) -> Option<IdentifierName> {
        match self.punctuation {
            MemberPunctuation::Static {
                key: StaticMemberKey::Public(key),
                ..
            } => Some(key),
            MemberPunctuation::Static {
                key: StaticMemberKey::Private(_),
                ..
            } => None,
            MemberPunctuation::Computed { .. } => None,
        }
    }

    pub(super) fn receiver_context<'ast>(
        &self,
        context: ExpressionContext<'ast>,
    ) -> ExpressionContext<'ast> {
        member_receiver_context(
            context,
            self.access,
            self.receiver_mode,
            self.is_computed(),
            self.object,
        )
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn source_member_receiver(
        &self,
        member: MemberExpression,
        context: ExpressionContext<'ast>,
    ) -> Result<ExpressionHeadStep<'ast>, FormatError> {
        if context.is_verbatim() {
            return Ok(ExpressionHeadStep::Verbatim(Expr::MemberExpression(member)));
        }
        // Only suppression can change the receiver or preserve the whole member.
        if self.has_suppression {
            return Ok(match self.source_member(member)? {
                PreparedMember::Verbatim(member) => {
                    ExpressionHeadStep::Verbatim(Expr::MemberExpression(member.node))
                }
                PreparedMember::Formatted(source) => {
                    ExpressionHeadStep::Operand(source.object, source.receiver_context(context))
                }
            });
        }
        let receiver = member.object(self.ast);
        let context = member_receiver_context(
            context,
            if member.optional(self.ast) {
                AccessKind::Optional
            } else {
                AccessKind::Ordinary
            },
            ContentMode::Formatted,
            member.computed(self.ast),
            receiver,
        );
        Ok(ExpressionHeadStep::Operand(receiver, context))
    }

    pub(super) fn format_member(
        &mut self,
        member: MemberExpression,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let PreparedMember::Formatted(member) = self.source_member(member)? else {
            return self.format_expression(
                Expr::MemberExpression(member),
                context.with_content_mode(ContentMode::Verbatim),
                writer,
            );
        };
        let tail =
            self.format_expression(member.object, member.receiver_context(context), writer)?;
        let boundary = self.prepare_member_boundary(&member, tail);
        let layout =
            self.member_lookup_layout(&member, &boundary, MemberLookupOwner::from_context(context));
        if boundary.owns_lookup_comments {
            layout.write_contents(writer, |writer| {
                self.format_member_trailing(&boundary, writer)?;
                boundary
                    .gap()
                    .constraint()
                    .write_breakable(writer, FlatSeparator::Empty);
                self.format_member_access(&member, boundary, writer)
            })?;
        } else {
            self.format_member_trailing(&boundary, writer)?;
            layout.write(boundary.gap(), writer, |writer| {
                self.format_member_access(&member, boundary, writer)
            })?;
        }
        Ok(None)
    }

    pub(super) fn format_member_callee(
        &mut self,
        member: PreparedMember<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(Option<ExpressionTail<'ast>>, MemberCalleeFrame<'ast>), FormatError> {
        let member = match member {
            PreparedMember::Formatted(member) => member,
            PreparedMember::Verbatim(member) => {
                let tail = self.format_expression(
                    Expr::MemberExpression(member.node),
                    context.with_content_mode(ContentMode::Verbatim),
                    writer,
                )?;
                return Ok((tail, member.frame));
            }
        };
        let tail =
            self.format_expression(member.object, member.receiver_context(context), writer)?;
        let boundary = self.prepare_member_boundary(&member, tail);
        let layout =
            self.member_lookup_layout(&member, &boundary, MemberLookupOwner::from_context(context));
        let gap = if boundary.owns_lookup_comments {
            None
        } else {
            self.format_member_trailing(&boundary, writer)?;
            Some(boundary.gap())
        };
        let group = layout.write_with_group_reference(gap, writer, |writer| {
            if boundary.owns_lookup_comments {
                self.format_member_trailing(&boundary, writer)?;
                boundary
                    .gap()
                    .constraint()
                    .write_breakable(writer, FlatSeparator::Empty);
            }
            self.format_member_access(&member, boundary, writer)
        })?;
        Ok((
            None,
            group.map_or(MemberCalleeFrame::Inline, MemberCalleeFrame::Lookup),
        ))
    }

    pub(super) fn member_lookup_layout(
        &self,
        member: &SourceMember,
        boundary: &MemberBoundary<'ast>,
        owner: MemberLookupOwner,
    ) -> MemberLookupLayout {
        if boundary.owns_lookup_comments {
            return MemberLookupLayout::Grouped;
        }
        if matches!(owner, MemberLookupOwner::InlineContext) || member.is_computed() {
            return MemberLookupLayout::Inline;
        }
        if matches!(owner, MemberLookupOwner::Receiver)
            || matches!(boundary.gap(), CommentGap::LineComment)
        {
            return MemberLookupLayout::Grouped;
        }
        let receiver = self.expression_data(member.object);
        if matches!(receiver, ExprData::IdentifierReference(_)) && member.name().is_some() {
            return MemberLookupLayout::Inline;
        }
        // The enclosing RHS fits the complete call and its terminal lookup.
        // Keep the call's arguments as the available internal break points.
        if matches!(owner, MemberLookupOwner::Rhs)
            && member.receiver_mode == ContentMode::Formatted
            && matches!(self.chain_element_data(receiver), ExprData::CallExpression(call)
                if !call.arguments(self.ast).is_empty())
        {
            return MemberLookupLayout::Inline;
        }
        MemberLookupLayout::Grouped
    }

    pub(super) fn prepare_member_head(
        &self,
        member: MemberExpression,
    ) -> Result<MemberHead, FormatError> {
        let access = if member.optional(self.ast) {
            AccessKind::Optional
        } else {
            AccessKind::Ordinary
        };
        let property = member.property(self.ast);
        let key = match (
            member.computed(self.ast),
            self.ast.property_key_data(property),
        ) {
            (false, PropertyKeyData::IdentifierName(identifier)) => {
                MemberKey::Static(StaticMemberKey::Public(identifier))
            }
            (false, PropertyKeyData::Expr(expression)) => match self.ast.expr_data(expression) {
                ExprData::PrivateIdentifier(identifier) => {
                    MemberKey::Static(StaticMemberKey::Private(identifier))
                }
                _ => return Err(self.unsupported("member property", property)),
            },
            (true, PropertyKeyData::Expr(expression)) => MemberKey::Computed(expression),
            _ => return Err(self.unsupported("member property", property)),
        };
        let object = member.object(self.ast);
        let object_span = object.span(self.ast);
        let property_span = property.span(self.ast);
        let gap = Span::new(object_span.end, property_span.start);
        Ok(MemberHead {
            node: member,
            object,
            property_span,
            gap,
            key,
            access,
        })
    }

    /// Callers have proved the enclosing immutable comment and diagnostic span.
    /// Actual source lines or suppression retain the complete punctuation owner.
    pub(super) fn source_clear_member_has_chain_barrier(
        &self,
        head: &MemberHead,
    ) -> Result<bool, FormatError> {
        if !self.has_suppression && self.line_breaks(head.gap.start, head.gap.end) == 0 {
            return Ok(false);
        }
        let PreparedMember::Formatted(source) = self.prepare_source_member(head)? else {
            return Ok(true);
        };
        Ok(source.receiver_mode != ContentMode::Formatted
            || self.next_line_is_empty(head.gap.start, source.operator_span().start)
                && self.chain_empty_line_after_receiver(&source) == ChainEmptyLine::Required)
    }

    pub(super) fn source_member(
        &self,
        member: MemberExpression,
    ) -> Result<PreparedMember<'ast>, FormatError> {
        let head = self.prepare_member_head(member)?;
        self.prepare_source_member(&head)
    }

    /// The covered lookup can keep its raw tokens at the current indent when
    /// the receiver and brackets are separated by one comment-free source break.
    pub(super) fn covered_lookup_continuation(
        &self,
        expression: Expr,
        line: Span,
    ) -> Option<CoveredLookupContinuation> {
        let ExprData::MemberExpression(member) = self.ast.expr_data(expression) else {
            return None;
        };
        let span = member.span(self.ast);
        let receiver_end = member.object(self.ast).span(self.ast).end;
        if !member.computed(self.ast)
            || member.optional(self.ast)
            || line.start <= receiver_end
            || line.end < span.end
        {
            return None;
        }
        let PreparedMember::Formatted(source) = self.source_member(member).ok()? else {
            return None;
        };
        let lookup_start = source.operator_span().start;
        if lookup_start < line.start {
            return None;
        }
        let (before, after) = split_line(self.source(Span::new(receiver_end, lookup_start)));
        if !before
            .chars()
            .chain(after?.chars())
            .all(is_source_horizontal_whitespace)
        {
            return None;
        }
        Some(CoveredLookupContinuation {
            receiver: Span::new(span.start, receiver_end),
            lookup: Span::new(lookup_start, span.end),
        })
    }

    pub(super) fn format_covered_lookup_continuation(
        &mut self,
        continuation: CoveredLookupContinuation,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_remaining_verbatim(continuation.receiver, writer)?;
        writer.hard_line();
        self.format_remaining_verbatim(continuation.lookup, writer)
    }

    fn member_gap_comments(&self, gap: Span) -> &'ast [Comment] {
        // Even an empty line comment needs two slashes and a newline
        // in addition to the lookup token.
        if gap.end - gap.start <= 3 {
            &[]
        } else {
            self.source_comments_in_range(gap)
        }
    }

    fn prepare_source_member(
        &self,
        head: &MemberHead,
    ) -> Result<PreparedMember<'ast>, FormatError> {
        let member = head.node;
        let object = head.object;
        let property_span = head.property_span;
        let gap = head.gap;
        let key = head.key;
        let access = head.access;
        let comments = self.member_gap_comments(gap);
        let mut punctuation = match key {
            MemberKey::Computed(expression) => {
                let optional = if access == AccessKind::Optional {
                    let start = self
                        .find_token(gap, comments, "?.")
                        .ok_or_else(|| self.unsupported("member optional boundary", member))?;
                    Some(Span::new(start, start + 2))
                } else {
                    None
                };
                let opening_gap = Span::new(optional.map_or(gap.start, |span| span.end), gap.end);
                let opening = self
                    .find_token(opening_gap, comments, "[")
                    .ok_or_else(|| self.unsupported("member opening boundary", member))?;
                MemberPunctuation::Computed {
                    key: expression,
                    optional,
                    brackets: Span::new(opening, member.span(self.ast).end),
                    opening: LineConstraint::Unconstrained,
                }
            }
            MemberKey::Static(identifier) => {
                let token = if access == AccessKind::Optional {
                    "?."
                } else {
                    "."
                };
                let start = self
                    .find_token(gap, comments, token)
                    .ok_or_else(|| self.unsupported("member operator boundary", member))?;
                MemberPunctuation::Static {
                    key: identifier,
                    operator: Span::new(start, start + token.len() as u32),
                    key_gap: (self.has_suppression
                        && self.content_mode(
                            &comments[comments.partition_point(|comment| {
                                comment.span.end <= start + token.len() as u32
                            })..],
                        ) == ContentMode::Verbatim)
                        .then_some(Span::new(start + token.len() as u32, property_span.start)),
                }
            }
        };
        let key_boundary = match punctuation {
            MemberPunctuation::Computed { brackets, .. } => brackets.start,
            MemberPunctuation::Static { operator, .. } => operator.start,
        };
        let content_comments = if self.has_suppression {
            self.member_receiver_comments(object, property_span.start, comments)
        } else {
            comments
        };
        let content = self.member_content(key, key_boundary, property_span.start, content_comments);
        let MemberContent::Formatted { receiver, mut key } = content else {
            return Ok(PreparedMember::Verbatim(VerbatimMember {
                node: member,
                frame: if self.line_breaks(object.span(self.ast).end, punctuation.operator().start)
                    != 0
                {
                    MemberCalleeFrame::SourceContinuation(
                        self.verbatim_member_prefix(punctuation.operator().start),
                    )
                } else {
                    MemberCalleeFrame::Inline
                },
            }));
        };
        if self.has_suppression
            && let MemberPunctuation::Computed {
                brackets, opening, ..
            } = &mut punctuation
        {
            let after_opening = &comments
                [comments.partition_point(|comment| comment.span.end <= brackets.start + 1)..];
            if self.content_mode(after_opening) == ContentMode::Verbatim {
                let first = after_opening
                    .first()
                    .map_or(property_span.start, |comment| comment.span.start);
                *opening = self.source_line_constraint(brackets.start + 1, first);
            }
            if key != ContentMode::Verbatim {
                key = self
                    .trailing_content_mode(Span::new(property_span.end, brackets.end - 1), true);
            }
        }
        Ok(PreparedMember::Formatted(SourceMember {
            object,
            property_span,
            punctuation,
            access,
            receiver_mode: receiver,
            key_mode: key,
        }))
    }

    fn verbatim_member_prefix(&self, operator: u32) -> &'ast str {
        let line = self.ast.source()[..operator as usize]
            .rsplit(['\n', '\r'])
            .next()
            .unwrap_or_default();
        &line[..line.len()
            - line
                .trim_start_matches(is_source_horizontal_whitespace)
                .len()]
    }

    /// The same source packet decides lookup ownership and later relocation.
    pub(in crate::formatter) fn member_lookup_comments(
        &self,
        comments: &'ast [Comment],
        gap: Span,
        operator: u32,
        computed: bool,
    ) -> &'ast [Comment] {
        let split = comments.partition_point(|comment| comment.span.end <= operator);
        let move_lines = !computed
            && comments[split..]
                .iter()
                .any(|comment| comment.kind == CommentKind::Line)
            && self
                .comment_binding(comments, gap, None)
                .allows_relocation(None);
        &comments[..if move_lines { comments.len() } else { split }]
    }

    /// Measure the emitted packet after receiver parentheses and punctuation are removed.
    pub(in crate::formatter) fn member_lookup_starts_line(
        &self,
        mut previous_end: u32,
        comments: &[Comment],
    ) -> bool {
        comments.iter().any(|comment| {
            let starts_line = self.line_breaks(previous_end, comment.span.start) != 0;
            previous_end = comment.span.end;
            starts_line
        })
    }

    pub(super) fn prepare_member_boundary(
        &self,
        member: &SourceMember,
        tail: Option<ExpressionTail<'ast>>,
    ) -> MemberBoundary<'ast> {
        let operator = member.operator_span();
        let computed = member.is_computed();
        let object_end = member.object.span(self.ast).end;
        let source_end = tail.as_ref().map_or(object_end, |tail| tail.source_end);
        let gap = Span::new(source_end, member.property_span.start);
        let comments = self.member_gap_comments(gap);
        let before = self.member_lookup_comments(comments, gap, operator.start, computed);
        let owns_lookup_comments = !computed && self.member_lookup_starts_line(source_end, before);
        let after = &comments[before.len()..];
        let has_boundary_comments = match &member.punctuation {
            MemberPunctuation::Computed { brackets, .. } => comments
                .first()
                .is_some_and(|comment| comment.span.end <= brackets.start),
            MemberPunctuation::Static { .. } => !comments.is_empty(),
        };
        let move_lines = before
            .iter()
            .any(|comment| comment.span.start >= operator.end);
        let next_start = if move_lines {
            member.property_span.start
        } else {
            operator.start
        };
        let before = CommentBoundary::new(before, source_end, |end| {
            self.token_gap_constraint(end, next_start)
        });
        MemberBoundary {
            before,
            after,
            owns_lookup_comments,
            next_start,
            has_boundary_comments,
        }
    }

    pub(super) fn format_member_trailing(
        &mut self,
        boundary: &MemberBoundary<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let before = boundary.before.pending(&self.comments);
        self.format_comment_boundary(&before, writer)
    }

    pub(super) fn format_member_access(
        &mut self,
        member: &SourceMember,
        boundary: MemberBoundary<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match &member.punctuation {
            MemberPunctuation::Computed {
                key: expression,
                optional,
                brackets,
                opening,
            } => {
                let mut leading = boundary.after;
                if let Some(optional) = optional {
                    writer.text("?.");
                    let split =
                        leading.partition_point(|comment| comment.span.end <= brackets.start);
                    let (before_bracket, after_bracket) = leading.split_at(split);
                    leading = after_bracket;
                    let boundary = CommentBoundary::new(before_bracket, optional.end, |end| {
                        self.token_gap_constraint(end, brackets.start)
                    });
                    let separator = if boundary.is_empty() {
                        FlatSeparator::Empty
                    } else {
                        FlatSeparator::Space
                    };
                    self.format_comment_boundary(&boundary.pending(&self.comments), writer)?;
                    boundary
                        .gap()
                        .constraint()
                        .write(writer, separator, |writer| {
                            if !boundary.is_empty() {
                                writer.space();
                            }
                        });
                }
                self.format_member_key(
                    *expression,
                    *brackets,
                    member.key_mode,
                    *opening,
                    leading,
                    writer,
                )
            }
            MemberPunctuation::Static {
                key: identifier,
                operator,
                key_gap,
            } => {
                writer.text(if member.access == AccessKind::Optional {
                    "?."
                } else {
                    "."
                });
                if let Some(gap) = key_gap {
                    let source =
                        self.format_delimited_source_gap(*gap, DelimitedFollowing::Node, writer)?;
                    source.following.write(writer, FlatSeparator::Empty, |_| {});
                } else {
                    let after = self.comments.claim_pending(boundary.after)?;
                    let next = after
                        .first()
                        .map_or(member.property_span.start, |comment| comment.span.start);
                    if operator.end < next {
                        self.token_gap_constraint(operator.end, next).write(
                            writer,
                            FlatSeparator::Empty,
                            |_| {},
                        );
                    }
                    // The dot and key share one tight run; source-only breaks must
                    // not change a block comment's layout on the next pass.
                    self.format_comment_run(
                        after,
                        CommentRunLayout::FlatLeading(member.property_span.start),
                        writer,
                    )?;
                }
                if member.key_mode == ContentMode::Verbatim {
                    self.format_verbatim(member.property_span, writer)?;
                } else {
                    match identifier {
                        StaticMemberKey::Public(identifier) => {
                            writer.text(self.ast.get_utf8(identifier.name(self.ast)))
                        }
                        StaticMemberKey::Private(identifier) => {
                            writer.text("#");
                            writer.text(self.ast.get_utf8(identifier.name(self.ast)));
                        }
                    }
                }
                Ok(())
            }
        }
    }

    /// Parentheses do not make a new member comment owner. Include only trivia
    /// after the actual receiver operand, keeping its internal owners separate.
    fn member_receiver_comments(
        &self,
        object: Expr,
        end: u32,
        outside: &'ast [Comment],
    ) -> &'ast [Comment] {
        let ExprData::ParenthesizedExpression(parenthesized) = self.ast.expr_data(object) else {
            return outside;
        };
        let mut operand = parenthesized.expression(self.ast);
        while let ExprData::ParenthesizedExpression(parenthesized) = self.ast.expr_data(operand) {
            operand = parenthesized.expression(self.ast);
        }
        self.member_gap_comments(Span::new(operand.span(self.ast).end, end))
    }

    fn member_content(
        &self,
        key: MemberKey,
        key_boundary: u32,
        key_start: u32,
        comments: &[Comment],
    ) -> MemberContent {
        let mut receiver = ContentMode::Formatted;
        let mut key_mode = ContentMode::Formatted;
        if !self.has_suppression {
            return MemberContent::Formatted {
                receiver,
                key: key_mode,
            };
        }
        if let MemberKey::Static(StaticMemberKey::Private(private)) = key {
            let mut receiver = ContentMode::Formatted;
            let mut key = ContentMode::Formatted;
            let split = comments.partition_point(|comment| comment.span.end <= key_boundary);
            for position in self.suppression_positions(&comments[..split], key_boundary) {
                match position {
                    crate::formatter::suppression::SuppressionPosition::OwnLine => {
                        key = ContentMode::Verbatim
                    }
                    _ => receiver = ContentMode::Verbatim,
                }
            }
            for position in
                self.suppression_positions(&comments[split..], private.span(self.ast).start)
            {
                match position {
                    crate::formatter::suppression::SuppressionPosition::EndOfLine => {
                        receiver = ContentMode::Verbatim
                    }
                    _ => key = ContentMode::Verbatim,
                }
            }
            return MemberContent::Formatted { receiver, key };
        }
        for (run, position) in self.suppressed_comment_runs(comments, key_start) {
            match position {
                SuppressionPosition::OwnLine => {
                    let identifier = match key {
                        MemberKey::Static(_) => true,
                        MemberKey::Computed(expression) => {
                            self.member_key_is_identifier(expression)
                        }
                    };
                    if identifier {
                        return MemberContent::Verbatim;
                    }
                    key_mode = ContentMode::Verbatim;
                }
                SuppressionPosition::EndOfLine => receiver = ContentMode::Verbatim,
                SuppressionPosition::Inline => {
                    if run
                        .last()
                        .is_some_and(|comment| comment.span.end <= key_boundary)
                    {
                        receiver = ContentMode::Verbatim;
                    } else {
                        key_mode = ContentMode::Verbatim;
                    }
                }
            }
        }
        MemberContent::Formatted {
            receiver,
            key: key_mode,
        }
    }

    fn member_key_is_identifier(&self, mut expression: Expr) -> bool {
        loop {
            let content = self.expression_content(expression);
            let ExprData::ParenthesizedExpression(parenthesized) = content.data else {
                return matches!(content.data, ExprData::IdentifierReference(_));
            };
            if self.parenthesis_has_type_cast(parenthesized.span(self.ast).start) {
                return false;
            }
            let Some(child) = self.ignored_parentheses_child(parenthesized, ContentMode::Formatted)
            else {
                return false;
            };
            expression = child;
        }
    }

    fn format_member_key(
        &mut self,
        expression: Expr,
        span: Span,
        mode: ContentMode,
        opening: LineConstraint,
        leading: &'ast [Comment],
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let expression_span = expression.span(self.ast);
        let compact = matches!(self.ast.expr_data(expression), ExprData::NumericLiteral(_));
        writer.group(false, |writer| {
            writer.text("[");
            let (end, line_comment) = writer.indent(|writer| {
                let first = leading
                    .first()
                    .map_or(expression_span.start, |comment| comment.span.start);
                let opening = if opening == LineConstraint::Unconstrained {
                    self.token_gap_constraint(span.start + 1, first)
                } else {
                    opening
                };
                opening.write(writer, FlatSeparator::Empty, |writer| {
                    if !compact {
                        writer.soft_line();
                    }
                });
                let content = self.expression_content(expression);
                let binding = self.expression_head_binding(leading, expression);
                let binding = content
                    .parentheses
                    .map_or(binding, |removed| binding.combine(removed.head.binding));
                let operand_indent = if mode == ContentMode::Formatted
                    && matches!(content.data, ExprData::ConditionalExpression(_))
                {
                    OperandIndent::Parent
                } else {
                    OperandIndent::Expression
                };
                let leading = self.comments.claim_pending(leading)?;
                let tail = self.format_prepared_expression_with_resolved_head(
                    expression,
                    content,
                    ResolvedExpressionHead {
                        head: NodeHead {
                            comments: leading,
                            content_start: expression_span.start,
                            layout: CommentRunLayout::GroupedLeading(expression_span.start),
                            gap_end: None,
                        },
                        binding,
                    },
                    ExpressionContext::at(ExpressionPosition::Nested)
                        .with_operand_indent(operand_indent)
                        .with_tail_owner(TailOwner::ParentOperation)
                        .with_content_mode(mode),
                    writer,
                )?;
                let end = tail
                    .as_ref()
                    .map_or(expression_span.end, |tail| tail.source_end);
                let trailing = self.source_comments_in_range(Span::new(end, span.end - 1));
                let pending = self.comments.claim_pending(trailing)?;
                self.format_comment_run(pending, CommentRunLayout::SourceAfter(end), writer)?;
                Ok::<_, FormatError>((
                    trailing.last().map_or(end, |comment| comment.span.end),
                    trailing
                        .last()
                        .is_some_and(|comment| comment.kind == CommentKind::Line),
                ))
            })?;
            if line_comment {
                writer.hard_line();
            } else {
                self.token_gap_constraint(end, span.end - 1).write(
                    writer,
                    FlatSeparator::Empty,
                    |writer| {
                        if !compact {
                            writer.soft_line();
                        }
                    },
                );
            }
            writer.text("]");
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::with_first_expression;

    fn check_member(source: &str, owners: &[&str]) {
        with_first_expression(source, |formatter, expression| {
            let ast = formatter.ast;
            let mut current = expression;
            let node = loop {
                match ast.expr_data(current) {
                    ExprData::MemberExpression(member) => break member,
                    ExprData::CallExpression(call) => current = call.callee(ast),
                    ExprData::ChainExpression(chain) => current = chain.expression(ast),
                    _ => panic!("expected a member access"),
                }
            };
            let comments = ast.comments();
            let mut original_boundary = None;
            let context = ExpressionContext::at(ExpressionPosition::Nested);
            for claimed in 0..=comments.len() {
                let after_claim = || {
                    let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                    f.comments.claim(&comments[..claimed]).unwrap();
                    f
                };
                let mut f = after_claim();
                let member = f.source_member(node).unwrap();
                let mut targets = Vec::new();
                match member {
                    PreparedMember::Verbatim(member) => targets.push(member.node.span(ast)),
                    PreparedMember::Formatted(member) => {
                        let mut writer = Writer::new(f.allocator);
                        let tail = f
                            .format_expression(
                                member.object,
                                member.receiver_context(context),
                                &mut writer,
                            )
                            .unwrap();
                        let boundary = f.prepare_member_boundary(&member, tail);
                        let source = (
                            member.operator_span(),
                            boundary.before.comments(),
                            boundary.after,
                            boundary.owns_lookup_comments,
                        );
                        assert_eq!(source, *original_boundary.get_or_insert(source));
                        if member.receiver_mode == ContentMode::Verbatim {
                            targets.push(member.object.span(ast));
                        }
                        if member.key_mode == ContentMode::Verbatim {
                            targets.push(member.property_span);
                        }
                    }
                }
                assert_eq!(
                    targets.iter().map(|&s| f.source(s)).collect::<Vec<_>>(),
                    owners
                );

                let mut f = after_claim();
                let mut writer = Writer::new(f.allocator);
                let tail = f
                    .format_expression(expression, context, &mut writer)
                    .unwrap();
                f.format_expression_tail(tail, &mut writer).unwrap();
                assert!(f.comments.first().is_none());
                let output = writer.finish().print(f.options.into());
                for comment in comments {
                    let text = f.source(comment.span);
                    let remaining = comments[claimed..]
                        .iter()
                        .filter(|c| f.source(c.span) == text)
                        .count();
                    assert_eq!(output.matches(text).count(), remaining);
                }
            }
        });
    }

    #[test]
    fn member_statement_heads() {
        use super::super::assert_statement_head;

        assert_statement_head("(client) /* prettier-ignore */ .field;", true, "(");

        assert_statement_head("(client) /* prettier-ignore */ [key];", true, "(");

        assert_statement_head("(client) /* prettier-ignore */ ?.field();", true, "(");

        assert_statement_head("(client).field;", false, "client");

        assert_statement_head(
            "(client /* @__PURE__ */) /* prettier-ignore */ .field;",
            false,
            "client",
        );
    }

    #[test]
    fn member_comments() {
        check_member("client /* receiver */ . // lookup\n field;", &[]);

        check_member("(client\n/* note */) /* keep */ .field;", &[]);

        check_member("(client /* @__PURE__ */) . // heading\nfield;", &[]);

        check_member(
            "(client) /* . */ /* prettier-ignore */ .field;",
            &["(client)"],
        );

        check_member(
            "(load(  key  ) /* prettier-ignore */).field;",
            &["(load(  key  ) /* prettier-ignore */)"],
        );

        check_member(
            "client /* [ */ [/* prettier-ignore */ lookup(  key  )];",
            &["lookup(  key  )"],
        );

        check_member(
            "client /* ?. */ ?. /* prettier-ignore */ field;",
            &["field"],
        );

        check_member("client?. /* [ */ [key /* prettier-ignore */];", &["key"]);

        check_member(
            "client /* prettier-ignore */ [1.00 /* prettier-ignore */];",
            &["client", "1.00"],
        );

        check_member(
            "client\n// prettier-ignore\n.request();",
            &["client\n// prettier-ignore\n.request"],
        );

        check_member(
            "client\n// prettier-ignore\n?.[key]();",
            &["client\n// prettier-ignore\n?.[key]"],
        );

        check_member(
            "client[\n/* prettier-ignore */\n(/* @__PURE__ */ key /* prettier-ignore */)];",
            &["(/* @__PURE__ */ key /* prettier-ignore */)"],
        );
    }
}
