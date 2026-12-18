use super::*;
use serde_json::{Value, json};
use std::borrow::Cow;
use swc_next_allocator::wtf8::{Wtf8, Wtf8Buf};

impl Context<'_, '_> {
    fn read_utf8(&self, value: n::AstUtf8) -> String {
        self.ast.get_utf8(value).into()
    }

    pub(super) fn read_stmt_list(&self, range: n::SubRange<n::Stmt>) -> Result<Vec<b::Statement>> {
        range
            .iter()
            .map(|i| self.read_stmt(self.ast.get_node_in_sub_range(i)))
            .collect()
    }

    pub(super) fn read_directive_list(
        &self,
        range: n::SubRange<n::Directive>,
    ) -> Result<Vec<b::Directive>> {
        range
            .iter()
            .map(|i| self.read_directive(self.ast.get_node_in_sub_range(i)))
            .collect()
    }

    fn read_jsx_child_list(&self, range: n::SubRange<n::JsxChild>) -> Result<Vec<b::JSXChild>> {
        range
            .iter()
            .map(|i| self.read_jsx_child(self.ast.get_node_in_sub_range(i)))
            .collect()
    }

    fn read_jsx_attribute_item_list(
        &self,
        range: n::SubRange<n::JsxAttributeItem>,
    ) -> Result<Vec<b::JSXAttributeItem>> {
        range
            .iter()
            .map(|i| self.read_jsx_attribute_item(self.ast.get_node_in_sub_range(i)))
            .collect()
    }

    fn read_template_element_list(
        &self,
        range: n::SubRange<n::TemplateElement>,
    ) -> Result<Vec<b::TemplateElement>> {
        range
            .iter()
            .map(|i| self.read_template_element(self.ast.get_node_in_sub_range(i)))
            .collect()
    }

    fn read_expr_list(&self, range: n::SubRange<n::Expr>) -> Result<Vec<b::Expression>> {
        range
            .iter()
            .map(|i| self.read_expr(self.ast.get_node_in_sub_range(i)))
            .collect()
    }

    fn read_argument_list(&self, range: n::SubRange<n::Argument>) -> Result<Vec<b::Expression>> {
        range
            .iter()
            .map(|i| self.read_argument(self.ast.get_node_in_sub_range(i)))
            .collect()
    }

    fn read_optional_argument_list(
        &self,
        range: n::SubRange<Option<n::Argument>>,
    ) -> Result<Vec<Option<b::Expression>>> {
        range
            .iter()
            .map(|i| {
                self.ast
                    .get_node_in_sub_range(i)
                    .map(|a| self.read_argument(a))
                    .transpose()
            })
            .collect()
    }

    fn read_object_property_kind_list(
        &self,
        range: n::SubRange<n::ObjectPropertyKind>,
    ) -> Result<Vec<b::ObjectExpressionProperty>> {
        range
            .iter()
            .map(|i| self.read_object_property_kind(self.ast.get_node_in_sub_range(i)))
            .collect()
    }

    fn read_optional_binding_pattern_list(
        &self,
        range: n::SubRange<Option<n::BindingPattern>>,
    ) -> Result<Vec<Option<b::PatternLike>>> {
        range
            .iter()
            .map(|i| {
                self.ast
                    .get_node_in_sub_range(i)
                    .map(|p| self.read_binding_pattern(p))
                    .transpose()
            })
            .collect()
    }

    fn read_switch_case_list(
        &self,
        range: n::SubRange<n::SwitchCase>,
    ) -> Result<Vec<b::SwitchCase>> {
        range
            .iter()
            .map(|i| self.read_switch_case(self.ast.get_node_in_sub_range(i)))
            .collect()
    }

    fn read_variable_declarator_list(
        &self,
        range: n::SubRange<n::VariableDeclarator>,
    ) -> Result<Vec<b::VariableDeclarator>> {
        range
            .iter()
            .map(|i| self.read_variable_declarator(self.ast.get_node_in_sub_range(i)))
            .collect()
    }

    fn read_import_specifier_list(
        &self,
        range: n::SubRange<n::ImportDeclarationSpecifier>,
    ) -> Result<Vec<b::ImportSpecifier>> {
        range
            .iter()
            .map(|i| self.read_import_specifier(self.ast.get_node_in_sub_range(i)))
            .collect()
    }

    fn read_export_specifier_list(
        &self,
        range: n::SubRange<n::ExportSpecifier>,
    ) -> Result<Vec<b::ExportSpecifier>> {
        range
            .iter()
            .map(|i| self.read_export_specifier(self.ast.get_node_in_sub_range(i)))
            .collect()
    }

    fn read_binding_identifier(&self, node: n::BindingIdentifier) -> Result<b::Identifier> {
        Ok(b::Identifier {
            base: self.base(node),
            name: self.read_utf8(node.name(self.ast)),
            type_annotation: None,
            optional: None,
            decorators: None,
        })
    }

    fn read_identifier_name(&self, node: n::IdentifierName) -> Result<b::Identifier> {
        Ok(b::Identifier {
            base: self.base(node),
            name: self.read_utf8(node.name(self.ast)),
            type_annotation: None,
            optional: None,
            decorators: None,
        })
    }

    fn read_label_identifier(&self, node: n::LabelIdentifier) -> Result<b::Identifier> {
        Ok(b::Identifier {
            base: self.base(node),
            name: self.read_utf8(node.name(self.ast)),
            type_annotation: None,
            optional: None,
            decorators: None,
        })
    }

    fn read_identifier_reference(&self, node: n::IdentifierReference) -> Result<b::Identifier> {
        Ok(b::Identifier {
            base: self.base(node),
            name: self.read_utf8(node.name(self.ast)),
            type_annotation: None,
            optional: None,
            decorators: None,
        })
    }

    fn read_boolean_literal(&self, node: n::BooleanLiteral) -> Result<b::BooleanLiteral> {
        Ok(b::BooleanLiteral {
            base: self.base(node),
            value: node.value(self.ast),
        })
    }

    fn read_null_literal(&self, node: n::NullLiteral) -> Result<b::NullLiteral> {
        Ok(b::NullLiteral {
            base: self.base(node),
        })
    }

    fn read_numeric_literal(&self, node: n::NumericLiteral) -> Result<b::NumericLiteral> {
        Ok(b::NumericLiteral {
            base: self.base(node),
            value: node.value(self.ast),
            extra: None,
        })
    }

    fn read_big_int_literal(&self, node: n::BigIntLiteral) -> Result<b::BigIntLiteral> {
        Ok(b::BigIntLiteral {
            base: self.base(node),
            value: self.read_utf8(node.raw(self.ast)),
        })
    }

    fn read_reg_exp_literal(&self, node: n::RegExpLiteral) -> Result<b::RegExpLiteral> {
        Ok(b::RegExpLiteral {
            base: self.base(node),
            pattern: self.read_utf8(node.pattern(self.ast)),
            flags: self.read_utf8(node.flags(self.ast)),
        })
    }

    pub(super) fn read_string_literal(&self, node: n::StringLiteral) -> Result<b::StringLiteral> {
        let s = self.ast.get_wtf8(node.value(self.ast));
        Ok(b::StringLiteral {
            base: self.base(node),
            value: match s.as_str() {
                Some(s) => s.into(),
                None => react_compiler_diagnostics::JsString::from_code_units(
                    s.to_ill_formed_utf16().collect(),
                ),
            },
        })
    }

    fn read_template_element(&self, node: n::TemplateElement) -> Result<b::TemplateElement> {
        Ok(b::TemplateElement {
            base: self.base(node),
            value: b::TemplateElementValue {
                raw: self.read_utf8(node.raw(self.ast)),
                cooked: (!node.is_cooked_undefined(self.ast)).then(|| {
                    self.ast
                        .get_wtf8(node.cooked(self.ast))
                        .to_string_lossy()
                        .into_owned()
                }),
            },
            tail: node.tail(self.ast),
        })
    }

    fn read_this_expression(&self, node: n::ThisExpression) -> Result<b::ThisExpression> {
        Ok(b::ThisExpression {
            base: self.base(node),
        })
    }

    fn read_super(&self, node: n::Super) -> Result<b::Super> {
        Ok(b::Super {
            base: self.base(node),
        })
    }

    fn read_meta_property(&self, node: n::MetaProperty) -> Result<b::MetaProperty> {
        Ok(b::MetaProperty {
            base: self.base(node),
            meta: self.read_identifier_name(node.meta(self.ast))?,
            property: self.read_identifier_name(node.property(self.ast))?,
        })
    }

    fn read_array_expression(&self, node: n::ArrayExpression) -> Result<b::ArrayExpression> {
        Ok(b::ArrayExpression {
            base: self.base(node),
            elements: self.read_optional_argument_list(node.elements(self.ast))?,
        })
    }

    fn read_object_expression(&self, node: n::ObjectExpression) -> Result<b::ObjectExpression> {
        Ok(b::ObjectExpression {
            base: self.base(node),
            properties: self.read_object_property_kind_list(node.properties(self.ast))?,
        })
    }

    fn read_spread_element(&self, node: n::SpreadElement) -> Result<b::SpreadElement> {
        Ok(b::SpreadElement {
            base: self.base(node),
            argument: Box::new(self.read_expr(node.argument(self.ast))?),
        })
    }

    fn read_sequence_expression(
        &self,
        node: n::SequenceExpression,
    ) -> Result<b::SequenceExpression> {
        Ok(b::SequenceExpression {
            base: self.base(node),
            expressions: self.read_expr_list(node.expressions(self.ast))?,
        })
    }

    fn read_binary_expression(&self, node: n::BinaryExpression) -> Result<b::BinaryExpression> {
        Ok(b::BinaryExpression {
            base: self.base(node),
            operator: read_binary_operator(node.operator(self.ast)),
            left: Box::new(self.read_expr(node.left(self.ast))?),
            right: Box::new(self.read_expr(node.right(self.ast))?),
        })
    }

    fn read_logical_expression(&self, node: n::LogicalExpression) -> Result<b::LogicalExpression> {
        Ok(b::LogicalExpression {
            base: self.base(node),
            operator: read_logical_operator(node.operator(self.ast)),
            left: Box::new(self.read_expr(node.left(self.ast))?),
            right: Box::new(self.read_expr(node.right(self.ast))?),
        })
    }

    fn read_unary_expression(&self, node: n::UnaryExpression) -> Result<b::UnaryExpression> {
        Ok(b::UnaryExpression {
            base: self.base(node),
            operator: read_unary_operator(node.operator(self.ast)),
            prefix: true,
            argument: Box::new(self.read_expr(node.argument(self.ast))?),
        })
    }

    fn read_update_expression(&self, node: n::UpdateExpression) -> Result<b::UpdateExpression> {
        Ok(b::UpdateExpression {
            base: self.base(node),
            operator: read_update_operator(node.operator(self.ast)),
            argument: self.read_simple_assignment_target(node.argument(self.ast))?,
            prefix: node.prefix(self.ast),
        })
    }

    fn read_assignment_expression(
        &self,
        node: n::AssignmentExpression,
    ) -> Result<b::AssignmentExpression> {
        Ok(b::AssignmentExpression {
            base: self.base(node),
            operator: read_assignment_operator(node.operator(self.ast)),
            left: Box::new(self.read_assignment_target(node.left(self.ast))?),
            right: Box::new(self.read_expr(node.right(self.ast))?),
        })
    }

    fn read_conditional_expression(
        &self,
        node: n::ConditionalExpression,
    ) -> Result<b::ConditionalExpression> {
        Ok(b::ConditionalExpression {
            base: self.base(node),
            test: Box::new(self.read_expr(node.test(self.ast))?),
            consequent: Box::new(self.read_expr(node.consequent(self.ast))?),
            alternate: Box::new(self.read_expr(node.alternate(self.ast))?),
        })
    }

    fn read_parenthesized_expression(
        &self,
        node: n::ParenthesizedExpression,
    ) -> Result<b::ParenthesizedExpression> {
        Ok(b::ParenthesizedExpression {
            base: self.base(node),
            expression: Box::new(self.read_expr(node.expression(self.ast))?),
        })
    }

    fn read_await_expression(&self, node: n::AwaitExpression) -> Result<b::AwaitExpression> {
        Ok(b::AwaitExpression {
            base: self.base(node),
            argument: Box::new(self.read_expr(node.argument(self.ast))?),
        })
    }

