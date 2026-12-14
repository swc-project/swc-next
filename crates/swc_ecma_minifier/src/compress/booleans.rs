//! Boolean and truthiness-context shortening (`booleans`).
//!
//! Simplifies expressions where only truthiness matters (conditions, `!`
//! operands, discarded values) and picks the shortest equivalent negation.
//!
//! ```js
//! // Before
//! if (!!a) {}
//! if (!(!a && b == c)) {}
//! const x = a ? false : b;
//!
//! // After
//! if (a) {}
//! if (a || b != c) {}
//! const x = !a && b;
//! ```

use std::cell::RefCell;

use swc_next_ecma_ast::{
    Ast, BinaryOperator, Expr, ExprData, GetSpan, IdentifierReference, LogicalExpression,
    LogicalOperator, Span, UnaryExpression, UnaryOperator,
};

use super::{
    Compressor, IdSet, NodeId,
    comparisons::{is_typeof_undefined, negated_comparison},
    conditionals::{chain, not},
    reduce, statements,
    types::{PrimitiveType, primitive_type},
    value::{Value, skip_parentheses, skip_parentheses_data},
};

/// Context and position flags passed through `Compressor::traverse_expr`,
/// `collapse_vars`, and `iife::Substitute`.
///
/// - bits `0..=3`: expression value-use context (`TRUTHY`, `UNUSED`,
///   `AND_OPERAND`, `NEGATED`).
/// - bits `4..=7`: position flags (`REFERENCE_POSITION`, `KEPT_MEMBER`,
///   `TYPEOF_MEMBER`, `NAMING_POSITION`).
pub(super) type Flags = u8;
/// Only the truthiness of the value is used.
pub(super) const TRUTHY: Flags = 1 << 0;
/// The value is not used.
pub(super) const UNUSED: Flags = 1 << 1;
/// A truthiness position where `a || b` needs parentheses.
pub(super) const AND_OPERAND: Flags = 1 << 2;
/// The operand of `!`.
pub(super) const NEGATED: Flags = 1 << 3;
/// Conditional, logical, sequence, or inlined call in a callee, tag, `delete`,
/// or `typeof` position where a reference keeps its receiver.
pub(super) const REFERENCE_POSITION: Flags = 1 << 4;
/// Member expression used as a callee, tag, or `delete` operand.
pub(super) const KEPT_MEMBER: Flags = 1 << 5;
/// Member expression used as a `typeof` operand.
pub(super) const TYPEOF_MEMBER: Flags = 1 << 6;
/// Value in a position that gives its name to an anonymous function or class.
pub(super) const NAMING_POSITION: Flags = 1 << 7;

/// How the value of an expression is used.
#[derive(Clone, Copy, Default)]
pub(super) struct Context {
    /// Only the truthiness of the value is used.
    pub(super) truthy: bool,
    /// The value is not used.
    pub(super) unused: bool,
    /// The expression is the operand of `!`.
    negated: bool,
    /// `a || b` needs no parentheses in place of the expression.
    or_safe: bool,
}

impl Context {
    /// The context of an expression that reads its context, at a position
    /// with `flags`.
    #[inline(always)]
    pub(super) fn from_flags(flags: Flags) -> Self {
        let truthy = flags & TRUTHY != 0;
        let negated = flags & NEGATED != 0;
        Self {
            truthy,
            unused: flags & UNUSED != 0,
            negated,
            or_safe: truthy && flags & AND_OPERAND == 0 && !negated,
        }
    }

    /// The context of `expr` at a position with `flags`, as `exit_contexts`
    /// returns it: only the expressions that read their context have one.
    pub(super) fn at(ast: &Ast<'_>, expr: Expr, flags: Flags) -> Self {
        if reads_context(ast, expr) {
            Self::from_flags(flags)
        } else {
            Self::default()
        }
    }

    /// The flags of the position that this context describes.
    pub(super) fn flags(self) -> Flags {
        let mut flags = 0;
        if self.truthy {
            flags |= TRUTHY;
        }
        if self.unused {
            flags |= UNUSED;
        }
        if self.negated {
            flags |= NEGATED;
        }
        if self.truthy && !self.negated && !self.or_safe {
            flags |= AND_OPERAND;
        }
        flags
    }
}

/// Whether the rewrites of `expr` depend on how its value is used.
fn reads_context(ast: &Ast<'_>, expr: Expr) -> bool {
    match ast.expr_data(skip_parentheses(ast, expr)) {
        ExprData::UnaryExpression(unary) => unary.operator(ast) == UnaryOperator::LogicalNot,
        ExprData::ConditionalExpression(_)
        | ExprData::LogicalExpression(_)
        | ExprData::SequenceExpression(_) => true,
        _ => false,
    }
}

