use swc_next_ecma_ast::{
    Argument, ArrowFunctionBody, ArrowFunctionExpression, Ast, Class, ClassType, DUMMY_SP, Expr,
    Function, NodeKindData, ScopeId, VariableKind, VisitMut, VisitMutWith,
};
use swc_next_ecma_semantic::SymbolFlags;

use crate::context::{Anchor, BoundIdentifier, TransformCtx, visit_class_outer_expressions};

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
        // A computed key may suspend the outer generator or async function.
        // Keep the expression in place and initialize the state at evaluation
        // time. A block-scoped temporary gives loop bodies a fresh binding.
        if suspends(class, ctx) {
            let id = inline_binding(parent, name, ctx);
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
            ctx.inject_statements_to(wrapper.node_id());
            let callee = Expr::ArrowFunctionExpression(wrapper);
            ctx.call(callee, [Argument::Expr(init)])
        } else if class.class_type(ctx.ast) == ClassType::ClassExpression {
            let assignment = self.id.assign(ctx, self.parent, DUMMY_SP, init);
            let sequence = ctx.ast.add_sub_range([assignment, value]);
            ctx.add_node(|ast| ast.expr_sequence_expression(DUMMY_SP, sequence))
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

fn inline_binding(parent: ScopeId, name: &str, ctx: &mut TransformCtx<'_, '_>) -> BoundIdentifier {
    let owner = ctx.semantic().scope(parent).node;
    if matches!(
        ctx.ast.kind_data(owner),
        NodeKindData::BlockStatement(_) | NodeKindData::FunctionBody(_) | NodeKindData::Program(_)
    ) {
        let id = BoundIdentifier::named(ctx, parent, name, SymbolFlags::BLOCK_SCOPED_VAR);
        let stmt = ctx.binding_statement(VariableKind::Let, id.identifier, None);
        ctx.inject_statement(owner, stmt, Anchor::First);
        return id;
    }
    ctx.generate_var(parent, name)
}

fn suspends(class: Class, ctx: &mut TransformCtx<'_, '_>) -> bool {
    let can_suspend = ctx.ancestors().find_map(|id| match ctx.ast.kind_data(id) {
        NodeKindData::Function(f) => Some(f.r#async(ctx.ast) || f.generator(ctx.ast)),
        NodeKindData::ArrowFunctionExpression(f) => Some(f.r#async(ctx.ast)),
        _ => None,
    });
    if can_suspend == Some(false) {
        return false;
    }
    let mut visitor = Suspension {
        ast: ctx.ast,
        found: false,
    };
    visit_class_outer_expressions(class, &mut visitor);
    visitor.found
}

struct Suspension<'ctx, 'a> {
    ast: &'ctx mut Ast<'a>,
    found: bool,
}

impl<'a> VisitMut<'a> for Suspension<'_, 'a> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&mut self) -> &mut Ast<'a> {
        self.ast
    }

    fn visit_mut_expr(&mut self, expr: Expr) -> Option<Expr> {
        if expr.is_await_expression(self.ast) || expr.is_yield_expression(self.ast) {
            self.found = true;
        } else if !self.found {
            expr.visit_mut_children_with(self);
        }
        None
    }

    fn visit_mut_function(&mut self, _: Function) -> Option<Function> {
        None
    }

    fn visit_mut_arrow_function_expression(
        &mut self,
        _: ArrowFunctionExpression,
    ) -> Option<ArrowFunctionExpression> {
        None
    }

    fn visit_mut_class(&mut self, class: Class) -> Option<Class> {
        visit_class_outer_expressions(class, self);
        None
    }
}