    fn read_yield_expression(&self, node: n::YieldExpression) -> Result<b::YieldExpression> {
        Ok(b::YieldExpression {
            base: self.base(node),
            argument: node
                .argument(self.ast)
                .map(|e| self.read_expr(e).map(Box::new))
                .transpose()?,
            delegate: node.delegate(self.ast),
        })
    }

    fn read_template_literal(&self, node: n::TemplateLiteral) -> Result<b::TemplateLiteral> {
        Ok(b::TemplateLiteral {
            base: self.base(node),
            quasis: self.read_template_element_list(node.quasis(self.ast))?,
            expressions: self.read_expr_list(node.expressions(self.ast))?,
        })
    }

    fn read_tagged_template_expression(
        &self,
        node: n::TaggedTemplateExpression,
    ) -> Result<b::TaggedTemplateExpression> {
        Ok(b::TaggedTemplateExpression {
            base: self.base(node),
            tag: Box::new(self.read_expr(node.tag(self.ast))?),
            quasi: self.read_template_literal(node.quasi(self.ast))?,
            type_parameters: node
                .type_arguments(self.ast)
                .map(|t| self.read_ts_type_parameter_instantiation(t))
                .transpose()?,
        })
    }

    fn read_new_expression(&self, node: n::NewExpression) -> Result<b::NewExpression> {
        Ok(b::NewExpression {
            base: self.base(node),
            callee: Box::new(self.read_expr(node.callee(self.ast))?),
            arguments: self.read_argument_list(node.arguments(self.ast))?,
            type_parameters: node
                .type_arguments(self.ast)
                .map(|t| self.read_ts_type_parameter_instantiation(t))
                .transpose()?,
            type_arguments: None,
        })
    }

    fn read_member_expression(&self, node: n::MemberExpression) -> Result<b::MemberExpression> {
        Ok(b::MemberExpression {
            base: self.base(node),
            object: Box::new(self.read_expr(node.object(self.ast))?),
            property: self.read_property_key(node.property(self.ast))?,
            computed: node.computed(self.ast),
        })
    }

    fn read_ts_as_expression(&self, node: n::TsAsExpression) -> Result<b::TSAsExpression> {
        Ok(b::TSAsExpression {
            base: self.base(node),
            expression: Box::new(self.read_expr(node.expression(self.ast))?),
            type_annotation: self.read_ts_type(node.type_annotation(self.ast))?,
        })
    }

    fn read_ts_satisfies_expression(
        &self,
        node: n::TsSatisfiesExpression,
    ) -> Result<b::TSSatisfiesExpression> {
        Ok(b::TSSatisfiesExpression {
            base: self.base(node),
            expression: Box::new(self.read_expr(node.expression(self.ast))?),
            type_annotation: self.read_ts_type(node.type_annotation(self.ast))?,
        })
    }

    fn read_ts_non_null_expression(
        &self,
        node: n::TsNonNullExpression,
    ) -> Result<b::TSNonNullExpression> {
        Ok(b::TSNonNullExpression {
            base: self.base(node),
            expression: Box::new(self.read_expr(node.expression(self.ast))?),
        })
    }

    fn read_ts_type_assertion(&self, node: n::TsTypeAssertion) -> Result<b::TSTypeAssertion> {
        Ok(b::TSTypeAssertion {
            base: self.base(node),
            expression: Box::new(self.read_expr(node.expression(self.ast))?),
            type_annotation: self.read_ts_type(node.type_annotation(self.ast))?,
        })
    }

    fn read_ts_instantiation_expression(
        &self,
        node: n::TsInstantiationExpression,
    ) -> Result<b::TSInstantiationExpression> {
        Ok(b::TSInstantiationExpression {
            base: self.base(node),
            expression: Box::new(self.read_expr(node.expression(self.ast))?),
            type_parameters: self
                .read_ts_type_parameter_instantiation(node.type_arguments(self.ast))?,
        })
    }

    fn read_expr(&self, node: n::Expr) -> Result<b::Expression> {
        use n::ExprData as D;
        Ok(match self.ast.expr_data(node) {
            D::IdentifierReference(v) => {
                b::Expression::Identifier(self.read_identifier_reference(v)?)
            }
            D::ThisExpression(v) => b::Expression::ThisExpression(self.read_this_expression(v)?),
            D::Super(v) => b::Expression::Super(self.read_super(v)?),
            D::MetaProperty(v) => b::Expression::MetaProperty(self.read_meta_property(v)?),
            D::StringLiteral(v) => b::Expression::StringLiteral(self.read_string_literal(v)?),
            D::NumericLiteral(v) => b::Expression::NumericLiteral(self.read_numeric_literal(v)?),
            D::BooleanLiteral(v) => b::Expression::BooleanLiteral(self.read_boolean_literal(v)?),
            D::NullLiteral(v) => b::Expression::NullLiteral(self.read_null_literal(v)?),
            D::BigIntLiteral(v) => b::Expression::BigIntLiteral(self.read_big_int_literal(v)?),
            D::RegExpLiteral(v) => b::Expression::RegExpLiteral(self.read_reg_exp_literal(v)?),
            D::TemplateLiteral(v) => b::Expression::TemplateLiteral(self.read_template_literal(v)?),
            D::BinaryExpression(v) => {
                b::Expression::BinaryExpression(self.read_binary_expression(v)?)
            }
            D::LogicalExpression(v) => {
                b::Expression::LogicalExpression(self.read_logical_expression(v)?)
            }
            D::UnaryExpression(v) => b::Expression::UnaryExpression(self.read_unary_expression(v)?),
            D::UpdateExpression(v) => {
                b::Expression::UpdateExpression(self.read_update_expression(v)?)
            }
            D::AssignmentExpression(v) => {
                b::Expression::AssignmentExpression(self.read_assignment_expression(v)?)
            }
            D::ConditionalExpression(v) => {
                b::Expression::ConditionalExpression(self.read_conditional_expression(v)?)
            }
            D::SequenceExpression(v) => {
                b::Expression::SequenceExpression(self.read_sequence_expression(v)?)
            }
            D::NewExpression(v) => b::Expression::NewExpression(self.read_new_expression(v)?),
            D::TaggedTemplateExpression(v) => {
                b::Expression::TaggedTemplateExpression(self.read_tagged_template_expression(v)?)
            }
            D::ArrowFunctionExpression(v) => {
                b::Expression::ArrowFunctionExpression(self.read_arrow_function_expression(v)?)
            }
            D::ArrayExpression(v) => b::Expression::ArrayExpression(self.read_array_expression(v)?),
            D::ObjectExpression(v) => {
                b::Expression::ObjectExpression(self.read_object_expression(v)?)
            }
            D::ParenthesizedExpression(v) => {
                b::Expression::ParenthesizedExpression(self.read_parenthesized_expression(v)?)
            }
            D::Function(v) => b::Expression::FunctionExpression(self.read_function_expression(v)?),
            D::Class(v) => b::Expression::ClassExpression(self.read_class_expression(v)?),
            D::AwaitExpression(v) => b::Expression::AwaitExpression(self.read_await_expression(v)?),
            D::YieldExpression(v) => b::Expression::YieldExpression(self.read_yield_expression(v)?),
            D::JsxElement(v) => b::Expression::JSXElement(Box::new(self.read_jsx_element(v)?)),
            D::JsxFragment(v) => b::Expression::JSXFragment(self.read_jsx_fragment(v)?),
            D::TsAsExpression(v) => b::Expression::TSAsExpression(self.read_ts_as_expression(v)?),
            D::TsSatisfiesExpression(v) => {
                b::Expression::TSSatisfiesExpression(self.read_ts_satisfies_expression(v)?)
            }
            D::TsTypeAssertion(v) => {
                b::Expression::TSTypeAssertion(self.read_ts_type_assertion(v)?)
            }
            D::CallExpression(v) => self.read_spine(n::Expr::CallExpression(v))?,
            D::MemberExpression(v) => self.read_spine(n::Expr::MemberExpression(v))?,
            D::TsNonNullExpression(v) => {
                b::Expression::TSNonNullExpression(self.read_ts_non_null_expression(v)?)
            }
            D::TsInstantiationExpression(v) => {
                b::Expression::TSInstantiationExpression(self.read_ts_instantiation_expression(v)?)
            }
            D::ChainExpression(v) => self.read_spine(v.expression(self.ast))?,
            D::ImportExpression(v) => {
                let mut arguments = vec![self.read_expr(v.source(self.ast))?];
                if let Some(opt) = v.options(self.ast) {
                    arguments.push(self.read_expr(opt)?)
                }
                b::Expression::CallExpression(b::CallExpression {
                    base: self.base(v),
                    callee: Box::new(b::Expression::Import(b::Import { base: self.base(v) })),
                    arguments,
                    type_parameters: None,
                    type_arguments: None,
                    optional: None,
                })
            }
            D::PrivateIdentifier(v) => b::Expression::PrivateName(b::PrivateName {
                base: self.base(v),
                id: b::Identifier {
                    base: self.base(v),
                    name: self.read_utf8(v.name(self.ast)),
                    type_annotation: None,
                    optional: None,
                    decorators: None,
                },
            }),
        })
    }

    fn plain_member_callee(&self, expr: n::Expr) -> Option<(n::Expr, Vec<n::Expr>)> {
        match self.ast.expr_data(expr) {
            n::ExprData::MemberExpression(m) if !m.optional(self.ast) => Some((expr, Vec::new())),
            n::ExprData::ParenthesizedExpression(p) => {
                let (base, mut wrappers) = self.plain_member_callee(p.expression(self.ast))?;
                wrappers.push(expr);
                Some((base, wrappers))
            }
            n::ExprData::TsAsExpression(t) => {
                let (base, mut wrappers) = self.plain_member_callee(t.expression(self.ast))?;
                wrappers.push(expr);
                Some((base, wrappers))
            }
            n::ExprData::TsSatisfiesExpression(t) => {
                let (base, mut wrappers) = self.plain_member_callee(t.expression(self.ast))?;
                wrappers.push(expr);
                Some((base, wrappers))
            }
            n::ExprData::TsTypeAssertion(t) => {
                let (base, mut wrappers) = self.plain_member_callee(t.expression(self.ast))?;
                wrappers.push(expr);
                Some((base, wrappers))
            }
            n::ExprData::TsNonNullExpression(t) => {
                let (base, mut wrappers) = self.plain_member_callee(t.expression(self.ast))?;
                wrappers.push(expr);
                Some((base, wrappers))
            }
            n::ExprData::TsInstantiationExpression(t) => {
                let (base, mut wrappers) = self.plain_member_callee(t.expression(self.ast))?;
                wrappers.push(expr);
                Some((base, wrappers))
            }
            _ => None,
        }
    }

    fn ts_member_callee(&self, expr: n::Expr) -> Option<(n::Expr, Vec<n::Expr>)> {
        match self.ast.expr_data(expr) {
            n::ExprData::MemberExpression(_) => Some((expr, Vec::new())),
            n::ExprData::TsAsExpression(t) => {
                let (base, mut wrappers) = self.ts_member_callee(t.expression(self.ast))?;
                wrappers.push(expr);
                Some((base, wrappers))
            }
            n::ExprData::TsSatisfiesExpression(t) => {
                let (base, mut wrappers) = self.ts_member_callee(t.expression(self.ast))?;
                wrappers.push(expr);
                Some((base, wrappers))
            }
            n::ExprData::TsTypeAssertion(t) => {
                let (base, mut wrappers) = self.ts_member_callee(t.expression(self.ast))?;
                wrappers.push(expr);
                Some((base, wrappers))
            }
            n::ExprData::TsNonNullExpression(t) => {
                let (base, mut wrappers) = self.ts_member_callee(t.expression(self.ast))?;
                wrappers.push(expr);
                Some((base, wrappers))
            }
            n::ExprData::TsInstantiationExpression(t) => {
                let (base, mut wrappers) = self.ts_member_callee(t.expression(self.ast))?;
                wrappers.push(expr);
                Some((base, wrappers))
            }
            _ => None,
        }
    }

    fn normalize_member_callee(&self, expr: n::Expr) -> (n::Expr, Vec<n::Expr>) {
        self.plain_member_callee(expr)
            .or_else(|| self.ts_member_callee(expr))
            .unwrap_or((expr, Vec::new()))
    }

