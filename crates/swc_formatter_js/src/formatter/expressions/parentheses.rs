//! Source delimiter ownership and semantic boundaries.

use swc_next_ecma_ast::{
    Argument, ArgumentData, Comment, CommentKind, Expr, ExprData, GetSpan, ParenthesizedExpression,
    Span, SubRange, UnaryExpression,
};

use super::binary::{BinaryLayout, BinaryLike};
use super::{
    CopiedRawExpression, ExpressionContext, ExpressionOutput, ExpressionPosition, ExpressionStart,
    Formatter, OperandIndent, ParenthesesOwner, SourceTailOwner, TailBoundary, TailOwner,
};
use crate::formatter::comments::{
    CommentBinding, CommentRunLayout, ExpressionTail, InputPlacement, NodeHead,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::literals::StringContext;
use crate::formatter::source::is_source_whitespace;
use crate::formatter::statements::GuardPlacement;
use crate::formatter::suppression::{ContentMode, TrailingSuppression};
use crate::{
    FormatError,
    document::{Fragment, Writer},
};

/// Grammar rules and style preferences are resolved before selecting an
/// opening token. A preference carries the source boundary it would change.
pub(super) enum Grouping {
    Bare,
    Required,
    Preferred(u32),
}

impl Grouping {
    pub(super) fn required_if(condition: bool) -> Self {
        if condition {
            Self::Required
        } else {
            Self::Bare
        }
    }

    // An enclosing expression may already have emitted a bound head after
    // removing its source parentheses. Its new boundary also stays bare.
    pub(super) fn resolve(
        self,
        formatter: &Formatter<'_, '_>,
        protected_head: Option<u32>,
    ) -> bool {
        match self {
            Self::Bare => false,
            Self::Required => true,
            Self::Preferred(start) => {
                protected_head != Some(start) && formatter.can_change_grouping(start)
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::formatter) struct SourceParentheses {
    pub(in crate::formatter) outer: Span,
    pub(in crate::formatter) inner: Span,
    pub(in crate::formatter) inner_target: ParenthesisInner,
}

#[derive(Clone, Copy)]
pub(in crate::formatter) enum ParenthesisInner {
    Expression(Expr),
    SourcePair,
    Unresolved,
}

pub(in crate::formatter) struct ExpressionContent {
    pub(in crate::formatter) expression: Expr,
    pub(in crate::formatter) data: ExprData,
    pub(super) parentheses: Option<RemovedExpressionParentheses>,
}

/// The operand supplies its layout before the boundary knows which pair
/// will own its tail. Delimiters and comments stay with the boundary.
#[derive(Clone, Copy, Default)]
pub(super) enum OperandLayout<'ast> {
    #[default]
    Tight,
    Breakable,
    Split(Fragment<'ast>),
}

impl<'ast> OperandLayout<'ast> {
    fn write(self, body: Fragment<'ast>, indent: OperandIndent, writer: &mut Writer<'ast>) {
        match self {
            Self::Tight => writer.write_fragment(body),
            Self::Breakable => writer.group(false, |writer| {
                // A comment can force the enclosing pair to break while the
                // operand's own separators still fit on one line.
                if indent == OperandIndent::Parent {
                    writer.write_fragment(body);
                } else {
                    writer.indent(|writer| {
                        writer.soft_line();
                        writer.write_fragment(body);
                    });
                    writer.soft_line();
                }
            }),
            Self::Split(rest) => writer.group(false, |writer| {
                writer.write_fragment(body);
                if indent == OperandIndent::Parent {
                    writer.write_fragment(rest);
                } else {
                    writer.indent(|writer| writer.write_fragment(rest));
                }
            }),
        }
    }
}

impl ExpressionPosition {
    /// These operand positions share a boundary with an operator. Moving a
    /// comment across the pair would put it in the operator's source gap.
    fn is_operator_operand(self) -> bool {
        self.is_operation_head_operand()
            || matches!(
                self,
                Self::BinaryOperand { .. }
                    | Self::CallCallee { .. }
                    | Self::MemberObject(_)
                    | Self::MemberAssignmentObject
                    | Self::NewCallee
                    | Self::SpreadArgument
                    | Self::YieldArgument
                    | Self::AwaitArgument
                    | Self::UnaryArgument(_)
                    | Self::TypeAssertionOperand
                    | Self::Superclass
            )
    }
}

impl ExpressionContent {
    pub(in crate::formatter) fn bare(expression: Expr, data: ExprData) -> Self {
        Self {
            expression,
            data,
            parentheses: None,
        }
    }

    /// Comments in a removed pair stay with its operand when a parent chooses its frame.
    pub(in crate::formatter) fn has_parentheses_comments(&self) -> bool {
        self.parentheses
            .is_some_and(|removed| removed.head.has_comments || removed.tail.is_some())
    }
}

/// A rare prepared entry borrows its owners only for the current call.
pub(super) enum PreparedExpressionPlan<'plan, 'ast> {
    Unary(&'plan super::unary::PreparedUnaryOperand<'ast>),
    Annotation(&'plan PreparedAnnotationParentheses),
}

/// Ordinary entries carry no plan or additional argument storage.
#[derive(Clone, Copy)]
pub(super) struct OrdinaryExpressionEntry;

#[derive(Clone, Copy)]
pub(super) struct PlannedExpressionEntry<'plan, 'ast>(
    pub(super) &'plan PreparedExpressionPlan<'plan, 'ast>,
);

/// Two real entry modes share canonical head and body preparation.
pub(super) trait ExpressionEntry<'ast>: Copy {
    fn plan(&self) -> Option<&PreparedExpressionPlan<'_, 'ast>> {
        None
    }
}

impl ExpressionEntry<'_> for OrdinaryExpressionEntry {}

impl<'ast> ExpressionEntry<'ast> for PlannedExpressionEntry<'_, 'ast> {
    fn plan(&self) -> Option<&PreparedExpressionPlan<'_, 'ast>> {
        Some(self.0)
    }
}

/// A real formatted annotation frame retains its body and source boundary.
pub(super) struct PreparedAnnotationParentheses {
    parenthesized: ParenthesizedExpression,
    context: HeadDestinationContext,
    boundary: SourceParentheses,
    body: ExpressionContent,
    hug: bool,
    head_destination: RetainedHeadDestination,
}

#[derive(Clone, Copy)]
enum RetainedHeadDestination {
    Source,
    Sequence(super::sequence::PreparedSequenceHead),
}

impl RetainedHeadDestination {
    fn layout(self, next: u32) -> CommentRunLayout {
        match self {
            Self::Source => CommentRunLayout::Leading(next),
            Self::Sequence(head) => head.layout(),
        }
    }
}

impl PreparedAnnotationParentheses {
    pub(super) fn layout_body(&self) -> &ExpressionContent {
        &self.body
    }

    pub(super) fn matches_owner(
        &self,
        parenthesized: ParenthesizedExpression,
        context: ExpressionContext<'_>,
        for_initializer: Option<Span>,
    ) -> bool {
        self.parenthesized == parenthesized
            && self.context == HeadDestinationContext::new(context, for_initializer)
    }
}

/// A removed source envelope keeps the binding resolved by its real owner.
#[derive(Clone, Copy)]
pub(super) struct RemovedExpressionParentheses {
    pub(super) source: SourceParentheses,
    pub(super) head: SourceParenthesesHead,
    pub(super) tail: Option<SourceParenthesesTail>,
}

/// Binding and immutable head presence are computed by the same source owner.
#[derive(Clone, Copy)]
pub(super) struct SourceParenthesesHead {
    pub(super) binding: CommentBinding,
    pub(super) has_comments: bool,
}

/// The complete normalized expression selected by the actual lexical owner.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct HeadScopeOwner {
    expression: Expr,
    restricted: bool,
}

/// The removed source pair gives its emitted replacement this trailing boundary.
#[derive(Clone, Copy)]
pub(super) struct SourceParenthesesTail {
    span: Span,
}

impl SourceParenthesesTail {
    pub(super) fn owns_line(self, formatter: &Formatter<'_, '_>) -> bool {
        formatter
            .source_comments_in_range(self.span)
            .iter()
            .any(|comment| {
                comment.kind == CommentKind::Line
                    || formatter.layout_position_starts_line(comment.span.start)
            })
    }
}

struct RemovableSourceParentheses {
    head: SourceParenthesesHead,
    has_tail_comments: bool,
}

pub(in crate::formatter) struct ResolvedExpressionHead<'ast> {
    pub(in crate::formatter) head: NodeHead<'ast>,
    pub(in crate::formatter) binding: CommentBinding,
}

/// Only the outer statement head can inherit a guard from its predecessor.
/// A nested or newly exposed head resolves its own annotation boundary.
struct HeadEnclosure<'ast> {
    resolved: ResolvedExpressionHead<'ast>,
    guard: Option<GuardPlacement>,
}

/// The borrowed head and its following source token, for the enclosing layout.
pub(super) struct ReleasedExpressionHead<'ast> {
    pub(super) comments: &'ast [Comment],
    pub(super) content_start: u32,
    pub(super) source: Span,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExposedHeadPurpose {
    Binding,
    Layout,
}

/// The prepared pair owner selects its body, independently of a leased head.
pub(super) enum PreparedPairHead<'ast> {
    /// The expression's grammar owner selects its canonical body layout.
    Grammar(NodeHead<'ast>),
    /// A lexical cast or target owns the whole pair, including its body.
    Lexical(NodeHead<'ast>),
}

pub(super) struct OptionalJsxHeadFrame<'ast> {
    pub(super) expression: Expr,
    pub(super) content: Option<ExpressionContent>,
    pub(super) head: ResolvedExpressionHead<'ast>,
}

/// Numeric selection retains the source decision and a separate pure reference view.
#[derive(Clone, Copy)]
pub(super) enum NumericContentView {
    Source,
    Reference,
    Both,
}

pub(super) struct NumericArgumentContent {
    pub(super) source: Option<ExprData>,
    pub(super) reference: Option<NumericReferenceRoot>,
}

pub(super) struct NumericReferenceRoot {
    pub(super) expression: Expr,
    pub(super) data: ExprData,
}

/// The outer pairs retain the comment binding; only the content span can be the raw operand.
#[derive(Clone, Copy)]
pub(super) struct SourceOpeningPacket<'ast> {
    outer: Span,
    pub(super) content: Expr,
    pub(super) content_span: Span,
    pub(super) comments: &'ast [Comment],
    body_mode: ContentMode,
}

struct SourceParenthesesComments<'ast> {
    head: &'ast [Comment],
    tail: &'ast [Comment],
}

impl SourceParenthesesComments<'_> {
    fn is_empty(&self) -> bool {
        self.head.is_empty() && self.tail.is_empty()
    }

    // The parent supplies a keyword before the operand or a call after it.
    // This identifies the gap. Only the operand can release its comments.
    fn operand_comment_gap(
        &self,
        position: ExpressionPosition,
        boundary: SourceParentheses,
    ) -> Option<(&[Comment], Span)> {
        Some(match (position, self.head, self.tail) {
            (
                ExpressionPosition::RestrictedArgument | ExpressionPosition::YieldArgument,
                [first, ..],
                [],
            ) => (self.head, Span::new(first.span.start, boundary.inner.start)),
            (
                ExpressionPosition::CallCallee { .. } | ExpressionPosition::NewCallee,
                [],
                [_, ..],
            ) => (self.tail, Span::new(boundary.inner.end, boundary.outer.end)),
            _ => return None,
        })
    }
}

pub(in crate::formatter) struct IgnoredSourceParentheses {
    pub(in crate::formatter) expression: Expr,
    pub(in crate::formatter) parenthesized: ParenthesizedExpression,
    pub(in crate::formatter) leading: Span,
}

pub(in crate::formatter) struct SourceParenthesesContent {
    pub(super) data: ExprData,
    pub(in crate::formatter) mode: ContentMode,
    pub(in crate::formatter) ignored: Option<IgnoredSourceParentheses>,
}

impl SourceParenthesesContent {
    pub(super) fn leading(&self) -> Option<Span> {
        self.ignored.as_ref().map(|ignored| ignored.leading)
    }
}

#[derive(Clone, Copy)]
enum RetainedParentheses {
    Annotation,
    Commented,
    Operand,
    FunctionReceiver,
}

struct RetainedSourceParentheses {
    boundary: SourceParentheses,
    kind: RetainedParentheses,
    hug: bool,
    leading_mode: Option<ContentMode>,
}

#[derive(Clone, Copy)]
enum SourceParenthesesChoice {
    Verbatim,
    Retained {
        kind: RetainedParentheses,
        mode: ContentMode,
    },
    Content {
        mode: ContentMode,
        ignored_child: Option<Expr>,
    },
}

enum SourceContentOpening {
    Grammar(SourceParentheses),
    Annotation,
    Operand(Expr, ContentMode),
}

/// One actual lexical owner carries its source-frame choice to the printer.
pub(super) struct PreparedHeadDestination {
    expression: Expr,
    context: HeadDestinationContext,
    token_target: Span,
    source_pair: Option<PreparedSourcePair>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct HeadDestinationContext {
    position: ExpressionPosition,
    expression_start: ExpressionStart,
    content_mode: ContentMode,
    parentheses_owner: ParenthesesOwner,
    tail_owner: TailOwner,
    expression_head: super::ExpressionHead,
    computed_receiver: Option<Expr>,
    for_initializer: Option<Span>,
    head_scope: Option<HeadScopeOwner>,
    jsx_conditional_branch: bool,
}

impl HeadDestinationContext {
    fn new(context: ExpressionContext<'_>, for_initializer: Option<Span>) -> Self {
        Self {
            position: context.position,
            expression_start: context.expression_start,
            content_mode: context.content_mode,
            parentheses_owner: context.parentheses_owner,
            tail_owner: context.tail_owner,
            expression_head: context.expression_head,
            computed_receiver: context.computed_receiver,
            for_initializer,
            head_scope: context.head_placement.scope,
            jsx_conditional_branch: context.is_jsx_conditional_branch(),
        }
    }
}

#[derive(Clone, Copy)]
struct PreparedSourcePair {
    choice: SourceParenthesesChoice,
    verbatim_removable: bool,
}

impl PreparedHeadDestination {
    pub(super) fn keeps_source_token(&self) -> bool {
        self.source_pair.is_none_or(|pair| {
            matches!(
                pair.choice,
                SourceParenthesesChoice::Retained {
                    mode: ContentMode::Formatted,
                    ..
                }
            )
        })
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn source_opening_packet(
        &self,
        expression: Expr,
    ) -> Option<SourceOpeningPacket<'ast>> {
        if !self.has_suppression {
            return None;
        }
        let outer = expression.span(self.ast);
        let mut content = expression;
        while let ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(content) {
            content = pair.expression(self.ast);
        }
        if content == expression {
            return None;
        }
        let content_span = content.span(self.ast);
        let comments = self.source_comments_in_range(Span::new(outer.start, content_span.start));
        // Inline packets move with the child's existing prepared head. Only a
        // line-owning packet needs this source envelope to retain its binding.
        self.suppression_positions(comments, content_span.start)
            .any(|position| !matches!(position, InputPlacement::Inline))
            .then(|| SourceOpeningPacket {
                outer,
                content,
                content_span,
                comments,
                body_mode: self.source_content_mode(Span::new(content_span.end, outer.end)),
            })
    }

    /// A source-bound separator keeps the lexical pairs around its value. Cast
    /// and ignore decisions still belong to their individual source wrappers.
    pub(super) fn source_comment_frame(
        &self,
        expression: Expr,
    ) -> Option<SourceOpeningPacket<'ast>> {
        let mut content = expression;
        let mut mode = ContentMode::Formatted;
        while let ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(content) {
            let child = pair.expression(self.ast);
            mode = self.parentheses_content_mode(
                SourceParentheses {
                    outer: pair.span(self.ast),
                    inner: child.span(self.ast),
                    inner_target: ParenthesisInner::Expression(child),
                },
                mode,
            );
            content = child;
        }
        if content == expression {
            return None;
        }
        let outer = expression.span(self.ast);
        let inner = content.span(self.ast);
        let comments = self.source_comments_in_range(Span::new(outer.start, inner.start));
        if comments.is_empty()
            && self
                .source_comments_in_range(Span::new(inner.end, outer.end))
                .is_empty()
        {
            return None;
        }
        Some(SourceOpeningPacket {
            outer,
            content,
            content_span: inner,
            comments,
            body_mode: mode,
        })
    }

