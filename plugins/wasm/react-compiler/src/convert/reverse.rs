use super::*;
use swc_next_allocator::wtf8::{Wtf8, Wtf8Buf};

impl Context<'_, '_> {
    pub(super) fn write_stmt_list(&mut self, v: &[b::Statement]) -> Result<n::SubRange<n::Stmt>> {
        let nodes = v
            .iter()
            .map(|s| self.write_stmt(s))
            .collect::<Result<Vec<_>>>()?;
        Ok(self.ast.add_sub_range(nodes))
    }

    pub(super) fn write_directive_list(
        &mut self,
        v: &[b::Directive],
    ) -> Result<n::SubRange<n::Directive>> {
        let nodes = v
            .iter()
            .map(|d| self.write_directive(d))
            .collect::<Result<Vec<_>>>()?;
        Ok(self.ast.add_sub_range(nodes))
    }

    fn write_jsx_child_list(&mut self, v: &[b::JSXChild]) -> Result<n::SubRange<n::JsxChild>> {
        let nodes = v
            .iter()
            .map(|c| self.write_jsx_child(c))
            .collect::<Result<Vec<_>>>()?;
        Ok(self.ast.add_sub_range(nodes))
    }

    fn write_jsx_attribute_item_list(
        &mut self,
        v: &[b::JSXAttributeItem],
    ) -> Result<n::SubRange<n::JsxAttributeItem>> {
        let nodes = v
            .iter()
            .map(|a| self.write_jsx_attribute_item(a))
            .collect::<Result<Vec<_>>>()?;
        Ok(self.ast.add_sub_range(nodes))
    }

    fn write_template_element_list(
        &mut self,
        v: &[b::TemplateElement],
    ) -> Result<n::SubRange<n::TemplateElement>> {
        let nodes = v
            .iter()
            .map(|e| self.write_template_element(e))
            .collect::<Result<Vec<_>>>()?;
        Ok(self.ast.add_sub_range(nodes))
    }

    fn write_expr_list(&mut self, v: &[b::Expression]) -> Result<n::SubRange<n::Expr>> {
        let nodes = v
            .iter()
            .map(|e| self.write_expr(e))
            .collect::<Result<Vec<_>>>()?;
        Ok(self.ast.add_sub_range(nodes))
    }

    fn write_argument_list(&mut self, v: &[b::Expression]) -> Result<n::SubRange<n::Argument>> {
        let nodes = v
            .iter()
            .map(|e| self.write_argument(e))
            .collect::<Result<Vec<_>>>()?;
        Ok(self.ast.add_sub_range(nodes))
    }

    fn write_optional_argument_list(
        &mut self,
        v: &[Option<b::Expression>],
    ) -> Result<n::SubRange<Option<n::Argument>>> {
        let nodes = v
            .iter()
            .map(|e| e.as_ref().map(|e| self.write_argument(e)).transpose())
            .collect::<Result<Vec<_>>>()?;
        Ok(self.ast.add_sub_range(nodes))
    }

    fn write_object_property_kind_list(
        &mut self,
        v: &[b::ObjectExpressionProperty],
    ) -> Result<n::SubRange<n::ObjectPropertyKind>> {
        let nodes = v
            .iter()
            .map(|p| self.write_object_property_kind(p))
            .collect::<Result<Vec<_>>>()?;
        Ok(self.ast.add_sub_range(nodes))
    }

    fn write_switch_case_list(
        &mut self,
        v: &[b::SwitchCase],
    ) -> Result<n::SubRange<n::SwitchCase>> {
        let nodes = v
            .iter()
            .map(|c| self.write_switch_case(c))
            .collect::<Result<Vec<_>>>()?;
        Ok(self.ast.add_sub_range(nodes))
    }

    fn write_variable_declarator_list(
        &mut self,
        v: &[b::VariableDeclarator],
    ) -> Result<n::SubRange<n::VariableDeclarator>> {
        let nodes = v
            .iter()
            .map(|d| self.write_variable_declarator(d))
            .collect::<Result<Vec<_>>>()?;
        Ok(self.ast.add_sub_range(nodes))
    }

    fn write_import_specifier_list(
        &mut self,
        v: &[b::ImportSpecifier],
    ) -> Result<n::SubRange<n::ImportDeclarationSpecifier>> {
        let nodes = v
            .iter()
            .map(|s| self.write_import_specifier(s))
            .collect::<Result<Vec<_>>>()?;
        Ok(self.ast.add_sub_range(nodes))
    }

    fn write_export_specifier_list(
        &mut self,
        v: &[b::ExportSpecifier],
    ) -> Result<n::SubRange<n::ExportSpecifier>> {
        let nodes = v
            .iter()
            .map(|s| self.write_export_specifier(s))
            .collect::<Result<Vec<_>>>()?;
        Ok(self.ast.add_sub_range(nodes))
    }

    fn write_binding_identifier(&mut self, v: &b::Identifier) -> Result<n::BindingIdentifier> {
        let name = self.ast.add_utf8(&v.name);
        Ok(self.ast.binding_identifier(span(&v.base), name))
    }

    fn write_identifier_name(&mut self, v: &b::Identifier) -> Result<n::IdentifierName> {
        let name = self.ast.add_utf8(&v.name);
        Ok(self.ast.identifier_name(span(&v.base), name))
    }

    fn write_label_identifier(&mut self, v: &b::Identifier) -> Result<n::LabelIdentifier> {
        let name = self.ast.add_utf8(&v.name);
        Ok(self.ast.label_identifier(span(&v.base), name))
    }

    fn write_identifier_reference(&mut self, v: &b::Identifier) -> Result<n::IdentifierReference> {
        let name = self.ast.add_utf8(&v.name);
        Ok(self.ast.identifier_reference(span(&v.base), name))
    }

    fn write_boolean_literal(&mut self, v: &b::BooleanLiteral) -> Result<n::BooleanLiteral> {
        Ok(self.ast.boolean_literal(span(&v.base), v.value))
    }

    fn write_null_literal(&mut self, v: &b::NullLiteral) -> Result<n::NullLiteral> {
        Ok(self.ast.null_literal(span(&v.base)))
    }

    fn write_numeric_literal(&mut self, v: &b::NumericLiteral) -> Result<n::NumericLiteral> {
        let raw = match self.original(&v.base) {
            Some(n::NodeKindData::NumericLiteral(n)) if n.value(self.ast) == v.value => {
                n.raw(self.ast)
            }
            _ => None,
        };
        Ok(self.ast.numeric_literal(span(&v.base), v.value, raw))
    }

    fn write_big_int_literal(&mut self, v: &b::BigIntLiteral) -> Result<n::BigIntLiteral> {
        let raw = self.ast.add_utf8(&v.value);
        Ok(self.ast.big_int_literal(span(&v.base), raw))
    }

    fn write_reg_exp_literal(&mut self, v: &b::RegExpLiteral) -> Result<n::RegExpLiteral> {
        let pattern = self.ast.add_utf8(&v.pattern);
        let flags = self.ast.add_utf8(&v.flags);
        Ok(self.ast.reg_exp_literal(span(&v.base), pattern, flags))
    }

    fn write_string_literal(&mut self, v: &b::StringLiteral) -> Result<n::StringLiteral> {
        if let Some(n::NodeKindData::StringLiteral(old)) = self.original(&v.base)
            && self.read_string_literal(old)?.value == v.value
        {
            return Ok(old);
        }
        let value = if let Some(s) = v.value.as_str() {
            self.ast.add_wtf8(Wtf8::from_str(s))
        } else {
            self.ast
                .add_wtf8(&Wtf8Buf::from_ill_formed_utf16(&v.value.code_units()))
        };
        Ok(self
            .ast
            .string_literal(span(&v.base), value, self.ast.empty_utf8()))
    }

    fn write_template_element(&mut self, v: &b::TemplateElement) -> Result<n::TemplateElement> {
        let raw = self.ast.add_utf8(&v.value.raw);
        let cooked = self
            .ast
            .add_utf8(v.value.cooked.as_deref().unwrap_or_default());
        Ok(self.ast.template_element(
            span(&v.base),
            cooked.into(),
            raw,
            v.tail,
            v.value.cooked.is_none(),
        ))
    }

    fn write_this_expression(&mut self, v: &b::ThisExpression) -> Result<n::ThisExpression> {
        Ok(self.ast.this_expression(span(&v.base)))
    }

    fn write_super(&mut self, v: &b::Super) -> Result<n::Super> {
        Ok(self.ast.super_(span(&v.base)))
    }

    fn write_meta_property(&mut self, v: &b::MetaProperty) -> Result<n::MetaProperty> {
        let meta = self.write_identifier_name(&v.meta)?;
        let property = self.write_identifier_name(&v.property)?;
        Ok(self.ast.meta_property(span(&v.base), meta, property))
    }

    fn write_array_expression(&mut self, v: &b::ArrayExpression) -> Result<n::ArrayExpression> {
        let elements = self.write_optional_argument_list(&v.elements)?;
        Ok(self.ast.array_expression(span(&v.base), elements))
    }

    fn write_object_expression(&mut self, v: &b::ObjectExpression) -> Result<n::ObjectExpression> {
        let properties = self.write_object_property_kind_list(&v.properties)?;
        Ok(self.ast.object_expression(span(&v.base), properties))
    }

    fn write_spread_element(&mut self, v: &b::SpreadElement) -> Result<n::SpreadElement> {
        let argument = self.write_expr(&v.argument)?;
        Ok(self.ast.spread_element(span(&v.base), argument))
    }

    fn write_sequence_expression(
        &mut self,
        v: &b::SequenceExpression,
    ) -> Result<n::SequenceExpression> {
        let expressions = self.write_expr_list(&v.expressions)?;
        Ok(self.ast.sequence_expression(span(&v.base), expressions))
    }

    fn write_binary_expression(&mut self, v: &b::BinaryExpression) -> Result<n::BinaryExpression> {
        let left = self.write_expr(&v.left)?;
        let right = self.write_expr(&v.right)?;
        let operator = write_binary_operator(&v.operator)?;
        Ok(self
            .ast
            .binary_expression(span(&v.base), left, right, operator))
    }

    fn write_logical_expression(
        &mut self,
        v: &b::LogicalExpression,
    ) -> Result<n::LogicalExpression> {
        let left = self.write_expr(&v.left)?;
        let right = self.write_expr(&v.right)?;
        let operator = write_logical_operator(&v.operator)?;
        Ok(self
            .ast
            .logical_expression(span(&v.base), left, right, operator))
    }

