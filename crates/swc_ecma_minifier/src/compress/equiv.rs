//! Budgeted structural equivalence for simple statements and expressions.
//!
//! Used to share identical switch case bodies and factor common trailing
//! effects out of conditional branches without comparing inner scopes or
//! traversing large subtrees.
//!
//! ```js
//! // Before
//! switch (x) { case 1: return f(); case 2: return f(); }
//! if (x) { a(); done(); } else { b(); done(); }
//!
//! // After
//! switch (x) { case 1: case 2: return f(); }
//! x ? a() : b(), done();
//! ```

use swc_next_ecma_ast::{
    Argument, ArgumentData, AssignmentTarget, AssignmentTargetData, Ast, Expr, ExprData,
    LabelIdentifier, MemberExpression, NodeKindData, ObjectPropertyKindData, PropertyKey,
    PropertyKeyData, SimpleAssignmentTarget, SimpleAssignmentTargetData, Stmt, StmtData, SubRange,
    Visit, VisitWith,
};

use super::{annotations::pure_annotation, booleans::RemovedReads, value::skip_parentheses};
use crate::node_flags::NodeFlags;

/// Maximum AST nodes compared in one equivalence check so comparisons stay O(1).
pub(super) const MAX_NODES: u32 = 32;

/// Whether the first `left_len` statements of `left` and all statements of
/// `right` are structurally identical within `MAX_NODES`, restricted to simple
/// statements without declarations or inner scopes.
pub(super) fn stmt_ranges_eq(
    ast: &Ast<'_>,
    left: SubRange<Stmt>,
    left_len: usize,
    right: SubRange<Stmt>,
) -> bool {
    if left_len != right.len() {
        return false;
    }
    let mut budget = MAX_NODES;
    left.iter().take(left_len).zip(right.iter()).all(|(a, b)| {
        stmt_eq_budget(
            ast,
            ast.get_node_in_sub_range(a),
            ast.get_node_in_sub_range(b),
            &mut budget,
        )
    })
}