/// The flags of the position of `child`, an operand of `parent` at a
/// position with `flags`, as `traverse_expr` propagates them when `child`
/// reads its context; see `Context::at`. Rewrites that compress an
/// expression again after the traversal left it, or that move a value to
/// the position, use this to find the context that the traversal would have
/// used.
pub(super) fn child_flags(ast: &Ast<'_>, parent: Expr, flags: Flags, child: Expr) -> Flags {
    if !reads_context(ast, parent) {
        return 0;
    }
    let truthy = flags & TRUTHY != 0;
    let unused = flags & UNUSED != 0;
    let is = |operand: Expr| {
        skip_parentheses(ast, operand).node_id() == skip_parentheses(ast, child).node_id()
    };
    match ast.expr_data(skip_parentheses(ast, parent)) {
        ExprData::UnaryExpression(unary) if is(unary.argument(ast)) => TRUTHY | NEGATED,
        ExprData::ConditionalExpression(conditional) => {
            if is(conditional.test(ast)) {
                TRUTHY
            } else if unused {
                TRUTHY | UNUSED
            } else if truthy {
                TRUTHY
            } else {
                0
            }
        }
        ExprData::LogicalExpression(logical) if truthy => {
            let operator = logical.operator(ast);
            let mut child_flags = 0;
            if is(logical.left(ast)) {
                if operator != LogicalOperator::NullishCoalescing {
                    child_flags |= TRUTHY;
                }
            } else if unused {
                child_flags |= TRUTHY | UNUSED;
            } else {
                child_flags |= TRUTHY;
            }
            if operator != LogicalOperator::Or {
                child_flags |= AND_OPERAND;
            }
            child_flags
        }
        ExprData::SequenceExpression(sequence) => {
            let last = sequence.expressions(ast).iter().next_back();
            let is_last = last.is_some_and(|id| is(ast.get_node_in_sub_range(id)));
            if unused || !is_last {
                TRUTHY | UNUSED
            } else if truthy {
                TRUTHY
            } else {
                0
            }
        }
        _ => 0,
    }
}

/// Logical expressions nested deeper than this are negated as a whole.
const MAX_DEPTH: u32 = 16;

/// A cost that no rewrite chooses.
const UNBOUNDED: i32 = i32::MAX / 4;

impl Compressor {
    /// Shortens a logical negation: `!!a` becomes `a` when only the
    /// truthiness of the result is used or `a` is a boolean, and `!(a && b)`
    /// becomes `!a || !b` when that prints shorter. `!!(a && b)` becomes
    /// `!!a && b` for a boolean `b`; see `to_boolean`.
    ///
    /// The operand of `!` is not rewritten as `!a || !b`, so `!!(a && b)`
    /// is seen as a whole.
    #[inline]
    pub(super) fn compress_not(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        unary: UnaryExpression,
        context: Context,
    ) -> Option<Expr> {
        let (_, arg_data) = skip_parentheses_data(ast, unary.argument(ast));
        self.compress_not_arg(ast, node, arg_data, context)
    }

    pub(super) fn compress_not_arg(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        arg_data: ExprData,
        context: Context,
    ) -> Option<Expr> {
        let truthy = context.truthy;
        match arg_data {
            ExprData::UnaryExpression(inner)
                if inner.operator(ast) == UnaryOperator::LogicalNot =>
            {
                let value = inner.argument(ast);
                if truthy || is_boolean(ast, value) {
                    return Some(value);
                }
                let (left, right, operator) =
                    logical_operands_data(ast, skip_parentheses_data(ast, value).1)?;
                let parentheses = if context.or_safe || operator == LogicalOperator::And {
                    0
                } else {
                    2
                };
                // `!!(a)` is four characters longer than `a`.
                let cost = boolean_cost(ast, left, 1) + boolean_cost(ast, right, 1) + parentheses;
                if cost >= 4 {
                    return None;
                }
                let span = node.span(ast);
                Some(boolean_operands(ast, span, left, right, operator, 1))
            }
            ExprData::LogicalExpression(logical)
                if !context.negated
                    && logical.operator(ast) != LogicalOperator::NullishCoalescing =>
            {
                let operator = logical.operator(ast);
                let (left, right) = (logical.left(ast), logical.right(ast));
                // A `||` result needs parentheses in an operand of `&&` and of
                // most other operators; only some truthiness positions are known to
                // be safe. A value that is not a truthiness is rarely an operand.
                let flipped = flip(operator);
                let parentheses = if context.or_safe || flipped == LogicalOperator::And {
                    0
                } else {
                    2
                };
                let cost =
                    de_morgan_cost(ast, left, right, operator, truthy, None, None, 0) + parentheses;
                // `!(a && b)` is three characters longer than `a && b`.
                if cost >= 3 {
                    return None;
                }
                let span = node.span(ast);
                Some(de_morgan(ast, span, left, right, operator, truthy, 0))
            }
            _ => None,
        }
    }
}

