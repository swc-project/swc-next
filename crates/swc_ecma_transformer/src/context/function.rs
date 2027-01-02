use swc_next_ecma_ast::{
    ArrowFunctionBody, ArrowFunctionExpression, BindingIdentifier, BindingPattern, CatchClause,
    DUMMY_SP, Expr, FormalParameterItem, FormalParameterKind, FormalParameterPattern,
    FormalParameters, FunctionBody, ScopeId, Stmt, SubRange,
};
use swc_next_ecma_semantic::{
    SymbolFlags,
    scope::{ScopeFlags, ScopeKind},
};

use super::{BoundIdentifier, ScopeFrame, TransformCtx};

impl TransformCtx<'_, '_> {
    /// Generate nodes in a new lexical environment without visiting an
    /// already completed subtree again.
    pub(crate) fn in_scope<R>(&mut self, scope: ScopeId, build: impl FnOnce(&mut Self) -> R) -> R {
        let previous = self.state.scope;
        self.state.scope = ScopeFrame {
            id: scope,
            depth: self.state.path.len(),
            adopt_from: None,
        };
        let result = build(self);
        self.state.scope = previous;
        result
    }

    /// A generated catch parameter has a fresh binding scoped to the handler.
    pub(crate) fn catch_clause(
        &mut self,
        parent: ScopeId,
        build: impl FnOnce(&mut Self, Expr) -> Stmt,
    ) -> CatchClause {
        let body = self.ast.block_statement(DUMMY_SP, SubRange::empty());
        let handler = self.ast.catch_clause(DUMMY_SP, None, None, body);
        let flags = self.semantic().scope(parent).flags & ScopeFlags::STRICT;
        let scope = self.create_child_scope(parent, handler.node_id(), ScopeKind::Block, flags);
        self.in_scope(scope, |ctx| {
            let error = BoundIdentifier::named(
                ctx,
                scope,
                "_error",
                SymbolFlags::CATCH_VAR | SymbolFlags::FUNCTION_SCOPED_VAR,
            );
            handler.set_param(
                ctx.ast,
                Some(BindingPattern::BindingIdentifier(error.identifier)),
            );
            let reason = error.read(ctx);
            let statement = build(ctx, reason);
            let statements = ctx.ast.add_sub_range([statement]);
            body.set_body(ctx.ast, statements);
        });
        handler
    }

    pub(crate) fn new_target(&mut self) -> Expr {
        self.add_node(|ast| {
            let new = ast.add_utf8("new");
            let target = ast.add_utf8("target");
            let new = ast.identifier_name(DUMMY_SP, new);
            let target = ast.identifier_name(DUMMY_SP, target);
            ast.expr_meta_property(DUMMY_SP, new, target)
        })
    }

    pub(crate) fn parameter(&mut self, base: &str) -> BoundIdentifier {
        BoundIdentifier::named(
            self,
            self.current_scope(),
            base,
            SymbolFlags::PARAMETER | SymbolFlags::FUNCTION_SCOPED_VAR,
        )
    }

    pub(crate) fn parameters(
        &mut self,
        kind: FormalParameterKind,
        items: impl IntoIterator<Item = BindingIdentifier>,
        rest: Option<BindingIdentifier>,
    ) -> FormalParameters {
        let items: Vec<_> = items
            .into_iter()
            .map(|id| {
                FormalParameterItem::FormalParameter(self.ast.formal_parameter(
                    DUMMY_SP,
                    SubRange::empty(),
                    FormalParameterPattern::BindingIdentifier(id),
                    None,
                    None,
                    false,
                ))
            })
            .collect();
        let items = self.ast.add_sub_range(items);
        let rest = rest.map(|id| {
            self.ast.formal_parameter_rest(
                DUMMY_SP,
                SubRange::empty(),
                FormalParameterPattern::BindingIdentifier(id),
                None,
            )
        });
        self.add_node(|ast| ast.formal_parameters(DUMMY_SP, items, rest, kind))
    }

    /// Make room for statements in a concise arrow. The original expression
    /// becomes the return value so injecting a temporary preserves the result.
    pub(crate) fn arrow_body(&mut self, node: ArrowFunctionExpression) -> FunctionBody {
        let body = node.body(self.ast);
        if let Some(body) = body.as_function_body(self.ast) {
            return body;
        }
        let value = body.as_expr(self.ast).expect("concise arrow expression");
        let block = self.add_node(|ast| {
            let ret = ast.stmt_return_statement(DUMMY_SP, Some(value));
            let stmts = ast.add_sub_range([ret]);
            ast.function_body(DUMMY_SP, SubRange::empty(), stmts)
        });
        node.set_body(self.ast, ArrowFunctionBody::FunctionBody(block));
        node.set_expression(self.ast, false);
        block
    }

    /// Build an expression arrow with its own registered parameters. The
    /// builder runs in the new scope, including for references it creates.
    pub(crate) fn arrow<const N: usize>(
        &mut self,
        names: [&str; N],
        build: impl FnOnce(&mut Self, [BoundIdentifier; N]) -> Expr,
    ) -> Expr {
        let params = self.parameters(FormalParameterKind::ArrowFormalParameters, [], None);
        let arrow = self.add_node(|ast| {
            let placeholder = ast.expr_null_literal(DUMMY_SP);
            ast.arrow_function_expression(
                DUMMY_SP,
                true,
                false,
                None,
                params,
                None,
                ArrowFunctionBody::Expr(placeholder),
            )
        });
        let parent = self.current_scope();
        let flags = self.semantic().scope(parent).flags & ScopeFlags::STRICT;
        let scope = self.create_child_scope(parent, arrow.node_id(), ScopeKind::Function, flags);
        self.in_scope(scope, |ctx| {
            let ids = names.map(|name| ctx.parameter(name));
            if N != 0 {
                let params = ctx.parameters(
                    FormalParameterKind::ArrowFormalParameters,
                    ids.map(|id| id.identifier),
                    None,
                );
                arrow.set_params(ctx.ast, params);
            }
            let result = build(ctx, ids);
            arrow.set_body(ctx.ast, ArrowFunctionBody::Expr(result));
        });
        Expr::ArrowFunctionExpression(arrow)
    }
}
