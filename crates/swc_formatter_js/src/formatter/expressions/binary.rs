//! Typed operator chains with one continuation indent per precedence group.

use swc_next_ecma_ast::{
    ArrowFunctionBodyData, Ast, BinaryOperator, Comment, Expr, ExprData, GetSpan, LogicalOperator,
    Precedence, Span,
};

use super::parentheses::{ExpressionContent, Grouping, SourceParentheses};
use super::{
    ExpressionContext, ExpressionHead, ExpressionOutput, ExpressionPosition, ExpressionStart,
    Formatter, HeadComments, HeadPlacement, TailOwner,
};
use crate::formatter::comments::{
    CommentBinding, CommentRunLayout, ExpressionTail, InputPlacement,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::suppression::ContentMode;
use crate::{
    FormatError,
    document::{Fragment, Writer, parentheses_on_break},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::formatter) enum BinaryOperatorKind {
    Binary(BinaryOperator),
    Logical(LogicalOperator),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::formatter) enum OperandSide {
    Left,
    Right,
}

#[derive(Clone, Copy)]
pub(super) struct BinaryLike {
    pub(super) left: Expr,
    pub(super) right: Expr,
    pub(super) operator: BinaryOperatorKind,
}

impl BinaryLike {
    pub(super) fn from_data(data: ExprData, ast: &Ast<'_>) -> Option<Self> {
        match data {
            ExprData::BinaryExpression(node) => Some(Self {
                left: node.left(ast),
                right: node.right(ast),
                operator: BinaryOperatorKind::Binary(node.operator(ast)),
            }),
            ExprData::LogicalExpression(node) => Some(Self {
                left: node.left(ast),
                right: node.right(ast),
                operator: BinaryOperatorKind::Logical(node.operator(ast)),
            }),
            _ => None,
        }
    }
}

impl BinaryOperatorKind {
    pub(super) fn from_data(data: ExprData, ast: &Ast<'_>) -> Option<Self> {
        match data {
            ExprData::BinaryExpression(node) => Some(Self::Binary(node.operator(ast))),
            ExprData::LogicalExpression(node) => Some(Self::Logical(node.operator(ast))),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Binary(operator) => operator.as_str(),
            Self::Logical(operator) => operator.as_str(),
        }
    }

    fn precedence(self) -> Precedence {
        match self {
            Self::Binary(operator) => operator.precedence(),
            Self::Logical(operator) => operator.precedence(),
        }
    }

    fn same_kind(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::Binary(_), Self::Binary(_)) | (Self::Logical(_), Self::Logical(_))
        )
    }

    /// Whether the two operators can share a chain's layout.
    pub(super) fn flattens(self, child: Self) -> bool {
        if self.precedence() != child.precedence() {
            return false;
        }
        match self.precedence() {
            Precedence::Exponent | Precedence::Equality | Precedence::Shift => false,
            Precedence::Multiply => self == child && self != Self::Binary(BinaryOperator::Modulo),
            _ => true,
        }
    }

    pub(super) fn operand_grouping(
        self,
        data: ExprData,
        side: OperandSide,
        ast: &Ast<'_>,
    ) -> Grouping {
        let Some(child) = Self::from_data(data, ast) else {
            return match (side, self, data) {
                (
                    OperandSide::Left,
                    Self::Binary(BinaryOperator::Exponent),
                    ExprData::UnaryExpression(_),
                ) => Grouping::Required,
                (
                    OperandSide::Left,
                    Self::Binary(BinaryOperator::Exponent),
                    ExprData::UpdateExpression(node),
                ) => Grouping::Preferred(node.span(ast).start),
                (
                    OperandSide::Left,
                    Self::Binary(BinaryOperator::In | BinaryOperator::Instanceof),
                    ExprData::UnaryExpression(node),
                ) => Grouping::Preferred(node.span(ast).start),
                _ => Grouping::Bare,
            };
        };
        let parent_precedence = self.precedence();
        let child_precedence = child.precedence();
        let associativity_requires_pair = match parent_precedence {
            Precedence::Exponent => side == OperandSide::Left,
            _ => side == OperandSide::Right,
        };
        // A weaker operand, a change of associativity, or mixing ?? with
        // && or || needs a grammar boundary regardless of annotations.
        if parent_precedence > child_precedence
            || parent_precedence == child_precedence && associativity_requires_pair
            || matches!(
                (self, child),
                (
                    Self::Logical(LogicalOperator::NullishCoalescing),
                    Self::Logical(LogicalOperator::Or | LogicalOperator::And)
                )
            )
        {
            return Grouping::Required;
        }
        if parent_precedence == child_precedence && !self.flattens(child)
            || matches!((self, child), (Self::Logical(_), Self::Logical(_))) && self != child
            || matches!(
                parent_precedence,
                Precedence::Shift
                    | Precedence::BitwiseOr
                    | Precedence::BitwiseXor
                    | Precedence::BitwiseAnd
            )
            || parent_precedence == Precedence::Add && child == Self::Binary(BinaryOperator::Modulo)
        {
            let start = match data {
                ExprData::BinaryExpression(node) => node.span(ast).start,
                ExprData::LogicalExpression(node) => node.span(ast).start,
                _ => unreachable!(),
            };
            return Grouping::Preferred(start);
        }
        Grouping::Bare
    }
}

/// Reuse the resolved source parentheses when printing the operand.
struct OperandOwner {
    expression: Expr,
    prepared: Option<ExpressionContent>,
}

impl OperandOwner {
    fn new(expression: Expr) -> Self {
        Self {
            expression,
            prepared: None,
        }
    }

    fn data(&mut self, formatter: &Formatter<'_, '_>) -> ExprData {
        if let Some(content) = &self.prepared {
            return content.data;
        }
        match formatter.ast.expr_data(self.expression) {
            ExprData::ParenthesizedExpression(_) => self.prepare(formatter).data,
            data => data,
        }
    }

    fn prepare(&mut self, formatter: &Formatter<'_, '_>) -> &ExpressionContent {
        self.prepared
            .get_or_insert_with(|| formatter.expression_content(self.expression))
    }
}

/// A caller that supplies the group can place a breakable continuation
/// separately. Inline operands always stay with the head.
pub(super) enum BinaryLayout<'slot, 'ast> {
    Grouped,
    Split(&'slot mut Option<Fragment<'ast>>),
}

struct BinaryChain {
    head: Expr,
    first: ChainParent,
    ancestors: Vec<ChainParent>,
}

