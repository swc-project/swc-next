//! Rewrites `if` statements and conditional expressions (`conditionals`).
//!
//! Converts expression/return `if` statements into logical or ternary
//! expressions, merges nested `if` tests, and simplifies ternary branches.
//!
//! ```js
//! // Before
//! if (a) b();
//! if (a) return b; else return c;
//! const x = !a ? b : c;
//!
//! // After
//! a && b();
//! return a ? b : c;
//! const x = a ? c : b;
//! ```

use swc_next_allocator::wtf8::Wtf8;
use swc_next_ecma_ast::{
    AssignmentOperator, AssignmentTarget, AssignmentTargetData, Ast, ConditionalExpression, Expr,
    ExprData, GetSpan, LogicalOperator, MemberExpression, NodeId, PropertyKey, PropertyKeyData,
    SimpleAssignmentTargetData, Span, Stmt, StmtData, SubRange, UnaryOperator,
};

use super::{
    Compressor,
    booleans::{
        Branches, Context, expression_length, guard, negate, negate_in, negation_cost_in,
        negation_shortens, parenthesized_in, same_read, test_parenthesized, to_boolean,
    },
    effects::may_have_side_effects,
    equiv, statements, undefined,
    value::{Value, skip_parentheses},
};

impl Compressor {
    /// Rewrites an `if` statement whose branches are expressions or
    /// returns as an expression statement or a `return` statement, and
    /// shortens the others in place.
    ///
    /// `if (a) b();` becomes `a && b();`, `if (a) b(); else c();` becomes
    /// `a ? b() : c();`, and `if (a) return b; else return c;` becomes
    /// `return a ? b : c;`. Nested `if` statements without `else` join
    /// their tests, and an empty branch is removed.
    pub(super) fn compress_if(&self, ast: &mut Ast<'_>, node: Stmt) -> Option<Stmt> {
        let StmtData::IfStatement(statement) = ast.stmt_data(node) else {
            return None;
        };
        let span = node.span(ast);
        let mut test = statement.test(ast);
        let mut consequent = statement.consequent(ast);
        let mut alternate = statement
            .alternate(ast)
            .filter(|alternate| !is_empty(ast, *alternate));
        if is_empty(ast, consequent) {
            let Some(kept) = alternate.take() else {
                return Some(ast.stmt_expression_statement(span, test));
            };
            if let StmtData::ExpressionStatement(kept) = ast.stmt_data(kept) {
                let expression = guard(ast, span, test, kept.expression(ast), false);
                let expression = self.shorten_guard(ast, expression);
                return Some(ast.stmt_expression_statement(span, expression));
            }
            test = negate(ast, test, true);
            consequent = kept;
        }
        if let Some(kept) = alternate
            && negation_shortens(ast, test)
            && !statements::ends_in_open_if(ast, kept)
        {
            test = negate(ast, test, true);
            // A block kept around an `if` without `else` is not needed in
            // the alternate. With `blocks` off, the block stays.
            alternate = Some(if self.options.blocks {
                statements::unwrap_block(ast, consequent)
            } else {
                consequent
            });
            consequent = kept;
        }
        if alternate.is_none() {
            while let StmtData::IfStatement(inner) = ast.stmt_data(consequent)
                && inner.alternate(ast).is_none()
            {
                let inner_test = inner.test(ast);
                test = chain(ast, span, test, inner_test, LogicalOperator::And);
                consequent = inner.consequent(ast);
            }
        }
        match (
            ast.stmt_data(consequent),
            alternate.map(|kept| ast.stmt_data(kept)),
        ) {
            (StmtData::ExpressionStatement(kept), None) => {
                let expression = guard(ast, span, test, kept.expression(ast), true);
                let expression = self.shorten_guard(ast, expression);
                return Some(ast.stmt_expression_statement(span, expression));
            }
            (StmtData::ExpressionStatement(left), Some(StmtData::ExpressionStatement(right))) => {
                let (left, right) = (left.expression(ast), right.expression(ast));
                let expression = conditional(ast, self.branches(), span, test, left, right, true);
                return Some(ast.stmt_expression_statement(span, expression));
            }
            (StmtData::ReturnStatement(left), Some(StmtData::ReturnStatement(right)))
                if match (left.argument(ast), right.argument(ast)) {
                    (Some(_), Some(_)) => true,
                    (None, None) => false,
                    // See `Compressor::async_generator`.
                    _ => !self.async_generator(),
                } =>
            {
                let left = left.argument(ast).unwrap_or_else(|| undefined(ast, span));
                let right = right.argument(ast).unwrap_or_else(|| undefined(ast, span));
                let branches = self.branches();
                let expression = conditional(ast, branches, span, test, left, right, false);
                return Some(ast.stmt_return_statement(span, Some(expression)));
            }
            (StmtData::ThrowStatement(left), Some(StmtData::ThrowStatement(right))) => {
                let left = left.argument(ast);
                let right = right.argument(ast);
                let branches = self.branches();
                let expression = conditional(ast, branches, span, test, left, right, false);
                return Some(ast.stmt_throw_statement(span, expression));
            }
            _ => {}
        }
        // The consequent can end in an `if` whose empty `else` was removed,
        // which would take this `else`.
        if alternate.is_some() && statements::ends_in_open_if(ast, consequent) {
            let span = consequent.span(ast);
            let body = ast.add_sub_range([consequent]);
            consequent = ast.stmt_block_statement(span, body);
        }
        if test != statement.test(ast) {
            statement.set_test(ast, test);
        }
        if consequent != statement.consequent(ast) {
            statement.set_consequent(ast, consequent);
        }
        if alternate != statement.alternate(ast) {
            statement.set_alternate(ast, alternate);
        }
        None
    }