    fn read_spine(&self, v: n::Expr) -> Result<b::Expression> {
        // Only the callee/object spine shares the short circuit. Parentheses,
        // nested ChainExpressions, argument lists and computed keys are boundaries.
        let mut links = Vec::new();
        let mut head = v;
        loop {
            let link = self.ast.expr_data(head);
            let next = match link {
                n::ExprData::MemberExpression(m) => m.object(self.ast),
                n::ExprData::CallExpression(m) => {
                    let callee = m.callee(self.ast);
                    let (normalized, wrappers) = self.normalize_member_callee(callee);
                    if !wrappers.is_empty() {
                        self.callee_wrappers
                            .borrow_mut()
                            .insert(m.node_id().raw(), wrappers);
                    }
                    normalized
                }
                n::ExprData::TsNonNullExpression(t) => t.expression(self.ast),
                n::ExprData::TsInstantiationExpression(t) => t.expression(self.ast),
                _ => break,
            };
            head = next;
            links.push(link);
        }
        let mut value: b::Expression = self.read_expr(head)?;
        let mut chained = false;
        for link in links.into_iter().rev() {
            value = match link {
                n::ExprData::MemberExpression(m) => {
                    let optional = m.optional(self.ast);
                    chained |= optional;
                    let base = self.base(m);
                    let object = Box::new(value);
                    let property = self.read_property_key(m.property(self.ast))?;
                    let computed = m.computed(self.ast);
                    if chained {
                        b::Expression::OptionalMemberExpression(b::OptionalMemberExpression {
                            base,
                            object,
                            property,
                            computed,
                            optional,
                        })
                    } else {
                        b::Expression::MemberExpression(b::MemberExpression {
                            base,
                            object,
                            property,
                            computed,
                        })
                    }
                }
                n::ExprData::CallExpression(m) => {
                    let optional = m.optional(self.ast);
                    chained |= optional;
                    let base = self.base(m);
                    let callee = Box::new(value);
                    let arguments = self.read_argument_list(m.arguments(self.ast))?;
                    let type_parameters = m
                        .type_arguments(self.ast)
                        .map(|t| self.read_ts_type_parameter_instantiation(t))
                        .transpose()?;
                    if chained {
                        b::Expression::OptionalCallExpression(b::OptionalCallExpression {
                            base,
                            callee,
                            arguments,
                            optional,
                            type_parameters,
                            type_arguments: None,
                        })
                    } else {
                        b::Expression::CallExpression(b::CallExpression {
                            base,
                            callee,
                            arguments,
                            optional: None,
                            type_parameters,
                            type_arguments: None,
                        })
                    }
                }
                n::ExprData::TsNonNullExpression(t) => {
                    b::Expression::TSNonNullExpression(b::TSNonNullExpression {
                        base: self.base(t),
                        expression: Box::new(value),
                    })
                }
                n::ExprData::TsInstantiationExpression(t) => {
                    b::Expression::TSInstantiationExpression(b::TSInstantiationExpression {
                        base: self.base(t),
                        expression: Box::new(value),
                        type_parameters: self
                            .read_ts_type_parameter_instantiation(t.type_arguments(self.ast))?,
                    })
                }
                _ => unreachable!(),
            };
        }
        Ok(value)
    }

    fn read_property_key(&self, node: n::PropertyKey) -> Result<Box<b::Expression>> {
        Ok(Box::new(match self.ast.property_key_data(node) {
            n::PropertyKeyData::IdentifierName(k) => {
                b::Expression::Identifier(self.read_identifier_name(k)?)
            }
            n::PropertyKeyData::Expr(e) => self.read_expr(e)?,
        }))
    }

    fn object_key(&self, key: n::PropertyKey, computed: bool) -> Result<Box<b::Expression>> {
        let key = self.read_property_key(key)?;
        if computed && let b::Expression::StringLiteral(lit) = &*key {
            let base = lit.base.clone();
            return Ok(Box::new(b::Expression::ParenthesizedExpression(
                b::ParenthesizedExpression {
                    base,
                    expression: key,
                },
            )));
        }
        Ok(key)
    }

    fn read_argument(&self, node: n::Argument) -> Result<b::Expression> {
        match self.ast.argument_data(node) {
            n::ArgumentData::Expr(e) => self.read_expr(e),
            n::ArgumentData::SpreadElement(e) => {
                Ok(b::Expression::SpreadElement(self.read_spread_element(e)?))
            }
        }
    }

    fn read_simple_assignment_target(
        &self,
        node: n::SimpleAssignmentTarget,
    ) -> Result<Box<b::Expression>> {
        let expr = checked_expr(node.node_id(), self)?;
        Ok(Box::new(self.read_expr(expr)?))
    }

    fn read_object_property_kind(
        &self,
        node: n::ObjectPropertyKind,
    ) -> Result<b::ObjectExpressionProperty> {
        use b::ObjectExpressionProperty as P;
        Ok(match self.ast.object_property_kind_data(node) {
            n::ObjectPropertyKindData::SpreadElement(s) => {
                P::SpreadElement(self.read_spread_element(s)?)
            }
            n::ObjectPropertyKindData::ObjectProperty(p) => {
                let key = self.object_key(p.key(self.ast), p.computed(self.ast))?;
                if p.method(self.ast) || p.kind(self.ast) != n::PropertyKind::Init {
                    let n::ExprData::Function(f) = self.ast.expr_data(p.value(self.ast)) else {
                        return Err("invalid method");
                    };
                    P::ObjectMethod(b::ObjectMethod {
                        base: self.base(f),
                        key,
                        computed: p.computed(self.ast),
                        kind: match p.kind(self.ast) {
                            n::PropertyKind::Init => b::ObjectMethodKind::Method,
                            n::PropertyKind::Get => b::ObjectMethodKind::Get,
                            n::PropertyKind::Set => b::ObjectMethodKind::Set,
                        },
                        method: p.method(self.ast),
                        params: self.read_formal_parameters(f.params(self.ast))?,
                        body: self.read_function_body(f.body(self.ast))?,
                        id: None,
                        generator: f.generator(self.ast),
                        is_async: f.r#async(self.ast),
                        decorators: None,
                        return_type: f
                            .return_type(self.ast)
                            .map(|t| self.read_ts_type_annotation(t))
                            .transpose()?,
                        type_parameters: f
                            .type_parameters(self.ast)
                            .map(|t| self.read_ts_type_parameter_declaration(t))
                            .transpose()?,
                        predicate: None,
                    })
                } else {
                    let mut computed = p.computed(self.ast);
                    let mut shorthand = p.shorthand(self.ast);
                    let mut key = key;
                    let value: Box<b::Expression> = Box::new(self.read_expr(p.value(self.ast))?);
                    if let b::Expression::Identifier(ident) = &*key
                        && ident.name == "__proto__"
                    {
                        if shorthand {
                            let base = ident.base.clone();
                            let literal = b::Expression::StringLiteral(b::StringLiteral {
                                base: base.clone(),
                                value: "__proto__".into(),
                            });
                            key = Box::new(b::Expression::ParenthesizedExpression(
                                b::ParenthesizedExpression {
                                    base,
                                    expression: Box::new(literal),
                                },
                            ));
                            computed = true;
                            shorthand = false;
                        } else if !computed {
                            key = Box::new(b::Expression::StringLiteral(b::StringLiteral {
                                base: ident.base.clone(),
                                value: "__proto__".into(),
                            }));
                        }
                    }
                    P::ObjectProperty(b::ObjectProperty {
                        base: self.base(p),
                        key,
                        value,
                        computed,
                        shorthand,
                        method: Some(false),
                        decorators: None,
                    })
                }
            }
        })
    }

    fn read_function_body(&self, node: n::FunctionBody) -> Result<b::BlockStatement> {
        Ok(b::BlockStatement {
            base: self.base(node),
            directives: self.read_directive_list(node.directives(self.ast))?,
            body: self.read_stmt_list(node.body(self.ast))?,
        })
    }

    fn read_block_statement(&self, node: n::BlockStatement) -> Result<b::BlockStatement> {
        Ok(b::BlockStatement {
            base: self.base(node),
            body: self.read_stmt_list(node.body(self.ast))?,
            directives: Vec::new(),
        })
    }

    fn read_empty_statement(&self, node: n::EmptyStatement) -> Result<b::EmptyStatement> {
        Ok(b::EmptyStatement {
            base: self.base(node),
        })
    }

    fn read_debugger_statement(&self, node: n::DebuggerStatement) -> Result<b::DebuggerStatement> {
        Ok(b::DebuggerStatement {
            base: self.base(node),
        })
    }

    fn read_expression_statement(
        &self,
        node: n::ExpressionStatement,
    ) -> Result<b::ExpressionStatement> {
        Ok(b::ExpressionStatement {
            base: self.base(node),
            expression: Box::new(self.read_expr(node.expression(self.ast))?),
        })
    }

    fn read_if_statement(&self, node: n::IfStatement) -> Result<b::IfStatement> {
        Ok(b::IfStatement {
            base: self.base(node),
            test: Box::new(self.read_expr(node.test(self.ast))?),
            consequent: Box::new(self.read_stmt(node.consequent(self.ast))?),
            alternate: node
                .alternate(self.ast)
                .map(|s| self.read_stmt(s).map(Box::new))
                .transpose()?,
        })
    }

    fn read_while_statement(&self, node: n::WhileStatement) -> Result<b::WhileStatement> {
        Ok(b::WhileStatement {
            base: self.base(node),
            test: Box::new(self.read_expr(node.test(self.ast))?),
            body: Box::new(self.read_stmt(node.body(self.ast))?),
        })
    }

    fn read_do_while_statement(&self, node: n::DoWhileStatement) -> Result<b::DoWhileStatement> {
        Ok(b::DoWhileStatement {
            base: self.base(node),
            test: Box::new(self.read_expr(node.test(self.ast))?),
            body: Box::new(self.read_stmt(node.body(self.ast))?),
        })
    }

    fn read_with_statement(&self, node: n::WithStatement) -> Result<b::WithStatement> {
        Ok(b::WithStatement {
            base: self.base(node),
            object: Box::new(self.read_expr(node.object(self.ast))?),
            body: Box::new(self.read_stmt(node.body(self.ast))?),
        })
    }

    fn read_return_statement(&self, node: n::ReturnStatement) -> Result<b::ReturnStatement> {
        Ok(b::ReturnStatement {
            base: self.base(node),
            argument: node
                .argument(self.ast)
                .map(|e| self.read_expr(e).map(Box::new))
                .transpose()?,
        })
    }

    fn read_throw_statement(&self, node: n::ThrowStatement) -> Result<b::ThrowStatement> {
        Ok(b::ThrowStatement {
            base: self.base(node),
            argument: Box::new(self.read_expr(node.argument(self.ast))?),
        })
    }

    fn read_break_statement(&self, node: n::BreakStatement) -> Result<b::BreakStatement> {
        Ok(b::BreakStatement {
            base: self.base(node),
            label: node
                .label(self.ast)
                .map(|l| self.read_label_identifier(l))
                .transpose()?,
        })
    }

    fn read_continue_statement(&self, node: n::ContinueStatement) -> Result<b::ContinueStatement> {
        Ok(b::ContinueStatement {
            base: self.base(node),
            label: node
                .label(self.ast)
                .map(|l| self.read_label_identifier(l))
                .transpose()?,
        })
    }

    fn read_labeled_statement(&self, node: n::LabeledStatement) -> Result<b::LabeledStatement> {
        Ok(b::LabeledStatement {
            base: self.base(node),
            label: self.read_label_identifier(node.label(self.ast))?,
            body: Box::new(self.read_stmt(node.body(self.ast))?),
        })
    }

    fn read_switch_statement(&self, node: n::SwitchStatement) -> Result<b::SwitchStatement> {
        Ok(b::SwitchStatement {
            base: self.base(node),
            discriminant: Box::new(self.read_expr(node.discriminant(self.ast))?),
            cases: self.read_switch_case_list(node.cases(self.ast))?,
        })
    }

    fn read_switch_case(&self, node: n::SwitchCase) -> Result<b::SwitchCase> {
        Ok(b::SwitchCase {
            base: self.base(node),
            test: node
                .test(self.ast)
                .map(|e| self.read_expr(e).map(Box::new))
                .transpose()?,
            consequent: self.read_stmt_list(node.consequent(self.ast))?,
        })
    }

    fn read_for_statement(&self, node: n::ForStatement) -> Result<b::ForStatement> {
        Ok(b::ForStatement {
            base: self.base(node),
            init: node
                .init(self.ast)
                .map(|i| self.read_for_statement_init(i).map(Box::new))
                .transpose()?,
            test: node
                .test(self.ast)
                .map(|e| self.read_expr(e).map(Box::new))
                .transpose()?,
            update: node
                .update(self.ast)
                .map(|e| self.read_expr(e).map(Box::new))
                .transpose()?,
            body: Box::new(self.read_stmt(node.body(self.ast))?),
        })
    }