    fn write_unary_expression(&mut self, v: &b::UnaryExpression) -> Result<n::UnaryExpression> {
        let argument = self.write_expr(&v.argument)?;
        let operator = write_unary_operator(&v.operator)?;
        Ok(self.ast.unary_expression(span(&v.base), argument, operator))
    }

    fn write_update_expression(&mut self, v: &b::UpdateExpression) -> Result<n::UpdateExpression> {
        let argument = self.write_simple_assignment_target(&v.argument)?;
        let operator = write_update_operator(&v.operator)?;
        Ok(self
            .ast
            .update_expression(span(&v.base), argument, operator, v.prefix))
    }

    fn write_assignment_expression(
        &mut self,
        v: &b::AssignmentExpression,
    ) -> Result<n::AssignmentExpression> {
        let left = self.write_assignment_target(&v.left)?;
        let right = self.write_expr(&v.right)?;
        let operator = write_assignment_operator(&v.operator)?;
        Ok(self
            .ast
            .assignment_expression(span(&v.base), left, right, operator))
    }

    fn write_conditional_expression(
        &mut self,
        v: &b::ConditionalExpression,
    ) -> Result<n::ConditionalExpression> {
        let test = self.write_expr(&v.test)?;
        let consequent = self.write_expr(&v.consequent)?;
        let alternate = self.write_expr(&v.alternate)?;
        Ok(self
            .ast
            .conditional_expression(span(&v.base), test, consequent, alternate))
    }

    fn write_parenthesized_expression(
        &mut self,
        v: &b::ParenthesizedExpression,
    ) -> Result<n::ParenthesizedExpression> {
        let expression = self.write_expr(&v.expression)?;
        Ok(self.ast.parenthesized_expression(span(&v.base), expression))
    }

    fn write_await_expression(&mut self, v: &b::AwaitExpression) -> Result<n::AwaitExpression> {
        let argument = self.write_expr(&v.argument)?;
        Ok(self.ast.await_expression(span(&v.base), argument))
    }

    fn write_yield_expression(&mut self, v: &b::YieldExpression) -> Result<n::YieldExpression> {
        let argument = v
            .argument
            .as_deref()
            .map(|e| self.write_expr(e))
            .transpose()?;
        Ok(self
            .ast
            .yield_expression(span(&v.base), argument, v.delegate))
    }

    fn write_template_literal(&mut self, v: &b::TemplateLiteral) -> Result<n::TemplateLiteral> {
        let quasis = self.write_template_element_list(&v.quasis)?;
        let expressions = self.write_expr_list(&v.expressions)?;
        Ok(self
            .ast
            .template_literal(span(&v.base), quasis, expressions))
    }

    fn write_tagged_template_expression(
        &mut self,
        v: &b::TaggedTemplateExpression,
    ) -> Result<n::TaggedTemplateExpression> {
        let tag = self.write_expr(&v.tag)?;
        let quasi = self.write_template_literal(&v.quasi)?;
        let (types, pure) = match self.typed_node(&v.base, n::NodeKind::TaggedTemplateExpression) {
            Some(n::NodeKindData::TaggedTemplateExpression(old)) => {
                (old.type_arguments(self.ast), old.pure(self.ast))
            }
            _ => (
                v.type_parameters
                    .as_ref()
                    .map(|t| self.write_ts_type_parameter_instantiation(t))
                    .transpose()?,
                false,
            ),
        };
        let tagged = self
            .ast
            .tagged_template_expression(span(&v.base), tag, types, quasi);
        if pure {
            tagged.set_pure(self.ast, true);
        }
        Ok(tagged)
    }

    fn write_new_expression(&mut self, v: &b::NewExpression) -> Result<n::NewExpression> {
        let callee = self.write_expr(&v.callee)?;
        let args = self.write_argument_list(&v.arguments)?;
        let (types, pure) = match self.typed_node(&v.base, n::NodeKind::NewExpression) {
            Some(n::NodeKindData::NewExpression(new)) => {
                (new.type_arguments(self.ast), new.pure(self.ast))
            }
            _ => (
                self.write_call_types(&v.type_parameters, &v.type_arguments)?,
                false,
            ),
        };
        let node = self.ast.new_expression(span(&v.base), callee, types, args);
        if pure {
            node.set_pure(self.ast, true);
        }
        Ok(node)
    }

    fn write_call_types(
        &mut self,
        a: &Option<b::RawNode>,
        b: &Option<b::RawNode>,
    ) -> Result<Option<n::TsTypeParameterInstantiation>> {
        a.as_ref()
            .or(b.as_ref())
            .map(|v| self.write_ts_type_parameter_instantiation(v))
            .transpose()
    }

    fn write_member_expression(&mut self, v: &b::MemberExpression) -> Result<n::MemberExpression> {
        let obj = self.write_expr(&v.object)?;
        let key = self.property_key(&v.property, v.computed)?;
        Ok(self
            .ast
            .member_expression(span(&v.base), obj, key, v.computed, false))
    }

    fn write_ts_as_expression(&mut self, v: &b::TSAsExpression) -> Result<n::TsAsExpression> {
        let expression = self.write_expr(&v.expression)?;
        let type_annotation = self.write_ts_type(&v.type_annotation)?;
        Ok(self
            .ast
            .ts_as_expression(span(&v.base), expression, type_annotation))
    }

    fn write_ts_satisfies_expression(
        &mut self,
        v: &b::TSSatisfiesExpression,
    ) -> Result<n::TsSatisfiesExpression> {
        let expression = self.write_expr(&v.expression)?;
        let type_annotation = self.write_ts_type(&v.type_annotation)?;
        Ok(self
            .ast
            .ts_satisfies_expression(span(&v.base), expression, type_annotation))
    }

    fn write_ts_non_null_expression(
        &mut self,
        v: &b::TSNonNullExpression,
    ) -> Result<n::TsNonNullExpression> {
        let expression = self.write_expr(&v.expression)?;
        Ok(self.ast.ts_non_null_expression(span(&v.base), expression))
    }

    fn write_ts_type_assertion(&mut self, v: &b::TSTypeAssertion) -> Result<n::TsTypeAssertion> {
        let type_annotation = self.write_ts_type(&v.type_annotation)?;
        let expression = self.write_expr(&v.expression)?;
        Ok(self
            .ast
            .ts_type_assertion(span(&v.base), type_annotation, expression))
    }

    fn write_import_expression(&mut self, call: &b::CallExpression) -> Result<n::Expr> {
        let mut args = call.arguments.iter();
        let source = self.write_expr(args.next().ok_or("missing import source")?)?;
        let opt = args.next().map(|e| self.write_expr(e)).transpose()?;
        let (phase, sync) = match self.original(&call.base) {
            Some(n::NodeKindData::ImportExpression(old)) => {
                (old.phase(self.ast), old.sync(self.ast))
            }
            _ => (None, false),
        };
        Ok(n::Expr::ImportExpression(self.ast.import_expression(
            span(&call.base),
            source,
            opt,
            phase,
            sync,
        )))
    }

    fn write_expr(&mut self, v: &b::Expression) -> Result<n::Expr> {
        use b::Expression as E;
        Ok(match v {
            E::Identifier(i) => n::Expr::IdentifierReference(self.write_identifier_reference(i)?),
            E::StringLiteral(lit) => n::Expr::StringLiteral(self.write_string_literal(lit)?),
            E::NumericLiteral(lit) => n::Expr::NumericLiteral(self.write_numeric_literal(lit)?),
            E::BooleanLiteral(lit) => n::Expr::BooleanLiteral(self.write_boolean_literal(lit)?),
            E::NullLiteral(lit) => n::Expr::NullLiteral(self.write_null_literal(lit)?),
            E::BigIntLiteral(lit) => n::Expr::BigIntLiteral(self.write_big_int_literal(lit)?),
            E::RegExpLiteral(lit) => n::Expr::RegExpLiteral(self.write_reg_exp_literal(lit)?),
            E::CallExpression(call) if matches!(*call.callee, E::Import(_)) => {
                self.write_import_expression(call)?
            }
            E::MemberExpression(_)
            | E::CallExpression(_)
            | E::OptionalMemberExpression(_)
            | E::OptionalCallExpression(_)
            | E::TSNonNullExpression(_)
            | E::TSInstantiationExpression(_) => self.write_spine(v)?,
            E::BinaryExpression(e) => n::Expr::BinaryExpression(self.write_binary_expression(e)?),
            E::LogicalExpression(e) => {
                n::Expr::LogicalExpression(self.write_logical_expression(e)?)
            }
            E::UnaryExpression(e) => n::Expr::UnaryExpression(self.write_unary_expression(e)?),
            E::UpdateExpression(e) => n::Expr::UpdateExpression(self.write_update_expression(e)?),
            E::ConditionalExpression(e) => {
                n::Expr::ConditionalExpression(self.write_conditional_expression(e)?)
            }
            E::AssignmentExpression(e) => {
                n::Expr::AssignmentExpression(self.write_assignment_expression(e)?)
            }
            E::SequenceExpression(e) => {
                n::Expr::SequenceExpression(self.write_sequence_expression(e)?)
            }
            E::ArrowFunctionExpression(e) => {
                n::Expr::ArrowFunctionExpression(self.write_arrow_function_expression(e)?)
            }
            E::FunctionExpression(e) => n::Expr::Function(self.write_function_expression(e)?),
            E::ObjectExpression(e) => n::Expr::ObjectExpression(self.write_object_expression(e)?),
            E::ArrayExpression(e) => n::Expr::ArrayExpression(self.write_array_expression(e)?),
            E::NewExpression(e) => n::Expr::NewExpression(self.write_new_expression(e)?),
            E::TemplateLiteral(e) => n::Expr::TemplateLiteral(self.write_template_literal(e)?),
            E::TaggedTemplateExpression(e) => {
                n::Expr::TaggedTemplateExpression(self.write_tagged_template_expression(e)?)
            }
            E::AwaitExpression(e) => n::Expr::AwaitExpression(self.write_await_expression(e)?),
            E::YieldExpression(e) => n::Expr::YieldExpression(self.write_yield_expression(e)?),
            E::MetaProperty(e) => n::Expr::MetaProperty(self.write_meta_property(e)?),
            E::ClassExpression(e) => n::Expr::Class(self.write_class_expression(e)?),
            E::PrivateName(e) => {
                let name = self.ast.add_utf8(&e.id.name);
                n::Expr::PrivateIdentifier(self.ast.private_identifier(span(&e.base), name))
            }
            E::Super(e) => n::Expr::Super(self.write_super(e)?),
            E::ThisExpression(e) => n::Expr::ThisExpression(self.write_this_expression(e)?),
            E::ParenthesizedExpression(e) => {
                n::Expr::ParenthesizedExpression(self.write_parenthesized_expression(e)?)
            }
            E::JSXElement(e) => n::Expr::JsxElement(self.write_jsx_element(e)?),
            E::JSXFragment(e) => n::Expr::JsxFragment(self.write_jsx_fragment(e)?),
            E::TSAsExpression(e) => n::Expr::TsAsExpression(self.write_ts_as_expression(e)?),
            E::TSSatisfiesExpression(e) => {
                n::Expr::TsSatisfiesExpression(self.write_ts_satisfies_expression(e)?)
            }
            E::TSTypeAssertion(e) => n::Expr::TsTypeAssertion(self.write_ts_type_assertion(e)?),
            _ => return Err("invalid compiler expression"),
        })
    }