    /// The parent has resolved this packet's owner; its original pairs retain the binding.
    pub(super) fn format_source_opening_packet(
        &mut self,
        source: SourceOpeningPacket<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let content_span = source.content_span;
        let closing = Span::new(content_span.end, source.outer.end);
        self.format_verbatim(Span::new(source.outer.start, content_span.start), writer)?;
        let mut pending = None;
        if context.content_mode == ContentMode::Verbatim
            || source.body_mode == ContentMode::Verbatim
        {
            self.format_verbatim(content_span, writer)?;
        } else {
            let position =
                self.angle_operand_parentheses_position(source.content, None, context.position);
            let mut inner_context = context.inside_parentheses();
            inner_context.position = position;
            if let Some(tail) = self.format_expression(source.content, inner_context, writer)? {
                // Removed inner pairs can release comments before the child's source end.
                // Emit that leased prefix; the original closing slice owns only its suffix.
                let count = tail
                    .comments
                    .partition_point(|comment| comment.span.end <= content_span.end);
                let (released, remaining) = tail.comments.split_at(count);
                if !released.is_empty() {
                    self.format_expression_tail(
                        Some(ExpressionTail {
                            source_end: tail.source_end,
                            comments: released,
                        }),
                        writer,
                    )?;
                    if released
                        .last()
                        .is_some_and(|comment| comment.kind == CommentKind::Line)
                    {
                        writer.hard_line();
                    }
                }
                let count =
                    remaining.partition_point(|comment| comment.span.end <= source.outer.end);
                let after = &remaining[count..];
                if !after.is_empty() {
                    pending = Some(ExpressionTail {
                        source_end: source.outer.end,
                        comments: after,
                    });
                }
            }
        }
        self.format_verbatim(closing, writer)?;
        Ok(pending)
    }

    pub(in crate::formatter) fn expression_content(&self, expression: Expr) -> ExpressionContent {
        self.expression_content_for_position(expression, ExpressionPosition::Nested)
    }

    /// Inspect data after removing source parentheses transparent in the current
    /// comment scope, without preparing a source envelope for an ordinary node.
    pub(in crate::formatter) fn expression_data(&self, expression: Expr) -> ExprData {
        self.expression_data_for_position(expression, ExpressionPosition::Nested)
    }

    /// Source parentheses with their own comments keep the operand's boundary observable.
    pub(in crate::formatter) fn uncommented_operand_data(
        &self,
        expression: Expr,
    ) -> Option<ExprData> {
        match self.ast.expr_data(expression) {
            ExprData::ParenthesizedExpression(pair) => {
                let content =
                    self.parenthesized_content_for_position(pair, ExpressionPosition::Nested);
                (!content.has_parentheses_comments()).then_some(content.data)
            }
            data => Some(data),
        }
    }

    pub(super) fn expression_data_for_position(
        &self,
        expression: Expr,
        position: ExpressionPosition,
    ) -> ExprData {
        match self.ast.expr_data(expression) {
            ExprData::ParenthesizedExpression(pair) => {
                self.parenthesized_content_for_position(pair, position).data
            }
            data => data,
        }
    }

    pub(in crate::formatter) fn expression_content_for_position(
        &self,
        expression: Expr,
        position: ExpressionPosition,
    ) -> ExpressionContent {
        match self.ast.expr_data(expression) {
            ExprData::ParenthesizedExpression(pair) => {
                self.parenthesized_content_for_position(pair, position)
            }
            data => ExpressionContent::bare(expression, data),
        }
    }

    pub(super) fn parenthesized_content_for_position(
        &self,
        pair: ParenthesizedExpression,
        position: ExpressionPosition,
    ) -> ExpressionContent {
        let expression = Expr::ParenthesizedExpression(pair);
        let mut inner = expression;
        let mut head = SourceParenthesesHead {
            binding: CommentBinding::Unbound,
            has_comments: false,
        };
        let mut has_tail_comments = false;
        let data = loop {
            let data = self.ast.expr_data(inner);
            let ExprData::ParenthesizedExpression(parenthesized) = data else {
                break data;
            };
            let child = parenthesized.expression(self.ast);
            if self
                .expression_needs_parentheses(
                    self.ast.expr_data(child),
                    ExpressionPosition::Nested,
                    ContentMode::Formatted,
                )
                .is_none()
            {
                break data;
            }
            let Some(next) = self.removable_parentheses_head(
                SourceParentheses {
                    outer: parenthesized.span(self.ast),
                    inner: child.span(self.ast),
                    inner_target: ParenthesisInner::Expression(child),
                },
                position,
            ) else {
                break data;
            };
            let binding = head.binding.combine(next.head.binding);
            if matches!(binding, CommentBinding::SourceBound) {
                break data;
            }
            head = SourceParenthesesHead {
                binding,
                has_comments: head.has_comments || next.head.has_comments,
            };
            has_tail_comments |= next.has_tail_comments;
            inner = child;
        };
        let parentheses = (inner != expression).then(|| RemovedExpressionParentheses {
            source: SourceParentheses {
                outer: expression.span(self.ast),
                inner: inner.span(self.ast),
                inner_target: ParenthesisInner::Expression(inner),
            },
            head,
            tail: has_tail_comments.then_some(SourceParenthesesTail {
                span: Span::new(inner.span(self.ast).end, expression.span(self.ast).end),
            }),
        });
        ExpressionContent {
            expression: inner,
            data,
            parentheses,
        }
    }

    pub(super) fn ignored_expression_retained_parentheses(
        &self,
        mut expression: Expr,
        position: ExpressionPosition,
    ) -> Option<Span> {
        let context = ExpressionContext::at(position)
            .with_content_mode(ContentMode::Verbatim)
            .with_tail_owner(TailOwner::ParentOperation);
        while let ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(expression) {
            if !self.verbatim_parentheses_are_removable(pair, context) {
                return Some(pair.span(self.ast));
            }
            match self.source_parentheses_choice(pair, context) {
                SourceParenthesesChoice::Verbatim | SourceParenthesesChoice::Retained { .. } => {
                    return Some(pair.span(self.ast));
                }
                SourceParenthesesChoice::Content {
                    ignored_child: Some(child),
                    ..
                } => {
                    expression = child;
                }
                SourceParenthesesChoice::Content {
                    ignored_child: None,
                    ..
                } => {
                    let inner = self.expression_content(expression).expression;
                    if inner == expression {
                        return Some(pair.span(self.ast));
                    }
                    expression = inner;
                }
            }
        }
        None
    }

    fn verbatim_parentheses_are_removable(
        &self,
        parenthesized: ParenthesizedExpression,
        context: ExpressionContext<'ast>,
    ) -> bool {
        if matches!(context.position, ExpressionPosition::Statement(_)) {
            return false;
        }
        let child = parenthesized.expression(self.ast);
        let boundary = SourceParentheses {
            outer: parenthesized.span(self.ast),
            inner: child.span(self.ast),
            inner_target: ParenthesisInner::Expression(child),
        };
        let tail = self.source_parentheses_comments(boundary).tail;
        // An ignored envelope owns its closing line. Removing that line's delimiter
        // can change the attachment of the source packet that follows the envelope.
        if tail.iter().any(|comment| comment.kind == CommentKind::Line)
            || tail
                .last()
                .is_some_and(|last| self.line_breaks(boundary.inner.end, last.span.end) != 0)
        {
            return false;
        }

        self.parentheses_are_removable(boundary)
            && self.expression_needs_parentheses(
                self.ast.expr_data(child),
                context.position,
                ContentMode::Verbatim,
            ) == Some(false)
    }

    fn can_format_verbatim_parentheses(
        &self,
        pair: ParenthesizedExpression,
        context: ExpressionContext<'ast>,
    ) -> bool {
        // The source pair shields the export from a declaration and keeps its leading directives inside.
        if context.expression_start == ExpressionStart::ExportDefault
            && self.copied_expression_has_declaration_head(
                self.ast.expr_data(pair.expression(self.ast)),
            )
        {
            return false;
        }
        self.prepared_source_pair(pair, context)
            .is_some_and(|pair| pair.verbatim_removable)
            || self.verbatim_parentheses_are_removable(pair, context)
    }

    /// Look inside a pair even when its opening delimiter can participate in the grammar.
    pub(super) fn source_parentheses_operand(
        &self,
        pair: ParenthesizedExpression,
        context: ExpressionContext<'ast>,
    ) -> (Expr, ContentMode) {
        let child = pair.expression(self.ast);
        if !self.has_suppression || context.is_verbatim() {
            return (child, context.content_mode);
        }
        match self.source_parentheses_choice(pair, context) {
            SourceParenthesesChoice::Verbatim => (child, ContentMode::Verbatim),
            SourceParenthesesChoice::Retained { mode, .. } => (child, mode),
            SourceParenthesesChoice::Content {
                mode,
                ignored_child,
            } => (ignored_child.unwrap_or(child), mode),
        }
    }

    /// A retained pair starts with `(`. A released pair exposes the child's actual content mode.
    pub(in crate::formatter) fn source_parentheses_head_operand(
        &self,
        pair: ParenthesizedExpression,
        mut context: ExpressionContext<'ast>,
    ) -> Option<(Expr, ContentMode)> {
        if context.is_verbatim() && !self.can_format_verbatim_parentheses(pair, context) {
            return None;
        }
        let SourceParenthesesChoice::Content {
            mode,
            ignored_child,
        } = self.source_parentheses_choice(pair, context)
        else {
            return None;
        };
        let content = self.parenthesized_content_for_position(pair, context.position);
        context.content_mode = mode;
        match self.source_content_opening(&content, ignored_child, context) {
            SourceContentOpening::Operand(inner, mode) => Some((inner, mode)),
            SourceContentOpening::Grammar(_) | SourceContentOpening::Annotation => None,
        }
    }

    fn source_content_opening(
        &self,
        content: &ExpressionContent,
        ignored_child: Option<Expr>,
        context: ExpressionContext<'ast>,
    ) -> SourceContentOpening {
        if let Some(child) = ignored_child {
            return SourceContentOpening::Operand(child, ContentMode::Verbatim);
        }
        if let Some(frame) = self.source_operand_frame(content, context) {
            return SourceContentOpening::Grammar(frame);
        }
        if content.parentheses.is_none() {
            return SourceContentOpening::Annotation;
        }
        let mode = context.content_mode;
        let mode = if mode == ContentMode::Formatted
            && let Some(removed) = content.parentheses
            && removed.head.has_comments
        {
            self.source_content_mode(Span::new(
                removed.source.outer.start,
                removed.source.inner.start,
            ))
        } else {
            mode
        };
        SourceContentOpening::Operand(content.expression, mode)
    }

    /// The selected Multiple-array owner drops a view once its decision is false.
    /// A requested source view keeps the existing expression_content stopping rule.
    pub(super) fn numeric_argument_content(
        &self,
        expression: Expr,
        view: NumericContentView,
    ) -> NumericArgumentContent {
        let mut inner = expression;
        let mut source = None;
        let mut source_pending =
            matches!(view, NumericContentView::Source | NumericContentView::Both);
        let reference = matches!(
            view,
            NumericContentView::Reference | NumericContentView::Both
        );
        loop {
            let data = self.ast.expr_data(inner);
            let ExprData::ParenthesizedExpression(parenthesized) = data else {
                if source_pending {
                    source = Some(data);
                }
                return NumericArgumentContent {
                    source,
                    reference: reference.then_some(NumericReferenceRoot {
                        expression: inner,
                        data,
                    }),
                };
            };
            let child = parenthesized.expression(self.ast);
            let boundary = SourceParentheses {
                outer: parenthesized.span(self.ast),
                inner: child.span(self.ast),
                inner_target: ParenthesisInner::Expression(child),
            };
            if source_pending
                && (self
                    .expression_needs_parentheses(
                        self.ast.expr_data(child),
                        ExpressionPosition::Nested,
                        ContentMode::Formatted,
                    )
                    .is_none()
                    || self
                        .removable_parentheses_head(boundary, ExpressionPosition::Nested)
                        .is_none())
            {
                source = Some(data);
                source_pending = false;
            }
            if !source_pending && !reference {
                return NumericArgumentContent {
                    source,
                    reference: None,
                };
            }
            inner = child;
        }
    }

    pub(in crate::formatter) fn parentheses_are_removable(
        &self,
        boundary: SourceParentheses,
    ) -> bool {
        self.removable_parentheses_head(boundary, ExpressionPosition::Nested)
            .is_some()
    }

    /// Adding or removing a pair can change the scope of a JSDoc cast or
    /// move a PURE marker between a call and a larger expression. Grammar
    /// pairs and comments inside a source pair are handled separately.
    pub(in crate::formatter) fn can_change_grouping(&self, start: u32) -> bool {
        if !self.has_head_annotations {
            return true;
        }
        // A block comment ends in '/', and a line comment requires a line
        // break before this token. Reject other adjacent punctuation or text
        // before looking up the preceding comments.
        if let Some(&byte) = self.ast.source().as_bytes()[..start as usize].last()
            && byte.is_ascii_graphic()
            && byte != b'/'
        {
            return true;
        }
        !self
            .lexical_head_comments(self.split_source_comments_by_end(start).0, start)
            .any(|comment| self.is_head_annotation(comment))
    }

    /// Only the comment immediately before the opening parenthesis can make
    /// this pair a JavaScript type cast. Other annotations still protect grouping.
    pub(super) fn is_jsdoc_cast_start(&self, start: u32) -> bool {
        !self.ast.is_ts()
            && self.has_head_annotations
            && self
                .lexical_head_comments(self.split_source_comments_by_end(start).0, start)
                .next()
                .is_some_and(|comment| self.is_jsdoc_type_annotation(comment))
    }

    // A single token has no smaller expression that can acquire the comment.
    // Keep the gap on one source line to preserve restricted productions.
    fn can_release_inline_comments(
        &self,
        boundary: SourceParentheses,
        comments: &SourceParenthesesComments<'_>,
        position: ExpressionPosition,
    ) -> bool {
        let Some((run, span)) = comments.operand_comment_gap(position, boundary) else {
            return false;
        };
        let ParenthesisInner::Expression(child) = boundary.inner_target else {
            return false;
        };
        self.uncommented_operand_data(child)
            .is_some_and(super::is_single_token_value)
            && run.iter().all(|comment| comment.kind == CommentKind::Block)
            && self.source_line_breaks(span.start, span.end) == 0
            && self.comment_binding(run, None).allows_relocation(None)
    }

    fn removable_parentheses_head(
        &self,
        boundary: SourceParentheses,
        position: ExpressionPosition,
    ) -> Option<RemovableSourceParentheses> {
        if !self.can_change_grouping(boundary.outer.start) {
            return None;
        }
        let comments = self.source_parentheses_comments(boundary);
        if comments.is_empty() {
            return Some(RemovableSourceParentheses {
                head: SourceParenthesesHead {
                    binding: CommentBinding::Unbound,
                    has_comments: false,
                },
                has_tail_comments: false,
            });
        }
        let parent_encloses = match (position, boundary.inner_target) {
            (
                ExpressionPosition::ConditionalConsequent
                | ExpressionPosition::ConditionalAlternate,
                _,
            ) => true,
            (ExpressionPosition::ArrowBody, ParenthesisInner::Expression(child)) => matches!(
                self.ast.expr_data(child),
                ExprData::JsxFragment(_) | ExprData::JsxElement(_)
            ),
            _ => false,
        };
        if !parent_encloses && !self.can_release_inline_comments(boundary, &comments, position) {
            return None;
        }
        let SourceParenthesesComments { head, tail } = comments;
        if self.has_suppression
            && !head.is_empty()
            && let ParenthesisInner::Expression(child) = boundary.inner_target
            && self.binary_has_ignored_left(child)
        {
            // The source pair owns its head before the ignored operand's own
            // opener. Parenthesis removal would move that head outside the pair.
            return None;
        }
        let prepared_head = self.source_parentheses_head(head, boundary);
        let inner_target = match prepared_head.binding {
            CommentBinding::BoundTo(target) => Some(target),
            _ => None,
        };
        if !prepared_head.binding.allows_relocation(inner_target) {
            return None;
        }
        let trailing_binding = self.source_parentheses_tail_binding(tail);
        if !trailing_binding.allows_relocation(None) {
            return None;
        }

        Some(RemovableSourceParentheses {
            head: prepared_head,
            has_tail_comments: !tail.is_empty(),
        })
    }

