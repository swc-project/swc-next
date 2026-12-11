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
    Ast, Expr, ExprData, GetSpan, LogicalExpression, LogicalOperator, Span, UnaryExpression,
    UnaryOperator,
};

use super::{
    Compressor, IdSet, NodeId,
    comparisons::negated_comparison,
    conditionals::{chain, not},
    reduce, statements,
    types::{PrimitiveType, primitive_type},
    value::{Value, skip_parentheses},
};

/// Bits of `Compressor::node_flags`.
pub(super) type Flags = u8;
/// Only the truthiness of the value is used.
pub(super) const TRUTHY: Flags = 1 << 0;
/// The value is not used.
pub(super) const UNUSED: Flags = 1 << 1;
/// A truthiness position where `a || b` needs parentheses.
pub(super) const AND_OPERAND: Flags = 1 << 2;
/// The operand of `!`.
pub(super) const NEGATED: Flags = 1 << 3;
/// Mask for the lower 4 context bits.
const CONTEXT_MASK: Flags = 0x0F;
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
    #[inline]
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
/// position with `flags`, as `mark_expression_contexts` marks them when
/// `child` reads its context; see `Context::at`. Rewrites that compress an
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
    #[inline]
    fn context_flags(&self, id: NodeId) -> Flags {
        self.node_flags.get(id.index()).copied().unwrap_or(0) & CONTEXT_MASK
    }

    /// Returns and clears the context flags recorded for `id`.
    #[inline]
    pub(super) fn take_context_flags(&mut self, id: NodeId) -> Flags {
        let Some(slot) = self.node_flags.get_mut(id.index()) else {
            return 0;
        };
        let flags = *slot & CONTEXT_MASK;
        if flags != 0 {
            *slot &= !CONTEXT_MASK;
        }
        flags
    }

    /// Returns how the value of `id` is used, and forgets it.
    #[inline]
    pub(super) fn take_context(&mut self, id: NodeId) -> Context {
        Context::from_flags(self.take_context_flags(id))
    }

    /// Marks the operands of an expression whose values are used only for
    /// their truthiness, or not at all.
    pub(super) fn mark_expression_contexts(&mut self, ast: &Ast<'_>, node: Expr, data: ExprData) {
        match data {
            ExprData::UnaryExpression(unary) => {
                if unary.operator(ast) == UnaryOperator::LogicalNot {
                    self.mark(ast, unary.argument(ast), TRUTHY | NEGATED);
                }
            }
            ExprData::ConditionalExpression(conditional) => {
                self.mark_truthy(ast, conditional.test(ast));
                let flags = self.context_flags(node.node_id());
                if flags & UNUSED != 0 {
                    self.mark_unused(ast, conditional.consequent(ast));
                    self.mark_unused(ast, conditional.alternate(ast));
                } else if flags & TRUTHY != 0 {
                    self.mark_truthy(ast, conditional.consequent(ast));
                    self.mark_truthy(ast, conditional.alternate(ast));
                }
            }
            // The left operand of `??` is used for more than its truthiness.
            ExprData::LogicalExpression(logical) => {
                let flags = self.context_flags(node.node_id());
                if flags & TRUTHY == 0 {
                    return;
                }
                let operator = logical.operator(ast);
                if operator != LogicalOperator::NullishCoalescing {
                    self.mark_truthy(ast, logical.left(ast));
                }
                if flags & UNUSED != 0 {
                    self.mark_unused(ast, logical.right(ast));
                } else {
                    self.mark_truthy(ast, logical.right(ast));
                }
                if operator != LogicalOperator::Or {
                    self.mark_and_operand(ast, logical.left(ast));
                    self.mark_and_operand(ast, logical.right(ast));
                }
            }
            ExprData::SequenceExpression(sequence) => {
                let flags = self.context_flags(node.node_id());
                let unused = flags & UNUSED != 0;
                let truthy = flags & TRUTHY != 0;
                let items = sequence.expressions(ast);
                let count = items.len();
                for (index, id) in items.iter().enumerate() {
                    let item = ast.get_node_in_sub_range(id);
                    if unused || index + 1 < count {
                        self.mark_unused(ast, item);
                    } else if truthy {
                        self.mark_truthy(ast, item);
                    }
                }
            }
            _ => {}
        }
    }

    /// Adds `flags` to the context of `expr`. Only the expressions that
    /// read their context are marked.
    #[inline]
    pub(super) fn mark(&mut self, ast: &Ast<'_>, mut expr: Expr, flags: Flags) {
        let mut data = ast.expr_data(expr);
        while let ExprData::ParenthesizedExpression(parenthesized) = data {
            expr = parenthesized.expression(ast);
            data = ast.expr_data(expr);
        }
        // A call can become the value of its function (`iife`), and a member
        // read on a literal can fold to its selected element or property.
        let markable = match data {
            ExprData::UnaryExpression(unary) => unary.operator(ast) == UnaryOperator::LogicalNot,
            ExprData::ConditionalExpression(_)
            | ExprData::LogicalExpression(_)
            | ExprData::SequenceExpression(_) => true,
            ExprData::CallExpression(_) => self.options.inline || self.options.pristine_globals,
            ExprData::MemberExpression(_) => self.options.evaluate,
            _ => false,
        };
        if markable {
            self.set_node_flag(expr.node_id(), flags);
        }
    }

    #[inline]
    pub(super) fn mark_truthy(&mut self, ast: &Ast<'_>, expr: Expr) {
        self.mark(ast, expr, TRUTHY);
    }

    /// Marks a position whose value is not used.
    #[inline]
    pub(super) fn mark_unused(&mut self, ast: &Ast<'_>, expr: Expr) {
        self.mark(ast, expr, TRUTHY | UNUSED);
    }

    /// Marks a truthiness position where `a || b` needs parentheses.
    #[inline]
    fn mark_and_operand(&mut self, ast: &Ast<'_>, expr: Expr) {
        self.mark(ast, expr, AND_OPERAND);
    }

    /// Shortens a logical negation: `!!a` becomes `a` when only the
    /// truthiness of the result is used or `a` is a boolean, and `!(a && b)`
    /// becomes `!a || !b` when that prints shorter. `!!(a && b)` becomes
    /// `!!a && b` for a boolean `b`; see `to_boolean`.
    ///
    /// The operand of `!` is not rewritten as `!a || !b`, so `!!(a && b)`
    /// is seen as a whole.
    pub(super) fn compress_not(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        unary: UnaryExpression,
        context: Context,
    ) -> Option<Expr> {
        let truthy = context.truthy;
        let argument = skip_parentheses(ast, unary.argument(ast));
        if let ExprData::UnaryExpression(inner) = ast.expr_data(argument)
            && inner.operator(ast) == UnaryOperator::LogicalNot
        {
            let value = inner.argument(ast);
            if truthy || is_boolean(ast, value) {
                return Some(value);
            }
            let (left, right, operator) = logical_operands(ast, skip_parentheses(ast, value))?;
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
            return Some(boolean_operands(ast, span, left, right, operator, 1));
        }
        if context.negated {
            return None;
        }
        let (left, right, operator) = logical_operands(ast, argument)?;
        // A `||` result needs parentheses in an operand of `&&` and of
        // most other operators; only some truthiness positions are known to
        // be safe. A value that is not a truthiness is rarely an operand.
        let flipped = flip(operator);
        let parentheses = if context.or_safe || flipped == LogicalOperator::And {
            0
        } else {
            2
        };
        let cost = de_morgan_cost(ast, left, right, operator, truthy, None, None, 0) + parentheses;
        // `!(a && b)` is three characters longer than `a && b`.
        if cost >= 3 {
            return None;
        }
        let span = node.span(ast);
        Some(de_morgan(ast, span, left, right, operator, truthy, 0))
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

impl Branches<'_> {
    /// Shortens `test ? consequent : alternate` with a constant branch,
    /// such as `a ? !1 : b` to `!a && b`, or with a branch that reads the
    /// test again, such as `a ? b : a` to `a && b`. With `truthy`, only the
    /// truthiness of the result is used.
    pub(super) fn rewrite(
        self,
        ast: &mut Ast<'_>,
        span: Span,
        [test, consequent, alternate]: [Expr; 3],
        truthy: bool,
    ) -> Option<Expr> {
        if self.booleans
            && let Some(expr) = boolean_branch(ast, span, test, consequent, alternate, truthy)
        {
            return Some(expr);
        }
        read_branch(ast, self, span, test, consequent, alternate)
    }
}

