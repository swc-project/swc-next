//! `cargo run --example nullish_coalescing`
//!
//! ```js
#![doc = include_str!("../../examples/nullish_coalescing/input.js")]
//! ```

use swc_next_ecma_ast::{Expr, GetSpan, LogicalExpression, LogicalOperator};

use crate::context::TransformCtx;

#[cfg(feature = "checks")]
crate::checks::feature_checks! {
    NullishCoalescing => LogicalExpression(ast, expr) {
        expr.operator(ast) == LogicalOperator::NullishCoalescing
    }
}

pub(crate) fn lower(
    node: LogicalExpression,
    no_document_all: bool,
    ctx: &mut TransformCtx<'_, '_>,
) -> Option<Expr> {
    if node.operator(ctx.ast) != LogicalOperator::NullishCoalescing {
        return None;
    }
    let (test, value) = ctx.nullish_test(node.left(ctx.ast), no_document_all, true);
    let consequent = value.read(ctx);
    Some(ctx.add_node(|ast| {
        ast.expr_conditional_expression(node.span(ast), test, consequent, node.right(ast))
    }))
}