    fn read_for_in_statement(&self, node: n::ForInStatement) -> Result<b::ForInStatement> {
        Ok(b::ForInStatement {
            base: self.base(node),
            left: Box::new(self.read_for_statement_left(node.left(self.ast))?),
            right: Box::new(self.read_expr(node.right(self.ast))?),
            body: Box::new(self.read_stmt(node.body(self.ast))?),
        })
    }

    fn read_for_of_statement(&self, node: n::ForOfStatement) -> Result<b::ForOfStatement> {
        Ok(b::ForOfStatement {
            base: self.base(node),
            left: Box::new(self.read_for_statement_left(node.left(self.ast))?),
            right: Box::new(self.read_expr(node.right(self.ast))?),
            body: Box::new(self.read_stmt(node.body(self.ast))?),
            is_await: node.r#await(self.ast),
        })
    }

    fn read_try_statement(&self, node: n::TryStatement) -> Result<b::TryStatement> {
        Ok(b::TryStatement {
            base: self.base(node),
            block: self.read_block_statement(node.block(self.ast))?,
            handler: node
                .handler(self.ast)
                .map(|c| self.read_catch_clause(c))
                .transpose()?,
            finalizer: node
                .finalizer(self.ast)
                .map(|b| self.read_block_statement(b))
                .transpose()?,
        })
    }

    fn read_variable_declaration(
        &self,
        node: n::VariableDeclaration,
    ) -> Result<b::VariableDeclaration> {
        Ok(b::VariableDeclaration {
            base: self.base(node),
            kind: read_variable_kind(node.kind(self.ast)),
            declarations: self.read_variable_declarator_list(node.declarators(self.ast))?,
            declare: Some(node.declare(self.ast)),
        })
    }

    fn read_variable_declarator(
        &self,
        node: n::VariableDeclarator,
    ) -> Result<b::VariableDeclarator> {
        let mut id = self.read_binding_pattern(node.id(self.ast))?;
        self.annotate(&mut id, node.type_annotation(self.ast))?;
        Ok(b::VariableDeclarator {
            base: self.base(node),
            id,
            init: node
                .init(self.ast)
                .map(|e| self.read_expr(e).map(Box::new))
                .transpose()?,
            definite: Some(node.definite(self.ast)),
        })
    }

    fn read_catch_clause(&self, node: n::CatchClause) -> Result<b::CatchClause> {
        let mut param = node
            .param(self.ast)
            .map(|p| self.read_binding_pattern(p))
            .transpose()?;
        if let Some(p) = &mut param {
            self.annotate(p, node.type_annotation(self.ast))?
        };
        Ok(b::CatchClause {
            base: self.base(node),
            param,
            body: self.read_block_statement(node.body(self.ast))?,
        })
    }

    fn read_directive(&self, node: n::Directive) -> Result<b::Directive> {
        Ok(b::Directive {
            base: self.base(node),
            value: b::DirectiveLiteral {
                base: self.base(node.expression(self.ast)),
                value: self.read_utf8(node.value(self.ast)),
            },
        })
    }

    fn read_function_declaration(&self, node: n::Function) -> Result<b::FunctionDeclaration> {
        Ok(b::FunctionDeclaration {
            base: self.base(node),
            id: node
                .id(self.ast)
                .map(|i| self.read_binding_identifier(i))
                .transpose()?,
            params: self.read_formal_parameters(node.params(self.ast))?,
            body: self.read_function_body(node.body(self.ast))?,
            generator: node.generator(self.ast),
            is_async: node.r#async(self.ast),
            type_parameters: node
                .type_parameters(self.ast)
                .map(|t| self.read_ts_type_parameter_declaration(t))
                .transpose()?,
            return_type: node
                .return_type(self.ast)
                .map(|t| self.read_ts_type_annotation(t))
                .transpose()?,
            predicate: None,
            declare: None,
            component_declaration: false,
            hook_declaration: false,
        })
    }

    fn read_function_expression(&self, node: n::Function) -> Result<b::FunctionExpression> {
        Ok(b::FunctionExpression {
            base: self.base(node),
            id: node
                .id(self.ast)
                .map(|i| self.read_binding_identifier(i))
                .transpose()?,
            params: self.read_formal_parameters(node.params(self.ast))?,
            body: self.read_function_body(node.body(self.ast))?,
            generator: node.generator(self.ast),
            is_async: node.r#async(self.ast),
            type_parameters: node
                .type_parameters(self.ast)
                .map(|t| self.read_ts_type_parameter_declaration(t))
                .transpose()?,
            return_type: node
                .return_type(self.ast)
                .map(|t| self.read_ts_type_annotation(t))
                .transpose()?,
            predicate: None,
        })
    }

    fn read_arrow_function_expression(
        &self,
        node: n::ArrowFunctionExpression,
    ) -> Result<b::ArrowFunctionExpression> {
        Ok(b::ArrowFunctionExpression {
            base: self.base(node),
            params: self.read_formal_parameters(node.params(self.ast))?,
            body: Box::new(self.read_arrow_function_body(node.body(self.ast))?),
            id: None,
            generator: false,
            is_async: node.r#async(self.ast),
            expression: Some(node.expression(self.ast)),
            return_type: node
                .return_type(self.ast)
                .map(|t| self.read_ts_type_annotation(t))
                .transpose()?,
            type_parameters: node
                .type_parameters(self.ast)
                .map(|t| self.read_ts_type_parameter_declaration(t))
                .transpose()?,
            predicate: None,
        })
    }

    fn read_arrow_function_body(&self, node: n::ArrowFunctionBody) -> Result<b::ArrowFunctionBody> {
        Ok(match self.ast.arrow_function_body_data(node) {
            n::ArrowFunctionBodyData::FunctionBody(b) => {
                b::ArrowFunctionBody::BlockStatement(self.read_function_body(b)?)
            }
            n::ArrowFunctionBodyData::Expr(e) => {
                b::ArrowFunctionBody::Expression(Box::new(self.read_expr(e)?))
            }
        })
    }

    fn read_for_statement_init(&self, node: n::ForStatementInit) -> Result<b::ForInit> {
        Ok(match self.ast.for_statement_init_data(node) {
            n::ForStatementInitData::VariableDeclaration(v) => {
                b::ForInit::VariableDeclaration(self.read_variable_declaration(v)?)
            }
            n::ForStatementInitData::Expr(e) => {
                b::ForInit::Expression(Box::new(self.read_expr(e)?))
            }
        })
    }

    fn read_for_statement_left(&self, node: n::ForStatementLeft) -> Result<b::ForInOfLeft> {
        Ok(match self.ast.for_statement_left_data(node) {
            n::ForStatementLeftData::VariableDeclaration(v) => {
                b::ForInOfLeft::VariableDeclaration(self.read_variable_declaration(v)?)
            }
            n::ForStatementLeftData::AssignmentTarget(a) => {
                b::ForInOfLeft::Pattern(Box::new(self.read_assignment_target(a)?))
            }
        })
    }

    fn read_stmt(&self, node: n::Stmt) -> Result<b::Statement> {
        use n::StmtData as D;
        Ok(match self.ast.stmt_data(node) {
            D::BlockStatement(v) => b::Statement::BlockStatement(self.read_block_statement(v)?),
            D::BreakStatement(v) => b::Statement::BreakStatement(self.read_break_statement(v)?),
            D::ContinueStatement(v) => {
                b::Statement::ContinueStatement(self.read_continue_statement(v)?)
            }
            D::DebuggerStatement(v) => {
                b::Statement::DebuggerStatement(self.read_debugger_statement(v)?)
            }
            D::DoWhileStatement(v) => {
                b::Statement::DoWhileStatement(self.read_do_while_statement(v)?)
            }
            D::EmptyStatement(v) => b::Statement::EmptyStatement(self.read_empty_statement(v)?),
            D::ExpressionStatement(v) => {
                b::Statement::ExpressionStatement(self.read_expression_statement(v)?)
            }
            D::ForInStatement(v) => b::Statement::ForInStatement(self.read_for_in_statement(v)?),
            D::ForOfStatement(v) => b::Statement::ForOfStatement(self.read_for_of_statement(v)?),
            D::ForStatement(v) => b::Statement::ForStatement(self.read_for_statement(v)?),
            D::IfStatement(v) => b::Statement::IfStatement(self.read_if_statement(v)?),
            D::LabeledStatement(v) => {
                b::Statement::LabeledStatement(self.read_labeled_statement(v)?)
            }
            D::ReturnStatement(v) => b::Statement::ReturnStatement(self.read_return_statement(v)?),
            D::SwitchStatement(v) => b::Statement::SwitchStatement(self.read_switch_statement(v)?),
            D::ThrowStatement(v) => b::Statement::ThrowStatement(self.read_throw_statement(v)?),
            D::TryStatement(v) => b::Statement::TryStatement(self.read_try_statement(v)?),
            D::WhileStatement(v) => b::Statement::WhileStatement(self.read_while_statement(v)?),
            D::WithStatement(v) => b::Statement::WithStatement(self.read_with_statement(v)?),
            D::Declaration(d) => return self.read_declaration_statement(d),
            D::ImportDeclaration(v) => {
                b::Statement::ImportDeclaration(self.read_import_declaration(v)?)
            }
            D::ExportNamedDeclaration(v) => return self.read_named_export(v),
            D::ExportDefaultDeclaration(v) => {
                b::Statement::ExportDefaultDeclaration(self.read_export_default_declaration(v)?)
            }
            D::ExportAllDeclaration(v) => {
                b::Statement::ExportAllDeclaration(self.read_export_all_declaration(v)?)
            }
            D::TsExportAssignment(d) => passthrough(d.node_id(), self.ast.node_kind(d.node_id()))?,
            D::TsNamespaceExportDeclaration(d) => {
                passthrough(d.node_id(), self.ast.node_kind(d.node_id()))?
            }
        })
    }

    fn read_declaration_statement(&self, d: n::Decl) -> Result<b::Statement> {
        Ok(match self.ast.decl_data(d) {
            n::DeclData::VariableDeclaration(v) => {
                b::Statement::VariableDeclaration(self.read_variable_declaration(v)?)
            }
            n::DeclData::Function(v) => {
                b::Statement::FunctionDeclaration(self.read_function_declaration(v)?)
            }
            n::DeclData::Class(v) => {
                b::Statement::ClassDeclaration(self.read_class_declaration(v)?)
            }
            n::DeclData::TsFunction(v) => {
                b::Statement::TSDeclareFunction(self.read_ts_function(v)?)
            }
            n::DeclData::TsTypeAliasDeclaration(v) => {
                b::Statement::TSTypeAliasDeclaration(self.read_ts_type_alias_declaration(v)?)
            }
            n::DeclData::TsInterfaceDeclaration(v) => {
                b::Statement::TSInterfaceDeclaration(self.read_ts_interface_declaration(v)?)
            }
            n::DeclData::TsEnumDeclaration(v) => {
                b::Statement::TSEnumDeclaration(self.read_ts_enum_declaration(v)?)
            }
            n::DeclData::TsModuleDeclaration(v) => {
                b::Statement::TSModuleDeclaration(self.read_ts_module_declaration(v)?)
            }
            _ => passthrough(d.node_id(), self.ast.node_kind(d.node_id()))?,
        })
    }

    fn read_decl(&self, d: n::Decl) -> Result<b::Declaration> {
        Ok(match self.ast.decl_data(d) {
            n::DeclData::VariableDeclaration(v) => {
                b::Declaration::VariableDeclaration(self.read_variable_declaration(v)?)
            }
            n::DeclData::Function(v) => {
                b::Declaration::FunctionDeclaration(self.read_function_declaration(v)?)
            }
            n::DeclData::Class(v) => {
                b::Declaration::ClassDeclaration(self.read_class_declaration(v)?)
            }
            n::DeclData::TsFunction(v) => {
                b::Declaration::TSDeclareFunction(self.read_ts_function(v)?)
            }
            n::DeclData::TsTypeAliasDeclaration(v) => {
                b::Declaration::TSTypeAliasDeclaration(self.read_ts_type_alias_declaration(v)?)
            }
            n::DeclData::TsInterfaceDeclaration(v) => {
                b::Declaration::TSInterfaceDeclaration(self.read_ts_interface_declaration(v)?)
            }
            n::DeclData::TsEnumDeclaration(v) => {
                b::Declaration::TSEnumDeclaration(self.read_ts_enum_declaration(v)?)
            }
            n::DeclData::TsModuleDeclaration(v) => {
                b::Declaration::TSModuleDeclaration(self.read_ts_module_declaration(v)?)
            }
            _ => return Err("unsupported Next node"),
        })
    }

