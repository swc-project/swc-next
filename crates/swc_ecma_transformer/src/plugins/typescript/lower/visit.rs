//! Shallow hooks for the shared traversal. Lists are expanded before descent
//! so retained expressions, generated IIFEs and JSX all use the same hooks.
use super::{TypeScriptLowerer, erase::update_binding_property_shorthand};
use swc_next_ecma_ast::{
    Accessibility, BindingProperty, Expr, ExprData, Function, GetSpan, Lang, NodeId, NodeKindData,
    ObjectProperty, Program, SimpleAssignmentTarget, SimpleAssignmentTargetData, SubRange,
};

impl TypeScriptLowerer<'_, '_> {
    pub(crate) fn enter_node(&mut self, node: NodeId) {
        match self.ctx.ast.kind_data(node) {
            NodeKindData::Program(program) => {
                if let Some(body) = self.lower_statement_list(program.body(self.ctx.ast)) {
                    program.set_body(self.ctx.ast, body);
                }
            }
            NodeKindData::FunctionBody(function) => {
                if let Some(body) = self.lower_statement_list(function.body(self.ctx.ast)) {
                    function.set_body(self.ctx.ast, body);
                }
            }
            NodeKindData::BlockStatement(block) => {
                if let Some(body) = self.lower_statement_list(block.body(self.ctx.ast)) {
                    block.set_body(self.ctx.ast, body);
                }
            }
            NodeKindData::StaticBlock(block) => {
                if let Some(body) = self.lower_statement_list(block.body(self.ctx.ast)) {
                    block.set_body(self.ctx.ast, body);
                }
            }
            NodeKindData::SwitchStatement(switch) => {
                self.enter_binding_scope();
                let cases = switch.cases(self.ctx.ast);
                if self.state.analysis.has_merged_runtime_bindings() {
                    for slot in cases.iter() {
                        let case = self.ctx.ast.get_node_in_sub_range(slot);
                        self.register_scope_runtime_bindings(case.consequent(self.ctx.ast));
                    }
                }
                for slot in cases.iter() {
                    let case = self.ctx.ast.get_node_in_sub_range(slot);
                    let list = case.consequent(self.ctx.ast);
                    if let Some(list) = self.lower_statement_list_in_current_scope(list) {
                        case.set_consequent(self.ctx.ast, list);
                    }
                }
                self.exit_binding_scope();
            }
            NodeKindData::Class(class) => {
                class.set_type_parameters(self.ctx.ast, None);
                class.set_super_type_arguments(self.ctx.ast, None);
                class.set_implements(self.ctx.ast, SubRange::empty());
                class.set_abstract(self.ctx.ast, false);
                class.set_declare(self.ctx.ast, false);
                let body = class.body(self.ctx.ast);
                if let Some(elements) = self.lower_class_elements(body.body(self.ctx.ast)) {
                    body.set_body(self.ctx.ast, elements);
                }
            }
            NodeKindData::JsxOpeningElement(element) => {
                element.set_type_arguments(self.ctx.ast, None);
                if let Some(name) = self.namespace_jsx_name(element.name(self.ctx.ast)) {
                    element.set_name(self.ctx.ast, name);
                }
            }
            NodeKindData::JsxClosingElement(element) => {
                if let Some(name) = self.namespace_jsx_name(element.name(self.ctx.ast)) {
                    element.set_name(self.ctx.ast, name);
                }
            }
            kind => return self.erase_annotations(node, kind),
        }
        self.ctx.index_allocations();
    }

