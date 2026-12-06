//! Replacement of user-defined global constants.
//!
//! The reads that `CompressOptions::defines` replaces are found before the
//! traversal, so the reduction treats them as constants, and the traversal
//! replaces exactly these reads when it exits them. Their parents are folded
//! afterwards in the same pass.

use std::collections::BTreeMap;

use rustc_hash::FxHashMap;
use swc_next_allocator::wtf8::Wtf8;
use swc_next_ecma_ast::{
    AssignmentTargetData, Ast, BindingPattern, BindingPatternData, Expr, ExprData,
    ForStatementLeft, ForStatementLeftData, NodeId, NodeKindData, SimpleAssignmentTarget,
    SimpleAssignmentTargetData, UnaryOperator,
};

use super::{calls::property_name, reduce::Constant, value::skip_parentheses};
use crate::{DefineValue, id_set::IdSet};

/// The definitions, split into names and property chains.
pub(super) struct Defines<'o> {
    /// Definitions of global names.
    pub(super) names: FxHashMap<&'o str, Constant>,
    /// Definitions of property chains, as the root name, the property names,
    /// and the constant.
    pub(super) chains: Vec<(&'o str, Vec<&'o str>, Constant)>,
}

impl<'o> Defines<'o> {
    /// Splits `defines` and adds its strings to the AST.
    pub(super) fn new(ast: &mut Ast<'_>, defines: &'o BTreeMap<String, DefineValue>) -> Self {
        let mut names = FxHashMap::default();
        let mut chains = Vec::new();
        for (key, value) in defines {
            let constant = match value {
                DefineValue::Null => Constant::Null,
                DefineValue::Boolean(value) => Constant::Boolean(*value),
                DefineValue::Number(value) => Constant::Number(*value),
                DefineValue::String(value) => Constant::String(ast.add_wtf8(Wtf8::from_str(value))),
            };
            let mut parts = key.split('.');
            let root = parts.next().unwrap_or_default();
            let properties: Vec<_> = parts.collect();
            if properties.is_empty() {
                names.insert(root, constant);
            } else {
                chains.push((root, properties, constant));
            }
        }
        Self { names, chains }
    }

    /// Whether a chain definition starts with `name`.
    pub(super) fn is_chain_root(&self, name: &str) -> bool {
        self.chains.iter().any(|(root, _, _)| *root == name)
    }

    /// Finds the property reads that a chain definition replaces. `roots`
    /// holds the unshadowed global reads that can start a chain.
    ///
    /// The arena is scanned once, without walking the tree.
    pub(super) fn chain_reads(
        &self,
        ast: &Ast<'_>,
        roots: &IdSet<NodeId>,
    ) -> Vec<(NodeId, Constant)> {
        // The member accesses and calls of optional chains, which are kept.
        let mut in_chain = IdSet::default();
        for index in 0..ast.node_count() {
            if let NodeKindData::ChainExpression(chain) = ast.kind_data(NodeId::from_usize(index)) {
                let mut expr = chain.expression(ast);
                loop {
                    expr = skip_parentheses(ast, expr);
                    in_chain.insert(expr.node_id());
                    expr = match ast.expr_data(expr) {
                        ExprData::MemberExpression(member) => member.object(ast),
                        ExprData::CallExpression(call) => call.callee(ast),
                        _ => break,
                    };
                }
            }
        }
        let mut reads = Vec::new();
        for index in 0..ast.node_count() {
            let node = NodeId::from_usize(index);
            let NodeKindData::MemberExpression(member) = ast.kind_data(node) else {
                continue;
            };
            if in_chain.contains(node) {
                continue;
            }
            let Some(constant) = self.chains.iter().find_map(|(root, properties, constant)| {
                matches_chain(ast, Expr::MemberExpression(member), root, properties, roots)
                    .then_some(*constant)
            }) else {
                continue;
            };
            reads.push((node, constant));
        }
        reads
    }
}