    fn write_spine(&mut self, v: &b::Expression) -> Result<n::Expr> {
        use b::Expression as E;
        let mut links = Vec::new();
        let mut head = v;
        loop {
            let child = match head {
                E::MemberExpression(m) => &m.object,
                E::OptionalMemberExpression(m) => &m.object,
                E::CallExpression(m) if !matches!(*m.callee, E::Import(_)) => &m.callee,
                E::OptionalCallExpression(m) => &m.callee,
                E::TSNonNullExpression(t) => &t.expression,
                E::TSInstantiationExpression(t) => &t.expression,
                _ => break,
            };
            links.push(head);
            head = child;
        }
        let mut inner = self.write_expr(head)?;
        let mut chained = false;
        for link in links.into_iter().rev() {
            // An ordinary member/call following a Babel optional subtree starts
            // a new chain, e.g. `(obj?.x).y`. A TS postfix wrapper does not.
            if chained && matches!(link, E::MemberExpression(_) | E::CallExpression(_)) {
                inner = n::Expr::ChainExpression(
                    self.ast.chain_expression(inner.span(self.ast), inner),
                );
                chained = false;
            }
            inner = match link {
                E::MemberExpression(m) => {
                    self.write_member(&m.base, inner, &m.property, m.computed, false)?
                }
                E::OptionalMemberExpression(m) => {
                    chained = true;
                    self.write_member(&m.base, inner, &m.property, m.computed, m.optional)?
                }
                E::CallExpression(m) => {
                    let callee = self.restore_callee(&m.base, inner)?;
                    self.write_call(
                        &m.base,
                        callee,
                        &m.arguments,
                        m.optional.unwrap_or(false),
                        m.type_parameters.as_ref().or(m.type_arguments.as_ref()),
                    )?
                }
                E::OptionalCallExpression(m) => {
                    chained = true;
                    let callee = self.restore_callee(&m.base, inner)?;
                    self.write_call(
                        &m.base,
                        callee,
                        &m.arguments,
                        m.optional,
                        m.type_parameters.as_ref().or(m.type_arguments.as_ref()),
                    )?
                }
                E::TSNonNullExpression(t) => n::Expr::TsNonNullExpression(
                    self.ast.ts_non_null_expression(span(&t.base), inner),
                ),
                E::TSInstantiationExpression(t) => {
                    let types = self.write_ts_type_parameter_instantiation(&t.type_parameters)?;
                    n::Expr::TsInstantiationExpression(self.ast.ts_instantiation_expression(
                        span(&t.base),
                        inner,
                        types,
                    ))
                }
                _ => unreachable!(),
            };
        }
        Ok(if chained {
            n::Expr::ChainExpression(self.ast.chain_expression(inner.span(self.ast), inner))
        } else {
            inner
        })
    }

    fn restore_callee(&mut self, base: &BaseNode, inner: n::Expr) -> Result<n::Expr> {
        let wrappers = base
            .node_id
            .and_then(|id| self.callee_wrappers.borrow().get(&id).cloned());
        let Some(wrappers) = wrappers else {
            return Ok(inner);
        };
        let mut expr = inner;
        for wrapper in wrappers {
            expr = match self.ast.expr_data(wrapper) {
                n::ExprData::ParenthesizedExpression(p) => n::Expr::ParenthesizedExpression(
                    self.ast.parenthesized_expression(p.span(self.ast), expr),
                ),
                n::ExprData::TsAsExpression(t) => n::Expr::TsAsExpression(
                    self.ast
                        .ts_as_expression(t.span(self.ast), expr, t.type_annotation(self.ast)),
                ),
                n::ExprData::TsSatisfiesExpression(t) => {
                    n::Expr::TsSatisfiesExpression(self.ast.ts_satisfies_expression(
                        t.span(self.ast),
                        expr,
                        t.type_annotation(self.ast),
                    ))
                }
                n::ExprData::TsTypeAssertion(t) => n::Expr::TsTypeAssertion(
                    self.ast
                        .ts_type_assertion(t.span(self.ast), t.type_annotation(self.ast), expr),
                ),
                n::ExprData::TsNonNullExpression(t) => n::Expr::TsNonNullExpression(
                    self.ast.ts_non_null_expression(t.span(self.ast), expr),
                ),
                n::ExprData::TsInstantiationExpression(t) => {
                    n::Expr::TsInstantiationExpression(self.ast.ts_instantiation_expression(
                        t.span(self.ast),
                        expr,
                        t.type_arguments(self.ast),
                    ))
                }
                _ => unreachable!(),
            };
        }
        Ok(expr)
    }

    fn write_member(
        &mut self,
        base: &BaseNode,
        object: n::Expr,
        property: &b::Expression,
        computed: bool,
        optional: bool,
    ) -> Result<n::Expr> {
        let key = self.property_key(property, computed)?;
        Ok(n::Expr::MemberExpression(self.ast.member_expression(
            span(base),
            object,
            key,
            computed,
            optional,
        )))
    }

    fn write_call(
        &mut self,
        base: &BaseNode,
        callee: n::Expr,
        arguments: &[b::Expression],
        optional: bool,
        types: Option<&b::RawNode>,
    ) -> Result<n::Expr> {
        let args = self.write_argument_list(arguments)?;
        let (types, pure) = match self.typed_node(base, n::NodeKind::CallExpression) {
            Some(n::NodeKindData::CallExpression(old)) => {
                (old.type_arguments(self.ast), old.pure(self.ast))
            }
            _ => (
                types
                    .map(|v| self.write_ts_type_parameter_instantiation(v))
                    .transpose()?,
                false,
            ),
        };
        let call = self
            .ast
            .call_expression(span(base), callee, types, args, optional);
        if pure {
            call.set_pure(self.ast, true);
        }
        Ok(n::Expr::CallExpression(call))
    }

    fn property_key(&mut self, v: &b::Expression, computed: bool) -> Result<n::PropertyKey> {
        if !computed && let b::Expression::Identifier(i) = v {
            Ok(n::PropertyKey::IdentifierName(
                self.write_identifier_name(i)?,
            ))
        } else {
            Ok(n::PropertyKey::Expr(self.write_expr(v)?))
        }
    }

    fn write_argument(&mut self, v: &b::Expression) -> Result<n::Argument> {
        Ok(if let b::Expression::SpreadElement(v) = v {
            n::Argument::SpreadElement(self.write_spread_element(v)?)
        } else {
            n::Argument::Expr(self.write_expr(v)?)
        })
    }

    fn write_simple_assignment_target(
        &mut self,
        v: &b::Expression,
    ) -> Result<n::SimpleAssignmentTarget> {
        let e = self.write_expr(v)?;
        checked_simple_assignment_target(e.node_id(), self)
    }

    fn write_object_property_kind(
        &mut self,
        v: &b::ObjectExpressionProperty,
    ) -> Result<n::ObjectPropertyKind> {
        use b::ObjectExpressionProperty as P;
        Ok(match v {
            P::SpreadElement(s) => {
                n::ObjectPropertyKind::SpreadElement(self.write_spread_element(s)?)
            }
            P::ObjectProperty(p) => {
                let key = self.property_key(&p.key, p.computed)?;
                let val = self.write_expr(&p.value)?;
                n::ObjectPropertyKind::ObjectProperty(self.ast.object_property(
                    span(&p.base),
                    key,
                    val,
                    n::PropertyKind::Init,
                    false,
                    p.shorthand,
                    p.computed,
                ))
            }
            P::ObjectMethod(m) => {
                let key = self.property_key(&m.key, m.computed)?;
                let params =
                    self.write_params(&m.params, n::FormalParameterKind::UniqueFormalParameters)?;
                let body = self.write_function_body(&m.body)?;
                let (this, ty, ret) = match self.typed_node(&m.base, n::NodeKind::Function) {
                    Some(n::NodeKindData::Function(f)) => {
                        restore_params(f.params(self.ast), params, self.ast);
                        (
                            f.this_param(self.ast),
                            f.type_parameters(self.ast),
                            f.return_type(self.ast),
                        )
                    }
                    _ => (
                        None,
                        m.type_parameters
                            .as_ref()
                            .map(|t| self.write_ts_type_parameter_declaration(t))
                            .transpose()?,
                        m.return_type
                            .as_ref()
                            .map(|t| self.write_ts_type_annotation(t))
                            .transpose()?,
                    ),
                };
                let f = self.ast.function(
                    span(&m.base),
                    n::FunctionType::FunctionExpression,
                    None,
                    ty,
                    this,
                    params,
                    ret,
                    body,
                    m.generator,
                    m.is_async,
                );
                let kind = match m.kind {
                    b::ObjectMethodKind::Method => n::PropertyKind::Init,
                    b::ObjectMethodKind::Get => n::PropertyKind::Get,
                    b::ObjectMethodKind::Set => n::PropertyKind::Set,
                };
                n::ObjectPropertyKind::ObjectProperty(self.ast.object_property(
                    span(&m.base),
                    key,
                    n::Expr::Function(f),
                    kind,
                    m.method,
                    false,
                    m.computed,
                ))
            }
        })
    }

    fn write_block_statement(&mut self, v: &b::BlockStatement) -> Result<n::BlockStatement> {
        let body = self.write_stmt_list(&v.body)?;
        Ok(self.ast.block_statement(span(&v.base), body))
    }

    fn write_function_body(&mut self, v: &b::BlockStatement) -> Result<n::FunctionBody> {
        let directives = self.write_directive_list(&v.directives)?;
        let body = self.write_stmt_list(&v.body)?;
        Ok(self.ast.function_body(span(&v.base), directives, body))
    }

    fn write_empty_statement(&mut self, v: &b::EmptyStatement) -> Result<n::EmptyStatement> {
        Ok(self.ast.empty_statement(span(&v.base)))
    }

