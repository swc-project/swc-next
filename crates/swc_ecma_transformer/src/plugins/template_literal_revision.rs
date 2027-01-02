//! `cargo run --example template_literal_revision`
//!
//! ```js
#![doc = include_str!("../../examples/template_literal_revision/input.js")]
//! ```
use swc_next_ecma_ast::{
    Argument, DUMMY_SP, Expr, GetSpan, LogicalOperator, TaggedTemplateExpression,
};

use crate::{
    Assumptions,
    context::{HelperKind, TransformCtx},
};

#[cfg(feature = "checks")]
crate::checks::feature_checks! {
    TemplateLiteralRevision => TemplateElement(ast, part) { part.is_cooked_undefined(ast) }
}

pub(crate) fn lower(
    tagged: TaggedTemplateExpression,
    assumptions: Assumptions,
    ctx: &mut TransformCtx<'_, '_>,
) -> Option<Expr> {
    let template = tagged.quasi(ctx.ast);
    let parts = template.quasis(ctx.ast);
    if !parts.iter().any(|slot| {
        ctx.ast
            .get_node_in_sub_range(slot)
            .is_cooked_undefined(ctx.ast)
    }) {
        return None;
    }

    let mut cooked = Vec::with_capacity(parts.len());
    let mut raw = Vec::with_capacity(parts.len());
    for slot in parts.iter() {
        let part = ctx.ast.get_node_in_sub_range(slot);
        let value = if part.is_cooked_undefined(ctx.ast) {
            ctx.undefined()
        } else {
            ctx.add_node(|ast| {
                ast.expr_string_literal(part.span(ast), part.cooked(ast), ast.empty_utf8())
            })
        };
        let source = ctx.add_node(|ast| {
            ast.expr_string_literal(part.span(ast), part.raw(ast).into(), ast.empty_utf8())
        });
        cooked.push(Some(Argument::Expr(value)));
        raw.push(Some(Argument::Expr(source)));
    }
    let cooked = ctx.ast.add_sub_range(cooked);
    let raw = ctx.ast.add_sub_range(raw);
    let cooked = ctx.add_node(|ast| ast.expr_array_expression(DUMMY_SP, cooked));
    let raw = ctx.add_node(|ast| ast.expr_array_expression(DUMMY_SP, raw));
    let mutable = assumptions
        .contains(Assumptions::MUTABLE_TEMPLATE_OBJECT)
        .then(|| ctx.add_node(|ast| ast.expr_boolean_literal(DUMMY_SP, true)));

    // A template belongs to its source site, even across calls to different
    // closures. Initialize it between evaluating the tag and its substitutions.
    let cache = ctx.generate_var(ctx.program_scope(), "_template");
    let helper = ctx.helper_reference(HelperKind::TaggedTemplate, ctx.current_scope());
    let init = ctx.call(
        helper,
        [cooked, raw].into_iter().chain(mutable).map(Argument::Expr),
    );
    let read = cache.read(ctx);
    let write = cache.assign(ctx, ctx.current_scope(), DUMMY_SP, init);
    let site =
        ctx.add_node(|ast| ast.expr_logical_expression(DUMMY_SP, read, write, LogicalOperator::Or));
    let substitutions = template.expressions(ctx.ast);
    let mut args = Vec::with_capacity(substitutions.len() + 1);
    args.push(Argument::Expr(site));
    args.extend(
        substitutions
            .iter()
            .map(|slot| Argument::Expr(ctx.ast.get_node_in_sub_range(slot))),
    );
    let args = ctx.ast.add_sub_range(args);
    Some(ctx.add_node(|ast| {
        ast.expr_call_expression(
            tagged.span(ast),
            tagged.tag(ast),
            tagged.type_arguments(ast),
            args,
            false,
        )
    }))
}
