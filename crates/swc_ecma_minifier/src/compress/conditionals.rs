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
    Argument, ArgumentData, AssignmentExpression, AssignmentOperator, AssignmentTarget,
    AssignmentTargetData, Ast, BinaryOperator, CallExpression, ConditionalExpression, Expr,
    ExprData, GetSpan, IfStatement, LogicalExpression, LogicalOperator, MemberExpression,
    NewExpression, NodeId, NodeKindData, PropertyKey, PropertyKeyData, ReturnStatement, SetSpan,
    SimpleAssignmentTargetData, Span, Stmt, SubRange, UnaryOperator,
};

use super::{
    Compressor,
    booleans::{
        Branches, Context, LazySpan, guard, negate, negate_in, negation_cost_in, negation_shortens,
        parenthesized_in, same_read, test_parenthesized, to_boolean, value_length,
    },
    effects::{may_have_side_effects, may_have_side_effects_with},
    equiv,
    inline::pure_annotation,
    statements,
    types::primitive_type,
    undefined,
    value::{Value, is_logical_assign, skip_parentheses, skip_parentheses_data},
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
        let NodeKindData::IfStatement(statement) = ast.kind_data(node.node_id()) else {
            return None;
        };
        self.compress_if_stmt(ast, node, statement)
    }

    pub(super) fn compress_if_stmt(
        &self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: IfStatement,
    ) -> Option<Stmt> {
        let orig_test = statement.test(ast);
        let orig_consequent = statement.consequent(ast);
        let orig_alternate = statement.alternate(ast);
        let mut test = orig_test;
        let mut consequent = orig_consequent;
        let mut cons_data = ast.kind_data(consequent.node_id());
        let mut alternate = orig_alternate;
        let mut alt_data = if let Some(alt) = alternate {
            let data = ast.kind_data(alt.node_id());
            if is_empty_data(ast, data) {
                alternate = None;
                None
            } else {
                Some(data)
            }
        } else {
            None
        };
        if is_empty_data(ast, cons_data) {
            let Some(kept) = alternate.take() else {
                let span = node.span(ast);
                return Some(ast.stmt_expression_statement(span, test));
            };
            let kept_data = alt_data.take().unwrap();
            if let NodeKindData::ExpressionStatement(kept) = kept_data {
                let span = node.span(ast);
                let expression = guard(ast, span, test, kept.expression(ast), false);
                let expression = self.shorten_guard(ast, expression);
                return Some(ast.stmt_expression_statement(span, expression));
            }
            test = negate(ast, test, true);
            consequent = kept;
            cons_data = kept_data;
        }
        if let Some(kept) = alternate
            && negation_shortens(ast, test)
            && !statements::ends_in_open_if(ast, kept)
        {
            test = negate(ast, test, true);
            // A block kept around an `if` without `else` is not needed in
            // the alternate. With `blocks` off, the block stays.
            let new_alt = if self.options.blocks {
                statements::unwrap_block(ast, consequent)
            } else {
                consequent
            };
            let new_alt_data = if new_alt == consequent {
                cons_data
            } else {
                ast.kind_data(new_alt.node_id())
            };
            consequent = kept;
            cons_data = alt_data.unwrap();
            alternate = Some(new_alt);
            alt_data = Some(new_alt_data);
        }
        if alternate.is_none() {
            while let NodeKindData::IfStatement(inner) = cons_data
                && inner.alternate(ast).is_none()
            {
                let inner_test = inner.test(ast);
                let span = node.span(ast);
                test = chain(ast, span, test, inner_test, LogicalOperator::And);
                consequent = inner.consequent(ast);
                cons_data = ast.kind_data(consequent.node_id());
            }
        }
        match (cons_data, alt_data) {
            (NodeKindData::ExpressionStatement(kept), None) => {
                let span = node.span(ast);
                let expression = guard(ast, span, test, kept.expression(ast), true);
                let expression = self.shorten_guard(ast, expression);
                return Some(ast.stmt_expression_statement(span, expression));
            }
            (
                NodeKindData::ExpressionStatement(left),
                Some(NodeKindData::ExpressionStatement(right)),
            ) => {
                let span = node.span(ast);
                let (left, right) = (left.expression(ast), right.expression(ast));
                let branches = self.branches();
                let expression =
                    conditional_ref(ast, &branches, span, test, left, right, true, true);
                return Some(ast.stmt_expression_statement(span, expression));
            }
            (NodeKindData::ReturnStatement(left), Some(NodeKindData::ReturnStatement(right)))
                if match (left.argument(ast), right.argument(ast)) {
                    (Some(_), Some(_)) => true,
                    (None, None) => false,
                    // See `Compressor::async_generator`.
                    _ => !self.async_generator(),
                } =>
            {
                let span = node.span(ast);
                let left = left.argument(ast).unwrap_or_else(|| undefined(ast, span));
                let right = right.argument(ast).unwrap_or_else(|| undefined(ast, span));
                let branches = self.branches();
                let expression =
                    conditional_ref(ast, &branches, span, test, left, right, false, false);
                return Some(ast.stmt_return_statement(span, Some(expression)));
            }
            (NodeKindData::ThrowStatement(left), Some(NodeKindData::ThrowStatement(right))) => {
                let span = node.span(ast);
                let left = left.argument(ast);
                let right = right.argument(ast);
                let branches = self.branches();
                let expression =
                    conditional_ref(ast, &branches, span, test, left, right, false, false);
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
        if test != orig_test {
            statement.set_test(ast, test);
        }
        if consequent != orig_consequent {
            statement.set_consequent(ast, consequent);
        }
        if alternate != orig_alternate {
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
        reference_position: bool,
    ) -> Option<Expr> {
        let test = conditional.test(ast);
        let consequent = conditional.consequent(ast);
        let alternate = conditional.alternate(ast);
        let (cons_inner, cons_data) = skip_parentheses_data(ast, consequent);
        let (alt_inner, alt_data) = skip_parentheses_data(ast, alternate);
        let values = [
            Value::of_data(ast, cons_data),
            Value::of_data(ast, alt_data),
        ];
        if values[0].is_some()
            && values[1].is_some()
            && let Some(choice) = boolean_choice(ast, test, values, context.truthy)
        {
            // Without dead-code removal, the test can be a constant.
            if let ExprData::UnaryExpression(unary) = ast.expr_data(choice) {
                let argument = self.fold_built(ast, unary.argument(ast));
                unary.set_argument(ast, argument);
            }
            return Some(self.fold_built(ast, choice));
        }
        let branches = self.branches();
        simplify_after_choice(
            ast,
            &branches,
            LazySpan::Node(node.node_id()),
            [test, consequent, alternate],
            (cons_inner, cons_data),
            (alt_inner, alt_data),
            values,
            context.truthy,
            context.unused,
            // `drop_value` removes a constant branch whose value is unused.
            context.unused && self.options.side_effects,
            !reference_position,
        )
    }

    pub(super) fn branches(&self) -> Branches<'_> {
        Branches {
            booleans: self.options.booleans,
            sequences: self.options.sequences,
            flags: &self.candidates.flags,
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
pub(super) fn merge_if_returns(
    ast: &mut Ast<'_>,
    branches: &Branches<'_>,
    previous: Stmt,
    statement: Stmt,
) -> Option<Stmt> {
    let (NodeKindData::IfStatement(first), NodeKindData::IfStatement(second)) = (
        ast.kind_data(previous.node_id()),
        ast.kind_data(statement.node_id()),
    ) else {
        return None;
    };
    if first.alternate(ast).is_some() || second.alternate(ast).is_some() {
        return None;
    }
    let (NodeKindData::ReturnStatement(first_ret), NodeKindData::ReturnStatement(second_ret)) = (
        ast.kind_data(first.consequent(ast).node_id()),
        ast.kind_data(second.consequent(ast).node_id()),
    ) else {
        return None;
    };
    match (first_ret.argument(ast), second_ret.argument(ast)) {
        (None, None) => {}
        (Some(a), Some(b)) if same_constant(ast, a, b) => {}
        _ => return None,
    }
    let span = Span::new(previous.span(ast).start, statement.span(ast).end);
    let test = chain_reads(
        ast,
        branches,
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
    let NodeKindData::IfStatement(branch) = ast.kind_data(previous.node_id()) else {
        return None;
    };
    if branch.alternate(ast).is_some() {
        return None;
    }
    match (
        ast.kind_data(branch.consequent(ast).node_id()),
        ast.kind_data(statement.node_id()),
    ) {
        (NodeKindData::ReturnStatement(first), NodeKindData::ReturnStatement(last)) => {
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
        (NodeKindData::ThrowStatement(first), NodeKindData::ThrowStatement(last)) => {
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
pub(super) fn return_undefined(
    ast: &mut Ast<'_>,
    node: Stmt,
    statement: ReturnStatement,
    argument: Expr,
) -> Option<Stmt> {
    if Value::is_undefined(ast, argument) {
        statement.set_argument(ast, None);
        return None;
    }
    let ExprData::SequenceExpression(sequence) = ast.expr_data(argument) else {
        return None;
    };
    let exprs = sequence.expressions(ast);
    let last_id = exprs.iter().next_back()?;
    if !Value::is_undefined(ast, ast.get_node_in_sub_range(last_id)) {
        return None;
    }
    let mut items: Vec<_> = exprs
        .iter()
        .map(|id| ast.get_node_in_sub_range(id))
        .collect();
    items.pop()?;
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
    let slot = list.iter().next_back()?;
    let last = ast.get_node_in_sub_range(slot);
    let NodeKindData::ReturnStatement(statement) = ast.kind_data(last.node_id()) else {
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
    let (test, value) = match (
        Value::is_undefined(ast, conditional.consequent(ast)),
        Value::is_undefined(ast, conditional.alternate(ast)),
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
    list.replace_slot(ast, slot, replacement);
    Some(list)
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

/// Builds `left && right` or `left || right` as `chain` does, and drops the
/// first operand of `right` when it reads the same local binding as the last
/// operand of `left`. Merging two tests puts such reads next to each other:
/// `(a || b) || (b || c)` becomes `a || b || c`.
pub(super) fn chain_reads(
    ast: &mut Ast<'_>,
    branches: &Branches<'_>,
    span: Span,
    left: Expr,
    right: Expr,
    operator: LogicalOperator,
) -> Expr {
    let last = match ast.expr_data(skip_parentheses(ast, left)) {
        ExprData::LogicalExpression(logical) if logical.operator(ast) == operator => {
            logical.right(ast)
        }
        _ => left,
    };
    let mut first = right;
    while let ExprData::LogicalExpression(logical) = ast.expr_data(first)
        && logical.operator(ast) == operator
    {
        first = logical.left(ast);
    }
    let Some(read) = repeated_read(ast, branches, last, first) else {
        return chain(ast, span, left, right, operator);
    };
    branches.removed_reads.borrow_mut().push(read);
    match drop_first_operand(ast, right, operator) {
        Some(rest) => chain(ast, span, left, rest, operator),
        None => left,
    }
}

/// The read of `right` when `right` reads the same local binding as `left`,
/// optionally both negated with `!`.
fn repeated_read(
    ast: &Ast<'_>,
    branches: &Branches<'_>,
    left: Expr,
    right: Expr,
) -> Option<NodeId> {
    let (mut left, mut right) = (skip_parentheses(ast, left), skip_parentheses(ast, right));
    if let (ExprData::UnaryExpression(a), ExprData::UnaryExpression(b)) =
        (ast.expr_data(left), ast.expr_data(right))
        && a.operator(ast) == UnaryOperator::LogicalNot
        && b.operator(ast) == UnaryOperator::LogicalNot
    {
        left = skip_parentheses(ast, a.argument(ast));
        right = skip_parentheses(ast, b.argument(ast));
    }
    (same_read(ast, branches.flags, left, right) && !branches.flags.is_two_use_func(left.node_id()))
        .then(|| right.node_id())
}

/// Removes the first operand of `expr`, a chain of `operator`, and returns
/// the rest, or `None` when `expr` is not such a chain.
fn drop_first_operand(ast: &mut Ast<'_>, expr: Expr, operator: LogicalOperator) -> Option<Expr> {
    let ExprData::LogicalExpression(logical) = ast.expr_data(expr) else {
        return None;
    };
    if logical.operator(ast) != operator {
        return None;
    }
    match drop_first_operand(ast, logical.left(ast), operator) {
        Some(rest) => {
            logical.set_left(ast, rest);
            Some(expr)
        }
        None => Some(logical.right(ast)),
    }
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
    conditional_ref(
        ast, &branches, span, test, consequent, alternate, truthy, false,
    )
}

#[allow(clippy::too_many_arguments)]
fn conditional_ref(
    ast: &mut Ast<'_>,
    branches: &Branches<'_>,
    span: Span,
    test: Expr,
    consequent: Expr,
    alternate: Expr,
    truthy: bool,
    unused: bool,
) -> Expr {
    simplify(
        ast,
        branches,
        LazySpan::Known(span),
        [test, consequent, alternate],
        truthy,
        unused,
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
#[allow(clippy::too_many_arguments)]
fn simplify(
    ast: &mut Ast<'_>,
    branches: &Branches<'_>,
    span: LazySpan,
    [test, consequent, alternate]: [Expr; 3],
    truthy: bool,
    unused: bool,
    keep_constant: bool,
    can_make_reference: bool,
) -> Option<Expr> {
    let (cons_inner, cons_data) = skip_parentheses_data(ast, consequent);
    let (alt_inner, alt_data) = skip_parentheses_data(ast, alternate);
    let values = [
        Value::of_data(ast, cons_data),
        Value::of_data(ast, alt_data),
    ];
    if values[0].is_some()
        && values[1].is_some()
        && let Some(choice) = boolean_choice(ast, test, values, truthy)
    {
        return Some(choice);
    }
    simplify_after_choice(
        ast,
        branches,
        span,
        [test, consequent, alternate],
        (cons_inner, cons_data),
        (alt_inner, alt_data),
        values,
        truthy,
        unused,
        keep_constant,
        can_make_reference,
    )
}

#[allow(clippy::too_many_arguments)]
fn simplify_after_choice(
    ast: &mut Ast<'_>,
    branches: &Branches<'_>,
    span: LazySpan,
    [test, consequent, alternate]: [Expr; 3],
    (cons_inner, cons_data): (Expr, ExprData),
    (alt_inner, alt_data): (Expr, ExprData),
    [cons_val, alt_val]: [Option<Value<'_>>; 2],
    truthy: bool,
    unused: bool,
    keep_constant: bool,
    can_make_reference: bool,
) -> Option<Expr> {
    // The value that `hoist_assignment` builds is used, so it keeps
    // `branches.booleans`.
    let outer_booleans = branches.booleans && !keep_constant;
    if let Some(expr) = branches.rewrite_parts(
        ast,
        span,
        [test, consequent, alternate],
        (cons_inner, cons_data),
        (alt_inner, alt_data),
        [cons_val, alt_val],
        outer_booleans,
        truthy,
    ) {
        return Some(expr);
    }
    if let ExprData::LogicalExpression(guarded) = alt_data
        && let Some(expr) = merge_guard(ast, branches, span, test, consequent, guarded, unused)
    {
        return Some(expr);
    }
    match (cons_data, alt_data) {
        (ExprData::AssignmentExpression(left), ExprData::AssignmentExpression(right)) => {
            if let Some(expr) = hoist_assignment(ast, branches, span, test, left, right) {
                return Some(expr);
            }
        }
        (ExprData::MemberExpression(left), ExprData::MemberExpression(right))
            if can_make_reference =>
        {
            if let Some(expr) = factor_member(ast, branches, span, test, left, right) {
                return Some(expr);
            }
        }
        (ExprData::CallExpression(left), ExprData::CallExpression(right)) => {
            if let Some(expr) = factor_call(ast, branches, span, test, left, right) {
                return Some(expr);
            }
        }
        (ExprData::NewExpression(left), ExprData::NewExpression(right)) => {
            if let Some(expr) = factor_new(ast, branches, span, test, left, right) {
                return Some(expr);
            }
        }
        (ExprData::SequenceExpression(_), _) | (_, ExprData::SequenceExpression(_)) => {
            if branches.sequences
                && let Some(expr) = factor_trailing_effect(
                    ast,
                    branches,
                    span,
                    test,
                    (cons_inner, cons_data),
                    (alt_inner, alt_data),
                )
            {
                return Some(expr);
            }
            if (matches!(cons_data, ExprData::ConditionalExpression(_))
                || matches!(alt_data, ExprData::ConditionalExpression(_)))
                && let Some(expr) = merge_conditional(
                    ast,
                    branches,
                    span,
                    [test, consequent, alternate],
                    (cons_data, alt_data),
                    [cons_val, alt_val],
                    truthy,
                    unused,
                    keep_constant,
                    can_make_reference,
                )
            {
                return Some(expr);
            }
        }
        (ExprData::ConditionalExpression(_), _) | (_, ExprData::ConditionalExpression(_)) => {
            if let Some(expr) = merge_conditional(
                ast,
                branches,
                span,
                [test, consequent, alternate],
                (cons_data, alt_data),
                [cons_val, alt_val],
                truthy,
                unused,
                keep_constant,
                can_make_reference,
            ) {
                return Some(expr);
            }
        }
        _ => {}
    }
    if !negation_shortens(ast, test) {
        return None;
    }
    let test = negate(ast, test, true);
    // The negated test can make a constant branch removable or expose a
    // mergeable nested conditional or guard.
    if let ExprData::LogicalExpression(guarded) = cons_data
        && let Some(expr) = merge_guard(ast, branches, span, test, alternate, guarded, unused)
    {
        return Some(expr);
    }
    if let Some(expr) = branches.rewrite_parts(
        ast,
        span,
        [test, alternate, consequent],
        (alt_inner, alt_data),
        (cons_inner, cons_data),
        [alt_val, cons_val],
        outer_booleans,
        truthy,
    ) {
        return Some(expr);
    }
    if (matches!(cons_data, ExprData::ConditionalExpression(_))
        || matches!(alt_data, ExprData::ConditionalExpression(_)))
        && let Some(expr) = merge_conditional(
            ast,
            branches,
            span,
            [test, alternate, consequent],
            (alt_data, cons_data),
            [alt_val, cons_val],
            truthy,
            unused,
            keep_constant,
            can_make_reference,
        )
    {
        return Some(expr);
    }
    Some(Expr::ConditionalExpression(ast.conditional_expression(
        span.get(ast),
        test,
        alternate,
        consequent,
    )))
}

/// Whether `left` and `right` evaluate to the same primitive constant (by
/// `Object.is` / SameValue semantics: `-0` and `+0` differ, `NaN` equals `NaN`,
/// and `BigInt` is never matched because its value is not tracked).
fn same_constant(ast: &Ast<'_>, left: Expr, right: Expr) -> bool {
    let (Some(left), Some(right)) = (Value::of(ast, left), Value::of(ast, right)) else {
        return false;
    };
    same_value(left, right)
}

fn same_value(left: Value<'_>, right: Value<'_>) -> bool {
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

/// Whether the branch `other` is the same as `dup`, whose constant value is
/// `dup_val`: the same constant, or a structurally identical expression.
fn same_branch(ast: &Ast<'_>, dup: Expr, dup_val: Option<Value<'_>>, other: Expr) -> bool {
    if let Some(dup_val) = dup_val {
        return Value::of(ast, other).is_some_and(|value| same_value(dup_val, value));
    }
    let mut budget = equiv::MAX_NODES;
    equiv::expr_eq_budget(ast, dup, other, &mut budget)
}

/// A lower bound of the printed length of `expr`, for an expression that
/// `equiv::expr_eq_budget` can match. A local name can be mangled to one
/// character.
fn min_printed_length(ast: &Ast<'_>, expr: Expr) -> i32 {
    match ast.expr_data(skip_parentheses(ast, expr)) {
        ExprData::ThisExpression(_) => 4,
        ExprData::MemberExpression(member) => {
            let object = min_printed_length(ast, member.object(ast));
            match ast.property_key_data(member.property(ast)) {
                PropertyKeyData::IdentifierName(name) if !member.computed(ast) => {
                    let name = i32::try_from(ast.get_utf8(name.name(ast)).len()).unwrap_or(1);
                    object + 1 + name
                }
                _ => object + 3,
            }
        }
        ExprData::CallExpression(call) => min_printed_length(ast, call.callee(ast)) + 2,
        ExprData::NewExpression(new) => min_printed_length(ast, new.callee(ast)) + 4,
        ExprData::AssignmentExpression(_) | ExprData::BinaryExpression(_) => 3,
        ExprData::UnaryExpression(unary) => min_printed_length(ast, unary.argument(ast)) + 1,
        _ => 1,
    }
}

/// Merges a nested conditional whose outer and inner branches are the same
/// constant or structurally identical expressions when the combined logical
/// test prints strictly shorter:
/// - `a ? X : (b ? X : Y)` -> `(a || b) ? X : Y`
/// - `a ? X : (b ? Y : X)` -> `(a || !b) ? X : Y`
/// - `a ? (b ? X : Y) : Y` -> `(a && b) ? X : Y`
/// - `a ? (b ? Y : X) : Y` -> `(a && !b) ? X : Y`
///
/// Only one of the two copies of `X` runs in either form, so `X` can have
/// side effects.
#[allow(clippy::too_many_arguments)]
fn merge_conditional(
    ast: &mut Ast<'_>,
    branches: &Branches<'_>,
    span: LazySpan,
    [test, consequent, alternate]: [Expr; 3],
    (cons_data, alt_data): (ExprData, ExprData),
    [cons_val, alt_val]: [Option<Value<'_>>; 2],
    truthy: bool,
    unused: bool,
    keep_constant: bool,
    can_make_reference: bool,
) -> Option<Expr> {
    let (operator, inner_test, negate_inner, new_consequent, new_alternate, dup, dropped, dup_val) =
        if let ExprData::ConditionalExpression(inner) = alt_data {
            let (inner_cons, inner_alt) = (inner.consequent(ast), inner.alternate(ast));
            if same_branch(ast, consequent, cons_val, inner_cons) {
                (
                    LogicalOperator::Or,
                    inner.test(ast),
                    false,
                    consequent,
                    inner_alt,
                    consequent,
                    inner_cons,
                    cons_val,
                )
            } else if same_branch(ast, consequent, cons_val, inner_alt) {
                (
                    LogicalOperator::Or,
                    inner.test(ast),
                    true,
                    consequent,
                    inner_cons,
                    consequent,
                    inner_alt,
                    cons_val,
                )
            } else {
                return None;
            }
        } else if let ExprData::ConditionalExpression(inner) = cons_data {
            let (inner_cons, inner_alt) = (inner.consequent(ast), inner.alternate(ast));
            if same_branch(ast, alternate, alt_val, inner_alt) {
                (
                    LogicalOperator::And,
                    inner.test(ast),
                    false,
                    inner_cons,
                    alternate,
                    alternate,
                    inner_alt,
                    alt_val,
                )
            } else if same_branch(ast, alternate, alt_val, inner_cons) {
                (
                    LogicalOperator::And,
                    inner.test(ast),
                    true,
                    inner_alt,
                    alternate,
                    alternate,
                    inner_cons,
                    alt_val,
                )
            } else {
                return None;
            }
        } else {
            return None;
        };

    if dup_val.is_none() && equiv::reads_two_use_func(ast, dropped, branches.flags) {
        return None;
    }
    let dup_length = match dup_val {
        Some(value) => value_length(Some(value), branches.booleans),
        None => min_printed_length(ast, dup),
    };
    // `?` and `:` (2 chars) are replaced by `||` or `&&` (2 chars).
    let removed = 2 * i32::from(test_parenthesized(ast, test))
        + 2 * i32::from(test_parenthesized(ast, inner_test))
        + dup_length;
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

    if dup_val.is_none() {
        let mut removed = branches.removed_reads.borrow_mut();
        equiv::record_removed_expr_reads(ast, dropped, branches.flags, &mut removed);
    }
    let rhs = if negate_inner {
        negate_in(ast, inner_test, true, None, Some(operator))
    } else {
        inner_test
    };
    let test_span = Span::new(test.span(ast).start, rhs.span(ast).end);
    let new_test = chain_reads(ast, branches, test_span, test, rhs, operator);
    Some(
        simplify(
            ast,
            branches,
            span,
            [new_test, new_consequent, new_alternate],
            truthy,
            unused,
            keep_constant,
            can_make_reference,
        )
        .unwrap_or_else(|| {
            Expr::ConditionalExpression(ast.conditional_expression(
                span.get(ast),
                new_test,
                new_consequent,
                new_alternate,
            ))
        }),
    )
}

/// Rewrites `a ? X : b && X` as `(a || b) && X`. Both evaluate `a`, then
/// `b` when `a` is falsy, and `X` when either is truthy, and both produce the
/// falsy `b` otherwise. With `unused`, the result is built with `guard`, which
/// can switch it to `!a && !b || X`.
fn merge_guard(
    ast: &mut Ast<'_>,
    branches: &Branches<'_>,
    span: LazySpan,
    test: Expr,
    consequent: Expr,
    guarded: LogicalExpression,
    unused: bool,
) -> Option<Expr> {
    if guarded.operator(ast) != LogicalOperator::And {
        return None;
    }
    let (inner_test, dropped) = (guarded.left(ast), guarded.right(ast));
    let mut budget = equiv::MAX_NODES;
    if !equiv::expr_eq_budget(ast, consequent, dropped, &mut budget)
        || equiv::reads_two_use_func(ast, dropped, branches.flags)
    {
        return None;
    }
    // `?` and `:` and one copy of `X` are removed; `||` and the parentheses
    // around `a || b` are added.
    let removed =
        2 + 2 * i32::from(test_parenthesized(ast, test)) + min_printed_length(ast, consequent);
    let added = 4
        + 2 * i32::from(parenthesized_in(ast, test, Some(LogicalOperator::Or)))
        + 2 * i32::from(parenthesized_in(ast, inner_test, Some(LogicalOperator::Or)));
    if added >= removed {
        return None;
    }
    {
        let mut removed = branches.removed_reads.borrow_mut();
        equiv::record_removed_expr_reads(ast, dropped, branches.flags, &mut removed);
    }
    let span = span.get(ast);
    let test_span = Span::new(test.span(ast).start, inner_test.span(ast).end);
    let test = chain_reads(
        ast,
        branches,
        test_span,
        test,
        inner_test,
        LogicalOperator::Or,
    );
    if unused {
        return Some(guard(ast, span, test, consequent, true));
    }
    Some(Expr::LogicalExpression(ast.logical_expression(
        span,
        test,
        consequent,
        LogicalOperator::And,
    )))
}

/// Factors either a common stable base object (`c ? x[i] : x[j]` -> `x[c ? i : j]`)
/// or a common static property (`c ? a.prop : b.prop` -> `(c ? a : b).prop`)
/// across conditional member accesses.
fn factor_member(
    ast: &mut Ast<'_>,
    branches: &Branches<'_>,
    span: LazySpan,
    test: Expr,
    left: MemberExpression,
    right: MemberExpression,
) -> Option<Expr> {
    if left.optional(ast) || right.optional(ast) {
        return None;
    }
    let left_computed = left.computed(ast);
    if left_computed != right.computed(ast) {
        return None;
    }
    let (left_obj, left_obj_data) = skip_parentheses_data(ast, left.object(ast));
    let (right_obj, right_obj_data) = skip_parentheses_data(ast, right.object(ast));
    if left_computed {
        let (PropertyKeyData::Expr(left_key), PropertyKeyData::Expr(right_key)) = (
            ast.property_key_data(left.property(ast)),
            ast.property_key_data(right.property(ast)),
        ) else {
            return None;
        };
        // First try `c ? x[i] : x[j]` -> `x[c ? i : j]`.
        let same_stable_base = match (left_obj_data, right_obj_data) {
            (ExprData::ThisExpression(_), ExprData::ThisExpression(_)) if branches.this_stable => {
                Some(None)
            }
            (ExprData::IdentifierReference(_), ExprData::IdentifierReference(_))
                if branches.flags.is_stable_base(left_obj.node_id())
                    && same_read(ast, branches.flags, left_obj, right_obj) =>
            {
                Some(Some(right_obj.node_id()))
            }
            _ => None,
        };
        if let Some(removed_base) = same_stable_base {
            if let Some(removed) = removed_base {
                branches.removed_reads.borrow_mut().push(removed);
            }
            let span = span.get(ast);
            let index =
                conditional_ref(ast, branches, span, test, left_key, right_key, false, false);
            return Some(Expr::MemberExpression(ast.member_expression(
                span,
                left_obj,
                PropertyKey::Expr(index),
                true,
                false,
            )));
        }
        // Otherwise try `c ? a[k] : b[k]` -> `(c ? a : b)[k]` for identical constants `k`.
        if matches!(left_obj_data, ExprData::Super(_))
            || matches!(right_obj_data, ExprData::Super(_))
        {
            return None;
        }
        if same_constant(ast, left_key, right_key) {
            let span = span.get(ast);
            let object =
                conditional_ref(ast, branches, span, test, left_obj, right_obj, false, false);
            return Some(Expr::MemberExpression(ast.member_expression(
                span,
                object,
                PropertyKey::Expr(left_key),
                true,
                false,
            )));
        }
        return None;
    }

    // Non-computed: `c ? a.prop : b.prop` -> `(c ? a : b).prop` when `prop.len() >= 2`.
    if matches!(left_obj_data, ExprData::Super(_)) || matches!(right_obj_data, ExprData::Super(_)) {
        return None;
    }
    let (PropertyKeyData::IdentifierName(left_name), PropertyKeyData::IdentifierName(right_name)) = (
        ast.property_key_data(left.property(ast)),
        ast.property_key_data(right.property(ast)),
    ) else {
        return None;
    };
    let name = ast.get_utf8(left_name.name(ast));
    if name.len() < 2 || name != ast.get_utf8(right_name.name(ast)) {
        return None;
    }
    let span = span.get(ast);
    let object = conditional_ref(ast, branches, span, test, left_obj, right_obj, false, false);
    Some(Expr::MemberExpression(ast.member_expression(
        span,
        object,
        left.property(ast),
        false,
        false,
    )))
}

/// Whether `expr` can be evaluated before `test` without throwing, running
/// user code, or observing mutations made by `test`.
fn is_reorder_safe_before_test(ast: &Ast<'_>, branches: &Branches<'_>, expr: Expr) -> bool {
    let (expr, data) = skip_parentheses_data(ast, expr);
    if Value::of_data(ast, data).is_some() {
        return true;
    }
    match data {
        ExprData::ThisExpression(_) => branches.this_stable,
        ExprData::IdentifierReference(_) => branches.flags.is_stable_base(expr.node_id()),
        _ => false,
    }
}

/// Finds the single argument index where `left_args` and `right_args` differ,
/// requiring equal arity, no spread arguments, reorder-safe prefix arguments,
/// and structurally equivalent remaining arguments.
fn single_diff_arg(
    ast: &Ast<'_>,
    branches: &Branches<'_>,
    left_args: SubRange<Argument>,
    right_args: SubRange<Argument>,
) -> Option<(usize, Expr, Expr)> {
    let len = left_args.len();
    if len == 0 || len != right_args.len() {
        return None;
    }
    let mut diff: Option<(usize, Expr, Expr)> = None;
    let mut budget = equiv::MAX_NODES;
    for (i, (l_id, r_id)) in left_args.iter().zip(right_args.iter()).enumerate() {
        let (ArgumentData::Expr(l), ArgumentData::Expr(r)) = (
            ast.argument_data(ast.get_node_in_sub_range(l_id)),
            ast.argument_data(ast.get_node_in_sub_range(r_id)),
        ) else {
            return None;
        };
        if !equiv::expr_eq_budget(ast, l, r, &mut budget) {
            if diff.is_some() {
                return None;
            }
            diff = Some((i, l, r));
        } else if diff.is_none() && !is_reorder_safe_before_test(ast, branches, l) {
            return None;
        }
    }
    diff
}

/// Factors common calls across conditional branches:
/// - `c ? f(a) : f(b)` (or multi-arg differing at one index) -> `f(c ? a : b)`
///   when `f` is a stable local binding (and not `eval`),
/// - `c ? a.m(x...) : b.m(x...)` -> `(c ? a : b).m(x...)` when all arguments
///   match structurally and, for annotated calls, `c` has no side effects.
fn factor_call(
    ast: &mut Ast<'_>,
    branches: &Branches<'_>,
    span: LazySpan,
    test: Expr,
    left: CallExpression,
    right: CallExpression,
) -> Option<Expr> {
    // The factored expression takes the span of the conditional, so it
    // keeps an annotation of the branches by its node flag.
    let pure = equiv::is_annotated(ast, Expr::CallExpression(left));
    if left.optional(ast)
        || right.optional(ast)
        || left.type_arguments(ast).is_some()
        || right.type_arguments(ast).is_some()
        || annotated_test(ast, span)
        || pure != equiv::is_annotated(ast, Expr::CallExpression(right))
    {
        return None;
    }
    let (left_callee, left_callee_data) = skip_parentheses_data(ast, left.callee(ast));
    let (right_callee, right_callee_data) = skip_parentheses_data(ast, right.callee(ast));
    match (left_callee_data, right_callee_data) {
        (ExprData::IdentifierReference(ident), ExprData::IdentifierReference(_))
            if branches
                .flags
                .is_stable_base_non_two_use(left_callee.node_id())
                && ast.get_utf8(ident.name(ast)) != "eval"
                && same_read(ast, branches.flags, left_callee, right_callee) =>
        {
            let left_args = left.arguments(ast);
            let right_args = right.arguments(ast);
            let (diff_idx, left_diff, right_diff) =
                single_diff_arg(ast, branches, left_args, right_args)?;
            {
                let mut removed = branches.removed_reads.borrow_mut();
                removed.push(right_callee.node_id());
                for (i, r_id) in right_args.iter().enumerate() {
                    if i != diff_idx
                        && let ArgumentData::Expr(arg) =
                            ast.argument_data(ast.get_node_in_sub_range(r_id))
                    {
                        equiv::record_removed_expr_reads(ast, arg, branches.flags, &mut removed);
                    }
                }
            }
            let span = span.get(ast);
            let merged = conditional_ref(
                ast, branches, span, test, left_diff, right_diff, false, false,
            );
            let mut new_args = Vec::with_capacity(left_args.len());
            for (i, l_id) in left_args.iter().enumerate() {
                if i == diff_idx {
                    new_args.push(Argument::Expr(merged));
                } else {
                    new_args.push(ast.get_node_in_sub_range(l_id));
                }
            }
            let args = ast.add_sub_range(new_args);
            left.set_arguments(ast, args);
            left.set_span(ast, span);
            left.set_pure(ast, pure);
            Some(Expr::CallExpression(left))
        }
        (ExprData::MemberExpression(lm), ExprData::MemberExpression(rm)) => {
            // Removing an annotated call also removes its receiver.
            if (pure
                && may_have_side_effects_with(ast, test, &|node| branches.flags.is_pure_read(node)))
                || lm.optional(ast)
                || rm.optional(ast)
                || lm.computed(ast)
                || rm.computed(ast)
            {
                return None;
            }
            let (PropertyKeyData::IdentifierName(ln), PropertyKeyData::IdentifierName(rn)) = (
                ast.property_key_data(lm.property(ast)),
                ast.property_key_data(rm.property(ast)),
            ) else {
                return None;
            };
            if ast.get_utf8(ln.name(ast)) != ast.get_utf8(rn.name(ast)) {
                return None;
            }
            let (left_obj, left_obj_data) = skip_parentheses_data(ast, lm.object(ast));
            let (right_obj, right_obj_data) = skip_parentheses_data(ast, rm.object(ast));
            if matches!(left_obj_data, ExprData::Super(_))
                || matches!(right_obj_data, ExprData::Super(_))
            {
                return None;
            }
            let left_args = left.arguments(ast);
            let right_args = right.arguments(ast);
            if left_args.len() != right_args.len() {
                return None;
            }
            let mut budget = equiv::MAX_NODES;
            for (l_id, r_id) in left_args.iter().zip(right_args.iter()) {
                let (ArgumentData::Expr(l), ArgumentData::Expr(r)) = (
                    ast.argument_data(ast.get_node_in_sub_range(l_id)),
                    ast.argument_data(ast.get_node_in_sub_range(r_id)),
                ) else {
                    return None;
                };
                if !equiv::expr_eq_budget(ast, l, r, &mut budget) {
                    return None;
                }
            }
            if !right_args.is_empty() {
                let mut removed = branches.removed_reads.borrow_mut();
                for r_id in right_args.iter() {
                    if let ArgumentData::Expr(arg) =
                        ast.argument_data(ast.get_node_in_sub_range(r_id))
                    {
                        equiv::record_removed_expr_reads(ast, arg, branches.flags, &mut removed);
                    }
                }
            }
            let span = span.get(ast);
            let object =
                conditional_ref(ast, branches, span, test, left_obj, right_obj, false, false);
            lm.set_object(ast, object);
            left.set_span(ast, span);
            left.set_pure(ast, pure);
            Some(Expr::CallExpression(left))
        }
        _ => None,
    }
}

/// Whether a `/* #__PURE__ */` annotation comes right before the
/// conditional at `span`. It annotates the call at the start of the test,
/// as in `/* #__PURE__ */ f() ? g(1) : g(2)`. A call factored out of the
/// branches takes the span of the conditional, so the annotation would mark
/// it, and not the test, as pure.
fn annotated_test(ast: &Ast<'_>, span: LazySpan) -> bool {
    !ast.comments().is_empty() && pure_annotation(ast, span.get(ast))
}

/// Factors common `new` calls on a stable local constructor across conditional
/// branches: `c ? new F(a) : new F(b)` -> `new F(c ? a : b)`.
fn factor_new(
    ast: &mut Ast<'_>,
    branches: &Branches<'_>,
    span: LazySpan,
    test: Expr,
    left: NewExpression,
    right: NewExpression,
) -> Option<Expr> {
    // The factored expression takes the span of the conditional, so it
    // keeps an annotation of the branches by its node flag.
    let pure = equiv::is_annotated(ast, Expr::NewExpression(left));
    if left.type_arguments(ast).is_some()
        || right.type_arguments(ast).is_some()
        || annotated_test(ast, span)
        || pure != equiv::is_annotated(ast, Expr::NewExpression(right))
    {
        return None;
    }
    let left_callee = skip_parentheses(ast, left.callee(ast));
    let right_callee = skip_parentheses(ast, right.callee(ast));
    if !branches
        .flags
        .is_stable_base_non_two_use(left_callee.node_id())
        || !same_read(ast, branches.flags, left_callee, right_callee)
    {
        return None;
    }
    let left_args = left.arguments(ast);
    let right_args = right.arguments(ast);
    let (diff_idx, left_diff, right_diff) = single_diff_arg(ast, branches, left_args, right_args)?;
    {
        let mut removed = branches.removed_reads.borrow_mut();
        removed.push(right_callee.node_id());
        for (i, r_id) in right_args.iter().enumerate() {
            if i != diff_idx
                && let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(r_id))
            {
                equiv::record_removed_expr_reads(ast, arg, branches.flags, &mut removed);
            }
        }
    }
    let span = span.get(ast);
    let merged = conditional_ref(
        ast, branches, span, test, left_diff, right_diff, false, false,
    );
    let mut new_args = Vec::with_capacity(left_args.len());
    for (i, l_id) in left_args.iter().enumerate() {
        if i == diff_idx {
            new_args.push(Argument::Expr(merged));
        } else {
            new_args.push(ast.get_node_in_sub_range(l_id));
        }
    }
    let args = ast.add_sub_range(new_args);
    left.set_arguments(ast, args);
    left.set_span(ast, span);
    left.set_pure(ast, pure);
    Some(Expr::NewExpression(left))
}

/// Factors common trailing sequence items out of conditional branches:
/// - `test ? (a, tail) : (b, tail)` -> `(test ? a : b, tail)`
/// - `test ? (a, tail) : tail` -> `(test && a, tail)`
/// - `test ? tail : (b, tail)` -> `(test || b, tail)`
fn factor_trailing_effect(
    ast: &mut Ast<'_>,
    branches: &Branches<'_>,
    span: LazySpan,
    test: Expr,
    (cons_inner, cons_data): (Expr, ExprData),
    (alt_inner, alt_data): (Expr, ExprData),
) -> Option<Expr> {
    let last_left = match cons_data {
        ExprData::SequenceExpression(sequence) => {
            ast.get_node_in_sub_range(sequence.expressions(ast).iter().next_back()?)
        }
        _ => cons_inner,
    };
    let last_right = match alt_data {
        ExprData::SequenceExpression(sequence) => {
            ast.get_node_in_sub_range(sequence.expressions(ast).iter().next_back()?)
        }
        _ => alt_inner,
    };
    let mut budget = equiv::MAX_NODES;
    if !equiv::expr_eq_budget(ast, last_left, last_right, &mut budget) {
        return None;
    }

    let mut left_items = Vec::new();
    let mut right_items = Vec::new();
    statements::push_expressions(ast, cons_inner, &mut left_items);
    statements::push_expressions(ast, alt_inner, &mut right_items);

    let max_common = left_items.len().min(right_items.len());
    let mut common = 1;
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
            equiv::record_removed_expr_reads(ast, expr, branches.flags, &mut removed);
        }
    }

    let span = span.get(ast);
    let head = match (left_prefix.is_empty(), right_prefix.is_empty()) {
        (false, false) => {
            let left = statements::sequence(ast, left_prefix);
            let right = statements::sequence(ast, right_prefix);
            conditional_ref(ast, branches, span, test, left, right, true, true)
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
    branches: &Branches<'_>,
    span: LazySpan,
    test: Expr,
    left: AssignmentExpression,
    right: AssignmentExpression,
) -> Option<Expr> {
    let operator = left.operator(ast);
    if operator != right.operator(ast) || is_logical_assign(operator) {
        return None;
    }
    let (left_target, right_target) = (left.left(ast), right.left(ast));
    let (is_ident, removed_base, references) = match (
        assigned_target(ast, branches, left_target),
        assigned_target(ast, branches, right_target),
    ) {
        (Some((a, left_ref)), Some((b, right_ref))) if a == b => {
            if operator != AssignmentOperator::Assign
                && !is_effect_free_test(ast, branches, test, 0)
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
    let span = span.get(ast);
    let value = conditional_ref(ast, branches, span, test, first, second, false, false);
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
    branches: &Branches<'_>,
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
    branches: &Branches<'_>,
    member: MemberExpression,
) -> Option<(StableBase<'a>, Option<NodeId>)> {
    let (_, data) = skip_parentheses_data(ast, member.object(ast));
    match data {
        ExprData::ThisExpression(_) if branches.this_stable => Some((StableBase::This, None)),
        ExprData::IdentifierReference(reference)
            if branches.flags.is_stable_base(reference.node_id()) =>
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
    match skip_parentheses_data(ast, expr).1 {
        ExprData::StringLiteral(literal) => {
            Some(StaticKey::String(ast.get_wtf8(literal.value(ast))))
        }
        ExprData::NumericLiteral(literal) => Some(StaticKey::Number(literal.value(ast).to_bits())),
        _ => None,
    }
}

/// Whether `test` cannot mutate local bindings or invoke user code while
/// evaluating, so reading a compound assignment target before `test` is sound.
fn is_effect_free_test(ast: &Ast<'_>, branches: &Branches<'_>, expr: Expr, depth: u32) -> bool {
    if depth >= 16 {
        return false;
    }
    let (expr, data) = skip_parentheses_data(ast, expr);
    if Value::of_data(ast, data).is_some() {
        return true;
    }
    match data {
        ExprData::ThisExpression(_) => branches.this_stable,
        ExprData::IdentifierReference(_) => branches.flags.is_local_ref(expr.node_id()),
        ExprData::UnaryExpression(unary) => match unary.operator(ast) {
            UnaryOperator::LogicalNot | UnaryOperator::Typeof | UnaryOperator::Void => {
                is_effect_free_test(ast, branches, unary.argument(ast), depth + 1)
            }
            _ => false,
        },
        ExprData::BinaryExpression(binary) => {
            let (left, right) = (binary.left(ast), binary.right(ast));
            let op = binary.operator(ast);
            let safe_op = match op {
                BinaryOperator::StrictEqual | BinaryOperator::StrictNotEqual => true,
                BinaryOperator::Equal | BinaryOperator::NotEqual => {
                    matches!(Value::of(ast, left), Some(Value::Null | Value::Undefined))
                        || matches!(Value::of(ast, right), Some(Value::Null | Value::Undefined))
                        || (primitive_type(ast, left).is_some()
                            && primitive_type(ast, right).is_some())
                }
                _ => false,
            };
            safe_op
                && is_effect_free_test(ast, branches, left, depth + 1)
                && is_effect_free_test(ast, branches, right, depth + 1)
        }
        ExprData::LogicalExpression(logical) => {
            is_effect_free_test(ast, branches, logical.left(ast), depth + 1)
                && is_effect_free_test(ast, branches, logical.right(ast), depth + 1)
        }
        ExprData::ConditionalExpression(cond) => {
            is_effect_free_test(ast, branches, cond.test(ast), depth + 1)
                && is_effect_free_test(ast, branches, cond.consequent(ast), depth + 1)
                && is_effect_free_test(ast, branches, cond.alternate(ast), depth + 1)
        }
        _ => !may_have_side_effects(ast, expr),
    }
}

/// The name and reference node that an assignment to a local binding assigns.
fn assigned_target<'a>(
    ast: &Ast<'a>,
    branches: &Branches<'_>,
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
        .flags
        .is_local_ref(node)
        .then(|| (ast.get_utf8(reference.name(ast)), node))
}

/// Builds `test ? true : false` as `!!test`, or as `test` when it is a
/// boolean, and `test ? false : true` as the negation of `test`. With
/// `truthy`, only the truthiness of the result is used, so any constants
/// with different truthiness choose, and `!!test` becomes `test`.
fn boolean_choice(
    ast: &mut Ast<'_>,
    test: Expr,
    [cons_val, alt_val]: [Option<Value<'_>>; 2],
    truthy: bool,
) -> Option<Expr> {
    let constant = |value: Option<Value<'_>>| match value? {
        Value::Boolean(value) => Some(value),
        value if truthy => value.to_boolean(),
        _ => None,
    };
    let (Some(left), Some(right)) = (constant(cons_val), constant(alt_val)) else {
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
#[inline]
fn is_empty_data(ast: &Ast<'_>, data: NodeKindData) -> bool {
    match data {
        NodeKindData::EmptyStatement(_) => true,
        NodeKindData::BlockStatement(block) => block.body(ast).is_empty(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{
        minify_no_mangle, minify_stable, minify_with_comments, minify_with_compress, no_mangle,
    };
    use crate::CompressOptions;

    #[test]
    fn conditional_guards() {
        let output = minify_no_mangle("function f(a,b){return!a?b&&g():g()}");
        assert_eq!(output, "function f(a,b){return(a||b)&&g()}");

        let output = minify_no_mangle("function f(a,b){!a?b&&g():g()}");
        assert_eq!(output, "function f(a,b){(a||b)&&g()}");

        let output = minify_no_mangle("function f(a,b,c){return a||b?g():b||c?g():h()}");
        assert_eq!(output, "function f(a,b,c){return a||b||c?g():h()}");

        let output = minify_no_mangle("function f(a,b){return!a||!b?g():!b?g():1}");
        assert_eq!(output, "function f(a,b){return a&&b?1:g()}");

        let output =
            minify_no_mangle("function f(a,b,c){if(a||b)return 2;if(b||c)return 2;throw 1}");
        assert_eq!(output, "function f(a,b,c){if(a||b||c)return 2;throw 1}");

        let output = minify_no_mangle(
            "function choose(state,gesture){if(state)return\"waiting\";if(!gesture.swipeLength)return\"waiting\";return\"ready\"}",
        );
        assert_eq!(
            output,
            "function choose(state,gesture){return state||!gesture.swipeLength?\"waiting\":\"ready\"}"
        );

        let output = minify_no_mangle(
            "function f(a,b){if(a)return\"waiting\";if(b)return\"waiting\";work()}",
        );
        assert_eq!(output, "function f(a,b){if(a||b)return\"waiting\";work()}");

        let output =
            minify_no_mangle("function f(a,b){return a?\"waiting\":b?\"waiting\":\"ready\"}");
        assert_eq!(output, "function f(a,b){return a||b?\"waiting\":\"ready\"}");

        let output =
            minify_no_mangle("function f(a,b){return a?\"waiting\":b?\"ready\":\"waiting\"}");
        assert_eq!(
            output,
            "function f(a,b){return a||!b?\"waiting\":\"ready\"}"
        );

        let output =
            minify_no_mangle("function f(a,b){return a?b?\"ready\":\"waiting\":\"waiting\"}");
        assert_eq!(output, "function f(a,b){return a&&b?\"ready\":\"waiting\"}");

        let output =
            minify_no_mangle("function f(a,b){return a?b?\"waiting\":\"ready\":\"waiting\"}");
        assert_eq!(
            output,
            "function f(a,b){return a&&!b?\"ready\":\"waiting\"}"
        );

        let output = minify_no_mangle("function f(a,b){return a?0:b?-0:1}");
        assert_eq!(output, "function f(a,b){return a?0:b?-0:1}");

        let output = minify_no_mangle("function f(a,b){return a?1n:b?2n:3n}");
        assert_eq!(output, "function f(a,b){return a?1n:b?2n:3n}");

        let output = minify_no_mangle("function f(a,x,y){return a?0:x+y?1:0}");
        assert_eq!(output, "function f(a,x,y){return a?0:x+y?1:0}");

        let output =
            minify_no_mangle("function f(a,b){return a()?\"waiting\":b()?\"ready\":\"waiting\"}");
        assert_eq!(
            output,
            "function f(a,b){return a()||!b()?\"waiting\":\"ready\"}"
        );

        let output = minify_no_mangle("function f(a,b){return a?g(a):b?g(a):h()}");
        assert_eq!(output, "function f(a,b){return a||b?g(a):h()}");

        let output = minify_no_mangle("function f(a,b){return a?b?g(a):h():h()}");
        assert_eq!(output, "function f(a,b){return a&&b?g(a):h()}");

        let output = minify_no_mangle("function f(a,b){return a?g(a):b?h():g(a)}");
        assert_eq!(output, "function f(a,b){return a||!b?g(a):h()}");

        let output = minify_no_mangle("function f(a,b){return a?g(a):b?g(b):h()}");
        assert_eq!(output, "function f(a,b){return a?g(a):b?g(b):h()}");

        let output = minify_no_mangle("function f(a,b){if(a)g.h();else if(b)g.h()}");
        assert_eq!(output, "function f(a,b){(a||b)&&g.h()}");

        let output = minify_no_mangle("function f(a,b){return a?x:b&&x}");
        assert_eq!(output, "function f(a,b){return a?x:b&&x}");

        let output =
            minify_no_mangle("function f(a,b){function g(){return h(1)}return a?g():b?g():3}");
        assert_eq!(
            output,
            "function f(a,b){function g(){return h(1)}return a?g():b?g():3}"
        );

        let output = minify_no_mangle("function f(a,b){function g(){h(1)}if(a)g();else if(b)g()}");
        assert_eq!(output, "function f(a,b){function g(){h(1)}a?g():b&&g()}");

        let output =
            minify_with_comments("function f(b){void(skip?/*#__PURE__*/load():b?load():0)}");
        assert_eq!(output, "function f(o){skip||o&&load()}");
    }

    #[test]
    fn conditional_property_assignments() {
        let output = minify_no_mangle(
            "function f(x,obj){x===1?obj.result=1:x===2?obj.result=2:obj.result=0}",
        );
        assert_eq!(output, "function f(x,obj){obj.result=x===1?1:x===2?2:0}");

        let output = minify_no_mangle("function f(x){x===1?this.result=1:this.result=0}");
        assert_eq!(output, "function f(x){this.result=x===1?1:0}");

        let output = minify_no_mangle(
            "class B extends A{constructor(x){super()?this.result=1:this.result=0}}",
        );
        assert_eq!(
            output,
            "class B extends A{constructor(x){super()?this.result=1:this.result=0}}"
        );

        let output = minify_no_mangle("function f(x,obj){x?obj[\"a-b\"]=1:obj[\"a-b\"]=2}");
        assert_eq!(output, "function f(x,obj){obj[\"a-b\"]=x?1:2}");

        let output = minify_no_mangle("function f(x,obj){x?obj[0]=1:obj[0]=2}");
        assert_eq!(output, "function f(x,obj){obj[0]=x?1:2}");

        let output =
            minify_no_mangle("function f(x){const obj={};x?obj.result=1:obj.result=2;return obj}");
        assert_eq!(
            output,
            "function f(x){let obj={};return obj.result=x?1:2,obj}"
        );

        let output = minify_no_mangle("function f(x,obj){x?obj.result+=1:obj.result+=2}");
        assert_eq!(output, "function f(x,obj){x?obj.result+=1:obj.result+=2}");

        let output = minify_no_mangle("function f(x,obj){(obj=other)?obj.result=1:obj.result=2}");
        assert_eq!(
            output,
            "function f(x,obj){(obj=other)?obj.result=1:obj.result=2}"
        );

        let output = minify_no_mangle("function f(x,obj,k){x?obj[k()]=1:obj[k()]=2}");
        assert_eq!(output, "function f(x,obj,k){x?obj[k()]=1:obj[k()]=2}");

        let output = minify_no_mangle("function f(x){x?g.result=1:g.result=2}");
        assert_eq!(output, "function f(x){x?g.result=1:g.result=2}");

        let no_collapse = CompressOptions {
            collapse_vars: false,
            ..CompressOptions::default()
        };
        let output = minify_with_compress(
            "function f(x,obj){x?obj.result=1:obj.result=2}",
            no_collapse,
        );
        assert_eq!(output, "function f(x,obj){obj.result=x?1:2}");
    }

    #[test]
    fn conditional_trailing_effects() {
        let output = minify_no_mangle("function f(x){if(x){a();done()}else{b();done()}}");
        assert_eq!(output, "function f(x){x?a():b(),done()}");

        let output = minify_no_mangle("function f(x){return x?(a(),done()):(b(),done())}");
        assert_eq!(output, "function f(x){return x?a():b(),done()}");

        let output = minify_no_mangle("function f(x){if(x){a();c();done()}else{b();c();done()}}");
        assert_eq!(output, "function f(x){x?a():b(),c(),done()}");

        let output = minify_no_mangle("function f(x){if(x){a();done()}else{done()}}");
        assert_eq!(output, "function f(x){x&&a(),done()}");

        let output = minify_no_mangle("function f(x){if(x){done()}else{b();done()}}");
        assert_eq!(output, "function f(x){x||b(),done()}");

        let output = minify_no_mangle("function f(x){return x?(a(),()=>1):(b(),()=>1)}");
        assert_eq!(output, "function f(x){return x?(a(),()=>1):(b(),()=>1)}");

        let output = minify_no_mangle("function f(x){return x?(a(),class{}):(b(),class{})}");
        assert_eq!(
            output,
            "function f(x){return x?(a(),class{}):(b(),class{})}"
        );

        let output = minify_no_mangle("function f(x){let t=[];if(x){a();g(t)}else{b();g(t)}}");
        assert_eq!(output, "function f(x){x?a():b(),g([])}");

        let output = minify_no_mangle("function f(x,y){let t=[y];if(x){a();g(t)}else{b();g(t)}}");
        assert_eq!(output, "function f(x,y){let t=[y];x?a():b(),g(t)}");
    }

    #[test]
    fn throw_conditionals() {
        let no_mangle = no_mangle();

        let input = "function f(a){if(a)throw Error('a');else throw Error('b')}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(a){throw a?Error(\"a\"):Error(\"b\")}");

        let output = minify_stable("function f(a){if(a)throw x;throw y}", &no_mangle);
        assert_eq!(output, "function f(a){throw a?x:y}");
    }

    #[test]
    fn computed_member_ternary() {
        let no_mangle = no_mangle();

        let input = "function f(c,i,j){const x=get();return c?x[i]:x[j]}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(c,i,j){return get()[c?i:j]}");

        let output = minify_stable("function f(c,i,j){return c?this[i]:this[j]}", &no_mangle);
        assert_eq!(output, "function f(c,i,j){return this[c?i:j]}");

        let input = "function f(c,i,j){const x=get();return (c?x[i]:x[j])()}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function f(c,i,j){let x=get();return(c?x[i]:x[j])()}"
        );

        let input = "function f(c,i,j){const x=get();return delete (c?x[i]:x[j])}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function f(c,i,j){let x=get();return delete(c?x[i]:x[j])}"
        );
    }

    #[test]
    fn conditional_wrapper_factoring() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(c,a,b){return c?a.length:b.length}", &no_mangle);
        assert_eq!(output, "function f(c,a,b){return(c?a:b).length}");

        let output = minify_stable("function f(c,a,b){return c?a.x:b.x}", &no_mangle);
        assert_eq!(output, "function f(c,a,b){return c?a.x:b.x}");

        let output = minify_stable("function f(c,a,b){return c?a[0]:b[0]}", &no_mangle);
        assert_eq!(output, "function f(c,a,b){return(c?a:b)[0]}");

        let output = minify_stable("function f(c,a,b){return(c?a.fn:b.fn)()}", &no_mangle);
        assert_eq!(output, "function f(c,a,b){return(c?a.fn:b.fn)()}");

        let output = minify_stable(
            "function f(c,a,b){return delete(c?a.foo:b.foo)}",
            &no_mangle,
        );
        assert_eq!(output, "function f(c,a,b){return delete(c?a.foo:b.foo)}");

        let output = minify_stable(
            "class B extends A{m(c,b){return c?super.foo:b.foo}}",
            &no_mangle,
        );
        assert_eq!(
            output,
            "class B extends A{m(c,b){return c?super.foo:b.foo}}"
        );

        let output = minify_stable(
            "function f(c,a,b){function g(x){return x}return c?g(a):g(b)}",
            &no_mangle,
        );
        assert_eq!(output, "function f(c,a,b){return c?a:b}");

        let output = minify_stable("function f(c,g,a,b){return c?g(a):g(b)}", &no_mangle);
        assert_eq!(output, "function f(c,g,a,b){return g(c?a:b)}");

        let output = minify_stable("function f(c,g,x,a,b){return c?g(x,a):g(x,b)}", &no_mangle);
        assert_eq!(output, "function f(c,g,x,a,b){return g(x,c?a:b)}");

        let output = minify_stable(
            "function f(c,g,a,b){return c?g(h(),a):g(h(),b)}",
            &no_mangle,
        );
        assert_eq!(output, "function f(c,g,a,b){return c?g(h(),a):g(h(),b)}");

        let output = minify_stable(
            "function f(c,g,a,b){return c?g(a,h()):g(b,h())}",
            &no_mangle,
        );
        assert_eq!(output, "function f(c,g,a,b){return g(c?a:b,h())}");

        let output = minify_stable("function f(c,a,b){return c?u(a):u(b)}", &no_mangle);
        assert_eq!(output, "function f(c,a,b){return c?u(a):u(b)}");

        let output = minify_stable(
            "function f(c,a,b,x,y){return c?a.run(x,y):b.run(x,y)}",
            &no_mangle,
        );
        assert_eq!(output, "function f(c,a,b,x,y){return(c?a:b).run(x,y)}");

        let output = minify_stable(
            "function f(c,F,a,b){return c?new F(a):new F(b)}",
            &no_mangle,
        );
        assert_eq!(output, "function f(c,F,a,b){return new F(c?a:b)}");

        let output = minify_stable("function f(r,e){r===1?e+='a':e+='b';return e}", &no_mangle);
        assert_eq!(output, "function f(r,e){return e+=r===1?\"a\":\"b\"}");

        let output = minify_stable(
            "function f(r,e){r!=null?e+='a':e+='b';return e}",
            &no_mangle,
        );
        assert_eq!(output, "function f(r,e){return e+=r!=null?\"a\":\"b\"}");
    }
}
