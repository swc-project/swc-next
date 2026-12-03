//! Rewrites of `if` statements, conditional expressions, and comparisons.
//!
//! The traversal exits the branches of an `if` statement before the
//! statement itself, so a nested `if` has already become an expression when
//! its parent is rewritten. Each rewrite inspects only nodes that are final.

use swc_next_ecma_ast::{
    Ast, ConditionalExpression, Expr, ExprData, GetSpan, LogicalOperator, Span, Stmt, StmtData,
    SubRange, UnaryOperator,
};

use super::{
    Compressor,
    booleans::{Branches, Context, guard, negate, negation_shortens, to_boolean},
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
            // the alternate.
            alternate = Some(statements::unwrap_block(ast, consequent));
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
                return Some(ast.stmt_expression_statement(span, expression));
            }
            (StmtData::ExpressionStatement(left), Some(StmtData::ExpressionStatement(right))) => {
                let (left, right) = (left.expression(ast), right.expression(ast));
                let expression = conditional(ast, self.branches(), span, test, left, right, true);
                return Some(ast.stmt_expression_statement(span, expression));
            }
            (StmtData::ReturnStatement(left), Some(StmtData::ReturnStatement(right)))
                if left.argument(ast).is_some() || right.argument(ast).is_some() =>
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
        // `drop_value` removes a constant branch whose value is unused.
        let rewrite = !(context.unused && self.options.side_effects);
        if rewrite
            && let Some(expr) =
                self.branches()
                    .rewrite(ast, span, [test, consequent, alternate], context.truthy)
        {
            return Some(expr);
        }
        if !negation_shortens(ast, test) {
            return None;
        }
        let test = negate(ast, test, true);
        // The negated test can make a constant branch removable.
        if rewrite
            && let Some(expr) =
                self.branches()
                    .rewrite(ast, span, [test, alternate, consequent], context.truthy)
        {
            return Some(expr);
        }
        Some(Expr::ConditionalExpression(
            ast.conditional_expression(span, test, alternate, consequent),
        ))
    }

    pub(super) fn branches(&self) -> Branches<'_> {
        Branches {
            booleans: self.options.booleans,
            pure_reads: &self.candidates.pure_reads,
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

    /// Removes returns that end a function body. A trailing `return;` is
    /// removed, and the statements that follow `if (a) return;` move into
    /// `if (!a) { ... }` when they declare no block-scoped names.
    ///
    /// Runs before the body list is compressed. The moved statements are
    /// compressed once, as the body of the new block.
    pub(super) fn compress_function_tail(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
    ) -> Option<SubRange<Stmt>> {
        let mut statements = std::mem::take(&mut self.function_tail);
        statements.clear();
        self.flatten_held_blocks(ast, list, &mut statements);
        let mut changed = false;
        if let Some(&last) = statements.last()
            && matches!(ast.stmt_data(last), StmtData::ReturnStatement(statement)
                if statement.argument(ast).is_none())
        {
            statements.pop();
            changed = true;
        }
        let mut index = statements.len();
        while index > 0 {
            index -= 1;
            let Some(test) = return_guard(ast, statements[index]) else {
                continue;
            };
            let tail = &statements[index + 1..];
            if tail
                .iter()
                .any(|statement| super::dead_code::is_lexical(ast, *statement))
            {
                continue;
            }
            let body = if tail.is_empty() {
                None
            } else {
                Some(ast.add_sub_range(tail.iter().copied()))
            };
            // Consecutive guards join their tests, so the tail is rebuilt
            // once for all of them.
            let end = statements[index].span(ast).end;
            let mut tests = vec![test];
            while index > 0
                && let Some(test) = return_guard(ast, statements[index - 1])
            {
                tests.push(test);
                index -= 1;
            }
            let span = Span::new(statements[index].span(ast).start, end);
            let test = tests
                .into_iter()
                .rev()
                .reduce(|left, right| chain(ast, span, left, right, LogicalOperator::Or))
                .unwrap_or(test);
            let (test, body) = match body {
                None => (test, ast.stmt_empty_statement(span)),
                Some(body) => {
                    let block = ast.block_statement(span, body);
                    self.compress_held_block(ast, block);
                    let body = statements::unwrap_block(ast, Stmt::BlockStatement(block));
                    (negate(ast, test, true), body)
                }
            };
            let replacement = ast.stmt_if_statement(span, test, body, None);
            let replacement = self.compress_if(ast, replacement).unwrap_or(replacement);
            let replacement = if self.options.side_effects || self.options.negate_iife {
                self.drop_statement_values(ast, replacement)
                    .unwrap_or(replacement)
            } else {
                replacement
            };
            statements.truncate(index);
            statements.push(replacement);
            changed = true;
        }
        let body = changed.then(|| ast.add_sub_range(statements.iter().copied()));
        self.function_tail = statements;
        body
    }

    /// Appends the statements of `list` to `statements`, with the
    /// statements of blocks that the list would merge in their place.
    fn flatten_held_blocks(&self, ast: &Ast<'_>, list: SubRange<Stmt>, statements: &mut Vec<Stmt>) {
        for id in list.iter() {
            let statement = ast.get_node_in_sub_range(id);
            match ast.stmt_data(statement) {
                StmtData::BlockStatement(block)
                    if self.options.blocks && !statements::declares_lexical(ast, block) =>
                {
                    self.flatten_held_blocks(ast, block.body(ast), statements);
                }
                _ => statements.push(statement),
            }
        }
    }
}

/// Joins `return b;` to a preceding `if (a) return c;` as
/// `return a ? c : b;`.
pub(super) fn join_returns(
    ast: &mut Ast<'_>,
    branches: Branches<'_>,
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
/// merges.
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
/// test.
pub(super) fn conditional_tail(ast: &mut Ast<'_>, list: SubRange<Stmt>) -> Option<SubRange<Stmt>> {
    let last = ast.get_node_in_sub_range(list.iter().next_back()?);
    let StmtData::ReturnStatement(statement) = ast.stmt_data(last) else {
        return None;
    };
    let mut items = Vec::new();
    statements::push_expressions(ast, statement.argument(ast)?, &mut items);
    let ExprData::ConditionalExpression(conditional) =
        ast.expr_data(skip_parentheses(ast, *items.last()?))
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

/// The test of `if (test) return;`.
fn return_guard(ast: &Ast<'_>, statement: Stmt) -> Option<Expr> {
    let StmtData::IfStatement(branch) = ast.stmt_data(statement) else {
        return None;
    };
    let returns = matches!(ast.stmt_data(branch.consequent(ast)),
        StmtData::ReturnStatement(statement) if statement.argument(ast).is_none());
    (branch.alternate(ast).is_none() && returns).then(|| branch.test(ast))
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
fn conditional(
    ast: &mut Ast<'_>,
    branches: Branches<'_>,
    span: Span,
    test: Expr,
    consequent: Expr,
    alternate: Expr,
    truthy: bool,
) -> Expr {
    if let Some(choice) = boolean_choice(ast, test, consequent, alternate, truthy) {
        return choice;
    }
    if let Some(expr) = branches.rewrite(ast, span, [test, consequent, alternate], truthy) {
        return expr;
    }
    let (test, consequent, alternate) = if negation_shortens(ast, test) {
        let test = negate(ast, test, true);
        if let Some(expr) = branches.rewrite(ast, span, [test, alternate, consequent], truthy) {
            return expr;
        }
        (test, alternate, consequent)
    } else {
        (test, consequent, alternate)
    };
    Expr::ConditionalExpression(ast.conditional_expression(span, test, consequent, alternate))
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
