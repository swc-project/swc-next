use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Argument, AssignmentOperator, AssignmentTarget, DUMMY_SP, Expr, GetSpan, NodeId,
    PropertyDefinition, PropertyKey, SimpleAssignmentTarget,
};

use super::{Fields, method::Method};
use crate::{
    context::{HelperKind, TransformCtx},
    plugins::class::{binding::index, private_in::private_name, static_block},
};

#[derive(Clone, Copy)]
enum Key {
    Name(swc_next_ecma_ast::AstWtf8),
    Computed(usize),
}

impl Key {
    fn read(self, fields: &Fields<'_>, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        match self {
            Self::Name(name) => {
                ctx.add_node(|ast| ast.expr_string_literal(DUMMY_SP, name, ast.empty_utf8()))
            }
            Self::Computed(id) => {
                let state = fields.state().id.read(ctx);
                let keys = ctx.member(state, "keys");
                let slot = index(id, ctx);
                ctx.add_node(|ast| {
                    ast.expr_member_expression(DUMMY_SP, keys, PropertyKey::Expr(slot), true, false)
                })
            }
        }
    }
}

impl<'a> Fields<'a> {
    pub(super) fn property(
        &mut self,
        field: PropertyDefinition,
        position: usize,
        pending: &mut Vec<Expr>,
        method: &mut Method,
        names: &mut FxHashMap<NodeId, Expr>,
        ctx: &mut TransformCtx<'_, 'a>,
    ) {
        let private = private_name(field.key(ctx.ast), ctx).map(|name| self.private[name]);
        let decorated = self.decorators.as_mut().and_then(|d| {
            d.property(
                field,
                position,
                private,
                self.binding.as_ref().expect("decorator state"),
                ctx,
            )
        });
        let key = if let Some(registration) = decorated {
            pending.push(registration);
            if field.declare(ctx.ast) || field.r#abstract(ctx.ast) {
                return;
            }
            Key::Computed(position)
        } else if let Some(name) = ctx.static_key(field.key(ctx.ast)) {
            Key::Name(name)
        } else {
            let slot = index(position, ctx);
            let expression = field
                .key(ctx.ast)
                .as_expr(ctx.ast)
                .expect("computed property");
            pending.push(self.state().call("key", [slot, expression], ctx));
            Key::Computed(position)
        };
        let value = field.value(ctx.ast);
        if value.is_some() {
            ctx.adopt_unvisited_children(ctx.current_scope(), method.scope);
        }
        let expr = ctx.in_scope(method.scope, |ctx| {
            let mut value = value.unwrap_or_else(|| ctx.undefined());
            let this = ctx.add_node(|ast| ast.expr_this_expression(DUMMY_SP));
            let mut infer = static_block::anonymous_function_or_class(value, ctx.ast);
            if infer && value.is_class(ctx.ast) {
                // Class decorators and static initializers observe the inferred
                // name before the value is assigned to the enclosing field.
                let name = if decorated.is_some() {
                    let slot = index(position, ctx);
                    self.state().decorator_call("name", [slot], ctx)
                } else {
                    key.read(self, ctx)
                };
                names.insert(value.node_id(), name);
                infer = false;
            }
            if decorated.is_some() {
                let position = index(position, ctx);
                let use_set = ctx.add_node(|ast| ast.expr_boolean_literal(DUMMY_SP, self.use_set));
                let infer = ctx.add_node(|ast| ast.expr_boolean_literal(DUMMY_SP, infer));
                return self.state().decorator_call(
                    "field",
                    [position, this, value, use_set, infer],
                    ctx,
                );
            }
            if infer {
                let name = key.read(self, ctx);
                value = ctx.call_set_function_name(value, name, method.scope);
            }
            if let Some(id) = private {
                let slot = index(id, ctx);
                return self.state().call("add", [slot, this, value], ctx);
            }
            let name = key.read(self, ctx);
            if self.use_set {
                return ctx.add_node(|ast| {
                    let key = field.key(ast);
                    let computed = !key.is_identifier_name(ast);
                    let key = if computed {
                        PropertyKey::Expr(name)
                    } else {
                        key
                    };
                    let member = ast.member_expression(DUMMY_SP, this, key, computed, false);
                    let target = AssignmentTarget::SimpleAssignmentTarget(
                        SimpleAssignmentTarget::MemberExpression(member),
                    );
                    ast.expr_assignment_expression(
                        field.span(ast),
                        target,
                        value,
                        AssignmentOperator::Assign,
                    )
                });
            }
            let helper = ctx.helper_reference(HelperKind::DefineProperty, method.scope);
            ctx.call(helper, [this, name, value].map(Argument::Expr))
        });
        let expr = ctx.inherits_comments(expr, field);
        method.push(expr, ctx);
    }
}
