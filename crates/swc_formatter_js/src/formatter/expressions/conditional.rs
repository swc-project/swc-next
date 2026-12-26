//! Conditional positions, aligned branches, and prepared operator boundaries.

use swc_next_ecma_ast::{
    Comment, CommentKind, ConditionalExpression, Expr, ExprData, GetSpan, Span,
};

use super::assignment::RhsLayout;
use super::parentheses::{
    EmittedHeadAnnotation, ExpressionContent, PreparedGeneratedEnclosure, ReleasedExpressionHead,
    ResolvedExpressionHead,
};
use super::{
    ExpressionContext, ExpressionOutput, ExpressionPosition, ExpressionStart, Formatter,
    MemberReceiverSuffix, OperandIndent, ParenthesesOwner, TailOwner,
};
use crate::formatter::comments::{
    CommentBinding, CommentGap, CommentRoles, CommentRunLayout, ExpressionTail, NodeHead,
    PreparedCommentAdjacency,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::source::is_source_whitespace;
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::formatter::ternary::{TernaryBranch, TernaryLayout, parentheses_on_break};
use crate::{FormatError, document::Writer};

/// Continuation responsibility follows only an operation's actual head edge.
/// A direct root has no extra enclosure; a head borrows that root's scope.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ConditionalEnvelope {
    Local,
    ContinuationRoot,
    OperationHead,
}

impl ConditionalEnvelope {
    pub(super) fn terminal_head(self) -> Self {
        match self {
            Self::ContinuationRoot => Self::OperationHead,
            Self::Local | Self::OperationHead => Self::Local,
        }
    }
    pub(super) fn chain_head(self) -> Self {
        match self {
            Self::Local => Self::Local,
            Self::ContinuationRoot | Self::OperationHead => Self::OperationHead,
        }
    }
}

/// Branches share a root's layout decision; tests begin a separate chain.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ConditionalChain {
    Root,
    Standard,
    Jsx { first: Expr },
    JsxContainer,
}

impl ConditionalChain {
    fn is_jsx(self) -> bool {
        matches!(self, Self::Jsx { .. })
    }
}

#[derive(Clone, Copy)]
enum ConditionalLayout {
    Root,
    Enclosed,
    Test,
    Consequent,
    Alternate,
}

impl ConditionalLayout {
    fn indent_branches<'a, T>(
        self,
        writer: &mut Writer<'a>,
        write: impl FnOnce(&mut Writer<'a>) -> T,
    ) -> T {
        match self {
            Self::Root | Self::Enclosed | Self::Test => writer.indent(write),
            // The containing branch already owns the nested conditional's indent.
            Self::Consequent | Self::Alternate => write(writer),
        }
    }
}

struct ConditionalOperand {
    original: Expr,
    source_end: u32,
    operand_end: u32,
    source_start: u32,
}

struct PreparedConditional<'ast> {
    node: ConditionalExpression,
    test: ConditionalOperand,
    consequent: ConditionalOperand,
    alternate: ConditionalOperand,
    question: ConditionalBoundary<'ast>,
    colon: ConditionalBoundary<'ast>,
}

struct PreparedConditionalTest<'ast> {
    content: ExpressionContent,
    context: ExpressionContext<'ast>,
    before_question: Option<LineConstraint>,
}

struct ConditionalBranch<'ast> {
    operand: ConditionalOperand,
    inline_operator: bool,
    previous_end: u32,
    operand_indent: OperandIndent,
    position: ExpressionPosition,
    boundary: ResolvedConditionalBoundary<'ast>,
    following_mode: ContentMode,
    retain_tail: bool,
}

struct JsxConditionalCastTailPair<'ast> {
    value: Expr,
    exterior_head: NodeHead<'ast>,
    head: ResolvedExpressionHead<'ast>,
    tail: Span,
    exterior_tail: Span,
}

/// The source gap determines directive targets before either operand is printed.
/// A preceding operand can also release comments from inside its closing pair.
struct ConditionalBoundary<'ast> {
    operator: &'static str,
    source_range: Span,
    previous: Expr,
    source: Option<&'ast ConditionalSourceBoundary<'ast>>,
}

struct ConditionalSourceBoundary<'ast> {
    comments: &'ast [Comment],
    operator_start: u32,
    binding: CommentBinding,
    previous_mode: ContentMode,
    next_mode: ContentMode,
    suppression: Option<ConditionalSuppression<'ast>>,
    before_operator: LineConstraint,
    after_operator: LineConstraint,
}

/// Source suppression targets do not change when an inner envelope releases comments.
struct ConditionalSuppression<'ast> {
    previous: &'ast [Comment],
    following: &'ast [Comment],
}

/// Both the test's printed head and the branch layout use this same source operator.
struct ConditionalOperator<'ast> {
    start: u32,
    before_count: usize,
    suppression: Option<ConditionalSuppression<'ast>>,
}

impl ConditionalOperator<'_> {
    fn previous_mode(&self, formatter: &Formatter<'_, '_>) -> ContentMode {
        self.suppression
            .as_ref()
            .map_or(ContentMode::Formatted, |packet| {
                formatter.content_mode(packet.previous)
            })
    }
}

impl<'ast> ExpressionContext<'ast> {
    pub(super) fn is_jsx_conditional_branch(self) -> bool {
        self.conditional_chain.is_jsx()
            && matches!(
                self.position,
                ExpressionPosition::ConditionalConsequent
                    | ExpressionPosition::ConditionalAlternate
            )
    }

    // The conditional's immediate syntax owner sets the indent for all its binary operands.
    fn conditional_operand_indent(self) -> OperandIndent {
        match self.position {
            ExpressionPosition::Nested if self.operand_indent == OperandIndent::CallArgument => {
                OperandIndent::Expression
            }
            ExpressionPosition::RestrictedArgument
            | ExpressionPosition::CallCallee { .. }
            | ExpressionPosition::NewCallee => OperandIndent::Expression,
            _ => OperandIndent::Parent,
        }
    }

    fn conditional_test(self, mode: ContentMode) -> Self {
        Self::at(ExpressionPosition::ConditionalTest)
            .with_parent_head(self)
            .with_content_mode(mode)
            .with_tail_owner(TailOwner::ParentOperation)
    }
}

impl ConditionalBoundary<'_> {
    fn previous_mode(&self) -> ContentMode {
        self.source
            .map_or(ContentMode::Formatted, |source| source.previous_mode)
    }
}

/// One claimed packet supplies the previous tail and the following node head.
/// Its following content and head share that final packet scope. No already
/// printed operand can change mode.
struct ResolvedConditionalBoundary<'ast> {
    operator: &'static str,
    leading: &'ast [Comment],
    content: ExpressionContent,
    annotation: Option<EmittedHeadAnnotation>,
    next_binding: CommentBinding,
    next_mode: ContentMode,
    before_operator: LineConstraint,
    after_operator: LineConstraint,
    deferred_tail: DeferredConditionalTail<'ast>,
}

/// Only the exterior packet can outlive a generated JSX pair.
enum DeferredConditionalTail<'ast> {
    Empty,
    Whole {
        outer: &'ast [Comment],
        boundary_start: u32,
    },
    Split {
        outer: &'ast [Comment],
        previous_count: usize,
        boundary_start: u32,
    },
}

struct ConditionalOperatorHead<'ast> {
    comments: &'ast [Comment],
    source_end: u32,
    adjacency: PreparedCommentAdjacency,
}