/// Whether two expressions are structurally identical within the remaining
/// node `budget`, restricted to simple expressions without inner scopes.
pub(super) fn expr_eq_budget(ast: &Ast<'_>, left: Expr, right: Expr, budget: &mut u32) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    let left = skip_parentheses(ast, left);
    let right = skip_parentheses(ast, right);
    match (ast.expr_data(left), ast.expr_data(right)) {
        (ExprData::NullLiteral(_), ExprData::NullLiteral(_))
        | (ExprData::ThisExpression(_), ExprData::ThisExpression(_)) => true,
        (ExprData::BooleanLiteral(a), ExprData::BooleanLiteral(b)) => a.value(ast) == b.value(ast),
        (ExprData::NumericLiteral(a), ExprData::NumericLiteral(b)) => {
            a.value(ast).to_bits() == b.value(ast).to_bits()
        }
        (ExprData::StringLiteral(a), ExprData::StringLiteral(b)) => {
            ast.get_wtf8(a.value(ast)) == ast.get_wtf8(b.value(ast))
        }
        (ExprData::BigIntLiteral(a), ExprData::BigIntLiteral(b)) => {
            ast.get_utf8(a.raw(ast)) == ast.get_utf8(b.raw(ast))
        }
        (ExprData::IdentifierReference(a), ExprData::IdentifierReference(b)) => {
            ast.get_utf8(a.name(ast)) == ast.get_utf8(b.name(ast))
        }
        (ExprData::PrivateIdentifier(a), ExprData::PrivateIdentifier(b)) => {
            ast.get_utf8(a.name(ast)) == ast.get_utf8(b.name(ast))
        }
        (ExprData::UnaryExpression(a), ExprData::UnaryExpression(b)) => {
            a.operator(ast) == b.operator(ast)
                && expr_eq_budget(ast, a.argument(ast), b.argument(ast), budget)
        }
        (ExprData::UpdateExpression(a), ExprData::UpdateExpression(b)) => {
            a.operator(ast) == b.operator(ast)
                && a.prefix(ast) == b.prefix(ast)
                && simple_target_eq(ast, a.argument(ast), b.argument(ast), budget)
        }
        (ExprData::BinaryExpression(a), ExprData::BinaryExpression(b)) => {
            a.operator(ast) == b.operator(ast)
                && expr_eq_budget(ast, a.left(ast), b.left(ast), budget)
                && expr_eq_budget(ast, a.right(ast), b.right(ast), budget)
        }
        (ExprData::LogicalExpression(a), ExprData::LogicalExpression(b)) => {
            a.operator(ast) == b.operator(ast)
                && expr_eq_budget(ast, a.left(ast), b.left(ast), budget)
                && expr_eq_budget(ast, a.right(ast), b.right(ast), budget)
        }
        (ExprData::ConditionalExpression(a), ExprData::ConditionalExpression(b)) => {
            expr_eq_budget(ast, a.test(ast), b.test(ast), budget)
                && expr_eq_budget(ast, a.consequent(ast), b.consequent(ast), budget)
                && expr_eq_budget(ast, a.alternate(ast), b.alternate(ast), budget)
        }
        (ExprData::SequenceExpression(a), ExprData::SequenceExpression(b)) => {
            let (a, b) = (a.expressions(ast), b.expressions(ast));
            a.len() == b.len()
                && a.iter().zip(b.iter()).all(|(a, b)| {
                    expr_eq_budget(
                        ast,
                        ast.get_node_in_sub_range(a),
                        ast.get_node_in_sub_range(b),
                        budget,
                    )
                })
        }
        (ExprData::MemberExpression(a), ExprData::MemberExpression(b)) => {
            member_eq(ast, a, b, budget)
        }
        (ExprData::CallExpression(a), ExprData::CallExpression(b)) => {
            a.optional(ast) == b.optional(ast)
                && same_purity(ast, left, right)
                && expr_eq_budget(ast, a.callee(ast), b.callee(ast), budget)
                && arguments_eq(ast, a.arguments(ast), b.arguments(ast), budget)
        }
        (ExprData::NewExpression(a), ExprData::NewExpression(b)) => {
            same_purity(ast, left, right)
                && expr_eq_budget(ast, a.callee(ast), b.callee(ast), budget)
                && arguments_eq(ast, a.arguments(ast), b.arguments(ast), budget)
        }
        (ExprData::AssignmentExpression(a), ExprData::AssignmentExpression(b)) => {
            a.operator(ast) == b.operator(ast)
                && assignment_target_eq(ast, a.left(ast), b.left(ast), budget)
                && expr_eq_budget(ast, a.right(ast), b.right(ast), budget)
        }
        (ExprData::ChainExpression(a), ExprData::ChainExpression(b)) => {
            expr_eq_budget(ast, a.expression(ast), b.expression(ast), budget)
        }
        (ExprData::ArrayExpression(a), ExprData::ArrayExpression(b)) => {
            let (a, b) = (a.elements(ast), b.elements(ast));
            a.len() == b.len()
                && a.iter().zip(b.iter()).all(|(a, b)| {
                    match (ast.get_node_in_sub_range(a), ast.get_node_in_sub_range(b)) {
                        (None, None) => true,
                        (Some(a), Some(b)) => argument_eq(ast, a, b, budget),
                        _ => false,
                    }
                })
        }
        (ExprData::ObjectExpression(a), ExprData::ObjectExpression(b)) => {
            let (a, b) = (a.properties(ast), b.properties(ast));
            a.len() == b.len()
                && a.iter().zip(b.iter()).all(|(a, b)| {
                    match (
                        ast.object_property_kind_data(ast.get_node_in_sub_range(a)),
                        ast.object_property_kind_data(ast.get_node_in_sub_range(b)),
                    ) {
                        (
                            ObjectPropertyKindData::ObjectProperty(a),
                            ObjectPropertyKindData::ObjectProperty(b),
                        ) => {
                            a.kind(ast) == b.kind(ast)
                                && a.computed(ast) == b.computed(ast)
                                && a.shorthand(ast) == b.shorthand(ast)
                                && !a.method(ast)
                                && !b.method(ast)
                                && property_key_eq(ast, a.key(ast), b.key(ast), budget)
                                && expr_eq_budget(ast, a.value(ast), b.value(ast), budget)
                        }
                        (
                            ObjectPropertyKindData::SpreadElement(a),
                            ObjectPropertyKindData::SpreadElement(b),
                        ) => expr_eq_budget(ast, a.argument(ast), b.argument(ast), budget),
                        _ => false,
                    }
                })
        }
        (ExprData::TemplateLiteral(a), ExprData::TemplateLiteral(b)) => {
            let (a_quasis, b_quasis) = (a.quasis(ast), b.quasis(ast));
            let (a_exprs, b_exprs) = (a.expressions(ast), b.expressions(ast));
            a_quasis.len() == b_quasis.len()
                && a_exprs.len() == b_exprs.len()
                && a_quasis.iter().zip(b_quasis.iter()).all(|(a, b)| {
                    let (a, b) = (ast.get_node_in_sub_range(a), ast.get_node_in_sub_range(b));
                    ast.get_utf8(a.raw(ast)) == ast.get_utf8(b.raw(ast))
                        && a.is_cooked_undefined(ast) == b.is_cooked_undefined(ast)
                        && (a.is_cooked_undefined(ast)
                            || ast.get_wtf8(a.cooked(ast)) == ast.get_wtf8(b.cooked(ast)))
                })
                && a_exprs.iter().zip(b_exprs.iter()).all(|(a, b)| {
                    expr_eq_budget(
                        ast,
                        ast.get_node_in_sub_range(a),
                        ast.get_node_in_sub_range(b),
                        budget,
                    )
                })
        }
        (ExprData::AwaitExpression(a), ExprData::AwaitExpression(b)) => {
            expr_eq_budget(ast, a.argument(ast), b.argument(ast), budget)
        }
        _ => false,
    }
}

