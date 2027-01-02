use super::TypeScriptLowerer;
use swc_next_ecma_ast::{
    Ast, BindingPatternData, BindingProperty, ClassElement, Expr, ExprData, GetSpan,
    SimpleAssignmentTarget, SubRange,
};

impl<'ast> TypeScriptLowerer<'_, 'ast> {
    #[inline]
    pub(super) fn lower_typescript_expression(&mut self, expression: Expr) -> Option<Expr> {
        let inner = match self.ast_ref().expr_data(expression) {
            ExprData::MemberExpression(_) => {
                if let Some(value) = self
                    .state
                    .analysis
                    .inline_const_enum_use(expression.node_id())
                {
                    return Some(self.inline_enum_constant(expression, value));
                }
                None
            }
            ExprData::ChainExpression(chain) => {
                self.unwrap_inlined_chain(chain.expression(self.ast_ref()))
            }
            ExprData::IdentifierReference(identifier) => {
                return self.namespace_identifier_reference(identifier);
            }
            ExprData::TsAsExpression(wrapper) => Some(wrapper.expression(self.ast())),
            ExprData::TsSatisfiesExpression(wrapper) => Some(wrapper.expression(self.ast())),
            ExprData::TsTypeAssertion(wrapper) => Some(wrapper.expression(self.ast())),
            ExprData::TsInstantiationExpression(wrapper) => Some(wrapper.expression(self.ast())),
            _ => None,
        };
        if let Some(inner) = inner {
            let removed_span = expression.span(self.ast_ref());
            Some(self.unwrap_expression(inner, removed_span))
        } else {
            None
        }
    }

    /// Drop the chain wrapper if all optional links belong to a constant
    /// prefix. In `E?.A.f()` the call remains, while `E?.A?.f()` still
    /// needs a nullish check on the value of A.
    fn unwrap_inlined_chain(&self, expression: Expr) -> Option<Expr> {
        let ast = self.ast_ref();
        let mut link = expression;
        loop {
            link = match ast.expr_data(link) {
                ExprData::MemberExpression(member)
                    if self.state.inlines_member(member.node_id()) =>
                {
                    return Some(expression);
                }
                ExprData::MemberExpression(member) if !member.optional(ast) => member.object(ast),
                ExprData::CallExpression(call) if !call.optional(ast) => call.callee(ast),
                ExprData::TsInstantiationExpression(instantiation) => instantiation.expression(ast),
                _ => return None,
            };
        }
    }

    pub(super) fn lower_class_elements(
        &mut self,
        elements: SubRange<ClassElement>,
    ) -> Option<SubRange<ClassElement>> {
        let mut lowered: Option<Vec<ClassElement>> = None;
        for (index, element_id) in elements.iter().enumerate() {
            let element = self.ast().get_node_in_sub_range(element_id);
            let drop = element.is_ts_method_definition(self.ast())
                || element.is_ts_index_signature(self.ast())
                || element
                    .as_method_definition(self.ast())
                    .is_some_and(|method| method.r#abstract(self.ast()))
                || element
                    .as_property_definition(self.ast())
                    .is_some_and(|property| {
                        (property.r#abstract(self.ast()) || property.declare(self.ast()))
                            && (!self.state.legacy_decorators
                                || property.decorators(self.ast()).is_empty())
                    });
            if drop {
                lowered.get_or_insert_with(|| {
                    let mut prefix = Vec::with_capacity(elements.len() - 1);
                    prefix.extend(
                        elements
                            .iter()
                            .take(index)
                            .map(|id| self.ast_ref().get_node_in_sub_range(id)),
                    );
                    prefix
                });
                continue;
            }
            if let Some(output) = &mut lowered {
                output.push(element);
            }
        }

        lowered.map(|elements| self.ast().add_sub_range(elements))
    }

    pub(super) fn unwrap_expression(
        &mut self,
        expression: Expr,
        removed_span: swc_next_ecma_ast::Span,
    ) -> Expr {
        if !self.ctx.ast.comments().is_empty() {
            self.ctx.inherit_span(expression, removed_span);
        }
        expression
    }

    pub(super) fn expression_to_assignment_target(
        &self,
        expression: Expr,
    ) -> SimpleAssignmentTarget {
        match self.ast_ref().expr_data(expression) {
            ExprData::IdentifierReference(identifier) => {
                SimpleAssignmentTarget::IdentifierReference(identifier)
            }
            ExprData::MemberExpression(member) => SimpleAssignmentTarget::MemberExpression(member),
            _ => {
                unreachable!("a TypeScript assignment-target wrapper contains an assignment target")
            }
        }
    }
}

pub(super) fn update_binding_property_shorthand(ast: &mut Ast<'_>, property: BindingProperty) {
    if !property.shorthand(ast) {
        return;
    }
    let mut value = property.value(ast);
    if let BindingPatternData::AssignmentPattern(assignment) = ast.binding_pattern_data(value) {
        value = assignment.left(ast);
    }
    let is_identifier = match ast.binding_pattern_data(value) {
        BindingPatternData::BindingIdentifier(_) => true,
        BindingPatternData::SimpleAssignmentTarget(target) => target.is_identifier_reference(ast),
        _ => false,
    };
    if !is_identifier {
        property.set_shorthand(ast, false);
    }
}
