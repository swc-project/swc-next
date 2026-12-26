//! Typed operator chains with one continuation indent per precedence group.

use swc_next_ecma_ast::{
    ArrowFunctionBodyData, Ast, BinaryOperator, Comment, CommentKind, Expr, ExprData, GetSpan,
    LogicalOperator, Precedence, Span,
};

use super::comparisons::ComparisonOperatorGap;
use super::parentheses::{
    ExpressionContent, GeneratedEnclosureOwner, PreparedGeneratedEnclosure, SourceParentheses,
};
use super::{
    ExpressionContext, ExpressionHead, ExpressionOutput, ExpressionPosition, ExpressionStart,
    Formatter, HeadComments, HeadPlacement, TailOwner,
};
use crate::formatter::comments::{CommentBinding, CommentRunLayout, ExpressionTail, NodeHead};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::source::is_source_horizontal_whitespace;
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::{
    FormatError,
    document::{BodyOpening, Fragment, GroupRequest, GroupScope, Writer},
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

    pub(super) fn operand_needs_parentheses(
        self,
        data: ExprData,
        side: OperandSide,
        ast: &Ast<'_>,
    ) -> bool {
        let Some(child) = Self::from_data(data, ast) else {
            return matches!(
                (side, self, data),
                (
                    OperandSide::Left,
                    Self::Binary(BinaryOperator::Exponent),
                    ExprData::UnaryExpression(_) | ExprData::UpdateExpression(_)
                ) | (
                    OperandSide::Left,
                    Self::Binary(BinaryOperator::In | BinaryOperator::Instanceof),
                    ExprData::UnaryExpression(_)
                )
            );
        };
        if matches!((self, child), (Self::Logical(_), Self::Logical(_))) && self != child {
            return true;
        }
        let parent_precedence = self.precedence();
        let child_precedence = child.precedence();
        if parent_precedence > child_precedence {
            return true;
        }
        if parent_precedence == child_precedence
            && (matches!(side, OperandSide::Right) || !self.flattens(child))
        {
            return true;
        }
        matches!(
            parent_precedence,
            Precedence::Shift
                | Precedence::BitwiseOr
                | Precedence::BitwiseXor
                | Precedence::BitwiseAnd
        ) || (parent_precedence == Precedence::Add && child == Self::Binary(BinaryOperator::Modulo))
    }
}

/// The actual operand owns preparation across comment and operator handoffs.
/// Its emitted scope remains available after the prepared content is consumed.
struct OperandOwner {
    expression: Expr,
    prepared: Option<PreparedOperandContent>,
    scope: OperandScope,
}

struct PreparedOperandContent {
    content: ExpressionContent,
    enclosure: Option<GeneratedEnclosureOwner>,
}

impl OperandOwner {
    fn new(expression: Expr) -> Self {
        Self {
            expression,
            prepared: None,
            scope: OperandScope::Expression,
        }
    }

    fn data(&mut self, formatter: &Formatter<'_, '_>) -> ExprData {
        match formatter.ast.expr_data(self.expression) {
            ExprData::ParenthesizedExpression(_) => self.prepare(formatter).content.data,
            data => data,
        }
    }

