//! Shallow hooks for the shared traversal. Lists are expanded before descent
//! so retained expressions, generated IIFEs and JSX all use the same hooks.
use super::{TypeScriptLowerer, erase::update_binding_property_shorthand};
use swc_next_ecma_ast::{
    Accessibility, ArrowFunctionExpression, BindingProperty, BlockStatement, CallExpression,
    CatchClause, Class, DoWhileStatement, Expr, ExprData, ForInStatement, ForOfStatement,
    ForStatement, FormalParameter, FormalParameterRest, Function, FunctionBody, GetSpan,
    IfStatement, JsxClosingElement, JsxOpeningElement, LabeledStatement, Lang, MethodDefinition,
    NewExpression, NodeId, NodeKindData, ObjectProperty, Program, PropertyDefinition,
    SimpleAssignmentTarget, SimpleAssignmentTargetData, StaticBlock, SubRange, SwitchStatement,
    TaggedTemplateExpression, VariableDeclaration, VariableDeclarator, WhileStatement,
    WithStatement,
};

impl TypeScriptLowerer<'_, '_> {
    // A generated reference needs a binding before enter_expr or enter_target
    // can rewrite it. Those union hooks precede enter_identifier_reference.
    #[inline]
    pub(crate) fn bind_generated_reference(&mut self, node: NodeId) {
        if node.index() < self.state.semantic_node_count {
            return;
        }
        self.register_generated_reference(node);
    }

    #[cold]
    fn register_generated_reference(&mut self, node: NodeId) {
        let NodeKindData::IdentifierReference(reference) = self.ctx.ast.kind_data(node) else {
            return;
        };
        if self.ctx.semantic().reference_of(node).is_some() {
            return;
        }
        let scope = self.ctx.current_scope();
        let name = self.ctx.ast.get_utf8(reference.name(self.ctx.ast));
        let target =
            self.ctx
                .typescript()
                .lookup_value(self.ctx.semantic(), scope, name.as_bytes());
        self.ctx
            .register_reference(scope, reference, target, Default::default());
    }