    fn write_debugger_statement(
        &mut self,
        v: &b::DebuggerStatement,
    ) -> Result<n::DebuggerStatement> {
        Ok(self.ast.debugger_statement(span(&v.base)))
    }

    fn write_expression_statement(
        &mut self,
        v: &b::ExpressionStatement,
    ) -> Result<n::ExpressionStatement> {
        let expression = self.write_expr(&v.expression)?;
        Ok(self.ast.expression_statement(span(&v.base), expression))
    }

    fn write_if_statement(&mut self, v: &b::IfStatement) -> Result<n::IfStatement> {
        let test = self.write_expr(&v.test)?;
        let consequent = self.write_stmt(&v.consequent)?;
        let alternate = v
            .alternate
            .as_deref()
            .map(|s| self.write_stmt(s))
            .transpose()?;
        Ok(self
            .ast
            .if_statement(span(&v.base), test, consequent, alternate))
    }

    fn write_while_statement(&mut self, v: &b::WhileStatement) -> Result<n::WhileStatement> {
        let test = self.write_expr(&v.test)?;
        let body = self.write_stmt(&v.body)?;
        Ok(self.ast.while_statement(span(&v.base), test, body))
    }

    fn write_do_while_statement(&mut self, v: &b::DoWhileStatement) -> Result<n::DoWhileStatement> {
        let body = self.write_stmt(&v.body)?;
        let test = self.write_expr(&v.test)?;
        Ok(self.ast.do_while_statement(span(&v.base), body, test))
    }

    fn write_with_statement(&mut self, v: &b::WithStatement) -> Result<n::WithStatement> {
        let object = self.write_expr(&v.object)?;
        let body = self.write_stmt(&v.body)?;
        Ok(self.ast.with_statement(span(&v.base), object, body))
    }

    fn write_return_statement(&mut self, v: &b::ReturnStatement) -> Result<n::ReturnStatement> {
        let argument = v
            .argument
            .as_deref()
            .map(|e| self.write_expr(e))
            .transpose()?;
        Ok(self.ast.return_statement(span(&v.base), argument))
    }

    fn write_throw_statement(&mut self, v: &b::ThrowStatement) -> Result<n::ThrowStatement> {
        let argument = self.write_expr(&v.argument)?;
        Ok(self.ast.throw_statement(span(&v.base), argument))
    }

    fn write_break_statement(&mut self, v: &b::BreakStatement) -> Result<n::BreakStatement> {
        let label = v
            .label
            .as_ref()
            .map(|l| self.write_label_identifier(l))
            .transpose()?;
        Ok(self.ast.break_statement(span(&v.base), label))
    }

    fn write_continue_statement(
        &mut self,
        v: &b::ContinueStatement,
    ) -> Result<n::ContinueStatement> {
        let label = v
            .label
            .as_ref()
            .map(|l| self.write_label_identifier(l))
            .transpose()?;
        Ok(self.ast.continue_statement(span(&v.base), label))
    }

    fn write_labeled_statement(&mut self, v: &b::LabeledStatement) -> Result<n::LabeledStatement> {
        let label = self.write_label_identifier(&v.label)?;
        let body = self.write_stmt(&v.body)?;
        Ok(self.ast.labeled_statement(span(&v.base), label, body))
    }

    fn write_switch_statement(&mut self, v: &b::SwitchStatement) -> Result<n::SwitchStatement> {
        let discriminant = self.write_expr(&v.discriminant)?;
        let cases = self.write_switch_case_list(&v.cases)?;
        Ok(self
            .ast
            .switch_statement(span(&v.base), discriminant, cases))
    }

    fn write_switch_case(&mut self, v: &b::SwitchCase) -> Result<n::SwitchCase> {
        let test = v.test.as_deref().map(|e| self.write_expr(e)).transpose()?;
        let consequent = self.write_stmt_list(&v.consequent)?;
        Ok(self.ast.switch_case(span(&v.base), test, consequent))
    }

    fn write_for_statement(&mut self, v: &b::ForStatement) -> Result<n::ForStatement> {
        let init = v
            .init
            .as_deref()
            .map(|i| self.write_for_statement_init(i))
            .transpose()?;
        let test = v.test.as_deref().map(|e| self.write_expr(e)).transpose()?;
        let update = v
            .update
            .as_deref()
            .map(|e| self.write_expr(e))
            .transpose()?;
        let body = self.write_stmt(&v.body)?;
        Ok(self
            .ast
            .for_statement(span(&v.base), init, test, update, body))
    }

    fn write_for_in_statement(&mut self, v: &b::ForInStatement) -> Result<n::ForInStatement> {
        let left = self.write_for_statement_left(&v.left)?;
        let right = self.write_expr(&v.right)?;
        let body = self.write_stmt(&v.body)?;
        Ok(self.ast.for_in_statement(span(&v.base), left, right, body))
    }

    fn write_for_of_statement(&mut self, v: &b::ForOfStatement) -> Result<n::ForOfStatement> {
        let left = self.write_for_statement_left(&v.left)?;
        let right = self.write_expr(&v.right)?;
        let body = self.write_stmt(&v.body)?;
        Ok(self
            .ast
            .for_of_statement(span(&v.base), left, right, body, v.is_await))
    }

    fn write_try_statement(&mut self, v: &b::TryStatement) -> Result<n::TryStatement> {
        let block = self.write_block_statement(&v.block)?;
        let handler = v
            .handler
            .as_ref()
            .map(|c| self.write_catch_clause(c))
            .transpose()?;
        let finalizer = v
            .finalizer
            .as_ref()
            .map(|b| self.write_block_statement(b))
            .transpose()?;
        Ok(self
            .ast
            .try_statement(span(&v.base), block, handler, finalizer))
    }

    fn write_variable_declaration(
        &mut self,
        v: &b::VariableDeclaration,
    ) -> Result<n::VariableDeclaration> {
        let kind = write_variable_kind(&v.kind)?;
        let declarators = self.write_variable_declarator_list(&v.declarations)?;
        Ok(self.ast.variable_declaration(
            span(&v.base),
            kind,
            declarators,
            v.declare.unwrap_or(false),
        ))
    }

    fn write_variable_declarator(
        &mut self,
        v: &b::VariableDeclarator,
    ) -> Result<n::VariableDeclarator> {
        let id = self.write_binding_pattern(&v.id)?;
        let ty = self
            .annotation(&v.id)?
            .or_else(|| match self.original(&v.base) {
                Some(n::NodeKindData::VariableDeclarator(old)) => old.type_annotation(self.ast),
                _ => self
                    .binding_types
                    .get(&id.span(self.ast))
                    .copied()
                    .flatten(),
            });
        let init = v.init.as_deref().map(|e| self.write_expr(e)).transpose()?;
        Ok(self
            .ast
            .variable_declarator(span(&v.base), id, ty, init, v.definite.unwrap_or(false)))
    }

    fn write_catch_clause(&mut self, v: &b::CatchClause) -> Result<n::CatchClause> {
        let param = v
            .param
            .as_ref()
            .map(|p| self.write_binding_pattern(p))
            .transpose()?;
        let ty = v
            .param
            .as_ref()
            .map(|p| self.annotation(p))
            .transpose()?
            .flatten();
        let body = self.write_block_statement(&v.body)?;
        Ok(self.ast.catch_clause(span(&v.base), param, ty, body))
    }

    fn write_directive(&mut self, v: &b::Directive) -> Result<n::Directive> {
        if let Some(n::NodeKindData::Directive(n)) = self.original(&v.base)
            && self.ast.get_utf8(n.value(self.ast)) == v.value.value
        {
            return Ok(n);
        }
        let text = self.ast.add_utf8(&v.value.value);
        let lit = self
            .ast
            .string_literal(span(&v.value.base), text.into(), self.ast.empty_utf8());
        Ok(self.ast.directive(span(&v.base), lit, text))
    }

    fn write_function_declaration(&mut self, v: &b::FunctionDeclaration) -> Result<n::Function> {
        let id =
            v.id.as_ref()
                .map(|i| self.write_binding_identifier(i))
                .transpose()?;
        let params = self.write_params(&v.params, n::FormalParameterKind::FormalParameters)?;
        let body = self.write_function_body(&v.body)?;
        let (this, ty, ret) = match self.typed_node(&v.base, n::NodeKind::Function) {
            Some(n::NodeKindData::Function(f)) => {
                restore_params(f.params(self.ast), params, self.ast);
                (
                    f.this_param(self.ast),
                    f.type_parameters(self.ast),
                    f.return_type(self.ast),
                )
            }
            _ => (
                None,
                v.type_parameters
                    .as_ref()
                    .map(|t| self.write_ts_type_parameter_declaration(t))
                    .transpose()?,
                v.return_type
                    .as_ref()
                    .map(|t| self.write_ts_type_annotation(t))
                    .transpose()?,
            ),
        };
        Ok(self.ast.function(
            span(&v.base),
            n::FunctionType::FunctionDeclaration,
            id,
            ty,
            this,
            params,
            ret,
            body,
            v.generator,
            v.is_async,
        ))
    }

    fn write_function_expression(&mut self, v: &b::FunctionExpression) -> Result<n::Function> {
        let id =
            v.id.as_ref()
                .map(|i| self.write_binding_identifier(i))
                .transpose()?;
        let params = self.write_params(&v.params, n::FormalParameterKind::FormalParameters)?;
        let body = self.write_function_body(&v.body)?;
        let (this, ty, ret) = match self.typed_node(&v.base, n::NodeKind::Function) {
            Some(n::NodeKindData::Function(f)) => {
                restore_params(f.params(self.ast), params, self.ast);
                (
                    f.this_param(self.ast),
                    f.type_parameters(self.ast),
                    f.return_type(self.ast),
                )
            }
            _ => (
                None,
                v.type_parameters
                    .as_ref()
                    .map(|t| self.write_ts_type_parameter_declaration(t))
                    .transpose()?,
                v.return_type
                    .as_ref()
                    .map(|t| self.write_ts_type_annotation(t))
                    .transpose()?,
            ),
        };
        Ok(self.ast.function(
            span(&v.base),
            n::FunctionType::FunctionExpression,
            id,
            ty,
            this,
            params,
            ret,
            body,
            v.generator,
            v.is_async,
        ))
    }