/// The source packet is partitioned before any of its comments are emitted.
enum ConditionalTail<'ast> {
    Empty,
    Whole {
        comments: &'ast [Comment],
        source_end: u32,
    },
    Released {
        inner: &'ast [Comment],
        previous: &'ast [Comment],
        following: &'ast [Comment],
        source_end: u32,
        boundary_start: u32,
        gap: Option<CommentGap>,
        split_following: bool,
    },
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_conditional_enclosed(
        &mut self,
        conditional: ConditionalExpression,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let prepared = self.prepare_conditional(conditional)?;
        let chain = self.resolve_conditional_chain(context.conditional_chain, prepared.node);
        let context = context.with_conditional_chain(chain);
        let continuation = context.conditional_envelope == ConditionalEnvelope::OperationHead;
        let closing_line = if continuation {
            !self.options.experimental_ternaries
        } else {
            !chain.is_jsx() && Self::conditional_grammar_pair_has_breakable_close(context)
        };
        // With a static lookup, the branches and the closing parenthesis on
        // their own lines are one layout. A continuation can wrap the whole
        // receiver while its conditional fits on a single indented line.
        let layout = if (closing_line && !continuation)
            || (continuation && self.options.experimental_ternaries)
        {
            ConditionalLayout::Enclosed
        } else {
            ConditionalLayout::Root
        };
        let mut context = context.with_expression_start(ExpressionStart::None);
        context.protected_head_start = None;
        writer.group(false, |writer| {
            writer.text("(");
            let write = |writer: &mut Writer<'ast>| {
                let output = self.format_prepared_conditional(prepared, context, layout, writer)?;
                let line_tail = output.pending.as_ref().is_some_and(|tail| {
                    tail.comments
                        .last()
                        .is_some_and(|comment| comment.kind == CommentKind::Line)
                });
                self.format_expression_tail(output.pending, writer)?;
                Ok::<_, FormatError>(line_tail)
            };
            let line_tail = if continuation {
                writer.indent(|writer| {
                    writer.soft_line();
                    write(writer)
                })?
            } else {
                write(writer)?
            };
            // A line comment must end before the conditional's structural closer.
            if line_tail {
                writer.hard_line();
            } else if closing_line {
                self.expression_closing_constraint(conditional.span(self.ast).end)
                    .write_breakable(writer, FlatSeparator::Empty);
            }
            writer.text(")");
            Ok(None)
        })
    }

    pub(super) fn format_conditional(
        &mut self,
        conditional: ConditionalExpression,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_conditional_with_raw_end(conditional, context, writer)
            .map(|output| output.pending)
    }

    pub(super) fn format_conditional_with_raw_end(
        &mut self,
        conditional: ConditionalExpression,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let prepared = self.prepare_conditional(conditional)?;
        let layout = match context.position {
            ExpressionPosition::ConditionalTest => ConditionalLayout::Test,
            ExpressionPosition::ConditionalConsequent => ConditionalLayout::Consequent,
            ExpressionPosition::ConditionalAlternate => ConditionalLayout::Alternate,
            _ => ConditionalLayout::Root,
        };
        self.format_prepared_conditional(prepared, context, layout, writer)
    }

    fn format_prepared_conditional(
        &mut self,
        prepared: PreparedConditional<'ast>,
        context: ExpressionContext<'ast>,
        layout: ConditionalLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let chain = if self.options.experimental_ternaries
            && context.position == ExpressionPosition::JsxExpression
            && context.operand_indent == OperandIndent::Expression
        {
            ConditionalChain::JsxContainer
        } else {
            self.resolve_conditional_chain(context.conditional_chain, prepared.node)
        };
        let operand_indent = context.conditional_operand_indent();
        let mut test = PreparedConditionalTest {
            content: self.expression_content(prepared.test.original),
            context: context
                .conditional_test(prepared.question.previous_mode())
                .with_operand_indent(operand_indent)
                .with_conditional_chain(self.conditional_test_chain(chain, prepared.test.original)),
            before_question: None,
        };
        test.context = self.with_head_scope(test.context, &test.content);
        if chain == ConditionalChain::Standard {
            test.before_question = self.conditional_test_lint_gap(&prepared, &test);
        }
        // The complete conditional owns this exposed prefix. Emitting it inside
        // the test would make the prefix's required line break the branches.
        // A grammar frame or JSX container still owns its own opening.
        if test
            .content
            .parentheses
            .is_some_and(|removed| removed.head.has_comments)
            && prepared.test.source_start >= context.claimed_head_end
            && context.parentheses_owner == ParenthesesOwner::Expression
            && !matches!(context.position, ExpressionPosition::JsxExpression)
            && !self.expression_is_parenthesized(
                ExprData::ConditionalExpression(prepared.node),
                context,
            )
        {
            let (_, comments) = self.split_source_comments_by_start(prepared.test.source_start);
            if let Some(head) = self.released_conditional_test_head(
                prepared.test.original,
                &test.content,
                test.context,
                comments,
                chain == ConditionalChain::Standard
                    && !matches!(context.position, ExpressionPosition::PropertyValue),
            )? {
                let comments = self.comments.claim_pending(head.comments)?;
                test.context.claimed_head_end = head.content_start;
                test.context.expression_start = self.format_expression_head(
                    prepared.test.original,
                    NodeHead {
                        comments,
                        content_start: head.content_start,
                        layout: CommentRunLayout::Source,
                        gap_end: Some(head.content_start),
                    },
                    CommentBinding::Unbound,
                    test.context,
                    writer,
                )?;
            }
        }
        if let Some(released) = self.prepare_released_source_cast_head(
            prepared.test.original,
            &test.content,
            test.context,
        ) {
            test.context = self.format_released_source_cast_head(released, test.context, writer)?;
        }
        let indent_return = self.options.experimental_ternaries
            && context.position == ExpressionPosition::RestrictedArgument
            && context.operand_indent == OperandIndent::Expression;
        let write = |writer: &mut Writer<'ast>| {
            self.format_conditional_contents(prepared, test, context, layout, chain, writer)
        };
        match layout {
            ConditionalLayout::Root if indent_return => {
                writer.group(false, |writer| writer.indent(write))
            }
            ConditionalLayout::Root | ConditionalLayout::Test => writer.group(false, write),
            ConditionalLayout::Enclosed
            | ConditionalLayout::Consequent
            | ConditionalLayout::Alternate => write(writer),
        }
    }

    pub(super) fn conditional_tail_needs_enclosure(context: ExpressionContext<'ast>) -> bool {
        Self::conditional_grammar_pair_is_enclosed(context)
            || matches!(
                context.position,
                ExpressionPosition::BinaryOperand { .. }
                    | ExpressionPosition::TypeAssertionOperand
                    | ExpressionPosition::TemplateTag
                    | ExpressionPosition::UnaryArgument(_)
                    | ExpressionPosition::ArrowBody
            )
    }

    pub(super) fn conditional_grammar_pair_has_breakable_close(
        context: ExpressionContext<'ast>,
    ) -> bool {
        context.conditional_envelope == ConditionalEnvelope::OperationHead
            || context.member_suffix == MemberReceiverSuffix::Static
    }

    pub(super) fn resolve_conditional_chain(
        &self,
        chain: ConditionalChain,
        conditional: ConditionalExpression,
    ) -> ConditionalChain {
        match chain {
            ConditionalChain::Root if self.ast.is_jsx() && !self.options.experimental_ternaries => {
                self.conditional_chain(conditional)
            }
            ConditionalChain::Root => ConditionalChain::Standard,
            chain => chain,
        }
    }

    fn conditional_chain(&self, conditional: ConditionalExpression) -> ConditionalChain {
        fn first_jsx(formatter: &Formatter<'_, '_>, mut expression: Expr) -> Option<Expr> {
            loop {
                match formatter.ast.expr_data(expression) {
                    ExprData::JsxElement(_) | ExprData::JsxFragment(_) => return Some(expression),
                    ExprData::ParenthesizedExpression(node) => {
                        expression = node.expression(formatter.ast)
                    }
                    ExprData::ConditionalExpression(node) => {
                        return [
                            node.test(formatter.ast),
                            node.consequent(formatter.ast),
                            node.alternate(formatter.ast),
                        ]
                        .into_iter()
                        .find_map(|expression| first_jsx(formatter, expression));
                    }
                    _ => return None,
                }
            }
        }
        let first = [
            conditional.test(self.ast),
            conditional.consequent(self.ast),
            conditional.alternate(self.ast),
        ]
        .into_iter()
        .find_map(|expression| first_jsx(self, expression));
        first.map_or(ConditionalChain::Standard, |first| ConditionalChain::Jsx {
            first,
        })
    }

    pub(super) fn released_conditional_test_head(
        &self,
        expression: Expr,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
        source: &'ast [Comment],
        source_gap: bool,
    ) -> Result<Option<ReleasedExpressionHead<'ast>>, FormatError> {
        if !source_gap {
            return self.ordinary_released_expression_head(expression, content, context, source);
        }
        Ok(self
            .relocatable_released_expression_head(expression, content, context, source)?
            .filter(|head| self.released_head_requires_line(head.comments, head.content_start)))
    }

    pub(super) fn released_test_head_can_share_line(
        &self,
        head: &ReleasedExpressionHead<'_>,
    ) -> bool {
        let [comment] = head.comments else {
            return false;
        };
        comment.kind == CommentKind::Block
            && self.comment_roles(*comment).is_empty()
            && !self.comment_is_jsdoc_binding(*comment)
            && !self.has_comment_directive_in(Span::new(head.source.start, head.content_start))
            && self.line_breaks(comment.span.start, comment.span.end) == 0
            && self.line_breaks(comment.span.end, head.content_start) == 1
            && self.line_constraint(comment.span.end, head.content_start)
                == LineConstraint::Unconstrained
    }

    fn conditional_test_lint_gap(
        &self,
        prepared: &PreparedConditional<'ast>,
        test: &PreparedConditionalTest<'ast>,
    ) -> Option<LineConstraint> {
        if !self.has_lint_line_directives() {
            return None;
        }
        let gap = prepared.question.source_range;
        let mut end = gap.start;
        if let Some(removed) = test.content.parentheses
            && self.lint_gap_is_covered(removed.source.inner.end.checked_sub(1)?, end)
            && let Some(pair) = prepared.test.original.as_parenthesized_expression(self.ast)
            && self.source_parentheses_head_is_removable(pair, &test.content, test.context)
            && !self.expression_has_generated_head_frame(&test.content, test.context)
        {
            end = removed.source.inner.end;
        }
        // A test ending exactly at the source line's end still belongs to that
        // line, with or without a released closer.
        let covered_edge = end.checked_sub(1)?;
        if !self.lint_gap_is_covered(covered_edge, gap.end) {
            return None;
        }
        let source = prepared.question.source;
        let operator = source
            .map(|source| source.operator_start)
            .or_else(|| self.find_source_token(gap, "?"))?;
        let previous = self
            .source_comments_in_range(Span::new(end, operator))
            .last()
            .map_or(end, |last| last.span.end);
        // A released closer cannot enforce the covered test's line break, but
        // a source-bound tail already prints its own break before the operator.
        if self
            .lint_line_at(covered_edge)
            .is_some_and(|line| line.end < operator)
        {
            let tail_breaks_line = source
                .is_some_and(|source| !source.binding.allows_relocation(None))
                && previous > gap.start
                && self.line_breaks(gap.start, previous) != 0;
            if !tail_breaks_line {
                let remaining = self.source_line_breaks(gap.start.max(previous), operator);
                return Some(LineConstraint::NewLine(remaining.max(1)));
            }
        }
        Some(self.source_line_constraint(previous, operator))
    }

    fn conditional_test_chain(&self, chain: ConditionalChain, test: Expr) -> ConditionalChain {
        if chain == ConditionalChain::JsxContainer {
            return ConditionalChain::Standard;
        }
        let ConditionalChain::Jsx { first } = chain else {
            return chain;
        };
        let test = test.span(self.ast);
        let first = first.span(self.ast);
        // The witness is the first JSX in source-order traversal. Tests before
        // it were already checked; only tests after it remain unvisited.
        if test.end <= first.start {
            ConditionalChain::Standard
        } else if test.start <= first.start && first.end <= test.end {
            chain
        } else {
            ConditionalChain::Root
        }
    }

    fn prepare_conditional(
        &self,
        conditional: ConditionalExpression,
    ) -> Result<PreparedConditional<'ast>, FormatError> {
        let test = self.conditional_operand(conditional.test(self.ast));
        let consequent = self.conditional_operand(conditional.consequent(self.ast));
        let alternate = self.conditional_operand(conditional.alternate(self.ast));
        let question = self.conditional_boundary(&test, &consequent, "?")?;
        let colon = self.conditional_boundary(&consequent, &alternate, ":")?;
        Ok(PreparedConditional {
            node: conditional,
            test,
            consequent,
            alternate,
            question,
            colon,
        })
    }

    fn conditional_operand(&self, original: Expr) -> ConditionalOperand {
        let mut operand = original;
        if self.has_suppression {
            while let ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(operand) {
                operand = pair.expression(self.ast);
            }
        }
        ConditionalOperand {
            original,
            source_end: original.span(self.ast).end,
            operand_end: operand.span(self.ast).end,
            // The operand owns its inner head even when a source wrapper can
            // disappear. A following ignore can still retain that raw wrapper.
            source_start: original.span(self.ast).start,
        }
    }

    pub(super) fn conditional_statement_head_operand(
        &self,
        conditional: ConditionalExpression,
        parent: ExpressionContext<'ast>,
    ) -> Result<(Expr, ExpressionContext<'ast>), FormatError> {
        let test = conditional.test(self.ast);
        let mut mode = ContentMode::Formatted;
        if self.has_suppression {
            let span = Span::new(
                test.span(self.ast).end,
                conditional.consequent(self.ast).span(self.ast).start,
            );
            let comments = self.source_comments_in_range(span);
            if !comments.is_empty() {
                mode = self
                    .conditional_operator(
                        span,
                        comments,
                        "?",
                        self.conditional_operand(test).operand_end,
                    )?
                    .previous_mode(self);
            }
        }
        Ok((test, parent.conditional_test(mode)))
    }

    pub(in crate::formatter) fn has_conditional_branch(&self, node: ConditionalExpression) -> bool {
        [node.consequent(self.ast), node.alternate(self.ast)]
            .into_iter()
            .any(|branch| {
                matches!(
                    self.expression_data(branch),
                    ExprData::ConditionalExpression(_)
                )
            })
    }

    pub(super) fn ternary_rhs_layout(&self, node: ConditionalExpression) -> RhsLayout {
        if self.has_conditional_branch(node) {
            return RhsLayout::BreakAfterOperator;
        }
        let consequent = node.consequent(self.ast).span(self.ast);
        let gaps = [
            Span::new(node.test(self.ast).span(self.ast).end, consequent.start),
            Span::new(
                consequent.end,
                node.alternate(self.ast).span(self.ast).start,
            ),
        ];
        let multiline_comment = gaps.into_iter().any(|gap| {
            self.source_comments_in_range(gap).iter().any(|comment| {
                comment.kind == CommentKind::Block
                    && self.line_breaks(comment.span.start, comment.span.end) != 0
            })
        });
        RhsLayout::Ternary { multiline_comment }
    }

    fn experimental_conditional_layout(
        &self,
        prepared: &PreparedConditional<'ast>,
        layout: ConditionalLayout,
        container: ConditionalChain,
    ) -> TernaryLayout {
        let consequent = self.expression_data(prepared.consequent.original);
        let nested_consequent = matches!(consequent, ExprData::ConditionalExpression(_));
        let nested_alternate = matches!(
            self.expression_data(prepared.alternate.original),
            ExprData::ConditionalExpression(_)
        );
        let nested = matches!(
            layout,
            ConditionalLayout::Consequent | ConditionalLayout::Alternate | ConditionalLayout::Test
        );
        let chain = nested_alternate || matches!(layout, ConditionalLayout::Alternate);
        let jsx = container == ConditionalChain::JsxContainer;
        let test = prepared.test.original;
        let parenthesize_alternate = !nested
            && !nested_alternate
            && if jsx {
                matches!(consequent, ExprData::NullLiteral(_))
            } else {
                self.short_ternary_consequent(prepared.consequent.original)
                    && self.simple_ternary_test(test, 3)
                    && prepared.question.source.is_none_or(|source| {
                        source.comments.iter().all(|comment| {
                            comment.span.end <= source.operator_start
                                && self.line_breaks(prepared.test.source_end, comment.span.start)
                                    == 0
                        })
                    })
                    && prepared.colon.source.is_none_or(|source| {
                        source.comments.iter().all(|comment| {
                            comment.span.start > source.operator_start
                                || self
                                    .line_breaks(prepared.consequent.source_end, comment.span.start)
                                    != 0
                        })
                    })
            };
        TernaryLayout {
            chain,
            nested_alternate,
            parenthesize_alternate,
            jsx,
            group_head: chain
                || parenthesize_alternate
                || nested && self.simple_ternary_test(test, 1),
            break_consequent: nested_consequent
                || jsx
                    && (nested
                        || chain
                        || matches!(
                            consequent,
                            ExprData::JsxElement(_) | ExprData::JsxFragment(_)
                        )),
            force_break: nested_consequent || nested_alternate,
        }
    }

    fn simple_ternary_test(&self, expression: Expr, max_children: u8) -> bool {
        self.ternary_test_budget(expression, max_children + 1)
            .is_some()
    }

    /// Count scalar child nodes, stopping as soon as the small layout budget is spent.
    /// List elements such as call arguments do not contribute to this heuristic.
    fn ternary_test_budget(&self, expression: Expr, budget: u8) -> Option<u8> {
        let ast = self.ast;
        let remaining = budget.checked_sub(1)?;
        let data = self.expression_data(expression);
        if let Some(binary) = super::binary::BinaryLike::from_data(data, ast) {
            let remaining = self.ternary_test_budget(binary.left, remaining)?;
            return self.ternary_test_budget(binary.right, remaining);
        }
        match data {
            ExprData::MemberExpression(node) => {
                let remaining = self.ternary_test_budget(node.object(ast), remaining)?;
                match ast.property_key_data(node.property(ast)) {
                    swc_next_ecma_ast::PropertyKeyData::Expr(key) => {
                        self.ternary_test_budget(key, remaining)
                    }
                    _ => remaining.checked_sub(1),
                }
            }
            ExprData::CallExpression(node) => self.ternary_test_budget(node.callee(ast), remaining),
            ExprData::ChainExpression(node) => {
                self.ternary_test_budget(node.expression(ast), remaining)
            }
            ExprData::UnaryExpression(node) => {
                self.ternary_test_budget(node.argument(ast), remaining)
            }
            ExprData::AwaitExpression(node) => {
                self.ternary_test_budget(node.argument(ast), remaining)
            }
            ExprData::IdentifierReference(_)
            | ExprData::ThisExpression(_)
            | ExprData::NumericLiteral(_)
            | ExprData::StringLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::ArrayExpression(_)
            | ExprData::ObjectExpression(_)
            | ExprData::TemplateLiteral(_) => Some(remaining),
            _ => None,
        }
    }

    fn short_ternary_consequent(&self, mut expression: Expr) -> bool {
        let ast = self.ast;
        if self.source_has_comment_in_range(expression.span(ast)) {
            return false;
        }
        let Some(layout) = self.standalone_layout() else {
            return false;
        };
        let limit = usize::from(layout.line_width) / 4;
        loop {
            let content = self.expression_content(expression);
            let text = || self.source(content.expression.span(ast));
            match content.data {
                ExprData::UnaryExpression(node) => expression = node.argument(ast),
                ExprData::IdentifierReference(_) | ExprData::StringLiteral(_) => {
                    return text().encode_utf16().count() <= limit;
                }
                ExprData::RegExpLiteral(node) => {
                    return ast.get_utf8(node.pattern(ast)).encode_utf16().count() <= limit;
                }
                ExprData::TemplateLiteral(node) => {
                    return node.expressions(ast).is_empty()
                        && !text().contains('\n')
                        && text().encode_utf16().count() <= limit + 2;
                }
                ExprData::CallExpression(node) => {
                    return node.arguments(ast).is_empty()
                        && matches!(
                            self.expression_data(node.callee(ast)),
                            ExprData::IdentifierReference(_)
                        )
                        && self
                            .source(node.callee(ast).span(ast))
                            .encode_utf16()
                            .count()
                            + 2
                            <= limit;
                }
                ExprData::ThisExpression(_)
                | ExprData::NumericLiteral(_)
                | ExprData::BooleanLiteral(_)
                | ExprData::NullLiteral(_)
                | ExprData::BigIntLiteral(_) => return true,
                _ => return false,
            }
        }
    }

    fn format_conditional_contents(
        &mut self,
        prepared: PreparedConditional<'ast>,
        prepared_test: PreparedConditionalTest<'ast>,
        context: ExpressionContext<'ast>,
        layout: ConditionalLayout,
        chain: ConditionalChain,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let experimental = self
            .options
            .experimental_ternaries
            .then(|| self.experimental_conditional_layout(&prepared, layout, chain));
        let wrap_test = experimental.is_some()
            // A generated opening pair must not change an ASI boundary or
            // become part of an ignored operand on the next formatting pass.
            && !context.expression_start.needs_statement_guard()
            && prepared.question.previous_mode() == ContentMode::Formatted
            && !self.expression_is_parenthesized(prepared_test.content.data, prepared_test.context);
        let nested_test = matches!(
            prepared_test.content.data,
            ExprData::ConditionalExpression(_)
        );
        let groups = experimental.map(|layout| layout.begin(writer));
        let PreparedConditional {
            test,
            consequent,
            alternate,
            question,
            colon,
            ..
        } = prepared;
        let operand_indent = context.conditional_operand_indent();
        let default_before_operator = if chain.is_jsx() {
            LineConstraint::SameLine
        } else {
            LineConstraint::Unconstrained
        };
        let mut test_context = prepared_test.context;
        if question.previous_mode() == ContentMode::Verbatim {
            test_context.ignored_parentheses_closing =
                Some(Span::new(test.operand_end, test.source_end));
        }
        let write_test = |formatter: &mut Self, writer: &mut Writer<'ast>| {
            formatter.format_prepared_expression_with_leading_comments(
                test.original,
                prepared_test.content,
                NodeHead {
                    comments: &[],
                    content_start: test.source_start,
                    layout: CommentRunLayout::Source,
                    gap_end: None,
                },
                test_context,
                writer,
            )
        };
        let finish_test = |formatter: &mut Self, tail| {
            let (mut question, mut tail) = formatter.resolve_conditional_boundary(
                question,
                &consequent,
                tail,
                default_before_operator,
                false,
            )?;
            if let Some(constraint) = prepared_test.before_question {
                question.before_operator = constraint;
            }
            let head = (!chain.is_jsx())
                .then(|| formatter.split_conditional_operator_head(&mut tail))
                .flatten();
            Ok::<_, FormatError>((question, tail, head))
        };
        let (question, tail, question_head) = if wrap_test {
            parentheses_on_break(writer, |writer| {
                let tail = write_test(self, writer)?;
                let (mut question, tail, head) = finish_test(self, tail)?;
                // An ordinary trailing comment belongs to the test inside its
                // broken pair. The closing delimiter takes the operator's gap.
                if let ConditionalTail::Whole { comments, .. } = &tail
                    && !comments.is_empty()
                    && head.is_none()
                    && prepared_test.before_question.is_none()
                    && comments
                        .iter()
                        .all(|&comment| self.comment_roles(comment).is_empty())
                    && !self.diagnostic_range_is_sensitive(Span::new(
                        test.operand_end,
                        consequent.source_start,
                    ))
                {
                    self.format_conditional_tail(&tail, writer)?;
                    if matches!(question.before_operator, LineConstraint::NewLine(_))
                        || comments.iter().any(|comment| {
                            self.line_breaks(comment.span.start, comment.span.end) != 0
                        })
                    {
                        writer.break_parent();
                        question.before_operator = LineConstraint::SameLine;
                    }
                    Ok((question, ConditionalTail::Empty, head))
                } else {
                    Ok((question, tail, head))
                }
            })?
        } else if groups.is_none() && matches!(layout, ConditionalLayout::Alternate) {
            let tail = writer.align(2, |writer| write_test(self, writer))?;
            finish_test(self, tail)?
        } else {
            let tail = write_test(self, writer)?;
            finish_test(self, tail)?
        };
        if groups.is_some() && nested_test {
            writer.break_parent();
        }
        self.format_conditional_tail(&tail, writer)?;
        let consequent_end = consequent.source_end;
        // An inline consequent may span several lines before the colon.
        // Only branches that start on the target line lose their hanging indent.
        let target = if question.before_operator == LineConstraint::SameLine {
            self.lint_line_at(test.source_end.saturating_sub(1))
        } else {
            None
        };
        let inline_question = target.is_some_and(|line| consequent.source_start < line.end);
        let inline_colon = target.is_some_and(|line| alternate.source_start < line.end);
        let indent = !chain.is_jsx() && !self.options.experimental_ternaries;
        let write_branches = |writer: &mut Writer<'ast>| {
            let (question_layout, colon_layout) = groups.unzip();
            if let Some(head) = question_head {
                self.format_comment_run_after(
                    head.comments,
                    CommentRunLayout::SourceAfter(head.source_end),
                    head.adjacency,
                    writer,
                )?;
            }
            let colon = self.format_conditional_branch(
                ConditionalBranch {
                    operand: consequent,
                    inline_operator: inline_question,
                    previous_end: test.source_end,
                    operand_indent,
                    position: ExpressionPosition::ConditionalConsequent,
                    boundary: question,
                    following_mode: colon.previous_mode(),
                    retain_tail: false,
                },
                chain,
                question_layout,
                writer,
                |formatter, tail, enclosed, writer| {
                    let (boundary, tail) = formatter.resolve_conditional_boundary(
                        colon,
                        &alternate,
                        tail.pending,
                        default_before_operator,
                        enclosed,
                    )?;
                    formatter.format_conditional_tail(&tail, writer)?;
                    Ok(boundary)
                },
            )?;
            let write_alternate = |writer: &mut Writer<'ast>| {
                self.format_deferred_conditional_tail(&colon.deferred_tail, writer)?;
                self.format_conditional_branch(
                    ConditionalBranch {
                        operand: alternate,
                        inline_operator: inline_colon,
                        previous_end: consequent_end,
                        operand_indent,
                        position: ExpressionPosition::ConditionalAlternate,
                        boundary: colon,
                        following_mode: ContentMode::Formatted,
                        retain_tail: context.parentheses_owner == ParenthesesOwner::Parent
                            || Self::conditional_tail_needs_enclosure(context)
                            || matches!(context.position, ExpressionPosition::SequenceMember),
                    },
                    chain,
                    colon_layout,
                    writer,
                    |formatter, tail, enclosed, writer| {
                        if enclosed {
                            formatter.format_expression_tail(tail.pending, writer)?;
                            Ok(ExpressionOutput {
                                pending: None,
                                right_edge: tail.right_edge,
                                punctuation_tail: None,
                            })
                        } else {
                            Ok(tail)
                        }
                    },
                )
            };
            if indent && inline_question && !inline_colon {
                layout.indent_branches(writer, write_alternate)
            } else {
                write_alternate(writer)
            }
        };
        if indent && !inline_question {
            layout.indent_branches(writer, write_branches)
        } else {
            write_branches(writer)
        }
    }

    fn conditional_boundary(
        &self,
        previous: &ConditionalOperand,
        next: &ConditionalOperand,
        operator: &'static str,
    ) -> Result<ConditionalBoundary<'ast>, FormatError> {
        let span = Span::new(previous.source_end, next.source_start);
        let comments = self.source_comments_in_range(span);
        let boundary = ConditionalBoundary {
            operator,
            source_range: span,
            previous: previous.original,
            source: None,
        };
        let sensitive = self.diagnostic_range_is_sensitive(span);
        // The last token of a consequent can end a covered line. Keep the
        // colon and alternate on their original side of that line boundary.
        let lint_start = if operator == ":" {
            span.start.saturating_sub(1)
        } else {
            span.start
        };
        let keeps_lint_line = self.lint_gap_is_covered(lint_start, span.end);
        if comments.is_empty() && !sensitive && !keeps_lint_line {
            return Ok(boundary);
        }
        self.prepare_conditional_source_boundary(
            boundary,
            previous,
            next,
            comments,
            sensitive,
            keeps_lint_line,
        )
    }

    #[cold]
    fn prepare_conditional_source_boundary(
        &self,
        boundary: ConditionalBoundary<'ast>,
        previous: &ConditionalOperand,
        next: &ConditionalOperand,
        comments: &'ast [Comment],
        sensitive: bool,
        keeps_lint_line: bool,
    ) -> Result<ConditionalBoundary<'ast>, FormatError> {
        let span = boundary.source_range;
        let operator = boundary.operator;
        let source_operator =
            self.conditional_operator(span, comments, operator, previous.operand_end)?;
        let previous_mode = source_operator.previous_mode(self);
        let ConditionalOperator {
            start: operator_start,
            before_count,
            suppression,
        } = source_operator;
        let (before, after) = comments.split_at(before_count);
        let previous_binding = self.comment_run_binding(before.iter().copied(), |comment| {
            let roles = self.comment_roles(comment);
            // The next token is the operator, so a lone cast annotation has no operand.
            if CommentRoles::TYPE_CAST.contains(roles) || roles.contains(CommentRoles::SUPPRESSION)
            {
                CommentBinding::Unbound
            } else {
                CommentBinding::SourceBound
            }
        });
        let (following_binding, opening_only) = if suppression.is_some() {
            // The source suppression packet already owns its raw operand.
            // Preserve its independent placement rule around punctuation.
            (
                self.comment_run_binding(after.iter().copied(), |comment| {
                    if self.has_suppression_in(comment.span) {
                        CommentBinding::Unbound
                    } else {
                        self.expression_head_binding(std::slice::from_ref(&comment), next.original)
                    }
                }),
                false,
            )
        } else {
            let prepared = self.prepare_expression_source_head(after, next.original);
            let opening_only = sensitive
                && !after.is_empty()
                && self
                    .source_expression_opening_packet(next.original)
                    .is_some_and(|packet| {
                        after.last() == Some(&packet)
                            && !self.diagnostic_range_is_sensitive(Span::new(
                                operator_start,
                                packet.span.start,
                            ))
                    });
            (
                if opening_only {
                    prepared.lexical_binding
                } else {
                    prepared.binding
                },
                opening_only,
            )
        };
        // Only a complete opening-only packet can use lexical placement. Real
        // operator coverage and all other bound heads keep their source boundary.
        let binding = previous_binding.combine(following_binding);
        let binding = if keeps_lint_line || sensitive && !opening_only {
            CommentBinding::SourceBound
        } else {
            binding
        };
        let previous_end = before.last().map_or(span.start, |comment| comment.span.end);
        let next_start = after.first().map_or(span.end, |comment| comment.span.start);
        let trailing = suppression.as_ref().map_or(&[][..], |run| run.previous);
        let operator_gap = |start, end| {
            if keeps_lint_line {
                self.source_line_constraint(start, end)
            } else {
                self.line_constraint(start, end)
            }
        };
        let mut before_operator = operator_gap(previous_end, operator_start);
        if previous_mode == ContentMode::Verbatim
            && self
                .ignored_expression_retained_parentheses(
                    previous.original,
                    if operator == "?" {
                        ExpressionPosition::ConditionalTest
                    } else {
                        ExpressionPosition::ConditionalConsequent
                    },
                )
                .is_some_and(|frame| self.line_breaks(previous.operand_end, frame.end) != 0)
            && trailing.last().is_some_and(|comment| {
                comment.span.end <= operator_start
                    && self.line_breaks(comment.span.end, operator_start) == 0
            })
        {
            // A retained wrapper can put its real operand on an earlier line.
            // Keep an inline trailing packet inline even when that frame expands,
            // so it cannot reattach to the following conditional operand.
            before_operator = LineConstraint::SameLine;
        }
        if previous_mode == ContentMode::Verbatim
            && !binding.allows_relocation(None)
            && self.line_breaks(previous.source_end, operator_start) == 0
            && trailing.iter().any(|&comment| {
                comment.span.start > operator_start && self.has_suppression_in(comment.span)
            })
        {
            // A source-bound packet stays after the operator. Keep its trailing
            // ignore attached to the preceding operand on the same physical line.
            before_operator = LineConstraint::SameLine;
        }
        Ok(ConditionalBoundary {
            source: Some(self.allocator.alloc(ConditionalSourceBoundary {
                comments,
                operator_start,
                binding,
                previous_mode,
                next_mode: suppression.as_ref().map_or(ContentMode::Formatted, |run| {
                    self.content_mode(run.following)
                }),
                suppression,
                before_operator,
                after_operator: operator_gap(operator_start + 1, next_start),
            })),
            ..boundary
        })
    }

    fn conditional_operator(
        &self,
        span: Span,
        comments: &'ast [Comment],
        operator: &str,
        operand_end: u32,
    ) -> Result<ConditionalOperator<'ast>, FormatError> {
        let Some(start) = self.find_token(span, comments, operator) else {
            return Err(FormatError::unsupported(
                "conditional operator boundary",
                None,
                span,
            ));
        };
        let before_count = comments.partition_point(|comment| comment.span.end <= start);
        // Own-line packets can lead the next operand, while end-of-line packets
        // after the operator can still select the preceding operand.
        let suppression = (self.content_mode(comments) == ContentMode::Verbatim)
            .then(|| self.conditional_suppression(comments, before_count, operand_end, span.end));
        Ok(ConditionalOperator {
            start,
            before_count,
            suppression,
        })
    }

    fn conditional_suppression(
        &self,
        comments: &'ast [Comment],
        before_operator: usize,
        operand_end: u32,
        following_start: u32,
    ) -> ConditionalSuppression<'ast> {
        let mut trailing = 0;
        let mut offset = 0;
        for run in comments.chunk_by(|left, right| {
            self.source_line_breaks(left.span.end, right.span.start) == 0
                && self
                    .source(Span::new(left.span.end, right.span.start))
                    .chars()
                    .all(is_source_whitespace)
        }) {
            let first = run[0];
            let last = run[run.len() - 1];
            let end = offset + run.len();
            let next = comments
                .get(end)
                .map_or(following_start, |comment| comment.span.start);
            let ends_line = self.comment_run_ends_line(last, next);
            if self.source_position_starts_line(first.span.start)
                || ends_line && self.source_line_breaks(operand_end, first.span.start) != 0
            {
                break;
            }
            if offset < before_operator || ends_line {
                trailing = end;
            }
            if ends_line {
                break;
            }
            offset = end;
        }
        let (previous, following) = comments.split_at(trailing);
        ConditionalSuppression {
            previous,
            following,
        }
    }

    fn conditional_suppression_trailing_count(
        &self,
        suppression: &ConditionalSuppression<'ast>,
        comments: &'ast [Comment],
        source_range: Span,
        source_end: u32,
        before_operator: usize,
    ) -> usize {
        let inner_count =
            comments.partition_point(|comment| comment.span.end <= source_range.start);
        let inner = &comments[..inner_count];
        if suppression
            .previous
            .iter()
            .any(|&comment| !self.comment_roles(comment).is_empty())
            || self.diagnostic_range_is_sensitive(Span::new(source_end, source_range.start))
            || inner
                .iter()
                .any(|&comment| !self.comment_roles(comment).is_empty())
        {
            return suppression.previous.last().map_or(inner_count, |last| {
                comments.partition_point(|comment| comment.span.end <= last.span.end)
            });
        }
        // Classify the complete emitted run, while the source packet keeps its
        // prepared following-operand target regardless of ordinary placement.
        let (trailing, _) = self.split_separator_comments(
            comments,
            before_operator,
            source_end,
            Some(source_range.end),
        );
        // Ordinary comments outside a retained closing delimiter can still
        // trail that delimiter. Only the following semantic packet fixes the
        // placement frontier; its source suppression target is unchanged.
        let protected = comments[inner_count..]
            .iter()
            .position(|&comment| !self.comment_roles(comment).is_empty())
            .map_or(comments.len(), |offset| inner_count + offset);
        trailing.len().min(protected)
    }

    fn resolve_conditional_boundary(
        &mut self,
        boundary: ConditionalBoundary<'ast>,
        next: &ConditionalOperand,
        tail: Option<ExpressionTail<'ast>>,
        default_before_operator: LineConstraint,
        enclosed: bool,
    ) -> Result<(ResolvedConditionalBoundary<'ast>, ConditionalTail<'ast>), FormatError> {
        let source_end = tail.map_or(boundary.source_range.start, |tail| tail.source_end);
        if boundary.source.is_none() && source_end >= boundary.source_range.start {
            let content = self.expression_content(next.original);
            let next_binding = content
                .parentheses
                .map_or(CommentBinding::Unbound, |removed| removed.head.binding);
            return Ok((
                ResolvedConditionalBoundary {
                    operator: boundary.operator,
                    leading: &[],
                    content,
                    annotation: None,
                    next_binding,
                    next_mode: ContentMode::Formatted,
                    before_operator: default_before_operator,
                    after_operator: LineConstraint::Unconstrained,
                    deferred_tail: DeferredConditionalTail::Empty,
                },
                ConditionalTail::Empty,
            ));
        }
        self.resolve_conditional_source_boundary(
            boundary,
            next,
            source_end,
            default_before_operator,
            enclosed,
        )
    }

    #[cold]
    fn resolve_conditional_source_boundary(
        &mut self,
        boundary: ConditionalBoundary<'ast>,
        next: &ConditionalOperand,
        source_end: u32,
        default_before_operator: LineConstraint,
        enclosed: bool,
    ) -> Result<(ResolvedConditionalBoundary<'ast>, ConditionalTail<'ast>), FormatError> {
        let source = boundary.source;
        let comments = if source_end < boundary.source_range.start {
            // Include the released closing pair in the source run even if a child
            // already emitted part of it. Its geometry still determines attachment.
            self.source_comments_in_range(Span::new(source_end, boundary.source_range.end))
        } else {
            source.map_or(&[][..], |source| source.comments)
        };
        let (pending, trailing_count) = if comments.is_empty() {
            (comments, 0)
        } else {
            let trailing =
                self.conditional_trailing_comment_count(&boundary, comments, source_end, enclosed);
            let pending = self.comments.pending_suffix(comments);
            let already_claimed = comments.len() - pending.len();
            (pending, trailing.saturating_sub(already_claimed))
        };
        let (trailing, leading) = pending.split_at(trailing_count);

        let suppression = source.and_then(|source| source.suppression.as_ref());
        let leading_before_operator = source.is_some_and(|source| {
            !source.binding.allows_relocation(None)
                && source.next_mode == ContentMode::Verbatim
                && suppression.is_some_and(|suppression| {
                    suppression
                        .following
                        .first()
                        .is_some_and(|comment| comment.span.start < source.operator_start)
                })
        });
        let (next_mode, before_operator, after_operator) = source.map_or(
            (
                ContentMode::Formatted,
                LineConstraint::Unconstrained,
                LineConstraint::Unconstrained,
            ),
            |source| {
                (
                    source.next_mode,
                    source.before_operator,
                    source.after_operator,
                )
            },
        );
        // Prepare the child only after its complete emitted head is known.
        // Source coverage stays immutable while the remaining packet determines
        // which foreign comments still belong to this operand's opening scope.
        let content = self.expression_content_with_leading(next.original, leading);
        let next_binding = self.expression_head_binding(leading, next.original);
        let next_binding = content.parentheses.map_or(next_binding, |removed| {
            next_binding.combine(removed.head.binding)
        });
        let annotation = if matches!(next_binding, CommentBinding::Unbound) {
            self.emitted_head_annotation(leading)
        } else {
            None
        };
        let before_operator = if before_operator == LineConstraint::Unconstrained
            && (trailing
                .last()
                .is_some_and(|comment| comment.kind == swc_next_ecma_ast::CommentKind::Line)
                || self.comment_run_has_own_line_tail(trailing, source_end))
        {
            // Finish the preceding operand's packet before emitting punctuation;
            // an inline line suffix must not drift into the following enclosure.
            LineConstraint::NewLine(1)
        } else {
            before_operator
        };
        let before_operator = match before_operator {
            LineConstraint::Unconstrained => default_before_operator,
            constraint => constraint,
        };
        // A head can use the operator's opening only when its gap can break,
        // independently of the following operand's raw target binding.
        let operator_provides_opening = before_operator != LineConstraint::SameLine
            && boundary
                .source
                .is_some_and(|source| source.binding.allows_relocation(None));
        let after_operator = if after_operator == LineConstraint::Unconstrained
            && !operator_provides_opening
            && self
                .suppressed_comment_runs(leading, next.source_start)
                .next()
                .is_some_and(|(run, position)| {
                    matches!(position, SuppressionPosition::OwnLine)
                        && run[0].span.start == leading[0].span.start
                }) {
            LineConstraint::NewLine(1)
        } else {
            after_operator
        };
        let defer_exterior = |outer: &[Comment]| {
            enclosed
                && outer.first().is_some_and(|first| {
                    boundary
                        .previous
                        .as_parenthesized_expression(self.ast)
                        .is_some()
                        && (first.kind == CommentKind::Line
                            || self.comment_is_diagnostic_directive(*first))
                        || self.line_breaks(boundary.source_range.start, first.span.start) != 0
                })
        };
        let (tail, deferred_tail) = if trailing.is_empty() {
            (ConditionalTail::Empty, DeferredConditionalTail::Empty)
        } else if let Some(suppression) = suppression {
            let prefix =
                trailing.partition_point(|comment| comment.span.end <= boundary.source_range.start);
            let (inner, outer) = trailing.split_at(prefix);
            let split_following = leading_before_operator && !outer.is_empty();
            let previous_count = if split_following {
                suppression.previous.last().map_or(0, |last| {
                    outer.partition_point(|comment| comment.span.end <= last.span.end)
                })
            } else {
                outer.len()
            };
            if defer_exterior(outer) {
                let inside = if inner.is_empty() {
                    ConditionalTail::Empty
                } else {
                    ConditionalTail::Whole {
                        comments: inner,
                        source_end,
                    }
                };
                let outside = if split_following {
                    DeferredConditionalTail::Split {
                        outer,
                        previous_count,
                        boundary_start: boundary.source_range.start,
                    }
                } else {
                    DeferredConditionalTail::Whole {
                        outer,
                        boundary_start: boundary.source_range.start,
                    }
                };
                (inside, outside)
            } else {
                let (previous, following) = outer.split_at(previous_count);
                let gap = (!outer.is_empty()
                    && (!split_following || !previous.is_empty())
                    && inner.last().is_some_and(|comment| {
                        comment.kind == swc_next_ecma_ast::CommentKind::Line
                    }))
                .then(|| {
                    self.prepare_comment_boundary(inner, source_end, boundary.source_range.start)
                        .gap()
                });
                let inside = ConditionalTail::Released {
                    inner,
                    previous,
                    following,
                    source_end,
                    boundary_start: boundary.source_range.start,
                    gap,
                    split_following,
                };
                (inside, DeferredConditionalTail::Empty)
            }
        } else if enclosed {
            let prefix =
                trailing.partition_point(|comment| comment.span.end <= boundary.source_range.start);
            let (inner, outer) = trailing.split_at(prefix);
            if defer_exterior(outer) {
                let inside = if inner.is_empty() {
                    ConditionalTail::Empty
                } else {
                    ConditionalTail::Whole {
                        comments: inner,
                        source_end,
                    }
                };
                let outside = DeferredConditionalTail::Whole {
                    outer,
                    boundary_start: boundary.source_range.start,
                };
                (inside, outside)
            } else {
                (
                    ConditionalTail::Whole {
                        comments: trailing,
                        source_end,
                    },
                    DeferredConditionalTail::Empty,
                )
            }
        } else {
            (
                ConditionalTail::Whole {
                    comments: trailing,
                    source_end,
                },
                DeferredConditionalTail::Empty,
            )
        };
        self.comments.claim(pending)?;
        Ok((
            ResolvedConditionalBoundary {
                operator: boundary.operator,
                leading,
                content,
                annotation,
                next_binding,
                next_mode,
                before_operator,
                after_operator,
                deferred_tail,
            },
            tail,
        ))
    }

    fn conditional_trailing_comment_count(
        &self,
        boundary: &ConditionalBoundary<'ast>,
        comments: &'ast [Comment],
        source_end: u32,
        enclosed: bool,
    ) -> usize {
        let before_operator = if let Some(source) = boundary.source {
            let count =
                comments.partition_point(|comment| comment.span.end <= source.operator_start);
            if !source.binding.allows_relocation(None) {
                return count;
            }
            if let Some(suppression) = &source.suppression {
                return self.conditional_suppression_trailing_count(
                    suppression,
                    comments,
                    boundary.source_range,
                    source_end,
                    count,
                );
            }
            count
        } else {
            // An empty source gap can only acquire comments from its left operand.
            comments.len()
        };
        let (trailing, _) = self.split_separator_comments(
            comments,
            before_operator,
            source_end,
            Some(boundary.source_range.end),
        );
        // A released source pair cannot reclaim the following operator's head.
        if enclosed
            && boundary
                .previous
                .as_parenthesized_expression(self.ast)
                .is_some()
        {
            trailing.len().min(before_operator)
        } else {
            trailing.len()
        }
    }

    fn split_conditional_operator_head(
        &self,
        tail: &mut ConditionalTail<'ast>,
    ) -> Option<ConditionalOperatorHead<'ast>> {
        let ConditionalTail::Whole {
            comments,
            source_end,
        } = tail
        else {
            return None;
        };
        // A packet beginning on its own line shares the operator's indentation.
        let first = comments
            .iter()
            .position(|comment| self.layout_position_starts_line(comment.span.start))?;
        let (previous, comments_in_head) = comments.split_at(first);
        *comments = previous;
        Some(ConditionalOperatorHead {
            comments: comments_in_head,
            source_end: previous.last().map_or(*source_end, |last| last.span.end),
            adjacency: PreparedCommentAdjacency::after_comments(previous),
        })
    }

    fn format_conditional_tail(
        &self,
        tail: &ConditionalTail<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match tail {
            ConditionalTail::Empty => {}
            ConditionalTail::Whole {
                comments,
                source_end,
            } => {
                self.format_comment_run(
                    comments,
                    CommentRunLayout::SourceAfter(*source_end),
                    writer,
                )?;
            }
            ConditionalTail::Released {
                inner,
                previous,
                following,
                source_end,
                boundary_start,
                gap,
                split_following,
            } => {
                self.format_comment_run(inner, CommentRunLayout::SourceAfter(*source_end), writer)?;
                let layout = if let Some(gap) = gap {
                    gap.constraint().write(writer, FlatSeparator::Empty, |_| {});
                    CommentRunLayout::Source
                } else {
                    CommentRunLayout::SourceAfter(*boundary_start)
                };
                self.format_comment_run(previous, layout, writer)?;
                if *split_following {
                    writer.hard_line();
                    self.format_comment_run(following, CommentRunLayout::Source, writer)?;
                }
            }
        }
        Ok(())
    }

    fn format_deferred_conditional_tail(
        &self,
        tail: &DeferredConditionalTail<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match tail {
            DeferredConditionalTail::Empty => {}
            DeferredConditionalTail::Whole {
                outer,
                boundary_start,
            } => {
                self.format_comment_run(
                    outer,
                    CommentRunLayout::SourceAfter(*boundary_start),
                    writer,
                )?;
            }
            DeferredConditionalTail::Split {
                outer,
                previous_count,
                boundary_start,
            } => {
                let (previous, following) = outer.split_at(*previous_count);
                self.format_comment_run(
                    previous,
                    CommentRunLayout::SourceAfter(*boundary_start),
                    writer,
                )?;
                writer.hard_line();
                self.format_comment_run(following, CommentRunLayout::Source, writer)?;
            }
        }
        Ok(())
    }

    fn jsx_conditional_branch_generates_pair(
        &self,
        data: ExprData,
        position: ExpressionPosition,
    ) -> bool {
        match data {
            ExprData::NullLiteral(_) | ExprData::ParenthesizedExpression(_) => false,
            ExprData::IdentifierReference(identifier) => {
                self.ast.get_utf8(identifier.name(self.ast)) != "undefined"
            }
            ExprData::ConditionalExpression(_) => {
                !matches!(position, ExpressionPosition::ConditionalAlternate)
            }
            _ => true,
        }
    }

    fn prepare_jsx_conditional_cast_tail_pair(
        &self,
        content: &ExpressionContent,
        position: ExpressionPosition,
    ) -> Option<JsxConditionalCastTailPair<'ast>> {
        if !self.has_type_casts {
            return None;
        }
        let ExprData::ParenthesizedExpression(pair) = content.data else {
            return None;
        };
        let span = pair.span(self.ast);
        let value = pair.expression(self.ast);
        let value_span = value.span(self.ast);
        let source = content
            .parentheses
            .map_or(span, |removed| removed.source.outer);
        let tail_span = Span::new(value_span.end, span.end);
        let tail = self.source_comments_in_range(tail_span);
        let mut has_cast = false;
        let tail_is_unbound = tail.iter().all(|&comment| {
            let roles = self.comment_roles(comment);
            has_cast |= roles.contains(CommentRoles::TYPE_CAST);
            // The real closer ends the packet. A cast tag here has no target.
            comment.kind == CommentKind::Block
                && CommentRoles::TYPE_CAST.contains(roles)
                && !self.comment_needs_jsdoc_enclosure(comment)
        });
        if !has_cast
            || !tail_is_unbound
            || self.diagnostic_range_is_sensitive(source)
            || !self.jsx_conditional_branch_generates_pair(self.expression_data(value), position)
        {
            return None;
        }

        let heads = self.source_comments_in_range(Span::new(source.start, value_span.start));
        let (exterior, leading) =
            heads.split_at(heads.partition_point(|comment| comment.span.start < span.start));
        if !matches!(
            self.expression_head_binding(leading, value),
            CommentBinding::Unbound
        ) || leading
            .iter()
            .any(|&comment| self.comment_needs_jsdoc_enclosure(comment))
        {
            return None;
        }
        Some(JsxConditionalCastTailPair {
            value,
            exterior_head: self.conditional_branch_head(exterior, span.start, false),
            head: ResolvedExpressionHead {
                head: self.conditional_branch_head(leading, value_span.start, false),
                binding: CommentBinding::Unbound,
            },
            tail: tail_span,
            exterior_tail: Span::new(span.end, source.end),
        })
    }

    fn conditional_branch_head(
        &self,
        comments: &'ast [Comment],
        start: u32,
        preserve_source: bool,
    ) -> NodeHead<'ast> {
        let preserve_source = preserve_source
            || comments.iter().any(|comment| {
                comment.kind != CommentKind::Block
                    || self.line_breaks(comment.span.start, comment.span.end) != 0
            });
        NodeHead {
            comments,
            content_start: start,
            // Inline block comments use the branch operator's emitted gap.
            layout: if preserve_source {
                CommentRunLayout::Source
            } else {
                CommentRunLayout::InlineLeading(start)
            },
            gap_end: preserve_source.then_some(start),
        }
    }

    pub(super) fn released_conditional_branch_head_layout(
        &self,
        context: ExpressionContext<'ast>,
        binding: CommentBinding,
        source: Span,
    ) -> Option<CommentRunLayout> {
        if context.conditional_chain != ConditionalChain::Standard
            || !matches!(
                context.position,
                ExpressionPosition::ConditionalConsequent
                    | ExpressionPosition::ConditionalAlternate
            )
            || !binding.allows_relocation(None)
            || self.has_comment_directive_in(source)
        {
            return None;
        }
        let comments = self.source_comments_in_range(source);
        let first = comments.first()?;
        let following = comments
            .get(1)
            .map_or(source.end, |comment| comment.span.start);
        if !self.layout_position_starts_line(first.span.start)
            || self.line_breaks(first.span.end, following) != 1
        {
            return None;
        }
        // An exterior own-line comment retains the break before the released packet.
        let (before, _) = self.split_source_comments_by_end(source.start);
        if before.last().is_some_and(|comment| {
            self.layout_position_starts_line(comment.span.start)
                && self.line_breaks(comment.span.end, source.start) != 0
                && self
                    .source(Span::new(comment.span.end, source.start))
                    .chars()
                    .all(is_source_whitespace)
        }) {
            return None;
        }
        let head = self.conditional_branch_head(comments, source.end, false);
        (matches!(head.layout, CommentRunLayout::InlineLeading(_))
            && comments.iter().all(|&comment| {
                self.comment_roles(comment).is_empty() && !self.comment_is_jsdoc_binding(comment)
            }))
        .then_some(head.layout)
    }

    fn format_conditional_branch<T>(
        &mut self,
        branch: ConditionalBranch<'ast>,
        chain: ConditionalChain,
        experimental: Option<TernaryBranch>,
        writer: &mut Writer<'ast>,
        finish: impl FnOnce(
            &mut Self,
            ExpressionOutput<'ast>,
            bool,
            &mut Writer<'ast>,
        ) -> Result<T, FormatError>,
    ) -> Result<T, FormatError> {
        let ConditionalBranch {
            operand,
            inline_operator,
            previous_end,
            operand_indent,
            position,
            mut boundary,
            following_mode,
            retain_tail,
        } = branch;
        if let Some(branch) = &experimental {
            if position == ExpressionPosition::ConditionalAlternate
                && let Some(first) = boundary.leading.first()
                && first.span.start >= previous_end
                && self.line_breaks(previous_end, first.span.start) != 0
                && boundary.next_mode == ContentMode::Formatted
                && matches!(boundary.next_binding, CommentBinding::Unbound)
                && boundary.annotation.is_none()
                && boundary.leading.iter().all(|&comment| {
                    self.comment_roles(comment).is_empty()
                        && (comment.kind == CommentKind::Line
                            || self.line_breaks(comment.span.start, comment.span.end) != 0)
                })
            {
                writer.indent(|writer| {
                    writer.hard_line();
                    self.format_comment_run(boundary.leading, CommentRunLayout::Source, writer)
                })?;
                boundary.leading = &[];
                boundary.before_operator = LineConstraint::NewLine(1);
                boundary.after_operator = LineConstraint::Unconstrained;
            }
            branch.operator(boundary.before_operator, writer);
        } else {
            boundary
                .before_operator
                .write_breakable(writer, FlatSeparator::Space);
            writer.text(boundary.operator);
            writer.space();
        }
        let mut content = boundary.content;
        let ConditionalOperand {
            original,
            source_start,
            operand_end,
            source_end,
        } = operand;
        let mode = if following_mode == ContentMode::Verbatim {
            ContentMode::Verbatim
        } else {
            boundary.next_mode
        };
        if retain_tail
            && mode == ContentMode::Formatted
            && content
                .parentheses
                .is_some_and(|removed| removed.tail.is_some())
        {
            // The alternate keeps its source tail before both the conditional
            // closer and the enclosing operator, including on the second pass.
            content = ExpressionContent {
                expression: original,
                data: self.ast.expr_data(original),
                parentheses: None,
            };
        }
        // A directive inside the original pair stays inside its replacement.
        // An exterior head still owns its binding to the opening token.
        let can_use_jsx_pair = chain.is_jsx()
            && mode == ContentMode::Formatted
            && (matches!(boundary.next_binding, CommentBinding::Unbound)
                || boundary.leading.is_empty() && content.has_interior_diagnostic_target());
        let jsx_pair =
            can_use_jsx_pair && self.jsx_conditional_branch_generates_pair(content.data, position);
        let cast_tail_pair = if can_use_jsx_pair
            && !jsx_pair
            && matches!(position, ExpressionPosition::ConditionalConsequent)
            && boundary.annotation.is_none()
            && !boundary
                .leading
                .iter()
                .any(|&comment| self.comment_needs_jsdoc_enclosure(comment))
        {
            self.prepare_jsx_conditional_cast_tail_pair(&content, position)
        } else {
            None
        };
        let pair_lines = jsx_pair.then(|| {
            let first = boundary
                .leading
                .first()
                .map_or(source_start, |comment| comment.span.start);
            let end = content.expression.span(self.ast).end;
            (
                self.line_constraint(first, first),
                self.line_constraint(
                    end,
                    content
                        .parentheses
                        .map_or(end, |pair| pair.source.outer.end - 1),
                ),
            )
        });
        let nested_consequent = experimental.is_none()
            && !chain.is_jsx()
            && matches!(position, ExpressionPosition::ConditionalConsequent)
            && matches!(content.data, ExprData::ConditionalExpression(_))
            && mode == ContentMode::Formatted;
        if nested_consequent {
            writer.if_flat("(");
        }
        let options = self.options;
        let after_operator = boundary.after_operator;
        let legacy = experimental.is_none();
        let write = |writer: &mut Writer<'ast>| {
            if legacy {
                after_operator.write(writer, FlatSeparator::Empty, |_| {});
            }
            let head = self.conditional_branch_head(
                boundary.leading,
                source_start,
                mode == ContentMode::Verbatim
                    || !matches!(boundary.next_binding, CommentBinding::Unbound),
            );
            let mut context = ExpressionContext::at(position)
                .with_operand_indent(operand_indent)
                .with_conditional_chain(chain)
                .with_content_mode(mode)
                .with_tail_owner(TailOwner::ParentOperation);
            if following_mode == ContentMode::Verbatim {
                context.ignored_parentheses_closing = Some(Span::new(operand_end, source_end));
            }
            if let Some(pair) = cast_tail_pair {
                let _outer_scope = content
                    .parentheses
                    .map(|_| self.recursion_scope(original))
                    .transpose()?
                    .flatten();
                self.format_node_head(head, ExpressionStart::None, writer)?;
                self.comments.claim(pair.exterior_head.comments)?;
                self.format_node_head(pair.exterior_head, ExpressionStart::None, writer)?;
                let mut output =
                    self.format_parenthesized_operand(writer, |formatter, writer| {
                        let _scope = formatter.recursion_scope(content.expression)?;
                        formatter.comments.claim(pair.head.head.comments)?;
                        let pending = formatter.format_expression_leading_prepared(
                            pair.value,
                            None,
                            pair.head,
                            context.inside_parentheses(),
                            writer,
                        )?;
                        formatter.capture_expression_tail(pair.tail, pending)
                    })?;
                output.pending =
                    self.capture_expression_tail(pair.exterior_tail, output.pending)?;
                return finish(self, output, false, writer);
            }
            let generated = boundary.annotation.and_then(|annotation| {
                self.emitted_head_enclosure_owner(
                    original,
                    &content,
                    annotation,
                    boundary.next_binding,
                    context,
                )
            });
            let tail = match generated {
                Some(owner) => self
                    .format_prepared_generated_enclosure_with_head(
                        PreparedGeneratedEnclosure { owner, content },
                        head,
                        context,
                        writer,
                    )
                    .map(ExpressionOutput::closed),
                None => self.format_prepared_expression_with_resolved_head_and_raw_end(
                    original,
                    content,
                    ResolvedExpressionHead {
                        head,
                        binding: boundary.next_binding,
                    },
                    context,
                    writer,
                ),
            }?;
            if nested_consequent {
                writer.if_flat(")");
            }
            finish(self, tail, jsx_pair, writer)
        };
        if let Some(branch) = experimental {
            return branch.value(Some(after_operator), options, writer, write);
        }
        if let Some((opening, closing)) = pair_lines {
            writer.if_break("(");
            let result = writer.indent(|writer| {
                opening.write_breakable(writer, FlatSeparator::Empty);
                write(writer)
            })?;
            closing.write_breakable(writer, FlatSeparator::Empty);
            writer.if_break(")");
            return Ok(result);
        }
        if chain.is_jsx() || inline_operator {
            return write(writer);
        }
        writer.indent(write)
    }
}