    fn read_binding_pattern(&self, node: n::BindingPattern) -> Result<b::PatternLike> {
        use n::NodeKindData as K;
        Ok(match self.ast.kind_data(node.node_id()) {
            K::BindingIdentifier(i) => b::PatternLike::Identifier(self.read_binding_identifier(i)?),
            K::IdentifierReference(i) => {
                b::PatternLike::Identifier(self.read_identifier_reference(i)?)
            }
            K::MemberExpression(i) => {
                b::PatternLike::MemberExpression(self.read_member_expression(i)?)
            }
            K::AssignmentPattern(i) => {
                b::PatternLike::AssignmentPattern(self.read_assignment_pattern(i)?)
            }
            K::BindingRestElement(i) => {
                b::PatternLike::RestElement(self.read_binding_rest_element(i)?)
            }
            K::ArrayPattern(i) => b::PatternLike::ArrayPattern(self.read_array_pattern(i)?),
            K::ObjectPattern(i) => b::PatternLike::ObjectPattern(self.read_object_pattern(i)?),
            K::TsAsExpression(i) => b::PatternLike::TSAsExpression(self.read_ts_as_expression(i)?),
            K::TsNonNullExpression(i) => {
                b::PatternLike::TSNonNullExpression(self.read_ts_non_null_expression(i)?)
            }
            K::TsTypeAssertion(i) => {
                b::PatternLike::TSTypeAssertion(self.read_ts_type_assertion(i)?)
            }
            K::TsSatisfiesExpression(i) => {
                b::PatternLike::TSSatisfiesExpression(self.read_ts_satisfies_expression(i)?)
            }
            _ => return Err("invalid binding pattern"),
        })
    }

    fn read_assignment_target(&self, node: n::AssignmentTarget) -> Result<b::PatternLike> {
        let p = checked_binding_pattern(node.node_id(), self)?;
        self.read_binding_pattern(p)
    }

    fn read_assignment_pattern(&self, node: n::AssignmentPattern) -> Result<b::AssignmentPattern> {
        Ok(b::AssignmentPattern {
            base: self.base(node),
            left: Box::new(self.read_binding_pattern(node.left(self.ast))?),
            right: Box::new(self.read_expr(node.right(self.ast))?),
            type_annotation: None,
            decorators: None,
        })
    }

    fn read_binding_rest_element(&self, node: n::BindingRestElement) -> Result<b::RestElement> {
        Ok(b::RestElement {
            base: self.base(node),
            argument: Box::new(self.read_binding_pattern(node.argument(self.ast))?),
            type_annotation: None,
            decorators: None,
        })
    }

    fn read_array_pattern(&self, node: n::ArrayPattern) -> Result<b::ArrayPattern> {
        let mut elements = self.read_optional_binding_pattern_list(node.elements(self.ast))?;
        if let Some(rest) = node.rest(self.ast) {
            elements.push(Some(b::PatternLike::RestElement(
                self.read_binding_rest_element(rest)?,
            )))
        }
        Ok(b::ArrayPattern {
            base: self.base(node),
            elements,
            type_annotation: None,
            decorators: None,
        })
    }

    fn read_object_pattern(&self, node: n::ObjectPattern) -> Result<b::ObjectPattern> {
        let mut properties = Vec::new();
        for s in node.properties(self.ast).iter() {
            let p = self.ast.get_node_in_sub_range(s);
            properties.push(b::ObjectPatternProperty::ObjectProperty(
                b::ObjectPatternProp {
                    base: self.base(p),
                    key: self.read_property_key(p.key(self.ast))?,
                    value: Box::new(self.read_binding_pattern(p.value(self.ast))?),
                    computed: p.computed(self.ast),
                    shorthand: p.shorthand(self.ast),
                    decorators: None,
                    method: None,
                },
            ));
        }
        if let Some(r) = node.rest(self.ast) {
            properties.push(b::ObjectPatternProperty::RestElement(
                self.read_binding_rest_element(r)?,
            ))
        }
        Ok(b::ObjectPattern {
            base: self.base(node),
            properties,
            type_annotation: None,
            decorators: None,
        })
    }

    fn read_formal_parameters(&self, node: n::FormalParameters) -> Result<Vec<b::PatternLike>> {
        let mut params = Vec::new();
        for s in node.items(self.ast).iter() {
            let n::FormalParameterItemData::FormalParameter(p) = self
                .ast
                .formal_parameter_item_data(self.ast.get_node_in_sub_range(s))
            else {
                return Err("TS parameter property outside a preserved class");
            };
            let mut value: b::PatternLike =
                self.read_binding_pattern(n::BindingPattern::from(p.pattern(self.ast)))?;
            self.annotate(&mut value, p.type_annotation(self.ast))?;
            if let b::PatternLike::Identifier(i) = &mut value {
                i.optional = Some(p.optional(self.ast))
            };
            if let Some(e) = p.initializer(self.ast) {
                value = b::PatternLike::AssignmentPattern(b::AssignmentPattern {
                    base: self.base(p),
                    left: Box::new(value),
                    right: Box::new(self.read_expr(e)?),
                    type_annotation: None,
                    decorators: None,
                })
            }
            params.push(value)
        }
        if let Some(r) = node.rest(self.ast) {
            params.push(b::PatternLike::RestElement(b::RestElement {
                base: self.base(r),
                argument: Box::new(
                    self.read_binding_pattern(n::BindingPattern::from(r.argument(self.ast)))?,
                ),
                type_annotation: r
                    .type_annotation(self.ast)
                    .map(|t| self.read_ts_type_annotation(t))
                    .transpose()?,
                decorators: None,
            }))
        }
        Ok(params)
    }

    fn read_class_expression(&self, node: n::Class) -> Result<b::ClassExpression> {
        Ok(b::ClassExpression {
            base: self.base(node),
            id: node
                .id(self.ast)
                .map(|i| self.read_binding_identifier(i))
                .transpose()?,
            super_class: node
                .super_class(self.ast)
                .map(|e| self.read_expr(e).map(Box::new))
                .transpose()?,
            body: b::ClassBody {
                base: self.base(node.body(self.ast)),
                body: vec![],
            },
            decorators: None,
            implements: None,
            type_parameters: node
                .type_parameters(self.ast)
                .map(|t| self.read_ts_type_parameter_declaration(t))
                .transpose()?,
            super_type_parameters: node
                .super_type_arguments(self.ast)
                .map(|t| self.read_ts_type_parameter_instantiation(t))
                .transpose()?,
        })
    }

    fn read_class_declaration(&self, node: n::Class) -> Result<b::ClassDeclaration> {
        Ok(b::ClassDeclaration {
            base: self.base(node),
            id: node
                .id(self.ast)
                .map(|i| self.read_binding_identifier(i))
                .transpose()?,
            super_class: node
                .super_class(self.ast)
                .map(|e| self.read_expr(e).map(Box::new))
                .transpose()?,
            body: b::ClassBody {
                base: self.base(node.body(self.ast)),
                body: vec![],
            },
            decorators: None,
            implements: None,
            type_parameters: node
                .type_parameters(self.ast)
                .map(|t| self.read_ts_type_parameter_declaration(t))
                .transpose()?,
            super_type_parameters: node
                .super_type_arguments(self.ast)
                .map(|t| self.read_ts_type_parameter_instantiation(t))
                .transpose()?,
            is_abstract: None,
            declare: None,
            mixins: None,
        })
    }

    fn read_module_export_name(&self, node: n::ModuleExportName) -> Result<b::ModuleExportName> {
        Ok(match self.ast.module_export_name_data(node) {
            n::ModuleExportNameData::IdentifierName(i) => {
                b::ModuleExportName::Identifier(self.read_identifier_name(i)?)
            }
            n::ModuleExportNameData::StringLiteral(s) => {
                b::ModuleExportName::StringLiteral(self.read_string_literal(s)?)
            }
        })
    }

    fn read_import_kind(&self, kind: n::ImportOrExportKind) -> Option<b::ImportKind> {
        Some(match kind {
            n::ImportOrExportKind::Type => b::ImportKind::Type,
            n::ImportOrExportKind::Value => b::ImportKind::Value,
        })
    }

    fn read_export_kind(&self, kind: n::ImportOrExportKind) -> Option<b::ExportKind> {
        Some(match kind {
            n::ImportOrExportKind::Type => b::ExportKind::Type,
            n::ImportOrExportKind::Value => b::ExportKind::Value,
        })
    }

    fn read_import_specifier_data(
        &self,
        node: n::ImportSpecifier,
    ) -> Result<b::ImportSpecifierData> {
        Ok(b::ImportSpecifierData {
            base: self.base(node),
            imported: self.read_module_export_name(node.imported(self.ast))?,
            local: self.read_binding_identifier(node.local(self.ast))?,
            import_kind: self.read_import_kind(node.import_kind(self.ast)),
        })
    }

    fn read_import_default_specifier(
        &self,
        node: n::ImportDefaultSpecifier,
    ) -> Result<b::ImportDefaultSpecifierData> {
        Ok(b::ImportDefaultSpecifierData {
            base: self.base(node),
            local: self.read_binding_identifier(node.local(self.ast))?,
        })
    }

    fn read_import_namespace_specifier(
        &self,
        node: n::ImportNamespaceSpecifier,
    ) -> Result<b::ImportNamespaceSpecifierData> {
        Ok(b::ImportNamespaceSpecifierData {
            base: self.base(node),
            local: self.read_binding_identifier(node.local(self.ast))?,
        })
    }

    fn read_import_specifier(
        &self,
        node: n::ImportDeclarationSpecifier,
    ) -> Result<b::ImportSpecifier> {
        Ok(match self.ast.import_declaration_specifier_data(node) {
            n::ImportDeclarationSpecifierData::ImportSpecifier(v) => {
                b::ImportSpecifier::ImportSpecifier(self.read_import_specifier_data(v)?)
            }
            n::ImportDeclarationSpecifierData::ImportDefaultSpecifier(v) => {
                b::ImportSpecifier::ImportDefaultSpecifier(self.read_import_default_specifier(v)?)
            }
            n::ImportDeclarationSpecifierData::ImportNamespaceSpecifier(v) => {
                b::ImportSpecifier::ImportNamespaceSpecifier(
                    self.read_import_namespace_specifier(v)?,
                )
            }
        })
    }

    fn read_export_specifier_data(
        &self,
        node: n::ExportSpecifier,
    ) -> Result<b::ExportSpecifierData> {
        Ok(b::ExportSpecifierData {
            base: self.base(node),
            local: self.read_module_export_name(node.local(self.ast))?,
            exported: self.read_module_export_name(node.exported(self.ast))?,
            export_kind: self.read_export_kind(node.export_kind(self.ast)),
        })
    }

    fn read_export_specifier(&self, node: n::ExportSpecifier) -> Result<b::ExportSpecifier> {
        Ok(b::ExportSpecifier::ExportSpecifier(
            self.read_export_specifier_data(node)?,
        ))
    }

    fn read_import_declaration(&self, node: n::ImportDeclaration) -> Result<b::ImportDeclaration> {
        Ok(b::ImportDeclaration {
            base: self.base(node),
            specifiers: self.read_import_specifier_list(node.specifiers(self.ast))?,
            source: self.read_string_literal(node.source(self.ast))?,
            import_kind: self.read_import_kind(node.import_kind(self.ast)),
            attributes: None,
            assertions: None,
        })
    }

    fn read_export_named_declaration(
        &self,
        node: n::ExportNamedDeclaration,
    ) -> Result<b::ExportNamedDeclaration> {
        Ok(b::ExportNamedDeclaration {
            base: self.base(node),
            declaration: node
                .declaration(self.ast)
                .map(|d| self.read_decl(d).map(Box::new))
                .transpose()?,
            specifiers: self.read_export_specifier_list(node.specifiers(self.ast))?,
            source: node
                .source(self.ast)
                .map(|s| self.read_string_literal(s))
                .transpose()?,
            export_kind: self.read_export_kind(node.export_kind(self.ast)),
            attributes: None,
            assertions: None,
        })
    }

