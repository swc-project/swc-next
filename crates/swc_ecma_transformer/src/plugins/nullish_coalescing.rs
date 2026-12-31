//! `cargo run --example nullish_coalescing`
//!
//! ```js
#![doc = include_str!("../../examples/nullish_coalescing/input.js")]
//! ```

use swc_next_ecma_ast::{BinaryOperator, Expr, GetSpan, LogicalExpression, LogicalOperator};

use crate::context::{GlobalConstant, TransformCtx};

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
    let left = node.left(ctx.ast);
    let right = node.right(ctx.ast);
    // With an undefined fallback only null changes the result. Keep the
    // strict comparison so document.all still passes through unchanged.
    let (test, value) = if !no_document_all
        && let Some(id) = right.as_identifier_reference(ctx.ast)
        && ctx.global_constant(id) == Some(GlobalConstant::Undefined)
    {
        ctx.null_test(left, BinaryOperator::StrictNotEqual)
    } else {
        ctx.nullish_test(left, no_document_all, true)
    };
    let consequent = value.read(ctx);
    let span = node.span(ctx.ast);
    Some(ctx.add_node(|ast| ast.expr_conditional_expression(span, test, consequent, right)))
}