    fn write_arrow_function_expression(
        &mut self,
        v: &b::ArrowFunctionExpression,
    ) -> Result<n::ArrowFunctionExpression> {
        let expr = matches!(&*v.body, b::ArrowFunctionBody::Expression(_));
        let params = self.write_params(&v.params, n::FormalParameterKind::ArrowFormalParameters)?;
        let body = self.write_arrow_function_body(&v.body)?;
        let (ty, ret) = if let Some(n::NodeKindData::ArrowFunctionExpression(f)) =
            self.typed_node(&v.base, n::NodeKind::ArrowFunctionExpression)
        {
            restore_params(f.params(self.ast), params, self.ast);
            (f.type_parameters(self.ast), f.return_type(self.ast))
        } else {
            (
                v.type_parameters
                    .as_ref()
                    .map(|t| self.write_ts_type_parameter_declaration(t))
                    .transpose()?,
                v.return_type
                    .as_ref()
                    .map(|t| self.write_ts_type_annotation(t))
                    .transpose()?,
            )
        };
        Ok(self.ast.arrow_function_expression(
            span(&v.base),
            expr,
            v.is_async,
            ty,
            params,
            ret,
            body,
        ))
    }

    fn write_arrow_function_body(
        &mut self,
        v: &b::ArrowFunctionBody,
    ) -> Result<n::ArrowFunctionBody> {
        Ok(match v {
            b::ArrowFunctionBody::BlockStatement(b) => {
                n::ArrowFunctionBody::FunctionBody(self.write_function_body(b)?)
            }
            b::ArrowFunctionBody::Expression(e) => n::ArrowFunctionBody::Expr(self.write_expr(e)?),
        })
    }

    fn write_for_statement_init(&mut self, v: &b::ForInit) -> Result<n::ForStatementInit> {
        Ok(match v {
            b::ForInit::VariableDeclaration(d) => {
                n::ForStatementInit::VariableDeclaration(self.write_variable_declaration(d)?)
            }
            b::ForInit::Expression(e) => n::ForStatementInit::Expr(self.write_expr(e)?),
        })
    }

    fn write_for_statement_left(&mut self, v: &b::ForInOfLeft) -> Result<n::ForStatementLeft> {
        Ok(match v {
            b::ForInOfLeft::VariableDeclaration(d) => {
                n::ForStatementLeft::VariableDeclaration(self.write_variable_declaration(d)?)
            }
            b::ForInOfLeft::Pattern(p) => {
                n::ForStatementLeft::AssignmentTarget(self.write_assignment_target(p)?)
            }
        })
    }

    fn write_stmt(&mut self, v: &b::Statement) -> Result<n::Stmt> {
        Ok(match v {
            b::Statement::BlockStatement(v) => {
                n::Stmt::BlockStatement(self.write_block_statement(v)?)
            }
            b::Statement::ReturnStatement(v) => {
                n::Stmt::ReturnStatement(self.write_return_statement(v)?)
            }
            b::Statement::IfStatement(v) => n::Stmt::IfStatement(self.write_if_statement(v)?),
            b::Statement::ForStatement(v) => n::Stmt::ForStatement(self.write_for_statement(v)?),
            b::Statement::WhileStatement(v) => {
                n::Stmt::WhileStatement(self.write_while_statement(v)?)
            }
            b::Statement::DoWhileStatement(v) => {
                n::Stmt::DoWhileStatement(self.write_do_while_statement(v)?)
            }
            b::Statement::ForInStatement(v) => {
                n::Stmt::ForInStatement(self.write_for_in_statement(v)?)
            }
            b::Statement::ForOfStatement(v) => {
                n::Stmt::ForOfStatement(self.write_for_of_statement(v)?)
            }
            b::Statement::SwitchStatement(v) => {
                n::Stmt::SwitchStatement(self.write_switch_statement(v)?)
            }
            b::Statement::ThrowStatement(v) => {
                n::Stmt::ThrowStatement(self.write_throw_statement(v)?)
            }
            b::Statement::TryStatement(v) => n::Stmt::TryStatement(self.write_try_statement(v)?),
            b::Statement::BreakStatement(v) => {
                n::Stmt::BreakStatement(self.write_break_statement(v)?)
            }
            b::Statement::ContinueStatement(v) => {
                n::Stmt::ContinueStatement(self.write_continue_statement(v)?)
            }
            b::Statement::LabeledStatement(v) => {
                n::Stmt::LabeledStatement(self.write_labeled_statement(v)?)
            }
            b::Statement::ExpressionStatement(v) => {
                n::Stmt::ExpressionStatement(self.write_expression_statement(v)?)
            }
            b::Statement::EmptyStatement(v) => {
                n::Stmt::EmptyStatement(self.write_empty_statement(v)?)
            }
            b::Statement::DebuggerStatement(v) => {
                n::Stmt::DebuggerStatement(self.write_debugger_statement(v)?)
            }
            b::Statement::WithStatement(v) => n::Stmt::WithStatement(self.write_with_statement(v)?),
            b::Statement::ImportDeclaration(v) => {
                n::Stmt::ImportDeclaration(self.write_import_declaration(v)?)
            }
            b::Statement::ExportDefaultDeclaration(v) => {
                n::Stmt::ExportDefaultDeclaration(self.write_export_default_declaration(v)?)
            }
            b::Statement::ExportAllDeclaration(v) => {
                n::Stmt::ExportAllDeclaration(self.write_export_all_declaration(v)?)
            }
            b::Statement::VariableDeclaration(_)
            | b::Statement::FunctionDeclaration(_)
            | b::Statement::ClassDeclaration(_)
            | b::Statement::ExportNamedDeclaration(_)
            | b::Statement::TSTypeAliasDeclaration(_)
            | b::Statement::TSInterfaceDeclaration(_)
            | b::Statement::TSEnumDeclaration(_)
            | b::Statement::TSModuleDeclaration(_)
            | b::Statement::TSDeclareFunction(_)
            | b::Statement::Unknown(_) => self.write_declaration_statement(v)?,
            _ => return Err("invalid declaration"),
        })
    }

    fn write_declaration_statement(&mut self, v: &b::Statement) -> Result<n::Stmt> {
        let id = match v {
            b::Statement::FunctionDeclaration(d) => self.write_function_declaration(d)?.node_id(),
            b::Statement::ClassDeclaration(d) => self.write_class_declaration(d)?.node_id(),
            b::Statement::VariableDeclaration(d) => self.write_variable_declaration(d)?.node_id(),
            b::Statement::ExportNamedDeclaration(d) => {
                self.write_export_named_declaration(d)?.node_id()
            }
            b::Statement::TSTypeAliasDeclaration(d) => {
                self.write_ts_type_alias_declaration(d)?.node_id()
            }
            b::Statement::TSInterfaceDeclaration(d) => {
                self.write_ts_interface_declaration(d)?.node_id()
            }
            b::Statement::TSEnumDeclaration(d) => self.write_ts_enum_declaration(d)?.node_id(),
            b::Statement::TSModuleDeclaration(d) => self.write_ts_module_declaration(d)?.node_id(),
            b::Statement::TSDeclareFunction(d) => self.write_ts_function(d)?.node_id(),
            b::Statement::Unknown(d) => self
                .original(d.base())
                .ok_or("unknown compiler statement")?
                .node_id(),
            _ => return Err("invalid declaration"),
        };
        checked_stmt(id, self)
    }

    fn write_decl(&mut self, v: &b::Declaration) -> Result<n::Decl> {
        Ok(match v {
            b::Declaration::FunctionDeclaration(d) => {
                n::Decl::Function(self.write_function_declaration(d)?)
            }
            b::Declaration::ClassDeclaration(d) => n::Decl::Class(self.write_class_declaration(d)?),
            b::Declaration::VariableDeclaration(d) => {
                n::Decl::VariableDeclaration(self.write_variable_declaration(d)?)
            }
            b::Declaration::TSTypeAliasDeclaration(d) => {
                n::Decl::TsTypeAliasDeclaration(self.write_ts_type_alias_declaration(d)?)
            }
            b::Declaration::TSInterfaceDeclaration(d) => {
                n::Decl::TsInterfaceDeclaration(self.write_ts_interface_declaration(d)?)
            }
            b::Declaration::TSEnumDeclaration(d) => {
                n::Decl::TsEnumDeclaration(self.write_ts_enum_declaration(d)?)
            }
            b::Declaration::TSModuleDeclaration(d) => {
                n::Decl::TsModuleDeclaration(self.write_ts_module_declaration(d)?)
            }
            b::Declaration::TSDeclareFunction(d) => n::Decl::TsFunction(self.write_ts_function(d)?),
            _ => return Err("unsupported compiler node"),
        })
    }

    fn write_binding_pattern(&mut self, v: &b::PatternLike) -> Result<n::BindingPattern> {
        self.write_pattern(v, false)
    }

    fn write_assignment_target(&mut self, v: &b::PatternLike) -> Result<n::AssignmentTarget> {
        let p = self.write_pattern(v, true)?;
        checked_assignment_target(p.node_id(), self)
    }

    fn write_pattern(&mut self, v: &b::PatternLike, assignment: bool) -> Result<n::BindingPattern> {
        use b::PatternLike as P;
        let id = match v {
            P::Identifier(i) if assignment => self.write_identifier_reference(i)?.node_id(),
            P::Identifier(i) => self.write_binding_identifier(i)?.node_id(),
            P::MemberExpression(i) => self.write_member_expression(i)?.node_id(),
            P::TSAsExpression(i) => self.write_ts_as_expression(i)?.node_id(),
            P::TSNonNullExpression(i) => self.write_ts_non_null_expression(i)?.node_id(),
            P::TSTypeAssertion(i) => self.write_ts_type_assertion(i)?.node_id(),
            P::TSSatisfiesExpression(i) => self.write_ts_satisfies_expression(i)?.node_id(),
            P::ObjectPattern(i) => self.write_object_pattern_inner(i, assignment)?.node_id(),
            P::ArrayPattern(i) => self.write_array_pattern_inner(i, assignment)?.node_id(),
            P::AssignmentPattern(i) => {
                let left = self.write_pattern(&i.left, assignment)?;
                let right = self.write_expr(&i.right)?;
                self.ast
                    .assignment_pattern(span(&i.base), left, right)
                    .node_id()
            }
            P::RestElement(i) => self.write_rest_element(i, assignment)?.node_id(),
            _ => return Err("Flow pattern in compiler output"),
        };
        checked_binding_pattern(id, self)
    }

    fn write_rest_element(&mut self, v: &b::RestElement, a: bool) -> Result<n::BindingRestElement> {
        let arg = self.write_pattern(&v.argument, a)?;
        Ok(self.ast.binding_rest_element(span(&v.base), arg))
    }

