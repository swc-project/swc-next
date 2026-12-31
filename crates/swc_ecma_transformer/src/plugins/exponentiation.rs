//! `cargo run --example exponentiation`
//!
//! ```js
#![doc = include_str!("../../examples/exponentiation/input.js")]
//! ```

use swc_next_ecma_ast::{
    Argument, AssignmentOperator, BinaryOperator, Expr, ExprData, GetSpan, Span,
};

use crate::context::{AssignmentOrder, TransformCtx};

pub(crate) fn lower(node: Expr, ctx: &mut TransformCtx<'_, '_>) -> Option<Expr> {
    let span = node.span(ctx.ast);
    match ctx.ast.expr_data(node) {
        ExprData::BinaryExpression(binary)
            if binary.operator(ctx.ast) == BinaryOperator::Exponent
                && !binary.left(ctx.ast).is_big_int_literal(ctx.ast)
                && !binary.right(ctx.ast).is_big_int_literal(ctx.ast) =>
        {
            Some(pow(span, binary.left(ctx.ast), binary.right(ctx.ast), ctx))
        }
        ExprData::AssignmentExpression(assignment)
            if assignment.operator(ctx.ast) == AssignmentOperator::ExponentAssign
                && !assignment.right(ctx.ast).is_big_int_literal(ctx.ast) =>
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
    let math = ctx.intrinsic("Math");
    let pow = ctx.member(math, "pow");
    ctx.add_node(|ast| {
        let args = ast.add_sub_range([Argument::Expr(left), Argument::Expr(right)]);
        ast.expr_call_expression(span, pow, None, args, false)
    })
}
