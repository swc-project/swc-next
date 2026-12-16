//! Removal of `console` calls (`drop_console`) and unused `pure_funcs` calls.
//!
//! Planned before traversal so unused-declaration analysis accounts for
//! eliminated argument reads in the same pass.
//!
//! ```js
//! // Before (drop_console: true, pure_funcs: ["invariant"])
//! const v = console.log(debugInfo());
//! invariant(check(), "bad state");
//!
//! // After
//! const v = void 0;
//! check();
//! ```

use swc_next_ecma_ast::{
    Ast, CallExpression, Expr, ExprData, IdentifierReference, MemberExpression, NodeId,
    NodeKindData, PropertyKey, PropertyKeyData,
};

use super::value::skip_parentheses;
use crate::id_set::IdSet;

/// A chain of static property reads from an identifier, such as `a.b["c"]`.
pub(super) struct MemberPath<'a> {
    /// The identifier reference at the root of the chain.
    pub(super) root: IdentifierReference,
    /// Property names from the root outward.
    pub(super) names: Vec<&'a str>,
    /// Whether a link of the chain is optional, as in `a?.b`.
    pub(super) optional: bool,
}

/// Returns the static property chain that `expr` reads.
pub(super) fn member_path<'a>(ast: &Ast<'a>, expr: Expr) -> Option<MemberPath<'a>> {
    let mut names = Vec::new();
    let mut optional = false;
    let mut expr = skip_parentheses(ast, expr);
    while let ExprData::MemberExpression(member) = ast.expr_data(expr) {
        names.push(property_name(ast, member)?);
        optional |= member.optional(ast);
        expr = skip_parentheses(ast, member.object(ast));
    }
    let ExprData::IdentifierReference(root) = ast.expr_data(expr) else {
        return None;
    };
    names.reverse();
    Some(MemberPath {
        root,
        names,
        optional,
    })
}

/// The name of a property read written as `a.b` or `a["b"]`.
pub(super) fn property_name<'a>(ast: &Ast<'a>, member: MemberExpression) -> Option<&'a str> {
    key_name(ast, member.property(ast))
}

/// The name of a property key written as `b` or `"b"`, as in `a.b`,
/// `a["b"]`, or `{ b: c }`.
pub(super) fn key_name<'a>(ast: &Ast<'a>, key: PropertyKey) -> Option<&'a str> {
    match ast.property_key_data(key) {
        PropertyKeyData::IdentifierName(name) => Some(ast.get_utf8(name.name(ast))),
        PropertyKeyData::Expr(key) => match ast.expr_data(key) {
            ExprData::StringLiteral(literal) => ast.get_wtf8(literal.value(ast)).as_str(),
            _ => None,
        },
    }
}

/// Whether `call` calls a method of the global `console` or its `call` or
/// `apply` method, as in `console.log(a)`, `console[a](b)`, and
/// `console.log.call(console, a)`. These calls return `undefined`. A
/// computed method name is not evaluated either, as in terser.
///
/// A call with an optional link, as in `console?.log(a)`, is only removed
/// with the chain that holds it, so `in_chain` is set for the expression of
/// a chain.
fn is_console_call(
    ast: &Ast<'_>,
    console: &IdSet<NodeId>,
    call: CallExpression,
    in_chain: bool,
) -> bool {
    let ExprData::MemberExpression(mut method) =
        ast.expr_data(skip_parentheses(ast, call.callee(ast)))
    else {
        return false;
    };
    let mut optional = call.optional(ast) || method.optional(ast);
    if matches!(property_name(ast, method), Some("call" | "apply"))
        && let ExprData::MemberExpression(inner) =
            ast.expr_data(skip_parentheses(ast, method.object(ast)))
    {
        method = inner;
        optional |= method.optional(ast);
    }
    (in_chain || !optional)
        && matches!(ast.expr_data(skip_parentheses(ast, method.object(ast))),
            ExprData::IdentifierReference(root) if console.contains(root.node_id()))
}

/// Whether the chain expression `expr` evaluates to the result of a
/// `console` call, as in `console?.log(a)`, or to `undefined` because an
/// optional link follows that call, as in `console?.log(a)?.b.c`.
fn is_console_chain(ast: &Ast<'_>, console: &IdSet<NodeId>, mut expr: Expr) -> bool {
    // Whether the link that reads the result of `expr` is optional.
    let mut optional = true;
    loop {
        match ast.expr_data(expr) {
            ExprData::CallExpression(call) => {
                if is_console_call(ast, console, call, true) {
                    return optional;
                }
                optional = call.optional(ast);
                expr = call.callee(ast);
            }
            ExprData::MemberExpression(member) => {
                optional = member.optional(ast);
                expr = member.object(ast);
            }
            _ => return false,
        }
    }
}

/// Finds the `console` calls, and the chains that hold one, whose roots are
/// in `console`. Returns each call or chain node.
///
/// The arena is scanned once, without walking the tree.
pub(super) fn console_calls(ast: &Ast<'_>, console: &IdSet<NodeId>) -> Vec<NodeId> {
    let mut calls = Vec::new();
    for index in 0..ast.node_count() {
        let node = NodeId::from_usize(index);
        let found = match ast.kind_data(node) {
            NodeKindData::CallExpression(call) => is_console_call(ast, console, call, false),
            NodeKindData::ChainExpression(chain) => {
                is_console_chain(ast, console, chain.expression(ast))
            }
            _ => false,
        };
        if found {
            calls.push(node);
        }
    }
    calls
}

/// Whether `call` calls one of `pure_funcs`. Runs before the callee is
/// renamed. An optional call is kept, because it may skip its arguments.
fn is_pure_call(
    ast: &Ast<'_>,
    pure_roots: &IdSet<NodeId>,
    pure_funcs: &[String],
    call: CallExpression,
) -> bool {
    let Some(path) = member_path(ast, call.callee(ast)) else {
        return false;
    };
    if path.optional || call.optional(ast) || !pure_roots.contains(path.root.node_id()) {
        return false;
    }
    let root = ast.get_utf8(path.root.name(ast));
    pure_funcs.iter().any(|callee| {
        let mut names = callee.split('.');
        names.next() == Some(root) && names.eq(path.names.iter().copied())
    })
}

/// Finds the `pure_funcs` calls whose roots are in `pure_roots`.
///
/// The arena is scanned once, before mangling renames callees.
pub(super) fn pure_calls(
    ast: &Ast<'_>,
    pure_roots: &IdSet<NodeId>,
    pure_funcs: &[String],
) -> IdSet<NodeId> {
    let mut calls = IdSet::default();
    for index in 0..ast.node_count() {
        let node = NodeId::from_usize(index);
        if let NodeKindData::CallExpression(call) = ast.kind_data(node)
            && is_pure_call(ast, pure_roots, pure_funcs, call)
        {
            calls.insert(node);
        }
    }
    calls
}
