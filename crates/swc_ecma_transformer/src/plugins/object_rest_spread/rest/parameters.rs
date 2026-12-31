use swc_next_ecma_ast::{
    BinaryOperator, BindingPattern, DUMMY_SP, Decl, FormalParameterPattern, FormalParameters,
    NodeKindData, Stmt, VariableKind,
};
use swc_next_ecma_semantic::SymbolFlags;

use super::{Lowerer, Rest};
use crate::context::{Anchor, BoundIdentifier, TransformCtx};

impl Rest {
    pub(crate) fn exit_formal_parameters(
        &self,
        params: FormalParameters,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        if self.patterns.is_empty() {
            return;
        }
        let Some(owner) = ctx.parent() else { return };
        let body = match ctx.ast.kind_data(owner) {
            NodeKindData::Function(function) => function.body(ctx.ast).node_id(),
            NodeKindData::ArrowFunctionExpression(arrow) => arrow
                .body(ctx.ast)
                .as_function_body(ctx.ast)
                .map_or(owner, |body| body.node_id()),
            _ => return,
        };
        let mut declarations = Vec::new();
        // Later parameters may use a rest binding. Move the remaining defaults
        // in source order and preserve the first default for Function.length.
        for slot in params.items(ctx.ast).iter() {
            let item = ctx.ast.get_node_in_sub_range(slot);
            let Some(param) = item.as_formal_parameter(ctx.ast) else {
                continue;
            };
            let pattern: BindingPattern = param.pattern(ctx.ast).into();
            if declarations.is_empty() && !self.contains(pattern) {
                continue;
            }
            let temp = parameter(ctx);
            param.set_pattern(
                ctx.ast,
                FormalParameterPattern::BindingIdentifier(temp.identifier),
            );
            let mut value = temp.read(ctx);
            if let Some(default) = param.initializer(ctx.ast) {
                let undefined = ctx.undefined();
                param.set_initializer(ctx.ast, Some(undefined));
                let undefined = ctx.undefined();
                let test = ctx.add_node(|ast| {
                    ast.expr_binary_expression(
                        DUMMY_SP,
                        value,
                        undefined,
                        BinaryOperator::StrictEqual,
                    )
                });
                let fallback = temp.read(ctx);
                value = ctx.add_node(|ast| {
                    ast.expr_conditional_expression(DUMMY_SP, test, default, fallback)
                });
            }
            Lowerer::declarations(ctx, self, VariableKind::Var, &mut declarations)
                .declare(pattern, value);
        }
        if let Some(rest) = params.rest(ctx.ast) {
            let pattern: BindingPattern = rest.argument(ctx.ast).into();
            if self.contains(pattern)
                || (!declarations.is_empty() && !pattern.is_binding_identifier(ctx.ast))
            {
                let temp = parameter(ctx);
                rest.set_argument(
                    ctx.ast,
                    FormalParameterPattern::BindingIdentifier(temp.identifier),
                );
                Lowerer::declarations(ctx, self, VariableKind::Var, &mut declarations)
                    .unpack(pattern, temp);
            }
        }
        if !declarations.is_empty() {
            let declarations = ctx.ast.add_sub_range(declarations);
            let decl = ctx.add_node(|ast| {
                ast.variable_declaration(DUMMY_SP, VariableKind::Var, declarations, false)
            });
            ctx.inject_statement(
                body,
                Stmt::Declaration(Decl::VariableDeclaration(decl)),
                Anchor::First,
            );
        }
    }
}

fn parameter(ctx: &mut TransformCtx<'_, '_>) -> BoundIdentifier {
    BoundIdentifier::named(
        ctx,
        ctx.current_scope(),
        "_param",
        SymbolFlags::PARAMETER | SymbolFlags::FUNCTION_SCOPED_VAR,
    )
}
