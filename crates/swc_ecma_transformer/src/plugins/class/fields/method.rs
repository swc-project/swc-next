use swc_next_ecma_ast::{
    Accessibility, Argument, BindingIdentifier, ClassBody, ClassElement, DUMMY_SP, Expr,
    FormalParameterKind, Function, FunctionType, MethodDefinitionKind, PropertyKey, ScopeId, Stmt,
    SubRange, VariableKind,
};
use swc_next_ecma_semantic::{
    SymbolFlags,
    scope::{ScopeFlags, ScopeKind},
};

use super::ClassBinding;
use crate::context::{BoundIdentifier, TransformCtx};

/// Initializers execute as methods of the original class. They keep its
/// private environment and home object, and cannot accidentally capture
/// constructor parameters or body locals.
pub(super) struct Method {
    pub function: Function,
    pub scope: ScopeId,
    pub statements: Vec<Stmt>,
}

impl Method {
    pub fn new(ctx: &mut TransformCtx<'_, '_>) -> Self {
        let params = ctx.parameters(FormalParameterKind::UniqueFormalParameters, [], None);
        let function = ctx.add_node(|ast| {
            let body = ast.function_body(DUMMY_SP, SubRange::empty(), SubRange::empty());
            ast.function(
                DUMMY_SP,
                FunctionType::FunctionExpression,
                None,
                None,
                None,
                params,
                None,
                body,
                false,
                false,
            )
        });
        let flags = ScopeFlags::STRICT | ScopeFlags::ARGUMENTS_BARRIER;
        let scope = ctx.create_child_scope(
            ctx.current_scope(),
            function.node_id(),
            ScopeKind::Function,
            flags,
        );
        Self {
            function,
            scope,
            statements: Vec::new(),
        }
    }

    pub fn push(&mut self, expr: Expr, ctx: &mut TransformCtx<'_, '_>) {
        self.statements
            .push(ctx.add_node(|ast| ast.stmt_expression_statement(DUMMY_SP, expr)));
    }

    pub fn parameter_fields(&self, body: ClassBody, count: usize, ctx: &mut TransformCtx<'_, '_>) {
        ctx.in_scope(self.scope, |ctx| {
            let mut ids = Vec::with_capacity(count);
            for slot in body.body(ctx.ast).iter().take(count) {
                let field = ctx
                    .ast
                    .get_node_in_sub_range(slot)
                    .as_property_definition(ctx.ast)
                    .expect("parameter field");
                let id = ctx.parameter("_param");
                ids.push(id.identifier);
                let value = id.read(ctx);
                field.set_value(ctx.ast, Some(value));
            }
            let params = ctx.parameters(FormalParameterKind::UniqueFormalParameters, ids, None);
            self.function.set_params(ctx.ast, params);
        });
    }

    pub fn super_call(&mut self, ctx: &mut TransformCtx<'_, '_>) {
        let call = ctx.in_scope(self.scope, |ctx| {
            let rest = ctx.parameter("_args");
            let params = ctx.parameters(
                FormalParameterKind::UniqueFormalParameters,
                [],
                Some(rest.identifier),
            );
            self.function.set_params(ctx.ast, params);
            let args = rest.read(ctx);
            let args = ctx.ast.argument_spread_element(DUMMY_SP, args);
            let callee = ctx.add_node(|ast| ast.expr_super(DUMMY_SP));
            ctx.call(callee, [args])
        });
        self.push(call, ctx);
    }

    pub fn constructor(self, ctx: &mut TransformCtx<'_, '_>) -> ClassElement {
        let key = ctx.add_node(|ast| {
            let name = ast.add_utf8("constructor");
            PropertyKey::IdentifierName(ast.identifier_name(DUMMY_SP, name))
        });
        self.finish(key, MethodDefinitionKind::Constructor, false, ctx)
    }

    pub fn initializer(
        self,
        binding: &ClassBinding,
        is_static: bool,
        pending: &mut Vec<Expr>,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> ClassElement {
        let state = binding.id.read(ctx);
        let key = ctx.member(state, if is_static { "statics" } else { "instance" });
        let key = super::prepend_keys(pending, key, ctx);
        self.finish(
            PropertyKey::Expr(key),
            MethodDefinitionKind::Method,
            is_static,
            ctx,
        )
    }

    fn finish(
        self,
        key: PropertyKey,
        kind: MethodDefinitionKind,
        is_static: bool,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> ClassElement {
        let body = self.function.body(ctx.ast);
        let statements = ctx.ast.add_sub_range(self.statements);
        body.set_body(ctx.ast, statements);
        ctx.add_node(|ast| {
            ast.class_element_method_definition(
                DUMMY_SP,
                SubRange::empty(),
                key,
                self.function,
                kind,
                kind != MethodDefinitionKind::Constructor,
                is_static,
                false,
                false,
                false,
                Accessibility::None,
            )
        })
    }
}

pub(super) fn prepend_init(
    constructor: Function,
    binding: &ClassBinding,
    parameters: &[BindingIdentifier],
    derived: bool,
    ctx: &mut TransformCtx<'_, '_>,
) -> Option<BoundIdentifier> {
    let scope = ctx
        .semantic()
        .scope_of(constructor.node_id())
        .expect("constructor scope");
    let scope = ctx.semantic().scope_function_body(scope).unwrap_or(scope);
    ctx.in_scope(scope, |ctx| {
        let body = constructor.body(ctx.ast);
        let call = |ctx: &mut TransformCtx<'_, '_>| {
            let this = ctx.add_node(|ast| ast.expr_this_expression(DUMMY_SP));
            if parameters.is_empty() {
                return binding.call("init", [this], ctx);
            }
            let values = parameters
                .iter()
                .map(|&identifier| {
                    let name = identifier.name(ctx.ast);
                    let value = ctx.read_name(name, DUMMY_SP);
                    Some(Argument::Expr(value))
                })
                .collect::<Vec<_>>();
            let items = ctx.ast.add_sub_range(values);
            let args = ctx.add_node(|ast| ast.expr_array_expression(DUMMY_SP, items));
            binding.call("init", [this, args], ctx)
        };
        let (stmt, init) = if derived {
            // A super call may be inside a block or an arrow that shadows a
            // parameter. Read all parameter values in the constructor scope.
            let init = BoundIdentifier::named(
                ctx,
                scope,
                "_initProperties",
                SymbolFlags::BLOCK_SCOPED_VAR | SymbolFlags::CONST_VAR,
            );
            let arrow = ctx.arrow([], |ctx, []| call(ctx));
            (
                ctx.binding_statement(VariableKind::Const, init.identifier, Some(arrow)),
                Some(init),
            )
        } else {
            let expr = call(ctx);
            (
                ctx.add_node(|ast| ast.stmt_expression_statement(DUMMY_SP, expr)),
                None,
            )
        };
        let mut list = Vec::with_capacity(body.body(ctx.ast).len() + 1);
        list.push(stmt);
        list.extend(
            body.body(ctx.ast)
                .iter()
                .map(|slot| ctx.ast.get_node_in_sub_range(slot)),
        );
        let stmts = ctx.ast.add_sub_range(list);
        body.set_body(ctx.ast, stmts);
        init
    })
}
