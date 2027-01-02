//! `cargo run --example bigint`
//!
//! ```js
#![doc = include_str!("../../examples/bigint/input.js")]
//! ```

use swc_next_ecma_ast::{Argument, BigIntLiteral, Expr, GetSpan, PropertyKey};

use super::numeric_separator;
use crate::context::TransformCtx;

#[cfg(feature = "checks")]
crate::checks::feature_checks! {
    BigInt => BigIntLiteral;
}

/// Property names are strings even when the runtime has no BigInt constructor.
pub(crate) fn key(key: PropertyKey, ctx: &mut TransformCtx<'_, '_>) -> Option<PropertyKey> {
    let literal = key.as_expr(ctx.ast)?.as_big_int_literal(ctx.ast)?;
    let text = ctx.static_key(key)?;
    let value =
        ctx.add_node(|ast| ast.expr_string_literal(literal.span(ast), text, ast.empty_utf8()));
    Some(PropertyKey::Expr(value))
}

/// BigInt parses the original radix without rounding through a Number. A
/// constructor argument cannot contain separators even if other literals can.
pub(crate) fn lower(literal: BigIntLiteral, ctx: &mut TransformCtx<'_, '_>) -> Expr {
    let raw = literal.raw(ctx.ast);
    let digits = numeric_separator::strip(raw, ctx.ast).unwrap_or(raw);
    let callee = ctx.intrinsic("BigInt");
    ctx.add_node(|ast| {
        let span = literal.span(ast);
        let argument = ast.expr_string_literal(span, digits.into(), ast.empty_utf8());
        let args = ast.add_sub_range([Argument::Expr(argument)]);
        ast.expr_call_expression(span, callee, None, args, false)
    })
}
