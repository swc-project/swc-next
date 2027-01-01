//! Read the target once and keep the write in the short-circuited branch.
//! Lowering `??=` exposes `??` to later hooks on the same expression.
//!
//! `cargo run --example logical_assignment`
//!
//! ```js
#![doc = include_str!("../../examples/logical_assignment/input.js")]
//! ```

use swc_next_ecma_ast::{AssignmentExpression, AssignmentOperator, Expr, GetSpan, LogicalOperator};

use crate::{
    Feature,
    context::{AssignmentOrder, TransformCtx},
};

#[cfg(feature = "checks")]
crate::checks::feature_checks! {
    LogicalAssignment => AssignmentExpression(ast, expr) {
        matches!(
            expr.operator(ast),
            AssignmentOperator::LogicalAndAssign
                | AssignmentOperator::LogicalOrAssign
                | AssignmentOperator::NullishAssign
        )
    }
}

pub(crate) fn lower(node: AssignmentExpression, ctx: &mut TransformCtx<'_, '_>) -> Option<Expr> {
    let operator = match node.operator(ctx.ast) {
        AssignmentOperator::LogicalAndAssign => LogicalOperator::And,
        AssignmentOperator::LogicalOrAssign => LogicalOperator::Or,
        AssignmentOperator::NullishAssign => LogicalOperator::NullishCoalescing,
        _ => return None,
    };
    let read = ctx.split_assignment(node, AssignmentOrder::ReadFirst)?;
    if operator == LogicalOperator::NullishCoalescing {
        ctx.activate(Feature::NullishCoalescing);
    }
    let write = Expr::AssignmentExpression(node);
    Some(ctx.add_node(|ast| ast.expr_logical_expression(node.span(ast), read, write, operator)))
}
