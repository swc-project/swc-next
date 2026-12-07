use std::mem;

use swc_next_ecma_ast::*;

use crate::common::build as b;

/// Where temporary declarations can live for the current evaluation.
/// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/temporary_vars.rs#L13>.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum TempScope {
    #[default]
    StatementList,
    Inline,
}

/// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/temporary_vars.rs#L19>.
pub(crate) trait ScopedVisitor<'ast>: VisitMut<'ast> + Sized {
    fn temp_scope(&mut self) -> &mut TempScope;

    fn with_temp_scope<T>(&mut self, scope: TempScope, visit: impl FnOnce(&mut Self) -> T) -> T {
        let outer = mem::replace(self.temp_scope(), scope);
        let result = visit(self);
        *self.temp_scope() = outer;
        result
    }

    fn visit_in_temp_scope<N: VisitMutWith<'ast, Self>>(
        &mut self,
        node: N,
        scope: TempScope,
    ) -> Option<N> {
        self.with_temp_scope(scope, |visitor| node.visit_mut_with(visitor))
    }
}

// Apply the same evaluation boundaries when a pass visits a complete program
// and when the class transform descends into a subtree before lowering it.
// SWC: https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/temporary_vars.rs#L36.
macro_rules! visit_mut_temp_scopes {
    () => {
        fn visit_mut_arrow_function_expression(
            &mut self,
            node: ArrowFunctionExpression,
        ) -> Option<ArrowFunctionExpression> {
            let params = node.params(self.ast());
            if let Some(params) = self.visit_in_temp_scope(params, TempScope::Inline) {
                node.set_params(self.ast(), params);
            }
            let body = node.body(self.ast());
            if let Some(body) = self.visit_in_temp_scope(body, TempScope::StatementList) {
                node.set_body(self.ast(), body);
            }
            let is_expr = node.body(self.ast()).is_expr(self.ast());
            node.set_expression(self.ast(), is_expr);
            None
        }

        fn visit_mut_property_definition(
            &mut self,
            node: PropertyDefinition,
        ) -> Option<PropertyDefinition> {
            let decorators = node.decorators(self.ast());
            if let Some(decorators) = decorators.visit_mut_with(self) {
                node.set_decorators(self.ast(), decorators);
            }
            // Computed names are evaluated in the enclosing scope.
            let key = node.key(self.ast());
            if let Some(key) = key.visit_mut_with(self) {
                node.set_key(self.ast(), key);
            }
            if let Some(value) = node.value(self.ast())
                && let Some(value) = self.visit_in_temp_scope(value, TempScope::Inline)
            {
                node.set_value(self.ast(), Some(value));
            }
            None
        }

        fn visit_mut_formal_parameter(&mut self, node: FormalParameter) -> Option<FormalParameter> {
            let decorators = node.decorators(self.ast());
            if let Some(decorators) = decorators.visit_mut_with(self) {
                node.set_decorators(self.ast(), decorators);
            }
            let pattern = node.pattern(self.ast());
            if let Some(pattern) = self.visit_in_temp_scope(pattern, TempScope::Inline) {
                node.set_pattern(self.ast(), pattern);
            }
            if let Some(initializer) = node.initializer(self.ast())
                && let Some(initializer) = self.visit_in_temp_scope(initializer, TempScope::Inline)
            {
                node.set_initializer(self.ast(), Some(initializer));
            }
            None
        }

        fn visit_mut_formal_parameter_rest(
            &mut self,
            node: FormalParameterRest,
        ) -> Option<FormalParameterRest> {
            let decorators = node.decorators(self.ast());
            if let Some(decorators) = decorators.visit_mut_with(self) {
                node.set_decorators(self.ast(), decorators);
            }
            let argument = node.argument(self.ast());
            if let Some(argument) = self.visit_in_temp_scope(argument, TempScope::Inline) {
                node.set_argument(self.ast(), argument);
            }
            None
        }

        fn visit_mut_ts_parameter_property(
            &mut self,
            node: TsParameterProperty,
        ) -> Option<TsParameterProperty> {
            let decorators = node.decorators(self.ast());
            if let Some(decorators) = decorators.visit_mut_with(self) {
                node.set_decorators(self.ast(), decorators);
            }
            let parameter = node.parameter(self.ast());
            if let Some(parameter) = self.visit_in_temp_scope(parameter, TempScope::Inline) {
                node.set_parameter(self.ast(), parameter);
            }
            None
        }
    };
}

pub(crate) use visit_mut_temp_scopes;

/// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/temporary_vars.rs#L85>.
pub(crate) trait TempVarVisitor<'ast>: ScopedVisitor<'ast> {
    fn temp_vars(&mut self) -> &mut Vec<VariableDeclarator>;

    fn collect_temps<T>(
        &mut self,
        visit: impl FnOnce(&mut Self) -> T,
    ) -> (T, Vec<VariableDeclarator>) {
        let outer = mem::take(self.temp_vars());
        let result = visit(self);
        let vars = mem::replace(self.temp_vars(), outer);
        (result, vars)
    }

    fn collect_inline_temps<T>(
        &mut self,
        visit: impl FnOnce(&mut Self) -> T,
    ) -> (T, Vec<VariableDeclarator>) {
        if *self.temp_scope() == TempScope::Inline {
            // Eager subexpressions can use the statement list created for
            // this evaluation.
            self.with_temp_scope(TempScope::StatementList, |visitor| {
                visitor.collect_temps(visit)
            })
        } else {
            (visit(self), Vec::new())
        }
    }

    fn visit_stmts_with_temps(&mut self, statements: SubRange<Stmt>) -> SubRange<Stmt> {
        let (statements, vars) = self.with_temp_scope(TempScope::StatementList, |visitor| {
            visitor.collect_temps(|visitor| {
                statements
                    .visit_mut_children_with(visitor)
                    .unwrap_or(statements)
            })
        });
        if vars.is_empty() {
            return statements;
        }
        let declaration = b::declaration(self.ast(), VariableKind::Var, vars);
        let mut output: Vec<_> = statements
            .iter()
            .map(|slot| self.ast().get_node_in_sub_range(slot))
            .collect();
        let index = output
            .iter()
            .take_while(|statement| {
                statement
                    .as_expression_statement(self.ast())
                    .is_some_and(|statement| {
                        statement
                            .expression(self.ast())
                            .is_string_literal(self.ast())
                    })
            })
            .count();
        output.insert(index, declaration);
        self.ast().add_sub_range(output)
    }

    fn visit_arrow_body_with_temps(
        &mut self,
        body: ArrowFunctionBody,
    ) -> Option<ArrowFunctionBody> {
        visit_arrow_body(body, self, |visitor, expr| {
            let (expr, vars) =
                visitor.collect_temps(|visitor| expr.visit_mut_with(visitor).unwrap_or(expr));
            let stmts = if vars.is_empty() {
                Vec::new()
            } else {
                vec![b::declaration(visitor.ast(), VariableKind::Var, vars)]
            };
            (expr, stmts)
        })
    }
}

/// Give a concise arrow a block body when lowering introduces declarations.
/// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/temporary_vars.rs#L139>.
pub(crate) fn visit_arrow_body<'ast, V: VisitMut<'ast>>(
    body: ArrowFunctionBody,
    visitor: &mut V,
    visit_expr: impl FnOnce(&mut V, Expr) -> (Expr, Vec<Stmt>),
) -> Option<ArrowFunctionBody> {
    let Some(expr) = body.as_expr(visitor.ast()) else {
        return body.visit_mut_children_with(visitor);
    };
    let (expr, mut stmts) = visit_expr(visitor, expr);
    if !stmts.is_empty() {
        let ret = visitor.ast().stmt_return_statement(DUMMY_SP, Some(expr));
        stmts.push(ret);
        Some(ArrowFunctionBody::FunctionBody(b::function_body(
            visitor.ast(),
            stmts,
        )))
    } else {
        Some(ArrowFunctionBody::Expr(expr))
    }
}

/// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/temporary_vars.rs#L161>.
pub(crate) fn declare_inline_temps(
    ast: &mut Ast<'_>,
    expr: Expr,
    vars: Vec<VariableDeclarator>,
) -> Expr {
    if vars.is_empty() {
        return expr;
    }
    let declaration = b::declaration(ast, VariableKind::Var, vars);
    let ret = ast.stmt_return_statement(DUMMY_SP, Some(expr));
    let body = b::function_body(ast, [declaration, ret]);
    let params = ast.formal_parameters(
        DUMMY_SP,
        SubRange::empty(),
        None,
        FormalParameterKind::ArrowFormalParameters,
    );
    let arrow = ast.expr_arrow_function_expression(
        DUMMY_SP,
        false,
        false,
        None,
        params,
        None,
        ArrowFunctionBody::FunctionBody(body),
    );
    b::call(ast, arrow, [], false)
}
