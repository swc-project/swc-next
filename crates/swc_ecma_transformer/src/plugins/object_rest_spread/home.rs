//! Methods using `super` must be created on the object that escapes.
//! Keep their keys among the surrounding expressions so evaluation of
//! computed names, spreads, `await` and `yield` stays in source order.
use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{
    Argument, DUMMY_SP, Expr, GetSpan, NodeId, NodeKindData, ObjectExpression, ObjectPropertyKind,
    PropertyKey, PropertyKind, SubRange,
};

use crate::context::{HelperKind, TransformCtx};

#[derive(Default)]
pub(crate) struct HomeObjects {
    methods: FxHashSet<NodeId>,
}

impl HomeObjects {
    pub(crate) fn record(&mut self, ctx: &TransformCtx<'_, '_>) {
        let mut path = ctx.ancestors();
        let mut child = None;
        while let Some(id) = path.next() {
            match ctx.ast.kind_data(id) {
                NodeKindData::Function(_) => {
                    if let Some(parent) = path.next()
                        && let NodeKindData::ObjectProperty(prop) = ctx.ast.kind_data(parent)
                        && prop.value(ctx.ast).node_id() == id
                        && (prop.method(ctx.ast) || prop.kind(ctx.ast) != PropertyKind::Init)
                    {
                        self.methods.insert(parent);
                    }
                    break;
                }
                NodeKindData::StaticBlock(_) => break,
                NodeKindData::PropertyDefinition(field)
                    if field
                        .value(ctx.ast)
                        .is_some_and(|v| Some(v.node_id()) == child) =>
                {
                    break;
                }
                _ => child = Some(id),
            }
        }
    }

    pub(super) fn has_method(
        &self,
        tail: SubRange<ObjectPropertyKind>,
        ctx: &TransformCtx<'_, '_>,
    ) -> bool {
        !self.methods.is_empty()
            && tail.iter().any(|slot| {
                self.methods
                    .contains(&ctx.ast.get_node_in_sub_range(slot).node_id())
            })
    }

    pub(super) fn lower(
        &self,
        object: ObjectExpression,
        assign: bool,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let mut methods = Vec::new();
        let mut operations = Vec::new();
        let mut remaining = object.properties(ctx.ast);
        let mut start = 0;
        for (index, slot) in remaining.iter().enumerate() {
            let item = ctx.ast.get_node_in_sub_range(slot);
            let operation = if let Some(spread) = item.as_spread_element(ctx.ast) {
                (
                    "spread",
                    ctx.inherits_comments(spread.argument(ctx.ast), spread),
                )
            } else if self.methods.contains(&item.node_id()) {
                let method = item.as_object_property(ctx.ast).expect("object method");
                let key = method.key(ctx.ast);
                let name = if let Some(name) = ctx.static_key(key) {
                    ctx.add_node(|ast| {
                        ast.expr_string_literal(key.span(ast), name, ast.empty_utf8())
                    })
                } else {
                    key.as_expr(ctx.ast).expect("computed property")
                };
                let slot = ctx
                    .add_node(|ast| ast.expr_numeric_literal(DUMMY_SP, methods.len() as f64, None));
                method.set_key(ctx.ast, PropertyKey::Expr(slot));
                method.set_computed(ctx.ast, false);
                methods.push(item);
                ("method", name)
            } else {
                continue;
            };
            let mut suffix = remaining.split_off(index - start);
            while let Some(group) = super::take_group(&mut remaining, false, ctx) {
                operations.push(("props", group));
            }
            operations.push(operation);
            remaining = suffix.split_off(1);
            start = index + 1;
        }
        while let Some(group) = super::take_group(&mut remaining, false, ctx) {
            operations.push(("props", group));
        }

        let methods = ctx.ast.add_sub_range(methods);
        let home = ctx.add_node(|ast| ast.expr_object_expression(object.span(ast), methods));
        let assign = assign.then(|| ctx.add_node(|ast| ast.expr_boolean_literal(DUMMY_SP, true)));
        let helper = ctx.helper_reference(HelperKind::ObjectSpreadHome, ctx.current_scope());
        let mut builder = ctx.call(
            helper,
            std::iter::once(home).chain(assign).map(Argument::Expr),
        );
        for (op, value) in operations {
            let method = ctx.member(builder, op);
            builder = ctx.call(method, [Argument::Expr(value)]);
        }
        ctx.member(builder, "value")
    }
}