/// The rewrites of a conditional expression whose branches are final.
#[derive(Clone, Copy)]
pub(super) struct Branches<'a> {
    /// Rewrite a constant branch; see `boolean_branch`.
    pub(super) booleans: bool,
    /// Factor common trailing effects out of conditional branches.
    pub(super) sequences: bool,
    /// References to local bindings. A read may be removed after a read of
    /// the same binding; see `read_branch`.
    pub(super) local_references: &'a IdSet<NodeId>,
    /// Local identifier references whose value is initialized and never
    /// reassigned, safe to evaluate before a conditional test.
    pub(super) stable_bases: &'a IdSet<NodeId>,
    /// References to movable local functions that have exactly two live uses,
    /// so dropping one call would trigger `reduce_funcs` only on a second pass.
    pub(super) two_use_functions: &'a IdSet<NodeId>,
    /// Whether `this` is initialized in the current function (false inside a
    /// derived class constructor and arrows nested in it).
    pub(super) this_stable: bool,
    /// Receives the reads that conditional rewrites remove.
    pub(super) removed_reads: &'a RefCell<RemovedReads>,
    /// Tracks remaining plain writes of uninitialized single-read local
    /// bindings as `conditionals::hoist_assignment` merges them.
    pub(super) single_writes: &'a RefCell<super::collapse::SingleWrites>,
    /// Keep anonymous functions and classes in the assignments that name
    /// them; see `CompressOptions::keep_fn_names` and `keep_class_names`.
    pub(super) keep_names: (bool, bool),
}

/// The repeated reads of local bindings that `read_branch` removed, for
/// `collapse_vars`; see `Collapse::pairs`.
#[derive(Default)]
pub(super) struct RemovedReads {
    reads: IdSet<NodeId>,
    /// The number of removals, which tells a caller whether a compression
    /// removed a read.
    len: usize,
}

impl RemovedReads {
    pub(super) fn push(&mut self, read: NodeId) {
        self.reads.insert(read);
        self.len += 1;
    }

    pub(super) fn len(&self) -> usize {
        self.len
    }

    pub(super) fn contains(&self, read: NodeId) -> bool {
        self.reads.contains(read)
    }
}

/// Span either already loaded or fetched lazily from a `NodeId` only when a
/// rewrite triggers.
#[derive(Clone, Copy)]
pub(super) enum LazySpan {
    Known(Span),
    Node(NodeId),
}

impl LazySpan {
    #[inline]
    pub(super) fn get(self, ast: &Ast<'_>) -> Span {
        match self {
            Self::Known(span) => span,
            Self::Node(id) => ast.span(id),
        }
    }
}

impl Branches<'_> {
    /// Shortens `test ? consequent : alternate` with a constant branch,
    /// such as `a ? !1 : b` to `!a && b`, or with a branch that reads the
    /// test again, such as `a ? b : a` to `a && b`. With `truthy`, only the
    /// truthiness of the result is used.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn rewrite_parts(
        &self,
        ast: &mut Ast<'_>,
        span: LazySpan,
        [test, consequent, alternate]: [Expr; 3],
        (cons_inner, cons_data): (Expr, ExprData),
        (alt_inner, alt_data): (Expr, ExprData),
        values: [Option<Value<'_>>; 2],
        booleans: bool,
        truthy: bool,
    ) -> Option<Expr> {
        if booleans
            && (values[0].is_some() || values[1].is_some())
            && let Some(expr) =
                boolean_branch(ast, span, test, consequent, alternate, values, truthy)
        {
            return Some(expr);
        }
        read_branch(
            ast,
            self,
            span,
            test,
            consequent,
            alternate,
            (cons_inner, cons_data),
            (alt_inner, alt_data),
        )
    }
}