/// Only the lexical head state passes from comment preparation to its operand.
#[derive(Clone, Copy)]
struct BinaryHead {
    expression_start: ExpressionStart,
    expression_head: ExpressionHead,
    protected_head_start: Option<u32>,
    head_scope: Option<super::parentheses::HeadScopeOwner>,
}

impl BinaryHead {
    fn from_context(context: &ExpressionContext<'_>) -> Self {
        Self {
            expression_start: context.expression_start,
            expression_head: context.expression_head,
            protected_head_start: context.protected_head_start,
            head_scope: context.head_placement.scope,
        }
    }

    fn operand_context<'ast>(self, entry: ChainParent) -> ExpressionContext<'ast> {
        let mut context = ExpressionContext::at(ExpressionPosition::BinaryOperand {
            operator: entry.binary.operator,
            side: OperandSide::Left,
        })
        .with_expression_start(self.expression_start)
        .with_content_mode(entry.left_mode());
        context.expression_head = self.expression_head;
        context.head_comments = HeadComments::Claimed;
        context.protected_head_start = self.protected_head_start;
        context.head_placement = HeadPlacement::in_scope(self.head_scope);
        context
    }
}

struct PreparedRightStep {
    parentheses: Option<SourceParentheses>,
    next: ChainParent,
}

enum BinaryRightSteps {
    Source,
    Prepared(std::vec::IntoIter<PreparedRightStep>),
}

struct PreparedLogicalTail {
    steps: Vec<PreparedRightStep>,
    operand: PreparedLogicalOperand,
}

struct PreparedLogicalOperand {
    owner: OperandOwner,
    layout: LogicalOperandLayout,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LogicalOperandLayout {
    Break,
    Inline,
    Jsx,
}

impl LogicalOperandLayout {
    fn inline(self) -> bool {
        self != Self::Break
    }
}

struct BinaryRightOperand<'ast> {
    entry: ChainParent,
    parent: Option<BinaryOperatorKind>,
    tail: Option<ExpressionTail<'ast>>,
    closing_end: Option<u32>,
}

#[derive(Clone, Copy)]
struct ChainParent {
    binary: BinaryLike,
    left_content_end: u32,
    suppression: Option<BinarySuppression>,
}

#[derive(Clone, Copy)]
struct BinarySuppression {
    operator: Span,
    left_mode: ContentMode,
    right_mode: ContentMode,
}

impl ChainParent {
    fn left_mode(self) -> ContentMode {
        self.suppression
            .map_or(ContentMode::Formatted, |source| source.left_mode)
    }

    fn right_mode(self) -> ContentMode {
        self.suppression
            .map_or(ContentMode::Formatted, |source| source.right_mode)
    }
}

#[derive(Clone, Copy)]
enum BinaryContinuationLayout {
    Expression,
    ControlCondition,
}

struct BinaryRightContext {
    parent: Option<BinaryOperatorKind>,
    layout: BinaryContinuationLayout,
    tail_owner: TailOwner,
}

/// Flattening a logical chain exposes left operands after an operator.
/// Their source position still determines suppression and tail ownership.
enum ContinuationOperand {
    LeftOfNext(ContentMode),
    Right(TailOwner),
}

enum OperandBoundary<'ast> {
    Layout(LogicalOperandLayout),
    JsxLeading(&'ast [Comment]),
    Source {
        comments_start: u32,
        comments: &'ast [Comment],
        separator: LineConstraint,
        mode: ContentMode,
        indent: bool,
    },
}