    pub(crate) fn enter_program(&mut self, program: Program) {
        let body = program.body(self.ctx.ast);
        if let Some(lowered) = self.lower_statement_list(body) {
            // Only restore module syntax that erasure removed. An explicit
            // module parse goal alone does not require an empty export.
            self.state.restore_esm = self.ctx.ast.is_module() && self.had_esm_syntax(body);
            program.set_body(self.ctx.ast, lowered);
        }
        if self.state.commonjs_assignment && !self.has_module_indicator(program.body(self.ctx.ast))
        {
            self.ctx
                .ast
                .set_source_metadata(swc_next_ecma_ast::SourceType::CommonJs, self.ctx.ast.lang());
        }
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_function_body(&mut self, function: FunctionBody) {
        if let Some(body) = self.lower_statement_list(function.body(self.ctx.ast)) {
            function.set_body(self.ctx.ast, body);
        }
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_block_statement(&mut self, block: BlockStatement) {
        if let Some(body) = self.lower_statement_list(block.body(self.ctx.ast)) {
            block.set_body(self.ctx.ast, body);
        }
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_static_block(&mut self, block: StaticBlock) {
        if let Some(body) = self.lower_statement_list(block.body(self.ctx.ast)) {
            block.set_body(self.ctx.ast, body);
        }
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_switch_statement(&mut self, switch: SwitchStatement) {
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
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_if_statement(&mut self, branch: IfStatement) {
        let consequent = self.single_statement(branch.consequent(self.ctx.ast));
        branch.set_consequent(self.ctx.ast, consequent);
        if let Some(alternate) = branch.alternate(self.ctx.ast) {
            let alternate = self.single_statement(alternate);
            branch.set_alternate(self.ctx.ast, Some(alternate));
        }
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_labeled_statement(&mut self, statement: LabeledStatement) {
        let body = self.single_statement(statement.body(self.ctx.ast));
        statement.set_body(self.ctx.ast, body);
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_while_statement(&mut self, statement: WhileStatement) {
        let body = self.single_statement(statement.body(self.ctx.ast));
        statement.set_body(self.ctx.ast, body);
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_do_while_statement(&mut self, statement: DoWhileStatement) {
        let body = self.single_statement(statement.body(self.ctx.ast));
        statement.set_body(self.ctx.ast, body);
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_for_statement(&mut self, statement: ForStatement) {
        let body = self.single_statement(statement.body(self.ctx.ast));
        statement.set_body(self.ctx.ast, body);
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_for_in_statement(&mut self, statement: ForInStatement) {
        let body = self.single_statement(statement.body(self.ctx.ast));
        statement.set_body(self.ctx.ast, body);
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_for_of_statement(&mut self, statement: ForOfStatement) {
        let body = self.single_statement(statement.body(self.ctx.ast));
        statement.set_body(self.ctx.ast, body);
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_with_statement(&mut self, statement: WithStatement) {
        let body = self.single_statement(statement.body(self.ctx.ast));
        statement.set_body(self.ctx.ast, body);
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_class(&mut self, class: Class) {
        class.set_type_parameters(self.ctx.ast, None);
        class.set_super_type_arguments(self.ctx.ast, None);
        class.set_implements(self.ctx.ast, SubRange::empty());
        class.set_abstract(self.ctx.ast, false);
        class.set_declare(self.ctx.ast, false);
        let body = class.body(self.ctx.ast);
        if let Some(elements) = self.lower_class_elements(body.body(self.ctx.ast)) {
            body.set_body(self.ctx.ast, elements);
        }
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_jsx_opening_element(&mut self, element: JsxOpeningElement) {
        element.set_type_arguments(self.ctx.ast, None);
        if let Some(name) = self.namespace_jsx_name(element.name(self.ctx.ast)) {
            element.set_name(self.ctx.ast, name);
        }
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_jsx_closing_element(&mut self, element: JsxClosingElement) {
        if let Some(name) = self.namespace_jsx_name(element.name(self.ctx.ast)) {
            element.set_name(self.ctx.ast, name);
        }
        self.ctx.index_allocations();
    }

    pub(crate) fn enter_function(&mut self, function: Function) {
        self.state.namespaces.enter_function(function.node_id());
        function.set_type_parameters(self.ctx.ast, None);
        function.set_this_param(self.ctx.ast, None);
        function.set_return_type(self.ctx.ast, None);
    }

    pub(crate) fn enter_arrow_function_expression(&mut self, arrow: ArrowFunctionExpression) {
        arrow.set_type_parameters(self.ctx.ast, None);
        arrow.set_return_type(self.ctx.ast, None);
    }

    pub(crate) fn enter_formal_parameter(&mut self, param: FormalParameter) {
        param.set_type_annotation(self.ctx.ast, None);
        param.set_optional(self.ctx.ast, false);
    }

    pub(crate) fn enter_formal_parameter_rest(&mut self, param: FormalParameterRest) {
        param.set_type_annotation(self.ctx.ast, None);
    }

    pub(crate) fn enter_catch_clause(&mut self, clause: CatchClause) {
        clause.set_type_annotation(self.ctx.ast, None);
    }

    pub(crate) fn enter_variable_declaration(&mut self, decl: VariableDeclaration) {
        decl.set_declare(self.ctx.ast, false);
    }

    pub(crate) fn enter_variable_declarator(&mut self, decl: VariableDeclarator) {
        decl.set_definite(self.ctx.ast, false);
        decl.set_type_annotation(self.ctx.ast, None);
    }

    pub(crate) fn enter_method_definition(&mut self, method: MethodDefinition) {
        method.set_override(self.ctx.ast, false);
        method.set_optional(self.ctx.ast, false);
        method.set_abstract(self.ctx.ast, false);
        method.set_accessibility(self.ctx.ast, Accessibility::None);
    }

    pub(crate) fn enter_property_definition(&mut self, property: PropertyDefinition) {
        property.set_type_annotation(self.ctx.ast, None);
        property.set_declare(self.ctx.ast, false);
        property.set_override(self.ctx.ast, false);
        property.set_optional(self.ctx.ast, false);
        property.set_definite(self.ctx.ast, false);
        property.set_readonly(self.ctx.ast, false);
        property.set_abstract(self.ctx.ast, false);
        property.set_accessibility(self.ctx.ast, Accessibility::None);
    }

    pub(crate) fn enter_call_expression(&mut self, call: CallExpression) {
        call.set_type_arguments(self.ctx.ast, None);
    }

    pub(crate) fn enter_new_expression(&mut self, new: NewExpression) {
        new.set_type_arguments(self.ctx.ast, None);
    }

    pub(crate) fn enter_tagged_template_expression(&mut self, tag: TaggedTemplateExpression) {
        tag.set_type_arguments(self.ctx.ast, None);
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

    #[inline]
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
        if self.state.restore_esm
            && !self.state.commonjs_assignment
            && self.ctx.ast.is_module()
            && !self.has_module_indicator(program.body(self.ctx.ast))
        {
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