    /// Shortens a conditional expression: `!a ? b : c` becomes `a ? c : b`,
    /// a choice between `true` and `false` becomes a negation, and a
    /// constant branch becomes a logical expression; see
    /// `booleans::boolean_branch`.
    pub(super) fn compress_conditional(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        conditional: ConditionalExpression,
        context: Context,
    ) -> Option<Expr> {
        let test = conditional.test(ast);
        let consequent = conditional.consequent(ast);
        let alternate = conditional.alternate(ast);
        let span = node.span(ast);
        if let Some(choice) = boolean_choice(ast, test, consequent, alternate, context.truthy) {
            // Without dead-code removal, the test can be a constant.
            if let ExprData::UnaryExpression(unary) = ast.expr_data(choice) {
                let argument = self.fold_built(ast, unary.argument(ast));
                unary.set_argument(ast, argument);
            }
            return Some(self.fold_built(ast, choice));
        }
        simplify(
            ast,
            self.branches(),
            span,
            [test, consequent, alternate],
            context.truthy,
            // `drop_value` removes a constant branch whose value is unused.
            context.unused && self.options.side_effects,
            !self.has_node_flag(node.node_id(), super::booleans::REFERENCE_POSITION),
        )
    }

    pub(super) fn branches(&self) -> Branches<'_> {
        Branches {
            booleans: self.options.booleans,
            sequences: self.options.sequences,
            local_references: &self.candidates.local_references,
            stable_bases: &self.candidates.stable_bases,
            this_stable: self.this_stable(),
            removed_reads: &self.removed_reads,
            single_writes: &self.candidates.collapse.single_writes,
            keep_names: (self.options.keep_fn_names, self.options.keep_class_names),
        }
    }

    /// Folds an expression built from compressed operands, as the
    /// traversal would have folded it.
    fn fold_built(&self, ast: &mut Ast<'_>, expr: Expr) -> Expr {
        if !self.options.evaluate {
            return expr;
        }
        self.fold(ast, expr).unwrap_or(expr)
    }
}

/// Merges adjacent `if (a) return X; if (b) return X;` statements whose
/// return values are the same pure constant (or both empty) into
/// `if (a || b) return X;`.
pub(super) fn merge_if_returns(ast: &mut Ast<'_>, previous: Stmt, statement: Stmt) -> Option<Stmt> {
    let (StmtData::IfStatement(first), StmtData::IfStatement(second)) =
        (ast.stmt_data(previous), ast.stmt_data(statement))
    else {
        return None;
    };
    if first.alternate(ast).is_some() || second.alternate(ast).is_some() {
        return None;
    }
    let (StmtData::ReturnStatement(first_ret), StmtData::ReturnStatement(second_ret)) = (
        ast.stmt_data(first.consequent(ast)),
        ast.stmt_data(second.consequent(ast)),
    ) else {
        return None;
    };
    match (first_ret.argument(ast), second_ret.argument(ast)) {
        (None, None) => {}
        (Some(a), Some(b)) if same_constant(ast, a, b) => {}
        _ => return None,
    }
    let span = Span::new(previous.span(ast).start, statement.span(ast).end);
    let test = chain(
        ast,
        span,
        first.test(ast),
        second.test(ast),
        LogicalOperator::Or,
    );
    Some(ast.stmt_if_statement(span, test, first.consequent(ast), None))
}