/// Whether both calls or both `new` expressions have a `/* #__PURE__ */`
/// annotation, or neither has one. One copy can replace the other only then:
/// an unused annotated call can be dropped.
pub(super) fn same_purity(ast: &Ast<'_>, left: Expr, right: Expr) -> bool {
    is_annotated(ast, left) == is_annotated(ast, right)
}

/// Whether the call or `new` expression `expr` is marked as pure, by its
/// node flag, which an earlier pass sets from the annotation, or by a
/// `/* #__PURE__ */` comment right before it.
pub(super) fn is_annotated(ast: &Ast<'_>, expr: Expr) -> bool {
    let marked = match ast.expr_data(expr) {
        ExprData::CallExpression(call) => call.pure(ast),
        ExprData::NewExpression(new) => new.pure(ast),
        _ => false,
    };
    marked || pure_annotation(ast, ast.span(expr.node_id()))
}

fn stmt_eq_budget(ast: &Ast<'_>, left: Stmt, right: Stmt, budget: &mut u32) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    match (ast.stmt_data(left), ast.stmt_data(right)) {
        (StmtData::EmptyStatement(_), StmtData::EmptyStatement(_)) => true,
        (StmtData::ReturnStatement(a), StmtData::ReturnStatement(b)) => {
            match (a.argument(ast), b.argument(ast)) {
                (None, None) => true,
                (Some(a), Some(b)) => expr_eq_budget(ast, a, b, budget),
                _ => false,
            }
        }
        (StmtData::ThrowStatement(a), StmtData::ThrowStatement(b)) => {
            expr_eq_budget(ast, a.argument(ast), b.argument(ast), budget)
        }
        (StmtData::BreakStatement(a), StmtData::BreakStatement(b)) => {
            opt_label_eq(ast, a.label(ast), b.label(ast))
        }
        (StmtData::ContinueStatement(a), StmtData::ContinueStatement(b)) => {
            opt_label_eq(ast, a.label(ast), b.label(ast))
        }
        (StmtData::ExpressionStatement(a), StmtData::ExpressionStatement(b)) => {
            expr_eq_budget(ast, a.expression(ast), b.expression(ast), budget)
        }
        _ => false,
    }
}

fn opt_label_eq(
    ast: &Ast<'_>,
    left: Option<LabelIdentifier>,
    right: Option<LabelIdentifier>,
) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(a), Some(b)) => ast.get_utf8(a.name(ast)) == ast.get_utf8(b.name(ast)),
        _ => false,
    }
}

fn member_eq(
    ast: &Ast<'_>,
    left: MemberExpression,
    right: MemberExpression,
    budget: &mut u32,
) -> bool {
    left.computed(ast) == right.computed(ast)
        && left.optional(ast) == right.optional(ast)
        && expr_eq_budget(ast, left.object(ast), right.object(ast), budget)
        && property_key_eq(ast, left.property(ast), right.property(ast), budget)
}

fn property_key_eq(ast: &Ast<'_>, left: PropertyKey, right: PropertyKey, budget: &mut u32) -> bool {
    match (ast.property_key_data(left), ast.property_key_data(right)) {
        (PropertyKeyData::IdentifierName(a), PropertyKeyData::IdentifierName(b)) => {
            ast.get_utf8(a.name(ast)) == ast.get_utf8(b.name(ast))
        }
        (PropertyKeyData::Expr(a), PropertyKeyData::Expr(b)) => expr_eq_budget(ast, a, b, budget),
        _ => false,
    }
}

fn arguments_eq(
    ast: &Ast<'_>,
    left: SubRange<Argument>,
    right: SubRange<Argument>,
    budget: &mut u32,
) -> bool {
    left.len() == right.len()
        && left.iter().zip(right.iter()).all(|(a, b)| {
            argument_eq(
                ast,
                ast.get_node_in_sub_range(a),
                ast.get_node_in_sub_range(b),
                budget,
            )
        })
}

