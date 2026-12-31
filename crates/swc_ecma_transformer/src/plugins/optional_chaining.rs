//! Collapse the optional links into a short-circuiting sequence of guards.
//! The original property keys, arguments and non-optional links stay in order.
//! `cargo run --example optional_chaining`
//!
//! ```js
#![doc = include_str!("../../examples/optional_chaining/input.js")]
//! ```

use swc_next_ecma_ast::{
    Argument, CallExpression, ChainExpression, DUMMY_SP, Expr, ExprData, GetSpan, LogicalOperator,
    NodeKindData, UnaryOperator,
};

use crate::{
    Assumptions,
    context::{HelperKind, TransformCtx},
};

#[cfg(feature = "checks")]
crate::checks::feature_checks! {
    OptionalChaining => ChainExpression;
}

pub(crate) fn chain(node: Expr, ctx: &TransformCtx<'_, '_>) -> Option<ChainExpression> {
    match ctx.ast.expr_data(node) {
        ExprData::ChainExpression(chain) => {
            // The enclosing delete owns the final reference and the result.
            if let Some((_, parent)) = ctx.reference_parent()
                && let NodeKindData::UnaryExpression(unary) = ctx.ast.kind_data(parent)
                && unary.operator(ctx.ast) == UnaryOperator::Delete
            {
                return None;
            }
            Some(chain)
        }
        ExprData::UnaryExpression(unary) if unary.operator(ctx.ast) == UnaryOperator::Delete => ctx
            .unwrapped_reference(unary.argument(ctx.ast))
            .as_chain_expression(ctx.ast),
        _ => None,
    }
}

pub(crate) fn lower(
    node: Expr,
    chain: ChainExpression,
    assumptions: Assumptions,
    private: &mut super::class::PrivateAccess,
    ctx: &mut TransformCtx<'_, '_>,
) -> Expr {
    let mut links = Vec::new();
    let mut value = chain.expression(ctx.ast);
    loop {
        let child = match ctx.ast.expr_data(value) {
            ExprData::MemberExpression(member) => member.object(ctx.ast),
            ExprData::CallExpression(call) => call.callee(ctx.ast),
            _ => {
                let inner = ctx.unwrapped_reference(value);
                if inner == value {
                    break;
                }
                inner
            }
        };
        links.push(value);
        value = child;
    }

    let mut guard = None;
    for link in links.into_iter().rev() {
        let mut receiver = None;
        let optional = match ctx.ast.expr_data(link) {
            ExprData::MemberExpression(member) => member.optional(ctx.ast),
            ExprData::CallExpression(call) if call.optional(ctx.ast) => {
                receiver = capture_receiver(value, ctx);
                true
            }
            _ => false,
        };
        if optional {
            let (check, captured) = ctx.nullish_test(
                value,
                assumptions.contains(Assumptions::NO_DOCUMENT_ALL),
                false,
            );
            guard = Some(match guard {
                None => check,
                Some(previous) => ctx.add_node(|ast| {
                    ast.expr_logical_expression(DUMMY_SP, previous, check, LogicalOperator::Or)
                }),
            });
            value = captured.read(ctx);
        }
        match ctx.ast.expr_data(link) {
            ExprData::MemberExpression(member) => {
                member.set_object(ctx.ast, value);
                member.set_optional(ctx.ast, false);
                private.complete(member, ctx);
            }
            ExprData::CallExpression(call) => {
                call.set_optional(ctx.ast, false);
                if let Some(receiver) = receiver {
                    apply(call, value, receiver, ctx);
                } else {
                    // Optional eval is always indirect, even when eval is a local binding.
                    if optional
                        && value
                            .as_identifier_reference(ctx.ast)
                            .is_some_and(|id| ctx.ast.get_utf8(id.name(ctx.ast)) == "eval")
                    {
                        value = ctx.add_node(|ast| {
                            let zero = ast.expr_numeric_literal(DUMMY_SP, 0.0, None);
                            let expressions = ast.add_sub_range([zero, value]);
                            ast.expr_sequence_expression(DUMMY_SP, expressions)
                        });
                    }
                    call.set_callee(ctx.ast, value);
                }
            }
            // Transparent wrappers point at the same member or call handle,
            // which was updated in place when completing the preceding link.
            _ => debug_assert_eq!(ctx.unwrapped_reference(link), value),
        }
        value = link;
    }
    let Some(guard) = guard else { return value };
    let fallback = if let Some(delete) = node.as_unary_expression(ctx.ast) {
        delete.set_argument(ctx.ast, value);
        value = node;
        ctx.add_node(|ast| ast.expr_boolean_literal(DUMMY_SP, true))
    } else {
        // A grouped chain can still supply the receiver of an outer call.
        if ctx.is_callee()
            && let Some(receiver) = capture_receiver(value, ctx)
        {
            let bind = ctx.helper_reference(HelperKind::BindMethod, ctx.current_scope());
            value = ctx.call(bind, [value, receiver].map(Argument::Expr));
        }
        ctx.undefined()
    };
    ctx.add_node(|ast| ast.expr_conditional_expression(node.span(ast), guard, fallback, value))
}

fn capture_receiver(callee: Expr, ctx: &mut TransformCtx<'_, '_>) -> Option<Expr> {
    let member = ctx
        .unwrapped_reference(callee)
        .as_member_expression(ctx.ast)?;
    let object = member.object(ctx.ast);
    if object.is_super(ctx.ast) {
        return Some(ctx.add_node(|ast| ast.expr_this_expression(DUMMY_SP)));
    }
    let (first, receiver) = ctx.capture(object, "_receiver", false);
    member.set_object(ctx.ast, first);
    Some(receiver.read(ctx))
}

fn apply(call: CallExpression, callee: Expr, receiver: Expr, ctx: &mut TransformCtx<'_, '_>) {
    // A callable may itself define a property called "call".
    let reflect = ctx.intrinsic("Reflect");
    let apply = ctx.member(reflect, "apply");
    let args = call
        .arguments(ctx.ast)
        .iter()
        .map(|id| Some(ctx.ast.get_node_in_sub_range(id)))
        .collect::<Vec<_>>();
    let args = ctx.ast.add_sub_range(args);
    let args = ctx.add_node(|ast| ast.expr_array_expression(DUMMY_SP, args));
    let args = ctx.ast.add_sub_range([
        Argument::Expr(callee),
        Argument::Expr(receiver),
        Argument::Expr(args),
    ]);
    call.set_callee(ctx.ast, apply);
    call.set_arguments(ctx.ast, args);
}