/// Joins `return b;` to a preceding `if (a) return c;` as
/// `return a ? c : b;`, and `throw b;` to a preceding `if (a) throw c;` as
/// `throw a ? c : b;`. In an async generator, `return;` is not joined; see
/// `Compressor::async_generator`.
pub(super) fn join_returns(
    ast: &mut Ast<'_>,
    branches: Branches<'_>,
    async_generator: bool,
    previous: Stmt,
    statement: Stmt,
) -> Option<Stmt> {
    let StmtData::IfStatement(branch) = ast.stmt_data(previous) else {
        return None;
    };
    if branch.alternate(ast).is_some() {
        return None;
    }
    match (
        ast.stmt_data(branch.consequent(ast)),
        ast.stmt_data(statement),
    ) {
        (StmtData::ReturnStatement(first), StmtData::ReturnStatement(last)) => {
            let span = Span::new(previous.span(ast).start, statement.span(ast).end);
            // `return;` returns `undefined`.
            let (consequent, alternate) = match (first.argument(ast), last.argument(ast)) {
                (None, None) => return None,
                (None, _) | (_, None) if async_generator => return None,
                (consequent, alternate) => (
                    consequent.unwrap_or_else(|| undefined(ast, span)),
                    alternate.unwrap_or_else(|| undefined(ast, span)),
                ),
            };
            let test = branch.test(ast);
            let expression = conditional(ast, branches, span, test, consequent, alternate, false);
            Some(ast.stmt_return_statement(span, Some(expression)))
        }
        (StmtData::ThrowStatement(first), StmtData::ThrowStatement(last)) => {
            let span = Span::new(previous.span(ast).start, statement.span(ast).end);
            let test = branch.test(ast);
            let expression = conditional(
                ast,
                branches,
                span,
                test,
                first.argument(ast),
                last.argument(ast),
                false,
            );
            Some(ast.stmt_throw_statement(span, expression))
        }
        _ => None,
    }
}

/// Removes `undefined` from a `return`: `return void 0` becomes `return`, and
/// `return a(), void 0` becomes `{ a(); return }`, which the enclosing list
/// merges. Not for an async generator; see `Compressor::async_generator`.
pub(super) fn return_undefined(ast: &mut Ast<'_>, node: Stmt) -> Option<Stmt> {
    let StmtData::ReturnStatement(statement) = ast.stmt_data(node) else {
        return None;
    };
    let argument = statement.argument(ast)?;
    let is_undefined = |ast: &Ast<'_>, expr| Value::of(ast, expr) == Some(Value::Undefined);
    if is_undefined(ast, argument) {
        statement.set_argument(ast, None);
        return None;
    }
    let ExprData::SequenceExpression(sequence) = ast.expr_data(argument) else {
        return None;
    };
    let mut items: Vec<_> = sequence
        .expressions(ast)
        .iter()
        .map(|id| ast.get_node_in_sub_range(id))
        .collect();
    if !is_undefined(ast, items.pop()?) {
        return None;
    }
    let span = node.span(ast);
    let effects = statements::sequence(ast, &items);
    let effects = ast.stmt_expression_statement(effects.span(ast), effects);
    let returned = ast.stmt_return_statement(span, None);
    let body = ast.add_sub_range([effects, returned]);
    Some(ast.stmt_block_statement(span, body))
}

/// Rewrites a `return` that ends a function body and returns `undefined`
/// in one branch, such as `return a ? void 0 : b`, as `if (!a) return b`.
/// The items of a sequence before the conditional expression join the
/// test. Not for an async generator; see `Compressor::async_generator`.
pub(super) fn conditional_tail(ast: &mut Ast<'_>, list: SubRange<Stmt>) -> Option<SubRange<Stmt>> {
    let last = ast.get_node_in_sub_range(list.iter().next_back()?);
    let StmtData::ReturnStatement(statement) = ast.stmt_data(last) else {
        return None;
    };
    let argument = statement.argument(ast)?;
    let value = match ast.expr_data(argument) {
        ExprData::SequenceExpression(sequence) => {
            ast.get_node_in_sub_range(sequence.expressions(ast).iter().next_back()?)
        }
        _ => argument,
    };
    let ExprData::ConditionalExpression(conditional) = ast.expr_data(skip_parentheses(ast, value))
    else {
        return None;
    };
    let is_undefined = |expr| Value::of(ast, expr) == Some(Value::Undefined);
    let (test, value) = match (
        is_undefined(conditional.consequent(ast)),
        is_undefined(conditional.alternate(ast)),
    ) {
        (true, false) => {
            let test = conditional.test(ast);
            (negate(ast, test, true), conditional.alternate(ast))
        }
        (false, true) => (conditional.test(ast), conditional.consequent(ast)),
        _ => return None,
    };
    let span = last.span(ast);
    let mut items = Vec::new();
    statements::push_expressions(ast, argument, &mut items);
    *items.last_mut()? = test;
    let test = statements::sequence(ast, &items);
    let returned = ast.stmt_return_statement(span, Some(value));
    let replacement = ast.stmt_if_statement(span, test, returned, None);
    let statements: Vec<_> = list
        .iter()
        .map(|id| ast.get_node_in_sub_range(id))
        .take(list.len() - 1)
        .chain([replacement])
        .collect();
    Some(ast.add_sub_range(statements))
}