    fn write_array_pattern_inner(
        &mut self,
        v: &b::ArrayPattern,
        a: bool,
    ) -> Result<n::ArrayPattern> {
        let mut items = Vec::new();
        let mut rest = None;
        for e in &v.elements {
            if let Some(b::PatternLike::RestElement(r)) = e {
                rest = Some(self.write_rest_element(r, a)?)
            } else {
                items.push(e.as_ref().map(|p| self.write_pattern(p, a)).transpose()?);
            }
        }
        let items = self.ast.add_sub_range(items);
        Ok(self.ast.array_pattern(span(&v.base), items, rest))
    }

    fn write_object_pattern_inner(
        &mut self,
        v: &b::ObjectPattern,
        a: bool,
    ) -> Result<n::ObjectPattern> {
        let mut props = Vec::new();
        let mut rest = None;
        for item in &v.properties {
            match item {
                b::ObjectPatternProperty::ObjectProperty(p) => {
                    let key = self.property_key(&p.key, p.computed)?;
                    let value = self.write_pattern(&p.value, a)?;
                    props.push(self.ast.binding_property(
                        span(&p.base),
                        key,
                        value,
                        p.shorthand,
                        p.computed,
                    ));
                }
                b::ObjectPatternProperty::RestElement(r) => {
                    rest = Some(self.write_rest_element(r, a)?)
                }
            }
        }
        let props = self.ast.add_sub_range(props);
        Ok(self.ast.object_pattern(span(&v.base), props, rest))
    }

    fn annotation(&mut self, p: &b::PatternLike) -> Result<Option<n::TsTypeAnnotation>> {
        let t = match p {
            b::PatternLike::Identifier(i) => &i.type_annotation,
            b::PatternLike::ObjectPattern(i) => &i.type_annotation,
            b::PatternLike::ArrayPattern(i) => &i.type_annotation,
            _ => return Ok(None),
        };
        t.as_ref()
            .map(|t| self.write_ts_type_annotation(t))
            .transpose()
    }

    fn write_params(
        &mut self,
        v: &[b::PatternLike],
        kind: n::FormalParameterKind,
    ) -> Result<n::FormalParameters> {
        let mut items = Vec::new();
        let mut rest = None;
        for p in v {
            let (p, init) = if let b::PatternLike::AssignmentPattern(a) = p {
                (&*a.left, Some(self.write_expr(&a.right)?))
            } else {
                (p, None)
            };
            if let b::PatternLike::RestElement(r) = p {
                let binding = self.write_pattern(&r.argument, false)?;
                let pat = checked_formal_parameter_pattern(binding.node_id(), self)?;
                let ty = r
                    .type_annotation
                    .as_ref()
                    .map(|t| self.write_ts_type_annotation(t))
                    .transpose()?;
                rest = Some(self.ast.formal_parameter_rest(
                    span(&r.base),
                    n::SubRange::empty(),
                    pat,
                    ty,
                ));
            } else {
                let binding = self.write_pattern(p, false)?;
                let pat = checked_formal_parameter_pattern(binding.node_id(), self)?;
                let ty = self.annotation(p)?;
                let optional =
                    matches!(p, b::PatternLike::Identifier(i) if i.optional == Some(true));
                items.push(n::FormalParameterItem::FormalParameter(
                    self.ast.formal_parameter(
                        pat.span(self.ast),
                        n::SubRange::empty(),
                        pat,
                        ty,
                        init,
                        optional,
                    ),
                ));
            }
        }
        let items = self.ast.add_sub_range(items);
        Ok(self.ast.formal_parameters(n::DUMMY_SP, items, rest, kind))
    }

    fn write_module_export_name(&mut self, v: &b::ModuleExportName) -> Result<n::ModuleExportName> {
        Ok(match v {
            b::ModuleExportName::Identifier(i) => {
                n::ModuleExportName::IdentifierName(self.write_identifier_name(i)?)
            }
            b::ModuleExportName::StringLiteral(s) => {
                n::ModuleExportName::StringLiteral(self.write_string_literal(s)?)
            }
        })
    }

    fn write_import_kind(&mut self, v: &Option<b::ImportKind>) -> Result<n::ImportOrExportKind> {
        Ok(if matches!(v, Some(b::ImportKind::Type)) {
            n::ImportOrExportKind::Type
        } else {
            n::ImportOrExportKind::Value
        })
    }

    fn write_export_kind(&mut self, v: &Option<b::ExportKind>) -> Result<n::ImportOrExportKind> {
        Ok(if matches!(v, Some(b::ExportKind::Type)) {
            n::ImportOrExportKind::Type
        } else {
            n::ImportOrExportKind::Value
        })
    }

    fn write_import_specifier_data(
        &mut self,
        v: &b::ImportSpecifierData,
    ) -> Result<n::ImportSpecifier> {
        let imported = self.write_module_export_name(&v.imported)?;
        let local = self.write_binding_identifier(&v.local)?;
        let import_kind = self.write_import_kind(&v.import_kind)?;
        Ok(self
            .ast
            .import_specifier(span(&v.base), imported, local, import_kind))
    }

    fn write_import_default_specifier(
        &mut self,
        v: &b::ImportDefaultSpecifierData,
    ) -> Result<n::ImportDefaultSpecifier> {
        let local = self.write_binding_identifier(&v.local)?;
        Ok(self.ast.import_default_specifier(span(&v.base), local))
    }

    fn write_import_namespace_specifier(
        &mut self,
        v: &b::ImportNamespaceSpecifierData,
    ) -> Result<n::ImportNamespaceSpecifier> {
        let local = self.write_binding_identifier(&v.local)?;
        Ok(self.ast.import_namespace_specifier(span(&v.base), local))
    }

    fn write_import_specifier(
        &mut self,
        v: &b::ImportSpecifier,
    ) -> Result<n::ImportDeclarationSpecifier> {
        Ok(match v {
            b::ImportSpecifier::ImportSpecifier(s) => {
                n::ImportDeclarationSpecifier::ImportSpecifier(self.write_import_specifier_data(s)?)
            }
            b::ImportSpecifier::ImportDefaultSpecifier(s) => {
                n::ImportDeclarationSpecifier::ImportDefaultSpecifier(
                    self.write_import_default_specifier(s)?,
                )
            }
            b::ImportSpecifier::ImportNamespaceSpecifier(s) => {
                n::ImportDeclarationSpecifier::ImportNamespaceSpecifier(
                    self.write_import_namespace_specifier(s)?,
                )
            }
        })
    }

    fn write_export_specifier_data(
        &mut self,
        v: &b::ExportSpecifierData,
    ) -> Result<n::ExportSpecifier> {
        let local = self.write_module_export_name(&v.local)?;
        let exported = self.write_module_export_name(&v.exported)?;
        let export_kind = self.write_export_kind(&v.export_kind)?;
        Ok(self
            .ast
            .export_specifier(span(&v.base), local, exported, export_kind))
    }

    fn write_export_specifier(&mut self, v: &b::ExportSpecifier) -> Result<n::ExportSpecifier> {
        match v {
            b::ExportSpecifier::ExportSpecifier(s) => self.write_export_specifier_data(s),
            _ => Err("unexpected export specifier"),
        }
    }

    fn write_import_declaration(
        &mut self,
        v: &b::ImportDeclaration,
    ) -> Result<n::ImportDeclaration> {
        let spec = self.write_import_specifier_list(&v.specifiers)?;
        let src = self.write_string_literal(&v.source)?;
        let kind = self.write_import_kind(&v.import_kind)?;
        let (attrs, phase) = match self.original(&v.base) {
            Some(n::NodeKindData::ImportDeclaration(d)) => {
                (d.attributes(self.ast), d.phase(self.ast))
            }
            _ => (n::SubRange::empty(), None),
        };
        Ok(self
            .ast
            .import_declaration(span(&v.base), spec, src, attrs, phase, kind))
    }

    fn write_export_named_declaration(
        &mut self,
        v: &b::ExportNamedDeclaration,
    ) -> Result<n::ExportNamedDeclaration> {
        let decl = v
            .declaration
            .as_deref()
            .map(|d| self.write_decl(d))
            .transpose()?;
        let spec = self.write_export_specifier_list(&v.specifiers)?;
        let src = v
            .source
            .as_ref()
            .map(|s| self.write_string_literal(s))
            .transpose()?;
        let kind = self.write_export_kind(&v.export_kind)?;
        let attrs = match self.original(&v.base) {
            Some(n::NodeKindData::ExportNamedDeclaration(d)) => d.attributes(self.ast),
            _ => n::SubRange::empty(),
        };
        Ok(self
            .ast
            .export_named_declaration(span(&v.base), decl, spec, src, attrs, kind))
    }

    fn write_export_all_declaration(
        &mut self,
        v: &b::ExportAllDeclaration,
    ) -> Result<n::ExportAllDeclaration> {
        match self.original(&v.base) {
            Some(n::NodeKindData::ExportAllDeclaration(d)) => Ok(d),
            _ => Err("missing source export"),
        }
    }

    fn write_export_default_declaration_kind(
        &mut self,
        v: &b::ExportDefaultDecl,
    ) -> Result<n::ExportDefaultDeclarationKind> {
        Ok(match v {
            b::ExportDefaultDecl::FunctionDeclaration(d) => {
                n::ExportDefaultDeclarationKind::Function(self.write_function_declaration(d)?)
            }
            b::ExportDefaultDecl::ClassDeclaration(d) => {
                n::ExportDefaultDeclarationKind::Class(self.write_class_declaration(d)?)
            }
            b::ExportDefaultDecl::Expression(e) => {
                n::ExportDefaultDeclarationKind::Expr(self.write_expr(e)?)
            }
            _ => return Err("unsupported compiler node"),
        })
    }

    fn write_export_default_declaration(
        &mut self,
        v: &b::ExportDefaultDeclaration,
    ) -> Result<n::ExportDefaultDeclaration> {
        if let Some(n::NodeKindData::ExportDefaultDeclaration(old)) = self.original(&v.base)
            && matches!(
                self.ast
                    .export_default_declaration_kind_data(old.declaration(self.ast)),
                n::ExportDefaultDeclarationKindData::TsInterfaceDeclaration(_)
                    | n::ExportDefaultDeclarationKindData::TsFunction(_)
            )
        {
            return Ok(old);
        }
        let decl = self.write_export_default_declaration_kind(&v.declaration)?;
        Ok(self.ast.export_default_declaration(span(&v.base), decl))
    }

