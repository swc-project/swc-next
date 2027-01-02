//! `cargo run --example object_rest_spread`
//!
//! ```js
#![doc = include_str!("../../../examples/object_rest_spread/input.js")]
//! ```

mod home;
mod rest;

pub(crate) use home::HomeObjects;
pub(crate) use rest::{Rest, assignment_has_rest};

use swc_next_ecma_ast::{
    Argument, Ast, DUMMY_SP, Expr, GetSpan, ObjectExpression, ObjectPropertyKind, PropertyKind,
    SubRange,
};

use crate::{
    Assumptions,
    context::{HelperKind, TransformCtx},
};

#[cfg(feature = "checks")]
crate::checks::feature_checks! {
    ObjectRestSpread => ObjectPattern(ast, pattern) { pattern.rest(ast).is_some() }
    ObjectRestSpread => ObjectExpression(ast, object) { has_spread(object, ast) }
}

/// A spread in an argument or array is already valid in ES2015.
pub(crate) fn has_spread<B>(object: ObjectExpression<B>, ast: &Ast<'_, B>) -> bool {
    object
        .properties(ast)
        .iter()
        .any(|slot| ast.get_node_in_sub_range(slot).is_spread_element(ast))
}

/// Share the property ranges with the input. Each spread starts a new
/// group, so ordinary properties can keep their descriptors.
pub(crate) fn spread(
    object: ObjectExpression,
    homes: &HomeObjects,
    assumptions: Assumptions,
    ctx: &mut TransformCtx<'_, '_>,
) -> Option<Expr> {
    let mut prefix = object.properties(ctx.ast);
    let first = next_spread(prefix, ctx)?;
    let mut tail = prefix.split_off(first);
    let assign = assumptions.contains(Assumptions::SET_SPREAD_PROPERTIES);
    if homes.has_method(tail, ctx) {
        return Some(homes.lower(object, assign, ctx));
    }
    let mut target = ctx.add_node(|ast| ast.expr_object_expression(object.span(ast), prefix));
    let pure = assumptions.contains(Assumptions::PURE_GETTERS);
    let mut batch = Vec::new();
    if pure {
        batch.push(Argument::Expr(target));
    }
    let mut expects_spread = true;
    while !tail.is_empty() {
        let spread = tail.get_node(ctx.ast, 0)?.as_spread_element(ctx.ast);
        let (value, helper) = if let Some(spread) = spread {
            tail = tail.split_off(1);
            (spread.argument(ctx.ast), HelperKind::ObjectSpread)
        } else {
            (
                take_group(&mut tail, assign, ctx)?,
                HelperKind::ObjectSpreadProps,
            )
        };

        if pure {
            // Batching evaluates all arguments before copying any properties.
            // Only pure getters can move past later keys and initializers.
            // In definition mode, null keeps spreads and definitions alternating.
            if !assign && expects_spread != spread.is_some() {
                batch.push(Argument::Expr(
                    ctx.add_node(|ast| ast.expr_null_literal(DUMMY_SP)),
                ));
            }
            expects_spread = spread.is_none();
            let value = spread.map_or(value, |node| ctx.inherits_comments(value, node));
            batch.push(Argument::Expr(value));
            continue;
        }

        // Complete each copy before evaluating the next key or initializer.
        let copy = callee(assign, helper, ctx);
        target = ctx.call(copy, [Argument::Expr(target), Argument::Expr(value)]);
        if let Some(spread) = spread {
            ctx.inherits_comments(target, spread);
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

/// A data property clears both halves of any existing accessor. If a later
/// getter or setter shares its key, copying just the group's final descriptor
/// would incorrectly retain the old counterpart. Computed keys can alias too.
fn take_group(
    props: &mut SubRange<ObjectPropertyKind>,
    assign: bool,
    ctx: &mut TransformCtx<'_, '_>,
) -> Option<Expr> {
    if props.is_empty() {
        return None;
    }
    let mut group = *props;
    let end = group
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(i, slot)| {
            let item = ctx.ast.get_node_in_sub_range(slot);
            match item.as_object_property(ctx.ast) {
                Some(prop) if assign || prop.kind(ctx.ast) == PropertyKind::Init => None,
                _ => Some(i),
            }
        })
        .unwrap_or(group.len());
    *props = group.split_off(end);
    Some(ctx.add_node(|ast| ast.expr_object_expression(DUMMY_SP, group)))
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