/// Builds `left && right` for `&&` or `||`. A right operand with the same
/// operator is reassociated to the left, so `a && (b && c)` prints as
/// `a && b && c`.
pub(super) fn chain(
    ast: &mut Ast<'_>,
    span: Span,
    left: Expr,
    right: Expr,
    operator: LogicalOperator,
) -> Expr {
    if let ExprData::LogicalExpression(inner) = ast.expr_data(right)
        && inner.operator(ast) == operator
    {
        let (middle, last) = (inner.left(ast), inner.right(ast));
        let left = chain(ast, span, left, middle, operator);
        return Expr::LogicalExpression(ast.logical_expression(span, left, last, operator));
    }
    Expr::LogicalExpression(ast.logical_expression(span, left, right, operator))
}

/// Builds `test ? consequent : alternate`, negating `test` and swapping the
/// branches when the negation prints shorter. With `truthy`, only the
/// truthiness of the result is used.
pub(super) fn conditional(
    ast: &mut Ast<'_>,
    branches: Branches<'_>,
    span: Span,
    test: Expr,
    consequent: Expr,
    alternate: Expr,
    truthy: bool,
) -> Expr {
    simplify(
        ast,
        branches,
        span,
        [test, consequent, alternate],
        truthy,
        false,
        true,
    )
    .unwrap_or_else(|| {
        Expr::ConditionalExpression(ast.conditional_expression(span, test, consequent, alternate))
    })
}

/// Shortens `test ? consequent : alternate`, whose parts are final. Returns
/// `None` when nothing changes. With `truthy`, only the truthiness of the
/// result is used. With `keep_constant`, a constant branch is not rewritten,
/// because the caller removes it. With `can_make_reference`, rewriting to a
/// `MemberExpression` is allowed because the conditional is not in a call,
/// `delete`, or tagged-template position.
fn simplify(
    ast: &mut Ast<'_>,
    branches: Branches<'_>,
    span: Span,
    [test, consequent, alternate]: [Expr; 3],
    truthy: bool,
    keep_constant: bool,
    can_make_reference: bool,
) -> Option<Expr> {
    if let Some(choice) = boolean_choice(ast, test, consequent, alternate, truthy) {
        return Some(choice);
    }
    // The value that `hoist_assignment` builds is used, so it keeps
    // `branches`.
    let outer = Branches {
        booleans: branches.booleans && !keep_constant,
        ..branches
    };
    if let Some(expr) = outer.rewrite(ast, span, [test, consequent, alternate], truthy) {
        return Some(expr);
    }
    if let Some(expr) = hoist_assignment(ast, branches, span, [test, consequent, alternate]) {
        return Some(expr);
    }
    if can_make_reference
        && let Some(expr) =
            factor_computed_member(ast, branches, span, [test, consequent, alternate])
    {
        return Some(expr);
    }
    if branches.sequences
        && let Some(expr) =
            factor_trailing_effect(ast, branches, span, [test, consequent, alternate])
    {
        return Some(expr);
    }
    if let Some(expr) = merge_conditional(
        ast,
        branches,
        span,
        [test, consequent, alternate],
        truthy,
        keep_constant,
        can_make_reference,
    ) {
        return Some(expr);
    }
    if !negation_shortens(ast, test) {
        return None;
    }
    let test = negate(ast, test, true);
    // The negated test can make a constant branch removable or expose a
    // mergeable nested conditional.
    if let Some(expr) = outer.rewrite(ast, span, [test, alternate, consequent], truthy) {
        return Some(expr);
    }
    if let Some(expr) = merge_conditional(
        ast,
        branches,
        span,
        [test, alternate, consequent],
        truthy,
        keep_constant,
        can_make_reference,
    ) {
        return Some(expr);
    }
    Some(Expr::ConditionalExpression(
        ast.conditional_expression(span, test, alternate, consequent),
    ))
}