/// Rewrites `a ? a : b` as `a || b`, and `a ? b : a` as `a && b`, for a
/// read `a` in `local_references`; the second read of `a` is removed, and it
/// cannot throw or run code after the first one. Also rewrites
/// `a ? b || c : c` as `a && b || c`.
#[allow(clippy::too_many_arguments)]
fn read_branch(
    ast: &mut Ast<'_>,
    branches: &Branches<'_>,
    span: LazySpan,
    test: Expr,
    consequent: Expr,
    alternate: Expr,
    (cons_inner, cons_data): (Expr, ExprData),
    (alt_inner, alt_data): (Expr, ExprData),
) -> Option<Expr> {
    // `a ? b || c : c` is `a && b || c`: `c` is read once, at the same
    // point, either way.
    if let ExprData::LogicalExpression(logical) = cons_data
        && let ExprData::IdentifierReference(alt_ident) = alt_data
        && logical.operator(ast) == LogicalOperator::Or
    {
        let (rhs, rhs_data) = skip_parentheses_data(ast, logical.right(ast));
        if let ExprData::IdentifierReference(rhs_ident) = rhs_data
            && same_ident_name(ast, rhs_ident, alt_ident)
        {
            let dropped = rhs.node_id();
            if branches.local_references.contains(dropped) {
                branches.removed_reads.borrow_mut().push(dropped);
            }
            let left = logical.left(ast);
            let span = span.get(ast);
            let guarded = chain(ast, span, test, left, LogicalOperator::And);
            return Some(chain(ast, span, guarded, alternate, LogicalOperator::Or));
        }
    }
    let cons_ident = match cons_data {
        ExprData::IdentifierReference(ident) => Some(ident),
        _ => None,
    };
    let alt_ident = match alt_data {
        ExprData::IdentifierReference(ident) => Some(ident),
        _ => None,
    };
    if cons_ident.is_none() && alt_ident.is_none() {
        return None;
    }
    let (test_inner, test_data) = skip_parentheses_data(ast, test);
    let ExprData::IdentifierReference(test_ident) = test_data else {
        return None;
    };
    let local_references = branches.local_references;
    if !local_references.contains(test_inner.node_id()) {
        return None;
    }
    let (operator, other, removed) = if let Some(cons_ident) = cons_ident
        && same_ident_name(ast, test_ident, cons_ident)
        && local_references.contains(cons_inner.node_id())
    {
        (LogicalOperator::Or, alternate, cons_inner.node_id())
    } else if let Some(alt_ident) = alt_ident
        && same_ident_name(ast, test_ident, alt_ident)
        && local_references.contains(alt_inner.node_id())
    {
        (LogicalOperator::And, consequent, alt_inner.node_id())
    } else {
        return None;
    };
    branches.removed_reads.borrow_mut().push(removed);
    Some(chain(ast, span.get(ast), test, other, operator))
}

#[inline]
fn same_ident_name(ast: &Ast<'_>, a: IdentifierReference, b: IdentifierReference) -> bool {
    let a_name = a.name(ast);
    let b_name = b.name(ast);
    a_name == b_name
        || (a_name.len() == b_name.len() && ast.get_utf8(a_name) == ast.get_utf8(b_name))
}

/// Whether `left` and `right` are reads of the same local binding.
pub(super) fn same_read(
    ast: &Ast<'_>,
    local_references: &IdSet<NodeId>,
    left: Expr,
    right: Expr,
) -> bool {
    let (left, left_data) = skip_parentheses_data(ast, left);
    let ExprData::IdentifierReference(a) = left_data else {
        return false;
    };
    let (right, right_data) = skip_parentheses_data(ast, right);
    let ExprData::IdentifierReference(b) = right_data else {
        return false;
    };
    let a_name = a.name(ast);
    let b_name = b.name(ast);
    if a_name.len() != b_name.len() {
        return false;
    }
    if !local_references.contains(left.node_id()) || !local_references.contains(right.node_id()) {
        return false;
    }
    a_name == b_name || ast.get_utf8(a_name) == ast.get_utf8(b_name)
}

/// Rewrites `test ? consequent : alternate` with a constant branch as a
/// logical expression, when that prints no longer. With `truthy`, only the
/// truthiness of the result is used.
///
/// `a ? !1 : b` becomes `!a && b`, and `a ? b : !0` becomes `!a || b`.
/// `a ? !0 : b` becomes `!!a || b`, and `a ? b : !1` becomes `!!a && b`, or
/// `a || b` and `a && b` for a boolean `a` or in a truthiness position.
/// Forms of the same length are chosen too, as the old SWC minifier does;
/// the logical forms compress better.
fn boolean_branch(
    ast: &mut Ast<'_>,
    span: LazySpan,
    test: Expr,
    consequent: Expr,
    alternate: Expr,
    [cons_val, alt_val]: [Option<Value<'_>>; 2],
    truthy: bool,
) -> Option<Expr> {
    let constant = |value: Option<Value<'_>>| match value? {
        Value::Boolean(value) => Some(value),
        value if truthy => value.to_boolean(),
        _ => None,
    };
    let (when, other, negated, constant_val) = match (constant(cons_val), constant(alt_val)) {
        (Some(_), Some(_)) => return None,
        (Some(false), None) => (LogicalOperator::And, alternate, true, cons_val),
        (None, Some(true)) => (LogicalOperator::Or, consequent, true, alt_val),
        (Some(true), None) => (LogicalOperator::Or, alternate, false, cons_val),
        (None, Some(false)) => (LogicalOperator::And, consequent, false, alt_val),
        (None, None) => return None,
    };
    // The result is the test when it decides; it must then be a boolean.
    let convert = !negated && !truthy && !is_boolean(ast, test);
    // The operator replaces `?` and `:`.
    let removed = 2 * i32::from(test_parenthesized(ast, test)) + value_length(constant_val, true);
    let test_cost = if negated {
        negation_cost(ast, test, truthy, None, Some(when), 0)
    } else if convert {
        boolean_cost(ast, test, 0) + 2 * i32::from(parenthesized_in(ast, test, Some(when)))
    } else {
        2 * i32::from(parenthesized_in(ast, test, Some(when)))
    };
    let added = test_cost + 2 * i32::from(parenthesized_in(ast, other, Some(when)));
    if added > removed {
        return None;
    }
    let test = if negated {
        negate_in(ast, test, truthy, None, Some(when))
    } else if convert {
        to_boolean(ast, test)
    } else {
        test
    };
    Some(chain(ast, span.get(ast), test, other, when))
}