    fn prepare(&mut self, formatter: &Formatter<'_, '_>) -> &mut PreparedOperandContent {
        let expression = self.expression;
        self.prepared.get_or_insert_with(|| PreparedOperandContent {
            content: formatter.expression_content(expression),
            enclosure: None,
        })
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
    opening: BodyOpening,
}

impl BinaryHead {
    fn from_context(context: &ExpressionContext<'_>) -> Self {
        Self {
            expression_start: context.expression_start,
            expression_head: context.expression_head,
            protected_head_start: context.protected_head_start,
            head_scope: context.head_placement.scope,
            opening: context.body_opening,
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
        context.body_opening = self.opening;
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

impl PreparedLogicalTail {
    fn inline_root(&self) -> bool {
        self.operand.layout == LogicalOperandLayout::Jsx
            || self.steps.is_empty() && self.operand.layout.inline()
    }
}

struct BinaryRightOperand<'ast> {
    entry: ChainParent,
    parent: Option<BinaryOperatorKind>,
    tail: Option<ExpressionTail<'ast>>,
    closing_end: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OperandScope {
    Expression,
    Enclosure,
}

#[derive(Clone, Copy)]
struct ChainParent {
    binary: BinaryLike,
    left_content_end: u32,
    left_scope: OperandScope,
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
enum OperandLayout {
    Break,
    Inline,
    IndentedInline { leading_after_operator: bool },
}

#[derive(Clone, Copy)]
enum BinaryContinuationLayout {
    Expression,
    ControlCondition,
}

/// A covered prefix ends at the retained newline. The next operand opens
/// a width-sensitive group shared by the rest of the chain.
enum BinaryContinuation {
    Covered(u32),
    Measuring(GroupScope),
}

struct BinaryRightContext<'a> {
    parent: Option<BinaryOperatorKind>,
    layout: BinaryContinuationLayout,
    tail_owner: TailOwner,
    continuation: Option<&'a mut BinaryContinuation>,
}

enum OperandSeparator {
    Layout(LineConstraint),
    LocalLines(usize),
}

impl OperandSeparator {
    fn write<'a>(&self, writer: &mut Writer<'a>, default: impl FnOnce(&mut Writer<'a>)) {
        match *self {
            Self::Layout(constraint) => constraint.write(writer, FlatSeparator::Space, default),
            Self::LocalLines(count) => {
                // Retain the source lines inside the operation without moving its head.
                for _ in 0..count {
                    writer.hard_line_without_break_parent();
                }
            }
        }
    }
}

enum OperandBoundary<'ast> {
    Break,
    Inline,
    Constrained {
        separator: OperandSeparator,
        inline: bool,
        mode: ContentMode,
    },
    Comments {
        before: &'ast [Comment],
        after: &'ast [Comment],
        operator_start: u32,
        right_start: u32,
        layout: OperandLayout,
        mode: ContentMode,
        opening: BodyOpening,
    },
}

impl OperandBoundary<'_> {
    fn opening(&self) -> BodyOpening {
        match self {
            Self::Comments { opening, .. } => *opening,
            _ => BodyOpening::Plain,
        }
    }

    fn mode(&self) -> ContentMode {
        match self {
            Self::Constrained { mode, .. } | Self::Comments { mode, .. } => *mode,
            Self::Break | Self::Inline => ContentMode::Formatted,
        }
    }

    fn indents(&self) -> bool {
        matches!(
            self,
            Self::Comments {
                layout: OperandLayout::IndentedInline { .. },
                ..
            }
        )
    }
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
            left_scope: OperandScope::Expression,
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
                SuppressionPosition::OwnLine => right_mode = ContentMode::Verbatim,
                SuppressionPosition::Inline | SuppressionPosition::EndOfLine => {
                    left_mode = ContentMode::Verbatim;
                }
            }
        }
        for position in self.suppression_positions(after, right_start) {
            match position {
                SuppressionPosition::EndOfLine => left_mode = ContentMode::Verbatim,
                SuppressionPosition::OwnLine | SuppressionPosition::Inline => {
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
        mut visit_parent: impl FnMut(ChainParent),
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
            visit_parent(first);
            first = self.prepare_binary_entry(left, left.left.span(self.ast).end)?;
        }
        Ok(first)
    }

    fn binary_chain(&self, binary: BinaryLike) -> Result<BinaryChain, FormatError> {
        let mut ancestors = Vec::new();
        let first = self.binary_chain_head(binary, |entry| ancestors.push(entry))?;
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
        let first = self.binary_chain_head(binary, |_| {})?;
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
        let Some((right, parentheses)) = self.logical_right_content(entry.binary.operator, content)
        else {
            return Ok(None);
        };
        let next = self.prepare_binary_entry(right, right.left.span(self.ast).end)?;
        Ok(Some(PreparedRightStep { parentheses, next }))
    }

    fn logical_right_content(
        &self,
        operator: BinaryOperatorKind,
        content: &ExpressionContent,
    ) -> Option<(BinaryLike, Option<SourceParentheses>)> {
        let (right, parentheses) = self.same_operator_operand(operator, content)?;
        // A diagnostic head can be emitted before its pair. The right
        // operand must keep the same group and layout at that source boundary.
        (!parentheses
            .is_some_and(|source| self.diagnostic_directive_immediately_before(source.outer.start)))
        .then_some((right, parentheses))
    }

    fn prepare_binary_logical_tail(
        &self,
        mut entry: ChainParent,
    ) -> Result<Option<PreparedLogicalTail>, FormatError> {
        if !self.ast.is_jsx() || !matches!(entry.binary.operator, BinaryOperatorKind::Logical(_)) {
            return Ok(None);
        }
        let mut steps = Vec::new();
        loop {
            let mut owner = OperandOwner::new(entry.binary.right);
            let layout = if entry.right_mode() == ContentMode::Verbatim {
                LogicalOperandLayout::Break
            } else {
                let content = &owner.prepare(self).content;
                match content.data {
                    ExprData::JsxElement(_) | ExprData::JsxFragment(_) => LogicalOperandLayout::Jsx,
                    ExprData::ArrayExpression(array) if !array.elements(self.ast).is_empty() => {
                        LogicalOperandLayout::Inline
                    }
                    ExprData::ObjectExpression(object)
                        if !object.properties(self.ast).is_empty() =>
                    {
                        LogicalOperandLayout::Inline
                    }
                    _ => {
                        if let Some(step) = self.prepare_logical_right_step(entry, content)? {
                            entry = step.next;
                            steps.push(step);
                            continue;
                        }
                        LogicalOperandLayout::Break
                    }
                }
            };
            return Ok(Some(PreparedLogicalTail {
                steps,
                operand: PreparedLogicalOperand { owner, layout },
            }));
        }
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
        mut context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<BinaryHead, FormatError> {
        if self.ast.comments().is_empty() {
            return Ok(BinaryHead::from_context(&context));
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
            self.binary_head_start(operand, entry.binary.operator, &owner.prepare(self).content)?
        } else {
            operand.span(self.ast).start
        };
        let gap = Span::new(start, end);
        let source_comments = self.source_comments_in_range(gap);
        let binding = if source_comments.is_empty() {
            CommentBinding::Unbound
        } else {
            let prepared = owner.prepare(self);
            let binding = self.expression_head_binding(source_comments, operand);
            prepared
                .content
                .parentheses
                .map_or(binding, |removed| binding.combine(removed.head.binding))
        };
        if self.has_type_casts
            && !source_comments.is_empty()
            && entry.left_mode() == ContentMode::Formatted
            && context.parentheses_owner == super::ParenthesesOwner::Expression
        {
            let prepared = owner.prepare(self);
            prepared.enclosure = self.generated_enclosure_owner(
                operand,
                prepared.content.data,
                source_comments,
                end,
                binding,
                ExpressionContext {
                    position: ExpressionPosition::BinaryOperand {
                        operator: entry.binary.operator,
                        side: OperandSide::Left,
                    },
                    content_mode: entry.left_mode(),
                    ..context
                },
            );
            owner.scope = if prepared.enclosure.is_some() {
                OperandScope::Enclosure
            } else {
                OperandScope::Expression
            };
        }
        let comments = self.comments.claim_between(gap)?;
        let start = if self.has_target_annotations
            && context.expression_start.needs_asi_guard()
            && !comments.is_empty()
        {
            let (operand, operand_context) = self.binary_head_operand(entry, &context);
            self.format_expression_head(
                operand,
                NodeHead {
                    comments,
                    content_start: end,
                    layout: CommentRunLayout::Leading(end),
                    gap_end: None,
                },
                binding,
                operand_context,
                writer,
            )?
        } else {
            self.format_comment_run(comments, CommentRunLayout::Leading(end), writer)?;
            context.expression_start
        };
        context.expression_start = start;
        Ok(BinaryHead::from_context(&context))
    }

    pub(super) fn format_binary_output(
        &mut self,
        binary: BinaryLike,
        mut context: ExpressionContext<'ast>,
        layout: BinaryLayout<'_, 'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        if matches!(context.position, ExpressionPosition::ControlCondition(_)) {
            return self.format_binary_enclosed_with_context(binary, context, writer);
        }
        let mut chain = self.binary_chain(binary)?;
        if context.operand_indent == super::OperandIndent::Parent
            || matches!(
                context.position,
                ExpressionPosition::ParenthesizedUnaryArgument(_)
            )
        {
            return writer.group(false, |writer| {
                self.format_prepared_binary_enclosed(chain, context, None, writer)
            });
        }
        let root = chain.ancestors.first().copied().unwrap_or(chain.first);
        let arrow_body = matches!(context.position, ExpressionPosition::ArrowBody);
        let logical_tail = if !arrow_body {
            self.prepare_binary_logical_tail(root)?
        } else {
            None
        };
        let inline_right = !arrow_body
            && logical_tail.as_ref().map_or_else(
                || self.inline_logical_operand(binary.operator, binary.right),
                PreparedLogicalTail::inline_root,
            );
        let jsx_tail = logical_tail
            .as_ref()
            .is_some_and(|tail| tail.operand.layout == LogicalOperandLayout::Jsx);
        let parent_indents = context.operand_indent == super::OperandIndent::Auto
            && match context.position {
                ExpressionPosition::ForTest
                | ExpressionPosition::ForUpdate
                | ExpressionPosition::ForInitializer { .. } => true,
                ExpressionPosition::AssignmentRight(_)
                | ExpressionPosition::Initializer(super::assignment::AssignmentParent::Statement)
                | ExpressionPosition::PropertyValue => {
                    let has_right_prefix = logical_tail.as_ref().is_some_and(|tail| {
                        tail.operand.layout == LogicalOperandLayout::Jsx && !tail.steps.is_empty()
                    });
                    !inline_right
                        || !has_right_prefix
                            && !BinaryLike::from_data(self.expression_data(binary.left), self.ast)
                                .is_some_and(|left| binary.operator.flattens(left.operator))
                }
                _ => false,
            };
        if parent_indents && !jsx_tail {
            return writer.group(false, |writer| {
                self.format_prepared_binary_enclosed(chain, context, logical_tail, writer)
            });
        }
        let mut owner = OperandOwner::new(chain.first.binary.left);
        let head = if context.head_comments == HeadComments::Pending {
            let head = self.format_binary_head_comments(
                binary.left,
                chain.first,
                &mut owner,
                ExpressionContext {
                    position: ExpressionPosition::BinaryOperand {
                        operator: binary.operator,
                        side: OperandSide::Left,
                    },
                    ..context
                },
                writer,
            )?;
            context.expression_start = head.expression_start;
            context.protected_head_start = head.protected_head_start;
            context.head_comments = HeadComments::Claimed;
            head
        } else {
            BinaryHead::from_context(&context)
        };
        chain.first.left_scope = owner.scope;
        let inline = arrow_body || chain.ancestors.is_empty() && inline_right;
        let logical_tail = match logical_tail {
            Some(tail) if tail.operand.layout == LogicalOperandLayout::Jsx => {
                return self.format_binary_jsx_chain(chain, context, &mut owner, tail, writer);
            }
            tail => tail,
        };
        let write = |writer: &mut Writer<'ast>, layout| {
            let tail = self.format_binary_head(chain.first, head, &mut owner, writer)?;
            let continuation = |writer: &mut Writer<'ast>| {
                self.format_binary_continuation(chain, context, tail, logical_tail, writer)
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
        chain: BinaryChain,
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
                        ..
                    },
            } = jsx_tail;
            let mut entry = chain.first;
            if chain.ancestors.is_empty() && steps.is_empty() {
                let tail = self.format_binary_head(entry, head, owner, writer)?;
                let boundary = self.format_binary_operator(
                    entry,
                    &mut right_owner,
                    OperandSide::Right,
                    true,
                    tail,
                    writer,
                )?;
                return self.format_binary_right_operand(
                    &mut right_owner,
                    entry.binary.operator,
                    boundary,
                    context.tail_owner,
                    None,
                    writer,
                );
            }
            let mut prepared = None;
            let prefix = writer.named_group(false, |writer| {
                prepared = Some((|| {
                    let mut tail = self.format_binary_head(entry, head, owner, writer)?;
                    writer.indent(|writer| {
                        for next in chain.ancestors.into_iter().rev() {
                            tail = self
                                .format_binary_right(
                                    entry,
                                    BinaryRightContext {
                                        parent: Some(next.binary.operator),
                                        layout: BinaryContinuationLayout::Expression,
                                        tail_owner: TailOwner::ParentOperation,
                                        continuation: None,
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
                            true,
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
                self.format_binary_right_operand(
                    &mut right_owner,
                    entry.binary.operator,
                    boundary,
                    context.tail_owner,
                    None,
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
        let chain = self.binary_chain(binary)?;
        self.format_prepared_binary_enclosed(chain, context, None, writer)
    }

    fn format_prepared_binary_enclosed(
        &mut self,
        mut chain: BinaryChain,
        context: ExpressionContext<'ast>,
        logical_tail: Option<PreparedLogicalTail>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let mut owner = OperandOwner::new(chain.first.binary.left);
        let head = self.format_binary_head_comments(
            chain.head,
            chain.first,
            &mut owner,
            ExpressionContext {
                position: ExpressionPosition::BinaryOperand {
                    operator: chain.first.binary.operator,
                    side: OperandSide::Left,
                },
                ..context
            },
            writer,
        )?;
        chain.first.left_scope = owner.scope;
        let context = ExpressionContext {
            expression_start: head.expression_start,
            protected_head_start: head.protected_head_start,
            ..context
        };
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
            && owner.scope == OperandScope::Expression
            && matches!(
                owner.data(self),
                ExprData::JsxElement(_) | ExprData::JsxFragment(_)
            )
            && !self.diagnostic_range_is_sensitive(owner.expression.span(self.ast))
            && !self
                .coverage_lines
                .intersects(owner.expression.span(self.ast))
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
                writer.if_break("(");
                writer.indent(|writer| {
                    writer.soft_line();
                    let output =
                        self.format_binary_owned_operand::<true>(owner, context, writer)?;
                    self.format_expression_tail(output.pending, writer)
                })?;
                writer.soft_line();
                writer.if_break(")");
                return Ok(None);
            }
            self.format_binary_owned_operand::<true>(owner, context, writer)
                .map(|output| output.pending)
        })
    }

    fn format_binary_owned_operand<const CHECK_COVERAGE: bool>(
        &mut self,
        owner: &mut OperandOwner,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        if context.content_mode == ContentMode::Verbatim {
            // Formatted source preparation does not replace the actual ignored owner.
            return self.format_expression_output(owner.expression, context, writer);
        }
        if CHECK_COVERAGE
            && !self.coverage_lines.is_empty()
            && self
                .coverage_lines
                .covers_single_line(self.ast.source(), owner.expression.span(self.ast))
        {
            return self.format_covered_binary_operand(owner, context, writer);
        }
        match owner.prepared.take() {
            Some(PreparedOperandContent {
                content,
                enclosure: Some(enclosure),
            }) => self
                .format_prepared_generated_enclosure(
                    PreparedGeneratedEnclosure {
                        owner: enclosure,
                        content,
                    },
                    context,
                    writer,
                )
                .map(ExpressionOutput::closed),
            Some(PreparedOperandContent {
                content,
                enclosure: None,
            }) => self.format_expression_prepared_output(
                owner.expression,
                Some(content),
                context,
                writer,
            ),
            None => self.format_expression_output(owner.expression, context, writer),
        }
    }

    #[cold]
    fn format_covered_binary_operand(
        &mut self,
        owner: &mut OperandOwner,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let expression = owner.expression;
        let enclosure = owner
            .prepared
            .as_ref()
            .and_then(|prepared| prepared.enclosure);
        let (output, flat) = self.try_flat_candidate(
            writer,
            // This attempt already owns the covered line. Nested operands still
            // choose their constraints through their own entries.
            |formatter, writer| {
                formatter.format_binary_owned_operand::<false>(owner, context, writer)
            },
            |_| true,
        )?;
        if flat {
            return Ok(output);
        }
        // A required break inside a covered operand would assign part of
        // its contents to a different physical line.
        let context = context.with_content_mode(ContentMode::Verbatim);
        if let Some(enclosure) = enclosure {
            let content = self.expression_content(expression);
            writer.flat(|writer| {
                self.format_prepared_generated_enclosure(
                    PreparedGeneratedEnclosure {
                        owner: enclosure,
                        content,
                    },
                    context,
                    writer,
                )
                .map(ExpressionOutput::closed)
            })
        } else {
            self.format_expression_output(expression, context, writer)
        }
    }

    fn format_binary_continuation(
        &mut self,
        chain: BinaryChain,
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
        let mut continuation = if chain.ancestors.is_empty() {
            None
        } else {
            self.lint_header_line_end(entry.left_content_end)
                .map(|end| BinaryContinuation::Covered(end.get()))
        };
        let mut ancestors = chain.ancestors.into_iter().rev();
        let result = loop {
            let Some(next) = ancestors.next() else {
                break self.format_binary_right(
                    entry,
                    BinaryRightContext {
                        parent,
                        layout,
                        tail_owner: context.tail_owner,
                        continuation: None,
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
                    continuation: continuation.as_mut(),
                },
                tail,
                None,
                writer,
            ) {
                Ok(output) => tail = output.pending,
                Err(error) => break Err(error),
            }
            entry = next;
        };
        if let Some(BinaryContinuation::Measuring(group)) = continuation {
            writer.end_group(group);
        }
        result
    }

    pub(super) fn inline_logical_operand(
        &self,
        operator: BinaryOperatorKind,
        operand: Expr,
    ) -> bool {
        if !matches!(operator, BinaryOperatorKind::Logical(_)) {
            return false;
        }
        let mut content = self.expression_content(operand);
        match content.data {
            ExprData::ArrayExpression(array) => return !array.elements(self.ast).is_empty(),
            ExprData::ObjectExpression(object) => return !object.properties(self.ast).is_empty(),
            _ => {}
        }
        if !self.ast.is_jsx() {
            return false;
        }
        loop {
            if matches!(
                content.data,
                ExprData::JsxElement(_) | ExprData::JsxFragment(_)
            ) {
                return true;
            }
            let Some((binary, _)) = self.logical_right_content(operator, &content) else {
                return false;
            };
            if self.has_suppression
                && !self
                    .binary_right_mode(binary)
                    .is_ok_and(|mode| mode == ContentMode::Formatted)
            {
                return false;
            }
            content = self.expression_content(binary.right);
        }
    }

    fn format_binary_right(
        &mut self,
        entry: ChainParent,
        context: BinaryRightContext<'_>,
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
            let right = next.binary;
            if let Some(boundary) = boundary {
                closing_end.get_or_insert(boundary.outer.end);
            }
            let mut owner = OperandOwner::new(right.left);
            let boundary = self.format_binary_operator(
                entry,
                &mut owner,
                OperandSide::Left,
                self.inline_logical_operand(entry.binary.operator, right.left),
                tail,
                writer,
            )?;
            next.left_scope = owner.scope;
            let opening = boundary.opening();
            let mode = self.format_binary_operand_boundary(&boundary, writer)?;
            if owner.scope == OperandScope::Expression
                && next.left_mode() != ContentMode::Verbatim
                && let Some((left, boundary)) =
                    self.same_operator_operand(entry.binary.operator, &owner.prepare(self).content)
            {
                let mut chain = self.binary_chain(left)?;
                let mut head_owner = OperandOwner::new(chain.first.binary.left);
                let operand_context = self.with_head_scope(
                    ExpressionContext::at(ExpressionPosition::BinaryOperand {
                        operator: left.operator,
                        side: OperandSide::Left,
                    })
                    .with_body_opening(opening),
                    &owner.prepare(self).content,
                );
                let head_context = self.format_binary_head_comments(
                    left.left,
                    chain.first,
                    &mut head_owner,
                    operand_context,
                    writer,
                )?;
                chain.first.left_scope = head_owner.scope;
                let head =
                    self.format_binary_head(chain.first, head_context, &mut head_owner, writer)?;
                tail = self
                    .format_binary_continuation(
                        chain,
                        ExpressionContext::at(match layout {
                            BinaryContinuationLayout::ControlCondition => {
                                ExpressionPosition::ControlCondition(
                                    super::ControlCondition::BinaryContinuation,
                                )
                            }
                            BinaryContinuationLayout::Expression => {
                                ExpressionPosition::BinaryOperand {
                                    operator: entry.binary.operator,
                                    side: OperandSide::Right,
                                }
                            }
                        })
                        .with_tail_owner(TailOwner::ParentOperation),
                        head,
                        None,
                        writer,
                    )?
                    .pending;
                next.left_content_end = boundary.map_or_else(
                    || right.left.span(self.ast).end,
                    |boundary| boundary.inner.end,
                );
            } else {
                let mode = if next.left_mode() == ContentMode::Verbatim {
                    next.left_mode()
                } else {
                    mode
                };
                let context = ExpressionContext::at(ExpressionPosition::BinaryOperand {
                    operator: entry.binary.operator,
                    side: OperandSide::Left,
                })
                .with_content_mode(mode)
                .with_body_opening(opening)
                .with_tail_owner(TailOwner::ParentOperation);
                tail = self
                    .format_binary_owned_operand::<true>(&mut owner, context, writer)?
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
        context: BinaryRightContext<'_>,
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
        let (mut owner, inline) = match prepared {
            Some(PreparedLogicalOperand { owner, layout }) => (owner, layout.inline()),
            None => (
                OperandOwner::new(binary.right),
                self.inline_logical_operand(binary.operator, binary.right),
            ),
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
            && (entry.left_scope == OperandScope::Enclosure || !same_kind(binary.left))
            && !BinaryOperatorKind::from_data(owner.data(self), self.ast)
                .is_some_and(|child| child.same_kind(binary.operator));
        let write = |writer: &mut Writer<'ast>| {
            let boundary = self.format_binary_operator(
                entry,
                &mut owner,
                OperandSide::Right,
                inline,
                tail,
                writer,
            )?;
            self.format_binary_right_operand(
                &mut owner,
                binary.operator,
                boundary,
                context.tail_owner,
                context.continuation,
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

    fn format_binary_right_operand(
        &mut self,
        owner: &mut OperandOwner,
        operator: BinaryOperatorKind,
        mut boundary: OperandBoundary<'ast>,
        tail_owner: TailOwner,
        continuation: Option<&mut BinaryContinuation>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let mode = boundary.mode();
        let jsx = matches!(operator, BinaryOperatorKind::Logical(_))
            && mode == ContentMode::Formatted
            && !matches!(boundary, OperandBoundary::Constrained { .. })
            && matches!(
                owner.data(self),
                ExprData::JsxElement(_) | ExprData::JsxFragment(_)
            );
        if jsx
            && let OperandBoundary::Comments { layout, .. } = &mut boundary
            && matches!(
                *layout,
                OperandLayout::IndentedInline {
                    leading_after_operator: true
                }
            )
        {
            // The JSX pair owns the break and indent before its leading comments.
            *layout = OperandLayout::Inline;
        }
        let write_argument = |writer: &mut Writer<'ast>| {
            let opening = boundary.opening();
            Self::format_binary_operand_separator(&boundary, writer);
            // Start before a nested operand can consume the remeasurement.
            if let Some(continuation) = continuation
                && let BinaryContinuation::Covered(end) = *continuation
                && matches!(boundary, OperandBoundary::Constrained { .. })
                && owner.expression.span(self.ast).start >= end
            {
                *continuation =
                    BinaryContinuation::Measuring(writer.begin_group(GroupRequest::Auto, None));
            }
            let mut write = |formatter: &mut Self, writer: &mut Writer<'ast>| {
                formatter.format_binary_operand_comments(&boundary, writer)?;
                let context = ExpressionContext::at(ExpressionPosition::BinaryOperand {
                    operator,
                    side: OperandSide::Right,
                })
                .with_content_mode(mode)
                .with_body_opening(opening)
                .with_tail_owner(tail_owner);
                formatter.format_binary_owned_operand::<true>(owner, context, writer)
            };
            if jsx {
                return writer.group(false, |writer| {
                    writer.if_break("(");
                    writer.indent(|writer| {
                        writer.soft_line();
                        // This pair owns suffixes queued by the operator boundary.
                        writer.line_suffix_boundary();
                        let output = write(self, writer)?;
                        self.format_expression_tail(output.pending, writer)
                    })?;
                    writer.soft_line();
                    writer.if_break(")");
                    Ok(ExpressionOutput::closed(None))
                });
            }
            write(self, writer)
        };
        if boundary.indents() {
            writer.indent(write_argument)
        } else {
            write_argument(writer)
        }
    }

    /// A separate final identifier can keep its covered line in the ordinary
    /// binary layout when the left operand has no covered lines of its own.
    pub(super) fn binary_owns_covered_terminal_operand(
        &self,
        expression: Expr,
        line: Span,
    ) -> bool {
        let Some(binary) = BinaryLike::from_data(self.ast.expr_data(expression), self.ast) else {
            return false;
        };
        if !matches!(
            self.ast.expr_data(binary.right),
            ExprData::IdentifierReference(_)
        ) {
            return false;
        }
        let left = binary.left.span(self.ast);
        let right = binary.right.span(self.ast);
        left.end < line.start
            && line.start <= right.start
            && right.end <= line.end
            && !self.lint_line_intersects(left)
            && self
                .source_comments_in_range(Span::new(left.end, right.start))
                .last()
                .is_some_and(|marker| {
                    self.is_next_line_directive(marker.span)
                        && self.source_line_breaks(marker.span.end, right.start) == 1
                })
    }

    /// Collect the visual continuation gaps owned by the enclosing binary layout.
    /// Keep the source lines unless the covered tail can use that same layout.
    pub(in crate::formatter) fn covered_binary_continuations(
        &self,
        expression: Expr,
        covered_start: u32,
    ) -> Vec<Span> {
        let Some(mut binary) = BinaryLike::from_data(self.ast.expr_data(expression), self.ast)
        else {
            return Vec::new();
        };
        let mut spans = Vec::new();
        let mut covers_tail = false;
        loop {
            let left = binary.left;
            let gap = Span::new(left.span(self.ast).end, binary.right.span(self.ast).start);
            let source = self.source(gap);
            let mut end = source.len();
            let mut comments = self.source_comments_in_range(gap).iter().rev().peekable();
            while let Some(ending) = source[..end].rfind(['\r', '\n']) {
                let after = ending + 1;
                let line_start = gap.start + after as u32;
                let start = ending - usize::from(source[..after].ends_with("\r\n"));
                let line = &source[after..end];
                let trimmed = line.trim_start_matches(is_source_horizontal_whitespace);
                if end == source.len() || !trimmed.is_empty() {
                    let indent = (line.len() - trimmed.len()) as u32;
                    let continuation = Span::new(gap.start + start as u32, line_start + indent);
                    while comments
                        .peek()
                        .is_some_and(|comment| continuation.end <= comment.span.start)
                    {
                        comments.next();
                    }
                    if comments
                        .peek()
                        .is_none_or(|comment| comment.span.end <= continuation.start)
                    {
                        spans.push(continuation);
                        covers_tail |= line_start == covered_start;
                    }
                }
                end = start;
            }
            let Some(next) =
                self.flattenable_binary_left(binary.operator, left, self.ast.expr_data(left))
            else {
                break;
            };
            binary = next;
        }
        if covers_tail {
            spans.reverse();
            spans
        } else {
            Vec::new()
        }
    }

    fn format_binary_operator(
        &mut self,
        entry: ChainParent,
        owner: &mut OperandOwner,
        side: OperandSide,
        inline: bool,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<OperandBoundary<'ast>, FormatError> {
        let right = owner.expression;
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
        // The last token still belongs to the covered line when its end is exclusive.
        let left_token = left_end.saturating_sub(1);
        let source_placement = entry.suppression.is_some()
            || self.lint_gap_is_covered(left_token, right_start)
            || self
                .coverage_lines
                .retains_gap(Span::new(left_token, right_start));
        if source_placement
            || self.diagnostic_line_is_sensitive(left_end)
            || self.diagnostic_line_is_sensitive(right_start)
            || source_comments
                .iter()
                .any(|&comment| self.comment_is_diagnostic_directive(comment))
        {
            let local_line_breaks = source_placement && entry.suppression.is_none();
            let operator_span = entry.suppression.map(|source| source.operator).or_else(|| {
                let start = self.find_token(boundary, source_comments, operator)?;
                Some(Span::new(start, start + operator.len() as u32))
            });
            let Some(operator_span) = operator_span else {
                return Err(FormatError::unsupported(
                    "binary operator boundary",
                    None,
                    boundary,
                ));
            };
            let operator_start = operator_span.start;
            let operator_end = operator_span.end;
            let mode = entry.suppression.map_or_else(
                || {
                    let split = source_comments
                        .partition_point(|comment| comment.span.end <= operator_start);
                    self.content_mode(&source_comments[split..])
                },
                |source| source.right_mode,
            );
            self.comments.claim(comments)?;
            let split = comments.partition_point(|comment| comment.span.end <= operator_start);
            let (before, after) = comments.split_at(split);
            self.format_comment_run(before, CommentRunLayout::SourceAfter(left_end), writer)?;
            let previous = before.last().map_or(left_end, |comment| comment.span.end);
            let separator = if source_placement {
                self.binary_source_separator(previous, operator_start, local_line_breaks)
            } else {
                OperandSeparator::Layout(self.line_constraint_after_comments(
                    before,
                    left_end,
                    operator_start,
                ))
            };
            let leading_operator = !inline && leading;
            separator.write(writer, |writer| {
                if leading_operator {
                    writer.line();
                } else {
                    writer.space();
                }
            });
            writer.text(operator);
            self.format_comment_run(after, CommentRunLayout::SourceAfter(operator_end), writer)?;
            let previous = after
                .last()
                .map_or(operator_end, |comment| comment.span.end);
            let separator = if source_placement {
                self.binary_source_separator(previous, right_start, local_line_breaks)
            } else if after
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Block)
            {
                OperandSeparator::Layout(self.comment_gap_constraint(previous, right_start))
            } else {
                OperandSeparator::Layout(self.line_constraint_after_comments(
                    after,
                    operator_end,
                    right_start,
                ))
            };
            return Ok(OperandBoundary::Constrained {
                separator,
                inline: inline || leading_operator,
                mode,
            });
        }
        let comparison_gap = self.comparison_list_operator_gap(entry.binary);
        let break_before = !inline
            && (leading || matches!(comparison_gap, Some(ComparisonOperatorGap::BreakBefore)));
        if source_comments.is_empty() {
            if break_before {
                writer.line();
                writer.text(operator);
                return Ok(OperandBoundary::Inline);
            }
            writer.space();
            writer.text(operator);
            return Ok(if inline {
                OperandBoundary::Inline
            } else {
                OperandBoundary::Break
            });
        }
        let Some(operator_start) = self.find_token(boundary, source_comments, operator) else {
            return Err(FormatError::unsupported(
                "binary operator boundary",
                None,
                boundary,
            ));
        };
        let split = source_comments.partition_point(|comment| comment.span.end <= operator_start);
        let after = &source_comments[split..];
        let mode = self.content_mode(after);
        if self.has_type_casts && !after.is_empty() && mode == ContentMode::Formatted {
            let prepared = owner.prepare(self);
            let binding = self.expression_head_binding(after, right);
            let binding = prepared
                .content
                .parentheses
                .map_or(binding, |removed| binding.combine(removed.head.binding));
            prepared.enclosure = self.generated_enclosure_owner(
                right,
                prepared.content.data,
                after,
                right_start,
                binding,
                ExpressionContext::at(ExpressionPosition::BinaryOperand {
                    operator: entry.binary.operator,
                    side,
                })
                .with_content_mode(mode),
            );
            owner.scope = if prepared.enclosure.is_some() {
                OperandScope::Enclosure
            } else {
                OperandScope::Expression
            };
        }
        // A real source target or resolved emitted owner keeps this exterior run
        // next to the operand's opener instead of before the operator.
        let trailing_limit = if split < source_comments.len()
            && (owner.scope == OperandScope::Enclosure || self.source_cast_head(right).is_some())
        {
            split
        } else {
            source_comments.len()
        };
        // An own-line comment leading the right operand precedes a leading
        // operator. Keep the same split when the input already uses this layout.
        if break_before
            && leading
            && mode == ContentMode::Formatted
            && trailing_limit == source_comments.len()
            && let Some(first) = source_comments
                .iter()
                .position(|comment| self.source_position_starts_line(comment.span.start))
            && let Some(last) = source_comments.last()
            && self.source_line_breaks(last.span.end, right_start) != 0
            && source_comments
                .iter()
                .all(|&comment| self.comment_roles(comment).is_empty())
        {
            let (trailing, leading) = source_comments.split_at(first);
            let trailing = self.comments.pending_suffix(trailing);
            let leading = self.comments.pending_suffix(leading);
            self.comments.claim(comments)?;
            self.format_comment_run(trailing, CommentRunLayout::SourceAfter(left_end), writer)?;
            writer.space();
            writer.hard_line();
            self.format_comment_run(leading, CommentRunLayout::Source, writer)?;
            writer.hard_line();
            writer.text(operator);
            return Ok(OperandBoundary::Inline);
        }
        let before_operator = &source_comments[..split];
        let retains_operator_gap = matches!(
            comparison_gap,
            Some(ComparisonOperatorGap::RetainCommentBoundary)
        ) || before_operator
            .iter()
            .position(|comment| comment.kind == CommentKind::Line)
            .is_some_and(|line| {
                source_comments
                    .get(line + 1)
                    .is_some_and(|next| next.span.end <= right.span(self.ast).start)
                    || self.comment_run_has_own_line_tail(before_operator, left_end)
            });
        let trailing_count = if retains_operator_gap {
            split
        } else {
            let mut trailing_count = 0;
            let mut previous_end = left_end;
            let mut previous_is_line = false;
            for (index, comment) in source_comments[..trailing_limit].iter().enumerate() {
                let is_line = comment.kind == CommentKind::Line;
                let breaks = if previous_is_line || is_line {
                    self.source_line_breaks(previous_end, comment.span.start)
                } else {
                    self.line_breaks(previous_end, comment.span.start)
                };
                if breaks != 0 {
                    break;
                }
                previous_end = comment.span.end;
                previous_is_line = is_line;
                if index < split
                    || is_line
                    || self.line_breaks(
                        comment.span.end,
                        source_comments
                            .get(index + 1)
                            .map_or(right_start, |next| next.span.start),
                    ) != 0
                {
                    trailing_count = index + 1;
                }
            }
            trailing_count
        };
        let (source_trailing, source_leading) = source_comments.split_at(trailing_count);
        let (source_before, source_after) =
            source_leading.split_at(split.saturating_sub(trailing_count));
        let layout = if !inline && !break_before {
            OperandLayout::Break
        } else if self.leading_comments_break(source_before, operator_start)
            || self.leading_comments_break(source_after, right_start)
        {
            OperandLayout::IndentedInline {
                leading_after_operator: source_before.is_empty() && !retains_operator_gap,
            }
        } else {
            OperandLayout::Inline
        };
        let trailing = self.comments.pending_suffix(source_trailing);
        let before = self.comments.pending_suffix(source_before);
        let after = self.comments.pending_suffix(source_after);
        self.comments.claim(comments)?;
        let trailing_layout = if retains_operator_gap {
            CommentRunLayout::SourceLineTail(left_end)
        } else {
            CommentRunLayout::SourceAfter(left_end)
        };
        self.format_comment_run(trailing, trailing_layout, writer)?;
        if let Some(&last) = trailing.last().filter(|_| retains_operator_gap) {
            self.comment_gap_after(last, operator_start, writer);
        } else if break_before {
            writer.line();
        } else {
            writer.space();
        }
        writer.text(operator);
        Ok(OperandBoundary::Comments {
            before,
            after,
            operator_start,
            right_start,
            layout,
            mode,
            opening: if matches!(layout, OperandLayout::Inline)
                && !retains_operator_gap
                && trailing
                    .last()
                    .is_some_and(|comment| comment.kind == CommentKind::Line)
                && before
                    .iter()
                    .chain(after)
                    .all(|comment| self.line_breaks(comment.span.start, comment.span.end) == 0)
            {
                BodyOpening::AfterOperatorLine
            } else {
                BodyOpening::Plain
            },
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
        let Some(pair) = right.as_parenthesized_expression(self.ast) else {
            return outer_start;
        };
        let position = ExpressionPosition::BinaryOperand {
            operator: entry.binary.operator,
            side,
        };
        if entry.suppression.is_some()
            || self.has_lint_line_directives()
                && self.binary_operand_keeps_covered_opener(pair, ExpressionContext::at(position))
        {
            // Interior comments belong to the retained pair.
            return outer_start;
        }
        let content = &owner.prepare(self).content;
        if self.operand_keeps_opening(content, position) {
            outer_start
        } else {
            content.expression.span(self.ast).start
        }
    }

    fn leading_comments_break(&self, comments: &[Comment], next_start: u32) -> bool {
        let mut comments = comments.iter().peekable();
        while let Some(comment) = comments.next() {
            let following = comments.peek().map_or(next_start, |next| next.span.start);
            if comment.kind == CommentKind::Line
                || self.line_breaks(comment.span.end, following) != 0
            {
                return true;
            }
        }
        false
    }

    fn format_binary_operand_boundary(
        &self,
        boundary: &OperandBoundary<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ContentMode, FormatError> {
        Self::format_binary_operand_separator(boundary, writer);
        self.format_binary_operand_comments(boundary, writer)?;
        Ok(boundary.mode())
    }

    fn format_binary_operand_separator(
        boundary: &OperandBoundary<'ast>,
        writer: &mut Writer<'ast>,
    ) {
        match boundary {
            OperandBoundary::Constrained {
                separator, inline, ..
            } => {
                separator.write(writer, |writer| {
                    if *inline {
                        writer.space();
                    } else {
                        writer.line();
                    }
                });
            }
            OperandBoundary::Inline => writer.space(),
            OperandBoundary::Break => writer.line(),
            OperandBoundary::Comments { layout, .. } => match layout {
                OperandLayout::Inline => writer.space(),
                OperandLayout::Break | OperandLayout::IndentedInline { .. } => writer.line(),
            },
        }
    }

    fn binary_source_separator(&self, start: u32, end: u32, local: bool) -> OperandSeparator {
        let constraint = self.source_line_constraint(start, end);
        if local && let LineConstraint::NewLine(count) = constraint {
            let lines = self
                .coverage_lines
                .counted_blank_lines(self.ast.source(), Span::new(start, end))
                .unwrap_or(usize::from(count));
            return OperandSeparator::LocalLines(lines);
        }
        OperandSeparator::Layout(constraint)
    }

    fn format_binary_operand_comments(
        &self,
        boundary: &OperandBoundary<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let OperandBoundary::Comments {
            before,
            after,
            operator_start,
            right_start,
            ..
        } = *boundary
        else {
            return Ok(());
        };
        self.format_comment_run(before, CommentRunLayout::Source, writer)?;
        if let Some(last) = before.last() {
            self.comment_gap_after(*last, operator_start, writer);
        }
        if self.parenthesis_has_type_cast(right_start) {
            self.format_comment_run(after, CommentRunLayout::Leading(right_start), writer)?;
        } else {
            self.format_comment_run(after, CommentRunLayout::Source, writer)?;
            if let Some(last) = after.last() {
                self.comment_gap_after(*last, right_start, writer);
            }
        }
        Ok(())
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
