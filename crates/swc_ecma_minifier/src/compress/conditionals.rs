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

use swc_next_ecma_ast::{
    AssignmentOperator, AssignmentTarget, AssignmentTargetData, Ast, ConditionalExpression, Expr,
    ExprData, GetSpan, LogicalOperator, NodeId, SimpleAssignmentTargetData, Span, Stmt, StmtData,
    SubRange, UnaryOperator,
};

use super::{
    Compressor,
    booleans::{Branches, Context, guard, negate, negation_shortens, to_boolean},
    effects::may_have_side_effects,
    statements, undefined,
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
        )
    }

    pub(super) fn branches(&self) -> Branches<'_> {
        Branches {
            booleans: self.options.booleans,
            local_references: &self.candidates.local_references,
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

/// Joins `return b;` to a preceding `if (a) return c;` as
/// `return a ? c : b;`. In an async generator, `return;` is not joined; see
/// `Compressor::async_generator`.
pub(super) fn join_returns(
    ast: &mut Ast<'_>,
    branches: Branches<'_>,
    async_generator: bool,
    previous: Stmt,
    statement: Stmt,
) -> Option<Stmt> {
    let StmtData::ReturnStatement(last) = ast.stmt_data(statement) else {
        return None;
    };
    let StmtData::IfStatement(branch) = ast.stmt_data(previous) else {
        return None;
    };
    if branch.alternate(ast).is_some() {
        return None;
    }
    let StmtData::ReturnStatement(first) = ast.stmt_data(branch.consequent(ast)) else {
        return None;
    };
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
    )
    .unwrap_or_else(|| {
        Expr::ConditionalExpression(ast.conditional_expression(span, test, consequent, alternate))
    })
}

/// Shortens `test ? consequent : alternate`, whose parts are final. Returns
/// `None` when nothing changes. With `truthy`, only the truthiness of the
/// result is used. With `keep_constant`, a constant branch is not rewritten,
/// because the caller removes it.
fn simplify(
    ast: &mut Ast<'_>,
    branches: Branches<'_>,
    span: Span,
    [test, consequent, alternate]: [Expr; 3],
    truthy: bool,
    keep_constant: bool,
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
    if !negation_shortens(ast, test) {
        return None;
    }
    let test = negate(ast, test, true);
    // The negated test can make a constant branch removable.
    if let Some(expr) = outer.rewrite(ast, span, [test, alternate, consequent], truthy) {
        return Some(expr);
    }
    Some(Expr::ConditionalExpression(
        ast.conditional_expression(span, test, alternate, consequent),
    ))
}

/// Rewrites `a ? b = c : b = d` as `b = a ? c : d` for a local binding `b`.
/// A compound assignment such as `+=` reads `b` before `a` then, so `a`
/// must have no side effects; a read of a local binding cannot assign `b`.
/// A logical assignment such as `||=` is kept: it would evaluate `a` only
/// when it assigns. An anonymous function or class in `c` or `d` loses its
/// inferred `name`, which the `conditionals` option documents; it is kept
/// with `keep_fn_names` or `keep_class_names`.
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
        || operator != AssignmentOperator::Assign
            && may_have_side_effects(ast, test)
            && !branches
                .local_references
                .contains(skip_parentheses(ast, test).node_id())
    {
        return None;
    }
    let (target, left_ref) = assigned_target(ast, branches, left.left(ast))?;
    let (right_target, right_ref) = assigned_target(ast, branches, right.left(ast))?;
    if target != right_target {
        return None;
    }
    let (first, second) = (left.right(ast), right.right(ast));
    let (functions, classes) = branches.keep_names;
    if crate::mangle::takes_name(ast, first, functions, classes)
        || crate::mangle::takes_name(ast, second, functions, classes)
    {
        return None;
    }
    if operator == AssignmentOperator::Assign {
        branches
            .single_writes
            .borrow_mut()
            .merge(left_ref, right_ref);
    }
    let value = conditional(ast, branches, span, test, first, second, false);
    let target = left.left(ast);
    Some(Expr::AssignmentExpression(
        ast.assignment_expression(span, target, value, operator),
    ))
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
