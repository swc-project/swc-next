use swc_next_ecma_ast::{
    Argument, ArrowFunctionBody, ArrowFunctionExpression, Class, ClassType, DUMMY_SP, Expr,
    ScopeId, VariableKind,
};
use swc_next_ecma_semantic::SymbolFlags;

use crate::context::{BoundIdentifier, TransformCtx};

/// State belongs to one evaluation of a class. A declaration can have
/// a lexical sibling. A class expression needs a new binding on every
/// evaluation, even in a loop head or parameter initializer.
pub(super) struct ClassBinding {
    pub id: BoundIdentifier,
    pub parent: ScopeId,
    wrapper: Option<ArrowFunctionExpression>,
}

impl ClassBinding {
    pub fn new(class: Class, name: &str, ctx: &mut TransformCtx<'_, '_>) -> Self {
        let scope = ctx
            .semantic()
            .scope_of(class.node_id())
            .expect("class scope");
        let parent = ctx.semantic().scope(scope).parent.expect("class parent");
        if class.class_type(ctx.ast) == ClassType::ClassDeclaration {
            let id = BoundIdentifier::named(
                ctx,
                parent,
                name,
                SymbolFlags::BLOCK_SCOPED_VAR | SymbolFlags::CONST_VAR,
            );
            return Self {
                id,
                parent,
                wrapper: None,
            };
        }
        let mut param = None;
        let arrow = ctx.in_scope(parent, |ctx| {
            ctx.arrow([name], |ctx, [id]| {
                param = Some(id);
                ctx.reparent_scope(scope, ctx.current_scope());
                Expr::Class(class)
            })
        });
        let wrapper = arrow.as_arrow_function_expression(ctx.ast);
        Self {
            id: param.expect("class state parameter"),
            parent,
            wrapper,
        }
    }

    pub fn finish(
        self,
        class: Class,
        value: Expr,
        init: Expr,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        if let Some(wrapper) = self.wrapper {
            wrapper.set_body(ctx.ast, ArrowFunctionBody::Expr(value));
            let callee = Expr::ArrowFunctionExpression(wrapper);
            ctx.call(callee, [Argument::Expr(init)])
        } else {
            let stmt = ctx.binding_statement(VariableKind::Const, self.id.identifier, Some(init));
            ctx.insert_before(class.node_id(), stmt);
            value
        }
    }

    pub fn call<const N: usize>(
        &self,
        method: &str,
        args: [Expr; N],
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let receiver = self.id.read(ctx);
        let callee = ctx.member(receiver, method);
        ctx.call(callee, args.map(Argument::Expr))
    }
}

pub(super) fn index(slot: usize, ctx: &mut TransformCtx<'_, '_>) -> Expr {
    ctx.add_node(|ast| ast.expr_numeric_literal(DUMMY_SP, slot as f64, None))
}