    fn erase_annotations(&mut self, node: NodeId, kind: NodeKindData) {
        match kind {
            NodeKindData::Function(function) => {
                self.state.namespaces.enter_function(node);
                function.set_type_parameters(self.ctx.ast, None);
                function.set_this_param(self.ctx.ast, None);
                function.set_return_type(self.ctx.ast, None);
            }
            NodeKindData::ArrowFunctionExpression(arrow) => {
                arrow.set_type_parameters(self.ctx.ast, None);
                arrow.set_return_type(self.ctx.ast, None);
            }
            NodeKindData::FormalParameter(param) => {
                param.set_type_annotation(self.ctx.ast, None);
                param.set_optional(self.ctx.ast, false);
            }
            NodeKindData::FormalParameterRest(param) => {
                param.set_type_annotation(self.ctx.ast, None);
            }
            NodeKindData::CatchClause(clause) => {
                clause.set_type_annotation(self.ctx.ast, None);
            }
            NodeKindData::VariableDeclaration(decl) => {
                decl.set_declare(self.ctx.ast, false);
            }
            NodeKindData::VariableDeclarator(decl) => {
                decl.set_definite(self.ctx.ast, false);
                decl.set_type_annotation(self.ctx.ast, None);
            }
            NodeKindData::MethodDefinition(method) => {
                method.set_override(self.ctx.ast, false);
                method.set_optional(self.ctx.ast, false);
                method.set_abstract(self.ctx.ast, false);
                method.set_accessibility(self.ctx.ast, Accessibility::None);
            }
            NodeKindData::PropertyDefinition(property) => {
                property.set_type_annotation(self.ctx.ast, None);
                property.set_declare(self.ctx.ast, false);
                property.set_override(self.ctx.ast, false);
                property.set_optional(self.ctx.ast, false);
                property.set_definite(self.ctx.ast, false);
                property.set_readonly(self.ctx.ast, false);
                property.set_abstract(self.ctx.ast, false);
                property.set_accessibility(self.ctx.ast, Accessibility::None);
            }
            NodeKindData::CallExpression(call) => {
                call.set_type_arguments(self.ctx.ast, None);
            }
            NodeKindData::NewExpression(new) => {
                new.set_type_arguments(self.ctx.ast, None);
            }
            NodeKindData::TaggedTemplateExpression(tag) => {
                tag.set_type_arguments(self.ctx.ast, None);
            }
            NodeKindData::IdentifierReference(reference)
                if node.index() >= self.state.semantic_node_count
                    && self.ctx.semantic().reference_of(node).is_none() =>
            {
                let scope = self.ctx.current_scope();
                let name = self.ctx.ast.get_utf8(reference.name(self.ctx.ast));
                let target =
                    self.ctx
                        .typescript()
                        .lookup_value(self.ctx.semantic(), scope, name.as_bytes());
                self.ctx
                    .register_reference(scope, reference, target, Default::default());
            }
            _ => {}
        }
    }

    pub(crate) fn exit_function(&mut self, function: Function) {
        self.state.namespaces.exit_function(function.node_id());
    }

    pub(crate) fn exit_object_property(&mut self, property: ObjectProperty) {
        if property.shorthand(self.ctx.ast)
            && !property
                .value(self.ctx.ast)
                .is_identifier_reference(self.ctx.ast)
        {
            property.set_shorthand(self.ctx.ast, false);
        }
    }

    pub(crate) fn exit_binding_property(&mut self, property: BindingProperty) {
        update_binding_property_shorthand(self.ctx.ast, property);
    }

    pub(crate) fn enter_expr(&mut self, expression: Expr) -> Option<Expr> {
        let result = self.lower_typescript_expression(expression)?;
        self.ctx.index_allocations();
        Some(result)
    }

    pub(crate) fn enter_target(
        &mut self,
        target: SimpleAssignmentTarget,
    ) -> Option<SimpleAssignmentTarget> {
        let mut expression = match self.ctx.ast.simple_assignment_target_data(target) {
            SimpleAssignmentTargetData::IdentifierReference(id) => {
                let result = self.namespace_identifier_target(id)?;
                self.ctx.index_allocations();
                return Some(result);
            }
            SimpleAssignmentTargetData::TsAsExpression(wrapper) => wrapper.expression(self.ctx.ast),
            SimpleAssignmentTargetData::TsSatisfiesExpression(wrapper) => {
                wrapper.expression(self.ctx.ast)
            }
            SimpleAssignmentTargetData::TsTypeAssertion(wrapper) => {
                wrapper.expression(self.ctx.ast)
            }
            SimpleAssignmentTargetData::TsNonNullExpression(wrapper) => {
                wrapper.expression(self.ctx.ast)
            }
            _ => return None,
        };
        loop {
            expression = match self.ctx.ast.expr_data(expression) {
                ExprData::TsAsExpression(wrapper) => wrapper.expression(self.ctx.ast),
                ExprData::TsSatisfiesExpression(wrapper) => wrapper.expression(self.ctx.ast),
                ExprData::TsTypeAssertion(wrapper) => wrapper.expression(self.ctx.ast),
                ExprData::TsNonNullExpression(wrapper) => wrapper.expression(self.ctx.ast),
                ExprData::ParenthesizedExpression(wrapper) => wrapper.expression(self.ctx.ast),
                _ => break,
            };
        }
        let replacement = self.unwrap_expression(expression, target.span(self.ctx.ast));
        Some(self.expression_to_assignment_target(replacement))
    }

    pub(crate) fn exit_program(&mut self, program: Program) {
        if self.state.declaration_file {
            return;
        }
        if self.state.defer_imports {
            self.finish_imports(program);
        }
        if self.ctx.ast.is_module() && !self.has_module_indicator(program.body(self.ctx.ast)) {
            self.append_esm_marker(program);
            self.ctx.index_allocations();
        }
        let lang = if self.ctx.ast.is_jsx() {
            Lang::Jsx
        } else {
            Lang::Js
        };
        self.ctx
            .ast
            .set_source_metadata(self.ctx.ast.source_type(), lang);
    }
}