/// Builds the shortest expression whose value is the boolean of `expr`:
/// `!!expr`, `expr` for a boolean, or `!!a && b` for `a && b` with a
/// boolean `b`.
pub(super) fn to_boolean(ast: &mut Ast<'_>, expr: Expr) -> Expr {
    to_boolean_at(ast, expr, 0)
}

fn to_boolean_at(ast: &mut Ast<'_>, expr: Expr, depth: u32) -> Expr {
    if is_boolean(ast, expr) {
        return expr;
    }
    let span = expr.span(ast);
    if let Some((left, right, operator)) = logical_operands(ast, skip_parentheses(ast, expr))
        && depth < MAX_DEPTH
        && boolean_cost(ast, left, depth + 1) + boolean_cost(ast, right, depth + 1) < 4
    {
        return boolean_operands(ast, span, left, right, operator, depth + 1);
    }
    let negated = not(ast, span, expr);
    not(ast, span, negated)
}

/// Builds `left operator right` with both operands converted to booleans.
fn boolean_operands(
    ast: &mut Ast<'_>,
    span: Span,
    left: Expr,
    right: Expr,
    operator: LogicalOperator,
    depth: u32,
) -> Expr {
    let left = to_boolean_at(ast, left, depth);
    let right = to_boolean_at(ast, right, depth);
    chain(ast, span, left, right, operator)
}

/// The printed length that `to_boolean` adds to `expr`.
fn boolean_cost(ast: &Ast<'_>, expr: Expr, depth: u32) -> i32 {
    if is_boolean(ast, expr) {
        return 0;
    }
    let wrapped = 2 + 2 * i32::from(parenthesized_in_unary(ast, expr));
    match logical_operands(ast, skip_parentheses(ast, expr)) {
        Some((left, right, _)) if depth < MAX_DEPTH => {
            wrapped.min(boolean_cost(ast, left, depth + 1) + boolean_cost(ast, right, depth + 1))
        }
        _ => wrapped,
    }
}

/// Approximate printed length of a constant value.
pub(super) fn value_length(value: Option<Value<'_>>, booleans: bool) -> i32 {
    value
        .and_then(|value| reduce::cost(value, booleans))
        .map_or(2, |cost| i32::try_from(cost).unwrap_or(UNBOUNDED))
}

/// Rewrites `a && b`, whose value is unused, as `!a || b` when that prints
/// shorter, and `a || b` as `!a && b`.
pub(super) fn flip_unused_logical(
    ast: &mut Ast<'_>,
    node: Expr,
    logical: LogicalExpression,
) -> Option<Expr> {
    let operator = logical.operator(ast);
    if operator == LogicalOperator::NullishCoalescing {
        return None;
    }
    let (test, expr) = (logical.left(ast), logical.right(ast));
    if flip_cost(ast, test, expr, operator) >= 0 {
        return None;
    }
    let span = node.span(ast);
    Some(guard(
        ast,
        span,
        test,
        expr,
        operator == LogicalOperator::And,
    ))
}

