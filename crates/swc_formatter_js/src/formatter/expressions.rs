//! Expression dispatch and immediate grammar and statement-start contexts.

mod arguments;
mod arrays;
pub(super) mod arrows;
pub(super) mod assignment;
mod binary;
mod calls;
pub(super) mod chains;
pub(super) mod comparisons;
mod conditional;
mod constructors;
mod for_initializer;
pub(super) mod imports;
mod jsx_boundaries;
mod members;
mod objects;
pub(super) mod parentheses;
pub(super) mod raw_tail;
mod sequence;
mod suspension;
pub(super) mod targets;
mod templates;
mod typescript;
mod unary;

use self::chains::FluentChainEligibility;
use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrayExpression, ArrowFunctionExpression, Ast, CallExpression, Expr,
    ExprData, FormalParameterItemData, FormalParameterPatternData, GetSpan, IdentifierReference,
    ObjectExpression, SequenceExpression, Span, TsType, UnaryOperator, UpdateOperator,
};
use swc_next_ecma_parser::{TokenReader, TokenTag};

pub(in crate::formatter) use self::for_initializer::ForInitializerGrammar;
pub(in crate::formatter) use self::typescript::ExpressionTypeArguments;

use self::arrays::{ArrayArgumentArity, RecordedArrayArgument};
use self::assignment::AssignmentParent;
use self::binary::{BinaryLayout, BinaryLike, BinaryOperatorKind, OperandSide};
use self::conditional::{ConditionalChain, ConditionalEnvelope};
use self::parentheses::{
    ExpressionContent, ExpressionEntry, OrdinaryExpressionEntry, PlannedExpressionEntry,
    PreparedExpressionPlan, ResolvedExpressionHead,
};
use super::Formatter;
use super::comments::{
    CommentBinding, CommentRunLayout, ExpressionTail, NodeHead, PreparedHeadGaps,
};
use super::suppression::ContentMode;
use crate::formatter::comments::{PunctuationDestination, PunctuationTail};
use crate::{
    FormatError,
    document::{BodyOpening, Fragment, GroupId, Writer},
};

/// A collection owns the groups for both renderings of its argument.
#[derive(Clone, Copy)]
struct RecordedCollection<'ast> {
    normal: Fragment<'ast>,
    forced: Option<Fragment<'ast>>,
}

impl<'ast> RecordedCollection<'ast> {
    fn fixed(normal: Fragment<'ast>) -> Self {
        Self {
            normal,
            forced: None,
        }
    }

    fn grouped(
        content: Fragment<'ast>,
        expand: bool,
        id: Option<GroupId>,
        writer: &Writer<'ast>,
    ) -> Self {
        let normal = writer.group_fragment_with_id(expand.into(), id, content);
        let forced = (!normal.preferred_breaks())
            .then(|| writer.group_fragment_with_id(true.into(), id, content));
        Self { normal, forced }
    }
}