/// Rewrites `a ? a : b` as `a || b`, and `a ? b : a` as `a && b`, for a
/// read `a` in `local_references`; the second read of `a` is removed, and it
/// cannot throw or run code after the first one. Also rewrites
/// `a ? b || c : c` as `a && b || c`.
fn read_branch(
    ast: &mut Ast<'_>,
    branches: Branches<'_>,
    span: Span,
    test: Expr,
    consequent: Expr,
    alternate: Expr,
) -> Option<Expr> {
    // `a ? b || c : c` is `a && b || c`: `c` is read once, at the same
    // point, either way.
    if let ExprData::LogicalExpression(logical) = ast.expr_data(skip_parentheses(ast, consequent))
        && logical.operator(ast) == LogicalOperator::Or
        && same_name(ast, logical.right(ast), alternate)
    {
        let left = logical.left(ast);
        let guarded = chain(ast, span, test, left, LogicalOperator::And);
        return Some(chain(ast, span, guarded, alternate, LogicalOperator::Or));
    }
    let local_references = branches.local_references;
    let (operator, other, removed) = if same_read(ast, local_references, test, consequent) {
        (LogicalOperator::Or, alternate, consequent)
    } else if same_read(ast, local_references, test, alternate) {
        (LogicalOperator::And, consequent, alternate)
    } else {
        return None;
    };
    let removed = skip_parentheses(ast, removed).node_id();
    branches.removed_reads.borrow_mut().push(removed);
    Some(chain(ast, span, test, other, operator))
}