/// The printed length that switching the operator of `test operator expr`
/// and negating `test` adds.
fn flip_cost(ast: &Ast<'_>, test: Expr, expr: Expr, operator: LogicalOperator) -> i32 {
    let other = flip(operator);
    let expr_delta = match skip_parentheses_data(ast, expr).1 {
        ExprData::LogicalExpression(logical) => {
            let inner = logical.operator(ast);
            2 * i32::from(logical_parenthesized(inner, Some(other)))
                - 2 * i32::from(logical_parenthesized(inner, Some(operator)))
        }
        _ => 0,
    };
    if expr_delta >= 0 {
        match ast.expr_data(test) {
            ExprData::UnaryExpression(unary)
                if unary.operator(ast) == UnaryOperator::LogicalNot => {}
            ExprData::LogicalExpression(_)
            | ExprData::SequenceExpression(_)
            | ExprData::ParenthesizedExpression(_) => {}
            ExprData::BinaryExpression(binary)
                if matches!(
                    binary.operator(ast),
                    BinaryOperator::LessThanOrEqual | BinaryOperator::GreaterThanOrEqual
                ) => {}
            _ => return 1,
        }
    }
    negation_cost(ast, test, true, Some(operator), Some(other), 0) + expr_delta
}

/// Builds the shortest negation of `expr`. With `truthy`, only the
/// truthiness of the result is used, so `!a` negates to `a`.
pub(super) fn negate(ast: &mut Ast<'_>, expr: Expr, truthy: bool) -> Expr {
    negate_in(ast, expr, truthy, None, None)
}

/// Whether negating `expr`, which only needs its truthiness, prints
/// shorter than `expr`.
#[inline]
pub(super) fn negation_shortens(ast: &Ast<'_>, expr: Expr) -> bool {
    match ast.expr_data(expr) {
        ExprData::UnaryExpression(unary) => unary.operator(ast) == UnaryOperator::LogicalNot,
        ExprData::LogicalExpression(_)
        | ExprData::SequenceExpression(_)
        | ExprData::ParenthesizedExpression(_) => negation_cost(ast, expr, true, None, None, 0) < 0,
        ExprData::BinaryExpression(binary) => {
            matches!(
                binary.operator(ast),
                BinaryOperator::LessThanOrEqual | BinaryOperator::GreaterThanOrEqual
            ) && primitive_type(ast, binary.left(ast)) == Some(PrimitiveType::String)
                && primitive_type(ast, binary.right(ast)) == Some(PrimitiveType::String)
        }
        _ => false,
    }
}

/// Builds `test && expr`, or `test || expr` when `when` is false, as a value
/// that is unused. The test is negated and the operator switched when that
/// prints shorter, as in `a || b()` for `!a && b()`. The switch can change
/// the truthiness of the result, so the value must be unused.
pub(super) fn guard(ast: &mut Ast<'_>, span: Span, mut test: Expr, expr: Expr, when: bool) -> Expr {
    let mut operator = if when {
        LogicalOperator::And
    } else {
        LogicalOperator::Or
    };
    loop {
        if let ExprData::LogicalExpression(inner) = ast.expr_data(expr)
            && inner.operator(ast) == operator
        {
            let mut result = chain(ast, span, test, expr, operator);
            // Reassociation can split the result at another operand, where the
            // switch can shorten it again, as `flip_unused_logical` would see it.
            // Each switch makes the result shorter, so this ends.
            while let ExprData::LogicalExpression(logical) = ast.expr_data(result)
                && let operator = logical.operator(ast)
                && operator != LogicalOperator::NullishCoalescing
                && let (test, expr) = (logical.left(ast), logical.right(ast))
                && flip_cost(ast, test, expr, operator) < 0
            {
                let other = flip(operator);
                let test = negate_in(ast, test, true, Some(operator), Some(other));
                result = chain(ast, span, test, expr, other);
            }
            return result;
        }
        if flip_cost(ast, test, expr, operator) < 0 {
            let other = flip(operator);
            test = negate_in(ast, test, true, Some(operator), Some(other));
            operator = other;
        } else {
            return Expr::LogicalExpression(ast.logical_expression(span, test, expr, operator));
        }
    }
}

/// Builds the shortest negation of `expr`, which is an operand of the
/// logical operator `old` and whose negation becomes an operand of `new`.
pub(super) fn negate_in(
    ast: &mut Ast<'_>,
    expr: Expr,
    truthy: bool,
    old: Option<LogicalOperator>,
    new: Option<LogicalOperator>,
) -> Expr {
    build(ast, expr, truthy, old, new, 0)
}

/// The printed length that `negate_in` adds to `expr`, with the parentheses
/// that its old and new positions need.
pub(super) fn negation_cost_in(
    ast: &Ast<'_>,
    expr: Expr,
    truthy: bool,
    old: Option<LogicalOperator>,
    new: Option<LogicalOperator>,
) -> i32 {
    negation_cost(ast, expr, truthy, old, new, 0)
}