fn is_single_token_value(data: ExprData) -> bool {
    matches!(
        data,
        ExprData::IdentifierReference(_)
            | ExprData::ThisExpression(_)
            | ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AccessKind {
    Ordinary,
    Optional,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ControlCondition {
    Test,
    Discriminant,
    ProtectedOperand,
    BinaryContinuation,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExpressionPosition {
    Statement(StringStatement),
    /// A complete expression delimited by the embedding language.
    Embedded,
    ExportDefault,
    Nested,
    Decorator,
    TemplateTag,
    TemplateInterpolation,
    JsxExpression,
    JsxSpreadAttribute,
    JsxSpreadChild,
    ArrowBody,
    RestrictedArgument,
    YieldArgument,
    AwaitArgument,
    PropertyValue,
    TypePropertyKey,
    EnumInitializer,
    TypeBinaryOperand,
    TypeAssertionOperand,
    NonNullOperand,
    InstantiationOperand {
        enclosed: bool,
    },
    Superclass,
    SpreadArgument,
    MemberObject(AccessKind),
    CallCallee {
        access: AccessKind,
        curried_call: Option<CallExpression>,
    },
    NewCallee,
    MemberAssignmentObject,
    SequenceMember,
    ForSequenceMember,
    UnaryArgument(UnaryOperator),
    ParenthesizedUnaryArgument(UnaryOperator),
    UpdateArgument,
    AssignmentTarget,
    AssignmentRight(AssignmentParent),
    Initializer(AssignmentParent),
    ControlCondition(ControlCondition),
    // Print the right side of both `in` and `of` as a single operand, even
    // though `in` also accepts an unparenthesized comma expression.
    IterationSource,
    ForTest,
    ForUpdate,
    ForInitializer {
        grammar: ForInitializerGrammar,
        parentheses: bool,
    },
    ForInInitializer,
    ConditionalTest,
    ConditionalConsequent,
    ConditionalAlternate,
    BinaryOperand {
        operator: BinaryOperatorKind,
        side: OperandSide,
    },
}

impl ExpressionPosition {
    fn initial_head(self) -> (ExpressionStart, ExpressionHead) {
        match self {
            // The statement boundary enables a guard for the emitted head when needed.
            Self::Statement(_) => (ExpressionStart::StatementGuarded, ExpressionHead::Statement),
            Self::ExportDefault => (ExpressionStart::ExportDefault, ExpressionHead::None),
            Self::ArrowBody => (ExpressionStart::ArrowBody, ExpressionHead::None),
            Self::ForInitializer {
                grammar: ForInitializerGrammar::Expression,
                ..
            } => (
                ExpressionStart::ForInitializer,
                ExpressionHead::ForInitializer,
            ),
            Self::ForInitializer { .. } | Self::ForInInitializer => {
                (ExpressionStart::ForInitializer, ExpressionHead::None)
            }
            _ => (ExpressionStart::None, ExpressionHead::None),
        }
    }

    fn is_operation_head_operand(self) -> bool {
        matches!(
            self,
            Self::BinaryOperand {
                side: OperandSide::Left,
                ..
            } | Self::ConditionalTest
                | Self::TypeBinaryOperand
                | Self::NonNullOperand
                | Self::TemplateTag
                | Self::InstantiationOperand { .. }
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StringStatement {
    Parenthesized,
    Bare,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExpressionStart {
    None,
    StatementPending,
    StatementGuard,
    /// A non-directive string must remain outside the printed directive prologue.
    StatementBarrier {
        terminate_previous: bool,
    },
    StatementGuarded,
    /// A controlled body cannot insert a leading empty statement.
    StatementBody,
    ExportDefault,
    ArrowBody,
    ForInitializer,
}

impl ExpressionStart {
    fn is_statement(self) -> bool {
        matches!(
            self,
            Self::StatementPending
                | Self::StatementGuard
                | Self::StatementBarrier { .. }
                | Self::StatementGuarded
                | Self::StatementBody
        )
    }
}

/// The immediate lookup token belongs to the member whose receiver is printed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MemberReceiverSuffix {
    None,
    Computed,
    Static,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MemberChainLayout {
    Fluent,
    Local,
}

// Keep the inline layouts adjacent so `keeps_lookup_inline` can use a single comparison.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MemberLayout {
    Normal,
    Rhs,
    /// A lookup nested in another member, as receiver or computed key.
    Nested,
    /// A direct lookup stays inline while fluent calls keep their chain groups.
    RhsNonIdentifierTarget,
    /// Keep lookups inline and disable fluent chain grouping.
    Tight,
}

/// One lexical head discovery is shared by a call's callee and receiver path.
#[derive(Clone, Copy)]
enum EmittedHeadBinding {
    Pending,
    Absent,
    Resolved {
        packet: Span,
        binding: CommentBinding,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExpressionHead {
    None,
    Statement,
    ForInitializer,
    Iteration(IdentifierReference),
}

/// The distinctions a statement boundary needs from the first printed token.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::formatter) enum ExpressionOpening {
    AsiContinuation,
    Identifier,
    New,
    Other,
}

impl ExpressionOpening {
    pub(in crate::formatter) fn needs_asi_guard(self) -> bool {
        self == Self::AsiContinuation
    }
}

/// A formatted head can descend only to a child. A copied subtree owns its first token.
pub(in crate::formatter) enum ExpressionHeadStep<'ast> {
    Leaf,
    Verbatim(Expr),
    Operand(Expr, ExpressionContext<'ast>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ParenthesesOwner {
    Expression,
    Parent,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HeadComments {
    Pending,
    Claimed,
    ClaimedSequence(SequenceExpression),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TailOwner {
    Expression,
    ParentOperation,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SourceTailOwner {
    Consumer,
    Enclosure,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TailBoundary {
    Separated,
    Adjacent,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OperandIndent {
    Auto,
    Expression,
    Parent,
    /// An ordinary call argument also indents a conditional’s binary children.
    CallArgument,
}

/// Optional breaks for a complete expression belong to its actual source line.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExpressionLayout {
    Normal,
    Flat,
}

impl ExpressionLayout {
    pub(super) fn write<'a, T>(
        self,
        writer: &mut Writer<'a>,
        write: impl FnOnce(&mut Writer<'a>) -> T,
    ) -> T {
        match self {
            Self::Normal => write(writer),
            Self::Flat => writer.flat(write),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum JsxCallbackContext {
    Ordinary,
    ContainerCall(CallExpression),
    Argument(ArrowFunctionExpression),
    /// The actual argument arrow has consumed its call/arrow ownership proof.
    Body,
}

impl JsxCallbackContext {
    fn argument(call: Option<CallExpression>, data: ExprData) -> Self {
        match (call, data) {
            (Some(_), ExprData::ArrowFunctionExpression(arrow)) => Self::Argument(arrow),
            _ => Self::Ordinary,
        }
    }

    fn body(self, owner: ArrowFunctionExpression) -> Self {
        match self {
            Self::Argument(arrow) if arrow == owner => Self::Body,
            _ => Self::Ordinary,
        }
    }
}

#[derive(Clone, Copy)]
enum ArgumentValueOwner {
    Array,
    Call,
}

impl ArgumentValueOwner {
    fn context<'ast>(self, mode: ContentMode) -> ExpressionContext<'ast> {
        let context = ExpressionContext::at(ExpressionPosition::Nested).with_content_mode(mode);
        match self {
            Self::Array => context,
            Self::Call => context
                .with_arrow_layout(arrows::ArrowLayout::Argument)
                .with_operand_indent(OperandIndent::CallArgument),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum CallArgumentOwner {
    Ordinary,
    AngularTestWrapper(CallExpression),
    DecoratedFunction(CallExpression),
}

/// A source gap and its destination are valid at one emitted head. The scope can
/// follow the left operand even when that operand chooses its own gaps.
#[derive(Clone, Copy, Default)]
struct HeadPlacement<'ast> {
    gaps: Option<&'ast PreparedHeadGaps>,
    destination: Option<&'ast parentheses::PreparedHeadDestination>,
    scope: Option<parentheses::HeadScopeOwner>,
}

impl HeadPlacement<'_> {
    fn in_scope(scope: Option<parentheses::HeadScopeOwner>) -> Self {
        Self {
            scope,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct ExpressionContext<'ast> {
    position: ExpressionPosition,
    expression_start: ExpressionStart,
    content_mode: ContentMode,
    parentheses_owner: ParenthesesOwner,
    head_comments: HeadComments,
    /// End of the source prefix assigned to an enclosing expression layout.
    claimed_head_end: u32,
    head_placement: HeadPlacement<'ast>,
    tail_owner: TailOwner,
    operand_indent: OperandIndent,
    /// The actual operator left a Line suffix before this lexical head.
    body_opening: BodyOpening,
    protected_head_start: Option<u32>,
    ignored_parentheses_closing: Option<Span>,
    emitted_head_binding: EmittedHeadBinding,
    expression_head: ExpressionHead,
    computed_receiver: Option<Expr>,
    conditional_envelope: ConditionalEnvelope,
    conditional_chain: ConditionalChain,
    member_suffix: MemberReceiverSuffix,
    member_layout: MemberLayout,
    member_chain_layout: MemberChainLayout,
    arrow_layout: arrows::ArrowLayout,
    jsx_callback: JsxCallbackContext,
    jsx_field_initializer: bool,
    call_argument_owner: CallArgumentOwner,
    source_parentheses_tail: Option<parentheses::SourceParenthesesTail>,
    source_tail_owner: SourceTailOwner,
    tail_boundary: TailBoundary,
    punctuation_destination: PunctuationDestination,
}

impl<'ast> ExpressionContext<'ast> {
    fn is_call_or_member_receiver(self) -> bool {
        matches!(
            self.position,
            ExpressionPosition::MemberObject(_)
                | ExpressionPosition::MemberAssignmentObject
                | ExpressionPosition::CallCallee { .. }
        )
    }

    fn is_computed_member_receiver(self) -> bool {
        self.member_suffix == MemberReceiverSuffix::Computed
            && matches!(
                self.position,
                ExpressionPosition::MemberObject(_) | ExpressionPosition::MemberAssignmentObject
            )
    }

    pub(super) fn position(self) -> ExpressionPosition {
        self.position
    }

    pub(super) fn is_verbatim(self) -> bool {
        self.content_mode == ContentMode::Verbatim
    }

    fn is_verbatim_statement_string(self, data: ExprData) -> bool {
        self.content_mode == ContentMode::Verbatim
            && matches!(
                (self.position, data),
                (ExpressionPosition::Statement(_), ExprData::StringLiteral(_))
            )
    }

    pub(super) fn variable_initializer() -> Self {
        Self::at(ExpressionPosition::Initializer(AssignmentParent::Statement))
            .with_source_tail_owner(SourceTailOwner::Enclosure)
            .with_arrow_layout(arrows::ArrowLayout::Assignment(
                arrows::ArrowHeadGap::Expression,
            ))
    }

    pub(in crate::formatter) fn class_field_initializer() -> Self {
        let mut context = Self::variable_initializer();
        context.jsx_field_initializer = true;
        context
    }

    fn with_member_layout(mut self, layout: MemberLayout) -> Self {
        self.member_layout = layout;
        self
    }

    fn with_member_chain_layout(mut self, layout: MemberChainLayout) -> Self {
        self.member_chain_layout = layout;
        self
    }

    fn assignment_left(self, mode: ContentMode) -> Self {
        Self::at(ExpressionPosition::MemberAssignmentObject)
            .with_parent_head(self)
            .with_content_mode(mode)
    }

    fn with_conditional_envelope(mut self, envelope: ConditionalEnvelope) -> Self {
        self.conditional_envelope = envelope;
        self
    }

    fn with_conditional_chain(mut self, chain: ConditionalChain) -> Self {
        self.conditional_chain = chain;
        self
    }

    fn type_operand(
        self,
        position: ExpressionPosition,
        mode: ContentMode,
        tail_owner: TailOwner,
    ) -> Self {
        Self::at(position)
            .with_parent_head(self)
            .with_content_mode(mode)
            .with_tail_owner(tail_owner)
            .with_target_member_intent(self)
    }

    /// The assignment owns the outer lookup. The optional chain owns its
    /// nested lookups, even when the assignment target is a member.
    fn chain_element(mut self) -> Self {
        if self.member_layout == MemberLayout::RhsNonIdentifierTarget {
            self.member_layout = MemberLayout::Rhs;
        }
        self
    }

    fn with_target_member_intent(mut self, outer: Self) -> Self {
        if outer.member_chain_layout == MemberChainLayout::Local {
            self.member_layout = outer.member_layout;
            self.member_chain_layout = outer.member_chain_layout;
        }
        self
    }

    /// The real variable declarator owns its complete call/member RHS scope.
    pub(super) fn with_variable_initializer_owner(mut self) -> Self {
        self.member_layout = MemberLayout::Rhs;
        self
    }

    pub(super) fn binding_initializer() -> Self {
        let mut context = Self::at(ExpressionPosition::Initializer(AssignmentParent::Nested))
            .with_source_tail_owner(SourceTailOwner::Enclosure);
        context = context.with_tail_boundary(TailBoundary::Adjacent);
        context.conditional_envelope = ConditionalEnvelope::Local;
        context.arrow_layout = arrows::ArrowLayout::Ordinary;
        context
    }

    #[inline]
    pub(super) fn at(position: ExpressionPosition) -> Self {
        let (expression_start, expression_head) = position.initial_head();
        Self {
            position,
            arrow_layout: match position {
                ExpressionPosition::CallCallee { .. } | ExpressionPosition::NewCallee => {
                    arrows::ArrowLayout::Callee
                }
                ExpressionPosition::AssignmentRight(_)
                | ExpressionPosition::Initializer(_)
                | ExpressionPosition::PropertyValue => {
                    arrows::ArrowLayout::Assignment(arrows::ArrowHeadGap::Expression)
                }
                ExpressionPosition::BinaryOperand { .. } => arrows::ArrowLayout::Argument,
                _ => arrows::ArrowLayout::Ordinary,
            },
            expression_start,
            content_mode: ContentMode::Formatted,
            parentheses_owner: ParenthesesOwner::Expression,
            head_comments: HeadComments::Pending,
            claimed_head_end: 0,
            head_placement: HeadPlacement::default(),
            tail_owner: TailOwner::Expression,
            operand_indent: OperandIndent::Auto,
            protected_head_start: None,
            ignored_parentheses_closing: None,
            emitted_head_binding: EmittedHeadBinding::Pending,
            expression_head,
            computed_receiver: None,
            member_suffix: MemberReceiverSuffix::None,
            member_layout: if matches!(position, ExpressionPosition::AssignmentRight(_)) {
                MemberLayout::Rhs
            } else {
                MemberLayout::Normal
            },
            member_chain_layout: MemberChainLayout::Fluent,
            conditional_chain: ConditionalChain::Root,
            conditional_envelope: match position {
                ExpressionPosition::AssignmentRight(_)
                | ExpressionPosition::Initializer(_)
                | ExpressionPosition::UnaryArgument(_)
                | ExpressionPosition::RestrictedArgument
                | ExpressionPosition::AwaitArgument
                | ExpressionPosition::YieldArgument => ConditionalEnvelope::ContinuationRoot,
                _ => ConditionalEnvelope::Local,
            },
            source_parentheses_tail: None,
            source_tail_owner: SourceTailOwner::Consumer,
            jsx_callback: JsxCallbackContext::Ordinary,
            jsx_field_initializer: false,
            call_argument_owner: CallArgumentOwner::Ordinary,
            tail_boundary: TailBoundary::Separated,
            punctuation_destination: PunctuationDestination::Local,
            body_opening: BodyOpening::Plain,
        }
    }

    pub(super) fn with_expression_start(mut self, start: ExpressionStart) -> Self {
        self.expression_start = start;
        self
    }

    pub(in crate::formatter) fn with_lexical_head(
        mut self,
        identifier: Option<IdentifierReference>,
    ) -> Self {
        self.expression_head = identifier.map_or(ExpressionHead::None, ExpressionHead::Iteration);
        self
    }

    pub(super) fn with_parent_head(mut self, parent: Self) -> Self {
        self.expression_start = parent.expression_start;
        self.expression_head = parent.expression_head;
        self.claimed_head_end = parent.claimed_head_end;
        self.protected_head_start = parent.protected_head_start;
        self.emitted_head_binding = parent.emitted_head_binding;
        self.head_placement = parent.head_placement;
        self
    }

    fn resolve_emitted_head_binding(
        self,
        head: &NodeHead<'_>,
        binding: CommentBinding,
    ) -> CommentBinding {
        match self.emitted_head_binding {
            EmittedHeadBinding::Resolved {
                packet,
                binding: emitted,
            } if head
                .comments
                .first()
                .is_some_and(|first| first.span.start == packet.start)
                && head
                    .comments
                    .last()
                    .is_some_and(|last| last.span.end == packet.end) =>
            {
                binding.combine(emitted)
            }
            _ => binding,
        }
    }

    pub(super) fn inside_parentheses(mut self) -> Self {
        self.body_opening = BodyOpening::Plain;
        self.parentheses_owner = ParenthesesOwner::Parent;
        self.head_placement = HeadPlacement::default();
        self.source_parentheses_tail = None;
        self.expression_start = ExpressionStart::None;
        self.protected_head_start = None;
        self.emitted_head_binding = EmittedHeadBinding::Pending;
        self.punctuation_destination = PunctuationDestination::Local;
        self
    }

    fn with_body_opening(mut self, opening: BodyOpening) -> Self {
        self.body_opening = opening;
        self
    }

    pub(super) fn with_source_tail_owner(mut self, owner: SourceTailOwner) -> Self {
        self.source_tail_owner = owner;
        self
    }

    pub(super) fn with_tail_boundary(mut self, boundary: TailBoundary) -> Self {
        self.tail_boundary = boundary;
        self
    }

    pub(super) fn with_tail_owner(mut self, owner: TailOwner) -> Self {
        self.tail_owner = owner;
        self
    }

    pub(super) fn with_punctuation_destination(
        mut self,
        destination: PunctuationDestination,
    ) -> Self {
        self.punctuation_destination = destination;
        self
    }

    pub(super) fn punctuation_destination(self) -> PunctuationDestination {
        self.punctuation_destination
    }

    pub(super) fn is_formatted_conditional_rhs(&self, data: ExprData) -> bool {
        self.content_mode == ContentMode::Formatted
            && matches!(data, ExprData::ConditionalExpression(_))
    }

    pub(super) fn with_operand_indent(mut self, owner: OperandIndent) -> Self {
        self.operand_indent = owner;
        self
    }

    pub(super) fn with_decorated_function_call(mut self, call: Option<CallExpression>) -> Self {
        self.call_argument_owner = call.map_or(
            CallArgumentOwner::Ordinary,
            CallArgumentOwner::DecoratedFunction,
        );
        self
    }

    fn with_angular_test_wrapper(mut self, wrapper: CallExpression) -> Self {
        self.call_argument_owner = CallArgumentOwner::AngularTestWrapper(wrapper);
        self
    }

    fn with_jsx_callback(mut self, context: JsxCallbackContext) -> Self {
        self.jsx_callback = context;
        self
    }

    fn with_arrow_layout(mut self, layout: arrows::ArrowLayout) -> Self {
        self.arrow_layout = layout;
        self
    }

    pub(super) fn with_content_mode(mut self, mode: ContentMode) -> Self {
        self.content_mode = mode;
        if mode == ContentMode::Verbatim {
            self.head_placement = HeadPlacement::default();
        }
        self
    }
}

/// An expression selected and copied by the current raw emission plan.
#[derive(Clone, Copy)]
pub(super) struct CopiedRawExpression {
    owner: Expr,
}

impl CopiedRawExpression {
    pub(super) fn owner(self) -> Expr {
        self.owner
    }
}

/// The actual owner selected by a raw expression or type emission plan.
#[derive(Clone, Copy)]
pub(super) enum CopiedRawOwner {
    Expression(CopiedRawExpression),
    Type(TsType),
}

impl CopiedRawOwner {
    pub(super) fn span(self, ast: &Ast<'_>) -> Span {
        match self {
            Self::Expression(raw) => raw.owner().span(ast),
            Self::Type(raw) => raw.span(ast),
        }
    }

    pub(super) fn terminal(self, ast: &Ast<'_>) -> super::types::RawTypeTerminal {
        match self {
            Self::Expression(raw) => raw_tail::raw_expression_terminal(raw.owner(), ast),
            Self::Type(raw) => super::types::raw_type_terminal(raw, ast),
        }
    }

    pub(super) fn has_open_type_end(self, ast: &Ast<'_>) -> bool {
        self.terminal(ast) != super::types::RawTypeTerminal::Closed
    }
}

/// Closing parentheses on the same covered line can expose the same last
/// operand after formatting. Every other token ends that association.
#[derive(Clone, Copy)]
pub(super) struct CoveredItemEnd {
    line: Span,
    endpoints: Span,
}

#[derive(Clone, Copy)]
pub(super) enum ExpressionLineContext {
    Unconstrained,
    SourceLines,
    CoveredItem(CoveredItemEnd),
}

impl ExpressionLineContext {
    fn covered_item(self) -> Option<CoveredItemEnd> {
        match self {
            Self::CoveredItem(end) => Some(end),
            Self::Unconstrained | Self::SourceLines => None,
        }
    }
}

/// The boundary actually emitted by the expression, before a parent adds punctuation.
pub(super) enum ExpressionRightEdge {
    Closed,
    SourceFenceCandidate(CopiedRawOwner),
}

/// Comment ownership and the independently reported expression right edge.
pub(super) struct ExpressionOutput<'ast> {
    pub(super) pending: Option<ExpressionTail<'ast>>,
    pub(super) right_edge: ExpressionRightEdge,
    pub(super) punctuation_tail: Option<&'ast PunctuationTail<'ast>>,
}

impl<'ast> ExpressionOutput<'ast> {
    pub(super) fn copied(
        pending: Option<ExpressionTail<'ast>>,
        raw: Option<CopiedRawExpression>,
    ) -> Self {
        Self {
            pending,
            right_edge: raw.map_or(ExpressionRightEdge::Closed, |raw| {
                ExpressionRightEdge::SourceFenceCandidate(CopiedRawOwner::Expression(raw))
            }),
            punctuation_tail: None,
        }
    }

    pub(super) fn closed(pending: Option<ExpressionTail<'ast>>) -> Self {
        Self {
            pending,
            right_edge: ExpressionRightEdge::Closed,
            punctuation_tail: None,
        }
    }
}

/// The raw span and frame decisions selected once before emission.
struct PreparedVerbatimExpression {
    expression: Expr,
    span: Span,
    parenthesize: bool,
    grammar_barrier: bool,
    statement_guard: Option<ExpressionStart>,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_expression(
        &mut self,
        expression: Expr,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_expression_output(expression, context, writer)
            .map(|output| output.pending)
    }

    fn format_expression_output(
        &mut self,
        expression: Expr,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.format_expression_with_leading_comments_and_raw_end(
            expression,
            NodeHead {
                comments: &[],
                content_start: expression.span(self.ast).start,
                layout: CommentRunLayout::Leading(expression.span(self.ast).start),
                gap_end: None,
            },
            context,
            writer,
        )
    }

    fn format_expression_prepared_output(
        &mut self,
        expression: Expr,
        prepared: Option<ExpressionContent>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.format_expression_prepared_with_entry_output(
            expression,
            prepared,
            context,
            OrdinaryExpressionEntry,
            writer,
        )
    }

    fn format_expression_prepared_with_plan_output(
        &mut self,
        expression: Expr,
        prepared: Option<ExpressionContent>,
        context: ExpressionContext<'ast>,
        plan: &PreparedExpressionPlan<'_, 'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.format_expression_prepared_with_entry_output(
            expression,
            prepared,
            context,
            PlannedExpressionEntry(plan),
            writer,
        )
    }

    fn format_expression_prepared_with_entry_output<P: ExpressionEntry<'ast>>(
        &mut self,
        expression: Expr,
        prepared: Option<ExpressionContent>,
        context: ExpressionContext<'ast>,
        entry: P,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let binding = prepared
            .as_ref()
            .and_then(|content| content.parentheses)
            .map_or(super::comments::CommentBinding::Unbound, |removed| {
                removed.head.binding
            });
        self.format_expression_leading_with_entry(
            expression,
            prepared,
            ResolvedExpressionHead {
                head: NodeHead {
                    comments: &[],
                    content_start: expression.span(self.ast).start,
                    layout: CommentRunLayout::Source,
                    gap_end: None,
                },
                binding,
            },
            context,
            entry,
            writer,
        )
    }

    fn format_expression_prepared(
        &mut self,
        expression: Expr,
        prepared: Option<ExpressionContent>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_expression_prepared_output(expression, prepared, context, writer)
            .map(|output| output.pending)
    }

    pub(super) fn for_head_grammar_pair_is_enclosed(
        data: ExprData,
        position: ExpressionPosition,
    ) -> bool {
        matches!(
            position,
            ExpressionPosition::ForInitializer {
                parentheses: true,
                ..
            }
        ) && !matches!(
            data,
            ExprData::ParenthesizedExpression(_) | ExprData::SequenceExpression(_)
        )
    }

    pub(super) fn binary_grammar_pair_can_enclose(position: ExpressionPosition) -> bool {
        matches!(
            position,
            ExpressionPosition::UnaryArgument(_)
                | ExpressionPosition::CallCallee { .. }
                | ExpressionPosition::NewCallee
                | ExpressionPosition::MemberObject(_)
                | ExpressionPosition::MemberAssignmentObject
        )
    }

    pub(super) fn conditional_grammar_pair_is_enclosed(context: ExpressionContext<'ast>) -> bool {
        context.conditional_envelope == ConditionalEnvelope::OperationHead
            || matches!(
                context.position,
                ExpressionPosition::MemberObject(_)
                    | ExpressionPosition::MemberAssignmentObject
                    | ExpressionPosition::CallCallee { .. }
                    | ExpressionPosition::NewCallee
                    | ExpressionPosition::NonNullOperand
                    | ExpressionPosition::TypeBinaryOperand
            )
    }

    /// A conditional in test position borrows the indent of its enclosing pair.
    pub(super) fn conditional_test_pair_is_enclosed(
        data: ExprData,
        position: ExpressionPosition,
    ) -> bool {
        matches!(data, ExprData::ConditionalExpression(_))
            && matches!(position, ExpressionPosition::ConditionalTest)
    }

    fn formatted_expression_opening(&self, data: ExprData) -> ExpressionOpening {
        match data {
            ExprData::NewExpression(_) => ExpressionOpening::New,
            ExprData::MetaProperty(meta)
                if self.ast.get_utf8(meta.meta(self.ast).name(self.ast)) == "new" =>
            {
                ExpressionOpening::New
            }
            ExprData::ArrayExpression(_)
            | ExprData::TemplateLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::TsTypeAssertion(_)
            | ExprData::JsxElement(_)
            | ExprData::JsxFragment(_) => ExpressionOpening::AsiContinuation,
            ExprData::UnaryExpression(node)
                if matches!(
                    node.operator(self.ast),
                    UnaryOperator::Positive | UnaryOperator::Negate
                ) =>
            {
                ExpressionOpening::AsiContinuation
            }
            _ => ExpressionOpening::Other,
        }
    }

    fn verbatim_expression_opening(
        &self,
        expression: Expr,
        context: ExpressionContext<'ast>,
        parenthesized: bool,
    ) -> ExpressionOpening {
        if parenthesized || context.is_verbatim_statement_string(self.ast.expr_data(expression)) {
            return ExpressionOpening::AsiContinuation;
        }
        let source = self.source(expression.span(self.ast));
        match source.as_bytes() {
            [b'+', b'+', ..] | [b'-', b'-', ..] => ExpressionOpening::Other,
            [b'(' | b'[' | b'/' | b'+' | b'-' | b'`' | b'<', ..] => {
                ExpressionOpening::AsiContinuation
            }
            [b'n', b'e', b'w', ..]
                if TokenReader::new(self.ast.allocator(), source, self.ast.source_type())
                    .read(0)
                    .is_some_and(|token| token.tag() == TokenTag::New) =>
            {
                ExpressionOpening::New
            }
            _ => ExpressionOpening::Other,
        }
    }

    fn identifier_opening(&self, spelling: &str) -> ExpressionOpening {
        let token = TokenReader::new(self.ast.allocator(), spelling, self.ast.source_type())
            .read(0)
            .map(|token| token.tag());
        // TypeScript scans the import-source keyword as an identifier.
        match token {
            Some(TokenTag::Identifier | TokenTag::Source) => ExpressionOpening::Identifier,
            _ => ExpressionOpening::Other,
        }
    }

    pub(super) fn expression_needs_asi_guard(
        &self,
        expression: Expr,
        context: ExpressionContext<'ast>,
    ) -> Result<bool, FormatError> {
        Ok(self
            .expression_statement_opening::<false>(expression, context)?
            .needs_asi_guard())
    }

    /// Probe an identifier only for boundaries where TypeScript's declaration
    /// lookahead distinguishes an identifier token from a contextual keyword.
    pub(super) fn expression_statement_opening<const IDENTIFIERS: bool>(
        &self,
        mut expression: Expr,
        mut context: ExpressionContext<'ast>,
    ) -> Result<ExpressionOpening, FormatError> {
        loop {
            let data = match self.ast.expr_data(expression) {
                ExprData::ParenthesizedExpression(pair)
                    if context.is_call_or_member_receiver()
                        || context.position.is_operation_head_operand() =>
                {
                    let Some((inner, mode)) = self.source_parentheses_head_operand(pair, context)
                    else {
                        return Ok(ExpressionOpening::AsiContinuation);
                    };
                    expression = inner;
                    context.content_mode = mode;
                    continue;
                }
                data if context.is_verbatim() => {
                    return Ok(
                        self.copied_expression_opening::<IDENTIFIERS>(expression, data, context)
                    );
                }
                ExprData::ParenthesizedExpression(pair) => {
                    self.parenthesized_content_for_position(pair, context.position)
                        .data
                }
                data => data,
            };
            if self.expression_is_parenthesized(data, context)
                || matches!(
                    data,
                    ExprData::ParenthesizedExpression(_) | ExprData::SequenceExpression(_)
                )
            {
                return Ok(ExpressionOpening::AsiContinuation);
            }
            let operand = match data {
                ExprData::AssignmentExpression(assignment) => {
                    self.assignment_head_operand(assignment, context)?
                }
                ExprData::UpdateExpression(update) if !update.prefix(self.ast) => {
                    let target = self.update_source_target(update)?;
                    let mode = self.postfix_target_mode(update, &target);
                    target.statement_head_operand(context.with_content_mode(mode))
                }
                ExprData::ArrowFunctionExpression(arrow) => {
                    let opening = self.source_arrow(arrow)?.opening();
                    if IDENTIFIERS && opening == arrows::ArrowOpening::Identifier {
                        let ast = self.ast;
                        let Some(id) = arrow.params(ast).items(ast).first() else {
                            return Ok(ExpressionOpening::Other);
                        };
                        let parameter = ast.get_node_in_sub_range(id);
                        if let FormalParameterItemData::FormalParameter(parameter) =
                            ast.formal_parameter_item_data(parameter)
                            && let FormalParameterPatternData::BindingIdentifier(name) =
                                ast.formal_parameter_pattern_data(parameter.pattern(ast))
                        {
                            return Ok(self.identifier_opening(ast.get_utf8(name.name(ast))));
                        }
                    }
                    return Ok(opening.statement_opening());
                }
                _ => match self.printed_operand_head_step(data, context)? {
                    ExpressionHeadStep::Operand(child, next) => Some((child, next)),
                    ExpressionHeadStep::Verbatim(owner) => {
                        return Ok(self.copied_expression_opening::<IDENTIFIERS>(
                            owner,
                            self.ast.expr_data(owner),
                            context.with_content_mode(ContentMode::Verbatim),
                        ));
                    }
                    ExpressionHeadStep::Leaf => {
                        if IDENTIFIERS && let ExprData::IdentifierReference(name) = data {
                            return Ok(
                                self.identifier_opening(self.ast.get_utf8(name.name(self.ast)))
                            );
                        }
                        return Ok(self.formatted_expression_opening(data));
                    }
                },
            };
            let Some((child, child_context)) = operand else {
                // The assignment or update target prints its own opening delimiter.
                return Ok(ExpressionOpening::AsiContinuation);
            };
            expression = child;
            context = child_context;
        }
    }

    fn copied_expression_opening<const IDENTIFIERS: bool>(
        &self,
        expression: Expr,
        data: ExprData,
        context: ExpressionContext<'ast>,
    ) -> ExpressionOpening {
        let opening = self.verbatim_expression_opening(
            expression,
            context,
            self.verbatim_expression_is_parenthesized(data, context),
        );
        if IDENTIFIERS && opening == ExpressionOpening::Other {
            self.identifier_opening(self.source(expression.span(self.ast)))
        } else {
            opening
        }
    }

    /// Follow the operand selected for printing, including flattened or protected heads.
    pub(in crate::formatter) fn printed_operand_head_step(
        &self,
        data: ExprData,
        context: ExpressionContext<'ast>,
    ) -> Result<ExpressionHeadStep<'ast>, FormatError> {
        let (child, next) = if let Some(binary) = BinaryLike::from_data(data, self.ast) {
            self.binary_statement_head_operand(binary, context)?
        } else if let ExprData::ConditionalExpression(node) = data {
            self.conditional_statement_head_operand(node, context)?
        } else {
            return self.expression_head_step(data, context);
        };
        Ok(ExpressionHeadStep::Operand(child, next))
    }

    /// Layout can inspect child operands up to a copied source boundary.
    pub(in crate::formatter) fn expression_head_operand(
        &self,
        data: ExprData,
        context: ExpressionContext<'ast>,
    ) -> Result<Option<(Expr, ExpressionContext<'ast>)>, FormatError> {
        Ok(match self.expression_head_step(data, context)? {
            ExpressionHeadStep::Operand(child, next) => Some((child, next)),
            ExpressionHeadStep::Leaf | ExpressionHeadStep::Verbatim(_) => None,
        })
    }

    pub(in crate::formatter) fn expression_head_step(
        &self,
        data: ExprData,
        context: ExpressionContext<'ast>,
    ) -> Result<ExpressionHeadStep<'ast>, FormatError> {
        let (child, next) = if let Some(binary) = BinaryLike::from_data(data, self.ast) {
            let mut child_context = context;
            child_context.position = ExpressionPosition::BinaryOperand {
                operator: binary.operator,
                side: OperandSide::Left,
            };
            (binary.left, child_context)
        } else {
            match data {
                ExprData::TaggedTemplateExpression(template) => {
                    self.template_tag_head_operand(template, context)?
                }
                ExprData::CallExpression(call) => {
                    return self.source_call_head(call, context);
                }
                ExprData::MemberExpression(member) => {
                    return self.source_member_receiver(member, context);
                }
                ExprData::TsAsExpression(node) => self.type_binary_head_operand(
                    typescript::BinaryTypeExpression::As(node),
                    context,
                )?,
                ExprData::TsSatisfiesExpression(node) => self.type_binary_head_operand(
                    typescript::BinaryTypeExpression::Satisfies(node),
                    context,
                )?,
                ExprData::TsNonNullExpression(node) => {
                    let source = self.source_non_null(node)?;
                    (source.expression, source.operand_context(context))
                }
                ExprData::TsInstantiationExpression(node) => {
                    let expression = node.expression(self.ast);
                    let mode = if self.has_suppression {
                        self.prepare_expression_type_arguments(
                            expression,
                            node.type_arguments(self.ast),
                            AccessKind::Ordinary,
                        )?
                        .callee_mode
                    } else {
                        context.content_mode
                    };
                    (
                        expression,
                        self.instantiation_operand_context(node, context, mode),
                    )
                }
                ExprData::ChainExpression(chain) => {
                    (chain.expression(self.ast), context.chain_element())
                }
                ExprData::ConditionalExpression(conditional) => {
                    let mut child_context = context;
                    child_context.position = ExpressionPosition::ConditionalTest;
                    (conditional.test(self.ast), child_context)
                }
                _ => return Ok(ExpressionHeadStep::Leaf),
            }
        };
        Ok(ExpressionHeadStep::Operand(child, next))
    }

    /// Follow a copied chain to its original opening, including any source parenthesis.
    pub(in crate::formatter) fn source_chain_head(&self, mut data: ExprData) -> ExprData {
        loop {
            let child = match data {
                ExprData::MemberExpression(member) => member.object(self.ast),
                ExprData::CallExpression(call) => call.callee(self.ast),
                ExprData::TaggedTemplateExpression(template) => template.tag(self.ast),
                ExprData::TsNonNullExpression(node) => node.expression(self.ast),
                ExprData::TsInstantiationExpression(node) => node.expression(self.ast),
                ExprData::TsAsExpression(node) => node.expression(self.ast),
                ExprData::TsSatisfiesExpression(node) => node.expression(self.ast),
                ExprData::ChainExpression(chain) => chain.expression(self.ast),
                _ => return data,
            };
            data = self.ast.expr_data(child);
        }
    }

    /// Return the child's visible right edge after source and generated parentheses.
    fn exposed_right_operand(
        &self,
        operand: Expr,
        position: ExpressionPosition,
        parent_mode: ContentMode,
        operand_mode: ContentMode,
    ) -> Option<(ExprData, ContentMode)> {
        if parent_mode == ContentMode::Verbatim {
            return Some((self.ast.expr_data(operand), ContentMode::Verbatim));
        }
        let data = match operand_mode {
            ContentMode::Formatted => self.expression_data(operand),
            ContentMode::Verbatim => self.ast.expr_data(operand),
        };
        let content = self.source_parentheses_head_content(
            data,
            ExpressionContext::at(position).with_content_mode(operand_mode),
        );
        (self.expression_needs_parentheses(content.data, position, content.mode) == Some(false))
            .then_some((content.data, content.mode))
    }

    #[inline]
    pub(in crate::formatter) fn expression_is_parenthesized(
        &self,
        data: ExprData,
        context: ExpressionContext<'ast>,
    ) -> bool {
        if context.parentheses_owner != ParenthesesOwner::Expression {
            return false;
        }
        if self.expression_needs_parentheses(data, context.position, context.content_mode)
            == Some(true)
        {
            return true;
        }
        // Grammar is sufficient unless the expression starts a lexical head.
        if context.expression_start == ExpressionStart::None
            && context.computed_receiver.is_none()
            && !matches!(context.expression_head, ExpressionHead::Iteration(_))
        {
            return false;
        }
        self.expression_head_needs_parentheses(
            data,
            context.position,
            context.expression_start,
            context.computed_receiver,
            context.expression_head,
        )
    }

    fn expression_head_needs_parentheses(
        &self,
        data: ExprData,
        position: ExpressionPosition,
        start: ExpressionStart,
        computed_receiver: Option<Expr>,
        head: ExpressionHead,
    ) -> bool {
        matches!(position, ExpressionPosition::TypeBinaryOperand)
            && self.type_binary_head_needs_parentheses(data, start)
            || self.lexical_identifier_head_needs_parentheses(data, computed_receiver)
            || matches!(data, ExprData::ObjectExpression(_))
                && (start.is_statement()
                    || matches!(start, ExpressionStart::ArrowBody)
                    || matches!(head, ExpressionHead::Iteration(_)))
            || matches!(data, ExprData::Function(_) | ExprData::Class(_)) && start.is_statement()
            || matches!((data, head), (ExprData::IdentifierReference(node), ExpressionHead::Iteration(head)) if node == head)
    }

    /// Keep identifier heads that could start a declaration or a keyword expression.
    fn type_binary_head_needs_parentheses(&self, data: ExprData, start: ExpressionStart) -> bool {
        let statement = start.is_statement();
        if !statement && start != ExpressionStart::ForInitializer {
            return false;
        }
        let ExprData::IdentifierReference(identifier) = data else {
            return false;
        };
        let name = self.ast.get_utf8(identifier.name(self.ast));
        match name {
            "await" | "using" | "yield" | "let" => true,
            "interface" | "module" | "namespace" | "type" => statement,
            // TypeScript's statement-list lookahead rejects these modifiers
            // before another keyword on the same line.
            "accessor" | "private" | "protected" | "public" | "readonly" | "static" => {
                statement && start != ExpressionStart::StatementBody
            }
            _ => false,
        }
    }

    /// The actual computed receiver owns the lexical pair, not its whole member.
    fn lexical_identifier_head_needs_parentheses(
        &self,
        data: ExprData,
        computed_receiver: Option<Expr>,
    ) -> bool {
        let Some(receiver) = computed_receiver else {
            return false;
        };
        let ExprData::IdentifierReference(identifier) = data else {
            return false;
        };
        self.ast.get_utf8(identifier.name(self.ast)) == "let"
            && matches!(self.expression_data(receiver),
                ExprData::IdentifierReference(node) if node == identifier)
    }

    fn expression_has_declaration_head(&self, mut data: ExprData, mode: ContentMode) -> bool {
        if mode == ContentMode::Verbatim {
            return self.copied_expression_has_declaration_head(data);
        }
        let mut context = ExpressionContext::at(ExpressionPosition::Nested)
            .with_expression_start(ExpressionStart::ExportDefault);
        loop {
            if let ExprData::ParenthesizedExpression(pair) = data {
                let Some((inner, mode)) = self.source_parentheses_head_operand(pair, context)
                else {
                    return false;
                };
                context.content_mode = mode;
                data = self.ast.expr_data(inner);
                continue;
            }
            if self.expression_is_parenthesized(data, context) {
                return false;
            }
            if context.is_verbatim() {
                return self.copied_expression_has_declaration_head(data);
            }
            let operand = match data {
                ExprData::Function(_) | ExprData::Class(_) => return true,
                ExprData::AssignmentExpression(node) => self.assignment_head_operand(node, context),
                ExprData::UpdateExpression(node) if !node.prefix(self.ast) => {
                    self.update_source_target(node).map(|target| {
                        let mode = self.postfix_target_mode(node, &target);
                        target.statement_head_operand(context.with_content_mode(mode))
                    })
                }
                _ => match self.printed_operand_head_step(data, context) {
                    Ok(ExpressionHeadStep::Operand(child, next)) => Ok(Some((child, next))),
                    Ok(ExpressionHeadStep::Verbatim(owner)) => {
                        return self
                            .copied_expression_has_declaration_head(self.ast.expr_data(owner));
                    }
                    Ok(ExpressionHeadStep::Leaf) => return false,
                    Err(_) => return true,
                },
            };
            let (child, next) = match operand {
                Ok(Some(operand)) => operand,
                Ok(None) => return false,
                Err(_) => return true,
            };
            data = self.ast.expr_data(child);
            context = next;
        }
    }

    fn copied_expression_has_declaration_head(&self, mut data: ExprData) -> bool {
        loop {
            let next = match self.source_chain_head(data) {
                ExprData::Function(_) | ExprData::Class(_) => return true,
                ExprData::BinaryExpression(node) => node.left(self.ast),
                ExprData::LogicalExpression(node) => node.left(self.ast),
                ExprData::ConditionalExpression(node) => node.test(self.ast),
                ExprData::AssignmentExpression(node) => {
                    let swc_next_ecma_ast::AssignmentTargetData::SimpleAssignmentTarget(target) =
                        self.ast.assignment_target_data(node.left(self.ast))
                    else {
                        return false;
                    };
                    targets::SimpleTarget::new(self.ast, target).expression()
                }
                ExprData::UpdateExpression(node) if !node.prefix(self.ast) => {
                    targets::SimpleTarget::new(self.ast, node.argument(self.ast)).expression()
                }
                _ => return false,
            };
            data = self.ast.expr_data(next);
        }
    }

    fn is_nullish_conditional_operand(&self, data: ExprData, position: ExpressionPosition) -> bool {
        matches!(
            position,
            ExpressionPosition::ConditionalTest
                | ExpressionPosition::ConditionalConsequent
                | ExpressionPosition::ConditionalAlternate
        ) && matches!(data, ExprData::LogicalExpression(node)
            if node.operator(self.ast) == swc_next_ecma_ast::LogicalOperator::NullishCoalescing)
    }

    fn expression_needs_parentheses(
        &self,
        data: ExprData,
        position: ExpressionPosition,
        mode: ContentMode,
    ) -> Option<bool> {
        if mode == ContentMode::Formatted
            && matches!(
                position,
                ExpressionPosition::ForInitializer {
                    parentheses: true,
                    ..
                } | ExpressionPosition::ForInInitializer
            )
        {
            // An opaque source pair already supplies this header's grammar boundary.
            return Some(match data {
                ExprData::ParenthesizedExpression(_) => false,
                ExprData::IdentifierReference(_) => {
                    !matches!(position, ExpressionPosition::ForInInitializer)
                }
                _ => true,
            });
        }
        if matches!(position, ExpressionPosition::Decorator) {
            // An ignored source pair already satisfies decorator grammar.
            return Some(
                !(mode == ContentMode::Verbatim
                    && matches!(data, ExprData::ParenthesizedExpression(_)))
                    && !self.decorator_expression_is_unparenthesized(data),
            );
        }
        // Resolve primary expressions before inspecting child operators or
        // right edges. Lexical head protection is handled by the caller.
        match data {
            ExprData::IdentifierReference(_)
            | ExprData::ThisExpression(_)
            | ExprData::Super(_)
            | ExprData::MetaProperty(_)
            | ExprData::PrivateIdentifier(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::ArrayExpression(_)
            | ExprData::TemplateLiteral(_)
            | ExprData::RegExpLiteral(_) => Some(false),
            ExprData::ObjectExpression(object)
                if self.fragment_boundary.requires_parentheses(object) =>
            {
                Some(true)
            }
            // Only these two positions need to inspect the head of a call or lookup.
            ExprData::MemberExpression(_)
            | ExprData::CallExpression(_)
            | ExprData::ImportExpression(_)
                if !matches!(
                    position,
                    ExpressionPosition::NewCallee | ExpressionPosition::ExportDefault
                ) =>
            {
                Some(false)
            }
            ExprData::NumericLiteral(_) => Some(matches!(
                position,
                ExpressionPosition::MemberObject(_) | ExpressionPosition::MemberAssignmentObject
            )),
            ExprData::StringLiteral(_) => Some(
                mode == ContentMode::Formatted
                    && matches!(
                        position,
                        ExpressionPosition::Statement(StringStatement::Parenthesized)
                    ),
            ),
            _ => self.compound_expression_needs_parentheses(data, position, mode),
        }
    }

    fn compound_expression_needs_parentheses(
        &self,
        data: ExprData,
        position: ExpressionPosition,
        mode: ContentMode,
    ) -> Option<bool> {
        if let ExpressionPosition::BinaryOperand { operator, side } = position
            && self.ts_binary_operand_needs_parentheses(data, operator, side, mode)
        {
            return Some(true);
        }
        if self.comparison_list_parentheses(data) {
            return Some(true);
        }
        if let Some(scope) = self.for_initializer_span {
            if mode == ContentMode::Verbatim && self.opaque_initializer_needs_enclosure(data, scope)
            {
                return Some(true);
            }
            if let ExprData::BinaryExpression(node) = data
                && self.for_initializer_in_needs_parentheses(
                    BinaryOperatorKind::Binary(node.operator(self.ast)),
                    Expr::BinaryExpression(node),
                )
            {
                return Some(true);
            }
        }
        let data = if matches!(position, ExpressionPosition::Superclass) {
            let mut operand = data;
            let mut non_null = None;
            loop {
                let expression = match operand {
                    ExprData::ChainExpression(node) => node.expression(self.ast),
                    ExprData::TsNonNullExpression(node) => {
                        non_null = Some(node);
                        node.expression(self.ast)
                    }
                    ExprData::ParenthesizedExpression(node) if mode == ContentMode::Formatted => {
                        node.expression(self.ast)
                    }
                    _ => {
                        // A postfix assertion already frames its type-operator operand.
                        // Keep classifying the underlying runtime expression otherwise.
                        break if mode == ContentMode::Formatted
                            && matches!(
                                operand,
                                ExprData::TsAsExpression(_)
                                    | ExprData::TsSatisfiesExpression(_)
                                    | ExprData::TsTypeAssertion(_)
                                    | ExprData::TsInstantiationExpression(_)
                            ) {
                            non_null.map_or(operand, ExprData::TsNonNullExpression)
                        } else {
                            operand
                        };
                    }
                };
                operand = self.ast.expr_data(expression);
            }
        } else {
            data
        };
        let position = if matches!(position, ExpressionPosition::ForSequenceMember)
            && !matches!(data, ExprData::AssignmentExpression(_))
        {
            ExpressionPosition::SequenceMember
        } else {
            position
        };
        if matches!(position, ExpressionPosition::ExportDefault)
            && self.expression_has_declaration_head(data, mode)
        {
            return Some(true);
        }
        if matches!(
            position,
            ExpressionPosition::Superclass | ExpressionPosition::ArrowBody
        ) && matches!(data, ExprData::Class(node) if !node.decorators(self.ast).is_empty())
        {
            return Some(true);
        }
        if matches!(position, ExpressionPosition::TemplateTag)
            && matches!(
                data,
                ExprData::Function(_)
                    | ExprData::ArrowFunctionExpression(_)
                    | ExprData::AssignmentExpression(_)
                    | ExprData::ConditionalExpression(_)
                    | ExprData::BinaryExpression(_)
                    | ExprData::LogicalExpression(_)
                    | ExprData::UnaryExpression(_)
                    | ExprData::UpdateExpression(_)
                    | ExprData::AwaitExpression(_)
                    | ExprData::YieldExpression(_)
                    | ExprData::ChainExpression(_)
            )
        {
            return Some(true);
        }
        if matches!(data, ExprData::JsxElement(_) | ExprData::JsxFragment(_)) {
            return Some(Self::jsx_expression_needs_parentheses(position));
        }
        if matches!(position, ExpressionPosition::JsxSpreadAttribute)
            && matches!(
                data,
                ExprData::ConditionalExpression(_)
                    | ExprData::BinaryExpression(_)
                    | ExprData::LogicalExpression(_)
                    | ExprData::TsAsExpression(_)
                    | ExprData::TsSatisfiesExpression(_)
            )
        {
            return Some(true);
        }
        if let Some(needed) = typescript::type_expression_needs_parentheses(data, position) {
            return Some(needed);
        }
        // Both TypeScript suffixes attach to left-hand-side expressions.
        if matches!(
            position,
            ExpressionPosition::NonNullOperand | ExpressionPosition::InstantiationOperand { .. }
        ) && matches!(
            data,
            ExprData::UnaryExpression(_) | ExprData::UpdateExpression(_)
        ) {
            return Some(true);
        }
        if matches!(
            position,
            ExpressionPosition::TypeBinaryOperand
                | ExpressionPosition::TypeAssertionOperand
                | ExpressionPosition::NonNullOperand
                | ExpressionPosition::InstantiationOperand { .. }
        ) && matches!(
            data,
            ExprData::ArrowFunctionExpression(_)
                | ExprData::AssignmentExpression(_)
                | ExprData::ConditionalExpression(_)
                | ExprData::LogicalExpression(_)
                | ExprData::BinaryExpression(_)
                | ExprData::YieldExpression(_)
        ) {
            return Some(true);
        }
        match data {
            ExprData::SequenceExpression(_)
                if matches!(position, ExpressionPosition::Statement(_)) =>
            {
                // A statement's source can contain an unparenthesized comma expression.
                return Some(mode == ContentMode::Formatted);
            }
            ExprData::SequenceExpression(_) => {
                return Some(!matches!(
                    position,
                    ExpressionPosition::ForTest
                        | ExpressionPosition::ForUpdate
                        | ExpressionPosition::ForInitializer {
                            grammar: ForInitializerGrammar::Expression,
                            parentheses: false,
                        }
                ));
            }
            ExprData::ArrowFunctionExpression(_) => {
                return Some(matches!(
                    position,
                    ExpressionPosition::UnaryArgument(_)
                        | ExpressionPosition::ParenthesizedUnaryArgument(_)
                        | ExpressionPosition::AwaitArgument
                        | ExpressionPosition::BinaryOperand { .. }
                        | ExpressionPosition::MemberObject(_)
                        | ExpressionPosition::MemberAssignmentObject
                        | ExpressionPosition::CallCallee { .. }
                        | ExpressionPosition::NewCallee
                        | ExpressionPosition::Superclass
                        | ExpressionPosition::ConditionalTest
                ));
            }
            ExprData::AwaitExpression(_) | ExprData::YieldExpression(_) => {
                let low_precedence_parent = matches!(
                    position,
                    ExpressionPosition::UnaryArgument(_)
                        | ExpressionPosition::ParenthesizedUnaryArgument(_)
                        | ExpressionPosition::BinaryOperand { .. }
                        | ExpressionPosition::SpreadArgument
                        | ExpressionPosition::MemberObject(_)
                        | ExpressionPosition::MemberAssignmentObject
                        | ExpressionPosition::CallCallee { .. }
                        | ExpressionPosition::NewCallee
                        | ExpressionPosition::Superclass
                        | ExpressionPosition::ConditionalTest
                        | ExpressionPosition::TypeBinaryOperand
                        | ExpressionPosition::NonNullOperand
                        | ExpressionPosition::InstantiationOperand { .. }
                );
                let awaited_yield = matches!(data, ExprData::YieldExpression(_))
                    && matches!(position, ExpressionPosition::AwaitArgument);
                return Some(low_precedence_parent || awaited_yield);
            }
            ExprData::ChainExpression(_) => {
                return Some(matches!(
                    position,
                    ExpressionPosition::MemberObject(AccessKind::Ordinary)
                        | ExpressionPosition::CallCallee {
                            access: AccessKind::Ordinary,
                            ..
                        }
                        | ExpressionPosition::MemberAssignmentObject
                        | ExpressionPosition::NewCallee
                        | ExpressionPosition::NonNullOperand
                ));
            }
            ExprData::NewExpression(constructor) => {
                if matches!(position, ExpressionPosition::Superclass) {
                    return Some(true);
                }
                if mode == ContentMode::Formatted
                    || !matches!(
                        position,
                        ExpressionPosition::CallCallee { .. }
                            | ExpressionPosition::TemplateTag
                            | ExpressionPosition::MemberObject(_)
                            | ExpressionPosition::MemberAssignmentObject
                            | ExpressionPosition::NewCallee
                    )
                {
                    return Some(false);
                }
                let suffix_end = constructor.type_arguments(self.ast).map_or_else(
                    || constructor.callee(self.ast).span(self.ast).end,
                    |arguments| arguments.span(self.ast).end,
                );
                return Some(constructor.span(self.ast).end == suffix_end);
            }
            ExprData::IdentifierReference(_)
            | ExprData::Function(_)
            | ExprData::Class(_)
            | ExprData::Super(_)
            | ExprData::PrivateIdentifier(_)
            | ExprData::MetaProperty(_)
            | ExprData::ThisExpression(_)
            | ExprData::StringLiteral(_)
            | ExprData::TemplateLiteral(_)
            | ExprData::TaggedTemplateExpression(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::ArrayExpression(_)
            | ExprData::ObjectExpression(_)
            | ExprData::MemberExpression(_)
            | ExprData::CallExpression(_)
            | ExprData::ImportExpression(_)
            | ExprData::UnaryExpression(_)
            | ExprData::UpdateExpression(_)
            | ExprData::BinaryExpression(_)
            | ExprData::LogicalExpression(_)
            | ExprData::ConditionalExpression(_)
            | ExprData::AssignmentExpression(_)
            | ExprData::ParenthesizedExpression(_)
            | ExprData::TsNonNullExpression(_)
            | ExprData::TsInstantiationExpression(_) => {}
            _ => return None,
        }
        if matches!(position, ExpressionPosition::NewCallee)
            && self.new_callee_spine_needs_parentheses(data, mode)
        {
            return Some(true);
        }
        if matches!(position, ExpressionPosition::Superclass) {
            return Some(matches!(
                data,
                ExprData::ArrowFunctionExpression(_)
                    | ExprData::ObjectExpression(_)
                    | ExprData::TaggedTemplateExpression(_)
                    | ExprData::SequenceExpression(_)
                    | ExprData::AssignmentExpression(_)
                    | ExprData::ConditionalExpression(_)
                    | ExprData::UnaryExpression(_)
                    | ExprData::UpdateExpression(_)
                    | ExprData::BinaryExpression(_)
                    | ExprData::LogicalExpression(_)
                    | ExprData::YieldExpression(_)
                    | ExprData::AwaitExpression(_)
            ));
        }
        Some(match (position, data) {
            (ExpressionPosition::NewCallee, ExprData::Class(_)) => true,
            (
                ExpressionPosition::NewCallee | ExpressionPosition::CallCallee { .. },
                ExprData::Function(_),
            ) => true,
            (
                ExpressionPosition::MemberObject(_) | ExpressionPosition::MemberAssignmentObject,
                ExprData::UnaryExpression(_)
                | ExprData::UpdateExpression(_)
                | ExprData::BinaryExpression(_)
                | ExprData::LogicalExpression(_)
                | ExprData::ConditionalExpression(_),
            ) => true,
            (
                ExpressionPosition::CallCallee { .. } | ExpressionPosition::NewCallee,
                ExprData::UnaryExpression(_)
                | ExprData::UpdateExpression(_)
                | ExprData::BinaryExpression(_)
                | ExprData::LogicalExpression(_)
                | ExprData::ConditionalExpression(_),
            ) => true,
            (ExpressionPosition::Statement(_), ExprData::AssignmentExpression(node)) => matches!(
                self.ast.assignment_target_data(node.left(self.ast)),
                swc_next_ecma_ast::AssignmentTargetData::ObjectAssignmentTarget(_)
            ),
            (position, ExprData::AssignmentExpression(_)) => !matches!(
                position,
                ExpressionPosition::Statement(_)
                    | ExpressionPosition::Embedded
                    | ExpressionPosition::AssignmentRight(_)
                    | ExpressionPosition::TypePropertyKey
                    | ExpressionPosition::EnumInitializer
                    | ExpressionPosition::ForUpdate
                    | ExpressionPosition::ForSequenceMember
                    | ExpressionPosition::ForInitializer {
                        grammar: ForInitializerGrammar::Expression,
                        ..
                    }
            ),
            (
                ExpressionPosition::UnaryArgument(_)
                | ExpressionPosition::ParenthesizedUnaryArgument(_)
                | ExpressionPosition::AwaitArgument
                | ExpressionPosition::SpreadArgument
                | ExpressionPosition::BinaryOperand { .. }
                | ExpressionPosition::ConditionalTest,
                ExprData::ConditionalExpression(_),
            ) => true,
            (
                ExpressionPosition::UnaryArgument(parent)
                | ExpressionPosition::ParenthesizedUnaryArgument(parent),
                ExprData::UnaryExpression(unary),
            ) => {
                matches!(parent, UnaryOperator::Positive | UnaryOperator::Negate)
                    && unary.operator(self.ast) == parent
            }
            (
                ExpressionPosition::UnaryArgument(parent)
                | ExpressionPosition::ParenthesizedUnaryArgument(parent),
                ExprData::UpdateExpression(update),
            ) => {
                update.prefix(self.ast)
                    && matches!(
                        (parent, update.operator(self.ast)),
                        (UnaryOperator::Positive, UpdateOperator::Increment)
                            | (UnaryOperator::Negate, UpdateOperator::Decrement)
                    )
            }
            (
                ExpressionPosition::UnaryArgument(_)
                | ExpressionPosition::AwaitArgument
                | ExpressionPosition::SpreadArgument,
                ExprData::BinaryExpression(_) | ExprData::LogicalExpression(_),
            ) => true,
            (position, _) if self.is_nullish_conditional_operand(data, position) => true,
            (ExpressionPosition::BinaryOperand { operator, side }, _) => {
                operator.operand_needs_parentheses(data, side, self.ast)
            }
            (
                ExpressionPosition::Statement(_),
                ExprData::ObjectExpression(_) | ExprData::Function(_) | ExprData::Class(_),
            ) => true,
            _ => false,
        })
    }

    #[inline]
    fn expression_layout(&self, expression: Expr) -> ExpressionLayout {
        if matches!(
            self.expression_line_context,
            ExpressionLineContext::Unconstrained
        ) {
            return ExpressionLayout::Normal;
        }
        self.expression_layout_on_source_lines(expression)
    }

    #[inline(never)]
    fn expression_layout_on_source_lines(&self, expression: Expr) -> ExpressionLayout {
        let span = expression.span(self.ast);
        // A next-line marker before a terminal expression cannot follow the
        // last token when breaking the value. Keep an eligible value on its line.
        if self
            .expression_line_context
            .covered_item()
            .is_some_and(|covered| {
                covered.line.start <= span.start
                    && covered.endpoints.start <= span.end
                    && span.end <= covered.endpoints.end
                    && self.lint_next_line_covers(covered.endpoints.end - 1)
            })
            // Keep the complete chain eligible for grouping. Flattening only
            // its last call would attach it to a different group on reparse.
            && !matches!(
                self.fluent_chain_shape(self.ast.expr_data(expression)),
                FluentChainEligibility::Fluent
            )
        {
            return ExpressionLayout::Flat;
        }
        if self
            .coverage_lines
            .covers_single_line(self.ast.source(), span)
            || self.diagnostic_line_is_sensitive(span.start)
                && self.line_breaks(span.start, span.end) == 0
        {
            ExpressionLayout::Flat
        } else {
            ExpressionLayout::Normal
        }
    }

    fn verbatim_expression_is_parenthesized(
        &self,
        data: ExprData,
        context: ExpressionContext<'ast>,
    ) -> bool {
        self.expression_is_parenthesized(data, context)
            || context.parentheses_owner == ParenthesesOwner::Expression
                && context.expression_start.is_statement()
                && self.expression_has_declaration_head(data, ContentMode::Verbatim)
            || context.jsx_field_initializer
                && matches!(data, ExprData::JsxElement(_) | ExprData::JsxFragment(_))
            || matches!(context.expression_head, ExpressionHead::Iteration(_))
    }

    fn prepare_verbatim_expression(
        &self,
        expression: Expr,
        context: ExpressionContext<'ast>,
    ) -> Result<PreparedVerbatimExpression, FormatError> {
        let data = self.ast.expr_data(expression);
        let span = expression.span(self.ast);
        let parenthesize = self.verbatim_expression_is_parenthesized(data, context);
        let grammar_barrier = if matches!(
            data,
            ExprData::TsTypeAssertion(_)
                | ExprData::ParenthesizedExpression(_)
                | ExprData::AwaitExpression(_)
                | ExprData::YieldExpression(_)
        ) {
            self.source_shift_operand_needs_grammar_barrier(data, context)?
        } else {
            false
        };
        let statement_guard = context.expression_start.guard_for_head(|| {
            Ok(self
                .verbatim_expression_opening(expression, context, parenthesize)
                .needs_asi_guard())
        })?;
        Ok(PreparedVerbatimExpression {
            expression,
            span,
            parenthesize,
            grammar_barrier,
            statement_guard,
        })
    }

    fn format_verbatim_expression_with_raw_end(
        &mut self,
        expression: Expr,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<CopiedRawExpression>, FormatError> {
        let plan = self.prepare_verbatim_expression(expression, context)?;
        if let Some(start) = plan.statement_guard {
            start.write_statement_guard(writer);
        }
        if plan.parenthesize {
            writer.text("(");
        }
        if plan.grammar_barrier {
            writer.text("(");
        }
        self.format_verbatim_with_comments(
            plan.span,
            self.source_comments_in_range(plan.span),
            writer,
        )?;
        if plan.grammar_barrier {
            writer.text(")");
        }
        if plan.parenthesize {
            writer.text(")");
        }
        Ok(
            (!plan.parenthesize && !plan.grammar_barrier).then_some(CopiedRawExpression {
                owner: plan.expression,
            }),
        )
    }

    fn format_verbatim_expression(
        &mut self,
        expression: Expr,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_verbatim_expression_with_raw_end(expression, context, writer)
            .map(|_| ())
    }

    fn format_recursive_expression_data<P: ExpressionEntry<'ast>>(
        &mut self,
        expression: Expr,
        data: ExprData,
        context: ExpressionContext<'ast>,
        has_expression_parentheses: bool,
        entry: P,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let _scope = self.recursion_scope(expression)?;
        match data {
            ExprData::JsxElement(node) => {
                self.format_jsx_expression(
                    node.span(self.ast),
                    context,
                    writer,
                    |formatter, writer| formatter.format_jsx_element(node, writer),
                )?;
            }
            ExprData::JsxFragment(node) => {
                self.format_jsx_expression(
                    node.span(self.ast),
                    context,
                    writer,
                    |formatter, writer| formatter.format_jsx_fragment(node, writer),
                )?;
            }

            ExprData::TemplateLiteral(template) => {
                self.format_template_literal(template, writer)?
            }
            ExprData::TaggedTemplateExpression(template) => {
                return self
                    .format_tagged_template(template, context, writer)
                    .map(ExpressionOutput::closed);
            }
            ExprData::TsAsExpression(node) => {
                return self.format_binary_type_expression_output(
                    typescript::BinaryTypeExpression::As(node),
                    context,
                    writer,
                );
            }
            ExprData::TsSatisfiesExpression(node) => {
                return self.format_binary_type_expression_output(
                    typescript::BinaryTypeExpression::Satisfies(node),
                    context,
                    writer,
                );
            }
            ExprData::TsTypeAssertion(node) => {
                return self.format_type_assertion_output(node, context, writer);
            }
            ExprData::TsNonNullExpression(node) => {
                return self
                    .format_non_null(node, context, writer)
                    .map(ExpressionOutput::closed);
            }

            ExprData::TsInstantiationExpression(node) => {
                return self
                    .format_instantiation(node, context, writer)
                    .map(ExpressionOutput::closed);
            }
            ExprData::Class(class) => {
                self.format_class(class, context.position, has_expression_parentheses, writer)?
            }
            ExprData::ChainExpression(chain) => {
                let child_context = if self
                    .expression_is_parenthesized(ExprData::ChainExpression(chain), context)
                {
                    context.inside_parentheses()
                } else {
                    context
                };
                return self.format_expression_output(
                    chain.expression(self.ast),
                    child_context.chain_element(),
                    writer,
                );
            }
            ExprData::AwaitExpression(node) => {
                return self.format_suspension_output(
                    data,
                    context.position,
                    writer,
                    |fmt, writer| fmt.format_await_output(node, context, writer),
                );
            }
            ExprData::YieldExpression(node) => {
                return self.format_suspension_output(
                    data,
                    context.position,
                    writer,
                    |fmt, writer| {
                        fmt.format_yield_output(node, context.punctuation_destination(), writer)
                    },
                );
            }
            ExprData::ImportExpression(import) => {
                return self
                    .format_import_expression(import, writer)
                    .map(ExpressionOutput::closed);
            }
            ExprData::Function(function) => {
                self.format_function(function, writer)?;
            }
            ExprData::ArrowFunctionExpression(arrow) => {
                return self.format_arrow(arrow, context, arrows::ArrowFrame::Expression, writer);
            }
            ExprData::ArrayExpression(array) => {
                self.format_array(array, context.body_opening, writer)?
            }
            ExprData::ObjectExpression(object) => {
                self.format_object(object, context.body_opening, writer)?
            }
            ExprData::NewExpression(constructor) => {
                return self
                    .format_new(constructor, context, writer)
                    .map(ExpressionOutput::closed);
            }
            ExprData::MemberExpression(member) => {
                let eligibility = if context.member_chain_layout == MemberChainLayout::Local {
                    FluentChainEligibility::Unqualified
                } else {
                    self.fluent_chain_eligibility(data, context, self.expression_layout(expression))
                };
                match eligibility {
                    FluentChainEligibility::Fluent => {
                        return self.format_fluent_chain(expression, context, writer);
                    }
                    FluentChainEligibility::LocalMembers => {
                        return self
                            .format_member(
                                member,
                                {
                                    let mut local = context;
                                    local.member_chain_layout = MemberChainLayout::Local;
                                    local
                                },
                                writer,
                            )
                            .map(ExpressionOutput::closed);
                    }
                    FluentChainEligibility::Unqualified => {
                        return self
                            .format_member(member, context, writer)
                            .map(ExpressionOutput::closed);
                    }
                }
            }
            ExprData::CallExpression(call) => {
                if !matches!(context.call_argument_owner,
                    CallArgumentOwner::DecoratedFunction(owner) if owner == call)
                    && !chains::atomic_chain_head(self.ast.expr_data(call.callee(self.ast)))
                    && matches!(
                        self.fluent_chain_eligibility(
                            data,
                            context,
                            self.expression_layout(expression)
                        ),
                        FluentChainEligibility::Fluent
                    )
                    && !self.call_has_multiline_template_frame(call, &context)?
                {
                    return self.format_fluent_chain(expression, context, writer);
                }
                return self
                    .format_call(call, context, writer)
                    .map(ExpressionOutput::closed);
            }
            ExprData::BinaryExpression(node) => {
                return self.format_binary_output(
                    BinaryLike {
                        left: node.left(self.ast),
                        right: node.right(self.ast),
                        operator: BinaryOperatorKind::Binary(node.operator(self.ast)),
                    },
                    context,
                    BinaryLayout::Grouped,
                    writer,
                );
            }
            ExprData::LogicalExpression(node) => {
                return self.format_binary_output(
                    BinaryLike {
                        left: node.left(self.ast),
                        right: node.right(self.ast),
                        operator: BinaryOperatorKind::Logical(node.operator(self.ast)),
                    },
                    context,
                    BinaryLayout::Grouped,
                    writer,
                );
            }
            ExprData::AssignmentExpression(assignment) => {
                return self.format_assignment_with_raw_end(assignment, context, writer);
            }
            ExprData::ConditionalExpression(conditional) => {
                return self.format_conditional_with_raw_end(conditional, context, writer);
            }
            ExprData::UnaryExpression(unary) => {
                let prepared = match entry.plan() {
                    Some(PreparedExpressionPlan::Unary(unary)) => Some(*unary),
                    _ => None,
                };
                return self.format_unary_output(unary, context, prepared, writer);
            }
            ExprData::UpdateExpression(update) => {
                return self
                    .format_update(update, context, writer)
                    .map(ExpressionOutput::closed);
            }
            _ => return Err(self.unsupported("expression", expression)),
        }
        Ok(ExpressionOutput::closed(None))
    }
    fn record_object_argument(
        &mut self,
        expression: Expr,
        object: ObjectExpression,
        writer: &mut Writer<'ast>,
    ) -> Result<RecordedCollection<'ast>, FormatError> {
        let layout = self.expression_layout(expression);
        match layout {
            ExpressionLayout::Flat => {
                let (normal, ()) = writer.record_with_value(|writer| {
                    layout.write(writer, |writer| {
                        self.format_object(object, BodyOpening::Plain, writer)
                    })
                })?;
                Ok(RecordedCollection::fixed(normal))
            }
            ExpressionLayout::Normal => self.record_object(object, writer),
        }
    }

    fn record_array_argument(
        &mut self,
        expression: Expr,
        array: ArrayExpression,
        arity: ArrayArgumentArity,
        writer: &mut Writer<'ast>,
    ) -> Result<RecordedArrayArgument<'ast>, FormatError> {
        let layout = self.expression_layout(expression);
        match layout {
            ExpressionLayout::Flat => {
                let (normal, ()) = writer.record_with_value(|writer| {
                    layout.write(writer, |writer| {
                        self.format_array(array, BodyOpening::Plain, writer)
                    })
                })?;
                Ok(RecordedArrayArgument::Selected(RecordedCollection::fixed(
                    normal,
                )))
            }
            ExpressionLayout::Normal => self.record_array(array, arity, writer),
        }
    }

    pub(super) fn with_covered_item_end<T>(
        &mut self,
        end: u32,
        terminal_line: Option<Span>,
        write: impl FnOnce(&mut Self) -> Result<T, FormatError>,
    ) -> Result<T, FormatError> {
        match terminal_line {
            Some(line) => self.format_covered_item_end(end, line, write),
            None => write(self),
        }
    }

    #[cold]
    fn format_covered_item_end<T>(
        &mut self,
        end: u32,
        line: Span,
        write: impl FnOnce(&mut Self) -> Result<T, FormatError>,
    ) -> Result<T, FormatError> {
        let prefix = self
            .source(Span::new(line.start, end))
            .trim_end_matches(|c| c == ')' || super::source::is_source_horizontal_whitespace(c));
        let endpoints = Span::new(line.start + prefix.len() as u32, end);
        let previous = std::mem::replace(
            &mut self.expression_line_context,
            ExpressionLineContext::CoveredItem(CoveredItemEnd { line, endpoints }),
        );
        let result = write(self);
        self.expression_line_context = previous;
        result
    }

    fn format_argument_value(
        &mut self,
        argument: Argument,
        owner: ArgumentValueOwner,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        match self.ast.argument_data(argument) {
            ArgumentData::Expr(expression) => self.format_expression_prepared_output(
                expression,
                None,
                owner.context(mode),
                writer,
            ),
            ArgumentData::SpreadElement(spread) => {
                self.format_spread_element(spread, mode, None, writer)
            }
        }
    }

    fn format_spread_element(
        &mut self,
        spread: swc_next_ecma_ast::SpreadElement,
        mode: ContentMode,
        frame: Option<parentheses::SourceOpeningPacket<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        if mode == ContentMode::Verbatim {
            self.format_verbatim(spread.span(self.ast), writer)?;
            return Ok(ExpressionOutput::closed(None));
        }
        let argument = spread.argument(self.ast);
        writer.text("...");
        let comments = self.comments.between(Span::new(
            spread.span(self.ast).start + 3,
            argument.span(self.ast).start,
        ))?;
        let comments = self.comments.take(comments.len());
        let mode = self.content_mode(comments);
        self.format_comment_run(comments, CommentRunLayout::Source, writer)?;
        if let Some(last) = comments.last() {
            self.comment_gap_after(*last, argument.span(self.ast).start, writer);
        }
        let context =
            ExpressionContext::at(ExpressionPosition::SpreadArgument).with_content_mode(mode);
        if let Some(frame) = frame {
            self.format_source_opening_packet(frame, context, writer)
                .map(ExpressionOutput::closed)
        } else {
            self.format_expression_prepared_output(argument, None, context, writer)
        }
    }
}

#[cfg(test)]
fn assert_statement_head(source: &str, expected_guard: bool, expected_token: &str) {
    use super::test_support::{check_each_claim, with_first_expression};

    with_first_expression(source, |formatter, expression| {
        let context = ExpressionContext::at(ExpressionPosition::Statement(
            StringStatement::Parenthesized,
        ));
        let guard = check_each_claim(formatter, |formatter| {
            formatter
                .expression_needs_asi_guard(expression, context)
                .unwrap()
        });
        assert_eq!(guard, expected_guard);

        let mut options = formatter.options;
        options.semicolons = crate::Semicolons::AsNeeded;
        let mut writer = Writer::new(formatter.allocator);
        Formatter::new(formatter.ast, options, formatter.allocator)
            .format_program(&mut writer)
            .unwrap();
        let output = writer.finish().print(options.into());
        let mut tokens =
            TokenReader::new(formatter.allocator, &output, formatter.ast.source_type());
        let first = tokens.read(0).unwrap();
        let printed_guard = first.tag() == TokenTag::Semicolon;
        assert_eq!(printed_guard, expected_guard);
        let head = if printed_guard {
            tokens.read(first.end()).unwrap()
        } else {
            first
        };
        assert_eq!(head.text(&output), expected_token);
    });
}
