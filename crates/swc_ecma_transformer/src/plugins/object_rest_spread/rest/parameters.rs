use swc_next_ecma_ast::{
    AstUtf8, BinaryOperator, BindingPattern, DUMMY_SP, Decl, Expr, FormalParameterPattern,
    FormalParameters, NodeKindData, ObjectPropertyKind, PropertyKey, PropertyKind, Stmt, SubRange,
    VariableKind,
};
use swc_next_ecma_semantic::scope::ScopeFlags;

mod environment;

use super::{Lowerer, Rest};
use crate::context::{Anchor, TransformCtx};
use crate::plugins::class::anonymous_function_or_class;

impl Rest {
    pub(crate) fn has_parameters(&self, params: FormalParameters) -> bool {
        self.patterns.contains_key(&params.node_id())
    }

    pub(crate) fn exit_formal_parameters(
        &mut self,
        params: FormalParameters,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<(Stmt, Vec<AstUtf8>)> {
        let owner = ctx.parent()?;
        let (body, asynchronous, generator) = match ctx.ast.kind_data(owner) {
            NodeKindData::Function(f) => (
                f.body(ctx.ast).node_id(),
                f.r#async(ctx.ast),
                f.generator(ctx.ast),
            ),
            NodeKindData::ArrowFunctionExpression(arrow) => (
                arrow
                    .body(ctx.ast)
                    .as_function_body(ctx.ast)
                    .map_or(owner, |body| body.node_id()),
                arrow.r#async(ctx.ast),
                false,
            ),
            _ => return None,
        };
        let scope = ctx.current_scope();
        let body_scope = ctx.semantic().scope_function_body(scope);
        let mut eager = None;
        if let NodeKindData::FunctionBody(block) = ctx.ast.kind_data(body) {
            let environment = environment::Environment::for_parameters(params, ctx);
            if generator || asynchronous && environment.needs_scope {
                self.isolated = true;
                eager = Some(environment.copies);
            } else if environment.needs_scope {
                environment.isolate(block, ctx);
                self.isolated = true;
            }
        }
        // A default can capture a later binding. Initialize the whole non-simple
        // suffix together and keep later bindings in the temporal dead zone.
        let kind = if body_scope.is_some() || body == owner {
            VariableKind::Let
        } else {
            VariableKind::Var
        };
        let mut declarations = Vec::new();
        let mut has_default = false;
        for slot in params.items(ctx.ast).iter() {
            let item = ctx.ast.get_node_in_sub_range(slot);
            let Some(param) = item.as_formal_parameter(ctx.ast) else {
                continue;
            };
            let mut pattern: BindingPattern = param.pattern(ctx.ast).into();
            if declarations.is_empty()
                && pattern.is_binding_identifier(ctx.ast)
                && param.initializer(ctx.ast).is_none()
            {
                continue;
            }
            let temp = ctx.parameter("_param");
            param.set_pattern(
                ctx.ast,
                FormalParameterPattern::BindingIdentifier(temp.identifier),
            );
            let mut value = temp.read(ctx);
            if let Some(default) = param.initializer(ctx.ast) {
                // Preserve Function.length at the first default.
                let placeholder = (!has_default).then(|| ctx.undefined());
                param.set_initializer(ctx.ast, placeholder);
                has_default = true;
                if pattern.is_binding_identifier(ctx.ast)
                    && anonymous_function_or_class(default, ctx.ast)
                {
                    (pattern, value) = named_default(pattern, value, default, ctx);
                } else {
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
            }
            Lowerer::declarations(ctx, self, kind, &mut declarations).declare(pattern, value);
        }
        if let Some(rest) = params.rest(ctx.ast) {
            let pattern: BindingPattern = rest.argument(ctx.ast).into();
            let temp = ctx.parameter("_param");
            rest.set_argument(
                ctx.ast,
                FormalParameterPattern::BindingIdentifier(temp.identifier),
            );
            Lowerer::declarations(ctx, self, kind, &mut declarations).unpack(pattern, temp);
        } else if !has_default
            && params.items(ctx.ast).len() > 1
            && !ctx
                .semantic()
                .scope(scope)
                .flags
                .contains(ScopeFlags::STRICT)
            && matches!(ctx.ast.kind_data(owner), NodeKindData::Function(_))
        {
            // A simple parameter list in sloppy code aliases arguments[i].
            let args = ctx.parameter("_args");
            let rest = ctx.add_node(|ast| {
                ast.formal_parameter_rest(
                    DUMMY_SP,
                    SubRange::empty(),
                    FormalParameterPattern::BindingIdentifier(args.identifier),
                    None,
                )
            });
            params.set_rest(ctx.ast, Some(rest));
        }
        let declarations = ctx.ast.add_sub_range(declarations);
        let decl =
            ctx.add_node(|ast| ast.variable_declaration(DUMMY_SP, kind, declarations, false));
        let statement = Stmt::Declaration(Decl::VariableDeclaration(decl));
        if let Some(copies) = eager {
            return Some((statement, copies));
        }
        ctx.inject_statement(body, statement, Anchor::First);
        None
    }
}

// Native binding initialization supplies the name before a class can observe
// it in a static initializer. A plain object avoids invoking an array iterator.
fn named_default(
    binding: BindingPattern,
    value: Expr,
    default: Expr,
    ctx: &mut TransformCtx<'_, '_>,
) -> (BindingPattern, Expr) {
    let pattern = ctx.add_node(|ast| {
        let key = PropertyKey::Expr(ast.expr_numeric_literal(DUMMY_SP, 0.0, None));
        let default =
            BindingPattern::AssignmentPattern(ast.assignment_pattern(DUMMY_SP, binding, default));
        let field = ast.binding_property(DUMMY_SP, key, default, false, false);
        let fields = ast.add_sub_range([field]);
        ast.object_pattern(DUMMY_SP, fields, None)
    });
    let object = ctx.add_node(|ast| {
        let key = PropertyKey::Expr(ast.expr_numeric_literal(DUMMY_SP, 0.0, None));
        let field = ast.object_property(
            DUMMY_SP,
            key,
            value,
            PropertyKind::Init,
            false,
            false,
            false,
        );
        let fields = ast.add_sub_range([ObjectPropertyKind::ObjectProperty(field)]);
        ast.expr_object_expression(DUMMY_SP, fields)
    });
    (BindingPattern::ObjectPattern(pattern), object)
}
