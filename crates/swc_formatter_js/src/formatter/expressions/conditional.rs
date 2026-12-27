//! Conditional positions, aligned branches, and prepared operator boundaries.

use swc_next_ecma_ast::{
    Comment, CommentKind, ConditionalExpression, Expr, ExprData, GetSpan, Span,
};

use super::assignment::RhsLayout;
use super::parentheses::{ExpressionContent, ReleasedExpressionHead, ResolvedExpressionHead};
use super::{
    ExpressionContext, ExpressionOutput, ExpressionPosition, ExpressionStart, Formatter,
    MemberReceiverSuffix, OperandIndent, ParenthesesOwner, TailOwner,
};
use crate::formatter::comments::{
    CommentBinding, CommentGap, CommentRunLayout, ExpressionTail, InputPlacement, NodeHead,
    PreparedCommentAdjacency,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::source::is_source_whitespace;
use crate::formatter::suppression::ContentMode;
use crate::formatter::ternary::{TernaryBranch, TernaryLayout};
use crate::{
    FormatError,
    document::{Writer, parentheses_on_break},
};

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
}

struct ConditionalBranch<'ast> {
    operand: ConditionalOperand,
    operand_indent: OperandIndent,
    position: ExpressionPosition,
    boundary: ResolvedConditionalBoundary<'ast>,
    following_mode: ContentMode,
    retain_tail: bool,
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
    next_binding: CommentBinding,
    next_mode: ContentMode,
    before_operator: LineConstraint,
    after_operator: LineConstraint,
    deferred_tail: DeferredConditionalTail<'ast>,
}

