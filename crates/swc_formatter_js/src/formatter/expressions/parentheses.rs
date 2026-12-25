//! Source delimiter ownership and semantic boundaries.

use swc_next_ecma_ast::{
    Argument, ArgumentData, Comment, CommentKind, Expr, ExprData, GetSpan, NodeId, NodeKindData,
    ParenthesizedExpression, Span, SubRange, UnaryExpression, UnaryOperator,
};

use super::binary::{BinaryLayout, BinaryLike};
use super::members::CoveredLookupContinuation;
use super::{
    CopiedRawExpression, ExpressionContext, ExpressionOutput, ExpressionPosition, ExpressionStart,
    Formatter, HeadPlacement, OperandIndent, ParenthesesOwner, SourceTailOwner, TailBoundary,
    TailOwner,
};
use crate::formatter::comments::{
    CommentBinding, CommentRoles, CommentRunLayout, ExpressionTail, NodeHead,
};
use crate::formatter::diagnostics::{DiagnosticCoverage, DiagnosticLines};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::literals::StringContext;
use crate::formatter::source::is_source_whitespace;
use crate::formatter::suppression::{ContentMode, SuppressionPosition, TrailingSuppression};
use crate::{
    FormatError,
    document::{BodyOpening, Fragment, Writer},
};

#[derive(Clone, Copy)]
pub(in crate::formatter) struct SourceParentheses {
    pub(in crate::formatter) outer: Span,
    pub(in crate::formatter) inner: Span,
    pub(in crate::formatter) inner_target: ParenthesisInner,
}

/// Source extents stay authoritative when the statement drops a transparent pair.
#[derive(Clone, Copy)]
struct StatementSourceOwner {
    source: Span,
    destination: Span,
}

#[derive(Clone, Copy, Default)]
struct DiagnosticParenthesesOwner {
    statement: Option<StatementSourceOwner>,
    external_opening: Option<ExternalOpeningOwner>,
}

/// The exterior packet covers only this source chain's opening tokens.
/// Its operand identity survives a required grammar frame around that operand.
#[derive(Clone, Copy)]
pub(in crate::formatter) struct ExternalOpeningOwner {
    source: SourceParentheses,
    packet: Comment,
    covered_tokens: Span,
}

impl ExternalOpeningOwner {
    fn owns_opening(self, boundary: SourceParentheses) -> bool {
        self.packet.span.end <= self.source.outer.start
            && self.covered_tokens.start == self.source.outer.start
            && self.covered_tokens.end <= self.source.inner.start
            && self.source.outer.start <= boundary.outer.start
            && boundary.outer.end <= self.source.outer.end
            && boundary.inner.start <= self.source.inner.start
            && self.source.inner.end <= boundary.inner.end
    }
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

    /// TypeScript may report a diagnostic at the beginning of the complete operand.
    fn checks_whole_operand(self) -> bool {
        matches!(
            self,
            Self::ControlCondition(super::ControlCondition::Test)
                | Self::ForTest
                | Self::IterationSource
                | Self::EnumInitializer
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

    /// An exterior directive can cover just the opening; an interior one can cover just the value.
    fn checked_operand_needs_opener(&self, exterior: Option<ExternalOpeningOwner>) -> bool {
        exterior.is_some() || self.has_interior_diagnostic_target()
    }

    pub(super) fn has_interior_diagnostic_target(&self) -> bool {
        self.parentheses.is_some_and(|removed| {
            removed
                .head
                .diagnostic_frontier
                .is_some_and(|frontier| frontier.coverage.is_some())
        })
    }

    /// Comments in a removed pair stay with its operand when a parent chooses its frame.
    pub(in crate::formatter) fn has_parentheses_comments(&self) -> bool {
        self.parentheses
            .is_some_and(|removed| removed.head.has_comments || removed.tail.is_some())
    }
}

/// A rare prepared entry borrows its owners only for the current call.
pub(super) enum PreparedExpressionPlan<'plan, 'ast> {
    Released {
        pair: &'plan PreparedReleasedRhsPair,
        following_unary: Option<&'plan super::unary::PreparedUnaryOperand<'ast>>,
    },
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

/// Only the selected contextual source plan can release this complete RHS tail.
pub(in crate::formatter) struct PreparedReleasedRhsPair {
    pair: ParenthesizedExpression,
    value: Expr,
    context: HeadDestinationContext,
    source_tail_owner: SourceTailOwner,
    choice: SourceParenthesesChoice,
    tail: SourceParenthesesTail,
}

impl PreparedReleasedRhsPair {
    pub(in crate::formatter) fn source_end(&self) -> u32 {
        self.tail.span.end
    }
    pub(in crate::formatter) fn value_end(&self) -> u32 {
        self.tail.span.start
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
    /// The same attachment before diagnostic line geometry protects the source head.
    pub(super) lexical_binding: CommentBinding,
    pub(super) has_comments: bool,
    diagnostic_frontier: Option<DiagnosticHeadFrontier>,
}

/// A packet-local line-coverage proof, independent of annotation target bindings.
#[derive(Clone, Copy)]
struct DiagnosticHeadFrontier {
    packet: Span,
    count: usize,
    coverage: Option<DiagnosticCoverage>,
}

/// The complete normalized expression selected by the actual lexical owner.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct HeadScopeOwner {
    expression: Expr,
    restricted: bool,
}

impl DiagnosticHeadFrontier {
    fn merge(self, next: Self) -> Self {
        Self {
            packet: Span::new(self.packet.start, next.packet.end),
            count: self.count + next.count,
            coverage: self
                .coverage
                .filter(|coverage| Some(*coverage) == next.coverage),
        }
    }

    fn preserves_owner(self, frame: Span, owner: Option<Span>) -> bool {
        owner.is_some_and(|owner| {
            frame.start <= owner.start && owner.end <= frame.end
                || self
                    .coverage
                    .is_some_and(|coverage| coverage.contains(owner))
        })
    }

    fn split(self, comments: &[Comment]) -> Option<(&[Comment], &[Comment])> {
        let (prefix, packet) = comments.split_at(comments.len().checked_sub(self.count)?);
        (packet.first()?.span.start == self.packet.start
            && packet.last()?.span.end == self.packet.end)
            .then_some((prefix, packet))
    }
}

/// A preparation chain never transports a frontier across a foreign packet.
#[derive(Clone, Copy)]
enum DiagnosticHeadState {
    Absent,
    Proven(DiagnosticHeadFrontier),
    Blocked,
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

/// A removed wrapper releases a complete head to its retained lexical pair.
pub(super) struct ReleasedSourceCastHead<'ast> {
    source: Expr,
    expression: Expr,
    resolved: ResolvedExpressionHead<'ast>,
    mode: ContentMode,
    verbatim_removable: bool,
}

impl<'ast> ReleasedSourceCastHead<'ast> {
    pub(super) fn head(&self) -> &NodeHead<'ast> {
        &self.resolved.head
    }
}

/// The prepared pair owner selects its body, independently of a leased head.
pub(super) enum PreparedPairHead<'ast> {
    /// The expression's grammar owner selects its canonical body layout.
    Grammar(NodeHead<'ast>),
    /// A source-bound first value keeps its packet inside the grammar frame.
    SourceBoundGrammar(NodeHead<'ast>),
    /// A lexical cast or target owns the whole pair, including its body.
    Lexical(NodeHead<'ast>),
}

/// An interior source head transfers to the unary's replacement physical pair.
pub(super) struct PreparedUnaryEnclosure<'ast> {
    head: ResolvedExpressionHead<'ast>,
    source: SourceParentheses,
    operand_context: ExpressionContext<'ast>,
    first_code: LineConstraint,
    closing: LineConstraint,
}

pub(super) struct OptionalJsxHeadFrame<'ast> {
    pub(super) span: Span,
    pub(super) expression: Expr,
    pub(super) content: Option<ExpressionContent>,
    pub(super) head: ResolvedExpressionHead<'ast>,
}

#[derive(Clone, Copy)]
pub(super) struct EmittedHeadAnnotation {
    comment: Comment,
}

#[derive(Clone, Copy)]
pub(super) struct GeneratedEnclosureOwner {
    expression: Expr,
    annotation: Comment,
}

pub(super) struct PreparedGeneratedEnclosure {
    pub(super) owner: GeneratedEnclosureOwner,
    pub(super) content: ExpressionContent,
}

/// The real cast pair and the annotation selected from its source head.
#[derive(Clone, Copy)]
pub(in crate::formatter) struct ResolvedSourceCast {
    pub(in crate::formatter) pair: ParenthesizedExpression,
    pub(in crate::formatter) annotation: Comment,
}

/// The real cast retains its pair; only a redundant exterior envelope is released.
struct PreparedExteriorCast<'ast> {
    owner: ExteriorCastOwner,
    head: ResolvedExpressionHead<'ast>,
}

/// One source opening has one certificate, prepared by its topmost wrapper.
#[derive(Clone, Copy)]
enum PreparedSourceOpening {
    Transparent(ExternalOpeningOwner),
    Cast(ExteriorCastOwner),
}

#[derive(Default)]
pub(in crate::formatter) struct SourceOpenings {
    by_line: Vec<Option<PreparedSourceOpening>>,
}

impl SourceOpenings {
    fn for_span(&self, lines: &DiagnosticLines, outer: Span) -> Option<&PreparedSourceOpening> {
        let (line, _) = lines.external_opening_tokens(outer.start)?;
        let opening = self.by_line.get(line)?.as_ref()?;
        let source = match opening {
            PreparedSourceOpening::Transparent(owner) => owner.source,
            PreparedSourceOpening::Cast(owner) => owner.source,
        };
        (source.outer == outer).then_some(opening)
    }
}

#[derive(Clone, Copy)]
struct ExteriorCastOwner {
    cast: ResolvedSourceCast,
    source: SourceParentheses,
    binding: CommentBinding,
    opening: LineConstraint,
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

#[derive(Clone, Copy)]
enum ParenthesisCastPosition {
    Outer,
    Inner,
}

enum SourceCastState {
    Pending,
    Known(Option<Comment>),
}

/// Move this child boundary into the next wrapper iteration instead of
/// reconstructing its comment prefix or an already computed source cast.
struct NumericCastBoundary<'ast> {
    start: u32,
    before: &'ast [Comment],
    source: SourceCastState,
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
    Cast,
    Annotation,
    JsDoc,
    Operand,
    FunctionReceiver,
    Coverage,
    Lint(LintOperandBody),
}

#[derive(Clone, Copy)]
enum LintOperandBody {
    Formatted,
    CoveredBinary,
    CoveredLookup(CoveredLookupContinuation),
    Flat,
    Verbatim,
}

struct RetainedSourceParentheses<'ast> {
    boundary: SourceParentheses,
    // A complete source packet may already be leased by its enclosing owner.
    prepared_head: Option<&'ast [Comment]>,
    kind: RetainedParentheses,
    hug: bool,
    leading_mode: Option<ContentMode>,
}

/// The head and delimiter owners share this decision before either prints.
#[derive(Clone, Copy)]
pub(super) struct DiagnosticHeadFrame {
    boundary: SourceParentheses,
    frontier: DiagnosticHeadFrontier,
    kind: DiagnosticHeadFrameKind,
}

#[derive(Clone, Copy)]
enum DiagnosticHeadFrameKind {
    Generated,
    RetainedScope,
}

struct PreparedHeadEnclosure<'ast, 'plan> {
    resolved: ResolvedExpressionHead<'ast>,
    frame: Option<PreparedDiagnosticHeadFrame<'ast>>,
    exterior: Option<&'plan PreparedExteriorCast<'ast>>,
}

/// Packet ownership is independent of its placement around a replacement pair.
pub(super) enum PreparedDiagnosticHeadFrame<'ast> {
    Inside(DiagnosticHeadFrame),
    BeforeGenerated {
        prefix: &'ast [Comment],
        packet: DiagnosticHeadLease<'ast>,
    },
}

impl PreparedDiagnosticHeadFrame<'_> {
    pub(super) fn has_leading_line_comment(&self) -> bool {
        match self {
            Self::BeforeGenerated { packet, .. } => match packet {
                DiagnosticHeadLease::Claimed(comments) | DiagnosticHeadLease::Pending(comments) => {
                    comments
                        .iter()
                        .any(|comment| comment.kind == CommentKind::Line)
                }
            },
            Self::Inside(_) => false,
        }
    }
}