    fn read_named_export(&self, export: n::ExportNamedDeclaration) -> Result<b::Statement> {
        if let Some(decl) = export.declaration(self.ast)
            && matches!(
                self.ast.decl_data(decl),
                n::DeclData::TsImportEqualsDeclaration(_) | n::DeclData::TsGlobalDeclaration(_)
            )
        {
            // Babel's Declaration union can't represent these. Restore the entire
            // export rather than turning its inner declaration into an unexported one.
            return passthrough(export.node_id(), self.ast.node_kind(decl.node_id()));
        }
        Ok(b::Statement::ExportNamedDeclaration(
            self.read_export_named_declaration(export)?,
        ))
    }

    fn read_export_all_declaration(
        &self,
        node: n::ExportAllDeclaration,
    ) -> Result<b::ExportAllDeclaration> {
        Ok(b::ExportAllDeclaration {
            base: self.base(node),
            source: self.read_string_literal(node.source(self.ast))?,
            export_kind: self.read_export_kind(node.export_kind(self.ast)),
            assertions: None,
            attributes: None,
        })
    }

    fn read_export_default_declaration_kind(
        &self,
        node: n::ExportDefaultDeclarationKind,
    ) -> Result<b::ExportDefaultDecl> {
        Ok(match self.ast.export_default_declaration_kind_data(node) {
            n::ExportDefaultDeclarationKindData::Function(v) => {
                b::ExportDefaultDecl::FunctionDeclaration(self.read_function_declaration(v)?)
            }
            n::ExportDefaultDeclarationKindData::Class(v) => {
                b::ExportDefaultDecl::ClassDeclaration(self.read_class_declaration(v)?)
            }
            n::ExportDefaultDeclarationKindData::Expr(v) => {
                b::ExportDefaultDecl::Expression(Box::new(self.read_expr(v)?))
            }
            n::ExportDefaultDeclarationKindData::TsInterfaceDeclaration(_)
            | n::ExportDefaultDeclarationKindData::TsFunction(_) => {
                return Err("unsupported Next node");
            }
        })
    }

    fn read_export_default_declaration(
        &self,
        node: n::ExportDefaultDeclaration,
    ) -> Result<b::ExportDefaultDeclaration> {
        let decl = node.declaration(self.ast);
        let declaration = match self.ast.export_default_declaration_kind_data(decl) {
            n::ExportDefaultDeclarationKindData::TsInterfaceDeclaration(_)
            | n::ExportDefaultDeclarationKindData::TsFunction(_) => {
                Box::new(b::ExportDefaultDecl::Expression(Box::new(
                    b::Expression::NullLiteral(b::NullLiteral {
                        base: self.base(decl),
                    }),
                )))
            }
            _ => Box::new(self.read_export_default_declaration_kind(decl)?),
        };
        Ok(b::ExportDefaultDeclaration {
            base: self.base(node),
            declaration,
            export_kind: None,
        })
    }

    fn read_jsx_element(&self, node: n::JsxElement) -> Result<b::JSXElement> {
        Ok(b::JSXElement {
            base: self.base(node),
            opening_element: self.read_jsx_opening_element(node.opening_element(self.ast))?,
            children: self.read_jsx_child_list(node.children(self.ast))?,
            closing_element: node
                .closing_element(self.ast)
                .map(|c| self.read_jsx_closing_element(c))
                .transpose()?,
            self_closing: None,
        })
    }

    fn read_jsx_opening_element(&self, node: n::JsxOpeningElement) -> Result<b::JSXOpeningElement> {
        Ok(b::JSXOpeningElement {
            base: self.base(node),
            name: self.read_jsx_element_name(node.name(self.ast))?,
            type_parameters: node
                .type_arguments(self.ast)
                .map(|t| self.read_ts_type_parameter_instantiation(t))
                .transpose()?,
            attributes: self.read_jsx_attribute_item_list(node.attributes(self.ast))?,
            self_closing: node.self_closing(self.ast),
        })
    }

    fn read_jsx_closing_element(&self, node: n::JsxClosingElement) -> Result<b::JSXClosingElement> {
        Ok(b::JSXClosingElement {
            base: self.base(node),
            name: self.read_jsx_element_name(node.name(self.ast))?,
        })
    }

    fn read_jsx_fragment(&self, node: n::JsxFragment) -> Result<b::JSXFragment> {
        Ok(b::JSXFragment {
            base: self.base(node),
            opening_fragment: self.read_jsx_opening_fragment(node.opening_fragment(self.ast))?,
            children: self.read_jsx_child_list(node.children(self.ast))?,
            closing_fragment: self.read_jsx_closing_fragment(node.closing_fragment(self.ast))?,
        })
    }

    fn read_jsx_opening_fragment(
        &self,
        node: n::JsxOpeningFragment,
    ) -> Result<b::JSXOpeningFragment> {
        Ok(b::JSXOpeningFragment {
            base: self.base(node),
        })
    }

    fn read_jsx_closing_fragment(
        &self,
        node: n::JsxClosingFragment,
    ) -> Result<b::JSXClosingFragment> {
        Ok(b::JSXClosingFragment {
            base: self.base(node),
        })
    }

    fn read_jsx_identifier(&self, node: n::JsxIdentifier) -> Result<b::JSXIdentifier> {
        Ok(b::JSXIdentifier {
            base: self.base(node),
            name: self.read_utf8(node.name(self.ast)),
        })
    }

    fn read_jsx_member_expression(
        &self,
        node: n::JsxMemberExpression,
    ) -> Result<b::JSXMemberExpression> {
        Ok(b::JSXMemberExpression {
            base: self.base(node),
            object: Box::new(self.read_jsx_member_expression_object(node.object(self.ast))?),
            property: self.read_jsx_identifier(node.property(self.ast))?,
        })
    }

    fn read_jsx_namespaced_name(&self, node: n::JsxNamespacedName) -> Result<b::JSXNamespacedName> {
        Ok(b::JSXNamespacedName {
            base: self.base(node),
            namespace: self.read_jsx_identifier(node.namespace(self.ast))?,
            name: self.read_jsx_identifier(node.name(self.ast))?,
        })
    }

    fn read_jsx_attribute(&self, node: n::JsxAttribute) -> Result<b::JSXAttribute> {
        Ok(b::JSXAttribute {
            base: self.base(node),
            name: self.read_jsx_attribute_name(node.name(self.ast))?,
            value: node
                .value(self.ast)
                .map(|v| self.read_jsx_attribute_value(v))
                .transpose()?,
        })
    }

    fn read_jsx_spread_attribute(
        &self,
        node: n::JsxSpreadAttribute,
    ) -> Result<b::JSXSpreadAttribute> {
        Ok(b::JSXSpreadAttribute {
            base: self.base(node),
            argument: Box::new(self.read_expr(node.argument(self.ast))?),
        })
    }

    fn read_jsx_expression_container(
        &self,
        node: n::JsxExpressionContainer,
    ) -> Result<b::JSXExpressionContainer> {
        Ok(b::JSXExpressionContainer {
            base: self.base(node),
            expression: self.read_jsx_expression(node.expression(self.ast))?,
        })
    }

    fn read_jsx_empty_expression(
        &self,
        node: n::JsxEmptyExpression,
    ) -> Result<b::JSXEmptyExpression> {
        Ok(b::JSXEmptyExpression {
            base: self.base(node),
        })
    }

    fn read_jsx_spread_child(&self, node: n::JsxSpreadChild) -> Result<b::JSXSpreadChild> {
        Ok(b::JSXSpreadChild {
            base: self.base(node),
            expression: Box::new(self.read_expr(node.expression(self.ast))?),
        })
    }

    fn read_jsx_element_name(&self, node: n::JsxElementName) -> Result<b::JSXElementName> {
        Ok(match self.ast.jsx_element_name_data(node) {
            n::JsxElementNameData::JsxIdentifier(i) => {
                b::JSXElementName::JSXIdentifier(self.read_jsx_identifier(i)?)
            }
            n::JsxElementNameData::JsxMemberExpression(m) => {
                b::JSXElementName::JSXMemberExpression(self.read_jsx_member_expression(m)?)
            }
            n::JsxElementNameData::JsxNamespacedName(n) => {
                b::JSXElementName::JSXNamespacedName(self.read_jsx_namespaced_name(n)?)
            }
        })
    }

    fn read_jsx_member_expression_object(
        &self,
        node: n::JsxMemberExpressionObject,
    ) -> Result<b::JSXMemberExprObject> {
        Ok(match self.ast.jsx_member_expression_object_data(node) {
            n::JsxMemberExpressionObjectData::JsxIdentifier(i) => {
                b::JSXMemberExprObject::JSXIdentifier(self.read_jsx_identifier(i)?)
            }
            n::JsxMemberExpressionObjectData::JsxMemberExpression(m) => {
                b::JSXMemberExprObject::JSXMemberExpression(Box::new(
                    self.read_jsx_member_expression(m)?,
                ))
            }
        })
    }

    fn read_jsx_attribute_item(&self, node: n::JsxAttributeItem) -> Result<b::JSXAttributeItem> {
        Ok(match self.ast.jsx_attribute_item_data(node) {
            n::JsxAttributeItemData::JsxAttribute(a) => {
                b::JSXAttributeItem::JSXAttribute(self.read_jsx_attribute(a)?)
            }
            n::JsxAttributeItemData::JsxSpreadAttribute(a) => {
                b::JSXAttributeItem::JSXSpreadAttribute(self.read_jsx_spread_attribute(a)?)
            }
        })
    }

    fn read_jsx_attribute_name(&self, node: n::JsxAttributeName) -> Result<b::JSXAttributeName> {
        Ok(match self.ast.jsx_attribute_name_data(node) {
            n::JsxAttributeNameData::JsxIdentifier(i) => {
                b::JSXAttributeName::JSXIdentifier(self.read_jsx_identifier(i)?)
            }
            n::JsxAttributeNameData::JsxNamespacedName(n) => {
                b::JSXAttributeName::JSXNamespacedName(self.read_jsx_namespaced_name(n)?)
            }
        })
    }

    fn read_jsx_attribute_value(&self, node: n::JsxAttributeValue) -> Result<b::JSXAttributeValue> {
        Ok(match self.ast.jsx_attribute_value_data(node) {
            n::JsxAttributeValueData::StringLiteral(s) => self.read_attribute_string(s)?,
            n::JsxAttributeValueData::JsxExpressionContainer(v) => {
                b::JSXAttributeValue::JSXExpressionContainer(self.read_jsx_expression_container(v)?)
            }
            n::JsxAttributeValueData::JsxElement(v) => {
                b::JSXAttributeValue::JSXElement(Box::new(self.read_jsx_element(v)?))
            }
            n::JsxAttributeValueData::JsxFragment(v) => {
                b::JSXAttributeValue::JSXFragment(self.read_jsx_fragment(v)?)
            }
        })
    }

    fn read_attribute_string(&self, node: n::StringLiteral) -> Result<b::JSXAttributeValue> {
        let mut value: b::StringLiteral = self.read_string_literal(node)?;
        if let Some(text) = value.value.as_str() {
            let raw = self.ast.get_utf8(node.raw(self.ast));
            let raw = raw.get(1..raw.len().saturating_sub(1));
            if let Some(raw) = raw
                && text == raw
                && let Some(decoded) = n::jsx::decode_jsx_entities_wtf8(raw)
            {
                value.value = match decoded.as_str() {
                    Some(text) => text.into(),
                    None => react_compiler_diagnostics::JsString::from_code_units(
                        decoded.to_ill_formed_utf16().collect(),
                    ),
                };
            }
        }
        Ok(b::JSXAttributeValue::StringLiteral(value))
    }

    fn read_jsx_expression(&self, node: n::JsxExpression) -> Result<b::JSXExpressionContainerExpr> {
        Ok(match self.ast.jsx_expression_data(node) {
            n::JsxExpressionData::Expr(e) => {
                b::JSXExpressionContainerExpr::Expression(Box::new(self.read_expr(e)?))
            }
            n::JsxExpressionData::JsxEmptyExpression(e) => {
                b::JSXExpressionContainerExpr::JSXEmptyExpression(
                    self.read_jsx_empty_expression(e)?,
                )
            }
        })
    }

    fn read_jsx_text(&self, node: n::JsxText) -> Result<b::JSXText> {
        let s = node.span(self.ast);
        let value = self.ast.get_utf8(node.value(self.ast));
        let raw = self.ast.source().get(s.start as usize..s.end as usize);
        Ok(b::JSXText {
            base: self.base(node),
            value: decoded(value, raw).into_owned(),
        })
    }