fn has_bound_source_head(content: &ExpressionContent) -> bool {
    content
        .parentheses
        .is_some_and(|removed| !matches!(removed.head.binding, CommentBinding::Unbound))
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    fn same_operator_operand(
        &self,
        operator: BinaryOperatorKind,
        content: &ExpressionContent,
    ) -> Option<(BinaryLike, Option<SourceParentheses>)> {
        if has_bound_source_head(content) {
            return None;
        }
        let binary = BinaryLike::from_data(content.data, self.ast)?;
        (binary.operator == operator)
            .then(|| (binary, content.parentheses.map(|removed| removed.source)))
    }

    /// An unclosed `<< name` can start a TypeScript type parameter list at a statement boundary.
    pub(in crate::formatter) fn ends_in_shift_parameter(
        &self,
        expression: Expr,
        mut mode: ContentMode,
    ) -> bool {
        let data_for = |expr, mode| match mode {
            ContentMode::Formatted => self.expression_data(expr),
            ContentMode::Verbatim => self.ast.expr_data(expr),
        };
        let mut data = data_for(expression, mode);
        loop {
            if let Some(binary) = BinaryLike::from_data(data, self.ast) {
                let is_shift =
                    binary.operator == BinaryOperatorKind::Binary(BinaryOperator::LeftShift);
                if !is_shift
                    && !matches!(
                        self.ast.expr_data(binary.right),
                        ExprData::BinaryExpression(_)
                            | ExprData::LogicalExpression(_)
                            | ExprData::ParenthesizedExpression(_)
                    )
                {
                    return false;
                }
                let operand_mode = if mode == ContentMode::Formatted && self.has_suppression {
                    let Ok(right_mode) = self.binary_right_mode(binary) else {
                        return true;
                    };
                    right_mode
                } else {
                    mode
                };
                let position = ExpressionPosition::BinaryOperand {
                    operator: binary.operator,
                    side: OperandSide::Right,
                };
                let Some(edge) =
                    self.exposed_right_operand(binary.right, position, mode, operand_mode)
                else {
                    return false;
                };
                (data, mode) = edge;
                if is_shift {
                    return matches!(data, ExprData::IdentifierReference(_));
                }
                continue;
            }
            let child = match data {
                ExprData::AssignmentExpression(node) => node.right(self.ast),
                ExprData::ConditionalExpression(node) => node.alternate(self.ast),
                ExprData::YieldExpression(node) => {
                    let Some(operand) = node.argument(self.ast) else {
                        return false;
                    };
                    let operand_mode = if mode == ContentMode::Formatted && self.has_suppression {
                        self.source_content_mode(Span::new(
                            node.span(self.ast).start + 5,
                            operand.span(self.ast).start,
                        ))
                    } else {
                        mode
                    };
                    let Some(edge) = self.exposed_right_operand(
                        operand,
                        ExpressionPosition::YieldArgument,
                        mode,
                        operand_mode,
                    ) else {
                        return false;
                    };
                    (data, mode) = edge;
                    continue;
                }
                ExprData::ArrowFunctionExpression(node) => {
                    match self.ast.arrow_function_body_data(node.body(self.ast)) {
                        ArrowFunctionBodyData::Expr(body) => body,
                        ArrowFunctionBodyData::FunctionBody(_) => return false,
                    }
                }
                _ => return false,
            };
            data = data_for(child, mode);
        }
    }

    pub(super) fn binary_has_ignored_left(&self, mut expression: Expr) -> bool {
        while let ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(expression) {
            expression = pair.expression(self.ast);
        }
        let Some(binary) = BinaryLike::from_data(self.ast.expr_data(expression), self.ast) else {
            return false;
        };
        self.prepare_binary_entry(binary, binary.left.span(self.ast).end)
            .is_ok_and(|entry| entry.left_mode() == ContentMode::Verbatim)
    }

    pub(super) fn binary_right_mode(&self, binary: BinaryLike) -> Result<ContentMode, FormatError> {
        self.prepare_binary_entry(binary, binary.left.span(self.ast).end)
            .map(ChainParent::right_mode)
    }

    pub(super) fn binary_operand_modes(
        &self,
        binary: BinaryLike,
    ) -> Result<(ContentMode, ContentMode), FormatError> {
        let entry = self.prepare_binary_entry(binary, binary.left.span(self.ast).end)?;
        Ok((entry.left_mode(), entry.right_mode()))
    }

    fn prepare_binary_entry(
        &self,
        binary: BinaryLike,
        left_content_end: u32,
    ) -> Result<ChainParent, FormatError> {
        let mut entry = ChainParent {
            binary,
            left_content_end,
            suppression: None,
        };
        if !self.has_suppression {
            return Ok(entry);
        }
        let right_start = binary.right.span(self.ast).start;
        let span = Span::new(binary.left.span(self.ast).end, right_start);
        let comments = self.source_comments_in_range(span);
        if self.content_mode(comments) != ContentMode::Verbatim {
            return Ok(entry);
        }
        let operator = binary.operator.as_str();
        let Some(start) = self.find_token(span, comments, operator) else {
            return Err(FormatError::unsupported(
                "binary operator boundary",
                None,
                span,
            ));
        };
        let split = comments.partition_point(|comment| comment.span.end <= start);
        let (before, after) = comments.split_at(split);
        let mut left_mode = ContentMode::Formatted;
        let mut right_mode = ContentMode::Formatted;
        for position in self.suppression_positions(before, start) {
            match position {
                InputPlacement::Leading => right_mode = ContentMode::Verbatim,
                InputPlacement::Inline | InputPlacement::Trailing => {
                    left_mode = ContentMode::Verbatim;
                }
            }
        }
        for position in self.suppression_positions(after, right_start) {
            match position {
                InputPlacement::Trailing => left_mode = ContentMode::Verbatim,
                InputPlacement::Leading | InputPlacement::Inline => {
                    right_mode = ContentMode::Verbatim;
                }
            }
        }
        entry.suppression = Some(BinarySuppression {
            operator: Span::new(start, start + operator.len() as u32),
            left_mode,
            right_mode,
        });
        Ok(entry)
    }

    /// The emitted chain and its projected head must stop at the same operator boundary.
    #[inline]
    pub(super) fn flattenable_binary_left(
        &self,
        parent: BinaryOperatorKind,
        left: Expr,
        data: ExprData,
    ) -> Option<BinaryLike> {
        let child = BinaryLike::from_data(data, self.ast)?;
        (parent.flattens(child.operator)
            && !self.ts_binary_operand_needs_parentheses(
                data,
                parent,
                OperandSide::Left,
                ContentMode::Formatted,
            )
            && !self.for_initializer_in_needs_parentheses(child.operator, left))
        .then_some(child)
    }

    /// Both statement lookahead and printing stop at the same emitted left operand.
    fn binary_chain_head(
        &self,
        first: BinaryLike,
        mut visit_parent: impl FnMut(ChainParent, ChainParent),
    ) -> Result<ChainParent, FormatError> {
        let mut first = self.prepare_binary_entry(first, first.left.span(self.ast).end)?;
        while first.left_mode() != ContentMode::Verbatim {
            let operand = first.binary.left;
            let (data, inner_end) = match self.ast.expr_data(operand) {
                ExprData::ParenthesizedExpression(pair) => {
                    let content =
                        self.parenthesized_content_for_position(pair, ExpressionPosition::Nested);
                    if has_bound_source_head(&content) {
                        break;
                    }
                    (
                        content.data,
                        content.parentheses.map(|pair| pair.source.inner.end),
                    )
                }
                data => (data, None),
            };
            let Some(left) = self.flattenable_binary_left(first.binary.operator, operand, data)
            else {
                break;
            };
            if let Some(end) = inner_end {
                first.left_content_end = end;
            }
            let child = self.prepare_binary_entry(left, left.left.span(self.ast).end)?;
            visit_parent(first, child);
            first = child;
        }
        Ok(first)
    }

    fn binary_chain(
        &self,
        binary: BinaryLike,
        mut visit_operand: impl FnMut(Expr, ContentMode),
    ) -> Result<BinaryChain, FormatError> {
        let mut ancestors = Vec::new();
        let first = self.binary_chain_head(binary, |entry, child| {
            ancestors.push(entry);
            visit_operand(child.binary.right, child.right_mode());
        })?;
        Ok(BinaryChain {
            head: binary.left,
            first,
            ancestors,
        })
    }

    pub(super) fn binary_statement_head_operand(
        &self,
        binary: BinaryLike,
        context: ExpressionContext<'ast>,
    ) -> Result<(Expr, ExpressionContext<'ast>), FormatError> {
        let first = self.binary_chain_head(binary, |_, _| {})?;
        Ok(self.binary_head_operand(first, &context))
    }

    fn binary_head_operand(
        &self,
        first: ChainParent,
        context: &ExpressionContext<'ast>,
    ) -> (Expr, ExpressionContext<'ast>) {
        let context = BinaryHead::from_context(context).operand_context(first);
        let left = first.binary.left;
        // A copied operand can release a source pair before emitting its raw child.
        let expression = if context.is_verbatim() {
            self.source_parentheses_head_content(self.ast.expr_data(left), context)
                .ignored
                .map_or(left, |owner| owner.expression)
        } else {
            left
        };
        (expression, context)
    }

    fn prepare_binary_right_step(
        &self,
        entry: ChainParent,
    ) -> Result<Option<PreparedRightStep>, FormatError> {
        if !matches!(entry.binary.operator, BinaryOperatorKind::Logical(_))
            || entry.right_mode() == ContentMode::Verbatim
        {
            return Ok(None);
        }
        self.prepare_logical_right_step(entry, &self.expression_content(entry.binary.right))
    }

    fn prepare_logical_right_step(
        &self,
        entry: ChainParent,
        content: &ExpressionContent,
    ) -> Result<Option<PreparedRightStep>, FormatError> {
        let Some((right, parentheses)) = self.same_operator_operand(entry.binary.operator, content)
        else {
            return Ok(None);
        };
        let next = self.prepare_binary_entry(right, right.left.span(self.ast).end)?;
        Ok(Some(PreparedRightStep { parentheses, next }))
    }

    fn prepare_binary_logical_tail(
        &self,
        entry: ChainParent,
        mut visit_operand: impl FnMut(Expr, ContentMode),
    ) -> Result<Option<PreparedLogicalTail>, FormatError> {
        if !matches!(entry.binary.operator, BinaryOperatorKind::Logical(_)) {
            return Ok(None);
        }
        let mut steps = Vec::new();
        let operand = self.logical_tail_operand(entry, |step| {
            visit_operand(step.next.binary.left, step.next.left_mode());
            steps.push(step);
        })?;
        Ok(Some(PreparedLogicalTail { steps, operand }))
    }

    /// Assignment layout and printing must stop at the same operand, including
    /// when a suppression keeps the entire right side verbatim.
    fn logical_tail_operand(
        &self,
        mut entry: ChainParent,
        mut visit_step: impl FnMut(PreparedRightStep),
    ) -> Result<PreparedLogicalOperand, FormatError> {
        loop {
            let mut owner = OperandOwner::new(entry.binary.right);
            let layout = if entry.right_mode() == ContentMode::Verbatim {
                LogicalOperandLayout::Break
            } else {
                let content = owner.prepare(self);
                if let Some(step) = self.prepare_logical_right_step(entry, content)? {
                    entry = step.next;
                    visit_step(step);
                    continue;
                }
                self.logical_operand_layout(content.data)
            };
            return Ok(PreparedLogicalOperand { owner, layout });
        }
    }

    pub(super) fn logical_tail_is_inline(&self, binary: BinaryLike) -> bool {
        matches!(binary.operator, BinaryOperatorKind::Logical(_))
            && self
                .prepare_binary_entry(binary, binary.left.span(self.ast).end)
                .and_then(|entry| self.logical_tail_operand(entry, |_| {}))
                .is_ok_and(|operand| operand.layout.inline())
    }

    fn binary_head_start(
        &self,
        mut expression: Expr,
        mut operator: BinaryOperatorKind,
        content: &ExpressionContent,
    ) -> Result<u32, FormatError> {
        let mut content = content;
        let mut next_content;
        loop {
            let position = ExpressionPosition::BinaryOperand {
                operator,
                side: OperandSide::Left,
            };
            if matches!(content.data, ExprData::ParenthesizedExpression(_))
                || self.operand_keeps_opening(content, position)
            {
                return Ok(expression.span(self.ast).start);
            }
            let Some(binary) = BinaryLike::from_data(content.data, self.ast) else {
                return Ok(content.expression.span(self.ast).start);
            };
            expression = binary.left;
            operator = binary.operator;
            if self.has_suppression {
                let left = expression.span(self.ast);
                if self.prepare_binary_entry(binary, left.end)?.left_mode() == ContentMode::Verbatim
                {
                    // The raw left operand's head still belongs to that operand.
                    return Ok(left.start);
                }
            }
            next_content = self.expression_content(expression);
            content = &next_content;
        }
    }

    fn format_binary_head_comments(
        &mut self,
        source_head: Expr,
        entry: ChainParent,
        owner: &mut OperandOwner,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if self.ast.comments().is_empty() {
            return Ok(());
        }
        let start = source_head.span(self.ast).start;
        let operand = owner.expression;
        // Only an operation or source pair can expose a different lexical head.
        let end = if entry.left_mode() == ContentMode::Formatted
            && matches!(
                self.ast.expr_data(operand),
                ExprData::BinaryExpression(_)
                    | ExprData::LogicalExpression(_)
                    | ExprData::ParenthesizedExpression(_)
            ) {
            self.binary_head_start(operand, entry.binary.operator, owner.prepare(self))?
        } else {
            operand.span(self.ast).start
        };
        let gap = Span::new(start, end);
        let comments = self.comments.claim_between(gap)?;
        self.format_comment_run(comments, CommentRunLayout::Leading(end), writer)
    }

    pub(super) fn format_binary_output(
        &mut self,
        binary: BinaryLike,
        context: ExpressionContext<'ast>,
        layout: BinaryLayout<'_, 'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        if matches!(context.position, ExpressionPosition::ControlCondition(_)) {
            return self.format_binary_enclosed_with_context(binary, context, writer);
        }
        if context.operand_indent == super::OperandIndent::Parent
            || matches!(
                context.position,
                ExpressionPosition::ParenthesizedUnaryArgument
            )
        {
            return writer.group(false, |writer| {
                self.format_binary_enclosed_with_context(binary, context, writer)
            });
        }
        let auto_indent = context.operand_indent == super::OperandIndent::Auto;
        let assignment = auto_indent
            && matches!(
                context.position,
                ExpressionPosition::AssignmentRight(_)
                    | ExpressionPosition::Initializer(
                        super::assignment::AssignmentParent::Statement
                    )
                    | ExpressionPosition::PropertyValue
            );

        // Both spines expose operands between the head and the final RHS.
        // Inline operands already indent their own contents.
        let mut inline_prefix =
            assignment && matches!(binary.operator, BinaryOperatorKind::Logical(_));
        let mut visit_operand = |operand, mode| {
            inline_prefix =
                inline_prefix && self.inline_chain_operand(binary.operator, operand, mode);
        };
        let chain = self.binary_chain(binary, &mut visit_operand)?;
        let arrow_body = matches!(context.position, ExpressionPosition::ArrowBody);
        let logical_tail = if arrow_body {
            None
        } else {
            let root = chain.ancestors.first().copied().unwrap_or(chain.first);
            self.prepare_binary_logical_tail(root, visit_operand)?
        };
        let inline_right = logical_tail
            .as_ref()
            .is_some_and(|tail| tail.operand.layout.inline());
        let single = chain.ancestors.is_empty()
            && logical_tail
                .as_ref()
                .is_none_or(|tail| tail.steps.is_empty());
        let jsx_tail = logical_tail
            .as_ref()
            .is_some_and(|tail| tail.operand.layout == LogicalOperandLayout::Jsx);
        let parent_indents = assignment && (!inline_right || inline_prefix)
            || auto_indent
                && matches!(
                    context.position,
                    ExpressionPosition::ForTest
                        | ExpressionPosition::ForUpdate
                        | ExpressionPosition::ForInitializer { .. }
                );
        if parent_indents && !jsx_tail {
            return writer.group(false, |writer| {
                self.format_prepared_binary_enclosed(&chain, context, logical_tail, writer)
            });
        }
        let mut owner = OperandOwner::new(chain.first.binary.left);
        if context.head_comments == HeadComments::Pending {
            self.format_binary_head_comments(chain.head, chain.first, &mut owner, writer)?;
        }
        let inline = arrow_body || single && inline_right;
        let logical_tail = match logical_tail {
            Some(tail) if tail.operand.layout == LogicalOperandLayout::Jsx => {
                return self.format_binary_jsx_chain(&chain, context, &mut owner, tail, writer);
            }
            tail => tail,
        };
        let head = BinaryHead::from_context(&context);
        let write = |writer: &mut Writer<'ast>, layout| {
            let tail = self.format_binary_head(chain.first, head, &mut owner, writer)?;
            let continuation = |writer: &mut Writer<'ast>| {
                self.format_binary_continuation(&chain, context, tail, logical_tail, writer)
            };
            match layout {
                BinaryLayout::Grouped if inline => continuation(writer),
                BinaryLayout::Grouped => writer.indent(continuation),
                BinaryLayout::Split(slot) => {
                    let (rest, output) = writer.record_with_value(continuation)?;
                    *slot = Some(rest);
                    Ok(output)
                }
            }
        };
        if !inline && matches!(layout, BinaryLayout::Split(_)) {
            return write(writer, layout);
        }
        writer.group(false, |writer| write(writer, BinaryLayout::Grouped))
    }

    fn format_binary_jsx_chain(
        &mut self,
        chain: &BinaryChain,
        context: ExpressionContext<'ast>,
        owner: &mut OperandOwner,
        jsx_tail: PreparedLogicalTail,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let head = BinaryHead::from_context(&context);
        writer.group(false, |writer| {
            let PreparedLogicalTail {
                steps,
                operand:
                    PreparedLogicalOperand {
                        owner: mut right_owner,
                        layout,
                    },
            } = jsx_tail;
            let mut entry = chain.first;
            if chain.ancestors.is_empty() && steps.is_empty() {
                let tail = self.format_binary_head(entry, head, owner, writer)?;
                let boundary = self.format_binary_operator(
                    entry,
                    &mut right_owner,
                    OperandSide::Right,
                    layout,
                    tail,
                    writer,
                )?;
                return self.format_binary_continuation_operand(
                    &mut right_owner,
                    entry.binary.operator,
                    boundary,
                    ContinuationOperand::Right(context.tail_owner),
                    writer,
                );
            }
            let mut prepared = None;
            let prefix = writer.named_group(false, |writer| {
                prepared = Some((|| {
                    let mut tail = self.format_binary_head(entry, head, owner, writer)?;
                    writer.indent(|writer| {
                        for next in chain.ancestors.iter().rev().copied() {
                            tail = self
                                .format_binary_right(
                                    entry,
                                    BinaryRightContext {
                                        parent: Some(next.binary.operator),
                                        layout: BinaryContinuationLayout::Expression,
                                        tail_owner: TailOwner::ParentOperation,
                                    },
                                    tail,
                                    None,
                                    writer,
                                )?
                                .pending;
                            entry = next;
                        }
                        let operand = self.format_binary_right_prefix(
                            entry,
                            None,
                            BinaryContinuationLayout::Expression,
                            tail,
                            BinaryRightSteps::Prepared(steps.into_iter()),
                            writer,
                        )?;
                        let boundary = self.format_binary_operator(
                            operand.entry,
                            &mut right_owner,
                            OperandSide::Right,
                            layout,
                            operand.tail,
                            writer,
                        )?;
                        Ok((boundary, operand.closing_end))
                    })
                })());
            });
            let (boundary, closing_end) =
                prepared.expect("named binary prefix executes its operand preparation")?;
            let mut output = writer.indent_if_break(prefix, |writer| {
                self.format_binary_continuation_operand(
                    &mut right_owner,
                    entry.binary.operator,
                    boundary,
                    ContinuationOperand::Right(context.tail_owner),
                    writer,
                )
            })?;
            if let Some(end) = closing_end {
                output.pending = self.capture_expression_tail(
                    Span::new(right_owner.expression.span(self.ast).end, end),
                    output.pending,
                )?;
            }
            Ok(output)
        })
    }

    pub(super) fn format_binary_enclosed(
        &mut self,
        binary: BinaryLike,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_binary_enclosed_with_context(
            binary,
            ExpressionContext::at(ExpressionPosition::Nested),
            writer,
        )
        .map(|output| output.pending)
    }

    fn format_binary_enclosed_with_context(
        &mut self,
        binary: BinaryLike,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let chain = self.binary_chain(binary, |_, _| {})?;
        self.format_prepared_binary_enclosed(&chain, context, None, writer)
    }

    fn format_prepared_binary_enclosed(
        &mut self,
        chain: &BinaryChain,
        context: ExpressionContext<'ast>,
        logical_tail: Option<PreparedLogicalTail>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let mut owner = OperandOwner::new(chain.first.binary.left);
        self.format_binary_head_comments(chain.head, chain.first, &mut owner, writer)?;
        let head = BinaryHead::from_context(&context);
        let tail = self.format_binary_head(chain.first, head, &mut owner, writer)?;
        self.format_binary_continuation(chain, context, tail, logical_tail, writer)
    }

    fn format_binary_head(
        &mut self,
        entry: ChainParent,
        head: BinaryHead,
        owner: &mut OperandOwner,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let first = entry.binary;
        let jsx = matches!(first.operator, BinaryOperatorKind::Logical(_))
            && entry.left_mode() == ContentMode::Formatted
            && matches!(
                owner.data(self),
                ExprData::JsxElement(_) | ExprData::JsxFragment(_)
            )
            && self.can_change_grouping(owner.expression.span(self.ast).start)
            && self
                .comments
                .in_range(Span::new(
                    owner.expression.span(self.ast).end,
                    first.right.span(self.ast).start,
                ))
                .is_empty();
        writer.group(false, |writer| {
            let mut context = head.operand_context(entry);
            if jsx {
                if context.expression_start.needs_statement_guard() {
                    context.expression_start.write_statement_guard(writer);
                    context.expression_start = ExpressionStart::StatementGuarded;
                }
                parentheses_on_break(writer, |writer| {
                    let output = self.format_binary_owned_operand(owner, context, writer)?;
                    self.format_expression_tail(output.pending, writer)
                })?;
                return Ok(None);
            }
            self.format_binary_owned_operand(owner, context, writer)
                .map(|output| output.pending)
        })
    }

    fn format_binary_owned_operand(
        &mut self,
        owner: &mut OperandOwner,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        // A prepared operand cannot replace an ignored source expression.
        let prepared = if context.is_verbatim() {
            None
        } else {
            owner.prepared.take()
        };
        self.format_expression_prepared_output(owner.expression, prepared, context, writer)
    }

    fn format_binary_continuation(
        &mut self,
        chain: &BinaryChain,
        context: ExpressionContext<'ast>,
        mut tail: Option<ExpressionTail<'ast>>,
        logical_tail: Option<PreparedLogicalTail>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let parent = match context.position {
            ExpressionPosition::BinaryOperand { operator, .. } => Some(operator),
            _ => None,
        };
        let layout = match context.position {
            ExpressionPosition::ControlCondition(_) => BinaryContinuationLayout::ControlCondition,
            _ => BinaryContinuationLayout::Expression,
        };
        let mut entry = chain.first;
        let mut ancestors = chain.ancestors.iter().rev().copied();

        loop {
            let Some(next) = ancestors.next() else {
                break self.format_binary_right(
                    entry,
                    BinaryRightContext {
                        parent,
                        layout,
                        tail_owner: context.tail_owner,
                    },
                    tail,
                    logical_tail,
                    writer,
                );
            };
            match self.format_binary_right(
                entry,
                BinaryRightContext {
                    parent: Some(next.binary.operator),
                    layout,
                    tail_owner: TailOwner::ParentOperation,
                },
                tail,
                None,
                writer,
            ) {
                Ok(output) => tail = output.pending,
                Err(error) => break Err(error),
            }
            entry = next;
        }
    }

    fn logical_operand_layout(&self, data: ExprData) -> LogicalOperandLayout {
        match data {
            ExprData::JsxElement(_) | ExprData::JsxFragment(_) => LogicalOperandLayout::Jsx,
            // A JSX operand carries its own leading comments inside its pair.
            // The operator can still share the line with the opening parenthesis.
            ExprData::ParenthesizedExpression(pair)
                if self.can_change_grouping(pair.span(self.ast).start)
                    && matches!(
                        self.ast.expr_data(pair.expression(self.ast)),
                        ExprData::JsxElement(_) | ExprData::JsxFragment(_)
                    ) =>
            {
                LogicalOperandLayout::Jsx
            }
            ExprData::ArrayExpression(array) if !array.elements(self.ast).is_empty() => {
                LogicalOperandLayout::Inline
            }
            ExprData::ObjectExpression(object) if !object.properties(self.ast).is_empty() => {
                LogicalOperandLayout::Inline
            }
            _ => LogicalOperandLayout::Break,
        }
    }

    /// A nested operand such as `([x] ?? [y])` in `a ?? ([x] ?? [y]) ?? [z]`
    /// flattens to two operands. Only these nested chains need a worklist.
    fn inline_chain_operand(
        &self,
        operator: BinaryOperatorKind,
        expression: Expr,
        mode: ContentMode,
    ) -> bool {
        let mut pending = Vec::new();
        let mut current = (expression, mode);
        loop {
            let (expression, mode) = current;
            let mut owner = OperandOwner::new(expression);
            let data = owner.data(self);
            if self.logical_operand_layout(data).inline() {
                let Some(next) = pending.pop() else {
                    return true;
                };
                current = next;
                continue;
            }
            if mode == ContentMode::Verbatim || !matches!(data, ExprData::LogicalExpression(_)) {
                return false;
            }
            let Some((nested, _)) = self.same_operator_operand(operator, owner.prepare(self))
            else {
                return false;
            };
            let Ok((left, right)) = self.binary_operand_modes(nested) else {
                return false;
            };
            pending.push((nested.right, right));
            current = (nested.left, left);
        }
    }

    fn format_binary_right(
        &mut self,
        entry: ChainParent,
        context: BinaryRightContext,
        tail: Option<ExpressionTail<'ast>>,
        prepared: Option<PreparedLogicalTail>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let (steps, prepared) = match prepared {
            Some(PreparedLogicalTail { steps, operand }) => {
                (BinaryRightSteps::Prepared(steps.into_iter()), Some(operand))
            }
            None => (BinaryRightSteps::Source, None),
        };
        let operand = self.format_binary_right_prefix(
            entry,
            context.parent,
            context.layout,
            tail,
            steps,
            writer,
        )?;
        self.format_binary_final_right(operand, context, prepared, writer)
    }

    fn format_binary_right_prefix(
        &mut self,
        entry: ChainParent,
        mut parent: Option<BinaryOperatorKind>,
        layout: BinaryContinuationLayout,
        mut tail: Option<ExpressionTail<'ast>>,
        mut steps: BinaryRightSteps,
        writer: &mut Writer<'ast>,
    ) -> Result<BinaryRightOperand<'ast>, FormatError> {
        let mut entry = entry;
        let mut closing_end = None;
        // Same-operator logical operands keep their short-circuit order in one group.
        loop {
            let step = match &mut steps {
                BinaryRightSteps::Source => self.prepare_binary_right_step(entry)?,
                BinaryRightSteps::Prepared(steps) => steps.next(),
            };
            let Some(PreparedRightStep {
                parentheses: boundary,
                mut next,
            }) = step
            else {
                break;
            };
            if let Some(boundary) = boundary {
                closing_end.get_or_insert(boundary.outer.end);
            }

            // In a && (b && c && d), the gap follows a and introduces b.
            // Prepare the nested chain once so the operator sees its actual head.
            let operator = entry.binary.operator;
            let mut owner = OperandOwner::new(next.binary.left);
            let nested = if next.left_mode() == ContentMode::Formatted
                && let Some((left, source)) =
                    self.same_operator_operand(operator, owner.prepare(self))
            {
                if let Some(source) = source {
                    next.left_content_end = source.inner.end;
                }
                Some(self.binary_chain(left, |_, _| {})?)
            } else {
                None
            };
            let first = if let Some(chain) = &nested {
                owner = OperandOwner::new(chain.first.binary.left);
                chain.first
            } else {
                next
            };
            // The next operator can suppress this JSX operand. Without a
            // generated pair, its leading comments stay at the boundary.
            let mode = first.left_mode();
            let operand_layout = match (self.logical_operand_layout(owner.data(self)), mode) {
                (LogicalOperandLayout::Jsx, ContentMode::Verbatim) => LogicalOperandLayout::Inline,
                (layout, _) => layout,
            };
            let boundary = self.format_binary_operator(
                entry,
                &mut owner,
                OperandSide::Left,
                operand_layout,
                tail,
                writer,
            )?;
            tail = self
                .format_binary_continuation_operand(
                    &mut owner,
                    operator,
                    boundary,
                    ContinuationOperand::LeftOfNext(mode),
                    writer,
                )?
                .pending;
            if let Some(chain) = nested {
                let position = match layout {
                    BinaryContinuationLayout::ControlCondition => {
                        ExpressionPosition::ControlCondition(
                            super::ControlCondition::BinaryContinuation,
                        )
                    }
                    BinaryContinuationLayout::Expression => ExpressionPosition::BinaryOperand {
                        operator,
                        side: OperandSide::Right,
                    },
                };
                let context =
                    ExpressionContext::at(position).with_tail_owner(TailOwner::ParentOperation);
                tail = self
                    .format_binary_continuation(&chain, context, tail, None, writer)?
                    .pending;
            }
            parent = Some(entry.binary.operator);
            entry = next;
        }
        Ok(BinaryRightOperand {
            entry,
            parent,
            tail,
            closing_end,
        })
    }

    fn format_binary_final_right(
        &mut self,
        operand: BinaryRightOperand<'ast>,
        context: BinaryRightContext,
        prepared: Option<PreparedLogicalOperand>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let BinaryRightOperand {
            entry,
            parent,
            tail,
            closing_end,
        } = operand;
        let binary = entry.binary;
        let (mut owner, layout) = match prepared {
            Some(PreparedLogicalOperand { owner, layout }) => (owner, layout),
            None => {
                let mut owner = OperandOwner::new(binary.right);
                let layout = match binary.operator {
                    BinaryOperatorKind::Logical(_) => self.logical_operand_layout(owner.data(self)),
                    BinaryOperatorKind::Binary(_) => LogicalOperandLayout::Break,
                };
                (owner, layout)
            }
        };
        let same_kind = |expression| {
            let data = self.expression_data(expression);
            BinaryOperatorKind::from_data(data, self.ast)
                .is_some_and(|child| child.same_kind(binary.operator))
        };
        let group_right = !matches!(
            (context.layout, binary.operator),
            (
                BinaryContinuationLayout::ControlCondition,
                BinaryOperatorKind::Logical(_)
            )
        ) && !parent.is_some_and(|parent| parent.same_kind(binary.operator))
            && !same_kind(binary.left)
            && !BinaryOperatorKind::from_data(owner.data(self), self.ast)
                .is_some_and(|child| child.same_kind(binary.operator));
        let write = |writer: &mut Writer<'ast>| {
            let boundary = self.format_binary_operator(
                entry,
                &mut owner,
                OperandSide::Right,
                layout,
                tail,
                writer,
            )?;
            self.format_binary_continuation_operand(
                &mut owner,
                binary.operator,
                boundary,
                ContinuationOperand::Right(context.tail_owner),
                writer,
            )
        };
        let mut output = if group_right {
            writer.group(false, write)?
        } else {
            write(writer)?
        };
        if let Some(end) = closing_end {
            output.pending = self.capture_expression_tail(
                Span::new(binary.right.span(self.ast).end, end),
                output.pending,
            )?;
        }
        Ok(output)
    }

    fn format_binary_continuation_operand(
        &mut self,
        owner: &mut OperandOwner,
        operator: BinaryOperatorKind,
        boundary: OperandBoundary<'ast>,
        operand: ContinuationOperand,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let jsx = match boundary {
            OperandBoundary::Layout(LogicalOperandLayout::Jsx) => Some(&[][..]),
            OperandBoundary::JsxLeading(comments) => Some(comments),
            _ => None,
        };
        let indent = matches!(boundary, OperandBoundary::Source { indent: true, .. });
        let write = |writer: &mut Writer<'ast>| {
            let mut mode = self.format_binary_operand_boundary(boundary, writer)?;
            let (side, tail_owner) = match operand {
                ContinuationOperand::LeftOfNext(next_mode) => {
                    if next_mode == ContentMode::Verbatim {
                        mode = next_mode;
                    }
                    (OperandSide::Left, TailOwner::ParentOperation)
                }
                ContinuationOperand::Right(tail_owner) => (OperandSide::Right, tail_owner),
            };
            let context =
                ExpressionContext::at(ExpressionPosition::BinaryOperand { operator, side })
                    .with_content_mode(mode)
                    .with_tail_owner(tail_owner);
            if let Some(leading) = jsx
                && mode == ContentMode::Formatted
                && !matches!(owner.data(self), ExprData::ParenthesizedExpression(_))
            {
                return writer.group(false, |writer| {
                    parentheses_on_break(writer, |writer| {
                        // This pair owns suffixes queued by the operator boundary.
                        writer.line_suffix_boundary();
                        self.format_comment_run(
                            leading,
                            CommentRunLayout::Leading(owner.expression.span(self.ast).start),
                            writer,
                        )?;
                        let output = self.format_binary_owned_operand(owner, context, writer)?;
                        self.format_expression_tail(output.pending, writer)
                    })?;
                    Ok(ExpressionOutput::closed(None))
                });
            }
            self.format_binary_owned_operand(owner, context, writer)
        };
        if indent {
            writer.indent(write)
        } else {
            write(writer)
        }
    }

    fn format_binary_operator(
        &mut self,
        entry: ChainParent,
        owner: &mut OperandOwner,
        side: OperandSide,
        layout: LogicalOperandLayout,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<OperandBoundary<'ast>, FormatError> {
        let left_end = tail
            .as_ref()
            .map_or(entry.left_content_end, |tail| tail.source_end);
        let right_start = self.binary_operator_operand_start(entry, owner, side);
        let boundary = Span::new(left_end, right_start);
        let (source_comments, comments) = self.source_and_pending_comments_in_range(boundary)?;
        let operator = entry.binary.operator.as_str();
        let leading = self.options.experimental_operator_position == crate::OperatorPosition::Start
            || operator == "|"
                && matches!(
                    self.fragment_boundary,
                    crate::formatter::fragments::Boundary::Attribute { leading_pipe: true }
                );
        let inline = layout.inline();
        if source_comments.is_empty() && entry.suppression.is_none() {
            if !inline && (leading || self.comparison_breaks_before_operator(entry.binary)) {
                writer.line();
                writer.text(operator);
                return Ok(OperandBoundary::Layout(LogicalOperandLayout::Inline));
            }
            writer.space();
            writer.text(operator);
            return Ok(OperandBoundary::Layout(layout));
        }

        let operator_span = if let Some(source) = entry.suppression {
            source.operator
        } else {
            let Some(start) = self.find_token(boundary, source_comments, operator) else {
                return Err(FormatError::unsupported(
                    "binary operator boundary",
                    None,
                    boundary,
                ));
            };
            Span::new(start, start + operator.len() as u32)
        };

        let split =
            source_comments.partition_point(|comment| comment.span.end <= operator_span.start);
        let mode = entry.suppression.map_or_else(
            || self.content_mode(&source_comments[split..]),
            |source| source.right_mode,
        );
        // A trailing operator can precede the right operand's introduction.
        // The first comment still measures its source gap from the left operand.
        let (split, comments_start) = if !leading
            && entry.suppression.is_none()
            && split != 0
            && self.comments_introduce_operand(source_comments)
        {
            (0, left_end)
        } else {
            (split, operator_span.end)
        };
        let before = self.comments.pending_suffix(&source_comments[..split]);
        let after = &comments[before.len()..];
        self.comments.claim(comments)?;
        self.format_comment_run(before, CommentRunLayout::SourceAfter(left_end), writer)?;
        let leading_operator = !inline && leading;
        if entry.suppression.is_some() || !before.is_empty() {
            let previous = before.last().map_or(left_end, |comment| comment.span.end);
            self.source_line_constraint(previous, operator_span.start)
                .write(writer, FlatSeparator::Space, |_| {});
        } else if leading_operator {
            writer.line();
        } else {
            writer.space();
        }
        writer.text(operator);

        // A leading run on the JSX operand belongs inside the generated
        // pair, just as it does when that pair is present in the source.
        if layout == LogicalOperandLayout::Jsx
            && entry.suppression.is_none()
            && mode == ContentMode::Formatted
            && !matches!(owner.data(self), ExprData::ParenthesizedExpression(_))
            && let Some((first, rest)) = after.split_first()
            && self.source_position_starts_line(first.span.start)
            && self.comment_run_ends_line(*rest.last().unwrap_or(first), right_start)
            && self.can_change_grouping(right_start)
        {
            return Ok(OperandBoundary::JsxLeading(after));
        }

        let separator = if entry.suppression.is_none()
            && self.can_join_inline_child(after, comments_start, right_start)
        {
            LineConstraint::Unconstrained
        } else if entry.suppression.is_some() || !after.is_empty() {
            let previous = after
                .last()
                .map_or(operator_span.end, |comment| comment.span.end);
            self.source_line_constraint(previous, right_start)
        } else if inline || leading_operator {
            LineConstraint::SameLine
        } else {
            LineConstraint::Unconstrained
        };
        // Inline operands have no ordinary continuation break. When their
        // leading comments supply one, indent the comments and operand together.
        let indent = inline
            && entry.suppression.is_none()
            && !after.is_empty()
            && (matches!(separator, LineConstraint::NewLine(_))
                || self.inline_comment_prefix(after, comments_start).len() < after.len());
        Ok(OperandBoundary::Source {
            comments_start,
            comments: after,
            separator,
            mode,
            indent,
        })
    }

    fn binary_operator_operand_start(
        &self,
        entry: ChainParent,
        owner: &mut OperandOwner,
        side: OperandSide,
    ) -> u32 {
        let right = owner.expression;
        let outer_start = right.span(self.ast).start;
        let Some(_pair) = right.as_parenthesized_expression(self.ast) else {
            return outer_start;
        };
        let position = ExpressionPosition::BinaryOperand {
            operator: entry.binary.operator,
            side,
        };
        if entry.suppression.is_some() {
            // Interior comments belong to the retained pair.
            return outer_start;
        }
        let content = owner.prepare(self);
        if self.operand_keeps_opening(content, position) {
            outer_start
        } else {
            content.expression.span(self.ast).start
        }
    }

    fn format_binary_operand_boundary(
        &self,
        boundary: OperandBoundary<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ContentMode, FormatError> {
        match boundary {
            OperandBoundary::Layout(LogicalOperandLayout::Break) => writer.line(),
            OperandBoundary::Layout(_) | OperandBoundary::JsxLeading(_) => writer.space(),
            OperandBoundary::Source {
                comments_start,
                comments,
                separator,
                mode,
                ..
            } => {
                self.format_comment_run(
                    comments,
                    CommentRunLayout::SourceAfter(comments_start),
                    writer,
                )?;
                separator.write_breakable(writer, FlatSeparator::Space);
                return Ok(mode);
            }
        }
        Ok(ContentMode::Formatted)
    }
}

#[cfg(test)]
mod tests {
    use crate::formatter::expressions::assert_statement_head;

    #[test]
    fn binary_statement_heads() {
        assert_statement_head("first & second & third;", false, "first");

        assert_statement_head("/*#__PURE__*/ read() | mask | limit;", false, "read");

        assert_statement_head("/*#__PURE__*/ [slot].at(0) | mask | limit;", true, "[");

        assert_statement_head("x << y << z;", true, "(");

        assert_statement_head("(fn<T>) < limit;", true, "(");
    }

    #[test]
    fn ignored_binary_statement_heads() {
        assert_statement_head("(value) /* prettier-ignore */ + end;", true, "(");

        assert_statement_head("(left + right) /* prettier-ignore */ + end;", false, "left");

        assert_statement_head("(<T>v + i) /* prettier-ignore */ + end;", true, "<");

        assert_statement_head("(++v + i) /* prettier-ignore */ + end;", false, "++");

        assert_statement_head(
            "(function(){}.x + i) /* prettier-ignore */ + end;",
            true,
            "(",
        );
    }
}