/// Whether `left` and `right` are reads of the same local binding.
pub(super) fn same_read(
    ast: &Ast<'_>,
    local_references: &IdSet<NodeId>,
    left: Expr,
    right: Expr,
) -> bool {
    let (left, right) = (skip_parentheses(ast, left), skip_parentheses(ast, right));
    local_references.contains(left.node_id())
        && local_references.contains(right.node_id())
        && same_name(ast, left, right)
}

/// Whether `left` and `right` are references to the same name.
fn same_name(ast: &Ast<'_>, left: Expr, right: Expr) -> bool {
    let (ExprData::IdentifierReference(a), ExprData::IdentifierReference(b)) = (
        ast.expr_data(skip_parentheses(ast, left)),
        ast.expr_data(skip_parentheses(ast, right)),
    ) else {
        return false;
    };
    ast.get_utf8(a.name(ast)) == ast.get_utf8(b.name(ast))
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
    span: Span,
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
    let (when, other, negated, constant_length) =
        match (constant(ast, consequent), constant(ast, alternate)) {
            (Some(_), Some(_)) => return None,
            (Some(false), None) => (LogicalOperator::And, alternate, true, consequent),
            (None, Some(true)) => (LogicalOperator::Or, consequent, true, alternate),
            (Some(true), None) => (LogicalOperator::Or, alternate, false, consequent),
            (None, Some(false)) => (LogicalOperator::And, consequent, false, alternate),
            (None, None) => return None,
        };
    // The result is the test when it decides; it must then be a boolean.
    let convert = !negated && !truthy && !is_boolean(ast, test);
    // The operator replaces `?` and `:`.
    let removed = 2 * i32::from(test_parenthesized(ast, test))
        + expression_length(ast, constant_length, true);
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
    Some(chain(ast, span, test, other, when))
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

/// Approximate printed length of a constant branch.
pub(super) fn expression_length(ast: &Ast<'_>, expr: Expr, booleans: bool) -> i32 {
    Value::of(ast, expr)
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
    negation_cost(ast, test, true, Some(operator), Some(other), 0)
        + 2 * i32::from(parenthesized_in(ast, expr, Some(other)))
        - 2 * i32::from(parenthesized_in(ast, expr, Some(operator)))
}

/// Builds the shortest negation of `expr`. With `truthy`, only the
/// truthiness of the result is used, so `!a` negates to `a`.
pub(super) fn negate(ast: &mut Ast<'_>, expr: Expr, truthy: bool) -> Expr {
    negate_in(ast, expr, truthy, None, None)
}

/// Whether negating `expr`, which only needs its truthiness, prints
/// shorter than `expr`.
pub(super) fn negation_shortens(ast: &Ast<'_>, expr: Expr) -> bool {
    negation_cost(ast, expr, true, None, None, 0) < 0
}

/// Builds `test && expr`, or `test || expr` when `when` is false, as a value
/// that is unused. The test is negated and the operator switched when that
/// prints shorter, as in `a || b()` for `!a && b()`. The switch can change
/// the truthiness of the result, so the value must be unused.
pub(super) fn guard(ast: &mut Ast<'_>, span: Span, test: Expr, expr: Expr, when: bool) -> Expr {
    let operator = if when {
        LogicalOperator::And
    } else {
        LogicalOperator::Or
    };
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
    result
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
    let inner = skip_parentheses(ast, expr);
    if let Some((left, right, operator)) = logical_operands(ast, inner) {
        if de_morgan_cost(ast, left, right, operator, truthy, old, new, depth)
            < wrap_cost(ast, inner, old)
        {
            return de_morgan(ast, span, left, right, operator, truthy, depth);
        }
        return not(ast, span, expr);
    }
    match ast.expr_data(inner) {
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
    let expr = skip_parentheses(ast, expr);
    if let Some((left, right, operator)) = logical_operands(ast, expr) {
        return de_morgan_cost(ast, left, right, operator, truthy, old, new, depth)
            .min(wrap_cost(ast, expr, old));
    }
    match ast.expr_data(expr) {
        ExprData::UnaryExpression(unary)
            if unary.operator(ast) == UnaryOperator::LogicalNot
                && (truthy || is_boolean(ast, unary.argument(ast))) =>
        {
            let argument = unary.argument(ast);
            -1 - 2 * i32::from(parenthesized_in_unary(ast, argument))
                + 2 * i32::from(parenthesized_in(ast, argument, new))
        }
        // `a < b` negates to `a >= b` for strings, one character longer.
        ExprData::BinaryExpression(binary)
            if let Some(negated) = negated_comparison(ast, binary) =>
        {
            negated.as_str().len() as i32 - binary.operator(ast).as_str().len() as i32
        }
        ExprData::SequenceExpression(sequence) => {
            let last = sequence.expressions(ast).iter().next_back().unwrap();
            let last = ast.get_node_in_sub_range(last);
            negation_cost(ast, last, truthy, None, None, depth + 1)
        }
        _ => wrap_cost(ast, expr, old),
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

/// The cost of `!expr`.
fn wrap_cost(ast: &Ast<'_>, expr: Expr, old: Option<LogicalOperator>) -> i32 {
    1 + 2 * i32::from(parenthesized_in_unary(ast, expr))
        - 2 * i32::from(parenthesized_in(ast, expr, old))
}

/// The operands and operator of `a && b` or `a || b`.
fn logical_operands(ast: &Ast<'_>, expr: Expr) -> Option<(Expr, Expr, LogicalOperator)> {
    match ast.expr_data(expr) {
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
    match ast.expr_data(skip_parentheses(ast, expr)) {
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
        ast.expr_data(skip_parentheses(ast, expr)),
        ExprData::ConditionalExpression(_)
            | ExprData::AssignmentExpression(_)
            | ExprData::SequenceExpression(_)
            | ExprData::ArrowFunctionExpression(_)
            | ExprData::YieldExpression(_)
    )
}

/// Whether `expr` needs parentheses as the operand of a unary operator.
fn parenthesized_in_unary(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(
        ast.expr_data(skip_parentheses(ast, expr)),
        ExprData::BinaryExpression(_)
            | ExprData::LogicalExpression(_)
            | ExprData::ConditionalExpression(_)
            | ExprData::AssignmentExpression(_)
            | ExprData::SequenceExpression(_)
            | ExprData::ArrowFunctionExpression(_)
            | ExprData::YieldExpression(_)
    )
}
