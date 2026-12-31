use swc_next_ecma_ast::{
    Argument, ArrowFunctionBody, ArrowFunctionExpression, CloneIn, DUMMY_SP, Expr,
    FormalParameterKind, FormalParameters, Function, FunctionBody, FunctionType, NodeId, ScopeId,
    Stmt, SubRange,
};
use swc_next_ecma_semantic::scope::{ScopeFlags, ScopeKind};

use crate::{
    Assumptions,
    context::{HelperKind, TransformCtx},
};

use super::lexical::Captures;

pub(super) struct Wrapper {
    pub(super) owner: NodeId,
    pub(super) scope: ScopeId,
    pub(super) captures: Captures,
    pub(super) arrow: bool,
    generator: Function,
    arity: usize,
    pub(super) helper: HelperKind,
}

impl Wrapper {
    /// Transfer the original parameter and body scopes together. The new
    /// wrapper owns only forwarding parameters and lexical captures.
    pub(super) fn new(
        owner: NodeId,
        params: FormalParameters,
        body: FunctionBody,
        arrow: bool,
        helper: HelperKind,
        assumptions: Assumptions,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Self {
        let arity = if assumptions.contains(Assumptions::IGNORE_FUNCTION_LENGTH) {
            0
        } else {
            params
                .items(ctx.ast)
                .iter()
                .take_while(|&slot| {
                    let param = ctx.ast.get_node_in_sub_range(slot);
                    param
                        .as_formal_parameter(ctx.ast)
                        .is_some_and(|param| param.initializer(ctx.ast).is_none())
                })
                .count()
        };
        let generator = ctx.add_node(|ast| {
            ast.function(
                DUMMY_SP,
                FunctionType::FunctionExpression,
                None,
                None,
                None,
                params,
                None,
                body,
                true,
                false,
            )
        });
        let original = ctx.current_scope();
        let old = ctx.semantic().scope(original);
        let parent = old.parent.expect("function parent");
        ctx.convert_scope(
            original,
            generator.node_id(),
            ScopeKind::Function,
            old.flags | ScopeFlags::ARGUMENTS_BARRIER,
        );
        let mut flags = old.flags & ScopeFlags::STRICT;
        flags.set(ScopeFlags::ARGUMENTS_BARRIER, !arrow);
        let scope = ctx.create_child_scope(parent, owner, ScopeKind::Function, flags);
        ctx.reparent_scope(original, scope);
        Self {
            owner,
            scope,
            captures: Captures::default(),
            arrow,
            generator,
            arity,
            helper,
        }
    }

    pub(super) fn finish_function(self, node: Function, ctx: &mut TransformCtx<'_, '_>) {
        let params = node.params(ctx.ast);
        self.generator.set_params(ctx.ast, params);
        self.generator.set_body(ctx.ast, node.body(ctx.ast));
        let kind = params.kind(ctx.ast);
        params.set_kind(ctx.ast, FormalParameterKind::FormalParameters);
        ctx.in_scope(self.scope, |ctx| {
            let args = (0..self.arity)
                .map(|_| ctx.parameter("_arg").identifier)
                .collect::<Vec<_>>();
            let params = ctx.parameters(kind, args, None);
            node.set_params(ctx.ast, params);
            node.set_async(ctx.ast, false);
            node.set_generator(ctx.ast, false);
            let receiver = ctx.add_node(|ast| ast.expr_this_expression(DUMMY_SP));
            let name = ctx.ast.add_utf8("arguments");
            let arguments = ctx.read_name(name, DUMMY_SP);
            let call = self.call(receiver, arguments, ctx);
            let body = self.body(call, ctx);
            node.set_body(ctx.ast, body);
        })
    }

    pub(super) fn finish_arrow(
        self,
        node: ArrowFunctionExpression,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        let body = ctx.arrow_body(node);
        self.generator.set_body(ctx.ast, body);
        let params = node.params(ctx.ast);
        params.set_kind(ctx.ast, FormalParameterKind::FormalParameters);
        self.generator.set_params(ctx.ast, params);
        ctx.in_scope(self.scope, |ctx| {
            let mut forwarded = Vec::new();
            let mut bindings = Vec::new();
            for _ in 0..self.arity {
                let arg = ctx.parameter("_arg");
                bindings.push(arg.identifier);
                forwarded.push(Some(Argument::Expr(arg.read(ctx))));
            }
            let rest = ctx.parameter("_args");
            let params = ctx.parameters(
                FormalParameterKind::ArrowFormalParameters,
                bindings,
                Some(rest.identifier),
            );
            node.set_params(ctx.ast, params);
            node.set_async(ctx.ast, false);
            let rest = rest.read(ctx);
            let args = if forwarded.is_empty() {
                rest
            } else {
                forwarded.push(Some(ctx.ast.argument_spread_element(DUMMY_SP, rest)));
                let elements = ctx.ast.add_sub_range(forwarded);
                ctx.add_node(|ast| ast.expr_array_expression(DUMMY_SP, elements))
            };
            let receiver = ctx.undefined();
            let call = self.call(receiver, args, ctx);
            if self.captures.is_empty() {
                node.set_body(ctx.ast, ArrowFunctionBody::Expr(call));
                node.set_expression(ctx.ast, true);
            } else {
                let body = self.body(call, ctx);
                node.set_body(ctx.ast, ArrowFunctionBody::FunctionBody(body));
                node.set_expression(ctx.ast, false);
            }
        })
    }

    fn call(&self, receiver: Expr, arguments: Expr, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        let helper = ctx.helper_reference(self.helper, self.scope);
        let generator = Argument::Expr(Expr::Function(self.generator));
        let receiver = Argument::Expr(receiver);
        let arguments = Argument::Expr(arguments);
        if self.arrow {
            ctx.call(helper, [generator, receiver, arguments])
        } else {
            let target = Argument::Expr(ctx.new_target());
            ctx.call(helper, [generator, receiver, arguments, target])
        }
    }

    fn body(self, call: Expr, ctx: &mut TransformCtx<'_, '_>) -> FunctionBody {
        let mut statements = self.captures.into_statements();
        statements.push(Stmt::ReturnStatement(
            ctx.ast.return_statement(DUMMY_SP, Some(call)),
        ));
        let statements = ctx.ast.add_sub_range(statements);
        // A strict directive also governs the forwarding function's receiver.
        let directives = if self.arrow {
            SubRange::empty()
        } else {
            self.generator
                .body(ctx.ast)
                .directives(ctx.ast)
                .clone_in(ctx.ast)
        };
        ctx.add_node(|ast| ast.function_body(DUMMY_SP, directives, statements))
    }
}