    fn read_jsx_child(&self, node: n::JsxChild) -> Result<b::JSXChild> {
        use n::JsxChildData as D;
        Ok(match self.ast.jsx_child_data(node) {
            D::JsxText(text) => self.read_jsx_text_child(text)?,
            D::JsxExpressionContainer(v) => {
                b::JSXChild::JSXExpressionContainer(self.read_jsx_expression_container(v)?)
            }
            D::JsxSpreadChild(v) => b::JSXChild::JSXSpreadChild(self.read_jsx_spread_child(v)?),
            D::JsxElement(v) => b::JSXChild::JSXElement(Box::new(self.read_jsx_element(v)?)),
            D::JsxFragment(v) => b::JSXChild::JSXFragment(self.read_jsx_fragment(v)?),
        })
    }

    fn read_jsx_text_child(&self, text: n::JsxText) -> Result<b::JSXChild> {
        let s = text.span(self.ast);
        let value = self.ast.get_utf8(text.value(self.ast));
        let raw = self.ast.source().get(s.start as usize..s.end as usize);
        let (decoded, mask, _protected) = decoded_jsx_text_with_mask(value, raw);
        let decoded_text = decoded.to_string_lossy();
        let normalized = jsx_text_to_str_with_entity_mask(&decoded, &mask);
        let compiler = trim_jsx_text(&decoded_text);
        let same = match (compiler.as_deref(), normalized.as_str()) {
            (None, Some("")) => true,
            (Some(compiler), Some(normalized)) => compiler == normalized,
            _ => false,
        };
        if !same {
            let base = self.base(text);
            let mut literal_base = base.clone();
            literal_base.node_id = None;
            let value = match normalized.as_str() {
                Some(value) => value.into(),
                None => react_compiler_diagnostics::JsString::from_code_units(
                    normalized.to_ill_formed_utf16().collect(),
                ),
            };
            let literal = b::StringLiteral {
                base: literal_base,
                value,
            };
            return Ok(b::JSXChild::JSXExpressionContainer(
                b::JSXExpressionContainer {
                    base,
                    expression: b::JSXExpressionContainerExpr::Expression(Box::new(
                        b::Expression::StringLiteral(literal),
                    )),
                },
            ));
        }
        Ok(b::JSXChild::JSXText(self.read_jsx_text(text)?))
    }

    fn annotate(&self, p: &mut b::PatternLike, t: Option<n::TsTypeAnnotation>) -> Result<()> {
        if let Some(dest) = annotation_mut(p) {
            *dest = t.map(|t| self.read_ts_type_annotation(t)).transpose()?;
        }
        Ok(())
    }

    fn read_ts_type(&self, node: n::TsType) -> Result<b::RawNode> {
        Ok(b::RawNode::from_value(&raw(self, node.node_id())?))
    }

    fn read_ts_type_annotation(&self, node: n::TsTypeAnnotation) -> Result<b::RawNode> {
        Ok(b::RawNode::from_value(&raw(self, node.node_id())?))
    }

    fn read_ts_type_parameter_instantiation(
        &self,
        node: n::TsTypeParameterInstantiation,
    ) -> Result<b::RawNode> {
        Ok(b::RawNode::from_value(&raw(self, node.node_id())?))
    }

    fn read_ts_type_parameter_declaration(
        &self,
        node: n::TsTypeParameterDeclaration,
    ) -> Result<b::RawNode> {
        Ok(b::RawNode::from_value(&raw(self, node.node_id())?))
    }

    fn read_ts_type_alias_declaration(
        &self,
        node: n::TsTypeAliasDeclaration,
    ) -> Result<b::TSTypeAliasDeclaration> {
        Ok(b::TSTypeAliasDeclaration {
            base: self.base(node),
            id: self.read_binding_identifier(node.id(self.ast))?,
            type_parameters: node
                .type_parameters(self.ast)
                .map(|t| self.read_ts_type_parameter_declaration(t))
                .transpose()?,
            type_annotation: self.read_ts_type(node.type_annotation(self.ast))?,
            declare: Some(node.declare(self.ast)),
        })
    }

    fn read_ts_interface_declaration(
        &self,
        node: n::TsInterfaceDeclaration,
    ) -> Result<b::TSInterfaceDeclaration> {
        Ok(b::TSInterfaceDeclaration {
            base: self.base(node),
            id: self.read_binding_identifier(node.id(self.ast))?,
            type_parameters: node
                .type_parameters(self.ast)
                .map(|t| self.read_ts_type_parameter_declaration(t))
                .transpose()?,
            body: b::RawNode::from_value(&raw(self, node.body(self.ast).node_id())?),
            extends: None,
            declare: Some(node.declare(self.ast)),
        })
    }

    fn read_ts_enum_declaration(&self, node: n::TsEnumDeclaration) -> Result<b::TSEnumDeclaration> {
        Ok(b::TSEnumDeclaration {
            base: self.base(node),
            id: self.read_binding_identifier(node.id(self.ast))?,
            members: vec![],
            is_const: Some(node.is_const(self.ast)),
            declare: Some(node.declare(self.ast)),
        })
    }

    fn read_ts_module_declaration(
        &self,
        node: n::TsModuleDeclaration,
    ) -> Result<b::TSModuleDeclaration> {
        Ok(b::TSModuleDeclaration {
            base: self.base(node),
            id: b::RawNode::from_value(&raw(self, node.id(self.ast).node_id())?),
            body: b::RawNode::null(),
            declare: Some(node.declare(self.ast)),
            global: None,
        })
    }

