//! `cargo run --example decorators`
//!
//! ```js
#![doc = include_str!("../../../../examples/decorators/input.js")]
//! ```

use swc_next_ecma_ast::{
    Argument, Class, DUMMY_SP, Decorator, Expr, MemberExpression, MethodDefinition,
    MethodDefinitionKind, NodeKindData, PropertyDefinition, PropertyKey, SubRange,
};

mod legacy;
mod metadata;

pub(super) use legacy::{Applications, prepare as prepare_legacy};

use super::binding::{ClassBinding, index};
use crate::context::{HelperKind, TransformCtx};

/// Calling convention used by decorators in the input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DecoratorVersion {
    /// Pass the decorated value and a context object.
    #[default]
    V2023_11,
    /// Use the legacy TypeScript convention, including parameter decorators.
    Legacy,
}

/// Decorator lowering and optional runtime type metadata.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DecoratorOptions {
    /// Select the calling convention expected by the decorator functions.
    pub version: DecoratorVersion,
    /// Emit TypeScript design types. Only valid with [`DecoratorVersion::Legacy`].
    pub metadata: bool,
}

#[cfg(feature = "checks")]
pub(super) fn checks(checks: &mut crate::checks::Checks<'_>) {
    use swc_next_ecma_ast::NodeKind;

    if checks.options.decorators.is_some() {
        checks.absent("Decorators", &[NodeKind::Decorator]);
        checks.reject("Decorators", &[NodeKind::PropertyDefinition], |ast, node, _| {
            matches!(node, NodeKindData::PropertyDefinition(field) if field.accessor(ast))
        });
    }
}

pub(super) struct Decorators {
    class: Option<Expr>,
    legacy: Option<Box<legacy::Members>>,
}

struct Element {
    kind: &'static str,
    is_static: bool,
    key: PropertyKey,
    decorators: Expr,
}

impl Decorators {
    pub fn take(class: Class, version: DecoratorVersion, ctx: &mut TransformCtx<'_, '_>) -> Self {
        let decorators = class.decorators(ctx.ast);
        let decorators = (!decorators.is_empty())
            .then(|| list(decorators, version == DecoratorVersion::Legacy, ctx));
        class.set_decorators(ctx.ast, SubRange::empty());
        Self {
            class: decorators,
            legacy: (version == DecoratorVersion::Legacy).then(Default::default),
        }
    }

    pub fn may_replace(&self) -> bool {
        self.legacy.is_none() && self.class.is_some()
    }

    pub fn init(&self, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        if self.legacy.is_some() {
            let helper = ctx.helper_reference(HelperKind::LegacyDecorators, ctx.current_scope());
            return ctx.call(helper, []);
        }
        let helper = ctx.helper_reference(HelperKind::Decorators, ctx.current_scope());
        let decorators = self.class.unwrap_or_else(|| array(Vec::new(), ctx));
        ctx.call(helper, [Argument::Expr(decorators)])
    }