    fn source_parentheses_tail_binding(&self, comments: &[Comment]) -> CommentBinding {
        if self.has_suppression && comments.iter().any(|c| self.has_suppression_in(c.span)) {
            CommentBinding::SourceBound
        } else {
            CommentBinding::Unbound
        }
    }

    fn source_parentheses_comments(
        &self,
        boundary: SourceParentheses,
    ) -> SourceParenthesesComments<'ast> {
        // A pair touching both ends of its operand has no interior gaps.
        if self.ast.comments().is_empty()
            || boundary.outer.start + 1 == boundary.inner.start
                && boundary.inner.end + 1 == boundary.outer.end
        {
            return SourceParenthesesComments {
                head: &[],
                tail: &[],
            };
        }
        SourceParenthesesComments {
            head: self
                .source_comments_in_range(Span::new(boundary.outer.start, boundary.inner.start)),
            tail: self.source_comments_in_range(Span::new(boundary.inner.end, boundary.outer.end)),
        }
    }

    pub(in crate::formatter) fn capture_expression_tail(
        &self,
        span: Span,
        tail: Option<ExpressionTail<'ast>>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let source_end = tail.as_ref().map_or(span.start, |tail| tail.source_end);
        let comments = self.comments.between(Span::new(source_end, span.end))?;
        Ok((!comments.is_empty()).then_some(ExpressionTail {
            source_end,
            comments,
        }))
    }

    /// A member lookup resolves relocation across the entire released receiver
    /// tail, including comments that have already been written.
    pub(super) fn capture_released_parentheses_tail(
        &self,
        span: Span,
        tail: Option<ExpressionTail<'ast>>,
        position: ExpressionPosition,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let source_end = tail.as_ref().map_or(span.start, |tail| tail.source_end);
        let pending = self.capture_expression_tail(span, tail)?;
        Ok(pending.or_else(|| {
            (matches!(
                position,
                ExpressionPosition::MemberObject(_) | ExpressionPosition::MemberAssignmentObject
            ) && !self
                .source_comments_in_range(Span::new(source_end, span.end))
                .is_empty())
            .then_some(ExpressionTail {
                source_end,
                comments: &[],
            })
        }))
    }

    /// A JSDoc cast supplies the expression shape in JavaScript. In TypeScript
    /// its source pair may retain the comment while the operand supplies the shape.
    pub(super) fn expression_or_jsdoc_cast(&self, mut data: ExprData) -> ExprData {
        while let ExprData::ParenthesizedExpression(pair) = data {
            if !self.ast.is_ts() && !self.can_change_grouping(pair.span(self.ast).start) {
                break;
            }
            data = self.ast.expr_data(pair.expression(self.ast));
        }
        data
    }

    fn source_parentheses_head(
        &self,
        comments: &[Comment],
        boundary: SourceParentheses,
    ) -> SourceParenthesesHead {
        SourceParenthesesHead {
            binding: self.comment_binding_with_targets(comments, Some(boundary.inner), None),
            has_comments: !comments.is_empty(),
        }
    }

    pub(in crate::formatter) fn source_parentheses_head_content(
        &self,
        mut data: ExprData,
        mut context: ExpressionContext<'ast>,
    ) -> SourceParenthesesContent {
        let original = data;
        let mut ignored = None;
        let first = match data {
            ExprData::ParenthesizedExpression(first) if self.has_suppression => first,
            _ => {
                return SourceParenthesesContent {
                    data,
                    mode: context.content_mode,
                    ignored,
                };
            }
        };
        let start = first.span(self.ast).start;
        while let ExprData::ParenthesizedExpression(parenthesized) = data {
            if context.content_mode == ContentMode::Verbatim
                && !self.verbatim_parentheses_are_removable(parenthesized, context)
            {
                break;
            }
            let (mode, child) = match self.source_parentheses_choice(parenthesized, context) {
                SourceParenthesesChoice::Content {
                    mode,
                    ignored_child: Some(child),
                } => (mode, child),
                SourceParenthesesChoice::Content {
                    mode: ContentMode::Formatted,
                    ignored_child: None,
                } if matches!(
                    context.position,
                    ExpressionPosition::ForInitializer {
                        grammar: super::ForInitializerGrammar::Expression,
                        parentheses: true,
                    }
                ) =>
                {
                    data = self.ast.expr_data(parenthesized.expression(self.ast));
                    continue;
                }
                _ => break,
            };
            context.content_mode = mode;
            ignored = Some(IgnoredSourceParentheses {
                expression: child,
                parenthesized,
                leading: Span::new(start, child.span(self.ast).start),
            });
            data = self.ast.expr_data(child);
        }
        if ignored.is_none() {
            data = original;
        }
        SourceParenthesesContent {
            data,
            mode: context.content_mode,
            ignored,
        }
    }

    pub(in crate::formatter) fn source_parentheses_rhs_content(
        &self,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> ExprData {
        self.source_parentheses_head_content(content.data, context)
            .data
    }

    /// Only the printer that emits this pair can claim its removed source tail.
    pub(super) fn format_parentheses_tail(
        &mut self,
        owner: Option<SourceParenthesesTail>,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<(Option<ExpressionTail<'ast>>, bool), FormatError> {
        let Some(owner) = owner else {
            return Ok((tail, false));
        };
        let tail = self.capture_expression_tail(owner.span, tail)?;
        let line_comment = tail
            .as_ref()
            .and_then(|tail| tail.comments.last())
            .is_some_and(|&comment| self.comment_ends_line(comment));
        self.format_expression_tail(tail, writer)?;
        Ok((None, line_comment))
    }

    /// A retained cast exposes its released child's ignore packet inside the cast pair.
    pub(super) fn initializer_ignored_parentheses_head(
        &self,
        pair: ParenthesizedExpression,
    ) -> Option<Span> {
        if !self.has_suppression {
            return None;
        }
        let ast = self.ast;
        let start = pair.span(ast).start;
        if let Some(child) = self.ignored_parentheses_child(pair, ContentMode::Formatted) {
            self.expression_needs_parentheses(
                ast.expr_data(child),
                ExpressionPosition::Nested,
                ContentMode::Verbatim,
            )?;
            return Some(Span::new(start, child.span(ast).start));
        }

        None
    }

    pub(super) fn ignored_parentheses_child(
        &self,
        parenthesized: ParenthesizedExpression,
        mode: ContentMode,
    ) -> Option<Expr> {
        if !self.has_suppression {
            return None;
        }
        let span = parenthesized.span(self.ast);
        let child = parenthesized.expression(self.ast);
        let child_span = child.span(self.ast);
        let boundary = SourceParentheses {
            outer: span,
            inner: child_span,
            inner_target: ParenthesisInner::Expression(child),
        };
        let mode = self.parentheses_content_mode(boundary, mode);
        if mode != ContentMode::Verbatim {
            return None;
        }
        self.ignored_parentheses_child_with_comments(
            child,
            mode,
            &self.source_parentheses_comments(boundary),
        )
    }

    fn ignored_parentheses_child_with_comments(
        &self,
        child: Expr,
        mode: ContentMode,
        comments: &SourceParenthesesComments<'ast>,
    ) -> Option<Expr> {
        if !self.has_suppression || mode != ContentMode::Verbatim {
            return None;
        }
        comments
            .head
            .iter()
            .chain(comments.tail)
            .all(|&comment| !self.is_jsdoc(comment))
            .then_some(child)
    }

    fn parentheses_content_mode(
        &self,
        boundary: SourceParentheses,
        mode: ContentMode,
    ) -> ContentMode {
        if mode == ContentMode::Verbatim || !self.has_suppression {
            return mode;
        }
        let leading = Span::new(boundary.outer.start, boundary.inner.start);
        if self.source_content_mode(leading) == ContentMode::Verbatim {
            return ContentMode::Verbatim;
        }
        let trailing = Span::new(boundary.inner.end, boundary.outer.end - 1);
        self.trailing_content_mode(trailing, true)
    }

    /// Resolve the real emitted head without discarding its source envelope.
    /// Retained, ignored and grammar-owned pairs remain the chain's head owner.
    pub(super) fn prepare_chain_parentheses_head(
        &self,
        parenthesized: ParenthesizedExpression,
        context: ExpressionContext<'ast>,
    ) -> Option<ExpressionContent> {
        if context.content_mode != ContentMode::Formatted {
            return None;
        }
        let SourceParenthesesChoice::Content {
            mode: ContentMode::Formatted,
            ignored_child: None,
        } = self.source_parentheses_choice(parenthesized, context)
        else {
            return None;
        };
        let content = self.expression_content(Expr::ParenthesizedExpression(parenthesized));
        let removed = content.parentheses?;
        if self
            .commented_operand_parentheses(&content, context)
            .is_some()
        {
            return None;
        }
        // The source owner has selected removal. Its required generated pair
        // may still stop the chain walk; the leading run remains outside it.
        if matches!(removed.head.binding, CommentBinding::SourceBound) {
            return None;
        }
        Some(content)
    }

    /// Only a selected formatted source envelope can expose its operand head.
    pub(super) fn source_parentheses_head_is_removable(
        &self,
        parenthesized: ParenthesizedExpression,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> bool {
        let Some(removed) = content.parentheses else {
            return false;
        };
        if context.content_mode != ContentMode::Formatted
            || matches!(removed.head.binding, CommentBinding::SourceBound)
            || self
                .commented_operand_parentheses(content, context)
                .is_some()
        {
            return false;
        }
        matches!(
            self.source_parentheses_choice(parenthesized, context),
            SourceParenthesesChoice::Content {
                mode: ContentMode::Formatted,
                ignored_child: None,
            }
        )
    }

    pub(super) fn jsx_source_pair_is_enclosed(
        &self,
        expression: Expr,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> bool {
        matches!(
            content.data,
            ExprData::JsxElement(_) | ExprData::JsxFragment(_)
        ) && context.content_mode == ContentMode::Formatted
            && context.parentheses_owner == ParenthesesOwner::Expression
            && Self::jsx_grammar_pair_is_enclosed(context.position)
            && expression.as_parenthesized_expression(self.ast).is_some()
            && self.expression_is_parenthesized(content.data, context)
    }

    fn source_parentheses_choice(
        &self,
        parenthesized: ParenthesizedExpression,
        context: ExpressionContext<'ast>,
    ) -> SourceParenthesesChoice {
        if let Some(pair) = self.prepared_source_pair(parenthesized, context) {
            return pair.choice;
        }
        self.source_parentheses_choice_uncached(parenthesized, context)
    }

    fn prepared_source_pair(
        &self,
        parenthesized: ParenthesizedExpression,
        context: ExpressionContext<'ast>,
    ) -> Option<PreparedSourcePair> {
        let owner = context.head_placement.destination?;
        (owner.expression == Expr::ParenthesizedExpression(parenthesized)
            && self.head_destination_matches(owner, context))
        .then_some(owner.source_pair)
        .flatten()
    }

    fn source_parentheses_choice_uncached(
        &self,
        parenthesized: ParenthesizedExpression,
        mut context: ExpressionContext<'ast>,
    ) -> SourceParenthesesChoice {
        let span = parenthesized.span(self.ast);
        let child = parenthesized.expression(self.ast);
        let child_span = child.span(self.ast);
        let boundary = SourceParentheses {
            outer: span,
            inner: child_span,
            inner_target: ParenthesisInner::Expression(child),
        };
        let comments = self.source_parentheses_comments(boundary);
        let trailing = Span::new(child_span.end, span.end - 1);
        let tail_end = comments
            .tail
            .partition_point(|comment| comment.span.end <= trailing.end);
        let trailing_suppression =
            self.trailing_suppression_from_comments(trailing, &comments.tail[..tail_end], true);
        let trailing_binding = match trailing_suppression {
            None => CommentBinding::Unbound,
            Some(_) => CommentBinding::BoundTo(child_span),
        };
        // The source pair keeps an inline trailing marker attached to its child.
        // Removing or rebuilding its delimiters can select a containing node instead.
        if matches!(trailing_suppression, Some(TrailingSuppression::Inline)) {
            return SourceParenthesesChoice::Verbatim;
        }
        if context.content_mode == ContentMode::Formatted && self.has_suppression {
            context.content_mode = if trailing_suppression.is_some() {
                ContentMode::Verbatim
            } else {
                self.content_mode(comments.head)
            };
        }

        let child_data = match self.ast.expr_data(child) {
            ExprData::ChainExpression(chain) => self.ast.expr_data(chain.expression(self.ast)),
            data => data,
        };
        let instantiation_pair = matches!(child_data, ExprData::TsInstantiationExpression(_))
            && self.expression_is_parenthesized(child_data, context);
        if instantiation_pair || matches!(context.position, ExpressionPosition::NonNullOperand) {
            let comments = self.source_comments_in_range(trailing);
            let breaks = comments
                .iter()
                .any(|comment| comment.kind == CommentKind::Line)
                || comments.last().is_some_and(|comment| {
                    self.source_line_breaks(trailing.start, comment.span.end) != 0
                });
            if breaks {
                return SourceParenthesesChoice::Retained {
                    kind: RetainedParentheses::Operand,
                    mode: context.content_mode,
                };
            }
        }

        if !self.can_change_grouping(span.start)
            || !comments.is_empty()
                && !context.is_jsx_conditional_branch()
                && (context.is_verbatim()
                    || comments
                        .operand_comment_gap(context.position, boundary)
                        .is_none())
        {
            if context.is_verbatim() {
                return SourceParenthesesChoice::Verbatim;
            }
            return SourceParenthesesChoice::Retained {
                kind: RetainedParentheses::Commented,
                mode: context.content_mode,
            };
        }

        let source_head_owns_suppression_line = || {
            self.suppressed_comment_runs(comments.head, child_span.start)
                .any(|(run, position)| {
                    matches!(position, InputPlacement::Leading)
                        || run
                            .last()
                            .is_some_and(|last| last.kind == CommentKind::Line)
                })
        };
        let protects_operand = match context.position {
            ExpressionPosition::ControlCondition(super::ControlCondition::ProtectedOperand) => true,
            ExpressionPosition::IterationSource if context.is_verbatim() => {
                // Releasing the pair can put its directive on the operator line,
                // where it would protect the left operand on the next pass.
                source_head_owns_suppression_line()
            }
            _ => false,
        };
        if protects_operand {
            return SourceParenthesesChoice::Retained {
                kind: RetainedParentheses::Operand,
                mode: context.content_mode,
            };
        }
        if matches!(trailing_suppression, Some(TrailingSuppression::Terminal)) {
            // The terminal marker selects the child through this actual closer.
            // Raw child content alone cannot preserve that target after removal.
            return SourceParenthesesChoice::Retained {
                kind: RetainedParentheses::Operand,
                mode: context.content_mode,
            };
        }

        if context.parentheses_owner == ParenthesesOwner::Expression
            && matches!(
                context.position,
                ExpressionPosition::CallCallee { .. } | ExpressionPosition::TemplateTag
            )
        {
            let receiver = match context.content_mode {
                ContentMode::Formatted => self.expression_content(child).expression,
                ContentMode::Verbatim => {
                    // Once the receiver pair encloses the call or tag, only the
                    // nested operand can release more source parentheses.
                    let nested = ExpressionContext::at(ExpressionPosition::Nested)
                        .with_content_mode(ContentMode::Verbatim);
                    self.source_parentheses_head_content(self.ast.expr_data(child), nested)
                        .ignored
                        .map_or(child, |owner| owner.expression)
                }
            };
            if matches!(
                self.ast.expr_data(receiver),
                ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
            ) {
                let comments = self.source_parentheses_comments(SourceParentheses {
                    outer: span,
                    inner: receiver.span(self.ast),
                    inner_target: ParenthesisInner::Expression(receiver),
                });
                if !comments.is_empty() {
                    return SourceParenthesesChoice::Retained {
                        kind: RetainedParentheses::FunctionReceiver,
                        mode: context.content_mode,
                    };
                }
            }
        }
        if self.ast.is_jsx()
            && context.content_mode == ContentMode::Formatted
            && context.parentheses_owner == ParenthesesOwner::Expression
            && Self::jsx_grammar_pair_is_enclosed(context.position)
        {
            let content = self.expression_content(child);
            if self.jsx_source_pair_is_enclosed(
                Expr::ParenthesizedExpression(parenthesized),
                &content,
                context,
            ) {
                // The real source pair keeps the JSX head and tail in its frame.
                return SourceParenthesesChoice::Retained {
                    kind: RetainedParentheses::Operand,
                    mode: context.content_mode,
                };
            }
        }
        if matches!(
            context.position,
            ExpressionPosition::InstantiationOperand { enclosed: true }
        ) && !self
            .source_comments_in_range(Span::new(
                span.start,
                self.expression_content(child)
                    .expression
                    .span(self.ast)
                    .start,
            ))
            .is_empty()
        {
            // The instantiation grammar pair surrounds the type arguments as well. Keep
            // the operand's own opening distinct so it still owns its leading comments.
            return SourceParenthesesChoice::Retained {
                kind: RetainedParentheses::Operand,
                mode: context.content_mode,
            };
        }
        if Self::conditional_test_pair_is_enclosed(child_data, context.position)
            && (!self.options.experimental_ternaries || !comments.is_empty())
        {
            return SourceParenthesesChoice::Retained {
                kind: RetainedParentheses::Operand,
                mode: context.content_mode,
            };
        }
        let ignored_child =
            self.ignored_parentheses_child_with_comments(child, context.content_mode, &comments);
        if let Some(ignored) = ignored_child
            && (super::raw_tail::raw_expression_has_open_type_end(ignored, self.ast)
                || !trailing_binding.allows_relocation(None)
                    && context.tail_owner == TailOwner::ParentOperation
                || self.ignored_operand_owns_operation_head(ignored, context.position)
                // The branch operator shares its line with the opening pair.
                // Keep line-owning suppression inside the branch's lexical head.
                || context.is_jsx_conditional_branch()
                    && source_head_owns_suppression_line()
                // The alternate's own tail must stay inside the wrapper around its raw child.
                || matches!(context.position, ExpressionPosition::ConditionalAlternate)
                    && tail_end != 0
                || matches!(
                    context.position,
                    ExpressionPosition::Statement(_)
                        | ExpressionPosition::UnaryArgument(_)
                        | ExpressionPosition::MemberObject(_)
                        | ExpressionPosition::MemberAssignmentObject
                        | ExpressionPosition::CallCallee { .. }
                        | ExpressionPosition::NewCallee
                        | ExpressionPosition::ArrowBody
                        | ExpressionPosition::RestrictedArgument
                        | ExpressionPosition::YieldArgument
                        | ExpressionPosition::AwaitArgument
                )
                || context.expression_start == ExpressionStart::ArrowBody
                || self.for_initializer_span.is_some_and(|scope| {
                    self.opaque_initializer_needs_enclosure(self.ast.expr_data(ignored), scope)
                })
                || self
                    .expression_needs_parentheses(
                        self.ast.expr_data(child),
                        context.position,
                        ContentMode::Verbatim,
                    )
                    .is_none())
        {
            return SourceParenthesesChoice::Retained {
                kind: RetainedParentheses::Operand,
                mode: ContentMode::Verbatim,
            };
        }
        SourceParenthesesChoice::Content {
            mode: context.content_mode,
            ignored_child,
        }
    }

    pub(in crate::formatter) fn format_expression_with_leading_comments(
        &mut self,
        expression: Expr,
        head: NodeHead<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_expression_with_leading_comments_and_raw_end(expression, head, context, writer)
            .map(|output| output.pending)
    }

    fn statement_expression_content(
        &self,
        expression: Expr,
        context: ExpressionContext<'ast>,
    ) -> Option<ExpressionContent> {
        (context.content_mode == ContentMode::Formatted
            && expression.is_parenthesized_expression(self.ast))
        .then(|| self.expression_content_for_position(expression, context.position))
    }

    pub(in crate::formatter) fn format_statement_expression(
        &mut self,
        expression: Expr,
        head: NodeHead<'ast>,
        guard: Option<GuardPlacement>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        if head.comments.is_empty() {
            return self.format_expression_content_with_raw_end(expression, None, context, writer);
        }
        let prepared = self.statement_expression_content(expression, context);
        let binding = self.expression_head_binding(head.comments, expression);
        let resolved = ResolvedExpressionHead { head, binding };
        self.format_expression_head_enclosure_with_entry(
            expression,
            prepared,
            HeadEnclosure { resolved, guard },
            context,
            OrdinaryExpressionEntry,
            writer,
        )
    }

    pub(in crate::formatter) fn format_expression_with_leading_comments_and_raw_end(
        &mut self,
        expression: Expr,
        head: NodeHead<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let binding = self.expression_head_binding(head.comments, expression);
        self.format_expression_leading_prepared_with_raw_end(
            expression,
            None,
            ResolvedExpressionHead { head, binding },
            context,
            writer,
        )
    }

    pub(super) fn format_expression_leading_prepared(
        &mut self,
        expression: Expr,
        prepared: Option<ExpressionContent>,
        resolved: ResolvedExpressionHead<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_expression_leading_prepared_with_raw_end(
            expression, prepared, resolved, context, writer,
        )
        .map(|output| output.pending)
    }

    pub(super) fn format_expression_leading_prepared_with_raw_end(
        &mut self,
        expression: Expr,
        prepared: Option<ExpressionContent>,
        resolved: ResolvedExpressionHead<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.format_expression_leading_with_entry(
            expression,
            prepared,
            resolved,
            context,
            OrdinaryExpressionEntry,
            writer,
        )
    }

    pub(super) fn format_expression_leading_with_plan(
        &mut self,
        expression: Expr,
        prepared: Option<ExpressionContent>,
        resolved: ResolvedExpressionHead<'ast>,
        context: ExpressionContext<'ast>,
        plan: &PreparedExpressionPlan<'_, 'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.format_expression_leading_with_entry(
            expression,
            prepared,
            resolved,
            context,
            PlannedExpressionEntry(plan),
            writer,
        )
    }

    pub(super) fn format_expression_leading_with_entry<P: ExpressionEntry<'ast>>(
        &mut self,
        expression: Expr,
        mut prepared: Option<ExpressionContent>,
        resolved: ResolvedExpressionHead<'ast>,
        context: ExpressionContext<'ast>,
        entry: P,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        if !resolved.head.comments.is_empty()
            || matches!(resolved.binding, CommentBinding::SourceBound)
        {
            if prepared.is_none() && matches!(context.position, ExpressionPosition::Statement(_)) {
                prepared = self.statement_expression_content(expression, context);
            }
            return self.format_expression_head_enclosure_with_entry(
                expression,
                prepared,
                HeadEnclosure {
                    resolved,
                    guard: None,
                },
                context,
                entry,
                writer,
            );
        }
        // The body resolves any source pair it consumes in the current position.
        self.format_expression_content_with_entry(expression, prepared, context, entry, writer)
    }

    pub(super) fn expression_head_has_optional_jsx_frame(
        &self,
        has_comments: bool,
        data: impl FnOnce() -> ExprData,
        binding: CommentBinding,
        context: ExpressionContext<'ast>,
    ) -> bool {
        if !has_comments
            || context.content_mode != ContentMode::Formatted
            || !Self::jsx_expression_has_optional_frame(context)
        {
            return false;
        }
        // Put the conditional pair outside the head only when it will still
        // introduce the same JSX node in both layouts.
        let span = match data() {
            ExprData::JsxElement(node) => node.span(self.ast),
            ExprData::JsxFragment(node) => node.span(self.ast),
            _ => return false,
        };
        binding.allows_relocation(Some(span))
    }

    pub(super) fn format_optional_jsx_head_frame(
        &mut self,
        frame: OptionalJsxHeadFrame<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
        prefix: impl FnOnce(&mut Self, &mut Writer<'ast>) -> Result<(), FormatError>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let OptionalJsxHeadFrame {
            expression,
            content: prepared,
            head: ResolvedExpressionHead { head, binding },
        } = frame;
        let head = NodeHead {
            layout: CommentRunLayout::GroupedLeading(head.gap_end.unwrap_or(head.content_start)),
            gap_end: None,
            ..head
        };
        let source_tail = prepared
            .as_ref()
            .and_then(|content| content.parentheses)
            .and_then(|removed| removed.tail)
            .filter(|_| {
                context.source_tail_owner == SourceTailOwner::Enclosure
                    && context.tail_owner != TailOwner::ParentOperation
            });
        self.format_jsx_expression(context, None, writer, |formatter, writer| {
            prefix(formatter, writer)?;
            let tail = formatter.format_expression_leading_prepared(
                expression,
                prepared,
                ResolvedExpressionHead { head, binding },
                context.inside_parentheses(),
                writer,
            )?;
            let (tail, close_on_next_line) =
                formatter.format_parentheses_tail(context.source_parentheses_tail, tail, writer)?;
            if close_on_next_line {
                writer.hard_line();
            }
            let tail = if let Some(owner) = source_tail
                && tail.is_some()
            {
                if context.tail_boundary == TailBoundary::Separated {
                    writer.break_parent();
                }
                let tail = formatter.capture_expression_tail(owner.span, tail)?;
                formatter.format_expression_tail(tail, writer)?;
                None
            } else {
                tail
            };
            if context.tail_owner == TailOwner::ParentOperation
                || context.source_tail_owner == SourceTailOwner::Enclosure
            {
                Ok(tail)
            } else {
                formatter.format_expression_tail(tail, writer)?;
                Ok(None)
            }
        })
    }

    pub(in crate::formatter) fn expression_encloses_head(
        &self,
        expression: Expr,
        comments: &[Comment],
        context: ExpressionContext<'ast>,
    ) -> bool {
        let content = self.expression_content_for_position(expression, context.position);
        let binding = self.expression_head_binding(comments, expression);
        self.enclosed_head_target(content.data, binding, context)
            .is_some()
    }

    fn enclosed_head_target(
        &self,
        data: ExprData,
        binding: CommentBinding,
        context: ExpressionContext<'ast>,
    ) -> Option<Span> {
        let CommentBinding::BoundTo(target) = binding else {
            return None;
        };
        self.expression_is_parenthesized(data, context)
            .then_some(target)
    }

    #[cold]
    fn format_expression_head_enclosure_with_entry<P: ExpressionEntry<'ast>>(
        &mut self,
        expression: Expr,
        mut prepared: Option<ExpressionContent>,
        HeadEnclosure { resolved, guard }: HeadEnclosure<'ast>,
        mut context: ExpressionContext<'ast>,
        entry: P,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let _scope = self.shared_recursion_scope(expression)?;
        let ResolvedExpressionHead { head, binding } = resolved;
        if let Some(last) = head.comments.last() {
            // The caller can supply an interior prefix from removed openers.
            // Carry that ownership when the expression delegates its lexical head.
            context.claimed_head_end = context.claimed_head_end.max(last.span.end);
        }
        let binding = context.resolve_emitted_head_binding(&head, binding);
        if !head.comments.is_empty() {
            context.arrow_layout = context.arrow_layout.with_leading_comments();
        }

        if self.expression_head_has_optional_jsx_frame(
            !head.comments.is_empty(),
            || {
                prepared
                    .get_or_insert_with(|| self.expression_content(expression))
                    .data
            },
            binding,
            context,
        ) {
            return self
                .format_optional_jsx_head_frame(
                    OptionalJsxHeadFrame {
                        expression,
                        content: prepared,
                        head: ResolvedExpressionHead { head, binding },
                    },
                    context,
                    writer,
                    |_, _| Ok(()),
                )
                .map(ExpressionOutput::closed);
        }

        if context.parentheses_owner == ParenthesesOwner::Expression && !head.comments.is_empty() {
            let content = prepared.unwrap_or_else(|| self.expression_content(expression));
            if let Some(target) = self.enclosed_head_target(content.data, binding, context) {
                return self.format_enclosed_expression_head(
                    expression, content, head, target, context, writer,
                );
            }
            prepared = Some(content);
        }
        if !matches!(binding, CommentBinding::Unbound) {
            context.protected_head_start = Some(expression.span(self.ast).start);
        }
        if !head.comments.is_empty() {
            context.expression_start =
                self.format_expression_head(expression, head, binding, context, guard, writer)?;
        }
        self.format_expression_content_with_entry(expression, prepared, context, entry, writer)
    }

    #[cold]
    fn format_enclosed_expression_head(
        &mut self,
        expression: Expr,
        content: ExpressionContent,
        mut head: NodeHead<'ast>,
        target: Span,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        if context.expression_start.is_statement() {
            let prefix = self
                .statement_jsdoc_index(&head)
                .unwrap_or(head.comments.len());
            if prefix != 0 {
                self.format_head_prefix(&mut head, prefix, writer)?;
            }
            if head.comments.is_empty()
                && let ExprData::ParenthesizedExpression(source) = self.ast.expr_data(expression)
            {
                // Dropping the separator exposes this pair to the JSDoc.
                // Keep the same pair and layout that a reparse will see.
                if context.is_verbatim() {
                    return self.format_expression_content_with_raw_end(
                        expression,
                        Some(content),
                        context,
                        writer,
                    );
                }
                return self
                    .format_retained_parentheses(
                        source,
                        context,
                        RetainedParentheses::Commented,
                        writer,
                    )
                    .map(ExpressionOutput::closed);
            }
        }
        // A first-member target keeps its own lexical pair. Only the
        // whole expression can own the body of the enclosing pair.
        let owns_pair = target == expression.span(self.ast)
            || target == content.expression.span(self.ast)
            || content
                .parentheses
                .is_some_and(|removed| target == removed.source.outer);
        let pair = if owns_pair {
            PreparedPairHead::Lexical(head)
        } else {
            PreparedPairHead::Grammar(head)
        };
        self.format_parenthesized_expression_output(
            expression,
            Some(content),
            pair,
            context,
            writer,
        )
    }

    /// The caller owns the group. This pair always prints and encloses the operand's tail.
    pub(super) fn format_parenthesized_operand(
        &mut self,
        writer: &mut Writer<'ast>,
        operand: impl FnOnce(
            &mut Self,
            &mut Writer<'ast>,
        ) -> Result<Option<ExpressionTail<'ast>>, FormatError>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        writer.text("(");
        writer.indent(|writer| {
            writer.soft_line();
            let tail = operand(self, writer)?;
            self.format_operand_tail_on_source_lines(tail, writer)
        })?;
        writer.soft_line();
        writer.text(")");
        Ok(ExpressionOutput::closed(None))
    }

    pub(super) fn has_adjacent_comment(&self, end: u32) -> bool {
        self.split_source_comments_by_start(end)
            .1
            .first()
            .is_some_and(|comment| {
                self.source(Span::new(end, comment.span.start))
                    .chars()
                    .all(is_source_whitespace)
            })
    }

    pub(super) fn released_operand_head(
        &self,
        expression: Expr,
        context: ExpressionContext<'ast>,
    ) -> Result<Option<ReleasedExpressionHead<'ast>>, FormatError> {
        let span = expression.span(self.ast);
        if !self.source(span).starts_with('(') || !self.source_has_comment_in_range(span) {
            return Ok(None);
        }
        // Step inside this pair with its real grammar context. A nested
        // operand may keep its own source opener even after normalization.
        let Some((child, inner)) =
            self.expression_head_operand(self.ast.expr_data(expression), context)?
        else {
            return Ok(None);
        };
        self.relocatable_released_expression_head(
            child,
            &self.expression_content(child),
            inner,
            self.source_comments_in_range(span),
        )
    }

    #[inline]
    fn needs_operand_boundary(
        &self,
        expression: Expr,
        position: ExpressionPosition,
        owner: ParenthesesOwner,
        required: bool,
    ) -> bool {
        if required {
            if matches!(position, ExpressionPosition::ParenthesizedUnaryArgument) {
                return true;
            }
            if !position.is_operator_operand() {
                return false;
            }
        } else if !matches!(position, ExpressionPosition::TypeBinaryOperand)
            || owner != ParenthesesOwner::Expression
        {
            return false;
        }
        !self.ast.comments().is_empty() && self.may_release_operand_tail(expression)
    }

    #[cold]
    fn may_release_operand_tail(&self, expression: Expr) -> bool {
        // This is only a fast rejection. A nested list can insert a trailing
        // comma when it breaks, so both spellings must take the same path.
        // Only the operand's pending comments determine ownership.
        let span = expression.span(self.ast);
        self.source(span).ends_with(')')
            && self
                .split_source_comments_by_end(span.end)
                .0
                .last()
                .is_some_and(|last| {
                    span.start <= last.span.start
                        && self
                            .source(Span::new(last.span.end, span.end))
                            .chars()
                            .all(|c| matches!(c, ')' | ',') || is_source_whitespace(c))
                })
    }

    pub(in crate::formatter) fn operand_tail_needs_line(
        &self,
        tail: &ExpressionTail<'ast>,
    ) -> bool {
        tail.comments
            .last()
            .is_some_and(|last| last.kind == CommentKind::Line)
            || self.operand_tail_breaks_line(tail)
    }

    fn operand_tail_breaks_line(&self, tail: &ExpressionTail<'ast>) -> bool {
        tail.comments
            .last()
            .is_some_and(|last| self.source_line_breaks(tail.source_end, last.span.end) != 0)
    }

    /// The first source pair belongs to the operator when it frames comments.
    /// Only an independent operand pair can retain comments inside that frame.
    pub(super) fn unary_grammar_pair(
        &self,
        unary: UnaryExpression,
        content: &ExpressionContent,
    ) -> Option<Expr> {
        content.parentheses?;
        let outer = unary
            .argument(self.ast)
            .as_parenthesized_expression(self.ast)?;
        let inner = outer.expression(self.ast);
        if inner == content.expression {
            return None;
        }
        let body = self.unary_frame_body_context(content.data, ContentMode::Formatted);
        (body.parentheses_owner == ParenthesesOwner::Expression).then_some(inner)
    }

    /// The outer pair holds the comments. The operand's grammar inside
    /// that pair is the same for source comments and released comments.
    pub(super) fn unary_frame_body_context(
        &self,
        data: ExprData,
        mode: ContentMode,
    ) -> ExpressionContext<'ast> {
        // The opening parenthesis already separates adjacent + or - tokens.
        let position = ExpressionPosition::ParenthesizedUnaryArgument;
        let mut context = ExpressionContext::at(position)
            .with_content_mode(mode)
            .inside_parentheses();
        if self.expression_needs_parentheses(data, position, ContentMode::Formatted) == Some(true) {
            context.parentheses_owner = ParenthesesOwner::Expression;
        }
        context
    }

    /// Resolve the closing delimiter after the operand has handed back its
    /// actual tail. A retained pair owns every comment released inside it.
    #[cold]
    fn format_operand_parentheses<P: ExpressionEntry<'ast>>(
        &mut self,
        content: ExpressionContent,
        required: bool,
        context: ExpressionContext<'ast>,
        entry: P,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let data = content.data;
        // Determine grammar before recording the body. The outer comment
        // frame may already exist, or depend on the tail returned below.
        let deferred_frame = match context.position {
            ExpressionPosition::UnaryArgument(_) => {
                let body = self.unary_frame_body_context(data, context.content_mode);
                (body.parentheses_owner == ParenthesesOwner::Expression).then_some(body)
            }
            _ => None,
        };
        let mut inner = if required {
            deferred_frame.unwrap_or(context).inside_parentheses()
        } else {
            ExpressionContext {
                parentheses_owner: ParenthesesOwner::Parent,
                ..context
            }
        };
        let mut layout = OperandLayout::default();
        let (body, output) = writer.record_with_value(|writer| {
            self.format_expression_body(
                content,
                &mut inner,
                entry,
                false,
                required.then_some(&mut layout),
                writer,
            )
        })?;
        if !required
            && !output
                .pending
                .as_ref()
                .is_some_and(|tail| self.operand_tail_breaks_line(tail))
        {
            writer.write_fragment(body);
            return Ok(output);
        }
        if context.expression_start.needs_asi_guard() {
            writer.text(";");
        }
        let write_body = |writer: &mut Writer<'ast>| {
            layout.write(body, OperandIndent::Parent, writer);
        };
        let write_pair = |writer: &mut Writer<'ast>| {
            writer.text("(");
            layout.write(body, OperandIndent::Expression, writer);
            writer.text(")");
        };
        // A generated inner pair never borrows comments from its surrounding
        // frame. A source pair already present at this depth owns them.
        let retained = context.source_tail_owner == SourceTailOwner::Enclosure;
        let framed = matches!(
            context.position,
            ExpressionPosition::ParenthesizedUnaryArgument
        );
        let tail = match output.pending {
            Some(tail) if !framed || retained => tail,
            pending => {
                write_pair(writer);
                return Ok(ExpressionOutput::closed(pending));
            }
        };
        if deferred_frame.is_none() {
            return self.format_enclosed_operand_tail(tail, writer, write_body);
        }
        if !retained {
            return self.format_enclosed_operand_tail(tail, writer, write_pair);
        }
        writer.group(false, |writer| {
            self.format_parenthesized_operand(writer, |formatter, writer| {
                formatter.format_enclosed_operand_tail(tail, writer, write_body)?;
                Ok(None)
            })
        })
    }

    pub(super) fn format_enclosed_operand_tail(
        &mut self,
        tail: ExpressionTail<'ast>,
        writer: &mut Writer<'ast>,
        write_body: impl FnOnce(&mut Writer<'ast>),
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        writer.group(self.operand_tail_needs_line(&tail), |writer| {
            self.format_parenthesized_operand(writer, |_, writer| {
                write_body(writer);
                Ok(Some(tail))
            })
        })
    }

    fn format_expression_content_with_raw_end(
        &mut self,
        expression: Expr,
        prepared: Option<ExpressionContent>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.format_expression_content_with_entry(
            expression,
            prepared,
            context,
            OrdinaryExpressionEntry,
            writer,
        )
    }

    fn format_expression_content_with_entry<P: ExpressionEntry<'ast>>(
        &mut self,
        expression: Expr,
        prepared: Option<ExpressionContent>,
        mut context: ExpressionContext<'ast>,
        entry: P,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        if context.content_mode == ContentMode::Verbatim {
            if matches!(context.position, ExpressionPosition::ForInInitializer) {
                self.format_verbatim(expression.span(self.ast), writer)?;
                return Ok(ExpressionOutput::copied(
                    None,
                    Some(CopiedRawExpression { owner: expression }),
                ));
            }
            if let ExprData::ParenthesizedExpression(parenthesized) = self.ast.expr_data(expression)
                && self.can_format_verbatim_parentheses(parenthesized, context)
            {
                return self.format_source_parentheses_with_raw_end(
                    parenthesized,
                    prepared,
                    context,
                    OrdinaryExpressionEntry,
                    writer,
                );
            }
            let copied_raw_end =
                self.format_verbatim_expression_with_raw_end(expression, context, writer)?;
            return Ok(ExpressionOutput::copied(None, copied_raw_end));
        }
        let data = self.ast.expr_data(expression);
        if let ExprData::ParenthesizedExpression(parenthesized) = data {
            return self.format_source_parentheses_with_raw_end(
                parenthesized,
                prepared,
                context,
                entry,
                writer,
            );
        }
        let content = prepared.unwrap_or_else(|| ExpressionContent::bare(expression, data));
        let parenthesize = self.expression_is_parenthesized(content.data, context);
        if self.needs_operand_boundary(
            content.expression,
            context.position,
            context.parentheses_owner,
            parenthesize,
        ) {
            return self.format_operand_parentheses(content, parenthesize, context, entry, writer);
        }
        self.format_expression_body(content, &mut context, entry, parenthesize, None, writer)
    }

    /// A recording boundary enters here with the operand already resolved.
    /// Ordinary expressions write directly without collecting a layout.
    /// Each caller lends its own context so leaves need no additional copy.
    #[inline(always)]
    fn format_expression_body<P: ExpressionEntry<'ast>>(
        &mut self,
        content: ExpressionContent,
        context: &mut ExpressionContext<'ast>,
        entry: P,
        parenthesize: bool,
        layout: Option<&mut OperandLayout<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let expression = content.expression;
        let data = content.data;
        if let ExprData::SequenceExpression(sequence) = data {
            let _scope = self.shared_recursion_scope(sequence)?;
            return self.format_sequence_output(
                sequence,
                &[],
                *context,
                parenthesize,
                layout,
                writer,
            );
        }
        if parenthesize {
            context.punctuation_destination =
                crate::formatter::comments::PunctuationDestination::Local;
        }
        if parenthesize
            && (Self::for_head_grammar_pair_is_enclosed(data, context.position)
                || matches!(data, ExprData::JsxElement(_) | ExprData::JsxFragment(_))
                    && Self::jsx_grammar_pair_is_enclosed(context.position))
        {
            return self.format_parenthesized_expression_output(
                expression,
                Some(content),
                PreparedPairHead::Grammar(NodeHead {
                    comments: &[],
                    content_start: expression.span(self.ast).start,
                    layout: CommentRunLayout::Source,
                    gap_end: None,
                }),
                *context,
                writer,
            );
        }

        let write_guard = match context.expression_start {
            ExpressionStart::StatementPending => {
                parenthesize || self.formatted_expression_opening(data).needs_asi_guard()
            }
            ExpressionStart::StatementGuard => {
                parenthesize
                    || !matches!(
                        data,
                        ExprData::BinaryExpression(_)
                            | ExprData::LogicalExpression(_)
                            | ExprData::ConditionalExpression(_)
                    )
            }
            _ => false,
        };
        if write_guard {
            writer.text(";");
            context.expression_start = ExpressionStart::None;
        }
        if let Some(binary) = BinaryLike::from_data(data, self.ast) {
            let _scope = self.recursion_scope(expression)?;
            if let Some(layout) = layout {
                let mut continuation = None;
                let output = self.format_binary_output(
                    binary,
                    *context,
                    BinaryLayout::Split(&mut continuation),
                    writer,
                )?;
                if let Some(rest) = continuation {
                    *layout = OperandLayout::Split(rest);
                }
                return Ok(output);
            }
            if parenthesize
                && Self::binary_grammar_pair_can_enclose(context.position)
                && !context.is_computed_member_receiver()
            {
                return writer.group(false, |writer| {
                    self.format_parenthesized_operand(writer, |formatter, writer| {
                        formatter.format_binary_enclosed(binary, writer)
                    })
                });
            }
            if parenthesize {
                writer.text("(");
                context.expression_start = ExpressionStart::None;
            }
            let output =
                self.format_binary_output(binary, *context, BinaryLayout::Grouped, writer)?;
            if parenthesize {
                writer.text(")");
                return Ok(ExpressionOutput::closed(output.pending));
            }
            return Ok(output);
        }
        if let ExprData::ConditionalExpression(conditional) = data
            && parenthesize
            && Self::conditional_grammar_pair_is_enclosed(*context)
        {
            let _scope = self.recursion_scope(conditional)?;
            return self
                .format_conditional_enclosed(conditional, *context, writer)
                .map(ExpressionOutput::closed);
        }
        if let ExprData::ConditionalExpression(conditional) = data
            && Self::conditional_test_pair_is_enclosed(data, context.position)
        {
            let _scope = self.recursion_scope(conditional)?;
            return writer.group(self.options.experimental_ternaries, |writer| {
                self.format_parenthesized_operand(writer, |formatter, writer| {
                    formatter.format_conditional(
                        conditional,
                        context
                            .with_expression_start(ExpressionStart::None)
                            .with_operand_indent(OperandIndent::Parent),
                        writer,
                    )
                })
            });
        }
        if parenthesize {
            writer.text("(");
            context.expression_start = ExpressionStart::None;
        }
        // Only a closing pair needs to consume the child's pending comments.
        let mut pending = None;
        match data {
            ExprData::IdentifierReference(node) => {
                writer.text(self.ast.get_utf8(node.name(self.ast)))
            }
            ExprData::BooleanLiteral(node) => writer.text(if node.value(self.ast) {
                "true"
            } else {
                "false"
            }),
            ExprData::NullLiteral(_) => writer.text("null"),
            ExprData::StringLiteral(node) => {
                self.format_string_literal(node, StringContext::Expression, writer);
            }
            ExprData::NumericLiteral(node) => {
                let text = self.numeric_literal_text(node);
                // A decimal integer next to a member dot would absorb that dot.
                // Keep the lexical separator when grouping cannot be introduced.
                let decimal_point = !parenthesize
                    && context.member_suffix == super::MemberReceiverSuffix::Static
                    && !matches!(
                        context.position,
                        ExpressionPosition::MemberObject(super::AccessKind::Optional)
                    )
                    && text.bytes().all(|b| b.is_ascii_digit() || b == b'_');
                writer.text(text);
                if decimal_point {
                    writer.text(".");
                }
            }
            ExprData::BigIntLiteral(node) => self.format_bigint_literal(node, writer),
            ExprData::RegExpLiteral(node) => self.format_regexp_literal(node, writer),
            ExprData::Super(_) => writer.text("super"),
            ExprData::PrivateIdentifier(identifier) => {
                writer.text("#");
                writer.text(self.ast.get_utf8(identifier.name(self.ast)));
            }
            ExprData::ThisExpression(_) => writer.text("this"),
            ExprData::MetaProperty(node) => self.format_meta_property(node, writer)?,
            _ => {
                let output = self.format_recursive_expression_data(
                    expression,
                    data,
                    *context,
                    parenthesize,
                    entry,
                    writer,
                );
                if !parenthesize {
                    return output;
                }
                pending = output?.pending;
            }
        }
        if parenthesize {
            let (tail, close_on_next_line) =
                self.format_parentheses_tail(context.source_parentheses_tail, pending, writer)?;
            if close_on_next_line {
                writer.hard_line();
            }
            writer.text(")");
            pending = tail;
        }
        Ok(ExpressionOutput::closed(pending))
    }

    fn format_head_prefix(
        &self,
        head: &mut NodeHead<'ast>,
        index: usize,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let (prefix, protected) = head.comments.split_at(index);
        if let Some(&last) = prefix.last() {
            self.format_comment_run(prefix, head.layout, writer)?;
            let end = protected
                .first()
                .map_or(head.content_start, |comment| comment.span.start);
            self.comment_gap_after(last, end, writer);
        }
        head.comments = protected;
        Ok(())
    }

    pub(super) fn format_expression_head(
        &self,
        expression: Expr,
        mut head: NodeHead<'ast>,
        binding: CommentBinding,
        context: ExpressionContext<'ast>,
        guard: Option<GuardPlacement>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionStart, FormatError> {
        let binding = context.resolve_emitted_head_binding(&head, binding);
        let mut context = context;
        let before = context
            .expression_start
            .resolve_head_guard(self, &head, guard);
        let inline_source = || {
            context.is_verbatim()
                && head.layout.is_source()
                && head.comments.last().is_some_and(|comment| {
                    comment.kind == CommentKind::Block
                        && self.line_breaks(comment.span.end, head.content_start) == 0
                })
        };
        if context.expression_start.needs_statement_guard()
            && (before.is_some() || inline_source())
            && let Some(guard) = context.expression_start.guard_for_head(|| {
                Ok(context.expression_start == ExpressionStart::StatementGuard
                    || self.expression_needs_asi_guard(expression, context)?)
            })?
        {
            if let Some(index) = before {
                self.format_head_prefix(&mut head, index, writer)?;
                let first = head.comments[0];
                guard.write_statement_guard(writer);
                // A directive barrier is a separate empty statement.
                if !guard.needs_asi_guard() && self.layout_line_starts_line(first.span.start) {
                    writer.hard_line();
                }
                context.expression_start = ExpressionStart::StatementGuarded;
            } else {
                head.gap_end = None;
            }
        }
        let join_function_head = context.content_mode == ContentMode::Formatted
            && matches!(self.ast.expr_data(expression), ExprData::Function(_))
            && matches!(head.layout, CommentRunLayout::Source)
            && head.gap_end == Some(expression.span(self.ast).start)
            && head.comments.last().is_some_and(|comment| {
                self.line_breaks(comment.span.start, comment.span.end) == 0
                    && self.line_breaks(comment.span.end, expression.span(self.ast).start) == 1
            })
            && head.comments.iter().all(|comment| {
                comment.kind == CommentKind::Block && !self.has_suppression_in(comment.span)
            });
        let mut head = self.canonical_head_gap(expression, head, binding, context);
        if join_function_head
            && matches!(head.layout, CommentRunLayout::Source)
            && head.gap_end == Some(expression.span(self.ast).start)
        {
            // The function owns its final head gap, while the packet keeps its
            // original internal layout and any protected annotation binding.
            head.gap_end = None;
            let start = self.format_node_head(head, context.expression_start, writer)?;
            writer.space();
            return Ok(start);
        }
        self.format_node_head(head, context.expression_start, writer)
    }

    /// A direct projected owner has no remaining lexical edge or generated frame.
    pub(super) fn prepare_head_destination(
        &self,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
        projected: bool,
        enclosing: Expr,
        enclosing_context: ExpressionContext<'ast>,
    ) -> Result<Option<&'ast PreparedHeadDestination>, FormatError> {
        if context.content_mode != ContentMode::Formatted
            || content.parentheses.is_some()
            || enclosing.span(self.ast).start != content.expression.span(self.ast).start
            || self.expression_is_parenthesized(content.data, context)
        {
            return Ok(None);
        }
        let source_pair = if let ExprData::ParenthesizedExpression(pair) = content.data {
            Some(PreparedSourcePair {
                choice: self.source_parentheses_choice_uncached(pair, context),
                verbatim_removable: false,
            })
        } else if projected
            && matches!(
                self.expression_head_step(content.data, context)?,
                super::ExpressionHeadStep::Leaf
            )
        {
            None
        } else {
            return Ok(None);
        };
        let (expression, context) = if source_pair.is_some() {
            (content.expression, context)
        } else {
            (enclosing, enclosing_context)
        };
        Ok(Some(self.allocator.alloc(PreparedHeadDestination {
            expression,
            context: HeadDestinationContext::new(context, self.for_initializer_span),
            token_target: content.expression.span(self.ast),
            source_pair,
        })))
    }

    fn head_destination_matches(
        &self,
        owner: &PreparedHeadDestination,
        context: ExpressionContext<'ast>,
    ) -> bool {
        owner.context == HeadDestinationContext::new(context, self.for_initializer_span)
    }

    /// Only the real complete head applies its independent prepared gap permission.
    pub(super) fn canonical_head_gap(
        &self,
        expression: Expr,
        head: NodeHead<'ast>,
        binding: CommentBinding,
        context: ExpressionContext<'ast>,
    ) -> NodeHead<'ast> {
        if context.content_mode == ContentMode::Formatted
            && let Some(gap) = context.head_placement.gaps
        {
            let source_adjacent = context.head_placement.destination.is_some_and(|owner| {
                owner.keeps_source_token()
                    && owner.expression == expression
                    && self.head_destination_matches(owner, context)
                    && !matches!(binding, CommentBinding::BoundTo(target)
                        if target != owner.token_target)
                    && !self.expression_is_parenthesized(self.ast.expr_data(expression), context)
            });
            gap.apply(head, binding, source_adjacent)
        } else {
            head
        }
    }

    pub(in crate::formatter) fn format_node_head(
        &self,
        head: NodeHead<'ast>,
        start: ExpressionStart,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionStart, FormatError> {
        if head.comments.is_empty() {
            return Ok(start);
        }
        self.format_comment_run(head.comments, head.layout, writer)?;
        if let Some(end) = head.gap_end
            && let Some(last) = head.comments.last()
        {
            if let CommentRunLayout::SourceProjected(source_end) = head.layout
                && last.span.end <= source_end
                && source_end < end
                && self.next_line_is_empty(source_end, end)
            {
                // The closing source tokens precede the following statement gap.
                // Apply that gap after the relocated leading packet, once.
                LineConstraint::NewLine(2).write(writer, FlatSeparator::Space, |_| {});
            } else {
                self.comment_gap_after(*last, end, writer);
            }
        }
        Ok(start)
    }

    fn format_source_parentheses_with_raw_end<P: ExpressionEntry<'ast>>(
        &mut self,
        parenthesized: ParenthesizedExpression,
        prepared: Option<ExpressionContent>,
        mut context: ExpressionContext<'ast>,
        entry: P,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let _scope = self.recursion_scope(parenthesized)?;
        let span = parenthesized.span(self.ast);
        if let Some(frame) = entry.plan().and_then(|plan| match plan {
            PreparedExpressionPlan::Annotation(frame)
                if frame.matches_owner(parenthesized, context, self.for_initializer_span) =>
            {
                Some(*frame)
            }
            _ => None,
        }) {
            return self
                .format_prepared_annotation_parentheses(frame, context, writer)
                .map(ExpressionOutput::closed);
        }

        let choice = self.source_parentheses_choice(parenthesized, context);
        let ignored_child = match choice {
            SourceParenthesesChoice::Verbatim => {
                // The copied range already supplies the outer pair.
                let copied_raw_end = self.format_verbatim_expression_with_raw_end(
                    Expr::ParenthesizedExpression(parenthesized),
                    context.with_content_mode(ContentMode::Verbatim),
                    writer,
                )?;
                return Ok(ExpressionOutput::copied(None, copied_raw_end));
            }
            SourceParenthesesChoice::Retained { kind, mode } => {
                return self
                    .format_retained_parentheses(
                        parenthesized,
                        context.with_content_mode(mode),
                        kind,
                        writer,
                    )
                    .map(ExpressionOutput::closed);
            }
            SourceParenthesesChoice::Content {
                mode,
                ignored_child,
            } => {
                context.content_mode = mode;
                ignored_child
            }
        };
        let content = prepared.unwrap_or_else(|| {
            self.parenthesized_content_for_position(parenthesized, context.position)
        });
        let (inner, mode) = match self.source_content_opening(&content, ignored_child, context) {
            SourceContentOpening::Grammar(boundary) => {
                return self
                    .format_protected_grammar_parentheses(boundary, content, context, writer)
                    .map(ExpressionOutput::closed);
            }
            SourceContentOpening::Annotation => {
                return self
                    .format_retained_parentheses(
                        parenthesized,
                        context,
                        RetainedParentheses::Annotation,
                        writer,
                    )
                    .map(ExpressionOutput::closed);
            }
            SourceContentOpening::Operand(inner, mode) => (inner, mode),
        };
        if mode == ContentMode::Formatted
            && !self.ast.comments().is_empty()
            && context.position.is_operator_operand()
            && let Some(removed) = content.parentheses
            && self.source(removed.source.inner).starts_with('(')
            && !removed.head.has_comments
            && self.expression_is_parenthesized(content.data, context)
            && self.released_operand_head(inner, context)?.is_some()
        {
            return self
                .format_protected_grammar_parentheses(removed.source, content, context, writer)
                .map(ExpressionOutput::closed);
        }
        if context.protected_head_start == Some(span.start) {
            context.protected_head_start = ignored_child
                .is_none()
                .then_some(content.expression.span(self.ast).start);
        }
        let inner_span = inner.span(self.ast);
        let head_span = Span::new(span.start, inner_span.start);
        let has_source_head = content
            .parentheses
            .is_some_and(|removed| removed.head.has_comments);
        let binding = content
            .parentheses
            .map_or(CommentBinding::SourceBound, |removed| removed.head.binding);
        let layout = if matches!(context.position, ExpressionPosition::Statement(_)) {
            CommentRunLayout::Source
        } else if has_source_head
            && mode == ContentMode::Formatted
            && ignored_child.is_none()
            && let Some(layout) =
                self.released_conditional_branch_head_layout(context, binding, head_span)
        {
            layout
        } else if matches!(content.data, ExprData::SequenceExpression(_))
            && context.content_mode == ContentMode::Formatted
            && ignored_child.is_none()
        {
            CommentRunLayout::GroupedLeading(inner_span.start)
        } else {
            CommentRunLayout::Leading(inner_span.start)
        };
        let leading = if ignored_child.is_some() || has_source_head {
            self.comments.claim_between(head_span)?
        } else {
            &[]
        };
        // A removed outer pair hands the document's last delimiter to the
        // printed value. A generated or verbatim pair still owns its close.
        let owns_source_tail = context.source_tail_owner == SourceTailOwner::Enclosure
            && matches!(
                content.data,
                ExprData::SequenceExpression(_) | ExprData::AssignmentExpression(_)
            );
        if ignored_child.is_none()
            && owns_source_tail
            && self.expression_is_parenthesized(content.data, context)
        {
            context.source_parentheses_tail = content.parentheses.and_then(|removed| removed.tail);
        }
        let mut output = {
            self.format_source_content_with_entry(
                inner,
                entry,
                ResolvedExpressionHead {
                    head: NodeHead {
                        comments: leading,
                        content_start: inner_span.start,
                        layout,
                        gap_end: matches!(context.position, ExpressionPosition::Statement(_))
                            .then_some(inner_span.start),
                    },
                    binding,
                },
                context.with_content_mode(mode),
                writer,
            )
        }?;
        let released = if ignored_child.is_some() {
            Some(Span::new(inner_span.end, span.end))
        } else {
            content
                .parentheses
                .and_then(|removed| removed.tail)
                .map(|tail| tail.span)
        };
        if let Some(span) = released {
            output.pending =
                self.capture_released_parentheses_tail(span, output.pending, context.position)?;
        }
        Ok(output)
    }

    fn format_source_content_with_entry<P: ExpressionEntry<'ast>>(
        &mut self,
        expression: Expr,
        entry: P,
        resolved: ResolvedExpressionHead<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        match entry.plan() {
            None => self.format_expression_leading_prepared_with_raw_end(
                expression, None, resolved, context, writer,
            ),
            Some(plan) => self.format_expression_leading_with_plan(
                expression, None, resolved, context, plan, writer,
            ),
        }
    }

    pub(super) fn prepare_annotation_parentheses(
        &self,
        parenthesized: ParenthesizedExpression,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> Option<PreparedAnnotationParentheses> {
        if context.content_mode != ContentMode::Formatted
            || content.expression != Expr::ParenthesizedExpression(parenthesized)
            || content.parentheses.is_some()
        {
            return None;
        }
        let kind = match self.source_parentheses_choice(parenthesized, context) {
            SourceParenthesesChoice::Retained {
                kind: RetainedParentheses::Commented,
                mode: ContentMode::Formatted,
            } => RetainedParentheses::Commented,
            SourceParenthesesChoice::Content {
                mode: ContentMode::Formatted,
                ignored_child: None,
            } if matches!(
                self.source_content_opening(content, None, context),
                SourceContentOpening::Annotation
            ) =>
            {
                RetainedParentheses::Annotation
            }
            _ => return None,
        };
        Some(self.prepare_annotation_parentheses_body(parenthesized, context, kind))
    }

    fn retained_parentheses_hug(
        &self,
        data: ExprData,
        boundary: SourceParentheses,
        kind: RetainedParentheses,
    ) -> bool {
        let empty = match data {
            ExprData::ArrayExpression(array) => array.elements(self.ast).is_empty(),
            ExprData::ObjectExpression(object) => object.properties(self.ast).is_empty(),
            _ => {
                // A commented pair can use the same layout as generated grammar parentheses.
                return matches!(kind, RetainedParentheses::Commented)
                    && self.parenthesis_edges_are_uncommented(boundary)
                    && !self.is_jsdoc_cast_start(boundary.outer.start)
                    && self.annotation_body_has_own_indent(data);
            }
        };
        if empty {
            !self.source_has_comment_in_range(boundary.outer)
        } else {
            self.parenthesis_edges_are_uncommented(boundary)
        }
    }

    fn parenthesis_edges_are_uncommented(&self, boundary: SourceParentheses) -> bool {
        !self.source_has_comment_in_range(Span::new(boundary.outer.start, boundary.inner.start))
            && !self.source_has_comment_in_range(Span::new(boundary.inner.end, boundary.outer.end))
    }

    /// Function and class bodies supply their own breaks, including when the
    /// body belongs to an assignment value, a chain receiver, or a final argument.
    fn annotation_body_has_own_indent(&self, mut data: ExprData) -> bool {
        loop {
            let child = match data {
                ExprData::Function(_)
                | ExprData::ArrowFunctionExpression(_)
                | ExprData::Class(_) => {
                    return true;
                }
                ExprData::AssignmentExpression(node) => node.right(self.ast),
                ExprData::ChainExpression(node) => node.expression(self.ast),
                ExprData::MemberExpression(node) => node.object(self.ast),
                ExprData::CallExpression(node) => {
                    if self.annotation_final_argument_has_own_indent(node.arguments(self.ast)) {
                        return true;
                    }
                    node.callee(self.ast)
                }
                ExprData::NewExpression(node) => {
                    if self.annotation_final_argument_has_own_indent(node.arguments(self.ast)) {
                        return true;
                    }
                    node.callee(self.ast)
                }
                _ => return false,
            };
            data = self.expression_data(child);
        }
    }

    fn annotation_final_argument_has_own_indent(&self, arguments: SubRange<Argument>) -> bool {
        arguments.last().is_some_and(|argument| {
            let argument = self.ast.get_node_in_sub_range(argument);
            matches!(self.ast.argument_data(argument), ArgumentData::Expr(expression)
                if matches!(self.expression_data(expression),
                    ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) | ExprData::Class(_)))
        })
    }

    fn prepare_annotation_parentheses_body(
        &self,
        parenthesized: ParenthesizedExpression,
        context: ExpressionContext<'ast>,
        kind: RetainedParentheses,
    ) -> PreparedAnnotationParentheses {
        let span = parenthesized.span(self.ast);
        let content = self.expression_content(parenthesized.expression(self.ast));
        let inner = content.expression;
        let inner_span = inner.span(self.ast);
        let boundary = SourceParentheses {
            outer: span,
            inner: inner_span,
            inner_target: ParenthesisInner::Expression(inner),
        };
        let hug = self.retained_parentheses_hug(content.data, boundary, kind);
        PreparedAnnotationParentheses {
            parenthesized,
            context: HeadDestinationContext::new(context, self.for_initializer_span),
            boundary,
            // This real frame owns the removed child's head and tail packets.
            body: ExpressionContent {
                expression: inner,
                data: content.data,
                parentheses: None,
            },
            hug,
            head_destination: self
                .prepare_retained_head_destination(boundary, ContentMode::Formatted),
        }
    }

    fn format_prepared_annotation_parentheses(
        &mut self,
        frame: &PreparedAnnotationParentheses,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_retained_source_parentheses_with_head_destination(
            RetainedSourceParentheses {
                boundary: frame.boundary,
                kind: RetainedParentheses::Annotation,
                hug: frame.hug,
                leading_mode: None,
            },
            context,
            Some(frame.head_destination),
            writer,
            |formatter, context, writer| {
                formatter.format_expression_prepared(
                    frame.body.expression,
                    Some(ExpressionContent {
                        expression: frame.body.expression,
                        data: frame.body.data,
                        parentheses: None,
                    }),
                    context,
                    writer,
                )
            },
        )
    }

    fn format_retained_parentheses(
        &mut self,
        parenthesized: ParenthesizedExpression,
        context: ExpressionContext<'ast>,
        kind: RetainedParentheses,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        if matches!(
            kind,
            RetainedParentheses::Annotation | RetainedParentheses::Commented
        ) && context.content_mode == ContentMode::Formatted
        {
            let frame = self.prepare_annotation_parentheses_body(parenthesized, context, kind);
            return self.format_prepared_annotation_parentheses(&frame, context, writer);
        }
        let span = parenthesized.span(self.ast);
        let child = parenthesized.expression(self.ast);
        let (inner, data) = if context.is_verbatim() {
            (child, self.ast.expr_data(child))
        } else {
            let content = self.expression_content(child);
            (content.expression, content.data)
        };
        let boundary = SourceParentheses {
            outer: span,
            inner: inner.span(self.ast),
            inner_target: ParenthesisInner::Expression(inner),
        };
        self.format_retained_source_parentheses(
            RetainedSourceParentheses {
                boundary,
                kind,
                hug: self.retained_parentheses_hug(data, boundary, kind),
                leading_mode: None,
            },
            context,
            writer,
            |formatter, context, writer| formatter.format_expression(inner, context, writer),
        )
    }

    pub(super) fn format_retained_target_parentheses(
        &mut self,
        boundary: SourceParentheses,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
        content: impl FnOnce(
            &mut Self,
            ExpressionContext<'ast>,
            &mut Writer<'ast>,
        ) -> Result<Option<ExpressionTail<'ast>>, FormatError>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let kind = RetainedParentheses::Annotation;
        self.format_retained_source_parentheses(
            RetainedSourceParentheses {
                boundary,
                kind,
                hug: false,
                leading_mode: None,
            },
            context,
            writer,
            content,
        )
    }

    fn format_retained_source_parentheses(
        &mut self,
        source: RetainedSourceParentheses,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
        content: impl FnOnce(
            &mut Self,
            ExpressionContext<'ast>,
            &mut Writer<'ast>,
        ) -> Result<Option<ExpressionTail<'ast>>, FormatError>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_retained_source_parentheses_with_head_destination(
            source, context, None, writer, content,
        )
    }

    fn prepare_retained_head_destination(
        &self,
        boundary: SourceParentheses,
        mode: ContentMode,
    ) -> RetainedHeadDestination {
        if mode == ContentMode::Formatted
            && let ParenthesisInner::Expression(expression) = boundary.inner_target
            && let ExprData::SequenceExpression(sequence) = self.ast.expr_data(expression)
            && let Some(head) = self.prepare_enclosed_sequence_head(sequence)
        {
            return RetainedHeadDestination::Sequence(head);
        }
        RetainedHeadDestination::Source
    }

    fn format_retained_source_parentheses_with_head_destination(
        &mut self,
        source: RetainedSourceParentheses,
        context: ExpressionContext<'ast>,
        head_destination: Option<RetainedHeadDestination>,
        writer: &mut Writer<'ast>,
        content: impl FnOnce(
            &mut Self,
            ExpressionContext<'ast>,
            &mut Writer<'ast>,
        ) -> Result<Option<ExpressionTail<'ast>>, FormatError>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let RetainedSourceParentheses {
            boundary,
            kind,
            hug,
            leading_mode,
        } = source;
        let span = boundary.outer;
        let inner_span = boundary.inner;
        let source_comments = self.source_parentheses_comments(boundary);
        let mode = if context.content_mode == ContentMode::Verbatim {
            ContentMode::Verbatim
        } else {
            leading_mode.unwrap_or_else(|| self.content_mode(source_comments.head))
        };
        let head_destination = if mode == ContentMode::Formatted {
            head_destination
                .unwrap_or_else(|| self.prepare_retained_head_destination(boundary, mode))
        } else {
            RetainedHeadDestination::Source
        };
        let sequence_head = match head_destination {
            RetainedHeadDestination::Sequence(head) => Some(head),
            RetainedHeadDestination::Source => None,
        };
        let mut head_end = sequence_head.map_or(inner_span.start, |head| head.content_start());
        if sequence_head.is_none()
            && matches!(kind, RetainedParentheses::Annotation)
            && mode == ContentMode::Formatted
            && let ParenthesisInner::Expression(expression) = boundary.inner_target
            && let Some(released) = self.released_operand_head(expression, context)?
        {
            head_end = released.content_start;
        }
        let source_leading = if head_end != inner_span.start {
            self.source_comments_in_range(Span::new(span.start, head_end))
        } else {
            source_comments.head
        };
        let leading = self.comments.between(Span::new(span.start, head_end))?;
        let trailing = source_comments.tail;
        let first = source_leading
            .first()
            .map_or(inner_span.start, |comment| comment.span.start);
        let binding = self
            .source_parentheses_head(source_leading, boundary)
            .binding;
        let protected_head_start = (!source_leading.is_empty()
            && !matches!(binding, CommentBinding::Unbound))
        .then_some(inner_span.start);
        // Preserve the line boundary between a statement's exterior
        // comments and a bound head inside a retained opening.
        let opening = if !matches!(kind, RetainedParentheses::FunctionReceiver)
            && (leading_mode.is_some()
                || matches!(binding, CommentBinding::SourceBound)
                || matches!(context.position, ExpressionPosition::Statement(_))
                    && context.claimed_head_end != 0
                    && protected_head_start.is_some())
        {
            self.source_line_constraint(span.start + 1, first)
        } else {
            self.child_opening_constraint(Span::new(span.start + 1, inner_span.start))
        };
        let last = trailing
            .last()
            .map_or(inner_span.end, |comment| comment.span.end);
        let closing = if context
            .ignored_parentheses_closing
            .is_some_and(|owner| owner.start <= last && span.end <= owner.end)
        {
            // The retained delimiter separates an ignored operand from exterior
            // packets. Its physical line must not change their attachment.
            self.source_line_constraint(last, span.end - 1)
        } else {
            LineConstraint::Unconstrained
        };
        let annotation = matches!(kind, RetainedParentheses::Annotation);
        let leading_layout = if annotation {
            head_destination.layout(head_end)
        } else {
            CommentRunLayout::GroupedLeading(head_end)
        };
        if context.expression_start.needs_asi_guard() {
            writer.text(";");
        }
        let hug = hug
            && !matches!(opening, LineConstraint::NewLine(_))
            && !matches!(closing, LineConstraint::NewLine(_));
        let operand_indent = match boundary.inner_target {
            ParenthesisInner::Expression(expression) => match self.ast.expr_data(expression) {
                data if Self::conditional_test_pair_is_enclosed(data, context.position) => {
                    OperandIndent::Parent
                }
                ExprData::BinaryExpression(_)
                | ExprData::LogicalExpression(_)
                | ExprData::ParenthesizedExpression(_)
                    if (context.operand_indent == OperandIndent::Parent
                        || matches!(kind, RetainedParentheses::Operand)
                            && !trailing.is_empty()
                            && context.position.is_operator_operand()
                        || matches!(kind, RetainedParentheses::Annotation)) =>
                {
                    OperandIndent::Parent
                }
                _ => OperandIndent::Expression,
            },
            _ => OperandIndent::Expression,
        };
        let write_contents = |formatter: &mut Self, writer: &mut Writer<'ast>, operand_indent| {
            let position = match boundary.inner_target {
                ParenthesisInner::Expression(expression) => {
                    formatter.angle_operand_parentheses_position(expression, None, context.position)
                }
                ParenthesisInner::SourcePair | ParenthesisInner::Unresolved => {
                    ExpressionPosition::Nested
                }
            };
            let mut inner_context = if matches!(kind, RetainedParentheses::FunctionReceiver) {
                context.inside_parentheses()
            } else {
                match (mode, context.position) {
                    (ContentMode::Verbatim, ExpressionPosition::UnaryArgument(_)) => {
                        ExpressionContext::at(ExpressionPosition::ParenthesizedUnaryArgument)
                    }
                    (
                        _,
                        position @ (ExpressionPosition::MemberAssignmentObject
                        | ExpressionPosition::AssignmentTarget
                        | ExpressionPosition::UpdateArgument),
                    ) => ExpressionContext::at(position).inside_parentheses(),
                    _ => ExpressionContext::at(position).inside_parentheses(),
                }
            }
            .with_content_mode(mode)
            .with_operand_indent(operand_indent)
            .with_tail_owner(context.tail_owner);
            inner_context.member_chain_layout = context.member_chain_layout;
            if context.member_chain_layout == super::MemberChainLayout::Local {
                inner_context.member_layout = context.member_layout;
            }
            inner_context.protected_head_start = protected_head_start;
            inner_context.ignored_parentheses_closing = context.ignored_parentheses_closing;
            if let Some(head) = sequence_head {
                inner_context.head_comments = super::HeadComments::ClaimedSequence(head.owner());
            }
            let write_body = |formatter: &mut Self, writer: &mut Writer<'ast>| {
                formatter.comments.claim(leading)?;
                formatter.format_comment_run(leading, leading_layout, writer)?;
                content(formatter, inner_context, writer)
            };
            let tail = write_body(formatter, writer)?;
            if matches!(context.position, ExpressionPosition::ConditionalAlternate)
                || (matches!(boundary.inner_target,
                        ParenthesisInner::Expression(expression)
                        if matches!(formatter.ast.expr_data(expression), ExprData::ConditionalExpression(_)))
                    && Self::conditional_tail_needs_enclosure(context))
            {
                let tail =
                    formatter.capture_expression_tail(Span::new(inner_span.end, span.end), tail)?;
                return formatter.format_expression_tail_with_layout(
                    tail,
                    CommentRunLayout::SourceLineTail,
                    writer,
                );
            }
            let tail =
                formatter.capture_expression_tail(Span::new(inner_span.end, span.end), tail)?;
            if matches!(context.position, ExpressionPosition::ArrowBody) {
                formatter.format_expression_tail_with_layout(
                    tail,
                    CommentRunLayout::EnclosedTail,
                    writer,
                )
            } else {
                formatter.format_operand_tail_on_source_lines(tail, writer)
            }
        };
        let write = |writer: &mut Writer<'ast>| {
            writer.text("(");
            if hug {
                write_contents(self, writer, OperandIndent::Expression)?;
            } else {
                writer.indent(|writer| {
                    opening.write_breakable(writer, FlatSeparator::Empty);
                    write_contents(self, writer, operand_indent)
                })?;
                if trailing
                    .last()
                    .is_some_and(|&comment| self.comment_ends_line(comment))
                {
                    writer.hard_line();
                } else {
                    // An inline cast leaves continuation breaks to its content.
                    // Only the closing constraint moves its lexical delimiter.
                    closing.write(writer, FlatSeparator::Empty, |writer| {
                        writer.soft_line();
                    });
                }
            }
            writer.text(")");
            Ok(None)
        };
        if matches!(kind, RetainedParentheses::FunctionReceiver) {
            write(writer)
        } else {
            writer.group(false, write)
        }
    }

    pub(in crate::formatter) fn expression_head_binding(
        &self,
        comments: &[Comment],
        expression: Expr,
    ) -> CommentBinding {
        if comments.is_empty() {
            return CommentBinding::Unbound;
        }
        self.prepare_expression_source_head(comments, expression)
            .binding
    }

    /// A source pair already binds JSDoc independently of its line. Elsewhere
    /// starting a new line can attach documentation to a previously bare value.
    pub(super) fn expression_head_can_start_line(
        &self,
        comments: &[Comment],
        expression: Expr,
    ) -> bool {
        match self.expression_head_binding(comments, expression) {
            CommentBinding::Unbound => true,
            CommentBinding::SourceBound => false,
            CommentBinding::BoundTo(target) => matches!(
                self.source_expression_head(self.ast.expr_data(expression)),
                ExprData::ParenthesizedExpression(pair) if pair.span(self.ast).start == target.start
            ),
        }
    }

    /// Prepare lexical attachment and source-line protection independently.
    pub(super) fn prepare_expression_source_head(
        &self,
        comments: &[Comment],
        expression: Expr,
    ) -> SourceParenthesesHead {
        let span = expression.span(self.ast);
        self.source_parentheses_head(
            comments,
            SourceParentheses {
                outer: span,
                inner: span,
                inner_target: ParenthesisInner::Expression(expression),
            },
        )
    }

    pub(super) fn prospective_expression_head_binding(
        &self,
        comments: &[Comment],
        expression: Expr,
        binding: CommentBinding,
    ) -> CommentBinding {
        if !comments.is_empty() && matches!(binding, CommentBinding::BoundTo(_)) {
            binding.combine(self.expression_head_binding(comments, expression))
        } else {
            binding
        }
    }

    /// Discover a removed source packet that precedes the complete emitted head.
    /// The original expression renderer retains ownership of the borrowed packet.
    pub(super) fn exposed_expression_head(
        &self,
        expression: Expr,
        context: &ExpressionContext<'ast>,
    ) -> Result<Option<ResolvedExpressionHead<'ast>>, FormatError> {
        let span = expression.span(self.ast);
        // Each projected operand begins at the same source token. Only a
        // source opener can release a parenthesis packet onto that head.
        if self.ast.source().as_bytes().get(span.start as usize) != Some(&b'(') {
            return Ok(None);
        }
        let Some((removed, comments)) = self.exposed_expression_parentheses(
            expression,
            None,
            *context,
            self.source_comments_in_range(span),
            ExposedHeadPurpose::Binding,
        )?
        else {
            return Ok(None);
        };
        let content_start = removed.source.inner.start;
        Ok(Some(ResolvedExpressionHead {
            head: NodeHead {
                comments,
                content_start,
                layout: CommentRunLayout::GroupedLeading(content_start),
                gap_end: None,
            },
            binding: self.prospective_expression_head_binding(
                comments,
                expression,
                removed.head.binding,
            ),
        }))
    }

    /// A layout owner may take a breaking packet from an erased opener. Use
    /// the immutable source window so claims cannot change this decision.
    pub(super) fn ordinary_released_expression_head(
        &self,
        expression: Expr,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
        source_comments: &'ast [Comment],
    ) -> Result<Option<ReleasedExpressionHead<'ast>>, FormatError> {
        Ok(self
            .relocatable_released_expression_head(expression, content, context, source_comments)?
            .filter(|head| {
                head.comments.iter().any(|comment| {
                    comment.kind == CommentKind::Line
                        || self.line_breaks(comment.span.start, comment.span.end) != 0
                })
            }))
    }

    pub(super) fn relocatable_released_expression_head(
        &self,
        expression: Expr,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
        source_comments: &'ast [Comment],
    ) -> Result<Option<ReleasedExpressionHead<'ast>>, FormatError> {
        let span = expression.span(self.ast);
        let Some(first) = source_comments.first() else {
            return Ok(None);
        };
        if first.span.start < span.start
            || first.span.end > span.end
            || self.ast.source().as_bytes()[span.start as usize] != b'('
            || !self
                .source(Span::new(span.start, first.span.start))
                .chars()
                .all(|character| character == '(' || is_source_whitespace(character))
        {
            return Ok(None);
        }
        let Some((removed, comments)) = self.exposed_expression_parentheses(
            expression,
            Some(content),
            context,
            source_comments,
            ExposedHeadPurpose::Layout,
        )?
        else {
            return Ok(None);
        };
        let content_start = removed.source.inner.start;
        if !removed.head.binding.allows_relocation(None)
            || !self.comment_binding(comments, None).allows_relocation(None)
        {
            return Ok(None);
        }
        Ok(Some(ReleasedExpressionHead {
            comments,
            content_start,
            source: removed.source.outer,
        }))
    }

    fn exposed_expression_parentheses(
        &self,
        mut expression: Expr,
        mut prepared: Option<&ExpressionContent>,
        mut context: ExpressionContext<'ast>,
        source_comments: &'ast [Comment],
        purpose: ExposedHeadPurpose,
    ) -> Result<Option<(RemovedExpressionParentheses, &'ast [Comment])>, FormatError> {
        if source_comments.is_empty() {
            return Ok(None);
        }
        loop {
            if context.content_mode != ContentMode::Formatted {
                return Ok(None);
            }
            let prepared = prepared.take();
            let data = self.ast.expr_data(expression);
            if let ExprData::ParenthesizedExpression(node) = data {
                let owned;
                let content = if let Some(content) = prepared {
                    if !self.source_parentheses_head_is_removable(node, content, context) {
                        return Ok(None);
                    }
                    content
                } else {
                    let Some(content) = self.prepare_chain_parentheses_head(node, context) else {
                        return Ok(None);
                    };
                    owned = content;
                    &owned
                };
                let Some(removed) = content.parentheses else {
                    return Ok(None);
                };
                let start = source_comments
                    .partition_point(|comment| comment.span.start < removed.source.outer.start);
                let remaining = &source_comments[start..];
                let count = remaining
                    .partition_point(|comment| comment.span.end <= removed.source.inner.start);
                let comments = &remaining[..count];
                if !comments.is_empty() {
                    return Ok(Some((removed, comments)));
                }
                // A replacement grammar pair follows the released source head.
                // Without a packet, that pair still stops head projection.
                if self.expression_needs_parentheses(
                    content.data,
                    context.position,
                    context.content_mode,
                ) != Some(false)
                {
                    return Ok(None);
                }
                expression = content.expression;
                continue;
            }
            if self.expression_is_parenthesized(data, context) {
                return Ok(None);
            }
            let Some((child, child_context)) = self.expression_head_operand(data, context)? else {
                return Ok(None);
            };
            if purpose == ExposedHeadPurpose::Layout && self.has_suppression {
                // A following operator packet can own the left/test operand.
                // That owner keeps its raw contents, including the head.
                let following = super::binary::BinaryLike::from_data(data, self.ast)
                    .map(|binary| binary.right)
                    .or_else(|| match data {
                        ExprData::ConditionalExpression(conditional) => {
                            Some(conditional.consequent(self.ast))
                        }
                        _ => None,
                    });
                if let Some(following) = following {
                    let end = child.span(self.ast).end;
                    let start = following.span(self.ast).start;
                    let first = source_comments.partition_point(|comment| comment.span.start < end);
                    let remaining = &source_comments[first..];
                    let count = remaining.partition_point(|comment| comment.span.end <= start);
                    if self.content_mode(&remaining[..count]) == ContentMode::Verbatim {
                        return Ok(None);
                    }
                }
            }
            expression = child;
            context = child_context;
        }
    }

    /// An emitted enclosure can own a complete head independently of its caller's gap.
    pub(super) fn enclosed_expression_head_binding(
        &self,
        content: &ExpressionContent,
        comments: &[Comment],
    ) -> Option<CommentBinding> {
        if comments.is_empty()
            || !matches!(
                content.data,
                ExprData::JsxElement(_) | ExprData::JsxFragment(_)
            )
        {
            return None;
        }
        let binding = self.expression_head_binding(comments, content.expression);
        Some(
            content
                .parentheses
                .map_or(binding, |removed| binding.combine(removed.head.binding)),
        )
    }

    pub(in crate::formatter) fn format_prepared_expression_with_resolved_head(
        &mut self,
        expression: Expr,
        content: ExpressionContent,
        resolved: ResolvedExpressionHead<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_prepared_expression_with_resolved_head_and_raw_end(
            expression, content, resolved, context, writer,
        )
        .map(|output| output.pending)
    }

    pub(in crate::formatter) fn format_prepared_expression_with_resolved_head_and_raw_end(
        &mut self,
        expression: Expr,
        content: ExpressionContent,
        resolved: ResolvedExpressionHead<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.format_expression_leading_prepared_with_raw_end(
            expression,
            Some(content),
            resolved,
            context,
            writer,
        )
    }

    pub(super) fn format_prepared_expression_with_plan_and_leading_comments(
        &mut self,
        expression: Expr,
        content: ExpressionContent,
        head: NodeHead<'ast>,
        context: ExpressionContext<'ast>,
        plan: &PreparedExpressionPlan<'_, 'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.format_prepared_expression_with_entry_and_leading_comments(
            expression,
            content,
            head,
            context,
            PlannedExpressionEntry(plan),
            writer,
        )
    }

    fn format_prepared_expression_with_entry_and_leading_comments<P: ExpressionEntry<'ast>>(
        &mut self,
        expression: Expr,
        content: ExpressionContent,
        head: NodeHead<'ast>,
        context: ExpressionContext<'ast>,
        entry: P,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let binding = self.expression_head_binding(head.comments, expression);
        let binding = content
            .parentheses
            .map_or(binding, |removed| binding.combine(removed.head.binding));
        self.format_expression_leading_with_entry(
            expression,
            Some(content),
            ResolvedExpressionHead { head, binding },
            context,
            entry,
            writer,
        )
    }

    pub(in crate::formatter) fn format_prepared_expression_with_leading_comments(
        &mut self,
        expression: Expr,
        content: ExpressionContent,
        head: NodeHead<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_prepared_expression_with_leading_comments_and_raw_end(
            expression, content, head, context, writer,
        )
        .map(|output| output.pending)
    }

    pub(in crate::formatter) fn format_prepared_expression_with_leading_comments_and_raw_end(
        &mut self,
        expression: Expr,
        content: ExpressionContent,
        head: NodeHead<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.format_prepared_expression_with_entry_and_leading_comments(
            expression,
            content,
            head,
            context,
            OrdinaryExpressionEntry,
            writer,
        )
    }

    pub(super) fn format_parenthesized_expression(
        &mut self,
        expression: Expr,
        prepared: Option<ExpressionContent>,
        pair: PreparedPairHead<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_parenthesized_expression_output(expression, prepared, pair, context, writer)
            .map(|output| output.pending)
    }

    fn format_parenthesized_expression_output(
        &mut self,
        expression: Expr,
        mut prepared: Option<ExpressionContent>,
        pair: PreparedPairHead<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let (head, grammar_body) = match pair {
            PreparedPairHead::Grammar(head) => (head, true),
            PreparedPairHead::Lexical(head) => (head, false),
        };
        if grammar_body && context.content_mode == ContentMode::Formatted {
            let content = prepared.get_or_insert_with(|| self.expression_content(expression));
            // The assignment owns its operator group and continuation indent.
            // Reuse its normal grammar pair when this frame has no inner head.
            if head.comments.is_empty()
                && content.expression == expression
                && matches!(content.data, ExprData::AssignmentExpression(_))
                && self.expression_is_parenthesized(content.data, context)
                && !Self::for_head_grammar_pair_is_enclosed(content.data, context.position)
            {
                return self
                    .format_expression_content_with_raw_end(expression, prepared, context, writer);
            }
            // The real grammar owner keeps the sequence's canonical body.
            // A lexical cast pair instead uses the retained-cast body below.
            if let ExprData::SequenceExpression(sequence) = content.data {
                let source_tail = content.parentheses.and_then(|removed| removed.tail);
                let mut context = context;
                context.parentheses_owner = ParenthesesOwner::Expression;
                if context.source_tail_owner == SourceTailOwner::Enclosure {
                    context.source_parentheses_tail =
                        source_tail.or(context.source_parentheses_tail);
                }
                let mut output = self.format_sequence_output(
                    sequence,
                    head.comments,
                    context,
                    true,
                    None,
                    writer,
                )?;
                if let Some(source) = source_tail {
                    output.pending = self.capture_expression_tail(source.span, output.pending)?;
                }
                return Ok(output);
            }
        }
        if context.expression_start.needs_asi_guard() {
            writer.text(";");
        }
        let position = self.angle_operand_parentheses_position(
            expression,
            prepared.as_ref(),
            context.position,
        );
        let data = prepared
            .get_or_insert_with(|| self.expression_content(expression))
            .data;
        let operand_indent = if Self::conditional_test_pair_is_enclosed(data, context.position)
            || self.is_nullish_conditional_operand(data, context.position)
        {
            OperandIndent::Parent
        } else {
            OperandIndent::Expression
        };
        writer.group(false, |writer| {
            writer.text("(");
            let (tail, close_on_next_line) = writer.indent(|writer| {
                writer.soft_line();
                self.format_comment_run(
                    head.comments,
                    if matches!(
                        self.ast.expr_data(expression),
                        ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
                    ) {
                        CommentRunLayout::GroupedLeading(head.content_start)
                    } else {
                        CommentRunLayout::FlatLeading(head.content_start)
                    },
                    writer,
                )?;
                let body_context = ExpressionContext::at(position)
                    .with_operand_indent(operand_indent)
                    .with_content_mode(context.content_mode)
                    .with_tail_owner(context.tail_owner)
                    .with_member_chain_layout(context.member_chain_layout)
                    .with_target_member_intent(context)
                    .inside_parentheses();
                let tail =
                    self.format_expression_prepared(expression, prepared, body_context, writer)?;
                let (tail, close_on_next_line) =
                    self.format_parentheses_tail(context.source_parentheses_tail, tail, writer)?;
                if context.tail_owner == TailOwner::ParentOperation {
                    Ok((tail, close_on_next_line))
                } else {
                    self.format_expression_tail(tail, writer)?;
                    Ok((None, close_on_next_line))
                }
            })?;
            if close_on_next_line {
                writer.hard_line();
            } else {
                writer.soft_line();
            }
            writer.text(")");
            Ok(ExpressionOutput::closed(tail))
        })
    }

    pub(super) fn protected_grammar_parentheses(
        &self,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> Option<SourceParentheses> {
        if context.content_mode != ContentMode::Formatted {
            return None;
        }

        let removed = content.parentheses?;
        let boundary = removed.source;
        if matches!(content.data, ExprData::ConditionalExpression(_))
            && Self::conditional_tail_needs_enclosure(context)
            && removed.tail.is_some()
        {
            // The source tail precedes the grammar closer, including at a type suffix.
            return Some(boundary);
        }
        if matches!(
            context.position,
            ExpressionPosition::CallCallee { .. } | ExpressionPosition::TemplateTag
        ) && matches!(
            content.data,
            ExprData::BinaryExpression(_) | ExprData::LogicalExpression(_)
        ) && let Some(tail) = removed.tail
            && self
                .source_comments_in_range(tail.span)
                .iter()
                .any(|comment| comment.kind == CommentKind::Line)
            && self.expression_is_parenthesized(content.data, context)
        {
            // The receiver's grammar closer keeps this line comment on the binary
            // operand. Moving it into the call or tag gap also changes the next pass.
            return Some(boundary);
        }
        None
    }

    pub(super) fn format_protected_grammar_parentheses(
        &mut self,
        boundary: SourceParentheses,
        content: ExpressionContent,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let context = if matches!(
            content.data,
            ExprData::BinaryExpression(_) | ExprData::LogicalExpression(_)
        ) && Self::binary_grammar_pair_can_enclose(context.position)
        {
            context.with_operand_indent(OperandIndent::Parent)
        } else {
            context
        };
        self.format_retained_source_parentheses(
            RetainedSourceParentheses {
                boundary,
                kind: RetainedParentheses::Annotation,
                hug: false,
                leading_mode: None,
            },
            context,
            writer,
            |formatter, inner, writer| {
                formatter.format_expression_prepared(
                    content.expression,
                    Some(content),
                    inner.with_tail_owner(context.tail_owner),
                    writer,
                )
            },
        )
    }

    fn source_operand_frame(
        &self,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> Option<SourceParentheses> {
        if !content.has_parentheses_comments() {
            return None;
        }
        self.commented_operand_parentheses(content, context)
            .or_else(|| self.protected_grammar_parentheses(content, context))
            .or_else(|| self.sequence_member_parentheses(content, context))
    }

    /// An operator may collect a leading run only through erased openers.
    pub(super) fn operand_keeps_opening(
        &self,
        content: &ExpressionContent,
        position: ExpressionPosition,
    ) -> bool {
        content.parentheses.is_some_and(|removed| {
            !matches!(removed.head.binding, CommentBinding::Unbound)
                || self.expression_needs_parentheses(content.data, position, ContentMode::Formatted)
                    == Some(true)
        })
    }

    pub(super) fn commented_operand_parentheses(
        &self,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> Option<SourceParentheses> {
        if context.content_mode != ContentMode::Formatted {
            return None;
        }
        let removed = content.parentheses?;
        if context.position.is_operator_operand()
            && (removed.tail.is_some()
                || matches!(removed.head.binding, CommentBinding::Unbound)
                    && removed.head.has_comments)
            && self.expression_is_parenthesized(content.data, context)
        {
            return Some(removed.source);
        }
        let tail = removed.tail?;
        let last = self.source_comments_in_range(tail.span).last()?;
        if matches!(
            context.position,
            ExpressionPosition::TypeBinaryOperand | ExpressionPosition::NonNullOperand
        ) {
            return (last.kind == CommentKind::Line
                || self.source_line_breaks(tail.span.start, last.span.end) != 0)
                .then_some(removed.source);
        }
        // An inline line comment would split the receiver from its suffix.
        // An existing exterior comment already owns that gap.
        (context.is_call_or_member_receiver()
            && last.kind == CommentKind::Line
            && self.source_line_breaks(tail.span.start, last.span.start) == 0
            && !self.has_adjacent_comment(removed.source.outer.end))
        .then_some(removed.source)
    }

    fn ignored_operand_owns_operation_head(
        &self,
        expression: Expr,
        position: ExpressionPosition,
    ) -> bool {
        match position {
            ExpressionPosition::BinaryOperand {
                operator,
                side: super::binary::OperandSide::Left,
            } => super::binary::BinaryLike::from_data(self.ast.expr_data(expression), self.ast)
                .is_none_or(|child| !operator.flattens(child.operator)),
            _ => position.is_operation_head_operand(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::with_first_expression;

    fn check_retained_layout(source: &str, hug: bool) {
        with_first_expression(source, |formatter, expression| {
            let ExprData::ParenthesizedExpression(pair) = formatter.ast.expr_data(expression)
            else {
                panic!("expected a source pair");
            };
            let context = ExpressionContext::at(ExpressionPosition::Nested);
            let kind = RetainedParentheses::Annotation;
            assert_eq!(
                formatter
                    .prepare_annotation_parentheses_body(pair, context, kind)
                    .hug,
                hug
            );
            formatter.comments.claim(formatter.ast.comments()).unwrap();
            assert_eq!(
                formatter
                    .prepare_annotation_parentheses_body(pair, context, kind)
                    .hug,
                hug
            );
        });
    }

    #[test]
    fn retained_collection_layout() {
        check_retained_layout("(/* before */ {});", false);

        check_retained_layout("({/* inside */});", false);

        check_retained_layout("([] /* after */);", false);

        check_retained_layout("([/* value */ item]);", true);
    }

    #[test]
    fn retained_operand_head() {
        with_first_expression("(/* note */ value);", |formatter, expression| {
            let context = ExpressionContext::at(ExpressionPosition::Nested);
            let check = |formatter: &Formatter<'_, '_>| {
                let plan = formatter
                    .exposed_expression_head(expression, &context)
                    .unwrap();
                assert!(plan.is_none());
                assert!(
                    formatter
                        .expression_content(expression)
                        .parentheses
                        .is_none()
                );
            };
            check(formatter);
            formatter.comments.claim(formatter.ast.comments()).unwrap();
            check(formatter);
        });
    }

    #[test]
    fn source_pair_destination() {
        with_first_expression("(value /* prettier-ignore */);", |formatter, expression| {
            let ExprData::ParenthesizedExpression(pair) = formatter.ast.expr_data(expression)
            else {
                panic!("expected a source pair");
            };
            let content = formatter.expression_content(expression);
            let mut context = ExpressionContext::at(ExpressionPosition::Nested);
            context.head_placement.destination = formatter
                .prepare_head_destination(&content, context, false, expression, context)
                .unwrap();
            let check = |formatter: &Formatter<'_, '_>| {
                let source = formatter.prepared_source_pair(pair, context).unwrap();
                assert!(matches!(source.choice, SourceParenthesesChoice::Verbatim));
            };
            check(formatter);
            formatter.comments.claim(formatter.ast.comments()).unwrap();
            check(formatter);
        });
    }
}