/// Finds the reads that writes and `delete` operands keep: each target
/// and the receivers it reads, such as `a.b` and `a` in `a.b.c = 1` and
/// `delete a.b.c`. Replacing a receiver with a constant would write to or
/// delete a property of a primitive.
///
/// The arena is scanned once, without walking the tree.
pub(super) fn kept_reads(ast: &Ast<'_>) -> Vec<NodeId> {
    let mut kept = Vec::new();
    for index in 0..ast.node_count() {
        let node = NodeId::from_usize(index);
        match ast.kind_data(node) {
            NodeKindData::AssignmentExpression(assignment) => {
                if let AssignmentTargetData::SimpleAssignmentTarget(target) =
                    ast.assignment_target_data(assignment.left(ast))
                {
                    keep_target(ast, target, &mut kept);
                }
            }
            NodeKindData::UpdateExpression(update) => {
                keep_target(ast, update.argument(ast), &mut kept)
            }
            NodeKindData::ForInStatement(statement) => {
                keep_left(ast, statement.left(ast), &mut kept)
            }
            NodeKindData::ForOfStatement(statement) => {
                keep_left(ast, statement.left(ast), &mut kept)
            }
            NodeKindData::ArrayPattern(pattern) => {
                for id in pattern.elements(ast).iter() {
                    if let Some(element) = ast.get_node_in_sub_range(id) {
                        keep_pattern(ast, element, &mut kept);
                    }
                }
            }
            NodeKindData::BindingProperty(property) => {
                keep_pattern(ast, property.value(ast), &mut kept)
            }
            NodeKindData::AssignmentPattern(pattern) => {
                keep_pattern(ast, pattern.left(ast), &mut kept)
            }
            NodeKindData::BindingRestElement(rest) => {
                keep_pattern(ast, rest.argument(ast), &mut kept)
            }
            NodeKindData::UnaryExpression(unary)
                if unary.operator(ast) == UnaryOperator::Delete =>
            {
                keep_chain(ast, unary.argument(ast), &mut kept);
            }
            _ => {}
        }
    }
    kept
}

fn keep_left(ast: &Ast<'_>, left: ForStatementLeft, kept: &mut Vec<NodeId>) {
    if let ForStatementLeftData::AssignmentTarget(target) = ast.for_statement_left_data(left)
        && let AssignmentTargetData::SimpleAssignmentTarget(target) =
            ast.assignment_target_data(target)
    {
        keep_target(ast, target, kept);
    }
}

fn keep_pattern(ast: &Ast<'_>, pattern: BindingPattern, kept: &mut Vec<NodeId>) {
    if let BindingPatternData::SimpleAssignmentTarget(target) = ast.binding_pattern_data(pattern) {
        keep_target(ast, target, kept);
    }
}

fn keep_target(ast: &Ast<'_>, target: SimpleAssignmentTarget, kept: &mut Vec<NodeId>) {
    if let SimpleAssignmentTargetData::MemberExpression(member) =
        ast.simple_assignment_target_data(target)
    {
        keep_chain(ast, Expr::MemberExpression(member), kept);
    }
}

/// Keeps `expr` and the objects of its member accesses, also in an optional
/// chain.
fn keep_chain(ast: &Ast<'_>, mut expr: Expr, kept: &mut Vec<NodeId>) {
    loop {
        expr = skip_parentheses(ast, expr);
        kept.push(expr.node_id());
        expr = match ast.expr_data(expr) {
            ExprData::MemberExpression(member) => member.object(ast),
            ExprData::ChainExpression(chain) => chain.expression(ast),
            _ => return,
        };
    }
}

/// Whether `expr` reads `root.properties` without optional links, from a read
/// in `roots`.
fn matches_chain(
    ast: &Ast<'_>,
    mut expr: Expr,
    root: &str,
    properties: &[&str],
    roots: &IdSet<NodeId>,
) -> bool {
    for property in properties.iter().rev() {
        let ExprData::MemberExpression(member) = ast.expr_data(skip_parentheses(ast, expr)) else {
            return false;
        };
        if member.optional(ast) || property_name(ast, member) != Some(property) {
            return false;
        }
        expr = member.object(ast);
    }
    matches!(ast.expr_data(skip_parentheses(ast, expr)), ExprData::IdentifierReference(reference)
        if roots.contains(reference.node_id()) && ast.get_utf8(reference.name(ast)) == root)
}