fn argument_eq(ast: &Ast<'_>, left: Argument, right: Argument, budget: &mut u32) -> bool {
    match (ast.argument_data(left), ast.argument_data(right)) {
        (ArgumentData::Expr(a), ArgumentData::Expr(b)) => expr_eq_budget(ast, a, b, budget),
        (ArgumentData::SpreadElement(a), ArgumentData::SpreadElement(b)) => {
            expr_eq_budget(ast, a.argument(ast), b.argument(ast), budget)
        }
        _ => false,
    }
}

fn assignment_target_eq(
    ast: &Ast<'_>,
    left: AssignmentTarget,
    right: AssignmentTarget,
    budget: &mut u32,
) -> bool {
    match (
        ast.assignment_target_data(left),
        ast.assignment_target_data(right),
    ) {
        (
            AssignmentTargetData::SimpleAssignmentTarget(a),
            AssignmentTargetData::SimpleAssignmentTarget(b),
        ) => simple_target_eq(ast, a, b, budget),
        _ => false,
    }
}

fn simple_target_eq(
    ast: &Ast<'_>,
    left: SimpleAssignmentTarget,
    right: SimpleAssignmentTarget,
    budget: &mut u32,
) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    match (
        ast.simple_assignment_target_data(left),
        ast.simple_assignment_target_data(right),
    ) {
        (
            SimpleAssignmentTargetData::IdentifierReference(a),
            SimpleAssignmentTargetData::IdentifierReference(b),
        ) => ast.get_utf8(a.name(ast)) == ast.get_utf8(b.name(ast)),
        (
            SimpleAssignmentTargetData::MemberExpression(a),
            SimpleAssignmentTargetData::MemberExpression(b),
        ) => member_eq(ast, a, b, budget),
        _ => false,
    }
}

/// Records all local identifier references inside `expr` as removed reads, so
/// `collapse_vars` can collapse bindings left with a single remaining read.
pub(super) fn record_removed_expr_reads(
    ast: &Ast<'_>,
    expr: Expr,
    flags: &NodeFlags,
    removed: &mut RemovedReads,
) {
    let mut collector = ReadCollector {
        ast,
        flags,
        removed,
    };
    expr.visit_with(&mut collector);
}

/// Records all local identifier references inside `stmts` as removed reads.
pub(super) fn record_removed_stmt_reads(
    ast: &Ast<'_>,
    stmts: &[Stmt],
    flags: &NodeFlags,
    removed: &mut RemovedReads,
) {
    let mut collector = ReadCollector {
        ast,
        flags,
        removed,
    };
    for &stmt in stmts {
        stmt.visit_with(&mut collector);
    }
}

/// Records all local identifier references inside the first `len` statements of
/// `stmts` as removed reads.
pub(super) fn record_removed_stmt_range_reads(
    ast: &Ast<'_>,
    stmts: SubRange<Stmt>,
    len: usize,
    flags: &NodeFlags,
    removed: &mut RemovedReads,
) {
    let mut collector = ReadCollector {
        ast,
        flags,
        removed,
    };
    for id in stmts.iter().take(len) {
        ast.get_node_in_sub_range(id).visit_with(&mut collector);
    }
}

struct ReadCollector<'a, 'b> {
    ast: &'b Ast<'a>,
    flags: &'b NodeFlags,
    removed: &'b mut RemovedReads,
}

impl<'a> Visit<'a> for ReadCollector<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData) {
        if let NodeKindData::IdentifierReference(reference) = node {
            let id = reference.node_id();
            if self.flags.is_local_ref(id) {
                self.removed.push(id);
            }
        }
    }
}

/// Whether `expr` reads a function binding with two uses, which moves to the
/// remaining use only on the next pass when a rewrite removes one.
pub(super) fn reads_two_use_func(ast: &Ast<'_>, expr: Expr, flags: &NodeFlags) -> bool {
    struct Finder<'a, 'b> {
        ast: &'b Ast<'a>,
        flags: &'b NodeFlags,
        found: bool,
    }
    impl<'a> Visit<'a> for Finder<'a, '_> {
        const VISIT_TS_TYPES: bool = false;
        fn ast(&self) -> &Ast<'a> {
            self.ast
        }
        fn enter_node(&mut self, node: NodeKindData) {
            if let NodeKindData::IdentifierReference(reference) = node
                && self.flags.is_two_use_func(reference.node_id())
            {
                self.found = true;
            }
        }
    }
    let mut finder = Finder {
        ast,
        flags,
        found: false,
    };
    expr.visit_with(&mut finder);
    finder.found
}