#[cfg(test)]
mod tests {
    use swc_next_ecma_ast::Lang;

    use super::*;
    use crate::formatter::expressions::assert_statement_head;
    use crate::formatter::test_support::{assert_output_after_claims_in, with_first_expression};

    fn with_conditional(
        source: &str,
        check: impl FnOnce(&mut Formatter<'_, '_>, ConditionalExpression),
    ) {
        with_first_expression(source, |formatter, expression| {
            let ExprData::ConditionalExpression(node) = formatter.ast.expr_data(expression) else {
                panic!("expected a conditional expression");
            };
            check(formatter, node);
        });
    }

    #[test]
    fn conditional_statement_heads() {
        assert_statement_head("(value) /* prettier-ignore */ ? yes : no;", true, "(");

        assert_statement_head("(value) ? /* prettier-ignore */ yes : no;", false, "value");

        assert_statement_head(
            "(value /* @__PURE__ */) /* prettier-ignore */ ? yes : no;",
            false,
            "value",
        );

        assert_statement_head("(value /* prettier-ignore */) ? yes : no;", true, "(");

        assert_statement_head("(ready ? yes : no) ? x : y;", true, "(");
    }

    fn ignored_operands<'ast>(
        formatter: &Formatter<'ast, '_>,
        prepared: &PreparedConditional<'ast>,
    ) -> Vec<(&'static str, &'ast str)> {
        let mut targets = Vec::new();
        for (boundary, previous, next) in [
            (&prepared.question, &prepared.test, &prepared.consequent),
            (&prepared.colon, &prepared.consequent, &prepared.alternate),
        ] {
            if let Some(source) = boundary.source {
                for (mode, operand) in [(source.previous_mode, previous), (source.next_mode, next)]
                {
                    if mode == ContentMode::Verbatim {
                        targets.push((
                            boundary.operator,
                            formatter.source(operand.original.span(formatter.ast)),
                        ));
                    }
                }
            }
        }
        targets
    }

    fn check_boundaries(source: &str, expected: &[(&str, &str)]) {
        with_conditional(source, |formatter, node| {
            let ast = formatter.ast;
            let comments = ast.comments();
            for count in 0..=comments.len() {
                let mut formatter = Formatter::new(ast, formatter.options, formatter.allocator);
                let prepared = formatter.prepare_conditional(node).unwrap();
                formatter.comments.claim(&comments[..count]).unwrap();
                let after = formatter.prepare_conditional(node).unwrap();
                assert_eq!(ignored_operands(&formatter, &after), expected);

                let mut writer = Writer::new(formatter.allocator);
                let context = ExpressionContext::at(ExpressionPosition::Nested);
                let result = formatter
                    .format_prepared_conditional(
                        prepared,
                        context,
                        super::ConditionalLayout::Root,
                        &mut writer,
                    )
                    .unwrap();
                formatter
                    .format_expression_tail(result.pending, &mut writer)
                    .unwrap();
                let output = writer.finish().print(Default::default());
                for comment in comments {
                    let text = formatter.source(comment.span);
                    let remaining = comments[count..]
                        .iter()
                        .filter(|comment| formatter.source(comment.span) == text)
                        .count();
                    assert_eq!(output.matches(text).count(), remaining);
                }
                for (_, target) in expected {
                    assert!(output.contains(target));
                }
                assert!(formatter.comments.first().is_none());
            }
        });
    }

    #[test]
    fn conditional_boundaries() {
        check_boundaries(
            "test(  0 ) /* prettier-ignore */ ? /* branch */ yes : no;",
            &[("?", "test(  0 )")],
        );

        check_boundaries(
            "test /* tail */ ? /* prettier-ignore */ yes(  1 ) : no;",
            &[("?", "yes(  1 )")],
        );

        check_boundaries(
            "test ? yes(  1 ) /* prettier-ignore */ : /* branch */ no;",
            &[(":", "yes(  1 )")],
        );

        check_boundaries(
            "test ? yes /* tail */ : /* prettier-ignore */ no(  2 );",
            &[(":", "no(  2 )")],
        );

        check_boundaries(
            "test ? /* prettier-ignore */ yes(  1 ) : /* prettier-ignore */ no(  2 );",
            &[("?", "yes(  1 )"), (":", "no(  2 )")],
        );

        check_boundaries(
            "test\n// prettier-ignore\n? yes(  1 ) : no;",
            &[("?", "yes(  1 )")],
        );

        check_boundaries(
            "test ? yes(  1 ) : // prettier-ignore\nno;",
            &[(":", "yes(  1 )")],
        );

        check_boundaries(
            "test /* test */ ? /* yes */ yes /* separator */ : /* no */ no;",
            &[],
        );
    }

    #[test]
    fn jsx_conditional_suppression() {
        let target = "<View data = { value } />";
        assert_output_after_claims_in(
            "test ? (\n/* prettier-ignore */\n<View data = { value } />) : fallback;",
            Lang::Tsx,
            target,
        );

        assert_output_after_claims_in(
            "test ? fallback : (\n/* leading */\n/* prettier-ignore */\n<View data = { value } />);",
            Lang::Tsx,
            target,
        );
    }

    #[test]
    fn released_conditional_comments() {
        let source =
            "test ? (value /* first\ncomment */ /* inner */) /* outer */ : /* head */ next;";
        with_conditional(source, |formatter, node| {
            let prepared = formatter.prepare_conditional(node).unwrap();
            let ast = formatter.ast;
            let ExprData::ParenthesizedExpression(pair) =
                ast.expr_data(prepared.consequent.original)
            else {
                panic!("expected a parenthesized branch");
            };
            formatter.comments.claim(&ast.comments()[..1]).unwrap();
            let closing = Span::new(pair.expression(ast).span(ast).end, pair.span(ast).end);
            let tail = formatter.capture_expression_tail(closing, None).unwrap();
            let mut writer = Writer::new(formatter.allocator);
            let (boundary, tail) = formatter
                .resolve_conditional_boundary(
                    prepared.colon,
                    &prepared.alternate,
                    tail,
                    LineConstraint::Unconstrained,
                    false,
                )
                .unwrap();
            formatter
                .format_conditional_tail(&tail, &mut writer)
                .unwrap();
            let output = writer.finish().print(Default::default());
            assert!(!output.contains("first"));
            assert_eq!(output.matches("/* inner */").count(), 1);
            assert_eq!(output.matches("/* outer */").count(), 1);
            assert_eq!(boundary.leading, &ast.comments()[3..]);
        });
    }
}
