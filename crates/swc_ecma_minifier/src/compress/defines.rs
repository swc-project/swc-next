//! Replacement of user-defined global constants.
//!
//! The reads that `CompressOptions::defines` replaces are found before the
//! traversal, so the reduction treats them as constants, and the traversal
//! replaces exactly these reads when it exits them. Their parents are folded
//! afterwards in the same pass.

use std::collections::BTreeMap;

use rustc_hash::FxHashMap;
use swc_next_allocator::wtf8::Wtf8;
use swc_next_ecma_ast::{Ast, Expr, ExprData, NodeId, NodeKindData};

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
        let mut reads = Vec::new();
        for index in 0..ast.node_count() {
            let node = NodeId::from_usize(index);
            let NodeKindData::MemberExpression(member) = ast.kind_data(node) else {
                continue;
            };
            if member.optional(ast) {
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