/// Whether `left` and `right` evaluate to the same primitive constant (by
/// `Object.is` / SameValue semantics: `-0` and `+0` differ, `NaN` equals `NaN`,
/// and `BigInt` is never matched because its value is not tracked).
fn same_constant(ast: &Ast<'_>, left: Expr, right: Expr) -> bool {
    let (Some(left), Some(right)) = (Value::of(ast, left), Value::of(ast, right)) else {
        return false;
    };
    match (left, right) {
        (Value::Undefined, Value::Undefined) | (Value::Null, Value::Null) => true,
        (Value::Boolean(a), Value::Boolean(b)) => a == b,
        (Value::Number(a), Value::Number(b)) => {
            a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
        }
        (Value::String(a), Value::String(b)) => a == b,
        _ => false,
    }
}

/// Merges a nested conditional whose outer and inner branches share a pure
/// constant when the combined logical test prints strictly shorter:
/// - `a ? X : (b ? X : Y)` -> `(a || b) ? X : Y`
/// - `a ? X : (b ? Y : X)` -> `(a || !b) ? X : Y`
/// - `a ? (b ? X : Y) : Y` -> `(a && b) ? X : Y`
/// - `a ? (b ? Y : X) : Y` -> `(a && !b) ? X : Y`
fn merge_conditional(
    ast: &mut Ast<'_>,
    branches: Branches<'_>,
    span: Span,
    [test, consequent, alternate]: [Expr; 3],
    truthy: bool,
    keep_constant: bool,
    can_make_reference: bool,
) -> Option<Expr> {
    let (operator, inner_test, negate_inner, new_consequent, new_alternate, dup) =
        if let ExprData::ConditionalExpression(inner) =
            ast.expr_data(skip_parentheses(ast, alternate))
        {
            let (inner_cons, inner_alt) = (inner.consequent(ast), inner.alternate(ast));
            if same_constant(ast, consequent, inner_cons) {
                (
                    LogicalOperator::Or,
                    inner.test(ast),
                    false,
                    consequent,
                    inner_alt,
                    consequent,
                )
            } else if same_constant(ast, consequent, inner_alt) {
                (
                    LogicalOperator::Or,
                    inner.test(ast),
                    true,
                    consequent,
                    inner_cons,
                    consequent,
                )
            } else {
                return None;
            }
        } else if let ExprData::ConditionalExpression(inner) =
            ast.expr_data(skip_parentheses(ast, consequent))
        {
            let (inner_cons, inner_alt) = (inner.consequent(ast), inner.alternate(ast));
            if same_constant(ast, alternate, inner_alt) {
                (
                    LogicalOperator::And,
                    inner.test(ast),
                    false,
                    inner_cons,
                    alternate,
                    alternate,
                )
            } else if same_constant(ast, alternate, inner_cons) {
                (
                    LogicalOperator::And,
                    inner.test(ast),
                    true,
                    inner_alt,
                    alternate,
                    alternate,
                )
            } else {
                return None;
            }
        } else {
            return None;
        };

    // `?` and `:` (2 chars) are replaced by `||` or `&&` (2 chars).
    let removed = 2 * i32::from(test_parenthesized(ast, test))
        + 2 * i32::from(test_parenthesized(ast, inner_test))
        + expression_length(ast, dup, branches.booleans);
    let a_cost = 2 * i32::from(parenthesized_in(ast, test, Some(operator)));
    let b_cost = if negate_inner {
        // `negation_cost` ignores outer parens for `SequenceExpression`, which
        // still needs parentheses inside `||` / `&&`.
        let seq_parens = 2 * i32::from(matches!(
            ast.expr_data(skip_parentheses(ast, inner_test)),
            ExprData::SequenceExpression(_)
        ));
        negation_cost_in(ast, inner_test, true, None, Some(operator)) + seq_parens
    } else {
        2 * i32::from(parenthesized_in(ast, inner_test, Some(operator)))
    };
    if a_cost + b_cost >= removed {
        return None;
    }

    let rhs = if negate_inner {
        negate_in(ast, inner_test, true, None, Some(operator))
    } else {
        inner_test
    };
    let test_span = Span::new(test.span(ast).start, rhs.span(ast).end);
    let new_test = chain(ast, test_span, test, rhs, operator);
    Some(
        simplify(
            ast,
            branches,
            span,
            [new_test, new_consequent, new_alternate],
            truthy,
            keep_constant,
            can_make_reference,
        )
        .unwrap_or_else(|| {
            Expr::ConditionalExpression(ast.conditional_expression(
                span,
                new_test,
                new_consequent,
                new_alternate,
            ))
        }),
    )
}