fn build(
    ast: &mut Ast<'_>,
    expr: Expr,
    truthy: bool,
    old: Option<LogicalOperator>,
    new: Option<LogicalOperator>,
    depth: u32,
) -> Expr {
    let span = expr.span(ast);
    let (_, data) = skip_parentheses_data(ast, expr);
    match data {
        ExprData::LogicalExpression(logical)
            if logical.operator(ast) != LogicalOperator::NullishCoalescing =>
        {
            let operator = logical.operator(ast);
            let (left, right) = (logical.left(ast), logical.right(ast));
            let wrap = 3 - 2 * i32::from(logical_parenthesized(operator, old));
            if de_morgan_cost(ast, left, right, operator, truthy, old, new, depth) < wrap {
                return de_morgan(ast, span, left, right, operator, truthy, depth);
            }
            not(ast, span, expr)
        }
        ExprData::UnaryExpression(unary)
            if unary.operator(ast) == UnaryOperator::LogicalNot
                && (truthy || is_boolean(ast, unary.argument(ast))) =>
        {
            unary.argument(ast)
        }
        // Negated in place, so a recorded `typeof` comparison stays valid.
        ExprData::BinaryExpression(binary) => match negated_comparison(ast, binary) {
            Some(operator) => {
                binary.set_operator(ast, operator);
                Expr::BinaryExpression(binary)
            }
            None => not(ast, span, expr),
        },
        ExprData::SequenceExpression(sequence) => {
            let mut items: Vec<_> = sequence
                .expressions(ast)
                .iter()
                .map(|id| ast.get_node_in_sub_range(id))
                .collect();
            let last = items.len() - 1;
            items[last] = build(ast, items[last], truthy, None, None, depth + 1);
            statements::sequence(ast, &items)
        }
        _ => not(ast, span, expr),
    }
}

/// Builds `!(left operator right)` as the operands negated with the other
/// operator.
fn de_morgan(
    ast: &mut Ast<'_>,
    span: Span,
    left: Expr,
    right: Expr,
    operator: LogicalOperator,
    truthy: bool,
    depth: u32,
) -> Expr {
    let flipped = flip(operator);
    let left = build(ast, left, truthy, Some(operator), Some(flipped), depth + 1);
    let right = build(ast, right, truthy, Some(operator), Some(flipped), depth + 1);
    chain(ast, span, left, right, flipped)
}

/// The printed length that `build` adds to `expr`, with the parentheses
/// that its old and new positions need.
fn negation_cost(
    ast: &Ast<'_>,
    expr: Expr,
    truthy: bool,
    old: Option<LogicalOperator>,
    new: Option<LogicalOperator>,
    depth: u32,
) -> i32 {
    let (_, data) = skip_parentheses_data(ast, expr);
    match data {
        ExprData::LogicalExpression(logical) => {
            let operator = logical.operator(ast);
            let wrap = 3 - 2 * i32::from(logical_parenthesized(operator, old));
            if operator != LogicalOperator::NullishCoalescing {
                return de_morgan_cost(
                    ast,
                    logical.left(ast),
                    logical.right(ast),
                    operator,
                    truthy,
                    old,
                    new,
                    depth,
                )
                .min(wrap);
            }
            wrap
        }
        ExprData::UnaryExpression(unary)
            if unary.operator(ast) == UnaryOperator::LogicalNot
                && (truthy || is_boolean(ast, unary.argument(ast))) =>
        {
            let (_, arg_data) = skip_parentheses_data(ast, unary.argument(ast));
            -1 - 2 * i32::from(parenthesized_in_unary_data(arg_data))
                + 2 * i32::from(parenthesized_in_data(ast, arg_data, new))
        }
        // `a < b` negates to `a >= b` for strings, one character longer.
        ExprData::BinaryExpression(binary) => match binary.operator(ast) {
            BinaryOperator::Equal
            | BinaryOperator::NotEqual
            | BinaryOperator::StrictEqual
            | BinaryOperator::StrictNotEqual => 0,
            BinaryOperator::LessThan | BinaryOperator::GreaterThan => {
                if is_typeof_undefined(ast, binary) {
                    0
                } else if primitive_type(ast, binary.left(ast)) == Some(PrimitiveType::String)
                    && primitive_type(ast, binary.right(ast)) == Some(PrimitiveType::String)
                {
                    1
                } else {
                    3
                }
            }
            BinaryOperator::LessThanOrEqual | BinaryOperator::GreaterThanOrEqual
                if primitive_type(ast, binary.left(ast)) == Some(PrimitiveType::String)
                    && primitive_type(ast, binary.right(ast)) == Some(PrimitiveType::String) =>
            {
                -1
            }
            _ => 3,
        },
        ExprData::SequenceExpression(sequence) => {
            let last = sequence.expressions(ast).iter().next_back().unwrap();
            let last = ast.get_node_in_sub_range(last);
            negation_cost(ast, last, truthy, None, None, depth + 1)
        }
        ExprData::ConditionalExpression(_)
        | ExprData::AssignmentExpression(_)
        | ExprData::ArrowFunctionExpression(_)
        | ExprData::YieldExpression(_) => {
            if old.is_some() {
                1
            } else {
                3
            }
        }
        _ => 1,
    }
}