/// A caller head has already been claimed; an interior source head is pending.
pub(super) enum DiagnosticHeadLease<'ast> {
    Claimed(&'ast [Comment]),
    Pending(&'ast [Comment]),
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
            .any(|position| !matches!(position, SuppressionPosition::Inline))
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

    /// The caller supplies the complete head left after assigning its preceding packet.
    pub(super) fn expression_content_with_leading(
        &self,
        expression: Expr,
        leading: &[Comment],
    ) -> ExpressionContent {
        if leading.is_empty() || self.diagnostic_lines.is_empty() {
            return self.expression_content(expression);
        }
        let external_opening = self
            .source_expression_opening_owner(expression)
            .filter(|owner| self.external_opening_packet_isolated(owner.packet, leading));
        self.expression_content_with_diagnostic_owner(
            expression,
            DiagnosticParenthesesOwner {
                external_opening,
                ..DiagnosticParenthesesOwner::default()
            },
        )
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
        let statement = if matches!(position, ExpressionPosition::Statement(_))
            && !self.diagnostic_lines.is_empty()
        {
            // Inspect the transparent source chain once. Every wrapper below still
            // resolves its own cast, comment, grammar and suppression boundaries.
            let mut destination = pair.expression(self.ast);
            while let ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(destination) {
                destination = pair.expression(self.ast);
            }
            Some(StatementSourceOwner {
                source: expression.span(self.ast),
                destination: destination.span(self.ast),
            })
        } else {
            None
        };
        let diagnostic_owner = DiagnosticParenthesesOwner {
            statement,
            external_opening: self.external_expression_opening_owner(expression),
        };
        let content = self.expression_content_with_diagnostic_owner(expression, diagnostic_owner);
        // The operator boundary must stop before the same pair that the operand prints.
        if position.checks_whole_operand()
            && content.checked_operand_needs_opener(diagnostic_owner.external_opening)
        {
            return ExpressionContent {
                expression,
                data: ExprData::ParenthesizedExpression(pair),
                parentheses: None,
            };
        }
        content
    }

    pub(in crate::formatter) fn prepare_external_opening_owners(&self) -> SourceOpenings {
        if self.diagnostic_lines.is_empty() {
            return SourceOpenings::default();
        }
        // Mark direct wrapper children in the flat AST. A retained chain cannot
        // later reclassify one of its interior packets as an exterior owner.
        // This preparation does not recurse through unrelated expression trees.
        let mut nested = vec![false; self.ast.node_count()];
        for index in 0..self.ast.node_count() {
            if let NodeKindData::ParenthesizedExpression(pair) =
                self.ast.kind_data(NodeId::from_usize(index))
                && let ExprData::ParenthesizedExpression(child) =
                    self.ast.expr_data(pair.expression(self.ast))
            {
                nested[child.node_id().index()] = true;
            }
        }
        let mut owners = vec![None; self.diagnostic_lines.len()];
        for (index, is_nested) in nested.into_iter().enumerate() {
            if is_nested {
                continue;
            }
            let NodeKindData::ParenthesizedExpression(pair) =
                self.ast.kind_data(NodeId::from_usize(index))
            else {
                continue;
            };
            let outer = pair.span(self.ast);
            let Some((line, _)) = self.diagnostic_lines.external_opening_tokens(outer.start) else {
                continue;
            };
            let mut inner = Expr::ParenthesizedExpression(pair);
            let mut supported = true;
            let mut cast = None;
            let comments = self.ast.comments();
            let mut comment_start = 0;
            let mut comment_end = self.split_source_comments_by_end(outer.start).0.len();
            while let ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(inner) {
                if cast.is_none() && self.has_type_casts {
                    let start = pair.span(self.ast).start;
                    while comment_end < comments.len() && comments[comment_end].span.end <= start {
                        comment_end += 1;
                    }
                    // The previous opening token fences older comments. Only
                    // a newly crossed comment can own this inner source pair.
                    if self.ast.source()[start as usize..].starts_with('(')
                        && let Some(annotation) = self
                            .source_type_cast_before(start, &comments[comment_start..comment_end])
                    {
                        cast = Some(ResolvedSourceCast { pair, annotation });
                    }
                    comment_start = comment_end;
                }
                let child = pair.expression(self.ast);
                supported &= self
                    .expression_needs_parentheses(
                        self.ast.expr_data(child),
                        ExpressionPosition::Nested,
                        ContentMode::Formatted,
                    )
                    .is_some();
                inner = child;
            }
            if supported {
                owners[line] = self
                    .prepare_external_opening_owner(SourceParentheses {
                        outer,
                        inner: inner.span(self.ast),
                        inner_target: ParenthesisInner::Expression(inner),
                    })
                    .map(PreparedSourceOpening::Transparent)
                    .or_else(|| {
                        cast.and_then(|cast| self.prepare_exterior_cast_owner(outer, cast))
                            .map(PreparedSourceOpening::Cast)
                    });
            }
        }
        SourceOpenings { by_line: owners }
    }

    fn external_expression_opening_owner(&self, expression: Expr) -> Option<ExternalOpeningOwner> {
        let owner = self.source_expression_opening_owner(expression)?;
        let (before, _) = self.split_source_comments_by_end(owner.source.outer.start);
        self.external_opening_packet_isolated(owner.packet, before)
            .then_some(owner)
    }

    /// Coverage geometry alone does not release a head's foreign packet fence.
    fn source_expression_opening_owner(&self, expression: Expr) -> Option<ExternalOpeningOwner> {
        let outer = expression.span(self.ast);
        let PreparedSourceOpening::Transparent(owner) = self
            .external_opening_owners
            .for_span(&self.diagnostic_lines, outer)?
        else {
            return None;
        };
        matches!(
            self.ast.expr_data(expression),
            ExprData::ParenthesizedExpression(_)
        )
        .then_some(*owner)
    }

    /// Immutable coverage geometry for this actual source envelope. The caller
    /// still resolves the complete packet's placement and foreign head scope.
    pub(super) fn source_expression_opening_packet(&self, expression: Expr) -> Option<Comment> {
        self.source_expression_opening_owner(expression)
            .map(|owner| owner.packet)
    }

    fn may_have_exterior_casts(&self) -> bool {
        self.has_type_casts && !self.external_opening_owners.by_line.is_empty()
    }

    /// Both expression and recovered target chains provide their actual owner.
    fn source_exterior_cast_owner(
        &self,
        parenthesized: ParenthesizedExpression,
    ) -> Option<ExteriorCastOwner> {
        if !self.may_have_exterior_casts() {
            return None;
        }
        let outer = parenthesized.span(self.ast);
        let PreparedSourceOpening::Cast(owner) = self
            .external_opening_owners
            .for_span(&self.diagnostic_lines, outer)?
        else {
            return None;
        };
        Some(*owner)
    }

    fn exterior_cast_owner_for_context(
        &self,
        parenthesized: ParenthesizedExpression,
        context: &ExpressionContext<'ast>,
        mode: ContentMode,
    ) -> Option<ExteriorCastOwner> {
        if mode != ContentMode::Formatted {
            return None;
        }
        let owner = self.source_exterior_cast_owner(parenthesized)?;
        self.retained_exterior_cast(owner, context)
    }

    #[cold]
    fn retained_exterior_cast(
        &self,
        owner: ExteriorCastOwner,
        context: &ExpressionContext<'ast>,
    ) -> Option<ExteriorCastOwner> {
        let context = (*context).with_content_mode(ContentMode::Formatted);
        matches!(
            self.source_parentheses_choice(owner.cast.pair, context),
            SourceParenthesesChoice::Retained {
                kind: RetainedParentheses::Cast,
                mode: ContentMode::Formatted,
            }
        )
        .then_some(owner)
    }

    pub(super) fn exterior_cast_head_gap(
        &self,
        data: ExprData,
        context: &ExpressionContext<'ast>,
        mode: ContentMode,
    ) -> Option<LineConstraint> {
        let ExprData::ParenthesizedExpression(pair) = data else {
            return None;
        };
        self.exterior_cast_owner_for_context(pair, context, mode)
            .map(|owner| owner.opening)
    }

    pub(super) fn external_opening_owner(
        &self,
        boundary: SourceParentheses,
    ) -> Option<ExternalOpeningOwner> {
        let owner = self.prepare_external_opening_owner(boundary)?;
        let (before, _) = self.split_source_comments_by_end(boundary.outer.start);
        self.external_opening_packet_isolated(owner.packet, before)
            .then_some(owner)
    }

    fn external_opening_packet_isolated(&self, packet: Comment, comments: &[Comment]) -> bool {
        let Some((&last, previous)) = comments.split_last() else {
            return false;
        };
        last == packet
            && previous.last().is_none_or(|previous| {
                !self
                    .source(Span::new(previous.span.end, packet.span.start))
                    .chars()
                    .all(is_source_whitespace)
            })
    }

    fn prepare_external_opening_owner(
        &self,
        boundary: SourceParentheses,
    ) -> Option<ExternalOpeningOwner> {
        let ParenthesisInner::Expression(expression) = boundary.inner_target else {
            return None;
        };
        let tokens = self.diagnostic_external_opening_tokens(boundary.outer.start)?;
        if expression.span(self.ast) != boundary.inner
            || tokens.end > boundary.inner.start
            || self.diagnostic_line_is_sensitive(boundary.inner.start)
            || !self
                .source(Span::new(boundary.outer.start, boundary.inner.start))
                .chars()
                .all(|character| character == '(' || is_source_whitespace(character))
            || !self
                .source(Span::new(boundary.inner.end, boundary.outer.end))
                .chars()
                .all(|character| character == ')' || is_source_whitespace(character))
        {
            return None;
        }
        // Cache immutable coverage geometry before a parent can claim its cursor.
        // The consuming head scope checks the packet's foreign adjacency.
        let (before, _) = self.split_source_comments_by_end(boundary.outer.start);
        let packet = *before.last()?;
        let roles = self.comment_roles(packet);
        if roles != CommentRoles::DIAGNOSTIC
            || !self
                .source(Span::new(packet.span.end, boundary.outer.start))
                .chars()
                .all(is_source_whitespace)
        {
            return None;
        }
        Some(ExternalOpeningOwner {
            source: boundary,
            packet,
            covered_tokens: tokens,
        })
    }

    fn expression_content_with_diagnostic_owner(
        &self,
        expression: Expr,
        diagnostic_owner: DiagnosticParenthesesOwner,
    ) -> ExpressionContent {
        if self.may_have_exterior_casts()
            && let data @ ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(expression)
            && self.source_exterior_cast_owner(pair).is_some()
        {
            // This complete source envelope has one authentic cast owner.
            // Do not peel a same-line prefix before that owner releases it.
            return ExpressionContent::bare(expression, data);
        }
        let mut inner = expression;
        let mut head = SourceParenthesesHead {
            binding: CommentBinding::Unbound,
            lexical_binding: CommentBinding::Unbound,
            has_comments: false,
            diagnostic_frontier: None,
        };
        let mut has_tail_comments = false;
        let mut optimizer_binding = None;
        let mut diagnostic_frontier = DiagnosticHeadState::Absent;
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
            let Some(next) = self.removable_parentheses_head_with_emitted_inner(
                SourceParentheses {
                    outer: parenthesized.span(self.ast),
                    inner: child.span(self.ast),
                    inner_target: ParenthesisInner::Expression(child),
                },
                &mut optimizer_binding,
                &mut diagnostic_frontier,
                None,
                diagnostic_owner,
            ) else {
                break data;
            };
            let binding = head.binding.combine(next.head.binding);
            let frontier = next.head.diagnostic_frontier.filter(|_| {
                (matches!(head.binding, CommentBinding::Unbound)
                    || head.diagnostic_frontier.is_some())
                    && (matches!(next.head.binding, CommentBinding::Unbound)
                        || next.head.diagnostic_frontier.is_some())
            });
            if matches!(binding, CommentBinding::SourceBound) && frontier.is_none() {
                break data;
            }
            head = SourceParenthesesHead {
                binding,
                lexical_binding: head.lexical_binding.combine(next.head.lexical_binding),
                has_comments: head.has_comments || next.head.has_comments,
                diagnostic_frontier: frontier,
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
        if tail
            .iter()
            .any(|&comment| self.comment_is_optimizer_annotation(comment))
            && self.verbatim_expression_is_parenthesized(self.expression_data(child), context)
        {
            // A replacement grammar pair would close before the annotation.
            // Keep both delimiters in the copied operand's original extent.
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
        let content = self.expression_content(Expr::ParenthesizedExpression(pair));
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
        let mut reference = matches!(
            view,
            NumericContentView::Reference | NumericContentView::Both
        );
        let mut pending_cast = None;
        let mut optimizer_binding = None;
        let mut diagnostic_frontier = DiagnosticHeadState::Absent;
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
            let mut outer_cast = pending_cast.take();
            let mut inner_cast = None;
            if source_pending
                && (self
                    .expression_needs_parentheses(
                        self.ast.expr_data(child),
                        ExpressionPosition::Nested,
                        ContentMode::Formatted,
                    )
                    .is_none()
                    || self
                        .removable_parentheses_head_with_casts(
                            boundary,
                            &mut optimizer_binding,
                            &mut diagnostic_frontier,
                            None,
                            DiagnosticParenthesesOwner::default(),
                            |position| {
                                let (start, slot) = match position {
                                    ParenthesisCastPosition::Outer => {
                                        (boundary.outer.start, &mut outer_cast)
                                    }
                                    ParenthesisCastPosition::Inner => {
                                        (boundary.inner.start, &mut inner_cast)
                                    }
                                };
                                // Preserve source_type_cast's guard before its prefix query.
                                if !self.ast.source()[start as usize..].starts_with('(') {
                                    return None;
                                }
                                let cast =
                                    slot.get_or_insert_with(|| self.numeric_cast_boundary(start));
                                self.numeric_source_cast(cast)
                            },
                        )
                        .is_none())
            {
                source = Some(data);
                source_pending = false;
            }
            if reference && !self.ast.comments().is_empty() {
                let cast = outer_cast
                    .get_or_insert_with(|| self.numeric_cast_boundary(boundary.outer.start));
                if let Some(&comment) = cast.before.last()
                    && self.reference_parenthesis_cast(comment, cast.start)
                {
                    reference = false;
                }
            }
            if !source_pending && !reference {
                return NumericArgumentContent {
                    source,
                    reference: None,
                };
            }
            pending_cast = inner_cast;
            inner = child;
        }
    }

    fn numeric_cast_boundary(&self, start: u32) -> NumericCastBoundary<'ast> {
        let (before, _) = self.split_source_comments_by_end(start);
        NumericCastBoundary {
            start,
            before,
            source: SourceCastState::Pending,
        }
    }

    fn numeric_source_cast(&self, boundary: &mut NumericCastBoundary<'ast>) -> Option<Comment> {
        match boundary.source {
            SourceCastState::Known(cast) => cast,
            SourceCastState::Pending => {
                let cast = self.source_type_cast_before(boundary.start, boundary.before);
                boundary.source = SourceCastState::Known(cast);
                cast
            }
        }
    }

    /// Pinned reference postprocess keeps only an immediately preceding Closure cast.
    /// Keep its immediate-comment and trim-gap owner while sharing tag recognition.
    fn reference_parenthesis_cast(&self, comment: Comment, start: u32) -> bool {
        if comment.kind != CommentKind::Block {
            return false;
        }
        let raw = self.source(comment.span);
        if !raw.starts_with("/**")
            || !self
                .source(Span::new(comment.span.end, start))
                .chars()
                .all(|character| {
                    matches!(character,
                    '\u{0009}'..='\u{000d}' | ' ' | '\u{00a0}' | '\u{1680}'
                    | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}'
                    | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
                })
        {
            return false;
        }
        self.comment_is_type_cast(comment)
    }

    fn parentheses_are_removable(&self, boundary: SourceParentheses) -> bool {
        self.removable_parentheses_head(boundary, &mut None, &mut DiagnosticHeadState::Absent)
            .is_some()
    }

    /// The source layer retains its physical ranges while removed children
    /// forward the actual emitted head from the target's bottom-up preparation.
    pub(in crate::formatter) fn parentheses_are_removable_for_owner(
        &self,
        boundary: SourceParentheses,
        emitted_inner: Option<Expr>,
        owner: Option<Span>,
        external: Option<ExternalOpeningOwner>,
    ) -> bool {
        self.removable_parentheses_head_with_emitted_inner(
            boundary,
            &mut None,
            &mut DiagnosticHeadState::Absent,
            emitted_inner,
            DiagnosticParenthesesOwner {
                external_opening: external,
                ..DiagnosticParenthesesOwner::default()
            },
        )
        .is_some_and(|prepared| {
            prepared
                .head
                .diagnostic_frontier
                .is_none_or(|frontier| frontier.preserves_owner(boundary.outer, owner))
        })
    }

    fn removable_parentheses_head(
        &self,
        boundary: SourceParentheses,
        optimizer_binding: &mut Option<CommentBinding>,
        diagnostic_frontier: &mut DiagnosticHeadState,
    ) -> Option<RemovableSourceParentheses> {
        self.removable_parentheses_head_with_emitted_inner(
            boundary,
            optimizer_binding,
            diagnostic_frontier,
            None,
            DiagnosticParenthesesOwner::default(),
        )
    }

    fn removable_parentheses_head_with_emitted_inner(
        &self,
        boundary: SourceParentheses,
        optimizer_binding: &mut Option<CommentBinding>,
        diagnostic_frontier: &mut DiagnosticHeadState,
        emitted_inner: Option<Expr>,
        diagnostic_owner: DiagnosticParenthesesOwner,
    ) -> Option<RemovableSourceParentheses> {
        self.removable_parentheses_head_with_casts(
            boundary,
            optimizer_binding,
            diagnostic_frontier,
            emitted_inner,
            diagnostic_owner,
            |position| {
                let start = match position {
                    ParenthesisCastPosition::Outer => boundary.outer.start,
                    ParenthesisCastPosition::Inner => boundary.inner.start,
                };
                self.source_type_cast(start)
            },
        )
    }

    fn removable_parentheses_head_with_casts(
        &self,
        boundary: SourceParentheses,
        optimizer_binding: &mut Option<CommentBinding>,
        diagnostic_frontier: &mut DiagnosticHeadState,
        emitted_inner: Option<Expr>,
        diagnostic_owner: DiagnosticParenthesesOwner,
        mut cast: impl FnMut(ParenthesisCastPosition) -> Option<Comment>,
    ) -> Option<RemovableSourceParentheses> {
        let comments = self.ast.comments();
        if comments.is_empty() {
            return Some(RemovableSourceParentheses {
                head: SourceParenthesesHead {
                    binding: CommentBinding::Unbound,
                    lexical_binding: CommentBinding::Unbound,
                    has_comments: false,
                    diagnostic_frontier: None,
                },
                has_tail_comments: false,
            });
        }
        // Removing this closer would send the directive to a different line,
        // even when its head or tail packet can otherwise leave the pair.
        if self.diagnostic_covers_closing_line(boundary.outer, boundary.inner.end) {
            return None;
        }
        let SourceParenthesesComments { head, tail } = self.source_parentheses_comments(boundary);
        if self.covered_terminal_parentheses(boundary, || tail) {
            return None;
        }
        if self.has_suppression
            && !head.is_empty()
            && let ParenthesisInner::Expression(child) = boundary.inner_target
            && self.binary_has_ignored_left(child)
        {
            // The source pair owns its head before the ignored operand's own
            // opener. Parenthesis removal would move that head outside the pair.
            return None;
        }
        let mut prepared_head =
            self.source_parentheses_head(head, boundary, optimizer_binding, emitted_inner, || {
                cast(ParenthesisCastPosition::Inner)
            });
        match *diagnostic_frontier {
            DiagnosticHeadState::Proven(frontier) if head.is_empty() && tail.is_empty() => {
                prepared_head.diagnostic_frontier = Some(frontier);
            }
            DiagnosticHeadState::Proven(frontier) => {
                let next = prepared_head.diagnostic_frontier?;
                prepared_head.diagnostic_frontier = Some(frontier.merge(next));
            }
            DiagnosticHeadState::Blocked => prepared_head.diagnostic_frontier = None,
            DiagnosticHeadState::Absent => {}
        }
        if self.parentheses_separate_diagnostic_lines_with_owner(boundary, diagnostic_owner, tail)
            && prepared_head.diagnostic_frontier.is_none()
            || self.parenthesis_has_jsdoc_enclosure(boundary.outer.start)
        {
            return None;
        }
        let inner_target = match prepared_head.binding {
            CommentBinding::BoundTo(target) => Some(target),
            _ => None,
        };
        if !prepared_head.binding.allows_relocation(inner_target)
            && prepared_head.diagnostic_frontier.is_none()
        {
            return None;
        }
        let trailing_binding =
            self.source_parentheses_tail_binding(tail, boundary, diagnostic_owner.statement);
        if !trailing_binding.allows_relocation(None)
            || cast(ParenthesisCastPosition::Outer).is_some()
        {
            return None;
        }
        if self.has_target_annotations
            && (!head.is_empty() || !tail.is_empty())
            && self.parentheses_separate_annotation_heads(boundary, head)
        {
            return None;
        }
        *diagnostic_frontier = if let Some(frontier) = prepared_head.diagnostic_frontier {
            DiagnosticHeadState::Proven(frontier)
        } else if !head.is_empty()
            || !tail.is_empty()
            || matches!(*diagnostic_frontier, DiagnosticHeadState::Blocked)
        {
            DiagnosticHeadState::Blocked
        } else {
            DiagnosticHeadState::Absent
        };
        Some(RemovableSourceParentheses {
            head: prepared_head,
            has_tail_comments: !tail.is_empty(),
        })
    }

    fn source_parentheses_tail_binding(
        &self,
        comments: &[Comment],
        boundary: SourceParentheses,
        statement: Option<StatementSourceOwner>,
    ) -> CommentBinding {
        let statement_tail = statement.is_some_and(|owner| {
            owner.source.start <= boundary.outer.start
                && boundary.outer.end <= owner.source.end
                && boundary.inner.start <= owner.destination.start
                && owner.destination.end <= boundary.inner.end
                && matches!(boundary.inner_target, ParenthesisInner::Expression(expression)
                    if expression.span(self.ast) == boundary.inner)
        });
        let mut needs_trivia_tail = false;
        let mut diagnostic_tail = false;
        let binding = self.comment_run_binding(comments.iter().copied(), |comment| {
            let roles = self.comment_roles(comment);
            if roles.intersects(
                CommentRoles::SUPPRESSION | CommentRoles::FILE_DIRECTIVE | CommentRoles::TYPE_CAST,
            ) {
                return CommentBinding::SourceBound;
            }
            if roles.contains(CommentRoles::DIAGNOSTIC) && !statement_tail {
                return CommentBinding::SourceBound;
            }
            needs_trivia_tail |=
                roles.intersects(CommentRoles::OPTIMIZER | CommentRoles::DIAGNOSTIC);
            diagnostic_tail |= roles.contains(CommentRoles::DIAGNOSTIC);
            CommentBinding::Unbound
        });
        if !needs_trivia_tail || matches!(binding, CommentBinding::SourceBound) {
            return binding;
        }
        let ParenthesisInner::Expression(_) = boundary.inner_target else {
            return CommentBinding::SourceBound;
        };
        let Some(closing) = boundary.outer.end.checked_sub(1) else {
            return CommentBinding::SourceBound;
        };
        if self.ast.source().as_bytes().get(closing as usize) != Some(&b')') {
            return CommentBinding::SourceBound;
        }
        // This complete source packet ends at the real closer. A statement
        // owner can carry it past removed wrappers through its existing tail.
        let mut start = boundary.inner.end;
        let mut on_operand_line = true;
        for comment in comments {
            if comment.span.start < start
                || comment.span.end > closing
                || !self
                    .source(Span::new(start, comment.span.start))
                    .chars()
                    .all(is_source_whitespace)
            {
                return CommentBinding::SourceBound;
            }
            if diagnostic_tail {
                on_operand_line &= self.source_line_breaks(start, comment.span.start) == 0;
                if !on_operand_line && self.comment_roles(*comment).is_empty() {
                    // An own-line ordinary suffix needs this real carrier to
                    // remain attached to the preceding expression.
                    return CommentBinding::SourceBound;
                }
                on_operand_line &=
                    self.source_line_breaks(comment.span.start, comment.span.end) == 0;
            }
            start = comment.span.end;
        }
        if start > closing
            || !self
                .source(Span::new(start, closing))
                .chars()
                .all(is_source_whitespace)
        {
            return CommentBinding::SourceBound;
        }
        CommentBinding::Unbound
    }

    fn source_parentheses_comments(
        &self,
        boundary: SourceParentheses,
    ) -> SourceParenthesesComments<'ast> {
        SourceParenthesesComments {
            head: self
                .source_comments_in_range(Span::new(boundary.outer.start, boundary.inner.start)),
            tail: self.source_comments_in_range(Span::new(boundary.inner.end, boundary.outer.end)),
        }
    }

    /// A source opener separates the packets even when its own trivia is ordinary.
    fn parentheses_separate_annotation_heads(
        &self,
        boundary: SourceParentheses,
        head: &[Comment],
    ) -> bool {
        let head_annotated = head
            .iter()
            .any(|&comment| self.comment_has_target_annotation(comment));
        if !head_annotated && !self.ast.source()[boundary.inner.start as usize..].starts_with('(') {
            return false;
        }
        let opening_trivia = |character| character == '(' || is_source_whitespace(character);
        let start = boundary.outer.start;
        let (before, after) = self.split_source_comments_by_end(start);
        let mut next = start;
        let preceding_optimizer = before
            .iter()
            .rev()
            .take_while(|comment| {
                let gap = self.source(Span::new(comment.span.end, next));
                next = comment.span.start;
                gap.chars().rev().all(opening_trivia)
            })
            .any(|&comment| self.comment_is_optimizer_annotation(comment));
        if !preceding_optimizer || head_annotated {
            return preceding_optimizer;
        }
        let mut previous = start;
        for &comment in after {
            if comment.span.end > boundary.inner.end
                || !self
                    .source(Span::new(previous, comment.span.start))
                    .chars()
                    .all(opening_trivia)
            {
                break;
            }
            if self.comment_has_target_annotation(comment) {
                return true;
            }
            previous = comment.span.end;
        }
        false
    }

    /// The wrapper loop carries this proof to its prospective emitted head.
    /// Foreign packets and tail owners stop that loop instead of retargeting it.
    fn source_parentheses_diagnostic_frontier(
        &self,
        boundary: SourceParentheses,
        emitted_inner: Option<Expr>,
        last_directive_end: Option<u32>,
    ) -> Option<DiagnosticHeadFrontier> {
        let expression = match emitted_inner {
            Some(expression) => expression,
            None => match boundary.inner_target {
                ParenthesisInner::Expression(expression)
                    if expression.span(self.ast) == boundary.inner =>
                {
                    expression
                }
                _ => return None,
            },
        };
        let emitted = expression.span(self.ast);
        if boundary.outer.start >= boundary.inner.start
            || emitted.start < boundary.inner.start
            || emitted.end > boundary.inner.end
            || self.diagnostic_line_is_sensitive(boundary.outer.start)
        {
            return None;
        }
        let comments = self.source_parentheses_comments(boundary);
        let packet = Span::new(
            comments.head.first()?.span.start,
            comments.head.last()?.span.end,
        );
        if !comments.tail.is_empty() {
            return None;
        }
        let coverage =
            self.diagnostic_head_reset_coverage(comments.head, boundary.outer.start, emitted.start);
        // A directive sharing the emitted head's line retains its next-line
        // target through the normal sensitive-line constraints. No inner
        // covered range is transferred through this source frame.
        if coverage.is_none()
            && !last_directive_end
                .is_some_and(|end| self.source_line_breaks(end, emitted.start) == 0)
        {
            return None;
        }
        Some(DiagnosticHeadFrontier {
            packet,
            count: comments.head.len(),
            coverage,
        })
    }

    fn parentheses_separate_diagnostic_lines(&self, boundary: SourceParentheses) -> bool {
        self.parentheses_separate_diagnostic_lines_with_owner(
            boundary,
            DiagnosticParenthesesOwner::default(),
            &[],
        )
    }

    fn parentheses_separate_diagnostic_lines_with_owner(
        &self,
        boundary: SourceParentheses,
        diagnostic_owner: DiagnosticParenthesesOwner,
        tail: &[Comment],
    ) -> bool {
        if !self.diagnostic_range_is_sensitive(boundary.outer) {
            return false;
        }
        // Delimiters can separate covered tokens from the next source line.
        let statement = diagnostic_owner.statement.filter(|owner| {
            owner.source.start <= boundary.outer.start && boundary.outer.end <= owner.source.end
        });
        let statement_opening = statement.is_some_and(|owner| {
            !self.diagnostic_line_is_sensitive(owner.destination.start)
                && !self.diagnostic_line_is_sensitive(owner.destination.end)
        });
        let external_opening = diagnostic_owner
            .external_opening
            .is_some_and(|owner| owner.owns_opening(boundary));
        let opening = !statement_opening
            && !external_opening
            && (self.diagnostic_line_is_sensitive(boundary.outer.start)
                || self.diagnostic_line_is_sensitive(boundary.inner.start))
            && self.line_breaks(boundary.outer.start, boundary.inner.start) != 0;
        if opening {
            return true;
        }
        let closing = self.diagnostic_line_is_sensitive(boundary.inner.end)
            && self.line_breaks(boundary.inner.end, boundary.outer.end) != 0;
        if !closing {
            return false;
        }
        // Only the complete statement owns this vacated closing line. An
        // operand's closer can still keep an outside diagnostic target covered.
        !(statement.is_some()
            && tail.is_empty()
            && self
                .source(Span::new(boundary.inner.end, boundary.outer.end - 1))
                .chars()
                .all(is_source_whitespace))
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
            if !self.ast.is_ts() && self.parenthesis_has_type_cast(pair.span(self.ast).start) {
                break;
            }
            data = self.ast.expr_data(pair.expression(self.ast));
        }
        data
    }

    pub(in crate::formatter) fn parenthesis_has_type_cast(&self, start: u32) -> bool {
        self.source_type_cast(start).is_some()
    }

    /// Compiler documentation keeps every contiguous source owner, unlike a cast's
    /// immediately preceding JSDoc selection.
    fn parenthesis_has_jsdoc_enclosure(&self, start: u32) -> bool {
        if !self.ast.source()[start as usize..].starts_with('(') || !self.has_jsdoc_enclosures() {
            return false;
        }
        let (before, _) = self.split_source_comments_by_end(start);
        let mut next_start = start;
        for &comment in before.iter().rev() {
            if !self
                .source(Span::new(comment.span.end, next_start))
                .chars()
                .rev()
                .all(is_source_whitespace)
            {
                break;
            }
            if self.comment_needs_jsdoc_enclosure(comment) {
                return true;
            }
            next_start = comment.span.start;
        }
        false
    }

    pub(in crate::formatter) fn expression_has_jsdoc_enclosure_head(
        &self,
        mut expression: Expr,
        mut context: ExpressionContext<'ast>,
    ) -> Result<bool, FormatError> {
        if !self.has_jsdoc_enclosures() {
            return Ok(false);
        }
        loop {
            if context.is_verbatim() {
                return Ok(false);
            }
            let data = self.ast.expr_data(expression);
            if let ExprData::ParenthesizedExpression(node) = data {
                if self.parenthesis_has_jsdoc_enclosure(node.span(self.ast).start) {
                    return Ok(true);
                }
                expression = node.expression(self.ast);
                continue;
            }
            let Some((child, child_context)) = self.expression_head_operand(data, context)? else {
                return Ok(false);
            };
            expression = child;
            context = child_context;
        }
    }

    pub(super) fn source_cast_head(&self, expression: Expr) -> Option<ParenthesizedExpression> {
        self.source_cast_head_owner(expression)
            .map(|owner| owner.pair)
    }

    pub(in crate::formatter) fn source_cast_head_owner(
        &self,
        mut expression: Expr,
    ) -> Option<ResolvedSourceCast> {
        if !self.has_type_casts {
            return None;
        }
        loop {
            expression = match self.ast.expr_data(expression) {
                ExprData::ParenthesizedExpression(parenthesized) => {
                    if let Some(annotation) =
                        self.source_type_cast(parenthesized.span(self.ast).start)
                    {
                        return Some(ResolvedSourceCast {
                            pair: parenthesized,
                            annotation,
                        });
                    }
                    parenthesized.expression(self.ast)
                }
                ExprData::MemberExpression(member) => member.object(self.ast),
                ExprData::CallExpression(call) => call.callee(self.ast),
                ExprData::TaggedTemplateExpression(template) => template.tag(self.ast),
                ExprData::ChainExpression(chain) => chain.expression(self.ast),
                _ => return None,
            };
        }
    }

    /// The lexical pair keeps its raw extent while its removed parent's head
    /// is prepared outside the enclosing operation's layout group.
    pub(super) fn prepare_released_source_cast_head(
        &self,
        expression: Expr,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> Option<ReleasedSourceCastHead<'ast>> {
        let removed = content.parentheses?;
        let ExprData::ParenthesizedExpression(cast) = content.data else {
            return None;
        };
        let inner = content.expression;
        let inner_span = inner.span(self.ast);
        let annotation = self.source_type_cast(cast.span(self.ast).start)?;
        if !matches!(removed.head.binding, CommentBinding::BoundTo(target) if target == inner_span)
            || context.protected_head_start.is_some()
        {
            return None;
        }
        let ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(expression) else {
            return None;
        };
        let verbatim_removable = context.content_mode == ContentMode::Verbatim
            && self.verbatim_parentheses_are_removable(pair, context);
        if context.content_mode == ContentMode::Verbatim && !verbatim_removable {
            return None;
        }
        let SourceParenthesesChoice::Content {
            mode,
            ignored_child: None,
        } = self.source_parentheses_choice(pair, context)
        else {
            return None;
        };
        if self.diagnostic_head_has_frame(content, context) {
            return None;
        }
        let comments = self.source_parentheses_comments(removed.source).head;
        if !comments.contains(&annotation) {
            return None;
        }
        Some(ReleasedSourceCastHead {
            source: expression,
            expression: inner,
            resolved: ResolvedExpressionHead {
                head: NodeHead {
                    comments,
                    content_start: inner_span.start,
                    layout: CommentRunLayout::Leading(inner_span.start),
                    gap_end: None,
                },
                binding: removed.head.binding,
            },
            mode,
            verbatim_removable,
        })
    }

    pub(super) fn format_released_source_cast_head(
        &mut self,
        released: ReleasedSourceCastHead<'ast>,
        mut context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionContext<'ast>, FormatError> {
        let comments = released.resolved.head.comments;
        // Only a complete pending packet can move to this emitter. A read-only
        // layout owner can use the source decision before or after this claim.
        if self.comments.pending_suffix(comments) != comments {
            return Ok(context);
        }
        self.comments.claim(comments)?;
        context.expression_start = self.format_expression_head(
            released.expression,
            released.resolved.head,
            released.resolved.binding,
            context.with_content_mode(released.mode),
            writer,
        )?;
        // Preserve the selected source-envelope permission after claiming its
        // head. The original printer still owns this test's raw body and tail.
        context.head_placement.destination = Some(self.allocator.alloc(PreparedHeadDestination {
            expression: released.source,
            context: HeadDestinationContext::new(context, self.for_initializer_span),
            token_target: released.expression.span(self.ast),
            source_pair: Some(PreparedSourcePair {
                choice: SourceParenthesesChoice::Content {
                    mode: released.mode,
                    ignored_child: None,
                },
                verbatim_removable: released.verbatim_removable,
            }),
        }));
        Ok(context)
    }

    fn source_type_cast(&self, start: u32) -> Option<Comment> {
        if !self.has_type_casts || !self.ast.source()[start as usize..].starts_with('(') {
            return None;
        }
        self.source_cast_before(start)
    }

    pub(in crate::formatter) fn source_cast_before(&self, start: u32) -> Option<Comment> {
        if !self.has_type_casts {
            return None;
        }
        let (before, _) = self.split_source_comments_by_end(start);
        self.source_type_cast_before(start, before)
    }

    fn source_type_cast_before(&self, start: u32, comments: &[Comment]) -> Option<Comment> {
        let mut next_start = start;
        for &comment in comments.iter().rev() {
            // Prove adjacency from the opening back to its nearest token, so
            // a distant comment cannot repeatedly rescan a shared blank prefix.
            if !self
                .source(Span::new(comment.span.end, next_start))
                .chars()
                .rev()
                .all(is_source_whitespace)
            {
                break;
            }
            // Ordinary trivia is transparent; a newer JSDoc replaces the older one.
            if self.source(comment.span).starts_with("/**") {
                return self.comment_is_type_cast(comment).then_some(comment);
            }
            next_start = comment.span.start;
        }
        None
    }

    fn source_parentheses_head_binding(
        &self,
        comments: &[Comment],
        boundary: SourceParentheses,
        optimizer_binding: &mut Option<CommentBinding>,
        cast: impl FnMut() -> Option<Comment>,
    ) -> CommentBinding {
        self.source_parentheses_head(comments, boundary, optimizer_binding, None, cast)
            .binding
    }

    fn source_parentheses_head(
        &self,
        comments: &[Comment],
        boundary: SourceParentheses,
        optimizer_binding: &mut Option<CommentBinding>,
        emitted_inner: Option<Expr>,
        mut cast: impl FnMut() -> Option<Comment>,
    ) -> SourceParenthesesHead {
        if comments.is_empty() {
            return SourceParenthesesHead {
                binding: CommentBinding::Unbound,
                lexical_binding: CommentBinding::Unbound,
                has_comments: false,
                diagnostic_frontier: None,
            };
        }
        let function_target = match boundary.inner_target {
            ParenthesisInner::Expression(expression)
                if matches!(
                    self.ast.expr_data(expression),
                    ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
                ) =>
            {
                Some(expression.span(self.ast))
            }
            _ => None,
        };
        let function_binding = |comment: Comment| {
            function_target
                .filter(|_| {
                    let raw = self.source(comment.span);
                    raw.starts_with("/**") && !raw.starts_with("/***")
                })
                .map_or(CommentBinding::Unbound, CommentBinding::BoundTo)
        };
        let mut cast_binding = None;
        let mut last_directive_end = None;
        let resolve = |comment| {
            let roles = self.comment_roles(comment);
            if roles.intersects(CommentRoles::SUPPRESSION | CommentRoles::FILE_DIRECTIVE) {
                return CommentBinding::SourceBound;
            }
            if roles.contains(CommentRoles::DIAGNOSTIC) {
                last_directive_end = Some(comment.span.end);
                return if roles.intersects(CommentRoles::TARGET_ANNOTATION) {
                    CommentBinding::SourceBound
                } else {
                    function_binding(comment)
                };
            }
            let optimizer = if roles.contains(CommentRoles::OPTIMIZER) {
                *optimizer_binding
                    .get_or_insert_with(|| self.source_optimizer_binding(comments, boundary))
            } else {
                CommentBinding::Unbound
            };
            if !roles.contains(CommentRoles::TYPE_CAST) {
                return optimizer.combine(function_binding(comment));
            }
            let binding = *cast_binding.get_or_insert_with(|| {
                if cast().is_none() {
                    return CommentBinding::Unbound;
                }
                let mut expression = match boundary.inner_target {
                    ParenthesisInner::Expression(expression) => expression,
                    ParenthesisInner::SourcePair => return CommentBinding::BoundTo(boundary.inner),
                    ParenthesisInner::Unresolved => return CommentBinding::SourceBound,
                };
                loop {
                    if expression.span(self.ast).start != boundary.inner.start {
                        return CommentBinding::SourceBound;
                    }
                    let data = self.ast.expr_data(expression);
                    if let ExprData::ParenthesizedExpression(node) = data {
                        return CommentBinding::BoundTo(node.span(self.ast));
                    }
                    if let ExprData::ChainExpression(node) = data {
                        expression = node.expression(self.ast);
                        continue;
                    }
                    if let ExprData::CallExpression(node) = data {
                        expression = node.callee(self.ast);
                        continue;
                    }
                    if let ExprData::TaggedTemplateExpression(node) = data {
                        expression = node.tag(self.ast);
                        continue;
                    }
                    if let ExprData::MemberExpression(node) = data {
                        expression = node.object(self.ast);
                        continue;
                    }
                    if let ExprData::ConditionalExpression(node) = data {
                        expression = node.test(self.ast);
                        continue;
                    }
                    if let ExprData::SequenceExpression(node) = data {
                        let Some(first) = node.expressions(self.ast).first() else {
                            return CommentBinding::SourceBound;
                        };
                        expression = self.ast.get_node_in_sub_range(first);
                        continue;
                    }
                    match super::binary::BinaryLike::from_data(data, self.ast) {
                        Some(binary) => expression = binary.left,
                        None => return CommentBinding::Unbound,
                    }
                }
            });
            optimizer.combine(match binding {
                CommentBinding::Unbound => function_binding(comment),
                _ => binding,
            })
        };
        let binding = if function_target.is_none() {
            self.comment_run_binding(comments.iter().copied(), resolve)
        } else {
            CommentBinding::combine_all(comments.iter().copied().map(resolve))
        };
        let diagnostic_frontier = if last_directive_end.is_some()
            && matches!(binding, CommentBinding::Unbound)
            && comments
                .first()
                .is_some_and(|comment| boundary.outer.start < comment.span.start)
            && comments
                .last()
                .is_some_and(|comment| comment.span.end <= boundary.inner.start)
        {
            self.source_parentheses_diagnostic_frontier(boundary, emitted_inner, last_directive_end)
        } else {
            None
        };
        SourceParenthesesHead {
            binding: if last_directive_end.is_some() {
                CommentBinding::SourceBound
            } else {
                binding
            },
            lexical_binding: binding,
            has_comments: !comments.is_empty(),
            diagnostic_frontier,
        }
    }

    /// Resolve only the packet's lexical head, without searching other operands.
    /// Applicable targets retain their source envelope and its continuation boundary.
    fn source_optimizer_binding(
        &self,
        packet: &[Comment],
        boundary: SourceParentheses,
    ) -> CommentBinding {
        let ParenthesisInner::Expression(mut expression) = boundary.inner_target else {
            return CommentBinding::SourceBound;
        };
        // Owners pass a contiguous source-comment slice (or one comment), so
        // its span identifies packet membership without another comment scan.
        let packet_span = packet
            .first()
            .zip(packet.last())
            .map(|(first, last)| Span::new(first.span.start, last.span.end));
        let mut head_start = boundary.inner.start;
        loop {
            if expression.span(self.ast).start != head_start {
                return CommentBinding::SourceBound;
            }
            expression = match self.ast.expr_data(expression) {
                ExprData::ParenthesizedExpression(node) => {
                    // The cast binding independently retains this source pair.
                    // Inspect its head only to prove an optimizer target absent;
                    // callable and foreign semantic frontiers stay source-bound.
                    let child = node.expression(self.ast);
                    let nested = SourceParentheses {
                        outer: node.span(self.ast),
                        inner: child.span(self.ast),
                        inner_target: ParenthesisInner::Expression(child),
                    };
                    let comments = self.source_parentheses_comments(nested);
                    // Another head packet owns a new resolution frontier. A
                    // trailing packet can instead prove its frontier is closed.
                    let outside_packet = |comment: &Comment| {
                        !packet_span.is_some_and(|packet| {
                            packet.start <= comment.span.start && comment.span.end <= packet.end
                        })
                    };
                    if comments.head.iter().any(|comment| {
                        outside_packet(comment) && !self.comment_roles(*comment).is_empty()
                    }) || comments.tail.iter().any(outside_packet)
                        && !self
                            .source_parentheses_tail_binding(comments.tail, nested, None)
                            .allows_relocation(None)
                    {
                        return CommentBinding::SourceBound;
                    }
                    head_start = child.span(self.ast).start;
                    child
                }
                ExprData::CallExpression(_)
                | ExprData::NewExpression(_)
                | ExprData::Function(_)
                | ExprData::ArrowFunctionExpression(_) => {
                    return CommentBinding::SourceBound;
                }
                ExprData::ChainExpression(node) => node.expression(self.ast),
                ExprData::MemberExpression(node) => node.object(self.ast),
                ExprData::ConditionalExpression(node) => node.test(self.ast),
                ExprData::SequenceExpression(node) => {
                    let Some(first) = node.expressions(self.ast).first() else {
                        return CommentBinding::SourceBound;
                    };
                    self.ast.get_node_in_sub_range(first)
                }
                ExprData::IdentifierReference(_)
                | ExprData::StringLiteral(_)
                | ExprData::BooleanLiteral(_)
                | ExprData::NullLiteral(_)
                | ExprData::NumericLiteral(_)
                | ExprData::BigIntLiteral(_)
                | ExprData::RegExpLiteral(_)
                | ExprData::ThisExpression(_)
                | ExprData::MetaProperty(_)
                | ExprData::ArrayExpression(_)
                | ExprData::ObjectExpression(_)
                | ExprData::UnaryExpression(_)
                | ExprData::AwaitExpression(_)
                | ExprData::YieldExpression(_) => {
                    return CommentBinding::Unbound;
                }
                data => match super::binary::BinaryLike::from_data(data, self.ast) {
                    Some(binary) => binary.left,
                    None => return CommentBinding::SourceBound,
                },
            };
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
        let line_comment = tail.as_ref().is_some_and(|tail| {
            tail.comments
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Line)
        });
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
        let child = pair.expression(ast);
        if !matches!(ast.expr_data(child), ExprData::ParenthesizedExpression(_))
            || !self.parenthesis_has_type_cast(start)
        {
            return None;
        }
        let body = self.expression_content(child);
        let context = ExpressionContext::at(ExpressionPosition::Nested).inside_parentheses();
        self.source_parentheses_head_content(body.data, context)
            .leading()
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
            .all(|&comment| {
                let roles = self.comment_roles(comment);
                roles.is_empty() || roles.contains(CommentRoles::SUPPRESSION)
            })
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
        if context.content_mode != ContentMode::Formatted
            || self.diagnostic_range_is_sensitive(parenthesized.span(self.ast))
        {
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
        if self.diagnostic_head_has_frame(&content, context)
            || self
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
            || self.diagnostic_range_is_sensitive(parenthesized.span(self.ast))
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

    pub(in crate::formatter) fn prepare_released_rhs_pair(
        &self,
        expression: Expr,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> Option<&'ast PreparedReleasedRhsPair> {
        let ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(expression) else {
            return None;
        };
        let removed = content.parentheses?;
        let tail = removed.tail?;
        if removed.source.outer != expression.span(self.ast)
            || removed.source.inner != content.expression.span(self.ast)
            || context.content_mode != ContentMode::Formatted
            || context.protected_head_start.is_some()
            || context.head_placement.destination.is_some()
            || !matches!(removed.head.binding, CommentBinding::Unbound)
            || !matches!(removed.head.lexical_binding, CommentBinding::Unbound)
            || self.diagnostic_range_is_sensitive(removed.source.outer)
            || self.expression_has_generated_head_frame(content, context)
            || self.source_exterior_cast_owner(pair).is_some()
            || self.source_operand_frame(content, context).is_some()
        {
            return None;
        }
        let choice = self.source_parentheses_choice_uncached(pair, context);
        if !matches!(
            choice,
            SourceParenthesesChoice::Content {
                mode: ContentMode::Formatted,
                ignored_child: None,
            }
        ) {
            return None;
        }
        Some(self.allocator.alloc(PreparedReleasedRhsPair {
            pair,
            value: content.expression,
            context: HeadDestinationContext::new(context, self.for_initializer_span),
            source_tail_owner: context.source_tail_owner,
            choice,
            tail,
        }))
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

    pub(super) fn binary_operand_keeps_covered_opener(
        &self,
        pair: ParenthesizedExpression,
        context: ExpressionContext<'ast>,
    ) -> bool {
        if !matches!(context.position, ExpressionPosition::BinaryOperand { .. }) {
            return false;
        }
        let Some(line) = self.lint_line_at(pair.span(self.ast).start) else {
            return false;
        };
        let child = pair.expression(self.ast);
        if child.span(self.ast).start < line.end {
            return false;
        }
        let data = match self.ast.expr_data(child) {
            ExprData::ChainExpression(chain) => self.ast.expr_data(chain.expression(self.ast)),
            data => data,
        };
        // The required pair keeps the first operand off the operator's covered line.
        self.expression_is_parenthesized(data, context)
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
        let comments = if self.has_suppression {
            self.source_parentheses_comments(boundary)
        } else {
            SourceParenthesesComments {
                head: &[],
                tail: &[],
            }
        };
        if !self.diagnostic_lines.is_empty() && context.position.checks_whole_operand() {
            let expression = Expr::ParenthesizedExpression(parenthesized);
            let exterior = self.external_expression_opening_owner(expression);
            let content = self.expression_content_with_diagnostic_owner(
                expression,
                DiagnosticParenthesesOwner {
                    external_opening: exterior,
                    ..DiagnosticParenthesesOwner::default()
                },
            );
            if content.checked_operand_needs_opener(exterior) {
                return SourceParenthesesChoice::Retained {
                    kind: RetainedParentheses::Operand,
                    mode: context.content_mode,
                };
            }
        }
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
        if self.binary_operand_keeps_covered_opener(parenthesized, context) {
            return SourceParenthesesChoice::Retained {
                kind: RetainedParentheses::Operand,
                mode: context.content_mode,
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
        if self.parenthesis_has_type_cast(span.start) {
            // A cast pair is part of its ignored source extent, including its trivia.
            if context.content_mode == ContentMode::Verbatim {
                return SourceParenthesesChoice::Verbatim;
            }
            return SourceParenthesesChoice::Retained {
                kind: RetainedParentheses::Cast,
                mode: context.content_mode,
            };
        }
        if self.parenthesis_has_jsdoc_enclosure(span.start) {
            if context.content_mode == ContentMode::Verbatim {
                return SourceParenthesesChoice::Verbatim;
            }
            return SourceParenthesesChoice::Retained {
                kind: RetainedParentheses::JsDoc,
                mode: context.content_mode,
            };
        }
        let gap_can_keep_covered_opener = matches!(
            context.position,
            ExpressionPosition::RestrictedArgument | ExpressionPosition::YieldArgument
        ) || context.is_computed_member_receiver()
            && matches!(
                child_data,
                ExprData::BinaryExpression(_) | ExprData::LogicalExpression(_)
            );
        if gap_can_keep_covered_opener
            && context.parentheses_owner == ParenthesesOwner::Expression
            && self
                .coverage_lines
                .retains_gap(Span::new(span.start, span.start))
            && self.source_line_breaks(span.start + 1, child_span.start) != 0
        {
            // Dropping this opener can move the real operand onto its covered line.
            return SourceParenthesesChoice::Retained {
                kind: RetainedParentheses::Coverage,
                mode: context.content_mode,
            };
        }
        if self.covered_terminal_parentheses(boundary, || self.source_comments_in_range(trailing)) {
            return SourceParenthesesChoice::Retained {
                kind: RetainedParentheses::Lint(LintOperandBody::Formatted),
                mode: context.content_mode,
            };
        }
        let source_head_owns_suppression_line = || {
            self.suppressed_comment_runs(comments.head, child_span.start)
                .any(|(run, position)| {
                    matches!(position, SuppressionPosition::OwnLine)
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
        if let ExprData::ParenthesizedExpression(inner) = self.ast.expr_data(child)
            && self.parenthesis_has_type_cast(child_span.start)
            && self.parentheses_content_mode(
                SourceParentheses {
                    outer: child_span,
                    inner: inner.expression(self.ast).span(self.ast),
                    inner_target: ParenthesisInner::Expression(inner.expression(self.ast)),
                },
                context.content_mode,
            ) == ContentMode::Verbatim
            && self
                .source_shift_operand_needs_grammar_barrier(self.ast.expr_data(child), context)
                .unwrap_or(true)
        {
            // Keep the actual grammar enclosure around an opaque cast child.
            // A removed parent cannot be replaced inside the ignored source pair;
            // an unrecognized grammar boundary also keeps its source enclosure.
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
                if !comments.head.is_empty() || !comments.tail.is_empty() {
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
            && (!self.options.experimental_ternaries
                || !comments.head.is_empty()
                || !comments.tail.is_empty())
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
                || self.parentheses_separate_diagnostic_lines(boundary)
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

    /// Keep the closer when releasing its tail would separate the final token
    /// from the marker or remove the line owned by a next-line marker.
    fn covered_terminal_parentheses(
        &self,
        boundary: SourceParentheses,
        comments: impl FnOnce() -> &'ast [Comment],
    ) -> bool {
        if !self
            .expression_line_context
            .covered_item()
            .is_some_and(|covered| {
                boundary.inner.end <= covered.line.start
                    && covered.endpoints.start < boundary.outer.end
                    && boundary.outer.end <= covered.endpoints.end
            })
        {
            return false;
        }
        let comments = comments();
        comments.last().is_some_and(|last| {
            last.kind == CommentKind::Line
                || self.source_line_breaks(boundary.inner.end, last.span.end) != 0
                || comments.iter().any(|comment| {
                    self.is_next_line_directive(comment.span)
                        && self.source_line_breaks(comment.span.end, boundary.outer.end - 1) == 1
                })
        })
    }

    /// The signed operand can inspect the literal even when the list keeps
    /// an enclosing pair for its terminal line.
    pub(super) fn covered_terminal_parentheses_child(
        &self,
        pair: ParenthesizedExpression,
    ) -> Option<Expr> {
        let child = pair.expression(self.ast);
        let boundary = SourceParentheses {
            outer: pair.span(self.ast),
            inner: child.span(self.ast),
            inner_target: ParenthesisInner::Expression(child),
        };
        self.covered_terminal_parentheses(boundary, || {
            self.source_parentheses_comments(boundary).tail
        })
        .then_some(child)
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
        mut context: ExpressionContext<'ast>,
        entry: P,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        if prepared.is_none()
            && matches!(context.position, ExpressionPosition::Statement(_))
            && context.content_mode == ContentMode::Formatted
            && expression.is_parenthesized_expression(self.ast)
        {
            prepared = Some(self.expression_content_for_position(expression, context.position));
        }
        if context.content_mode == ContentMode::Formatted && !self.diagnostic_lines.is_empty() {
            let content = prepared.unwrap_or_else(|| self.expression_content(expression));
            context = self.with_head_scope(context, &content);
            // A diagnostic can affect the whole operand, but only an actual
            // head packet or source pair needs a placement decision.
            if !resolved.head.comments.is_empty()
                || content.parentheses.is_some()
                || expression.is_parenthesized_expression(self.ast)
            {
                return self.format_diagnostic_expression_head_and_content(
                    expression, content, resolved, context, entry, writer,
                );
            }
            prepared = Some(content);
        }
        // An empty head has no packet or diagnostic enclosure to place.
        if !resolved.head.comments.is_empty()
            || matches!(resolved.binding, CommentBinding::SourceBound)
            || context
                .protected_head_start
                .is_some_and(|start| start == expression.span(self.ast).start)
        {
            return self.format_expression_head_enclosure_with_entry(
                expression,
                prepared,
                PreparedHeadEnclosure {
                    resolved,
                    frame: None,
                    exterior: None,
                },
                context,
                entry,
                writer,
            );
        }
        // Move the prepared content directly into the body on the normal
        // path. Only a flat layout needs to capture it in a closure.
        match self.expression_layout(expression) {
            super::ExpressionLayout::Normal => self
                .format_expression_content_with_entry(expression, prepared, context, entry, writer),
            super::ExpressionLayout::Flat => writer.flat(|writer| {
                self.format_expression_content_with_entry(
                    expression, prepared, context, entry, writer,
                )
            }),
        }
    }

    /// Diagnostic source ownership prepares its complete head before printing.
    fn format_diagnostic_expression_head_and_content<P: ExpressionEntry<'ast>>(
        &mut self,
        expression: Expr,
        content: ExpressionContent,
        resolved: ResolvedExpressionHead<'ast>,
        context: ExpressionContext<'ast>,
        entry: P,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        if let Some(comments) =
            self.prepare_diagnostic_jsx_initializer_head(&content, resolved.head.comments, context)
        {
            let core = content.expression;
            let span = core.span(self.ast);
            let remaining = self.comments.claim_pending(comments)?;
            let comments = resolved.head.comments.first().map_or(remaining, |first| {
                let start =
                    comments.partition_point(|comment| comment.span.start < first.span.start);
                &comments[start..]
            });
            return self
                .format_optional_jsx_head_frame(
                    OptionalJsxHeadFrame {
                        span: Span::new(
                            comments
                                .first()
                                .map_or(span.start, |comment| comment.span.start),
                            span.end,
                        ),
                        expression: core,
                        content: Some(ExpressionContent::bare(core, content.data)),
                        head: ResolvedExpressionHead {
                            head: NodeHead {
                                comments,
                                content_start: span.start,
                                layout: CommentRunLayout::RetainedLeading(span.start),
                                gap_end: None,
                            },
                            binding: resolved.binding,
                        },
                    },
                    context,
                    writer,
                    |_, _| Ok(()),
                )
                .map(ExpressionOutput::closed);
        }
        let frame = self
            .prepare_diagnostic_head_frame(&content, context)
            .map(|frame| self.prepare_diagnostic_head_placement(frame, &resolved.head));
        let exterior = if frame.is_none()
            && self.may_have_exterior_casts()
            && let ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(expression)
        {
            self.prepare_exterior_cast(pair, context)
        } else {
            None
        };
        // An empty head has no packet to place. Source-bound and inherited
        // protected heads still need the enclosing owner's placement proof.
        if frame.is_some()
            || exterior.is_some()
            || !resolved.head.comments.is_empty()
            || matches!(resolved.binding, CommentBinding::SourceBound)
            || context
                .protected_head_start
                .is_some_and(|start| start == expression.span(self.ast).start)
        {
            return self.format_expression_head_enclosure_with_entry(
                expression,
                Some(content),
                PreparedHeadEnclosure {
                    resolved,
                    frame,
                    exterior: exterior.as_ref(),
                },
                context,
                entry,
                writer,
            );
        }
        self.expression_layout(expression).write(writer, |writer| {
            self.format_expression_content_with_entry(
                expression,
                Some(content),
                context,
                entry,
                writer,
            )
        })
    }

    pub(super) fn expression_head_has_optional_jsx_frame(
        &self,
        has_comments: bool,
        data: impl FnOnce() -> ExprData,
        binding: CommentBinding,
        context: ExpressionContext<'ast>,
    ) -> bool {
        has_comments
            && matches!(binding, CommentBinding::Unbound)
            && context.content_mode == ContentMode::Formatted
            && Self::jsx_expression_has_optional_frame(context)
            && matches!(data(), ExprData::JsxElement(_) | ExprData::JsxFragment(_))
    }

    pub(super) fn format_optional_jsx_head_frame(
        &mut self,
        frame: OptionalJsxHeadFrame<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
        prefix: impl FnOnce(&mut Self, &mut Writer<'ast>) -> Result<(), FormatError>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let OptionalJsxHeadFrame {
            span,
            expression,
            content: prepared,
            head: ResolvedExpressionHead { head, binding },
        } = frame;
        let head = NodeHead {
            layout: match head.layout {
                layout @ CommentRunLayout::RetainedLeading(_) => layout,
                _ => CommentRunLayout::GroupedLeading(head.gap_end.unwrap_or(head.content_start)),
            },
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
        self.format_jsx_expression(span, context, writer, |formatter, writer| {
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

    fn format_expression_head_enclosure(
        &mut self,
        expression: Expr,
        prepared: Option<ExpressionContent>,
        plan: PreparedHeadEnclosure<'ast, '_>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_expression_head_enclosure_with_raw_end(
            expression, prepared, plan, context, writer,
        )
        .map(|output| output.pending)
    }

    fn format_expression_head_enclosure_with_raw_end(
        &mut self,
        expression: Expr,
        prepared: Option<ExpressionContent>,
        plan: PreparedHeadEnclosure<'ast, '_>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.format_expression_head_enclosure_with_entry(
            expression,
            prepared,
            plan,
            context,
            OrdinaryExpressionEntry,
            writer,
        )
    }

    fn format_expression_head_enclosure_with_entry<P: ExpressionEntry<'ast>>(
        &mut self,
        expression: Expr,
        mut prepared: Option<ExpressionContent>,
        plan: PreparedHeadEnclosure<'ast, '_>,
        mut context: ExpressionContext<'ast>,
        entry: P,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let _scope = self.shared_recursion_scope(expression)?;
        let PreparedHeadEnclosure {
            resolved,
            frame,
            exterior,
        } = plan;
        let ResolvedExpressionHead { head, binding } = resolved;
        if let Some(last) = head.comments.last() {
            // The caller can supply an interior prefix from removed openers.
            // Carry that ownership when the expression delegates its lexical head.
            context.claimed_head_end = context.claimed_head_end.max(last.span.end);
        }
        let binding = context.resolve_emitted_head_binding(&head, binding);
        if let Some((frame, mut content)) =
            frame.and_then(|frame| prepared.take().map(|content| (frame, content)))
        {
            // A newly selected frame invalidates a different gap destination
            // before even an exterior prefix can print.
            context.head_placement.destination = None;
            let frame = match frame {
                PreparedDiagnosticHeadFrame::Inside(frame) => frame,
                PreparedDiagnosticHeadFrame::BeforeGenerated { prefix, packet } => {
                    let inner = content.expression;
                    let start = inner.span(self.ast).start;
                    let packet = match packet {
                        DiagnosticHeadLease::Claimed(packet) => packet,
                        DiagnosticHeadLease::Pending(packet) => {
                            self.comments.claim(packet)?;
                            packet
                        }
                    };
                    if !prefix.is_empty() {
                        context.expression_start = self.format_expression_head(
                            expression,
                            NodeHead {
                                comments: prefix,
                                content_start: packet[0].span.start,
                                layout: head.layout,
                                gap_end: head.gap_end.map(|_| packet[0].span.start),
                            },
                            binding,
                            context,
                            writer,
                        )?;
                    }
                    context.expression_start = self.format_expression_head(
                        inner,
                        NodeHead {
                            comments: packet,
                            content_start: start,
                            layout: CommentRunLayout::Leading(start),
                            gap_end: None,
                        },
                        CommentBinding::SourceBound,
                        context,
                        writer,
                    )?;
                    // The actual grammar pair keeps first-code and closing
                    // coverage, even though its unbound packet prints outside.
                    content.parentheses = None;
                    context.protected_head_start = Some(start);
                    return self.format_parenthesized_expression_output(
                        inner,
                        Some(content),
                        PreparedPairHead::Grammar(NodeHead {
                            comments: &[],
                            content_start: start,
                            layout: CommentRunLayout::FlatLeading(start),
                            gap_end: None,
                        }),
                        context,
                        writer,
                    );
                }
            };
            let lease = frame.frontier.split(head.comments);
            let source_head = self.source_parentheses_comments(frame.boundary).head;
            let prefix = lease.map_or_else(
                || {
                    let count = head
                        .comments
                        .partition_point(|comment| comment.span.end <= frame.frontier.packet.start);
                    &head.comments[..count]
                },
                |(prefix, _)| prefix,
            );
            // A foreign prefix stays outside the frame. The source packet is
            // still retained when the caller supplied only an exterior head.
            if !prefix.is_empty() {
                context.expression_start = self.format_expression_head(
                    expression,
                    NodeHead {
                        comments: prefix,
                        content_start: frame.boundary.outer.start,
                        layout: head.layout,
                        gap_end: head.gap_end.map(|_| frame.boundary.outer.start),
                    },
                    binding,
                    context,
                    writer,
                )?;
            }
            let inner = content.expression;
            // This physical frame now owns the envelope. Render the actual
            // prepared child once, rather than replaying its old source pair.
            content.parentheses = None;
            if matches!(frame.kind, DiagnosticHeadFrameKind::Generated)
                && let Some((_, packet)) = lease
            {
                context.protected_head_start = Some(head.content_start);
                return self.format_parenthesized_expression_output(
                    inner,
                    Some(content),
                    PreparedPairHead::Grammar(NodeHead {
                        comments: packet,
                        ..head
                    }),
                    context,
                    writer,
                );
            }
            return self
                .format_retained_source_parentheses(
                    RetainedSourceParentheses {
                        boundary: frame.boundary,
                        prepared_head: Some(lease.map_or(source_head, |(_, packet)| packet)),
                        kind: RetainedParentheses::Annotation,
                        hug: false,
                        leading_mode: None,
                    },
                    context,
                    writer,
                    |formatter, context, writer| {
                        formatter.format_expression_prepared(inner, Some(content), context, writer)
                    },
                )
                .map(ExpressionOutput::closed);
        }
        if !head.comments.is_empty() {
            context.arrow_layout = context.arrow_layout.with_leading_comments();
        }
        if self.has_type_casts
            && !head.comments.is_empty()
            && matches!(binding, CommentBinding::Unbound)
            && context.content_mode == ContentMode::Formatted
        {
            let content = prepared.get_or_insert_with(|| self.expression_content(expression));
            if let ExprData::SequenceExpression(sequence) = content.data
                && self.sequence_head_has_source_cast(sequence)
                && self.expression_is_parenthesized(content.data, context)
            {
                return self.format_parenthesized_expression_output(
                    expression,
                    prepared,
                    PreparedPairHead::Grammar(head),
                    context,
                    writer,
                );
            }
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
                        span: Span::new(head.comments[0].span.start, expression.span(self.ast).end),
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
        // Added readability pairs have their own placement proof; the source
        // binding still owns ASI and diagnostic line constraints.
        let pair_binding = self.optional_nullish_head_binding(
            head.comments,
            || {
                let span = expression.span(self.ast);
                SourceParentheses {
                    outer: span,
                    inner: span,
                    inner_target: ParenthesisInner::Expression(expression),
                }
            },
            binding,
        );
        let protected_head = context
            .protected_head_start
            .is_some_and(|start| start == expression.span(self.ast).start);
        let nullish_operand = context.parentheses_owner == ParenthesesOwner::Expression
            && (!head.comments.is_empty()
                || matches!(pair_binding, CommentBinding::SourceBound)
                || protected_head)
            && self.is_nullish_conditional_operand(
                prepared
                    .get_or_insert_with(|| self.expression_content(expression))
                    .data,
                context.position,
            );
        if nullish_operand
            && (matches!(pair_binding, CommentBinding::SourceBound) || protected_head)
        {
            // The enclosing owner withholds this optional pair to preserve its
            // complete source packet's adjacency to the actual lexical head.
            context.parentheses_owner = ParenthesesOwner::Parent;
        }
        let enclosure_binding = if nullish_operand {
            pair_binding
        } else {
            binding
        };
        let inner_cast =
            if context.content_mode == ContentMode::Formatted
                && matches!(enclosure_binding, CommentBinding::SourceBound)
            {
                self.source_type_cast(head.content_start).and_then(|annotation| {
                if !matches!(
                    self.expression_head_binding(std::slice::from_ref(&annotation), expression),
                    CommentBinding::BoundTo(target) if target != expression.span(self.ast)
                ) {
                    return None;
                }
                head.comments.iter().position(|comment| *comment == annotation)
            })
            } else {
                None
            };
        let generated = if self.has_type_casts
            && !head.comments.is_empty()
            && matches!(binding, CommentBinding::Unbound)
            && context.content_mode == ContentMode::Formatted
            && context.parentheses_owner == ParenthesesOwner::Expression
        {
            let content = prepared.get_or_insert_with(|| self.expression_content(expression));
            self.generated_enclosure_owner(
                expression,
                content.data,
                head.comments,
                head.content_start,
                binding,
                context,
            )
        } else {
            None
        };
        // Diagnostic-only protection does not bind a lexical head. A local
        // packet is prepared against the sequence's actual first source value.
        let source_sequence_frame = if !head.comments.is_empty()
            && matches!(enclosure_binding, CommentBinding::SourceBound)
            && context.content_mode == ContentMode::Formatted
            && context.parentheses_owner == ParenthesesOwner::Expression
        {
            let content = prepared.get_or_insert_with(|| self.expression_content(expression));
            if let ExprData::SequenceExpression(sequence) = content.data
                && content.expression == expression
                && content.parentheses.is_none()
                && self.expression_is_parenthesized(content.data, context)
                && head.comments.iter().all(|&comment| {
                    let roles = self.comment_roles(comment);
                    !roles.contains(CommentRoles::FILE_DIRECTIVE)
                        && !roles.contains(CommentRoles::SUPPRESSION)
                })
                && let Some(first) = sequence.expressions(self.ast).first()
            {
                let first = self.ast.get_node_in_sub_range(first);
                matches!(
                    self.prepare_expression_source_head(head.comments, first)
                        .lexical_binding,
                    CommentBinding::SourceBound
                )
            } else {
                false
            }
        } else {
            false
        };
        let parenthesize_head = !head.comments.is_empty()
            && (matches!(enclosure_binding, CommentBinding::BoundTo(_))
                || inner_cast.is_some()
                || source_sequence_frame
                || generated.is_some()
                    && !matches!(
                        prepared.as_ref().map(|content| content.data),
                        Some(ExprData::SequenceExpression(_))
                    ))
            && context.parentheses_owner == ParenthesesOwner::Expression
            && self.expression_is_parenthesized(
                prepared
                    .get_or_insert_with(|| self.expression_content(expression))
                    .data,
                context,
            );
        if parenthesize_head {
            // A first-member target keeps its own lexical pair. Only a target
            // equal to this prepared whole envelope owns the new pair's body.
            let inner_target = matches!(enclosure_binding, CommentBinding::BoundTo(target)
                if target != expression.span(self.ast)
                    && !prepared.as_ref().is_some_and(|content|
                        target == content.expression.span(self.ast)
                            || content.parentheses.is_some_and(|removed|
                                target == removed.source.outer)));
            let grammar_body = inner_cast.is_some() || inner_target;
            if source_sequence_frame {
                // The mandatory sequence frame encloses the complete source
                // packet; its first value keeps the original lexical head.
                context.protected_head_start = Some(head.content_start);
            }
            let head = if let Some(index) = inner_cast {
                // Source constraints and a cast's inner target are independent:
                // keep the prefix outside, and the cast inside the added pair.
                let prefix = &head.comments[..index];
                context.expression_start = self.format_expression_head(
                    expression,
                    NodeHead {
                        comments: prefix,
                        content_start: head.comments[index].span.start,
                        layout: head.layout,
                        gap_end: head.gap_end.map(|_| head.comments[index].span.start),
                    },
                    binding,
                    context,
                    writer,
                )?;
                if context.expression_start.needs_asi_guard() {
                    writer.text(";");
                    context.expression_start = ExpressionStart::StatementGuarded;
                }
                context.protected_head_start = Some(head.content_start);
                NodeHead {
                    comments: &head.comments[index..],
                    ..head
                }
            } else {
                head
            };
            return self.format_parenthesized_expression_output(
                expression,
                prepared,
                if source_sequence_frame {
                    PreparedPairHead::SourceBoundGrammar(head)
                } else if grammar_body {
                    PreparedPairHead::Grammar(head)
                } else {
                    PreparedPairHead::Lexical(head)
                },
                context,
                writer,
            );
        }
        if !head.comments.is_empty() && !matches!(pair_binding, CommentBinding::Unbound) {
            context.protected_head_start = Some(expression.span(self.ast).start);
        }
        if !head.comments.is_empty() {
            // Only an exterior packet can join a released head. Inspect a
            // replacement frame only after finding a removed, commented pair.
            let released_head = prepared
                .as_ref()
                .and_then(|content| {
                    let removed = content.parentheses?;
                    (removed.head.has_comments
                        && context.content_mode == ContentMode::Formatted
                        && context.parentheses_owner == ParenthesesOwner::Expression
                        && !self.expression_has_generated_head_frame(content, context))
                    .then(|| self.source_parentheses_comments(removed.source).head)
                })
                // The retained real cast owns the released annotation lease.
                // Its exterior head must choose the ASI owner before printing.
                .or_else(|| exterior.as_ref().map(|plan| plan.head.head.comments))
                .unwrap_or(&[]);
            context.expression_start = self.format_expression_head_with_released_comments(
                expression,
                head,
                binding,
                released_head,
                context,
                writer,
            )?;
        }
        if let Some(owner) = generated
            && matches!(
                prepared.as_ref().map(|content| content.data),
                Some(ExprData::SequenceExpression(_))
            )
        {
            return self
                .format_generated_enclosure(owner, prepared, context, writer)
                .map(ExpressionOutput::closed);
        }
        self.expression_layout(expression).write(writer, |writer| {
            if let Some(exterior) = exterior {
                self.format_exterior_cast(exterior, context, entry, writer)
            } else {
                self.format_expression_content_with_entry(
                    expression, prepared, context, entry, writer,
                )
            }
        })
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
            if matches!(position, ExpressionPosition::ParenthesizedUnaryArgument(_)) {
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
        let body = self.unary_frame_body_context(
            unary.operator(self.ast),
            content.data,
            ContentMode::Formatted,
        );
        (body.parentheses_owner == ParenthesesOwner::Expression).then_some(inner)
    }

    /// The outer pair holds the comments. The operand's grammar inside
    /// that pair is the same for source comments and released comments.
    pub(super) fn unary_frame_body_context(
        &self,
        operator: UnaryOperator,
        data: ExprData,
        mode: ContentMode,
    ) -> ExpressionContext<'ast> {
        let position = ExpressionPosition::ParenthesizedUnaryArgument(operator);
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
            ExpressionPosition::UnaryArgument(operator) => {
                let body = self.unary_frame_body_context(operator, data, context.content_mode);
                (body.parentheses_owner == ParenthesesOwner::Expression).then_some(body)
            }
            _ => None,
        };
        let inner = if required {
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
                inner,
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
            ExpressionPosition::ParenthesizedUnaryArgument(_)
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
        context: ExpressionContext<'ast>,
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
        self.format_expression_body(content, context, entry, parenthesize, None, writer)
    }

    /// A recording boundary enters here with the operand already resolved.
    /// Ordinary expressions write directly without collecting a layout.
    #[inline(always)]
    fn format_expression_body<P: ExpressionEntry<'ast>>(
        &mut self,
        content: ExpressionContent,
        mut context: ExpressionContext<'ast>,
        entry: P,
        parenthesize: bool,
        layout: Option<&mut OperandLayout<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let expression = content.expression;
        let data = content.data;
        if let ExprData::SequenceExpression(sequence) = data {
            let _scope = self.shared_recursion_scope(sequence)?;
            return self.format_sequence_output(sequence, &[], context, layout, writer);
        }
        if parenthesize {
            context = context
                .with_punctuation_destination(
                    crate::formatter::comments::PunctuationDestination::Local,
                )
                .with_body_opening(BodyOpening::Plain);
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
                context,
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
                    context,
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
                self.format_binary_output(binary, context, BinaryLayout::Grouped, writer)?;
            if parenthesize {
                writer.text(")");
                return Ok(ExpressionOutput::closed(output.pending));
            }
            return Ok(output);
        }
        if let ExprData::ConditionalExpression(conditional) = data
            && parenthesize
            && Self::conditional_grammar_pair_is_enclosed(context)
        {
            let _scope = self.recursion_scope(conditional)?;
            return self
                .format_conditional_enclosed(conditional, context, writer)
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
        // Leaves finish here without entering the recursive node dispatcher.
        let output = match data {
            ExprData::IdentifierReference(node) => {
                writer.text(self.ast.get_utf8(node.name(self.ast)));
                ExpressionOutput::closed(None)
            }
            ExprData::BooleanLiteral(node) => {
                writer.text(if node.value(self.ast) {
                    "true"
                } else {
                    "false"
                });
                ExpressionOutput::closed(None)
            }
            ExprData::NullLiteral(_) => {
                writer.text("null");
                ExpressionOutput::closed(None)
            }
            ExprData::StringLiteral(node) => {
                self.format_string_literal(node, StringContext::Expression, writer);
                ExpressionOutput::closed(None)
            }
            ExprData::NumericLiteral(node) => {
                self.format_numeric_literal(node, writer);
                ExpressionOutput::closed(None)
            }
            ExprData::BigIntLiteral(node) => {
                self.format_bigint_literal(node, writer);
                ExpressionOutput::closed(None)
            }
            ExprData::RegExpLiteral(node) => {
                self.format_regexp_literal(node, writer);
                ExpressionOutput::closed(None)
            }
            ExprData::Super(_) => {
                writer.text("super");
                ExpressionOutput::closed(None)
            }
            ExprData::PrivateIdentifier(identifier) => {
                writer.text("#");
                writer.text(self.ast.get_utf8(identifier.name(self.ast)));
                ExpressionOutput::closed(None)
            }
            ExprData::ThisExpression(_) => {
                writer.text("this");
                ExpressionOutput::closed(None)
            }
            ExprData::MetaProperty(node) => {
                self.format_meta_property(node, writer)?;
                ExpressionOutput::closed(None)
            }
            _ => self.format_recursive_expression_data(
                expression,
                data,
                context,
                parenthesize,
                entry,
                writer,
            )?,
        };
        if parenthesize {
            let (tail, close_on_next_line) = self.format_parentheses_tail(
                context.source_parentheses_tail,
                output.pending,
                writer,
            )?;
            if close_on_next_line {
                writer.hard_line();
            }
            writer.text(")");
            Ok(ExpressionOutput::closed(tail))
        } else {
            Ok(ExpressionOutput {
                pending: output.pending,
                right_edge: output.right_edge,
                punctuation_tail: output.punctuation_tail,
            })
        }
    }

    pub(super) fn format_expression_head(
        &self,
        expression: Expr,
        head: NodeHead<'ast>,
        binding: CommentBinding,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionStart, FormatError> {
        self.format_expression_head_with_released_comments(
            expression,
            head,
            binding,
            &[],
            context,
            writer,
        )
    }

    fn format_expression_head_with_released_comments(
        &self,
        expression: Expr,
        mut head: NodeHead<'ast>,
        binding: CommentBinding,
        released: &[Comment],
        mut context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionStart, FormatError> {
        let binding = context.resolve_emitted_head_binding(&head, binding);
        let prefix_gap_end = head.gap_end;
        if let Some(guard) = context
            .expression_start
            .guard_at_comments(self, expression, &context, &mut head, binding, released)?
        {
            let (prefix, protected) = head.comments.split_at(guard.prefix_len);
            self.format_node_head(
                NodeHead {
                    comments: prefix,
                    content_start: protected[0].span.start,
                    layout: head.layout,
                    gap_end: prefix_gap_end.map(|_| protected[0].span.start),
                },
                ExpressionStart::None,
                writer,
            )?;
            guard.write(context.expression_start, writer);
            context.expression_start = ExpressionStart::StatementGuarded;
            head.comments = protected;
        }
        let mut join_function_head = context.content_mode == ContentMode::Formatted
            && matches!(self.ast.expr_data(expression), ExprData::Function(_))
            && matches!(head.layout, CommentRunLayout::Source)
            && head.gap_end == Some(expression.span(self.ast).start)
            && head.comments.last().is_some_and(|comment| {
                self.line_breaks(comment.span.start, comment.span.end) == 0
                    && self.line_breaks(comment.span.end, expression.span(self.ast).start) == 1
                    && self.line_constraint(comment.span.end, expression.span(self.ast).start)
                        == LineConstraint::Unconstrained
            });
        let mut has_directive = false;
        if join_function_head
            || context.content_mode == ContentMode::Formatted
                && context.head_placement.gaps.is_some()
        {
            for &comment in head.comments {
                has_directive |= self.comment_directive(comment).is_some();
                if join_function_head {
                    join_function_head = !has_directive
                        && comment.kind == CommentKind::Block
                        && self.comment_roles(comment).is_empty()
                        && !self.comment_is_jsdoc_binding(comment);
                }
                if has_directive && !join_function_head {
                    break;
                }
            }
        }
        let mut head = self.canonical_head_gap_with_directive(
            expression,
            head,
            binding,
            context,
            has_directive,
        );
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
            || self.expression_has_generated_head_frame(content, context)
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
        let has_directive = context.content_mode == ContentMode::Formatted
            && context.head_placement.gaps.is_some()
            && head
                .comments
                .iter()
                .any(|comment| self.comment_directive(*comment).is_some());
        self.canonical_head_gap_with_directive(expression, head, binding, context, has_directive)
    }

    fn canonical_head_gap_with_directive(
        &self,
        expression: Expr,
        head: NodeHead<'ast>,
        binding: CommentBinding,
        context: ExpressionContext<'ast>,
        has_directive: bool,
    ) -> NodeHead<'ast> {
        if context.content_mode == ContentMode::Formatted
            && let Some(gap) = context.head_placement.gaps
            && !has_directive
        {
            let source_adjacent = context.head_placement.destination.is_some_and(|owner| {
                owner.keeps_source_token()
                    && owner.expression == expression
                    && self.head_destination_matches(owner, context)
                    && !matches!(binding, CommentBinding::BoundTo(target)
                        if target != owner.token_target)
                    && !self.expression_has_generated_head_frame(
                        &ExpressionContent {
                            expression,
                            data: self.ast.expr_data(expression),
                            parentheses: None,
                        },
                        context,
                    )
            });
            gap.apply(head, binding, source_adjacent)
        } else {
            head
        }
    }

    pub(in crate::formatter) fn format_node_head(
        &self,
        head: NodeHead<'ast>,
        mut start: ExpressionStart,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionStart, FormatError> {
        if head.comments.is_empty() {
            return Ok(start);
        }
        if start.needs_statement_guard()
            && (self.parenthesis_has_type_cast(head.content_start)
                || self.parenthesis_has_jsdoc_enclosure(head.content_start))
        {
            start.write_statement_guard(writer);
            start = ExpressionStart::None;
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
        let source_pair = entry.plan().and_then(|plan| match plan {
            PreparedExpressionPlan::Released { pair, .. } => Some(*pair),
            _ => None,
        });
        if let Some(frame) = entry.plan().and_then(|plan| match plan {
            PreparedExpressionPlan::Annotation(frame)
                if frame.matches_owner(parenthesized, context, self.for_initializer_span) =>
            {
                Some(*frame)
            }
            _ => None,
        }) {
            debug_assert!(source_pair.is_none());
            return self
                .format_prepared_annotation_parentheses(frame, context, writer)
                .map(ExpressionOutput::closed);
        }
        if let Some(plan) = self.prepare_exterior_cast(parenthesized, context) {
            debug_assert!(source_pair.is_none());
            return self.format_exterior_cast(&plan, context, entry, writer);
        }
        let choice = if let Some(plan) = source_pair {
            debug_assert!(plan.pair == parenthesized);
            debug_assert!(
                plan.context == HeadDestinationContext::new(context, self.for_initializer_span)
                    && plan.source_tail_owner == context.source_tail_owner
            );
            plan.choice
        } else {
            self.source_parentheses_choice(parenthesized, context)
        };
        let ignored_child = match choice {
            SourceParenthesesChoice::Verbatim => {
                let copied_raw_end = self.format_verbatim_expression_with_raw_end(
                    Expr::ParenthesizedExpression(parenthesized),
                    context,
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
            self.expression_content(Expr::ParenthesizedExpression(parenthesized))
        });
        if let Some(plan) = source_pair {
            debug_assert!(plan.value == content.expression);
        }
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
        let terminal_close = content.parentheses.and_then(|removed| {
            let owner = self.released_terminal_close(removed.source.outer, removed.source.inner)?;
            (mode == ContentMode::Formatted
                && ignored_child.is_none()
                // An operand returns its trailing packet to the surrounding
                // expression. A complete statement owns that packet itself.
                && (removed.tail.is_none() || matches!(context.position, ExpressionPosition::Statement(_)))
                && context.parentheses_owner == ParenthesesOwner::Expression
                && !self.expression_has_generated_head_frame(&content, context))
            .then_some(owner)
        });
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
        let mut output = self.with_terminal_close(terminal_close, |formatter| {
            formatter.format_source_content_with_entry(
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
        })?;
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
            Some(PreparedExpressionPlan::Released {
                following_unary: Some(unary),
                ..
            }) => {
                let following = PreparedExpressionPlan::Unary(unary);
                self.format_expression_leading_with_plan(
                    expression, None, resolved, context, &following, writer,
                )
            }
            Some(PreparedExpressionPlan::Released {
                following_unary: None,
                ..
            })
            | None => self.format_expression_leading_prepared_with_raw_end(
                expression, None, resolved, context, writer,
            ),
            Some(plan) => self.format_expression_leading_with_plan(
                expression, None, resolved, context, plan, writer,
            ),
        }
    }

    fn prepare_exterior_cast_owner(
        &self,
        outer: Span,
        cast: ResolvedSourceCast,
    ) -> Option<ExteriorCastOwner> {
        let tokens = self.diagnostic_external_opening_tokens(outer.start)?;
        let pair = cast.pair.span(self.ast);
        if pair == outer || self.parenthesis_has_jsdoc_enclosure(outer.start) {
            return None;
        }
        let source = SourceParentheses {
            outer,
            inner: pair,
            inner_target: ParenthesisInner::Expression(Expr::ParenthesizedExpression(cast.pair)),
        };
        let comments = self.source_parentheses_comments(source);
        // This lease is exactly the annotation that owns the retained pair.
        // A mixed or already-leased foreign head requires its existing owner.
        if comments.head != std::slice::from_ref(&cast.annotation)
            || !comments.tail.is_empty()
            || tokens.end > cast.annotation.span.start
            || !self
                .source(Span::new(outer.start, cast.annotation.span.start))
                .char_indices()
                .all(|(offset, character)| {
                    is_source_whitespace(character)
                        || character == '(' && outer.start + (offset as u32) < tokens.end
                })
        {
            return None;
        }
        let suffix = Span::new(pair.end, outer.end);
        if !self
            .source(suffix)
            .char_indices()
            .all(|(offset, character)| {
                is_source_whitespace(character)
                    || character == ')'
                        && !self.diagnostic_line_is_sensitive(suffix.start + offset as u32)
            })
        {
            return None;
        }
        let (before, _) = self.split_source_comments_by_end(outer.start);
        let packet = *before.last()?;
        let roles = self.comment_roles(packet);
        if roles != CommentRoles::DIAGNOSTIC
            || !self.external_opening_packet_isolated(packet, before)
            || !self
                .source(Span::new(packet.span.end, outer.start))
                .chars()
                .all(is_source_whitespace)
        {
            return None;
        }
        let resolved = self.source_parentheses_head(comments.head, source, &mut None, None, || {
            Some(cast.annotation)
        });
        if !matches!(resolved.lexical_binding, CommentBinding::BoundTo(target) if target == pair) {
            return None;
        }
        let opening = if self
            .diagnostic_range_is_sensitive(Span::new(cast.annotation.span.start, pair.end))
        {
            // Entry is at the original outer opener. Keep a covered annotation,
            // first code and real cast closer on their original relative lines.
            self.source_line_constraint(outer.start, cast.annotation.span.start)
        } else {
            // Only the removed exterior opener was covered. The complete head
            // and real cast own their ordinary gap; no source break is required.
            LineConstraint::Unconstrained
        };
        Some(ExteriorCastOwner {
            cast,
            source,
            binding: resolved.binding,
            opening,
        })
    }

    fn prepare_exterior_cast(
        &self,
        parenthesized: ParenthesizedExpression,
        context: ExpressionContext<'ast>,
    ) -> Option<PreparedExteriorCast<'ast>> {
        let owner =
            self.exterior_cast_owner_for_context(parenthesized, &context, context.content_mode)?;
        let outer = owner.source.outer;
        let pending = self
            .comments
            .between(Span::new(outer.start, owner.source.inner.start))
            .ok()?;
        if pending != std::slice::from_ref(&owner.cast.annotation) {
            return None;
        }
        Some(PreparedExteriorCast {
            owner,
            head: ResolvedExpressionHead {
                head: NodeHead {
                    comments: pending,
                    content_start: owner.source.inner.start,
                    layout: CommentRunLayout::Leading(owner.source.inner.start),
                    gap_end: None,
                },
                binding: owner.binding,
            },
        })
    }

    fn format_exterior_cast<P: ExpressionEntry<'ast>>(
        &mut self,
        plan: &PreparedExteriorCast<'ast>,
        mut context: ExpressionContext<'ast>,
        entry: P,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let PreparedExteriorCast { owner, head } = plan;
        let ExteriorCastOwner {
            cast,
            source,
            opening,
            ..
        } = *owner;
        if (matches!(
            context.position,
            ExpressionPosition::RestrictedArgument | ExpressionPosition::YieldArgument
        ) || context.head_placement.scope.is_some_and(|scope| {
            scope.restricted && scope.expression.span(self.ast).start == source.outer.start
        })) && context.parentheses_owner == ParenthesesOwner::Expression
            && matches!(opening, LineConstraint::NewLine(_))
        {
            // The source opener keeps the cast on the keyword's argument side.
            // Releasing it would turn this source break into a restricted break.
            return self
                .format_retained_source_parentheses(
                    RetainedSourceParentheses {
                        boundary: source,
                        prepared_head: None,
                        kind: RetainedParentheses::Operand,
                        hug: false,
                        leading_mode: None,
                    },
                    context,
                    writer,
                    |formatter, context, writer| {
                        formatter.format_expression(
                            Expr::ParenthesizedExpression(cast.pair),
                            context,
                            writer,
                        )
                    },
                )
                .map(ExpressionOutput::closed);
        }
        // The exterior diagnostic belongs to its caller or previous separator;
        // only the exact pending cast annotation is claimed here.
        self.comments.claim(head.head.comments)?;
        opening.write(writer, FlatSeparator::Empty, |_| {});
        context.head_placement = HeadPlacement::in_scope(context.head_placement.scope);
        if context.protected_head_start == Some(source.outer.start) {
            context.protected_head_start = Some(source.inner.start);
        }
        let expression = Expr::ParenthesizedExpression(cast.pair);
        let mut output = self.format_expression_leading_with_entry(
            expression,
            Some(ExpressionContent {
                expression,
                data: ExprData::ParenthesizedExpression(cast.pair),
                parentheses: None,
            }),
            ResolvedExpressionHead {
                head: NodeHead {
                    comments: head.head.comments,
                    content_start: head.head.content_start,
                    layout: head.head.layout,
                    gap_end: head.head.gap_end,
                },
                binding: head.binding,
            },
            context,
            entry,
            writer,
        )?;
        output.pending = self.capture_released_parentheses_tail(
            Span::new(source.inner.end, source.outer.end),
            output.pending,
            context.position,
        )?;
        Ok(output)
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
            || self.diagnostic_range_is_sensitive(parenthesized.span(self.ast))
            || self.source_exterior_cast_owner(parenthesized).is_some()
        {
            return None;
        }
        let kind = match self.source_parentheses_choice(parenthesized, context) {
            SourceParenthesesChoice::Retained {
                kind: RetainedParentheses::JsDoc,
                mode: ContentMode::Formatted,
            } => RetainedParentheses::JsDoc,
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
                // A JSDoc pair can use the same layout as generated grammar parentheses.
                return matches!(kind, RetainedParentheses::JsDoc)
                    && self.parenthesis_edges_are_uncommented(boundary)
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
                prepared_head: None,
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

    pub(in crate::formatter) fn format_covered_source_parentheses(
        &mut self,
        pair: ParenthesizedExpression,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let _scope = self.recursion_scope(pair)?;
        self.format_retained_parentheses(pair, context, RetainedParentheses::Coverage, writer)
            .map(ExpressionOutput::closed)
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
            RetainedParentheses::Annotation | RetainedParentheses::JsDoc
        ) && context.content_mode == ContentMode::Formatted
        {
            let frame = self.prepare_annotation_parentheses_body(parenthesized, context, kind);
            return self.format_prepared_annotation_parentheses(&frame, context, writer);
        }
        let span = parenthesized.span(self.ast);
        let child = parenthesized.expression(self.ast);
        let child_span = child.span(self.ast);
        let lint_body = match kind {
            RetainedParentheses::Lint(body) => body,
            _ => LintOperandBody::Formatted,
        };
        let copied_body = matches!(
            lint_body,
            LintOperandBody::Verbatim | LintOperandBody::CoveredLookup(_)
        );
        let (inner, data) = if context.is_verbatim() || copied_body {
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
                prepared_head: None,
                boundary,
                kind,
                hug: self.retained_parentheses_hug(data, boundary, kind),
                leading_mode: None,
            },
            context,
            writer,
            |formatter, context, writer| {
                if copied_body {
                    if let LintOperandBody::CoveredLookup(lookup) = lint_body
                        && !context.is_verbatim()
                    {
                        formatter.format_covered_lookup_continuation(lookup, writer)?;
                    } else {
                        formatter.format_remaining_verbatim(child_span, writer)?;
                    }
                    return Ok(None);
                }
                let format = |formatter: &mut Self, writer: &mut Writer<'ast>| {
                    formatter.format_expression(inner, context, writer)
                };
                if !matches!(lint_body, LintOperandBody::Flat) {
                    return format(formatter, writer);
                }
                let (tail, written) = formatter.try_flat_candidate(writer, format, |_| true)?;
                if written {
                    return Ok(tail);
                }
                // Forced breaks inside a chain can outlive flat mode.
                formatter.format_remaining_verbatim(child_span, writer)?;
                Ok(None)
            },
        )
    }

    fn lint_operand_body(&self, child: Expr, line: Span) -> LintOperandBody {
        let span = child.span(self.ast);
        if line.end <= span.start || span.end <= line.start {
            return LintOperandBody::Formatted;
        }
        if self.binary_owns_covered_terminal_operand(child, line) {
            return LintOperandBody::CoveredBinary;
        }
        if let Some(lookup) = self.covered_lookup_continuation(child, line) {
            return LintOperandBody::CoveredLookup(lookup);
        }
        // Nested pairs and literal spelling can be the diagnostic target. A
        // flat candidate is safe only when the entire child occupies the line.
        if span.start < line.start
            || line.end < span.end
            || matches!(
                self.ast.expr_data(child),
                ExprData::NumericLiteral(_) | ExprData::ParenthesizedExpression(_)
            )
        {
            LintOperandBody::Verbatim
        } else {
            LintOperandBody::Flat
        }
    }

    pub(super) fn format_lint_operand_parentheses(
        &mut self,
        parenthesized: ParenthesizedExpression,
        context: ExpressionContext<'ast>,
        line: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if context.content_mode == ContentMode::Verbatim {
            return self.format_remaining_verbatim(parenthesized.span(self.ast), writer);
        }
        let body = self.lint_operand_body(parenthesized.expression(self.ast), line);
        self.format_retained_parentheses(
            parenthesized,
            context,
            RetainedParentheses::Lint(body),
            writer,
        )?;
        Ok(())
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
        let kind = if self.parenthesis_has_type_cast(boundary.outer.start) {
            RetainedParentheses::Cast
        } else {
            RetainedParentheses::Annotation
        };
        self.format_retained_source_parentheses(
            RetainedSourceParentheses {
                boundary,
                prepared_head: None,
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
        source: RetainedSourceParentheses<'ast>,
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
        source: RetainedSourceParentheses<'ast>,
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
            prepared_head,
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
        let pending_head = self.comments.between(Span::new(span.start, head_end))?;
        let leading = prepared_head.unwrap_or(pending_head);
        let trailing = source_comments.tail;
        let first = source_leading
            .first()
            .map_or(inner_span.start, |comment| comment.span.start);
        let binding =
            self.source_parentheses_head_binding(source_leading, boundary, &mut None, || {
                self.source_type_cast(inner_span.start)
            });
        let protected_head_start = (!source_leading.is_empty()
            && !matches!(
                self.optional_nullish_head_binding(source_leading, || boundary, binding),
                CommentBinding::Unbound
            ))
        .then_some(inner_span.start);
        // An optimizer annotation needs its operand on the same head, so the
        // layout can break before the whole packet when the opener is uncovered.
        let break_before_optimizer_head = mode == ContentMode::Formatted
            && matches!(kind, RetainedParentheses::Annotation)
            && matches!(
                context.position,
                ExpressionPosition::UnaryArgument(_)
                    | ExpressionPosition::ParenthesizedUnaryArgument(_)
            )
            && !source_leading.is_empty()
            && !self.lint_line_intersects(span)
            && !self.diagnostic_range_is_sensitive(span)
            && source_leading.iter().all(|&comment| {
                comment.kind == CommentKind::Block
                    && self.comment_roles(comment) == CommentRoles::OPTIMIZER
            });
        // Coverage of the suffix belongs to the closing group. Give the
        // uncovered opening and the body their own fit decision.
        let group_lint_opening = mode == ContentMode::Formatted
            && matches!(
                kind,
                RetainedParentheses::Lint(
                    LintOperandBody::Formatted | LintOperandBody::CoveredBinary
                )
            )
            && !self.lint_gap_is_covered(span.start, first);
        let lint_opening = self.lint_opening_constraint(span.start + 1, first);
        let opening = if let Some(opening) = lint_opening {
            opening
        } else if matches!(kind, RetainedParentheses::Lint(_)) && !group_lint_opening
            || !matches!(kind, RetainedParentheses::FunctionReceiver)
                && (leading_mode.is_some()
                    || matches!(binding, CommentBinding::SourceBound)
                        && !break_before_optimizer_head)
        {
            self.source_line_constraint(span.start + 1, first)
        } else {
            self.line_constraint(span.start + 1, first)
        };
        let last = trailing
            .last()
            .map_or(inner_span.end, |comment| comment.span.end);
        let closing = if matches!(kind, RetainedParentheses::Lint(_))
            || context
                .ignored_parentheses_closing
                .is_some_and(|owner| owner.start <= last && span.end <= owner.end)
        {
            // The retained delimiter separates an ignored operand from exterior
            // packets. Its physical line must not change their attachment.
            self.source_line_constraint(last, span.end - 1)
        } else {
            self.token_gap_constraint(last, span.end - 1)
        };
        let expand = matches!(kind, RetainedParentheses::Cast)
            && (source_comments
                .head
                .first()
                .is_some_and(|comment| self.line_breaks(span.start, comment.span.start) != 0)
                || trailing.first().is_some_and(|comment| {
                    self.line_breaks(inner_span.end, comment.span.start) != 0
                }));
        let annotation = matches!(
            kind,
            RetainedParentheses::Annotation | RetainedParentheses::Lint(_)
        );
        let covered_opening = matches!(kind, RetainedParentheses::Coverage);
        let covered_closing = covered_opening
            && self
                .coverage_lines
                .retains_gap(Span::new(last - 1, span.end - 1));
        let leading_layout = if covered_opening {
            CommentRunLayout::Source
        } else if lint_opening.is_some()
            && leading
                .first()
                .is_some_and(|comment| self.lint_gap_is_covered(comment.span.start, head_end))
        {
            CommentRunLayout::RetainedLeading(head_end)
        } else if annotation {
            head_destination.layout(head_end)
        } else {
            CommentRunLayout::GroupedLeading(head_end)
        };
        if context.expression_start.needs_asi_guard() {
            writer.text(";");
        }
        let hug = hug
            && !covered_opening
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
                        || matches!(
                            kind,
                            RetainedParentheses::Annotation
                                | RetainedParentheses::Lint(LintOperandBody::CoveredBinary)
                        )
                        || matches!(kind, RetainedParentheses::Coverage)
                            && context.is_computed_member_receiver())
                        && !matches!(kind, RetainedParentheses::Cast) =>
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
                    (ContentMode::Verbatim, ExpressionPosition::UnaryArgument(operator)) => {
                        ExpressionContext::at(ExpressionPosition::ParenthesizedUnaryArgument(
                            operator,
                        ))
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
                formatter.comments.claim(pending_head)?;
                formatter.format_comment_run(leading, leading_layout, writer)?;
                if covered_opening && let Some(last) = leading.last() {
                    formatter.comment_gap_after(*last, head_end, writer);
                }
                content(formatter, inner_context, writer)
            };
            let tail = if group_lint_opening {
                writer.group(false, |writer| {
                    opening.write_breakable(writer, FlatSeparator::Empty);
                    write_body(formatter, writer)
                })?
            } else {
                write_body(formatter, writer)?
            };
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
                    if covered_opening {
                        self.write_coverage_gap(
                            Span::new(span.start + 1, first),
                            FlatSeparator::Empty,
                            writer,
                        );
                    } else if !group_lint_opening {
                        opening.write_breakable(writer, FlatSeparator::Empty);
                    }
                    write_contents(self, writer, operand_indent)
                })?;
                if covered_closing {
                    self.write_coverage_gap(
                        Span::new(last, span.end - 1),
                        FlatSeparator::Empty,
                        writer,
                    );
                } else if trailing
                    .last()
                    .is_some_and(|comment| comment.kind == CommentKind::Line)
                {
                    writer.hard_line();
                } else {
                    // An inline cast leaves continuation breaks to its content.
                    // Only the closing constraint moves its lexical delimiter.
                    closing.write(writer, FlatSeparator::Empty, |writer| {
                        if !matches!(kind, RetainedParentheses::Cast)
                            || opening != LineConstraint::SameLine
                        {
                            writer.soft_line();
                        }
                    });
                }
            }
            writer.text(")");
            Ok(None)
        };
        if matches!(kind, RetainedParentheses::FunctionReceiver) {
            write(writer)
        } else {
            writer.group(expand, write)
        }
    }
    pub(super) fn generated_enclosure_owner(
        &self,
        expression: Expr,
        data: ExprData,
        comments: &[Comment],
        head_start: u32,
        binding: CommentBinding,
        context: ExpressionContext<'ast>,
    ) -> Option<GeneratedEnclosureOwner> {
        if !self.has_type_casts
            || comments.is_empty()
            || !matches!(binding, CommentBinding::Unbound)
            || context.content_mode != ContentMode::Formatted
            || context.parentheses_owner != ParenthesesOwner::Expression
            || self.expression_needs_parentheses(data, context.position, context.content_mode)
                != Some(true)
        {
            return None;
        }
        // This complete exterior run is the emitted adjacency owner. A binary
        // hoist may cross removed source openers before reaching its lexical head.
        let annotation = self.source_cast_before(head_start)?;
        if !comments.contains(&annotation)
            || self.diagnostic_range_is_sensitive(Span::new(
                annotation.span.start,
                expression.span(self.ast).end,
            ))
        {
            return None;
        }
        Some(GeneratedEnclosureOwner {
            expression,
            annotation,
        })
    }

    pub(super) fn optional_nullish_head_binding(
        &self,
        comments: &[Comment],
        boundary: impl FnOnce() -> SourceParentheses,
        binding: CommentBinding,
    ) -> CommentBinding {
        if !matches!(binding, CommentBinding::SourceBound) || !self.has_target_annotations {
            return binding;
        }
        let mut optimizer = false;
        for &comment in comments {
            let roles = self.comment_roles(comment);
            if !CommentRoles::OPTIMIZER.contains(roles) {
                return binding;
            }
            optimizer |= roles.contains(CommentRoles::OPTIMIZER);
        }
        if optimizer {
            self.optimizer_head_binding(boundary())
        } else {
            binding
        }
    }

    /// Resolve only an exterior packet's actual lexical target. Retained source
    /// pairs and prefix syntax keep the source owner's existing decision.
    fn optimizer_head_binding(&self, boundary: SourceParentheses) -> CommentBinding {
        let ParenthesisInner::Expression(mut expression) = boundary.inner_target else {
            return CommentBinding::SourceBound;
        };
        let mut head_start = boundary.inner.start;
        let mut removed_binding = CommentBinding::Unbound;
        loop {
            if expression.span(self.ast).start != head_start {
                return CommentBinding::SourceBound;
            }
            let data = self.ast.expr_data(expression);
            expression = match data {
                ExprData::ParenthesizedExpression(_) => {
                    let content = self.expression_content(expression);
                    let Some(removed) = content.parentheses else {
                        return CommentBinding::SourceBound;
                    };
                    removed_binding = removed_binding.combine(removed.head.binding);
                    if matches!(removed_binding, CommentBinding::SourceBound) {
                        return CommentBinding::SourceBound;
                    }
                    // Reuse the selected removal and require its known target to
                    // agree with the complete lexical target exposed below.
                    head_start = content.expression.span(self.ast).start;
                    content.expression
                }
                ExprData::CallExpression(_)
                | ExprData::NewExpression(_)
                | ExprData::Function(_)
                | ExprData::ArrowFunctionExpression(_) => {
                    return removed_binding
                        .combine(CommentBinding::BoundTo(expression.span(self.ast)));
                }
                ExprData::ChainExpression(node) => node.expression(self.ast),
                ExprData::MemberExpression(node) => node.object(self.ast),
                ExprData::ConditionalExpression(node) => node.test(self.ast),
                ExprData::SequenceExpression(node) => {
                    let Some(first) = node.expressions(self.ast).first() else {
                        return CommentBinding::SourceBound;
                    };
                    self.ast.get_node_in_sub_range(first)
                }
                ExprData::IdentifierReference(_)
                | ExprData::StringLiteral(_)
                | ExprData::BooleanLiteral(_)
                | ExprData::NullLiteral(_)
                | ExprData::NumericLiteral(_)
                | ExprData::BigIntLiteral(_)
                | ExprData::RegExpLiteral(_)
                | ExprData::ThisExpression(_) => {
                    return if removed_binding.allows_relocation(Some(expression.span(self.ast))) {
                        CommentBinding::Unbound
                    } else {
                        CommentBinding::SourceBound
                    };
                }
                _ => match super::binary::BinaryLike::from_data(data, self.ast) {
                    Some(binary) => binary.left,
                    None => return CommentBinding::SourceBound,
                },
            };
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
            &mut None,
            None,
            || self.source_type_cast(span.start),
        )
    }

    /// A released packet can expose an optimizer to an enclosing continuation.
    /// Keep its active inner owner while preparing the complete emitted binding.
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
            || !self
                .comment_binding(comments, Span::new(span.start, content_start), None)
                .allows_relocation(None)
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
                    if !self.source_parentheses_head_is_removable(node, content, context)
                        || self.diagnostic_head_has_frame(content, context)
                    {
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
            ) && !matches!(content.data, ExprData::SequenceExpression(sequence)
                    if self.sequence_head_has_source_cast(sequence))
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

    pub(super) fn emitted_head_annotation(
        &self,
        comments: &[Comment],
    ) -> Option<EmittedHeadAnnotation> {
        if !self.has_type_casts {
            return None;
        }
        let comment = comments
            .iter()
            .rev()
            .find(|comment| self.source(comment.span).starts_with("/**"))?;
        // Ordinary trivia is transparent; a newer JSDoc replaces the older one.
        self.comment_is_type_cast(*comment)
            .then_some(EmittedHeadAnnotation { comment: *comment })
    }

    pub(super) fn emitted_head_enclosure_owner(
        &self,
        expression: Expr,
        content: &ExpressionContent,
        annotation: EmittedHeadAnnotation,
        binding: CommentBinding,
        context: ExpressionContext<'ast>,
    ) -> Option<GeneratedEnclosureOwner> {
        if !matches!(binding, CommentBinding::Unbound)
            || context.content_mode != ContentMode::Formatted
            || context.parentheses_owner != ParenthesesOwner::Expression
            || self.expression_needs_parentheses(
                content.data,
                context.position,
                context.content_mode,
            ) != Some(true)
            || self.diagnostic_range_is_sensitive(Span::new(
                annotation.comment.span.start,
                expression.span(self.ast).end,
            ))
        {
            return None;
        }
        Some(GeneratedEnclosureOwner {
            expression,
            annotation: annotation.comment,
        })
    }

    pub(super) fn prepare_property_diagnostic_head(
        &self,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
        head: &NodeHead<'ast>,
    ) -> (Option<PreparedDiagnosticHeadFrame<'ast>>, bool) {
        if self.diagnostic_lines.is_empty() {
            return (None, false);
        }
        let context = self.with_head_scope(context, content);
        let frame = self
            .prepare_diagnostic_head_frame(content, context)
            .map(|frame| self.prepare_diagnostic_head_placement(frame, head));
        // Once a diagnostic packet has moved before a generated pair, prepare
        // that pair with the same body layout on the next parse. Only an empty
        // source envelope can transfer ownership without losing its comments.
        let frame = frame.or_else(|| {
            let removed = content.parentheses?;
            (!removed.head.has_comments
                && removed.tail.is_none()
                && self.expression_has_generated_head_frame(content, context)
                && head
                    .comments
                    .iter()
                    .any(|&comment| self.comment_is_diagnostic_directive(comment)))
            .then_some(PreparedDiagnosticHeadFrame::BeforeGenerated {
                prefix: &[],
                packet: DiagnosticHeadLease::Claimed(head.comments),
            })
        });
        // A transparent pair can also release its head without a replacement
        // pair. The property must choose its RHS indentation for that head now.
        let released_line =
            frame.is_none() && self.released_diagnostic_head_requires_line(content, context);
        let breaks = released_line
            || frame
                .as_ref()
                .is_some_and(|frame| frame.has_leading_line_comment());
        (frame, breaks)
    }

    pub(super) fn released_diagnostic_head_requires_line(
        &self,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> bool {
        content.parentheses.is_some_and(|removed| {
            removed.head.diagnostic_frontier.is_some()
                && !self.expression_has_generated_head_frame(content, context)
                && self
                    .source_parentheses_comments(removed.source)
                    .head
                    .iter()
                    .any(|comment| comment.kind == CommentKind::Line)
        })
    }

    pub(super) fn format_property_diagnostic_head(
        &mut self,
        expression: Expr,
        content: ExpressionContent,
        resolved: ResolvedExpressionHead<'ast>,
        frame: PreparedDiagnosticHeadFrame<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let context = self.with_head_scope(context, &content);
        self.format_expression_head_enclosure(
            expression,
            Some(content),
            PreparedHeadEnclosure {
                resolved,
                frame: Some(frame),
                exterior: None,
            },
            context,
            writer,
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

    pub(super) fn format_prepared_generated_enclosure_with_head(
        &mut self,
        enclosure: PreparedGeneratedEnclosure,
        head: NodeHead<'ast>,
        mut context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        context.expression_start = self.format_expression_head(
            enclosure.owner.expression,
            head,
            CommentBinding::Unbound,
            context,
            writer,
        )?;
        self.format_prepared_generated_enclosure(enclosure, context, writer)
    }

    pub(super) fn format_prepared_generated_enclosure(
        &mut self,
        enclosure: PreparedGeneratedEnclosure,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_generated_enclosure(enclosure.owner, Some(enclosure.content), context, writer)
    }

    fn format_generated_enclosure(
        &mut self,
        owner: GeneratedEnclosureOwner,
        prepared: Option<ExpressionContent>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        // This known annotation owner is lexical even when the same pair also
        // satisfies the expression's grammar requirement.
        let GeneratedEnclosureOwner {
            expression,
            annotation: _annotation,
        } = owner;
        let start = prepared
            .as_ref()
            .map_or(expression.span(self.ast).start, |content| {
                content.expression.span(self.ast).start
            });
        self.format_parenthesized_expression(
            expression,
            prepared,
            PreparedPairHead::Lexical(NodeHead {
                comments: &[],
                content_start: start,
                layout: CommentRunLayout::FlatLeading(start),
                gap_end: None,
            }),
            context,
            writer,
        )
    }

    /// A receiver's generated pair uses the source opener's line relationship.
    /// The opener itself may be the only token on a covered line.
    pub(super) fn receiver_parentheses_constraints(
        &self,
        span: Span,
    ) -> (LineConstraint, LineConstraint) {
        if self.diagnostic_lines.is_empty() && !self.has_lint_line_directives() {
            return (LineConstraint::Unconstrained, LineConstraint::Unconstrained);
        }
        let before =
            self.ast.source()[..span.start as usize].trim_end_matches(is_source_whitespace);
        let opening = if before.ends_with('(') {
            self.token_gap_constraint(before.len() as u32, span.start)
        } else {
            LineConstraint::Unconstrained
        };
        (opening, self.expression_closing_constraint(span.end))
    }

    /// A generated expression frame takes its closing gap from the source pair
    /// when its final token is covered by a directive.
    pub(super) fn expression_closing_constraint(&self, end: u32) -> LineConstraint {
        if !self.diagnostic_line_is_sensitive(end)
            && self.lint_line_at(end.saturating_sub(1)).is_none()
        {
            return LineConstraint::Unconstrained;
        }
        let source = &self.ast.source()[end as usize..];
        let following = source.trim_start_matches(is_source_whitespace);
        if following.starts_with(')') {
            self.source_line_constraint(end, end + (source.len() - following.len()) as u32)
        } else {
            LineConstraint::Unconstrained
        }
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
        let (head, grammar_body, source_bound_body) = match pair {
            PreparedPairHead::Grammar(head) => (head, true, false),
            PreparedPairHead::SourceBoundGrammar(head) => (head, false, true),
            PreparedPairHead::Lexical(head) => (head, false, false),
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
                let mut output =
                    self.format_sequence_output(sequence, head.comments, context, None, writer)?;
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
        let protected = context.protected_head_start == Some(head.content_start);
        let opening = if protected {
            self.line_constraint(head.content_start, head.content_start)
        } else {
            LineConstraint::Unconstrained
        };
        let closing = if protected {
            let end = expression.span(self.ast).end;
            self.line_constraint(end, end)
        } else {
            LineConstraint::Unconstrained
        };
        let _frame_scope = if source_bound_body {
            Some(self.generated_frame_scope(expression)?)
        } else {
            None
        };
        writer.group(false, |writer| {
            writer.text("(");
            let (tail, close_on_next_line) = writer.indent(|writer| {
                opening.write_breakable(writer, FlatSeparator::Empty);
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
                let mut body_context = ExpressionContext::at(position)
                    .with_operand_indent(operand_indent)
                    .with_content_mode(context.content_mode)
                    .with_tail_owner(context.tail_owner)
                    .with_member_chain_layout(context.member_chain_layout)
                    .with_target_member_intent(context)
                    .inside_parentheses();
                if source_bound_body {
                    body_context.protected_head_start = context.protected_head_start;
                }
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
                closing.write_breakable(writer, FlatSeparator::Empty);
            }
            writer.text(")");
            Ok(ExpressionOutput::closed(tail))
        })
    }

    /// A released diagnostic packet no longer belongs to the final list value.
    pub(super) fn terminal_argument_content_span(&self, argument: Argument) -> Span {
        let source = argument.span(self.ast);
        let ArgumentData::Expr(expression) = self.ast.argument_data(argument) else {
            return source;
        };
        let content = self.expression_content(expression);
        let Some(removed) = content.parentheses else {
            return source;
        };
        let Some(frontier) = removed.head.diagnostic_frontier else {
            return source;
        };
        if removed.tail.is_none()
            && frontier
                .split(self.source_comments_in_range(source))
                .is_some_and(|(prefix, _)| prefix.is_empty())
        {
            content.expression.span(self.ast)
        } else {
            source
        }
    }

    pub(super) fn prepare_unary_enclosure(
        &self,
        unary: UnaryExpression,
        content: &ExpressionContent,
        leading: &'ast [Comment],
        context: ExpressionContext<'ast>,
    ) -> Option<PreparedUnaryEnclosure<'ast>> {
        if context.content_mode != ContentMode::Formatted
            || leading.is_empty()
            || self.diagnostic_line_is_sensitive(unary.span(self.ast).start)
        {
            return None;
        }
        let removed = content.parentheses?;
        let source = removed.source;
        let body = content.expression.span(self.ast);
        if source.outer != unary.argument(self.ast).span(self.ast)
            || source.outer.start >= body.start
            || body.end >= source.outer.end
            || self.diagnostic_line_is_sensitive(source.outer.start)
        {
            return None;
        }
        // The source opening must precede the complete packet. An exterior
        // diagnostic can own that opening even when it covers no body tokens.
        let frontier = removed.head.diagnostic_frontier?;
        let (prefix, _) = frontier.split(leading)?;
        let coverage = frontier.coverage?;
        // Protect the actual first-code boundary. The remaining source interval
        // keeps its own constraints independently of the operand's grammar.
        if !prefix.is_empty()
            || !coverage.contains(Span::new(body.start, body.start))
            || !frontier.preserves_owner(
                source.outer,
                context
                    .head_placement
                    .scope
                    .map(|owner| owner.expression.span(self.ast)),
            )
            || !removed.head.lexical_binding.allows_relocation(Some(body))
        {
            return None;
        }
        let first_code =
            self.line_constraint_after_comments(leading, source.outer.start + 1, body.start);
        let trailing = self
            .comments
            .in_range(Span::new(body.end, source.outer.end));
        // The complete operand owns its grammar independently of which source
        // code line the head packet covers. Source and normalized input share
        // this context even when the remaining operand spans several lines.
        let operand_context = self.unary_frame_body_context(
            unary.operator(self.ast),
            content.data,
            ContentMode::Formatted,
        );
        let operand_context = self.with_head_scope(operand_context, content);
        Some(PreparedUnaryEnclosure {
            head: ResolvedExpressionHead {
                head: NodeHead {
                    comments: leading,
                    content_start: body.start,
                    layout: CommentRunLayout::Source,
                    gap_end: None,
                },
                binding: removed.head.binding,
            },
            source,
            operand_context,
            first_code,
            closing: self.line_constraint_after_comments(trailing, body.end, source.outer.end - 1),
        })
    }

    pub(super) fn format_prepared_unary_enclosure(
        &mut self,
        mut content: ExpressionContent,
        enclosure: PreparedUnaryEnclosure<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let PreparedUnaryEnclosure {
            head: ResolvedExpressionHead { head, binding },
            source,
            operand_context: mut context,
            first_code,
            closing,
        } = enclosure;
        let expression = content.expression;
        let body = expression.span(self.ast);
        context.protected_head_start = Some(body.start);
        writer.group(false, |writer| {
            writer.text("(");
            writer.indent(|writer| {
                writer.soft_line();
                self.comments.claim(head.comments)?;
                self.format_expression_head(expression, head, binding, context, writer)?;
                first_code.write_breakable(writer, FlatSeparator::Space);
                // This actual unary frame has consumed the complete source
                // head. The child keeps its grammar pair, not the old head
                // frontier; this frame retains the source envelope's tail.
                content.parentheses = None;
                let tail = self.format_expression_prepared(
                    expression,
                    Some(content),
                    context.with_tail_owner(TailOwner::ParentOperation),
                    writer,
                )?;
                let tail =
                    self.capture_expression_tail(Span::new(body.end, source.outer.end), tail)?;
                self.format_expression_tail(tail, writer)
            })?;
            closing.write_breakable(writer, FlatSeparator::Empty);
            writer.text(")");
            Ok(None)
        })
    }

    /// An interior packet resets coverage after this emitted prefix boundary.
    pub(super) fn expression_head_resets_diagnostic_boundary(
        &self,
        content: &ExpressionContent,
        comments: &[Comment],
        boundary: u32,
    ) -> bool {
        !self.diagnostic_line_is_sensitive(boundary)
            && content
                .parentheses
                .and_then(|removed| removed.head.diagnostic_frontier)
                .and_then(|frontier| frontier.split(comments))
                .is_some_and(|(prefix, _)| prefix.is_empty())
    }

    /// Required grammar and optional operand frames both enclose their heads.
    pub(in crate::formatter) fn expression_has_generated_head_frame(
        &self,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> bool {
        self.expression_is_parenthesized(content.data, context)
            || self.is_nullish_conditional_operand(content.data, context.position)
    }

    pub(super) fn with_head_scope(
        &self,
        mut context: ExpressionContext<'ast>,
        content: &ExpressionContent,
    ) -> ExpressionContext<'ast> {
        let restricted = matches!(
            context.position,
            ExpressionPosition::RestrictedArgument | ExpressionPosition::YieldArgument
        );
        if context.content_mode == ContentMode::Formatted
            && (!self.diagnostic_lines.is_empty() || self.has_type_casts && restricted)
            && context.head_placement.scope.is_none()
        {
            context.head_placement.scope = Some(HeadScopeOwner {
                expression: content.expression,
                restricted,
            });
        }
        context
    }

    pub(super) fn diagnostic_head_has_frame(
        &self,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> bool {
        self.prepare_diagnostic_head_frame(content, context)
            .is_some()
    }

    #[inline]
    fn prepare_diagnostic_head_frame(
        &self,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> Option<DiagnosticHeadFrame> {
        let removed = content.parentheses.as_ref()?;
        let frontier = removed.head.diagnostic_frontier?;
        if context.content_mode != ContentMode::Formatted {
            return None;
        }
        let kind = if !frontier.preserves_owner(
            removed.source.outer,
            context
                .head_placement
                .scope
                .map(|owner| owner.expression.span(self.ast)),
        ) {
            DiagnosticHeadFrameKind::RetainedScope
        } else if self.expression_has_generated_head_frame(content, context) {
            DiagnosticHeadFrameKind::Generated
        } else {
            return None;
        };
        Some(DiagnosticHeadFrame {
            boundary: removed.source,
            frontier,
            kind,
        })
    }

    fn prepare_diagnostic_head_placement(
        &self,
        frame: DiagnosticHeadFrame,
        head: &NodeHead<'ast>,
    ) -> PreparedDiagnosticHeadFrame<'ast> {
        if !matches!(frame.kind, DiagnosticHeadFrameKind::Generated) {
            return PreparedDiagnosticHeadFrame::Inside(frame);
        }
        if let Some((prefix, packet)) = frame.frontier.split(head.comments) {
            return PreparedDiagnosticHeadFrame::BeforeGenerated {
                prefix,
                packet: DiagnosticHeadLease::Claimed(packet),
            };
        }
        // A missing caller lease can be supplied only by the complete pending
        // source packet. Never skip a foreign earlier comment or a partial head.
        if head
            .comments
            .iter()
            .any(|comment| comment.span.end > frame.frontier.packet.start)
        {
            return PreparedDiagnosticHeadFrame::Inside(frame);
        }
        let pending = self.comments.between(frame.frontier.packet).ok();
        let packet = pending
            .and_then(|comments| frame.frontier.split(comments))
            .filter(|(prefix, _)| prefix.is_empty())
            .map(|(_, packet)| packet);
        match packet {
            Some(packet) => PreparedDiagnosticHeadFrame::BeforeGenerated {
                prefix: head.comments,
                packet: DiagnosticHeadLease::Pending(packet),
            },
            None => PreparedDiagnosticHeadFrame::Inside(frame),
        }
    }

    pub(super) fn protected_grammar_parentheses(
        &self,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> Option<SourceParentheses> {
        if context.content_mode != ContentMode::Formatted {
            return None;
        }
        if let Some(frame) = self.prepare_diagnostic_head_frame(content, context) {
            return Some(frame.boundary);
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
        let breakable = match content.data {
            ExprData::BinaryExpression(_) | ExprData::LogicalExpression(_) => {
                Self::binary_grammar_pair_can_enclose(context.position)
            }
            ExprData::ConditionalExpression(_) => {
                matches!(context.position, ExpressionPosition::ConditionalTest)
                    || matches!(
                        context.position,
                        ExpressionPosition::MemberObject(_)
                            | ExpressionPosition::MemberAssignmentObject
                    ) && (context.member_suffix == super::MemberReceiverSuffix::Static
                        || context.conditional_envelope
                            == super::ConditionalEnvelope::OperationHead)
            }
            ExprData::JsxElement(_) | ExprData::JsxFragment(_) => {
                Self::jsx_grammar_pair_is_enclosed(context.position)
            }
            _ => false,
        };
        if !breakable
            || self.line_constraint(boundary.outer.start + 1, boundary.inner.start)
                != LineConstraint::SameLine
                && self.line_constraint(boundary.inner.end, boundary.outer.end - 1)
                    != LineConstraint::SameLine
            || !self.expression_is_parenthesized(content.data, context)
        {
            return None;
        }
        Some(boundary)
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
                prepared_head: None,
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
        // Only a comment on this pair or a diagnostic line can keep its
        // source frame. The operand still owns its grammar and layout.
        if self.diagnostic_lines.is_empty() && !content.has_parentheses_comments() {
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

    #[test]
    fn released_cast_head() {
        let source = "( // note\n/** @type {() => string} */ (tag));";
        with_first_expression(source, |formatter, expression| {
            let context = ExpressionContext::at(ExpressionPosition::TemplateTag);
            let content = formatter.expression_content(expression);
            let comments = formatter.ast.comments();
            let check = |formatter: &Formatter<'_, '_>| {
                let cast = formatter
                    .prepare_released_source_cast_head(expression, &content, context)
                    .unwrap();
                assert_eq!(cast.head().comments, comments);
                assert!(matches!(
                    cast.resolved.binding,
                    CommentBinding::BoundTo(target) if target == content.expression.span(formatter.ast)
                ));
            };
            check(formatter);
            for comment in comments {
                formatter
                    .comments
                    .claim(std::slice::from_ref(comment))
                    .unwrap();
                check(formatter);
            }
        });
    }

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
    fn exposed_operand_head() {
        with_first_expression("(/* note */ value);", |formatter, expression| {
            let context = ExpressionContext::at(ExpressionPosition::Nested);
            let check = |formatter: &Formatter<'_, '_>| {
                let plan = formatter
                    .exposed_expression_head(expression, &context)
                    .unwrap()
                    .unwrap();
                assert_eq!(plan.head.comments, formatter.ast.comments());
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