/// Factors a common stable base object out of computed member accesses across
/// conditional branches: `c ? x[i] : x[j]` -> `x[c ? i : j]`.
fn factor_computed_member(
    ast: &mut Ast<'_>,
    branches: Branches<'_>,
    span: Span,
    [test, consequent, alternate]: [Expr; 3],
) -> Option<Expr> {
    let (ExprData::MemberExpression(left), ExprData::MemberExpression(right)) = (
        ast.expr_data(skip_parentheses(ast, consequent)),
        ast.expr_data(skip_parentheses(ast, alternate)),
    ) else {
        return None;
    };
    if !left.computed(ast) || !right.computed(ast) || left.optional(ast) || right.optional(ast) {
        return None;
    }
    let (PropertyKeyData::Expr(left_key), PropertyKeyData::Expr(right_key)) = (
        ast.property_key_data(left.property(ast)),
        ast.property_key_data(right.property(ast)),
    ) else {
        return None;
    };
    let left_obj = skip_parentheses(ast, left.object(ast));
    let right_obj = skip_parentheses(ast, right.object(ast));
    let removed_base = match (ast.expr_data(left_obj), ast.expr_data(right_obj)) {
        (ExprData::ThisExpression(_), ExprData::ThisExpression(_)) if branches.this_stable => None,
        (ExprData::IdentifierReference(_), ExprData::IdentifierReference(_))
            if branches.stable_bases.contains(left_obj.node_id())
                && same_read(ast, branches.local_references, left_obj, right_obj) =>
        {
            Some(right_obj.node_id())
        }
        _ => return None,
    };
    if let Some(removed) = removed_base {
        branches.removed_reads.borrow_mut().push(removed);
    }
    let index = conditional(ast, branches, span, test, left_key, right_key, false);
    Some(Expr::MemberExpression(ast.member_expression(
        span,
        left_obj,
        PropertyKey::Expr(index),
        true,
        false,
    )))
}

/// Factors common trailing sequence items out of conditional branches:
/// - `test ? (a, tail) : (b, tail)` -> `(test ? a : b, tail)`
/// - `test ? (a, tail) : tail` -> `(test && a, tail)`
/// - `test ? tail : (b, tail)` -> `(test || b, tail)`
fn factor_trailing_effect(
    ast: &mut Ast<'_>,
    branches: Branches<'_>,
    span: Span,
    [test, consequent, alternate]: [Expr; 3],
) -> Option<Expr> {
    let left_seq = matches!(
        ast.expr_data(skip_parentheses(ast, consequent)),
        ExprData::SequenceExpression(_)
    );
    let right_seq = matches!(
        ast.expr_data(skip_parentheses(ast, alternate)),
        ExprData::SequenceExpression(_)
    );
    if !left_seq && !right_seq {
        return None;
    }
    let mut left_items = Vec::new();
    let mut right_items = Vec::new();
    statements::push_expressions(ast, skip_parentheses(ast, consequent), &mut left_items);
    statements::push_expressions(ast, skip_parentheses(ast, alternate), &mut right_items);

    let max_common = left_items.len().min(right_items.len());
    let mut common = 0;
    let mut budget = equiv::MAX_NODES;
    while common < max_common
        && equiv::expr_eq_budget(
            ast,
            left_items[left_items.len() - 1 - common],
            right_items[right_items.len() - 1 - common],
            &mut budget,
        )
    {
        common += 1;
    }
    if common == 0 {
        return None;
    }

    let left_prefix = &left_items[..left_items.len() - common];
    let right_prefix = &right_items[..right_items.len() - common];
    if left_prefix.is_empty() && right_prefix.is_empty() {
        return None;
    }

    let kept_tail = &left_items[left_items.len() - common..];
    let dropped_tail = &right_items[right_items.len() - common..];
    {
        let mut removed = branches.removed_reads.borrow_mut();
        for &expr in dropped_tail {
            equiv::record_removed_expr_reads(ast, expr, branches.local_references, &mut removed);
        }
    }

    let head = match (left_prefix.is_empty(), right_prefix.is_empty()) {
        (false, false) => {
            let left = statements::sequence(ast, left_prefix);
            let right = statements::sequence(ast, right_prefix);
            conditional(ast, branches, span, test, left, right, true)
        }
        (false, true) => {
            let left = statements::sequence(ast, left_prefix);
            guard(ast, span, test, left, true)
        }
        (true, false) => {
            let right = statements::sequence(ast, right_prefix);
            guard(ast, span, test, right, false)
        }
        (true, true) => unreachable!(),
    };

    let mut result = Vec::with_capacity(1 + kept_tail.len());
    statements::push_expressions(ast, head, &mut result);
    result.extend_from_slice(kept_tail);
    Some(statements::sequence(ast, &result))
}