    fn write_jsx_element(&mut self, v: &b::JSXElement) -> Result<n::JsxElement> {
        let opening_element = self.write_jsx_opening_element(&v.opening_element)?;
        let children = self.write_jsx_child_list(&v.children)?;
        let closing_element = v
            .closing_element
            .as_ref()
            .map(|c| self.write_jsx_closing_element(c))
            .transpose()?;
        Ok(self
            .ast
            .jsx_element(span(&v.base), opening_element, children, closing_element))
    }

    fn write_jsx_opening_element(
        &mut self,
        v: &b::JSXOpeningElement,
    ) -> Result<n::JsxOpeningElement> {
        let name = self.write_jsx_element_name(&v.name)?;
        let attrs = self.write_jsx_attribute_item_list(&v.attributes)?;
        let ty = match self.typed_node(&v.base, n::NodeKind::JsxOpeningElement) {
            Some(n::NodeKindData::JsxOpeningElement(n)) => n.type_arguments(self.ast),
            _ => v
                .type_parameters
                .as_ref()
                .map(|t| self.write_ts_type_parameter_instantiation(t))
                .transpose()?,
        };
        Ok(self
            .ast
            .jsx_opening_element(span(&v.base), name, ty, attrs, v.self_closing))
    }

    fn write_jsx_closing_element(
        &mut self,
        v: &b::JSXClosingElement,
    ) -> Result<n::JsxClosingElement> {
        let name = self.write_jsx_element_name(&v.name)?;
        Ok(self.ast.jsx_closing_element(span(&v.base), name))
    }

    fn write_jsx_fragment(&mut self, v: &b::JSXFragment) -> Result<n::JsxFragment> {
        let opening_fragment = self.write_jsx_opening_fragment(&v.opening_fragment)?;
        let children = self.write_jsx_child_list(&v.children)?;
        let closing_fragment = self.write_jsx_closing_fragment(&v.closing_fragment)?;
        Ok(self
            .ast
            .jsx_fragment(span(&v.base), opening_fragment, children, closing_fragment))
    }

    fn write_jsx_opening_fragment(
        &mut self,
        v: &b::JSXOpeningFragment,
    ) -> Result<n::JsxOpeningFragment> {
        Ok(self.ast.jsx_opening_fragment(span(&v.base)))
    }

    fn write_jsx_closing_fragment(
        &mut self,
        v: &b::JSXClosingFragment,
    ) -> Result<n::JsxClosingFragment> {
        Ok(self.ast.jsx_closing_fragment(span(&v.base)))
    }

    fn write_jsx_identifier(&mut self, v: &b::JSXIdentifier) -> Result<n::JsxIdentifier> {
        let name = self.ast.add_utf8(&v.name);
        Ok(self.ast.jsx_identifier(span(&v.base), name))
    }

    fn write_jsx_member_expression(
        &mut self,
        v: &b::JSXMemberExpression,
    ) -> Result<n::JsxMemberExpression> {
        let object = self.write_jsx_member_expression_object(&v.object)?;
        let property = self.write_jsx_identifier(&v.property)?;
        Ok(self
            .ast
            .jsx_member_expression(span(&v.base), object, property))
    }

    fn write_jsx_namespaced_name(
        &mut self,
        v: &b::JSXNamespacedName,
    ) -> Result<n::JsxNamespacedName> {
        let namespace = self.write_jsx_identifier(&v.namespace)?;
        let name = self.write_jsx_identifier(&v.name)?;
        Ok(self.ast.jsx_namespaced_name(span(&v.base), namespace, name))
    }

    fn write_jsx_attribute(&mut self, v: &b::JSXAttribute) -> Result<n::JsxAttribute> {
        let name = self.write_jsx_attribute_name(&v.name)?;
        let value = v
            .value
            .as_ref()
            .map(|v| self.write_jsx_attribute_value(v))
            .transpose()?;
        Ok(self.ast.jsx_attribute(span(&v.base), name, value))
    }

    fn write_jsx_spread_attribute(
        &mut self,
        v: &b::JSXSpreadAttribute,
    ) -> Result<n::JsxSpreadAttribute> {
        let argument = self.write_expr(&v.argument)?;
        Ok(self.ast.jsx_spread_attribute(span(&v.base), argument))
    }

    fn write_jsx_expression_container(
        &mut self,
        v: &b::JSXExpressionContainer,
    ) -> Result<n::JsxExpressionContainer> {
        let expression = self.write_jsx_expression(&v.expression)?;
        Ok(self.ast.jsx_expression_container(span(&v.base), expression))
    }

    fn write_jsx_empty_expression(
        &mut self,
        v: &b::JSXEmptyExpression,
    ) -> Result<n::JsxEmptyExpression> {
        Ok(self.ast.jsx_empty_expression(span(&v.base)))
    }

    fn write_jsx_spread_child(&mut self, v: &b::JSXSpreadChild) -> Result<n::JsxSpreadChild> {
        let expression = self.write_expr(&v.expression)?;
        Ok(self.ast.jsx_spread_child(span(&v.base), expression))
    }

    fn write_jsx_element_name(&mut self, v: &b::JSXElementName) -> Result<n::JsxElementName> {
        Ok(match v {
            b::JSXElementName::JSXIdentifier(i) => {
                n::JsxElementName::JsxIdentifier(self.write_jsx_identifier(i)?)
            }
            b::JSXElementName::JSXMemberExpression(m) => {
                n::JsxElementName::JsxMemberExpression(self.write_jsx_member_expression(m)?)
            }
            b::JSXElementName::JSXNamespacedName(n) => {
                n::JsxElementName::JsxNamespacedName(self.write_jsx_namespaced_name(n)?)
            }
        })
    }

    fn write_jsx_member_expression_object(
        &mut self,
        v: &b::JSXMemberExprObject,
    ) -> Result<n::JsxMemberExpressionObject> {
        Ok(match v {
            b::JSXMemberExprObject::JSXIdentifier(i) => {
                n::JsxMemberExpressionObject::JsxIdentifier(self.write_jsx_identifier(i)?)
            }
            b::JSXMemberExprObject::JSXMemberExpression(m) => {
                n::JsxMemberExpressionObject::JsxMemberExpression(
                    self.write_jsx_member_expression(m)?,
                )
            }
        })
    }

    fn write_jsx_attribute_item(&mut self, v: &b::JSXAttributeItem) -> Result<n::JsxAttributeItem> {
        Ok(match v {
            b::JSXAttributeItem::JSXAttribute(a) => {
                n::JsxAttributeItem::JsxAttribute(self.write_jsx_attribute(a)?)
            }
            b::JSXAttributeItem::JSXSpreadAttribute(a) => {
                n::JsxAttributeItem::JsxSpreadAttribute(self.write_jsx_spread_attribute(a)?)
            }
        })
    }

    fn write_jsx_attribute_name(&mut self, v: &b::JSXAttributeName) -> Result<n::JsxAttributeName> {
        Ok(match v {
            b::JSXAttributeName::JSXIdentifier(i) => {
                n::JsxAttributeName::JsxIdentifier(self.write_jsx_identifier(i)?)
            }
            b::JSXAttributeName::JSXNamespacedName(n) => {
                n::JsxAttributeName::JsxNamespacedName(self.write_jsx_namespaced_name(n)?)
            }
        })
    }

    fn write_jsx_attribute_value(
        &mut self,
        v: &b::JSXAttributeValue,
    ) -> Result<n::JsxAttributeValue> {
        Ok(match v {
            b::JSXAttributeValue::StringLiteral(s) => self.write_attribute_string(s)?,
            b::JSXAttributeValue::JSXExpressionContainer(v) => {
                n::JsxAttributeValue::JsxExpressionContainer(
                    self.write_jsx_expression_container(v)?,
                )
            }
            b::JSXAttributeValue::JSXElement(v) => {
                n::JsxAttributeValue::JsxElement(self.write_jsx_element(v)?)
            }
            b::JSXAttributeValue::JSXFragment(v) => {
                n::JsxAttributeValue::JsxFragment(self.write_jsx_fragment(v)?)
            }
        })
    }

    fn write_attribute_string(&mut self, v: &b::StringLiteral) -> Result<n::JsxAttributeValue> {
        if let Some(n::NodeKindData::StringLiteral(old)) = self.original(&v.base) {
            return Ok(n::JsxAttributeValue::StringLiteral(old));
        }
        let literal = self.write_string_literal(v)?;
        // The compiler hands back decoded strings. The JSX transform treats a
        // quoted attribute as raw JSX and decodes entities again, so keep strings
        // containing `&` in an expression container.
        if self
            .ast
            .get_wtf8(literal.value(self.ast))
            .as_str()
            .is_some_and(|value| value.contains('&'))
        {
            let span = span(&v.base);
            let expression = n::JsxExpression::Expr(n::Expr::StringLiteral(literal));
            return Ok(n::JsxAttributeValue::JsxExpressionContainer(
                self.ast.jsx_expression_container(span, expression),
            ));
        }
        Ok(n::JsxAttributeValue::StringLiteral(literal))
    }

    fn write_jsx_expression(
        &mut self,
        v: &b::JSXExpressionContainerExpr,
    ) -> Result<n::JsxExpression> {
        Ok(match v {
            b::JSXExpressionContainerExpr::Expression(e) => {
                n::JsxExpression::Expr(self.write_expr(e)?)
            }
            b::JSXExpressionContainerExpr::JSXEmptyExpression(e) => {
                n::JsxExpression::JsxEmptyExpression(self.write_jsx_empty_expression(e)?)
            }
        })
    }

    fn write_jsx_text(&mut self, v: &b::JSXText) -> Result<n::JsxText> {
        let s = span(&v.base);
        let raw = self.ast.source().get(s.start as usize..s.end as usize);
        let text = if let Some(raw) = raw
            && decoded(raw, None) == v.value
        {
            self.ast.add_utf8(raw)
        } else {
            let escaped = v
                .value
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('{', "&#123;")
                .replace('}', "&#125;");
            self.ast.add_utf8(&escaped)
        };
        Ok(self.ast.jsx_text(s, text))
    }

    fn spread_span(&self, base: &BaseNode) -> Option<n::Span> {
        let span = span(base);
        if span.is_dummy() {
            None
        } else {
            self.spread_children.get(&(span.start, span.end)).copied()
        }
    }