/// A comment outside a generated JSX pair or the experimental ternary's
/// head group is printed after the corresponding scope closes.
enum DeferredConditionalTail<'ast> {
    Empty,
    BeforeColon(ConditionalOperatorHead<'ast>),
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
                FlatSeparator::Empty.write_breakable(writer);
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
        };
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
                    None,
                    writer,
                )?;
            }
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
            && !self.has_suppression_in(comment.span)
            && self.line_breaks(comment.span.start, comment.span.end) == 0
            && self.line_breaks(comment.span.end, head.content_start) == 1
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
        let alternate = self.expression_data(prepared.alternate.original);
        let nested_alternate = matches!(alternate, ExprData::ConditionalExpression(_));
        let nested = matches!(
            layout,
            ConditionalLayout::Consequent | ConditionalLayout::Alternate | ConditionalLayout::Test
        );
        let chain = nested_alternate || matches!(layout, ConditionalLayout::Alternate);
        let jsx = container == ConditionalChain::JsxContainer;
        let test = prepared.test.original;
        let parenthesize_alternate = !nested
            && !nested_alternate
            && !matches!(alternate, ExprData::ParenthesizedExpression(_))
            && prepared.colon.source.is_none()
            && if jsx {
                matches!(consequent, ExprData::NullLiteral(_))
            } else {
                self.simple_ternary_branch(consequent)
                    && !self.simple_ternary_branch(alternate)
                    && !self
                        .source_has_comment_in_range(prepared.consequent.original.span(self.ast))
                    && self.simple_ternary_test(test, 3)
                    && prepared.question.source.is_none_or(|source| {
                        source.comments.iter().all(|comment| {
                            comment.span.end <= source.operator_start
                                && self.line_breaks(prepared.test.source_end, comment.span.start)
                                    == 0
                        })
                    })
            };
        TernaryLayout {
            chain,
            nested_alternate,
            parenthesize_alternate,
            jsx,
            // Comments on either side of the colon can break the alternate
            // independently of the test and consequent.
            group_head: chain
                || parenthesize_alternate
                || prepared.colon.source.is_some()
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

    /// Wrap only an asymmetric pair of branches. The printer decides whether
    /// the test and simple consequent fit together.
    fn simple_ternary_branch(&self, mut data: ExprData) -> bool {
        let ast = self.ast;
        loop {
            match data {
                ExprData::UnaryExpression(node) => data = self.expression_data(node.argument(ast)),
                ExprData::TemplateLiteral(node) => {
                    return node.expressions(ast).is_empty();
                }
                ExprData::CallExpression(node) => {
                    return node.arguments(ast).is_empty()
                        && matches!(
                            self.expression_data(node.callee(ast)),
                            ExprData::IdentifierReference(_)
                        );
                }
                ExprData::IdentifierReference(_)
                | ExprData::StringLiteral(_)
                | ExprData::RegExpLiteral(_)
                | ExprData::ThisExpression(_)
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
            && !matches!(prepared_test.content.data, ExprData::ParenthesizedExpression(_))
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
            let (question, mut tail) = formatter.resolve_conditional_boundary(
                question,
                &consequent,
                tail,
                default_before_operator,
                false,
            )?;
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
                    && comments
                        .iter()
                        .all(|&comment| !self.has_suppression_in(comment.span))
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
        let indent = !chain.is_jsx() && !self.options.experimental_ternaries;
        let write_branches = |writer: &mut Writer<'ast>| {
            let (question_layout, colon_layout) = groups.unzip();
            if let Some(head) = question_head {
                self.format_conditional_operator_head(&head, writer)?;
            }
            let colon = self.format_conditional_branch(
                ConditionalBranch {
                    operand: consequent,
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
            write_alternate(writer)
        };
        if indent {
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
        if comments.is_empty() {
            return Ok(boundary);
        }
        self.prepare_conditional_source_boundary(boundary, previous, next, comments)
    }

    #[cold]
    fn prepare_conditional_source_boundary(
        &self,
        boundary: ConditionalBoundary<'ast>,
        previous: &ConditionalOperand,
        next: &ConditionalOperand,
        comments: &'ast [Comment],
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
        let after = &comments[before_count..];
        // A directive for the previous operand must remain on its side of the
        // line break. A following directive already travels with its operand.
        let binding = if suppression.is_some() && previous_mode == ContentMode::Formatted {
            CommentBinding::combine_all(after.iter().copied().map(|comment| {
                if self.has_suppression_in(comment.span) {
                    CommentBinding::Unbound
                } else {
                    self.expression_head_binding(std::slice::from_ref(&comment), next.original)
                }
            }))
        } else {
            self.expression_head_binding(after, next.original)
        };
        let trailing = suppression.as_ref().map_or(&[][..], |run| run.previous);
        let mut before_operator = LineConstraint::Unconstrained;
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
        let after_operator = if previous_mode == ContentMode::Verbatim
            && !binding.allows_relocation(None)
            && self.line_breaks(previous.source_end, operator_start) == 0
            && trailing.iter().any(|&comment| {
                comment.span.start > operator_start && self.has_suppression_in(comment.span)
            }) {
            // The operator and the whole trailing run must stay on the
            // preceding operand's line, even when the run starts with a block.
            before_operator = LineConstraint::SameLine;
            LineConstraint::SameLine
        } else {
            self.opening_comment_constraint(Span::new(operator_start + 1, span.end))
        };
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
                after_operator,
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
        before_operator: usize,
    ) -> usize {
        let inner_count =
            comments.partition_point(|comment| comment.span.end <= source_range.start);
        let inner = &comments[..inner_count];
        if suppression
            .previous
            .iter()
            .any(|&comment| self.has_suppression_in(comment.span))
            || inner
                .iter()
                .any(|&comment| self.has_suppression_in(comment.span))
        {
            return suppression.previous.last().map_or(inner_count, |last| {
                comments.partition_point(|comment| comment.span.end <= last.span.end)
            });
        }
        // Keep ordinary comments on their side of the operator. A directive
        // for the next operand travels with it even when it precedes the token.
        comments[inner_count..before_operator]
            .iter()
            .position(|&comment| self.has_suppression_in(comment.span))
            .map_or(before_operator, |offset| inner_count + offset)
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
            let trailing = self.conditional_trailing_comment_count(&boundary, comments);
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
        let (next_mode, before_operator) = source.map_or(
            (ContentMode::Formatted, LineConstraint::Unconstrained),
            |source| (source.next_mode, source.before_operator),
        );
        let content = self.expression_content(next.original);
        let next_binding = self.expression_head_binding(leading, next.original);
        let next_binding = content.parentheses.map_or(next_binding, |removed| {
            next_binding.combine(removed.head.binding)
        });
        // Only a suffix outside the closing pair can force the operator to the next line.
        let defer_exterior = |outer: &[Comment]| {
            enclosed
                && outer.first().is_some_and(|first| {
                    boundary
                        .previous
                        .as_parenthesized_expression(self.ast)
                        .is_some()
                        && first.kind == CommentKind::Line
                        || self.line_breaks(boundary.source_range.start, first.span.start) != 0
                })
        };
        let outer =
            trailing.partition_point(|comment| comment.span.end <= boundary.source_range.start);
        let before_operator = if (!enclosed || defer_exterior(&trailing[outer..]))
            && before_operator == LineConstraint::Unconstrained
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
        let after_operator = self.conditional_branch_opening(&boundary, before_operator, leading);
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
            let mut tail = ConditionalTail::Whole {
                comments: trailing,
                source_end,
            };
            let deferred = if self.options.experimental_ternaries && boundary.operator == ":" {
                self.split_conditional_operator_head(&mut tail).map_or(
                    DeferredConditionalTail::Empty,
                    DeferredConditionalTail::BeforeColon,
                )
            } else {
                DeferredConditionalTail::Empty
            };
            (tail, deferred)
        };
        self.comments.claim(pending)?;
        Ok((
            ResolvedConditionalBoundary {
                operator: boundary.operator,
                leading,
                content,
                next_binding,
                next_mode,
                before_operator,
                after_operator,
                deferred_tail,
            },
            tail,
        ))
    }

    /// Place the resolved branch head, including comments that originally
    /// preceded the operator. The source boundary still owns the raw target.
    fn conditional_branch_opening(
        &self,
        boundary: &ConditionalBoundary<'ast>,
        before_operator: LineConstraint,
        leading: &[Comment],
    ) -> LineConstraint {
        let (Some(source), Some(first)) = (boundary.source, leading.first()) else {
            return LineConstraint::Unconstrained;
        };
        // A prefix operator can share the comment line. A postfix question
        // mark ends the test, so the branch starts on the following line.
        let comment_line = if self.options.experimental_ternaries && boundary.operator == "?" {
            LineConstraint::NewLine(1)
        } else {
            LineConstraint::SameLine
        };
        let movable = source.binding.allows_relocation(None);
        if movable && source.suppression.is_none() && first.kind == CommentKind::Line {
            return match self.line_breaks(source.operator_start + 1, first.span.start) {
                2 => LineConstraint::NewLine(2),
                _ => comment_line,
            };
        }

        let gap = source.after_operator;
        let end = boundary.source_range.end;
        if !movable || before_operator == LineConstraint::SameLine {
            // A fixed operator cannot supply the opening break for a directive.
            if gap == LineConstraint::Unconstrained
                && let Some((run, InputPlacement::Leading)) =
                    self.suppressed_comment_runs(leading, end).next()
                && run[0].span.start == first.span.start
            {
                return LineConstraint::NewLine(1);
            }
            return gap;
        }

        // A comment run ending before the value has the same layout on
        // either side of the operator. Keep explicit breaks after the operator.
        if matches!(gap, LineConstraint::NewLine(_)) || self.line_breaks(first.span.end, end) == 0 {
            gap
        } else {
            comment_line
        }
    }

    fn conditional_trailing_comment_count(
        &self,
        boundary: &ConditionalBoundary<'ast>,
        comments: &'ast [Comment],
    ) -> usize {
        if let Some(source) = boundary.source {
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
                    count,
                );
            }
            count
        } else {
            // An empty source gap can only acquire comments from its left operand.
            comments.len()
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
        // An own-line comment must not force the preceding group to break.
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

    fn format_conditional_operator_head(
        &self,
        head: &ConditionalOperatorHead<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_comment_run_after(
            head.comments,
            CommentRunLayout::SourceAfter(head.source_end),
            head.adjacency,
            writer,
        )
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
            DeferredConditionalTail::BeforeColon(head) => {
                writer.indent(|writer| self.format_conditional_operator_head(head, writer))?;
            }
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
            && comments
                .iter()
                .all(|&comment| !self.has_suppression_in(comment.span)))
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
            operand_indent,
            position,
            boundary,
            following_mode,
            retain_tail,
        } = branch;
        if let Some(branch) = &experimental {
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
        if chain.is_jsx()
            && mode == ContentMode::Formatted
            && matches!(content.data, ExprData::ParenthesizedExpression(_))
        {
            content = self.expression_content_for_position(original, position);
        }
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
        let can_use_jsx_pair = chain.is_jsx()
            && mode == ContentMode::Formatted
            && matches!(boundary.next_binding, CommentBinding::Unbound);
        let jsx_pair =
            can_use_jsx_pair && self.jsx_conditional_branch_generates_pair(content.data, position);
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
        // A generated pair already supplies the branch's opening break.
        let write_gap = experimental.is_none() && !jsx_pair;
        let write = |writer: &mut Writer<'ast>| {
            if write_gap {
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
            let tail = self.format_prepared_expression_with_resolved_head_and_raw_end(
                original,
                content,
                ResolvedExpressionHead {
                    head,
                    binding: boundary.next_binding,
                },
                context,
                writer,
            )?;
            if nested_consequent {
                writer.if_flat(")");
            }
            finish(self, tail, jsx_pair, writer)
        };
        if let Some(branch) = experimental {
            return branch.value(Some(after_operator), options, writer, write);
        }
        if jsx_pair {
            return parentheses_on_break(writer, write);
        }
        if chain.is_jsx() {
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
            true,
            "(",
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