/// Rewrites `a ? b = c : b = d` as `b = a ? c : d` for a local binding `b`,
/// or `a ? obj.p = c : obj.p = d` as `obj.p = a ? c : d` for a plain `=`
/// assignment to a static property on `this` or a stable local binding `obj`.
///
/// A compound assignment such as `+=` reads `b` before `a` then, so it is only
/// hoisted for local bindings when `a` has no side effects (never for property
/// targets, which could invoke a getter before `a`). A logical assignment such
/// as `||=` is kept: it would evaluate `a` only when it assigns. An anonymous
/// function or class in `c` or `d` loses its inferred `name` on identifier
/// assignments, which the `conditionals` option documents; it is kept with
/// `keep_fn_names` or `keep_class_names`.
fn hoist_assignment(
    ast: &mut Ast<'_>,
    branches: Branches<'_>,
    span: Span,
    [test, consequent, alternate]: [Expr; 3],
) -> Option<Expr> {
    let (ExprData::AssignmentExpression(left), ExprData::AssignmentExpression(right)) = (
        ast.expr_data(skip_parentheses(ast, consequent)),
        ast.expr_data(skip_parentheses(ast, alternate)),
    ) else {
        return None;
    };
    let operator = left.operator(ast);
    if operator != right.operator(ast)
        || matches!(
            operator,
            AssignmentOperator::LogicalAndAssign
                | AssignmentOperator::LogicalOrAssign
                | AssignmentOperator::NullishAssign
        )
    {
        return None;
    }
    let (left_target, right_target) = (left.left(ast), right.left(ast));
    let (is_ident, removed_base, references) = match (
        assigned_target(ast, branches, left_target),
        assigned_target(ast, branches, right_target),
    ) {
        (Some((a, left_ref)), Some((b, right_ref))) if a == b => {
            if operator != AssignmentOperator::Assign
                && may_have_side_effects(ast, test)
                && !branches
                    .local_references
                    .contains(skip_parentheses(ast, test).node_id())
            {
                return None;
            }
            (true, None, Some((left_ref, right_ref)))
        }
        _ if operator == AssignmentOperator::Assign => {
            let (left_member, _) = stable_member_target(ast, branches, left_target)?;
            let (right_member, right_base_id) = stable_member_target(ast, branches, right_target)?;
            if left_member != right_member {
                return None;
            }
            (false, right_base_id, None)
        }
        _ => return None,
    };
    let (first, second) = (left.right(ast), right.right(ast));
    if is_ident {
        let (functions, classes) = branches.keep_names;
        if crate::mangle::takes_name(ast, first, functions, classes)
            || crate::mangle::takes_name(ast, second, functions, classes)
        {
            return None;
        }
    }
    if let Some(removed) = removed_base {
        branches.removed_reads.borrow_mut().push(removed);
    }
    if operator == AssignmentOperator::Assign
        && let Some((left_ref, right_ref)) = references
    {
        branches
            .single_writes
            .borrow_mut()
            .merge(left_ref, right_ref);
    }
    let value = conditional(ast, branches, span, test, first, second, false);
    Some(Expr::AssignmentExpression(ast.assignment_expression(
        span,
        left_target,
        value,
        operator,
    )))
}

#[derive(PartialEq, Eq)]
enum StableBase<'a> {
    This,
    Ident(&'a str),
}

