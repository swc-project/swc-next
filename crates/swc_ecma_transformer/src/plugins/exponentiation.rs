//! `cargo run --example exponentiation`
//!
//! ```js
#![doc = include_str!("../../examples/exponentiation/input.js")]
//! ```

use swc_next_ecma_ast::{
    Argument, AssignmentOperator, BinaryOperator, Expr, ExprData, GetSpan, Span,
};

use crate::context::{AssignmentOrder, HelperKind, TransformCtx};

#[cfg(feature = "checks")]
crate::checks::feature_checks! {
    Exponentiation => BinaryExpression(ast, expr) {
        expr.operator(ast) == BinaryOperator::Exponent
    }
    Exponentiation => AssignmentExpression(ast, expr) {
        expr.operator(ast) == AssignmentOperator::ExponentAssign
    }
}

pub(crate) fn lower(node: Expr, ctx: &mut TransformCtx<'_, '_>) -> Option<Expr> {
    let span = node.span(ctx.ast);
    match ctx.ast.expr_data(node) {
        ExprData::BinaryExpression(binary)
            if binary.operator(ctx.ast) == BinaryOperator::Exponent =>
        {
            Some(pow(span, binary.left(ctx.ast), binary.right(ctx.ast), ctx))
        }
        ExprData::AssignmentExpression(assignment)
            if assignment.operator(ctx.ast) == AssignmentOperator::ExponentAssign =>
        {
            let left = ctx.split_assignment(assignment, AssignmentOrder::WriteFirst)?;
            let result = pow(span, left, assignment.right(ctx.ast), ctx);
            assignment.set_right(ctx.ast, result);
            Some(node)
        }
        _ => None,
    }
}

fn pow(span: Span, left: Expr, right: Expr, ctx: &mut TransformCtx<'_, '_>) -> Expr {
    let global = |operand: Expr| {
        operand
            .as_identifier_reference(ctx.ast)
            .is_some_and(|id| ctx.global_constant(id).is_some())
    };
    // All three global constants convert to Number. Math.pow also throws
    // for a mixed pair, so only two potential BigInts need runtime dispatch.
    let pow = if left.is_numeric_literal(ctx.ast)
        || right.is_numeric_literal(ctx.ast)
        || global(left)
        || global(right)
    {
        let math = ctx.intrinsic("Math");
        ctx.member(math, "pow")
    } else {
        ctx.helper_reference(HelperKind::Pow, ctx.current_scope())
    };
    ctx.add_node(|ast| {
        let args = ast.add_sub_range([Argument::Expr(left), Argument::Expr(right)]);
        ast.expr_call_expression(span, pow, None, args, false)
    })
}
