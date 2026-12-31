use swc_next_ecma_ast::{
    Argument, ArrowFunctionBody, ArrowFunctionExpression, AstUtf8, CloneIn, DUMMY_SP, Expr,
    FormalParameterKind, FormalParameters, Function, FunctionBody, FunctionType, NodeId,
    NodeKindData, ScopeId, Stmt, SubRange, VariableKind,
};
use swc_next_ecma_semantic::{
    SymbolFlags,
    scope::{ScopeFlags, ScopeKind},
};

use crate::{
    Assumptions,
    context::{Anchor, BoundIdentifier, HelperKind, TransformCtx},
};

use super::{Mode, lexical::Captures, parameters::Parameters};

pub(super) struct Wrapper {
    pub(super) owner: NodeId,
    pub(super) scope: ScopeId,
    pub(super) captures: Captures,
    pub(super) arrow: bool,
    inner: Function,
    arity: usize,
    pub(super) mode: Mode,
    pub(super) parameters: Option<Parameters>,
}

impl Wrapper {
    /// Transfer the original parameter and body scopes together. The new
    /// wrapper owns only forwarding parameters and lexical captures.
    pub(super) fn new(
        owner: NodeId,
        params: FormalParameters,
        body: FunctionBody,
        arrow: bool,
        mode: Mode,
        assumptions: Assumptions,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Self {
        let arity =
            if mode == Mode::Native || assumptions.contains(Assumptions::IGNORE_FUNCTION_LENGTH) {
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
        let inner = ctx.add_node(|ast| {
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
            inner.node_id(),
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
            inner,
            arity,
            mode,
            parameters: None,
        }
    }

    pub(super) fn initialize_parameters(
        &mut self,
        body: FunctionBody,
        init: Stmt,
        copies: Vec<AstUtf8>,
        generator: bool,
        asynchronous: bool,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        let (parameters, bindings) =
            Parameters::new(body, init, copies, self.arrow, generator, ctx);
        self.parameters = Some(parameters);
        self.inner.set_params(ctx.ast, bindings);
        self.inner
            .set_generator(ctx.ast, self.mode != Mode::Native || generator);
        self.inner
            .set_async(ctx.ast, self.mode == Mode::Native && asynchronous);
    }

    pub(super) fn finish_function(self, node: Function, ctx: &mut TransformCtx<'_, '_>) {
        self.inner.set_body(ctx.ast, node.body(ctx.ast));
        ctx.in_scope(self.scope, |ctx| {
            if self.parameters.is_none() {
                let params = node.params(ctx.ast);
                self.inner.set_params(ctx.ast, params);
                let kind = params.kind(ctx.ast);
                params.set_kind(ctx.ast, FormalParameterKind::FormalParameters);
                let args = (0..self.arity)
                    .map(|_| ctx.parameter("_arg").identifier)
                    .collect::<Vec<_>>();
                let params = ctx.parameters(kind, args, None);
                node.set_params(ctx.ast, params);
            }
            node.set_async(ctx.ast, false);
            node.set_generator(ctx.ast, false);
            let receiver = ctx.add_node(|ast| ast.expr_this_expression(DUMMY_SP));
            let arguments = self
                .parameters
                .as_ref()
                .and_then(|params| params.arguments)
                .unwrap_or_else(|| {
                    let name = ctx.ast.add_utf8("arguments");
                    ctx.read_name(name, DUMMY_SP)
                });
            let call = self.call(Some(node), receiver, arguments, ctx);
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
        self.inner.set_body(ctx.ast, body);
        ctx.in_scope(self.scope, |ctx| {
            let args = if let Some(parameters) = &self.parameters {
                parameters.arguments.unwrap_or_else(|| {
                    ctx.add_node(|ast| ast.expr_array_expression(DUMMY_SP, SubRange::empty()))
                })
            } else {
                self.forward_arrow(node, ctx)
            };
            node.set_async(ctx.ast, false);
            let receiver = ctx.undefined();
            let call = self.call(None, receiver, args, ctx);
            if self.captures.is_empty() && self.parameters.is_none() {
                node.set_body(ctx.ast, ArrowFunctionBody::Expr(call));
                node.set_expression(ctx.ast, true);
            } else {
                let body = self.body(call, ctx);
                node.set_body(ctx.ast, ArrowFunctionBody::FunctionBody(body));
                node.set_expression(ctx.ast, false);
            }
        })
    }

    fn forward_arrow(&self, node: ArrowFunctionExpression, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        let params = node.params(ctx.ast);
        params.set_kind(ctx.ast, FormalParameterKind::FormalParameters);
        self.inner.set_params(ctx.ast, params);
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
        let rest = rest.read(ctx);
        if forwarded.is_empty() {
            rest
        } else {
            forwarded.push(Some(ctx.ast.argument_spread_element(DUMMY_SP, rest)));
            let elements = ctx.ast.add_sub_range(forwarded);
            ctx.add_node(|ast| ast.expr_array_expression(DUMMY_SP, elements))
        }
    }

    fn call(
        &self,
        node: Option<Function>,
        receiver: Expr,
        arguments: Expr,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let helper = match self.mode {
            Mode::Promise => ctx.helper_reference(HelperKind::Async, self.scope),
            Mode::Iterator => ctx.helper_reference(HelperKind::AsyncGenerator, self.scope),
            Mode::Native => {
                let body = Expr::Function(self.inner);
                if let Some(function) = node
                    && self.inner.generator(ctx.ast)
                    && let Some(start) = self.generator_factory(function, ctx)
                {
                    return ctx.call(start, [body, receiver, arguments].map(Argument::Expr));
                }
                let apply = ctx.member(body, "apply");
                return ctx.call(apply, [receiver, arguments].map(Argument::Expr));
            }
        };
        let generator = Argument::Expr(Expr::Function(self.inner));
        let receiver = Argument::Expr(receiver);
        let arguments = Argument::Expr(arguments);
        if self.arrow || self.parameters.is_some() {
            ctx.call(helper, [generator, receiver, arguments])
        } else {
            let target = Argument::Expr(ctx.new_target());
            ctx.call(helper, [generator, receiver, arguments, target])
        }
    }

    /// A hoisted declaration is visible before its source position. Capture
    /// the function once in its own statement list, even if it is reassigned.
    fn generator_factory(&self, node: Function, ctx: &mut TransformCtx<'_, '_>) -> Option<Expr> {
        if self.inner.r#async(ctx.ast)
            || node.function_type(ctx.ast) != FunctionType::FunctionDeclaration
        {
            return None;
        }
        let identifier = node.id(ctx.ast)?;
        let symbol = ctx.semantic().symbol_of(identifier.node_id())?;
        if ctx.semantic().declarations(symbol).len() != 1 {
            return None;
        }
        let parent = ctx.ancestors().skip(1).find(|&id| {
            !matches!(
                ctx.ast.kind_data(id),
                NodeKindData::ExportNamedDeclaration(_) | NodeKindData::ExportDefaultDeclaration(_)
            )
        })?;
        if !matches!(
            ctx.ast.kind_data(parent),
            NodeKindData::Program(_)
                | NodeKindData::FunctionBody(_)
                | NodeKindData::StaticBlock(_)
                | NodeKindData::BlockStatement(_)
                | NodeKindData::TsModuleBlock(_)
        ) {
            return None;
        }
        let scope = ctx.semantic().scope_of_symbol(symbol);
        let start = BoundIdentifier::named(
            ctx,
            scope,
            "_start",
            SymbolFlags::BLOCK_SCOPED_VAR | SymbolFlags::CONST_VAR,
        );
        let helper = ctx.helper_reference(HelperKind::Generator, scope);
        let function = BoundIdentifier { identifier, symbol }.reference_read(ctx, scope, DUMMY_SP);
        let init = ctx.call(
            helper,
            [Argument::Expr(Expr::IdentifierReference(function))],
        );
        let declaration = ctx.binding_statement(VariableKind::Const, start.identifier, Some(init));
        ctx.inject_statement(parent, declaration, Anchor::Hoisted);
        Some(start.read(ctx))
    }

    fn body(self, call: Expr, ctx: &mut TransformCtx<'_, '_>) -> FunctionBody {
        let mut statements = self.captures.into_statements();
        let result = Stmt::ReturnStatement(ctx.ast.return_statement(DUMMY_SP, Some(call)));
        if let Some(parameters) = self.parameters {
            parameters.append(&mut statements, result, ctx);
        } else {
            statements.push(result);
        }
        let statements = ctx.ast.add_sub_range(statements);
        // A strict directive also governs the forwarding function's receiver.
        let directives = if self.arrow {
            SubRange::empty()
        } else {
            self.inner
                .body(ctx.ast)
                .directives(ctx.ast)
                .clone_in(ctx.ast)
        };
        ctx.add_node(|ast| ast.function_body(DUMMY_SP, directives, statements))
    }
}