    pub fn applications(
        self,
        state: &ClassBinding,
        source: swc_next_ecma_ast::ScopeId,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Applications {
        self.legacy
            .map(|legacy| legacy.finish(self.class, state, source, ctx))
            .unwrap_or_default()
    }

    pub fn method(
        &mut self,
        method: MethodDefinition,
        position: usize,
        private: Option<usize>,
        state: &ClassBinding,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Expr> {
        if method.decorators(ctx.ast).is_empty() {
            return None;
        }
        let kind = match method.kind(ctx.ast) {
            MethodDefinitionKind::Constructor => return None,
            MethodDefinitionKind::Method => "method",
            MethodDefinitionKind::Get => "getter",
            MethodDefinitionKind::Set => "setter",
        };
        let member = Element {
            kind,
            key: method.key(ctx.ast),
            is_static: method.r#static(ctx.ast),
            decorators: list(method.decorators(ctx.ast), self.legacy.is_some(), ctx),
        };
        method.set_decorators(ctx.ast, SubRange::empty());
        Some(member.register(position, private, state, self.legacy.as_deref_mut(), ctx))
    }

    pub fn property(
        &mut self,
        field: PropertyDefinition,
        position: usize,
        private: Option<usize>,
        state: &ClassBinding,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Expr> {
        if field.decorators(ctx.ast).is_empty() && !field.accessor(ctx.ast) {
            return None;
        }
        let member = Element {
            kind: if field.accessor(ctx.ast) {
                "accessor"
            } else {
                "field"
            },
            is_static: field.r#static(ctx.ast),
            key: field.key(ctx.ast),
            decorators: list(field.decorators(ctx.ast), self.legacy.is_some(), ctx),
        };
        field.set_decorators(ctx.ast, SubRange::empty());
        Some(member.register(position, private, state, self.legacy.as_deref_mut(), ctx))
    }
}

impl Element {
    fn register(
        self,
        position: usize,
        private: Option<usize>,
        state: &ClassBinding,
        legacy: Option<&mut legacy::Members>,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let position_expr = index(position, ctx);
        let kind = ctx.add_node(|ast| {
            let name = ast.add_utf8(self.kind);
            ast.expr_string_literal(DUMMY_SP, name.into(), ast.empty_utf8())
        });
        let is_static = ctx.add_node(|ast| ast.expr_boolean_literal(DUMMY_SP, self.is_static));
        let key = key_expression(self.key, ctx);
        if let Some(legacy) = legacy {
            let args = [position_expr, kind, is_static, key];
            if !self.decorators.is_array_expression(ctx.ast) {
                return state.decorator_call("member", args, ctx);
            }
            let call = state.decorator_call(
                "member",
                [position_expr, kind, is_static, key, self.decorators],
                ctx,
            );
            legacy.push(
                position,
                self.is_static,
                call.as_call_expression(ctx.ast).expect("registration"),
            );
            return call;
        }
        let slot = if let Some(id) = private {
            index(id, ctx)
        } else {
            ctx.add_node(|ast| ast.expr_null_literal(DUMMY_SP))
        };
        let decorators = self.decorators;
        state.decorator_call(
            "member",
            [position_expr, kind, is_static, slot, decorators, key],
            ctx,
        )
    }
}

impl ClassBinding {
    /// Private static methods and static initialization follow a class
    /// replacement. Public methods keep their native home object.
    pub(super) fn static_super(&self, member: MemberExpression, ctx: &mut TransformCtx<'_, '_>) {
        let call = ctx
            .parent()
            .is_some_and(|parent| match ctx.ast.kind_data(parent) {
                NodeKindData::CallExpression(node) => {
                    node.callee(ctx.ast).node_id() == member.node_id()
                }
                NodeKindData::TaggedTemplateExpression(node) => {
                    node.tag(ctx.ast).node_id() == member.node_id()
                }
                _ => false,
            });
        let this = ctx.add_node(|ast| ast.expr_this_expression(DUMMY_SP));
        let key = key_expression(member.property(ctx.ast), ctx);
        let object = self.decorator_call("superRef", [this, key], ctx);
        let name = ctx.ast.add_utf8(if call { "method" } else { "value" });
        let id = ctx.add_node(|ast| ast.identifier_name(DUMMY_SP, name));
        member.set_object(ctx.ast, object);
        member.set_property(ctx.ast, PropertyKey::IdentifierName(id));
        member.set_computed(ctx.ast, false);
    }

    pub(super) fn decorator_call<const N: usize>(
        &self,
        method: &str,
        args: [Expr; N],
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let state = self.id.read(ctx);
        let decorators = ctx.member(state, "decorators");
        let callee = ctx.member(decorators, method);
        ctx.call(callee, args.map(Argument::Expr))
    }
}

fn key_expression(key: PropertyKey, ctx: &mut TransformCtx<'_, '_>) -> Expr {
    if let Some(name) = ctx.static_key(key) {
        ctx.add_node(|ast| ast.expr_string_literal(DUMMY_SP, name, ast.empty_utf8()))
    } else {
        key.as_expr(ctx.ast).expect("computed key")
    }
}

fn list(decorators: SubRange<Decorator>, legacy: bool, ctx: &mut TransformCtx<'_, '_>) -> Expr {
    if legacy {
        return decorators
            .iter()
            .next()
            .map(|slot| ctx.ast.get_node_in_sub_range(slot).expression(ctx.ast))
            .unwrap_or_else(|| ctx.undefined());
    }
    let values = decorators
        .iter()
        .map(|slot| {
            let expression = ctx.ast.get_node_in_sub_range(slot).expression(ctx.ast);
            if let Some(member) = expression.as_member_expression(ctx.ast)
                && !member.object(ctx.ast).is_super(ctx.ast)
                && super::private_in::private_name(member.property(ctx.ast), ctx).is_none()
            {
                let helper =
                    ctx.helper_reference(HelperKind::DecoratorReceiver, ctx.current_scope());
                let receiver = member.object(ctx.ast);
                let key = key_expression(member.property(ctx.ast), ctx);
                return ctx.call(helper, [receiver, key].map(Argument::Expr));
            }
            expression
        })
        .collect();
    array(values, ctx)
}

fn array(values: Vec<Expr>, ctx: &mut TransformCtx<'_, '_>) -> Expr {
    let args = values
        .into_iter()
        .map(|v| Some(Argument::Expr(v)))
        .collect::<Vec<_>>();
    let items = ctx.ast.add_sub_range(args);
    ctx.add_node(|ast| ast.expr_array_expression(DUMMY_SP, items))
}
