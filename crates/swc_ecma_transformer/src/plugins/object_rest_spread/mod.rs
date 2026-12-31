//! `cargo run --example object_rest_spread`
//!
//! ```js
#![doc = include_str!("../../../examples/object_rest_spread/input.js")]
//! ```

mod rest;

pub(crate) use rest::{Rest, assignment_has_rest};

use swc_next_ecma_ast::{
    Argument, DUMMY_SP, Expr, GetSpan, ObjectExpression, ObjectPropertyKind, SubRange,
};

use crate::{
    Assumptions,
    context::{HelperKind, TransformCtx},
};

/// Share the property ranges with the input. A spread always starts a new
/// group, so ordinary properties can keep their descriptors and home object.
pub(crate) fn spread(
    object: ObjectExpression,
    assumptions: Assumptions,
    ctx: &mut TransformCtx<'_, '_>,
) -> Option<Expr> {
    let mut prefix = object.properties(ctx.ast);
    let first = next_spread(prefix, ctx)?;
    let mut tail = prefix.split_off(first);
    let mut target = ctx.add_node(|ast| ast.expr_object_expression(object.span(ast), prefix));
    let assign = assumptions.contains(Assumptions::SET_SPREAD_PROPERTIES);
    let pure = assumptions.contains(Assumptions::PURE_GETTERS);
    let mut batch = Vec::new();
    if pure {
        batch.push(Argument::Expr(target));
    }
    while !tail.is_empty() {
        let spread = tail.get_node(ctx.ast, 0)?.as_spread_element(ctx.ast)?;
        let source = spread.argument(ctx.ast);
        let mut props = tail.split_off(1);
        let count = next_spread(props, ctx).unwrap_or(props.len());
        tail = props.split_off(count);
        let group = (!props.is_empty())
            .then(|| ctx.add_node(|ast| ast.expr_object_expression(DUMMY_SP, props)));

        if pure {
            // Evaluate all inputs up front. Without assignment the helper
            // distinguishes reads from definitions by argument position.
            batch.push(Argument::Expr(ctx.inherits_comments(source, spread)));
            if let Some(group) = group {
                batch.push(Argument::Expr(group));
            } else if !assign && !tail.is_empty() {
                batch.push(Argument::Expr(
                    ctx.add_node(|ast| ast.expr_null_literal(DUMMY_SP)),
                ));
            }
            continue;
        }

        // Complete each copy before evaluating the next key or initializer.
        let copy = callee(assign, HelperKind::ObjectSpread, ctx);
        target = ctx.call(copy, [Argument::Expr(target), Argument::Expr(source)]);
        ctx.inherits_comments(target, spread);
        if let Some(group) = group {
            let define = callee(assign, HelperKind::ObjectSpreadProps, ctx);
            target = ctx.call(define, [Argument::Expr(target), Argument::Expr(group)]);
        }
    }
    if pure {
        let helper = if batch.len() == 2 {
            HelperKind::ObjectSpread
        } else {
            HelperKind::ObjectSpreadGroups
        };
        let copy = callee(assign, helper, ctx);
        target = ctx.call(copy, batch);
    }
    Some(target)
}

fn next_spread(props: SubRange<ObjectPropertyKind>, ctx: &TransformCtx<'_, '_>) -> Option<usize> {
    props.iter().position(|slot| {
        ctx.ast
            .get_node_in_sub_range(slot)
            .is_spread_element(ctx.ast)
    })
}

fn callee(assign: bool, helper: HelperKind, ctx: &mut TransformCtx<'_, '_>) -> Expr {
    if assign {
        let object = ctx.intrinsic("Object");
        ctx.member(object, "assign")
    } else {
        ctx.helper_reference(helper, ctx.current_scope())
    }
}
