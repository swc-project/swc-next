//! TypeScript relational syntax across runtime comma lists.

use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrowFunctionBodyData, BinaryExpression, BinaryOperator,
    CallExpression, CommentKind, Expr, ExprData, GetSpan, MemberExpression, NewExpression,
    PropertyKeyData, Span, UnaryOperator,
};

use swc_next_ecma_parser::{TokenReader, TokenTag};

use super::binary::{BinaryLike, BinaryOperatorKind, OperandSide};
use super::{ExpressionContext, ExpressionHeadStep, ExpressionPosition, Formatter};
use crate::formatter::array_slots::array_slots;
use crate::formatter::comments::CommentBinding;
use crate::formatter::suppression::{ContentMode, ListPredecessor};

#[derive(Default)]
pub(in crate::formatter) struct ComparisonList {
    operators: Vec<(u32, ComparisonOperatorGap)>,
    parentheses: Vec<u32>,
}

#[derive(Clone, Copy)]
pub(super) enum ComparisonOperatorGap {
    BreakBefore,
    RetainCommentBoundary,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ComparisonTypePosition {
    ListItem,
    Operand,
    Query,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn with_comparison_list<T>(
        &mut self,
        items: impl Iterator<Item = Option<Argument>>,
        end: u32,
        format: impl FnOnce(&mut Self) -> T,
    ) -> T {
        if !self.ast.is_ts() {
            return format(self);
        }
        let list = self.prepare_comparison_list(items, end);
        if list.operators.is_empty() {
            return format(self);
        }
        self.comparison_lists.push(list);
        let result = format(self);
        self.comparison_lists.pop();
        result
    }

    // A closing angle can complete speculative type arguments across commas.
    // Keep the RHS on the operator's line whenever this is only a layout choice.
    fn prepare_comparison_list(
        &self,
        items: impl Iterator<Item = Option<Argument>>,
        end: u32,
    ) -> ComparisonList {
        let ast = self.ast;
        let mut list = ComparisonList::default();
        let mut opening: Option<BinaryExpression> = None;
        let mut angles = 0;
        let mut previous = None;
        // TypeScript can recover an array hole as a missing type argument.
        // The next real element still determines suppression and can close the list.
        let mut items = array_slots(items).peekable();
        while let Some(slot) = items.next() {
            let Some(ArgumentData::Expr(item)) =
                slot.value.map(|argument| ast.argument_data(argument))
            else {
                opening = None;
                angles = 0;
                continue;
            };
            let following = items.peek();
            let mode = match (opening, previous) {
                (Some(_), Some(previous)) => self.list_item_mode(
                    item.span(ast),
                    ListPredecessor::Item(previous),
                    following
                        .and_then(|slot| slot.value)
                        .map(|node| node.span(ast)),
                    end,
                ),
                _ => ContentMode::Formatted,
            };
            if let Some(less) = opening
                && let Some((greater, mode)) = self.closing_list_comparison(item, mode)
                && greater.operator(ast).as_str().len() <= angles
            {
                if self.comparison_requires_fence(greater, mode) {
                    list.parentheses.push(less.right(ast).span(ast).start);
                    list.operators.push((
                        greater.right(ast).span(ast).start,
                        ComparisonOperatorGap::RetainCommentBoundary,
                    ));
                } else if greater.operator(ast) == BinaryOperator::GreaterThan {
                    list.operators.push((
                        greater.right(ast).span(ast).start,
                        ComparisonOperatorGap::BreakBefore,
                    ));
                }
                opening = None;
                angles = 0;
            }
            if following.is_none() {
                break;
            }
            previous = Some(item.span(ast));
            if let Some(less) = self.opening_list_comparison(item, mode) {
                angles += self.comparison_open_angles(less);
                opening = Some(less);
            } else if opening.is_some()
                && !self.comparison_type_spelling(item, mode, ComparisonTypePosition::ListItem)
            {
                opening = None;
                angles = 0;
            }
        }
        list.operators.sort_unstable_by_key(|entry| entry.0);
        list.parentheses.sort_unstable();
        list
    }

    fn opening_list_comparison(
        &self,
        mut expression: Expr,
        mode: ContentMode,
    ) -> Option<BinaryExpression> {
        let ast = self.ast;
        let mut position = ExpressionPosition::Nested;
        loop {
            let data = self.expression_data_for_position(expression, position);
            if position != ExpressionPosition::Nested
                && self.expression_needs_parentheses(data, position, ContentMode::Formatted)
                    == Some(true)
            {
                return None;
            }
            if let Some(node) = self.comparison_at_list_edge(
                data,
                OperandSide::Right,
                mode,
                ComparisonTypePosition::ListItem,
            ) {
                return Some(node);
            }
            (expression, position) = match data {
                ExprData::ArrowFunctionExpression(node) => {
                    let ArrowFunctionBodyData::Expr(body) =
                        ast.arrow_function_body_data(node.body(ast))
                    else {
                        return None;
                    };
                    (body, ExpressionPosition::ArrowBody)
                }
                ExprData::AssignmentExpression(node) => {
                    (node.right(ast), ExpressionPosition::Nested)
                }
                ExprData::ConditionalExpression(node) => (
                    node.alternate(ast),
                    ExpressionPosition::ConditionalAlternate,
                ),
                _ => {
                    let binary = BinaryLike::from_data(data, ast)?;
                    (
                        binary.right,
                        ExpressionPosition::BinaryOperand {
                            operator: binary.operator,
                            side: OperandSide::Right,
                        },
                    )
                }
            };
        }
    }

    fn comparison_at_list_edge(
        &self,
        data: ExprData,
        side: OperandSide,
        mode: ContentMode,
        position: ComparisonTypePosition,
    ) -> Option<BinaryExpression> {
        let ExprData::BinaryExpression(node) = data else {
            return None;
        };
        let ast = self.ast;
        let operand = match side {
            OperandSide::Left if comparison_closing_operator(node.operator(ast)) => node.left(ast),
            OperandSide::Right if node.operator(ast) == BinaryOperator::LessThan => node.right(ast),
            _ => return None,
        };
        self.comparison_type_spelling(operand, mode, position)
            .then_some(node)
    }

    fn closing_list_comparison(
        &self,
        mut expression: Expr,
        mut mode: ContentMode,
    ) -> Option<(BinaryExpression, ContentMode)> {
        let mut position = ComparisonTypePosition::ListItem;
        let mut following = Vec::new();
        loop {
            if let Some((binary, head_mode, head_position)) =
                self.closing_comparison_head(expression, mode, position)
            {
                if !comparison_type_operator(binary.operator(self.ast)) {
                    return Some((binary, head_mode));
                }
                // Both arms of a union or intersection can be speculative types.
                // A wrapper may expose a closing angle but end the type before the next arm.
                if !following.is_empty()
                    && !self.comparison_type_spelling(expression, mode, position)
                {
                    following.clear();
                }
                let (left_mode, right_mode) =
                    if head_mode == ContentMode::Formatted && self.has_suppression {
                        self.binary_operand_modes(BinaryLike::from_data(
                            ExprData::BinaryExpression(binary),
                            self.ast,
                        )?)
                        .ok()?
                    } else {
                        (head_mode, head_mode)
                    };
                following.push((binary.right(self.ast), right_mode));
                expression = binary.left(self.ast);
                mode = left_mode;
                position = head_position;
            } else {
                if following.is_empty()
                    || !self.comparison_type_spelling(expression, mode, position)
                {
                    return None;
                }
                (expression, mode) = following.pop()?;
                position = ComparisonTypePosition::Operand;
            }
        }
    }

    // An opening parenthesis can start a parenthesized type. Even a pair generated
    // for an assertion's operand can expose its closing angle to TypeScript lookahead.
    fn closing_comparison_head(
        &self,
        mut expression: Expr,
        mode: ContentMode,
        mut position: ComparisonTypePosition,
    ) -> Option<(BinaryExpression, ContentMode, ComparisonTypePosition)> {
        let ast = self.ast;
        let mut context = ExpressionContext::at(ExpressionPosition::Nested).with_content_mode(mode);
        loop {
            let mut data = ast.expr_data(expression);
            if context.is_verbatim() {
                data = self.source_chain_head(data);
            }
            let mode = context.content_mode;
            if let Some(node) =
                self.comparison_at_list_edge(data, OperandSide::Left, mode, position)
            {
                return Some((node, mode, position));
            }
            if let ExprData::BinaryExpression(node) = data
                && comparison_type_operator(node.operator(ast))
            {
                return Some((node, mode, position));
            }
            if let Some(binary) = BinaryLike::from_data(data, ast) {
                expression = binary.left;
                context.position = ExpressionPosition::BinaryOperand {
                    operator: binary.operator,
                    side: OperandSide::Left,
                };
                if self.has_suppression && !context.is_verbatim() {
                    context.content_mode = self.binary_operand_modes(binary).ok()?.0;
                }
                continue;
            }
            match data {
                ExprData::ParenthesizedExpression(pair) => {
                    (expression, context.content_mode) =
                        self.source_parentheses_operand(pair, context);
                }
                ExprData::ArrowFunctionExpression(node) => {
                    let ArrowFunctionBodyData::Expr(body) =
                        ast.arrow_function_body_data(node.body(ast))
                    else {
                        return None;
                    };
                    expression = body;
                    position = ComparisonTypePosition::Operand;
                    context.position = ExpressionPosition::ArrowBody;
                }
                ExprData::ConditionalExpression(node) => {
                    if self.has_suppression && !context.is_verbatim() {
                        (expression, context) = self
                            .conditional_statement_head_operand(node, context)
                            .ok()?;
                    } else {
                        expression = node.test(ast);
                        context.position = ExpressionPosition::ConditionalTest;
                    }
                }
                _ if context.is_verbatim() => return None,
                _ => match self.expression_head_step(data, context).ok()? {
                    ExpressionHeadStep::Operand(child, next) => {
                        (expression, context) = (child, next)
                    }
                    ExpressionHeadStep::Verbatim(owner) => {
                        expression = owner;
                        context.content_mode = ContentMode::Verbatim;
                    }
                    ExpressionHeadStep::Leaf => return None,
                },
            }
        }
    }

    fn comparison_open_angles(&self, mut expression: BinaryExpression) -> usize {
        let mut angles = 1;
        while let ExprData::BinaryExpression(left) = self.expression_data(expression.left(self.ast))
            && left.operator(self.ast) == BinaryOperator::LessThan
            && self.comparison_type_spelling(
                left.right(self.ast),
                ContentMode::Formatted,
                ComparisonTypePosition::ListItem,
            )
        {
            angles += 1;
            expression = left;
        }
        angles
    }

    // Recognize expression spellings that can also occupy a type argument.
    // Ordinary calls and arithmetic already rule out a speculative type list.
    fn comparison_type_spelling(
        &self,
        mut expression: Expr,
        mode: ContentMode,
        mut position: ComparisonTypePosition,
    ) -> bool {
        let ast = self.ast;
        loop {
            let type_query = position == ComparisonTypePosition::Query;
            match self.expression_data(expression) {
                ExprData::IdentifierReference(_)
                | ExprData::ThisExpression(_)
                | ExprData::BooleanLiteral(_)
                | ExprData::NullLiteral(_)
                | ExprData::ArrayExpression(_)
                | ExprData::TsInstantiationExpression(_) => return true,
                // A type list cannot begin an item with `super`. TypeScript can
                // still consume it where an operator already requires a type.
                ExprData::Super(_) => return position != ComparisonTypePosition::ListItem,
                ExprData::NumericLiteral(_)
                | ExprData::BigIntLiteral(_)
                | ExprData::StringLiteral(_)
                | ExprData::TemplateLiteral(_)
                | ExprData::ObjectExpression(_) => return !type_query,
                ExprData::BinaryExpression(binary)
                    if !type_query && comparison_type_operator(binary.operator(ast)) =>
                {
                    expression = binary.left(ast);
                }
                ExprData::CallExpression(call) if !type_query => {
                    return self.comparison_type_operator_call(call);
                }
                ExprData::MemberExpression(member)
                    if self.comparison_type_access(member, type_query, mode) =>
                {
                    expression = member.object(ast);
                }
                ExprData::ImportExpression(import) => {
                    position = ComparisonTypePosition::Operand;
                    expression = import.source(ast);
                }
                // TypeScript also reads JSDoc non-null types in speculative type arguments.
                ExprData::TsNonNullExpression(node) => expression = node.expression(ast),
                ExprData::ArrowFunctionExpression(arrow) if !type_query => {
                    let ArrowFunctionBodyData::Expr(body) =
                        ast.arrow_function_body_data(arrow.body(ast))
                    else {
                        return false;
                    };
                    position = ComparisonTypePosition::Operand;
                    expression = body;
                }
                ExprData::UnaryExpression(unary) if !type_query => {
                    expression = unary.argument(ast);
                    match unary.operator(ast) {
                        UnaryOperator::Typeof => position = ComparisonTypePosition::Query,
                        UnaryOperator::LogicalNot => position = ComparisonTypePosition::Operand,
                        UnaryOperator::Negate => {
                            return matches!(
                                self.expression_data(expression),
                                ExprData::NumericLiteral(_) | ExprData::BigIntLiteral(_)
                            );
                        }
                        _ => return false,
                    }
                }
                _ => return false,
            }
        }
    }

    fn comparison_type_operator_call(&self, call: CallExpression) -> bool {
        let ast = self.ast;
        let ExprData::IdentifierReference(operator) = self.expression_data(call.callee(ast)) else {
            return false;
        };
        let arguments = call.arguments(ast);
        matches!(
            ast.get_utf8(operator.name(ast)),
            "keyof" | "readonly" | "unique"
        ) && !call.optional(ast)
            && call.type_arguments(ast).is_none()
            && arguments.len() <= 1
            && arguments.first().is_none_or(|id| {
                matches!(
                    ast.argument_data(ast.get_node_in_sub_range(id)),
                    ArgumentData::Expr(_)
                )
            })
    }

    fn comparison_type_access(
        &self,
        member: MemberExpression,
        type_query: bool,
        mode: ContentMode,
    ) -> bool {
        let ast = self.ast;
        if member.optional(ast) {
            return false;
        }
        if member.computed(ast) {
            let PropertyKeyData::Expr(index) = ast.property_key_data(member.property(ast)) else {
                return false;
            };
            return match self.expression_data(index) {
                ExprData::CallExpression(call) => self.comparison_type_operator_call(call),
                ExprData::NewExpression(constructor) => {
                    let key_mode = if mode == ContentMode::Formatted && self.has_suppression {
                        self.source_member(member)
                            .map_or(mode, |member| member.key_mode())
                    } else {
                        mode
                    };
                    self.comparison_constructor_index(constructor, key_mode)
                }
                ExprData::ChainExpression(_) => false,
                _ => true,
            };
        }
        // A dot continues a qualified name, before any type-level suffix.
        match self.expression_data(member.object(ast)) {
            ExprData::MemberExpression(prefix) => !prefix.computed(ast),
            ExprData::TsNonNullExpression(_) => false,
            ExprData::ThisExpression(_) => type_query,
            _ => true,
        }
    }

    fn comparison_constructor_index(&self, constructor: NewExpression, mode: ContentMode) -> bool {
        let ast = self.ast;
        let callee = constructor.callee(ast);
        // A copied bare constructor lacks the argument list that formatting would add.
        if mode == ContentMode::Verbatim && !self.new_has_source_arguments(constructor) {
            return true;
        }
        let callee_data = self.expression_data(callee);
        // A parameter name cannot be followed by a call opener or a property dot.
        match callee_data {
            ExprData::CallExpression(call)
                if call.type_arguments(ast).is_none()
                    && call.callee(ast).as_identifier_reference(ast).is_some() =>
            {
                return false;
            }
            ExprData::MemberExpression(member)
                if !member.computed(ast)
                    && member.object(ast).as_identifier_reference(ast).is_some() =>
            {
                return false;
            }
            _ => {}
        }
        let callee_mode =
            if mode == ContentMode::Formatted && self.has_suppression_in(constructor.span(ast)) {
                self.source_constructor(constructor)
                    .map_or(ContentMode::Verbatim, |source| source.callee_mode)
            } else {
                mode
            };
        // TypeScript can read a parenthesized callee as a constructor type's parameters,
        // even when an argument list follows it.
        if callee_mode == ContentMode::Verbatim {
            return self.source(callee.span(ast)).starts_with('(');
        }
        let context = ExpressionContext::at(ExpressionPosition::NewCallee);
        self.expression_is_parenthesized(callee_data, context)
            || callee.as_parenthesized_expression(ast).is_some_and(|pair| {
                self.source_parentheses_head_operand(pair, context)
                    .is_none()
            })
    }

    pub(in crate::formatter) fn comparison_requires_fence(
        &self,
        greater: BinaryExpression,
        mode: ContentMode,
    ) -> bool {
        let ast = self.ast;
        let left = greater.left(ast).span(ast);
        let right = greater.right(ast);
        let can_follow = match mode {
            ContentMode::Verbatim => self.copied_comparison_rhs_can_follow_type_arguments(right),
            ContentMode::Formatted => {
                self.comparison_rhs_can_follow_type_arguments(greater.operator(ast), right)
            }
        };
        if can_follow {
            return true;
        }
        let right_span = right.span(ast);
        let comments = self.source_comments_in_range(Span::new(left.start, right_span.start));
        if comments.is_empty()
            && (mode == ContentMode::Formatted
                || self.source_line_breaks(left.end, right_span.start) == 0)
        {
            return false;
        }
        // Only inline, unbound block comments can move with the optional break.
        // The existing binary printer owns protected and line-dependent gaps.
        let gap = Span::new(left.end, right_span.start);
        let token = greater.operator(ast).as_str();
        let Some(operator) = self.find_token(gap, comments, token) else {
            return true;
        };
        comments
            .first()
            .is_some_and(|comment| comment.span.start <= operator)
            || comments
                .iter()
                .any(|comment| comment.kind != CommentKind::Block)
            || self.source_line_breaks(operator + token.len() as u32, gap.end) != 0
            || !matches!(
                self.comment_binding(comments, gap, Some(right_span)),
                CommentBinding::Unbound
            )
    }

    // A copied comparison retains its RHS opening even when formatting that operand
    // directly would release parentheses. Its first token can also belong to a chain.
    fn copied_comparison_rhs_can_follow_type_arguments(&self, expression: Expr) -> bool {
        let source = self.source(expression.span(self.ast));
        match source.as_bytes() {
            [b'(' | b'/' | b'`', ..] => true,
            [b'a' | b's' | b'\\', ..] => {
                TokenReader::new(self.ast.allocator(), source, self.ast.source_type())
                    .read(0)
                    .is_some_and(|token| matches!(token.tag(), TokenTag::As | TokenTag::Satisfies))
            }
            _ => false,
        }
    }

    fn comparison_head_comments_require_fence(&self, start: u32, child: Expr) -> bool {
        let target = child.span(self.ast);
        let gap = Span::new(start, target.start);
        let comments = self.source_comments_in_range(gap);
        !comments.is_empty()
            && (comments.iter().any(|comment| {
                comment.kind == CommentKind::Line
                    || self.source_line_breaks(comment.span.start, gap.end) != 0
            }) || !matches!(
                self.comment_binding(comments, gap, Some(target)),
                CommentBinding::Unbound
            ))
    }

    // Even inline, these heads can follow a completed expression type list.
    fn comparison_rhs_can_follow_type_arguments(
        &self,
        operator: BinaryOperator,
        mut expression: Expr,
    ) -> bool {
        let mut context = ExpressionContext::at(ExpressionPosition::BinaryOperand {
            operator: BinaryOperatorKind::Binary(operator),
            side: OperandSide::Right,
        });
        let head = loop {
            let data = self.ast.expr_data(expression);
            let (child, next) = if let ExprData::ParenthesizedExpression(pair) = data {
                let Some((inner, mode)) = self.source_parentheses_head_operand(pair, context)
                else {
                    return true;
                };
                (inner, context.with_content_mode(mode))
            } else {
                if self.expression_is_parenthesized(data, context) {
                    return true;
                }
                // A copied owner is terminal, including when a parent selected it.
                let step = match context.content_mode {
                    ContentMode::Verbatim => Ok(ExpressionHeadStep::Verbatim(expression)),
                    ContentMode::Formatted => self.printed_operand_head_step(data, context),
                };
                match step {
                    Ok(ExpressionHeadStep::Operand(child, next)) => (child, next),
                    Ok(ExpressionHeadStep::Verbatim(owner)) => {
                        return self.copied_comparison_rhs_can_follow_type_arguments(owner);
                    }
                    Ok(ExpressionHeadStep::Leaf) => break data,
                    Err(_) => return true,
                }
            };
            let start = expression.span(self.ast).start;
            if start < child.span(self.ast).start
                && self.comparison_head_comments_require_fence(start, child)
            {
                return true;
            }
            expression = child;
            context = next;
        };
        match head {
            ExprData::TemplateLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::ParenthesizedExpression(_) => true,
            ExprData::IdentifierReference(node) => {
                matches!(self.ast.get_utf8(node.name(self.ast)), "as" | "satisfies")
            }
            _ => false,
        }
    }

    pub(super) fn comparison_list_parentheses(&self, data: ExprData) -> bool {
        if self.comparison_lists.is_empty() {
            return false;
        }
        let ExprData::BinaryExpression(node) = data else {
            return false;
        };
        if node.operator(self.ast) != BinaryOperator::LessThan {
            return false;
        }
        let start = node.right(self.ast).span(self.ast).start;
        self.comparison_lists
            .iter()
            .rev()
            .any(|list| list.parentheses.binary_search(&start).is_ok())
    }

    pub(super) fn comparison_list_operator_gap(
        &self,
        binary: BinaryLike,
    ) -> Option<ComparisonOperatorGap> {
        if self.comparison_lists.is_empty()
            || !matches!(binary.operator, BinaryOperatorKind::Binary(operator)
                if comparison_closing_operator(operator))
        {
            return None;
        }
        let start = binary.right.span(self.ast).start;
        self.comparison_lists.iter().rev().find_map(|list| {
            let index = list
                .operators
                .binary_search_by_key(&start, |entry| entry.0)
                .ok()?;
            Some(list.operators[index].1)
        })
    }
}

fn comparison_type_operator(operator: BinaryOperator) -> bool {
    matches!(
        operator,
        BinaryOperator::BitwiseAnd | BinaryOperator::BitwiseOr
    )
}

fn comparison_closing_operator(operator: BinaryOperator) -> bool {
    matches!(
        operator,
        BinaryOperator::GreaterThan
            | BinaryOperator::RightShift
            | BinaryOperator::UnsignedRightShift
    )
}
