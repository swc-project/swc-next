use swc_next_ecma_ast::{
    Argument, ArrowFunctionBody, Ast, AstUtf8, DUMMY_SP, Expr, FormalParameterKind,
    FormalParameters, FunctionBody, IdentifierReference, NodeKindData, ScopeId, SubRange, Visit,
    VisitWith,
};
use swc_next_ecma_semantic::{
    ScopeModel, SymbolFlags,
    scope::{ScopeFlags, ScopeKind},
};

use crate::context::TransformCtx;

#[derive(Default)]
pub(super) struct Environment {
    pub(super) needs_scope: bool,
    pub(super) copies: Vec<AstUtf8>,
}

impl Environment {
    pub(super) fn for_parameters(params: FormalParameters, ctx: &TransformCtx<'_, '_>) -> Self {
        let scope = ctx.current_scope();
        let model = ctx.semantic();
        let body = model.scope_function_body(scope);
        let mut env = Self::default();
        for parameter in model.bindings(scope) {
            let flags = model.symbol_flags(parameter);
            if !flags.contains(SymbolFlags::PARAMETER) {
                continue;
            }
            let decl = model.declaration(model.symbol_declaration(parameter));
            let NodeKindData::BindingIdentifier(id) = ctx.ast.kind_data(decl.node) else {
                continue;
            };
            let name = id.name(ctx.ast);
            let local = if let Some(body) = body {
                let Some(local) = model.binding(body, ctx.ast.get_utf8(name).as_bytes()) else {
                    continue;
                };
                env.needs_scope = true;
                local
            } else {
                if model.declarations(parameter).len() == 1 {
                    continue;
                }
                parameter
            };
            // A function declaration takes precedence over the parameter.
            // A redeclared var receives a copy of the initial parameter value.
            if model
                .symbol_flags(local)
                .contains(SymbolFlags::FUNCTION_IMPLEMENTATION)
            {
                env.needs_scope = true;
            } else {
                env.copies.push(name);
            }
        }
        if !env.needs_scope
            && let Some(body) = body
            && model.bindings(body).next().is_some()
        {
            let mut check = Conflicts {
                ast: ctx.ast,
                model,
                body,
                found: false,
            };
            params.visit_with(&mut check);
            env.needs_scope = check.found;
        }
        env
    }

    // A lexical call keeps this, arguments, new.target and super in the
    // surrounding function while giving body declarations their own scope.
    pub(super) fn isolate(self, body: FunctionBody, ctx: &mut TransformCtx<'_, '_>) {
        let mut bindings = Vec::new();
        let mut arguments = Vec::new();
        for name in self.copies {
            bindings.push(ctx.ast.binding_identifier(DUMMY_SP, name));
            arguments.push(Argument::Expr(ctx.read_name(name, DUMMY_SP)));
        }
        let params = ctx.parameters(FormalParameterKind::ArrowFormalParameters, bindings, None);
        let inner =
            ctx.add_node(|ast| ast.function_body(DUMMY_SP, SubRange::empty(), body.body(ast)));
        let arrow = ctx.add_node(|ast| {
            ast.arrow_function_expression(
                DUMMY_SP,
                false,
                false,
                None,
                params,
                None,
                ArrowFunctionBody::FunctionBody(inner),
            )
        });
        let scope = ctx.current_scope();
        let flags = ctx.semantic().scope(scope).flags & ScopeFlags::STRICT;
        if let Some(existing) = ctx.semantic().scope_function_body(scope) {
            ctx.convert_scope(existing, arrow.node_id(), ScopeKind::Function, flags);
        } else {
            let child = ctx.create_child_scope(scope, arrow.node_id(), ScopeKind::Function, flags);
            ctx.adopt_unvisited_children(scope, child);
        }
        let call = ctx.call(Expr::ArrowFunctionExpression(arrow), arguments);
        let result = ctx.add_node(|ast| ast.stmt_return_statement(DUMMY_SP, Some(call)));
        let statements = ctx.ast.add_sub_range([result]);
        body.set_body(ctx.ast, statements);
    }
}

// Only inspect parameter expressions when moving them could capture a body
// binding. Closures created by a default also resolve through this environment.
struct Conflicts<'c, 'a> {
    ast: &'c Ast<'a>,
    model: &'c ScopeModel<'a>,
    body: ScopeId,
    found: bool,
}

impl<'a> Visit<'a> for Conflicts<'_, 'a> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn visit_identifier_reference(&mut self, id: IdentifierReference) {
        let name = self.ast.get_utf8(id.name(self.ast));
        self.found |= name == "eval" || self.model.binding(self.body, name.as_bytes()).is_some();
    }
}