#[expect(clippy::too_many_arguments)]
fn de_morgan_cost(
    ast: &Ast<'_>,
    left: Expr,
    right: Expr,
    operator: LogicalOperator,
    truthy: bool,
    old: Option<LogicalOperator>,
    new: Option<LogicalOperator>,
    depth: u32,
) -> i32 {
    if depth >= MAX_DEPTH {
        return UNBOUNDED;
    }
    let flipped = flip(operator);
    negation_cost(ast, left, truthy, Some(operator), Some(flipped), depth + 1)
        + negation_cost(ast, right, truthy, Some(operator), Some(flipped), depth + 1)
        + 2 * i32::from(logical_parenthesized(flipped, new))
        - 2 * i32::from(logical_parenthesized(operator, old))
}

/// The operands and operator of `a && b` or `a || b`.
fn logical_operands(ast: &Ast<'_>, expr: Expr) -> Option<(Expr, Expr, LogicalOperator)> {
    logical_operands_data(ast, ast.expr_data(expr))
}

#[inline]
fn logical_operands_data(ast: &Ast<'_>, data: ExprData) -> Option<(Expr, Expr, LogicalOperator)> {
    match data {
        ExprData::LogicalExpression(logical)
            if logical.operator(ast) != LogicalOperator::NullishCoalescing =>
        {
            Some((logical.left(ast), logical.right(ast), logical.operator(ast)))
        }
        _ => None,
    }
}

fn flip(operator: LogicalOperator) -> LogicalOperator {
    match operator {
        LogicalOperator::And => LogicalOperator::Or,
        _ => LogicalOperator::And,
    }
}

fn is_boolean(ast: &Ast<'_>, expr: Expr) -> bool {
    primitive_type(ast, expr) == Some(PrimitiveType::Boolean)
}

/// Whether a logical expression with `operator` needs parentheses as an
/// operand of `parent`.
fn logical_parenthesized(operator: LogicalOperator, parent: Option<LogicalOperator>) -> bool {
    match parent {
        None => false,
        Some(parent) if parent == operator => false,
        Some(LogicalOperator::Or) => operator == LogicalOperator::NullishCoalescing,
        Some(_) => true,
    }
}

/// Whether `expr` needs parentheses as an operand of the logical operator
/// `parent`.
pub(super) fn parenthesized_in(ast: &Ast<'_>, expr: Expr, parent: Option<LogicalOperator>) -> bool {
    if parent.is_none() {
        return false;
    }
    parenthesized_in_data(ast, skip_parentheses_data(ast, expr).1, parent)
}

#[inline]
fn parenthesized_in_data(ast: &Ast<'_>, data: ExprData, parent: Option<LogicalOperator>) -> bool {
    if parent.is_none() {
        return false;
    }
    match data {
        ExprData::LogicalExpression(logical) => {
            logical_parenthesized(logical.operator(ast), parent)
        }
        ExprData::ConditionalExpression(_)
        | ExprData::AssignmentExpression(_)
        | ExprData::SequenceExpression(_)
        | ExprData::ArrowFunctionExpression(_)
        | ExprData::YieldExpression(_) => true,
        _ => false,
    }
}

/// Whether `expr` needs parentheses as the test of a conditional
/// expression.
pub(super) fn test_parenthesized(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(
        skip_parentheses_data(ast, expr).1,
        ExprData::ConditionalExpression(_)
            | ExprData::AssignmentExpression(_)
            | ExprData::SequenceExpression(_)
            | ExprData::ArrowFunctionExpression(_)
            | ExprData::YieldExpression(_)
    )
}

/// Whether `expr` needs parentheses as the operand of a unary operator.
fn parenthesized_in_unary(ast: &Ast<'_>, expr: Expr) -> bool {
    parenthesized_in_unary_data(skip_parentheses_data(ast, expr).1)
}

#[inline]
fn parenthesized_in_unary_data(data: ExprData) -> bool {
    matches!(
        data,
        ExprData::BinaryExpression(_)
            | ExprData::LogicalExpression(_)
            | ExprData::ConditionalExpression(_)
            | ExprData::AssignmentExpression(_)
            | ExprData::SequenceExpression(_)
            | ExprData::ArrowFunctionExpression(_)
            | ExprData::YieldExpression(_)
    )
}
