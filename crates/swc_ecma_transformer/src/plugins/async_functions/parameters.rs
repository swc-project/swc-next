//! Parameter evaluation before entering a generator or an isolated async body.
use swc_next_ecma_ast::{
    Argument, AstUtf8, CatchClause, DUMMY_SP, Expr, FormalParameterKind, FormalParameters,
    FunctionBody, Stmt, SubRange,
};

use crate::context::TransformCtx;

pub(super) struct Parameters {
    guard: Option<Stmt>,
    variables: Option<Stmt>,
    init: Stmt,
    reject: Option<CatchClause>,
    pub(super) arguments: Option<Expr>,
}

impl Parameters {
    pub(super) fn new(
        body: FunctionBody,
        init: Stmt,
        copies: Vec<AstUtf8>,
        arrow: bool,
        generator: bool,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> (Self, FormalParameters) {
        let guard = (!arrow).then(|| {
            let target = ctx.new_target();
            let error = ctx.intrinsic("TypeError");
            ctx.add_node(|ast| {
                let error = ast.expr_new_expression(DUMMY_SP, error, None, SubRange::empty());
                let throw = ast.stmt_throw_statement(DUMMY_SP, error);
                ast.stmt_if_statement(DUMMY_SP, target, throw, None)
            })
        });
        // Async generators throw on parameter failure just like synchronous
        // generators. Only an ordinary async function returns a rejected promise.
        let reject = (!generator).then(|| {
            ctx.catch_clause(ctx.current_scope(), |ctx, error| {
                let promise = ctx.intrinsic("Promise");
                let reject = ctx.member(promise, "reject");
                let value = ctx.call(reject, [Argument::Expr(error)]);
                ctx.add_node(|ast| ast.stmt_return_statement(DUMMY_SP, Some(value)))
            })
        });
        let variables = ctx.take_variables(body.node_id());
        let mut bindings = Vec::new();
        let mut values = Vec::new();
        for name in copies {
            bindings.push(ctx.ast.binding_identifier(DUMMY_SP, name));
            values.push(Some(Argument::Expr(ctx.read_name(name, DUMMY_SP))));
        }
        let arguments = (!values.is_empty()).then(|| {
            let values = ctx.ast.add_sub_range(values);
            ctx.add_node(|ast| ast.expr_array_expression(DUMMY_SP, values))
        });
        let params = ctx.parameters(FormalParameterKind::FormalParameters, bindings, None);
        (
            Self {
                guard,
                variables,
                init,
                reject,
                arguments,
            },
            params,
        )
    }

    pub(super) fn append(
        self,
        statements: &mut Vec<Stmt>,
        result: Stmt,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        statements.extend(self.guard);
        statements.extend(self.variables);
        if let Some(handler) = self.reject {
            let body = ctx.ast.add_sub_range([self.init, result]);
            let block = ctx.add_node(|ast| ast.block_statement(DUMMY_SP, body));
            statements.push(
                ctx.add_node(|ast| ast.stmt_try_statement(DUMMY_SP, block, Some(handler), None)),
            );
        } else {
            statements.extend([self.init, result]);
        }
    }
}
