//! `cargo run --example object_rest_spread`
//!
//! ```js
#![doc = include_str!("../../../examples/object_rest_spread/input.js")]
//! ```

mod rest;

pub(crate) use rest::{Rest, assignment_has_rest};

use swc_next_ecma_ast::{
    Argument, DUMMY_SP, Expr, GetSpan, ObjectExpression, ObjectPropertyKind,
    ObjectPropertyKindData, Span,
};

use crate::context::{HelperKind, TransformCtx};

/// Finish one group before evaluating the next spread. This preserves the
/// order of getters relative to later computed keys and initializers.
pub(crate) fn spread(
    object: ObjectExpression,
    use_set: bool,
    ctx: &mut TransformCtx<'_, '_>,
) -> Option<Expr> {
    let properties = object.properties(ctx.ast);
    if !properties.iter().any(|slot| {
        ctx.ast
            .get_node_in_sub_range(slot)
            .is_spread_element(ctx.ast)
    }) {
        return None;
    }
    let span = object.span(ctx.ast);
    let mut target = None;
    let mut group = Vec::new();
    for slot in properties.iter() {
        let property = ctx.ast.get_node_in_sub_range(slot);
        match ctx.ast.object_property_kind_data(property) {
            ObjectPropertyKindData::SpreadElement(spread) => {
                let base = finish_props(target, &mut group, span, ctx);
                let source = spread.argument(ctx.ast);
                let callee = if use_set {
                    let object = ctx.global("Object");
                    ctx.member(object, "assign")
                } else {
                    ctx.helper_callee(HelperKind::ObjectSpread, ctx.current_scope())
                };
                let copy = ctx.call(callee, [Argument::Expr(base), Argument::Expr(source)]);
                target = Some(ctx.inherits_comments(copy, spread));
            }
            ObjectPropertyKindData::ObjectProperty(_) => group.push(property),
        }
    }
    Some(finish_props(target, &mut group, span, ctx))
}

fn finish_props(
    target: Option<Expr>,
    props: &mut Vec<ObjectPropertyKind>,
    span: Span,
    ctx: &mut TransformCtx<'_, '_>,
) -> Expr {
    if props.is_empty()
        && let Some(target) = target
    {
        return target;
    }
    let properties = ctx.ast.add_sub_range(props.drain(..));
    let group = ctx.add_node(|ast| {
        ast.expr_object_expression(if target.is_some() { DUMMY_SP } else { span }, properties)
    });
    let Some(target) = target else { return group };
    let helper = ctx.helper_callee(HelperKind::ObjectSpreadProps, ctx.current_scope());
    ctx.call(helper, [Argument::Expr(target), Argument::Expr(group)])
}