#[derive(PartialEq, Eq)]
enum StaticKey<'a> {
    Name(&'a str),
    String(&'a Wtf8),
    Number(u64),
}

/// Returns the `(base, key)` of a non-optional member assignment target whose
/// base is `this` (outside derived class constructors) or a stable local
/// binding and whose property key is static, along with the base identifier's
/// `NodeId` when it is an identifier reference.
fn stable_member_target<'a>(
    ast: &Ast<'a>,
    branches: Branches<'_>,
    target: AssignmentTarget,
) -> Option<((StableBase<'a>, StaticKey<'a>), Option<NodeId>)> {
    let AssignmentTargetData::SimpleAssignmentTarget(target) = ast.assignment_target_data(target)
    else {
        return None;
    };
    let SimpleAssignmentTargetData::MemberExpression(member) =
        ast.simple_assignment_target_data(target)
    else {
        return None;
    };
    if member.optional(ast) {
        return None;
    }
    let (base, base_id) = stable_member_base(ast, branches, member)?;
    let key = static_member_key(ast, member)?;
    Some(((base, key), base_id))
}

fn stable_member_base<'a>(
    ast: &Ast<'a>,
    branches: Branches<'_>,
    member: MemberExpression,
) -> Option<(StableBase<'a>, Option<NodeId>)> {
    let object = skip_parentheses(ast, member.object(ast));
    match ast.expr_data(object) {
        ExprData::ThisExpression(_) if branches.this_stable => Some((StableBase::This, None)),
        ExprData::IdentifierReference(reference)
            if branches.stable_bases.contains(reference.node_id()) =>
        {
            Some((
                StableBase::Ident(ast.get_utf8(reference.name(ast))),
                Some(reference.node_id()),
            ))
        }
        _ => None,
    }
}

fn static_member_key<'a>(ast: &Ast<'a>, member: MemberExpression) -> Option<StaticKey<'a>> {
    if !member.computed(ast) {
        let PropertyKeyData::IdentifierName(name) = ast.property_key_data(member.property(ast))
        else {
            return None;
        };
        return Some(StaticKey::Name(ast.get_utf8(name.name(ast))));
    }
    let PropertyKeyData::Expr(expr) = ast.property_key_data(member.property(ast)) else {
        return None;
    };
    match ast.expr_data(skip_parentheses(ast, expr)) {
        ExprData::StringLiteral(literal) => {
            Some(StaticKey::String(ast.get_wtf8(literal.value(ast))))
        }
        ExprData::NumericLiteral(literal) => Some(StaticKey::Number(literal.value(ast).to_bits())),
        _ => None,
    }
}

/// The name and reference node that an assignment to a local binding assigns.
fn assigned_target<'a>(
    ast: &Ast<'a>,
    branches: Branches<'_>,
    target: AssignmentTarget,
) -> Option<(&'a str, NodeId)> {
    let AssignmentTargetData::SimpleAssignmentTarget(target) = ast.assignment_target_data(target)
    else {
        return None;
    };
    let SimpleAssignmentTargetData::IdentifierReference(reference) =
        ast.simple_assignment_target_data(target)
    else {
        return None;
    };
    let node = reference.node_id();
    branches
        .local_references
        .contains(node)
        .then(|| (ast.get_utf8(reference.name(ast)), node))
}

/// Builds `test ? true : false` as `!!test`, or as `test` when it is a
/// boolean, and `test ? false : true` as the negation of `test`. With
/// `truthy`, only the truthiness of the result is used, so any constants
/// with different truthiness choose, and `!!test` becomes `test`.
fn boolean_choice(
    ast: &mut Ast<'_>,
    test: Expr,
    consequent: Expr,
    alternate: Expr,
    truthy: bool,
) -> Option<Expr> {
    let constant = |ast: &Ast<'_>, expr: Expr| match Value::of(ast, expr)? {
        Value::Boolean(value) => Some(value),
        value if truthy => value.to_boolean(),
        _ => None,
    };
    let (Some(left), Some(right)) = (constant(ast, consequent), constant(ast, alternate)) else {
        return None;
    };
    if left == right {
        return None;
    }
    if !left {
        return Some(negate(ast, test, truthy));
    }
    if truthy {
        return Some(test);
    }
    Some(to_boolean(ast, test))
}

pub(super) fn not(ast: &mut Ast<'_>, span: Span, expr: Expr) -> Expr {
    Expr::UnaryExpression(ast.unary_expression(span, expr, UnaryOperator::LogicalNot))
}

/// Whether a statement does nothing.
fn is_empty(ast: &Ast<'_>, statement: Stmt) -> bool {
    match ast.stmt_data(statement) {
        StmtData::EmptyStatement(_) => true,
        StmtData::BlockStatement(block) => block.body(ast).is_empty(),
        _ => false,
    }
}