    fn write_jsx_child(&mut self, v: &b::JSXChild) -> Result<n::JsxChild> {
        match v {
            b::JSXChild::JSXElement(v) => {
                if let Some(child_span) = self.spread_span(&v.base) {
                    let expression = self.write_expr(&b::Expression::JSXElement(v.clone()))?;
                    return Ok(n::JsxChild::JsxSpreadChild(
                        self.ast.jsx_spread_child(child_span, expression),
                    ));
                }
                Ok(n::JsxChild::JsxElement(self.write_jsx_element(v)?))
            }
            b::JSXChild::JSXFragment(v) => {
                if let Some(child_span) = self.spread_span(&v.base) {
                    let expression = self.write_expr(&b::Expression::JSXFragment(v.clone()))?;
                    return Ok(n::JsxChild::JsxSpreadChild(
                        self.ast.jsx_spread_child(child_span, expression),
                    ));
                }
                Ok(n::JsxChild::JsxFragment(self.write_jsx_fragment(v)?))
            }
            b::JSXChild::JSXExpressionContainer(v) => {
                if let Some(n::NodeKindData::JsxText(old)) = self.original(&v.base) {
                    let s = old.span(self.ast);
                    let raw = self.ast.source().get(s.start as usize..s.end as usize);
                    let value = decoded(self.ast.get_utf8(old.value(self.ast)), raw).into_owned();
                    let base = self.base(old);
                    let text = b::JSXText { base, value };
                    return Ok(n::JsxChild::JsxText(self.write_jsx_text(&text)?));
                }
                if let Some(child_span) = self.spread_span(&v.base)
                    && let b::JSXExpressionContainerExpr::Expression(expr) = &v.expression
                {
                    let expression = self.write_expr(expr)?;
                    return Ok(n::JsxChild::JsxSpreadChild(
                        self.ast.jsx_spread_child(child_span, expression),
                    ));
                }
                Ok(n::JsxChild::JsxExpressionContainer(
                    self.write_jsx_expression_container(v)?,
                ))
            }
            b::JSXChild::JSXSpreadChild(v) => {
                Ok(n::JsxChild::JsxSpreadChild(self.write_jsx_spread_child(v)?))
            }
            b::JSXChild::JSXText(v) => Ok(n::JsxChild::JsxText(self.write_jsx_text(v)?)),
        }
    }

    fn write_ts_type(&mut self, v: &b::RawNode) -> Result<n::TsType> {
        checked_ts_type(raw_id(v, self)?, self)
    }

    fn write_ts_type_annotation(&mut self, v: &b::RawNode) -> Result<n::TsTypeAnnotation> {
        let id = raw_id(v, self)?;
        match self.ast.kind_data(id) {
            n::NodeKindData::TsTypeAnnotation(node) => Ok(node),
            _ => Err("unexpected type metadata"),
        }
    }

    fn write_ts_type_parameter_instantiation(
        &mut self,
        v: &b::RawNode,
    ) -> Result<n::TsTypeParameterInstantiation> {
        let id = raw_id(v, self)?;
        match self.ast.kind_data(id) {
            n::NodeKindData::TsTypeParameterInstantiation(node) => Ok(node),
            _ => Err("unexpected type metadata"),
        }
    }

    fn write_ts_type_parameter_declaration(
        &mut self,
        v: &b::RawNode,
    ) -> Result<n::TsTypeParameterDeclaration> {
        let id = raw_id(v, self)?;
        match self.ast.kind_data(id) {
            n::NodeKindData::TsTypeParameterDeclaration(node) => Ok(node),
            _ => Err("unexpected type metadata"),
        }
    }

    fn write_ts_type_alias_declaration(
        &mut self,
        v: &b::TSTypeAliasDeclaration,
    ) -> Result<n::TsTypeAliasDeclaration> {
        match self.original(&v.base) {
            Some(n::NodeKindData::TsTypeAliasDeclaration(node)) => Ok(node),
            _ => Err("missing original declaration"),
        }
    }

    fn write_ts_interface_declaration(
        &mut self,
        v: &b::TSInterfaceDeclaration,
    ) -> Result<n::TsInterfaceDeclaration> {
        match self.original(&v.base) {
            Some(n::NodeKindData::TsInterfaceDeclaration(node)) => Ok(node),
            _ => Err("missing original declaration"),
        }
    }

    fn write_ts_enum_declaration(
        &mut self,
        v: &b::TSEnumDeclaration,
    ) -> Result<n::TsEnumDeclaration> {
        match self.original(&v.base) {
            Some(n::NodeKindData::TsEnumDeclaration(node)) => Ok(node),
            _ => Err("missing original declaration"),
        }
    }

    fn write_ts_module_declaration(
        &mut self,
        v: &b::TSModuleDeclaration,
    ) -> Result<n::TsModuleDeclaration> {
        match self.original(&v.base) {
            Some(n::NodeKindData::TsModuleDeclaration(node)) => Ok(node),
            _ => Err("missing original declaration"),
        }
    }

    fn write_ts_function(&mut self, v: &b::TSDeclareFunction) -> Result<n::TsFunction> {
        match self.original(&v.base) {
            Some(n::NodeKindData::TsFunction(node)) => Ok(node),
            _ => Err("missing original declaration"),
        }
    }

    fn write_class_expression(&mut self, v: &b::ClassExpression) -> Result<n::Class> {
        match self.original(&v.base) {
            Some(n::NodeKindData::Class(node)) => Ok(node),
            _ => Err("missing original declaration"),
        }
    }

    fn write_class_declaration(&mut self, v: &b::ClassDeclaration) -> Result<n::Class> {
        match self.original(&v.base) {
            Some(n::NodeKindData::Class(node)) => Ok(node),
            _ => Err("missing original declaration"),
        }
    }
}

// The compiler can replace a destructured parameter with a temporary identifier.
// Parameter types and decorators still belong to that positional parameter.
fn restore_params(old: n::FormalParameters, new: n::FormalParameters, ast: &mut n::Ast) {
    for (old, new) in old.items(ast).iter().zip(new.items(ast).iter()) {
        let (
            n::FormalParameterItemData::FormalParameter(old),
            n::FormalParameterItemData::FormalParameter(new),
        ) = (
            ast.formal_parameter_item_data(ast.get_node_in_sub_range(old)),
            ast.formal_parameter_item_data(ast.get_node_in_sub_range(new)),
        )
        else {
            continue;
        };
        new.set_type_annotation(ast, old.type_annotation(ast));
        new.set_decorators(ast, old.decorators(ast));
        new.set_optional(ast, old.optional(ast));
    }
    if let (Some(old), Some(new)) = (old.rest(ast), new.rest(ast)) {
        new.set_type_annotation(ast, old.type_annotation(ast));
        new.set_decorators(ast, old.decorators(ast));
    }
}

fn raw_id(v: &b::RawNode, c: &Context) -> Result<n::NodeId> {
    v.parse_value()["_nodeId"]
        .as_u64()
        .filter(|&id| id < c.input_nodes as u64)
        .map(|id| n::NodeId::from_raw(id as u32))
        .ok_or("missing original type node")
}

fn write_binary_operator(op: &b::BinaryOperator) -> Result<n::BinaryOperator> {
    use b::BinaryOperator as B;
    use n::BinaryOperator as N;
    Ok(match op {
        B::Add => N::Add,
        B::Sub => N::Subtract,
        B::Mul => N::Multiply,
        B::Div => N::Divide,
        B::Rem => N::Modulo,
        B::Exp => N::Exponent,
        B::Eq => N::Equal,
        B::StrictEq => N::StrictEqual,
        B::Neq => N::NotEqual,
        B::StrictNeq => N::StrictNotEqual,
        B::Lt => N::LessThan,
        B::Lte => N::LessThanOrEqual,
        B::Gt => N::GreaterThan,
        B::Gte => N::GreaterThanOrEqual,
        B::Shl => N::LeftShift,
        B::Shr => N::RightShift,
        B::UShr => N::UnsignedRightShift,
        B::BitOr => N::BitwiseOr,
        B::BitXor => N::BitwiseXor,
        B::BitAnd => N::BitwiseAnd,
        B::In => N::In,
        B::Instanceof => N::Instanceof,
        _ => return Err("invalid operator"),
    })
}

fn write_logical_operator(op: &b::LogicalOperator) -> Result<n::LogicalOperator> {
    use b::LogicalOperator as B;
    use n::LogicalOperator as N;
    Ok(match op {
        B::And => N::And,
        B::Or => N::Or,
        B::NullishCoalescing => N::NullishCoalescing,
    })
}

fn write_unary_operator(op: &b::UnaryOperator) -> Result<n::UnaryOperator> {
    use b::UnaryOperator as B;
    use n::UnaryOperator as N;
    Ok(match op {
        B::Neg => N::Negate,
        B::Plus => N::Positive,
        B::Not => N::LogicalNot,
        B::BitNot => N::BitwiseNot,
        B::TypeOf => N::Typeof,
        B::Void => N::Void,
        B::Delete => N::Delete,
        _ => return Err("invalid operator"),
    })
}

fn write_assignment_operator(op: &b::AssignmentOperator) -> Result<n::AssignmentOperator> {
    use b::AssignmentOperator as B;
    use n::AssignmentOperator as N;
    Ok(match op {
        B::Assign => N::Assign,
        B::AddAssign => N::AddAssign,
        B::SubAssign => N::SubtractAssign,
        B::MulAssign => N::MultiplyAssign,
        B::DivAssign => N::DivideAssign,
        B::RemAssign => N::ModuloAssign,
        B::ExpAssign => N::ExponentAssign,
        B::ShlAssign => N::LeftShiftAssign,
        B::ShrAssign => N::RightShiftAssign,
        B::UShrAssign => N::UnsignedRightShiftAssign,
        B::BitOrAssign => N::BitwiseOrAssign,
        B::BitXorAssign => N::BitwiseXorAssign,
        B::BitAndAssign => N::BitwiseAndAssign,
        B::OrAssign => N::LogicalOrAssign,
        B::AndAssign => N::LogicalAndAssign,
        B::NullishAssign => N::NullishAssign,
    })
}

fn write_update_operator(op: &b::UpdateOperator) -> Result<n::UpdateOperator> {
    Ok(match op {
        b::UpdateOperator::Increment => n::UpdateOperator::Increment,
        b::UpdateOperator::Decrement => n::UpdateOperator::Decrement,
    })
}

fn write_variable_kind(kind: &b::VariableDeclarationKind) -> Result<n::VariableKind> {
    Ok(match kind {
        b::VariableDeclarationKind::Var => n::VariableKind::Var,
        b::VariableDeclarationKind::Let => n::VariableKind::Let,
        b::VariableDeclarationKind::Const => n::VariableKind::Const,
        b::VariableDeclarationKind::Using => n::VariableKind::Using,
        b::VariableDeclarationKind::AwaitUsing => n::VariableKind::AwaitUsing,
    })
}