    fn read_ts_function(&self, node: n::TsFunction) -> Result<b::TSDeclareFunction> {
        Ok(b::TSDeclareFunction {
            base: self.base(node),
            id: node
                .id(self.ast)
                .map(|i| self.read_binding_identifier(i))
                .transpose()?,
            params: vec![],
            generator: Some(node.generator(self.ast)),
            is_async: Some(node.r#async(self.ast)),
            type_parameters: node
                .type_parameters(self.ast)
                .map(|t| self.read_ts_type_parameter_declaration(t))
                .transpose()?,
            return_type: node
                .return_type(self.ast)
                .map(|t| self.read_ts_type_annotation(t))
                .transpose()?,
            declare: Some(node.declare(self.ast)),
        })
    }
}

fn annotation_mut(p: &mut b::PatternLike) -> Option<&mut Option<b::RawNode>> {
    match p {
        b::PatternLike::Identifier(i) => Some(&mut i.type_annotation),
        b::PatternLike::ObjectPattern(i) => Some(&mut i.type_annotation),
        b::PatternLike::ArrayPattern(i) => Some(&mut i.type_annotation),
        _ => None,
    }
}

fn passthrough(id: n::NodeId, kind: n::NodeKind) -> Result<b::Statement> {
    let tag = match kind {
        n::NodeKind::TsImportEqualsDeclaration => "TSImportEqualsDeclaration",
        n::NodeKind::TsExportAssignment => "TSExportAssignment",
        n::NodeKind::TsNamespaceExportDeclaration => "TSNamespaceExportDeclaration",
        n::NodeKind::TsGlobalDeclaration => "TSGlobalDeclaration",
        _ => return Err("unsupported passthrough statement"),
    };
    let raw = b::RawNode::from_value(&json!({"type": tag, "_nodeId": id.raw()}));
    Ok(b::Statement::Unknown(
        b::UnknownStatement::from_raw(raw).map_err(|_| "invalid passthrough statement")?,
    ))
}

fn read_binary_operator(op: n::BinaryOperator) -> b::BinaryOperator {
    use b::BinaryOperator as B;
    use n::BinaryOperator as N;
    match op {
        N::Equal => B::Eq,
        N::NotEqual => B::Neq,
        N::StrictEqual => B::StrictEq,
        N::StrictNotEqual => B::StrictNeq,
        N::LessThan => B::Lt,
        N::LessThanOrEqual => B::Lte,
        N::GreaterThan => B::Gt,
        N::GreaterThanOrEqual => B::Gte,
        N::Add => B::Add,
        N::Subtract => B::Sub,
        N::Multiply => B::Mul,
        N::Divide => B::Div,
        N::Modulo => B::Rem,
        N::Exponent => B::Exp,
        N::BitwiseOr => B::BitOr,
        N::BitwiseXor => B::BitXor,
        N::BitwiseAnd => B::BitAnd,
        N::LeftShift => B::Shl,
        N::RightShift => B::Shr,
        N::UnsignedRightShift => B::UShr,
        N::In => B::In,
        N::Instanceof => B::Instanceof,
    }
}

fn read_logical_operator(op: n::LogicalOperator) -> b::LogicalOperator {
    use b::LogicalOperator as B;
    use n::LogicalOperator as N;
    match op {
        N::And => B::And,
        N::Or => B::Or,
        N::NullishCoalescing => B::NullishCoalescing,
    }
}

fn read_unary_operator(op: n::UnaryOperator) -> b::UnaryOperator {
    use b::UnaryOperator as B;
    use n::UnaryOperator as N;
    match op {
        N::Negate => B::Neg,
        N::Positive => B::Plus,
        N::LogicalNot => B::Not,
        N::BitwiseNot => B::BitNot,
        N::Typeof => B::TypeOf,
        N::Void => B::Void,
        N::Delete => B::Delete,
    }
}

fn read_assignment_operator(op: n::AssignmentOperator) -> b::AssignmentOperator {
    use b::AssignmentOperator as B;
    use n::AssignmentOperator as N;
    match op {
        N::Assign => B::Assign,
        N::AddAssign => B::AddAssign,
        N::SubtractAssign => B::SubAssign,
        N::MultiplyAssign => B::MulAssign,
        N::DivideAssign => B::DivAssign,
        N::ModuloAssign => B::RemAssign,
        N::ExponentAssign => B::ExpAssign,
        N::LeftShiftAssign => B::ShlAssign,
        N::RightShiftAssign => B::ShrAssign,
        N::UnsignedRightShiftAssign => B::UShrAssign,
        N::BitwiseOrAssign => B::BitOrAssign,
        N::BitwiseXorAssign => B::BitXorAssign,
        N::BitwiseAndAssign => B::BitAndAssign,
        N::LogicalOrAssign => B::OrAssign,
        N::LogicalAndAssign => B::AndAssign,
        N::NullishAssign => B::NullishAssign,
    }
}

fn read_update_operator(op: n::UpdateOperator) -> b::UpdateOperator {
    match op {
        n::UpdateOperator::Increment => b::UpdateOperator::Increment,
        n::UpdateOperator::Decrement => b::UpdateOperator::Decrement,
    }
}

fn read_variable_kind(kind: n::VariableKind) -> b::VariableDeclarationKind {
    match kind {
        n::VariableKind::Var => b::VariableDeclarationKind::Var,
        n::VariableKind::Let => b::VariableDeclarationKind::Let,
        n::VariableKind::Const => b::VariableDeclarationKind::Const,
        n::VariableKind::Using => b::VariableDeclarationKind::Using,
        n::VariableKind::AwaitUsing => b::VariableDeclarationKind::AwaitUsing,
    }
}

// The compiler models type syntax as opaque Babel nodes. Keep the Next id so
// even syntax the compiler does not inspect survives the round trip exactly.
fn raw(c: &Context, id: n::NodeId) -> Result<Value> {
    use n::NodeKindData as K;
    let span = c.ast.span(id);
    let mut value = json!({"_nodeId": id.raw(), "start": span.start, "end": span.end});
    let tag = match c.ast.kind_data(id) {
        K::IdentifierReference(i) => {
            value["name"] = json!(c.ast.get_utf8(i.name(c.ast)));
            "Identifier"
        }
        K::IdentifierName(i) => {
            value["name"] = json!(c.ast.get_utf8(i.name(c.ast)));
            "Identifier"
        }
        K::BindingIdentifier(i) => {
            value["name"] = json!(c.ast.get_utf8(i.name(c.ast)));
            "Identifier"
        }
        K::TsTypeAnnotation(t) => {
            value["typeAnnotation"] = raw(c, t.type_annotation(c.ast).node_id())?;
            "TSTypeAnnotation"
        }
        K::TsParenthesizedType(t) => {
            value["typeAnnotation"] = raw(c, t.type_annotation(c.ast).node_id())?;
            "TSParenthesizedType"
        }
        K::TsTypeOperator(t) => {
            value["operator"] = json!(t.operator(c.ast).as_str());
            value["typeAnnotation"] = raw(c, t.type_annotation(c.ast).node_id())?;
            "TSTypeOperator"
        }
        K::TsIndexedAccessType(t) => {
            value["objectType"] = raw(c, t.object_type(c.ast).node_id())?;
            value["indexType"] = raw(c, t.index_type(c.ast).node_id())?;
            "TSIndexedAccessType"
        }
        K::TsTypeQuery(t) => {
            value["exprName"] = raw(c, t.expr_name(c.ast).node_id())?;
            if let Some(a) = t.type_arguments(c.ast) {
                value["typeParameters"] = raw(c, a.node_id())?;
            }
            "TSTypeQuery"
        }
        K::TsLiteralType(t) => {
            value["literal"] = raw(c, t.literal(c.ast).node_id())?;
            "TSLiteralType"
        }
        K::NumericLiteral(t) => {
            value["value"] = json!(t.value(c.ast));
            "NumericLiteral"
        }
        K::StringLiteral(t) => {
            value["value"] = json!(c.ast.get_wtf8(t.value(c.ast)).to_string_lossy());
            "StringLiteral"
        }
        K::BooleanLiteral(t) => {
            value["value"] = json!(t.value(c.ast));
            "BooleanLiteral"
        }
        K::BigIntLiteral(t) => {
            value["value"] = json!(c.ast.get_utf8(t.raw(c.ast)));
            "BigIntLiteral"
        }
        K::TsArrayType(t) => {
            value["elementType"] = raw(c, t.element_type(c.ast).node_id())?;
            "TSArrayType"
        }
        K::TsTypeReference(t) => {
            value["typeName"] = raw(c, t.type_name(c.ast).node_id())?;
            if let Some(a) = t.type_arguments(c.ast) {
                value["typeParameters"] = raw(c, a.node_id())?;
            }
            "TSTypeReference"
        }
        K::TsTypeParameterInstantiation(t) => {
            value["params"] = raw_types(c, t.params(c.ast))?;
            "TSTypeParameterInstantiation"
        }
        K::TsQualifiedName(t) => {
            value["left"] = raw(c, t.left(c.ast).node_id())?;
            value["right"] = raw(c, t.right(c.ast).node_id())?;
            "TSQualifiedName"
        }
        K::TsUnionType(t) => {
            value["types"] = raw_types(c, t.types(c.ast))?;
            "TSUnionType"
        }
        K::TsIntersectionType(t) => {
            value["types"] = raw_types(c, t.types(c.ast))?;
            "TSIntersectionType"
        }
        K::ThisExpression(_) => "ThisExpression",
        K::UnaryExpression(_) => "UnaryExpression",
        K::TemplateLiteral(_) => "TemplateLiteral",
        K::TsInterfaceBody(_) => "TSInterfaceBody",
        K::TsTypeParameterDeclaration(_) => "TSTypeParameterDeclaration",
        K::TsAnyKeyword(_) => "TSAnyKeyword",
        K::TsUnknownKeyword(_) => "TSUnknownKeyword",
        K::TsNeverKeyword(_) => "TSNeverKeyword",
        K::TsVoidKeyword(_) => "TSVoidKeyword",
        K::TsNullKeyword(_) => "TSNullKeyword",
        K::TsUndefinedKeyword(_) => "TSUndefinedKeyword",
        K::TsStringKeyword(_) => "TSStringKeyword",
        K::TsNumberKeyword(_) => "TSNumberKeyword",
        K::TsBigIntKeyword(_) => "TSBigIntKeyword",
        K::TsBooleanKeyword(_) => "TSBooleanKeyword",
        K::TsSymbolKeyword(_) => "TSSymbolKeyword",
        K::TsObjectKeyword(_) => "TSObjectKeyword",
        K::TsIntrinsicKeyword(_) => "TSIntrinsicKeyword",
        K::TsThisType(_) => "TSThisType",
        K::TsImportType(_) => "TSImportType",
        K::TsTemplateLiteralType(_) => "TSTemplateLiteralType",
        K::TsTupleType(_) => "TSTupleType",
        K::TsOptionalType(_) => "TSOptionalType",
        K::TsRestType(_) => "TSRestType",
        K::TsJsDocNullableType(_) => "TSJSDocNullableType",
        K::TsJsDocNonNullableType(_) => "TSJSDocNonNullableType",
        K::TsJsDocUnknownType(_) => "TSJSDocUnknownType",
        K::TsConditionalType(_) => "TSConditionalType",
        K::TsInferType(_) => "TSInferType",
        K::TsFunctionType(_) => "TSFunctionType",
        K::TsConstructorType(_) => "TSConstructorType",
        K::TsTypePredicate(_) => "TSTypePredicate",
        K::TsTypeLiteral(_) => "TSTypeLiteral",
        K::TsMappedType(_) => "TSMappedType",
        _ => return Err("unsupported raw type metadata"),
    };
    value["type"] = json!(tag);
    Ok(value)
}

fn raw_types(c: &Context, types: n::SubRange<n::TsType>) -> Result<Value> {
    types
        .iter()
        .map(|i| raw(c, c.ast.get_node_in_sub_range(i).node_id()))
        .collect::<Result<Vec<_>>>()
        .map(Value::Array)
}

// Mirror the Next JSX transform whitespace rules so entity-derived
// whitespace survives React Compiler normalization.
fn decode_jsx_text_with_mask(raw: &str) -> (Wtf8Buf, Vec<bool>, bool) {
    let mut value = Wtf8Buf::with_capacity(raw.len());
    let mut mask = Vec::with_capacity(raw.len());
    let mut protected = false;
    let mut previous_is_lead_surrogate = false;
    let mut rest = raw;
    while let Some(ch) = rest.chars().next() {
        if ch == '&'
            && let Some((code_point, len)) = n::jsx::decode_jsx_entity(rest)
        {
            protected |= matches!(code_point.to_char(), Some(' ') | Some('\t'));
            let code_point_value = code_point.to_u32();
            if !previous_is_lead_surrogate || !matches!(code_point_value, 0xdc00..=0xdfff) {
                mask.push(true);
            }
            previous_is_lead_surrogate = matches!(code_point_value, 0xd800..=0xdbff);
            value.push(code_point);
            rest = &rest[len..];
        } else {
            value.push_char(ch);
            mask.push(false);
            previous_is_lead_surrogate = false;
            rest = &rest[ch.len_utf8()..];
        }
    }
    (value, mask, protected)
}

fn decoded_jsx_text_with_mask(value: &str, raw: Option<&str>) -> (Wtf8Buf, Vec<bool>, bool) {
    if let Some(raw) = raw
        && raw != value
    {
        let decoded = decode_jsx_text_with_mask(raw);
        if decoded.0.as_str() == Some(value) {
            return decoded;
        }
    }
    decode_jsx_text_with_mask(value)
}

fn wtf8_chars(t: &Wtf8) -> impl Iterator<Item = (usize, usize, char)> + '_ {
    let mut byte_pos = 0;
    t.code_points().map(move |cp| {
        let start = byte_pos;
        let cp_value = cp.to_u32();
        let cp_byte_len = if cp_value < 0x80 {
            1
        } else if cp_value < 0x800 {
            2
        } else if cp_value < 0x10000 {
            3
        } else {
            4
        };
        byte_pos += cp_byte_len;
        (start, byte_pos, cp.to_char_lossy())
    })
}

fn is_line_terminator(character: char) -> bool {
    matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

fn is_white_space_single_line(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

fn extract_line_content(
    chars: &[(usize, usize, char)],
    start: usize,
    end: usize,
    entity_mask: &[bool],
    trim_leading: bool,
    trim_trailing: bool,
) -> Option<(usize, usize)> {
    let mut actual_start = start;
    if trim_leading {
        while actual_start < end {
            let c = chars[actual_start].2;
            let is_from_entity = *entity_mask.get(actual_start).unwrap_or(&false);
            if !is_white_space_single_line(c) || is_from_entity {
                break;
            }
            actual_start += 1;
        }
    }

    let mut actual_end = end;
    if trim_trailing {
        while actual_end > actual_start {
            let c = chars[actual_end - 1].2;
            let is_from_entity = *entity_mask.get(actual_end - 1).unwrap_or(&false);
            if !is_white_space_single_line(c) || is_from_entity {
                break;
            }
            actual_end -= 1;
        }
    }

    if actual_start == actual_end {
        None
    } else {
        Some((chars[actual_start].0, chars[actual_end - 1].1))
    }
}

fn add_line_of_jsx_text_wtf8(
    line_start: usize,
    line_end: usize,
    source: &Wtf8,
    acc: &mut Option<Wtf8Buf>,
    only_line: &mut Option<(usize, usize)>,
) {
    if let Some((only_start, only_end)) = only_line.take() {
        let mut buffer = Wtf8Buf::with_capacity(source.len());
        buffer.push_wtf8(source.slice(only_start, only_end));
        buffer.push_str(" ");
        buffer.push_wtf8(source.slice(line_start, line_end));
        *acc = Some(buffer);
    } else if let Some(buffer) = acc {
        buffer.push_str(" ");
        buffer.push_wtf8(source.slice(line_start, line_end));
    } else {
        *only_line = Some((line_start, line_end));
    }
}

fn jsx_text_to_str_with_entity_mask<'a>(t: &'a Wtf8, entity_mask: &[bool]) -> Cow<'a, Wtf8> {
    let chars: Vec<_> = wtf8_chars(t).collect();
    let has_line_terminator = chars.iter().any(|(_, _, c)| is_line_terminator(*c));
    if !t.is_empty() && !has_line_terminator {
        return Cow::Borrowed(t);
    }

    let mut acc: Option<Wtf8Buf> = None;
    let mut only_line: Option<(usize, usize)> = None;
    let mut line_start: Option<usize> = Some(0);
    let mut line_end: Option<usize> = None;
    let mut is_first_line = true;

    for (char_idx, (_, _, c)) in chars.iter().enumerate() {
        let is_from_entity = *entity_mask.get(char_idx).unwrap_or(&false);
        if is_line_terminator(*c) {
            if let (Some(start), Some(end)) = (line_start, line_end) {
                let line_range =
                    extract_line_content(&chars, start, end, entity_mask, !is_first_line, true);
                if let Some((line_start, line_end)) = line_range {
                    add_line_of_jsx_text_wtf8(line_start, line_end, t, &mut acc, &mut only_line);
                }
            }
            is_first_line = false;
            line_start = None;
            line_end = None;
        } else if !is_white_space_single_line(*c) || is_from_entity {
            line_end = Some(char_idx + 1);
            if line_start.is_none() {
                line_start = Some(char_idx);
            }
        }
    }

    if let Some(start) = line_start {
        let line_range = extract_line_content(
            &chars,
            start,
            chars.len(),
            entity_mask,
            !is_first_line,
            false,
        );
        if let Some((line_start, line_end)) = line_range {
            add_line_of_jsx_text_wtf8(line_start, line_end, t, &mut acc, &mut only_line);
        }
    }

    if let Some(acc) = acc {
        Cow::Owned(acc)
    } else if let Some((start, end)) = only_line {
        Cow::Borrowed(t.slice(start, end))
    } else {
        Cow::Borrowed(Wtf8::from_str(""))
    }
}

fn split_line_endings(s: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            lines.push(&s[start..i]);
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 2;
            } else {
                i += 1;
            }
            start = i;
        } else if bytes[i] == b'\n' {
            lines.push(&s[start..i]);
            i += 1;
            start = i;
        } else {
            i += 1;
        }
    }
    lines.push(&s[start..]);
    lines
}

fn trim_jsx_text(original: &str) -> Option<String> {
    let lines = split_line_endings(original);
    let mut last_non_empty_line = 0;
    for (i, line) in lines.iter().enumerate() {
        if line.contains(|c: char| c != ' ' && c != '\t') {
            last_non_empty_line = i;
        }
    }

    let mut result = String::new();
    for (i, line) in lines.iter().enumerate() {
        let is_first_line = i == 0;
        let is_last_line = i == lines.len() - 1;
        let is_last_non_empty_line = i == last_non_empty_line;
        let mut trimmed_line = line.replace('\t', " ");
        if !is_first_line {
            trimmed_line = trimmed_line.trim_start_matches(' ').to_string();
        }
        if !is_last_line {
            trimmed_line = trimmed_line.trim_end_matches(' ').to_string();
        }
        if !trimmed_line.is_empty() {
            if !is_last_non_empty_line {
                trimmed_line.push(' ');
            }
            result.push_str(&trimmed_line);
        }
    }

    if result.is_empty() {
        None
    } else {
        Some(result)
    }
}
