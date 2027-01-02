use super::text;
use super::{Jsx, LoweringContext, build::*, runtime::RuntimeHelper};
use crate::{Feature, context::TransformCtx};
use swc_next_ecma_ast::{
    Argument, Ast, CommentKind, DUMMY_SP, Diagnostic, Expr, ExprData, GetSpan, JsxAttributeItem,
    JsxAttributeItemData, JsxAttributeNameData, JsxAttributeValueData, JsxChild, JsxChildData,
    JsxElement, JsxElementName, JsxElementNameData, JsxExpressionData, JsxFragment,
    JsxMemberExpression, JsxMemberExpressionObjectData, MethodDefinitionKind, NodeKindData,
    ObjectPropertyKind, PropertyKey, PropertyKind, Span, SubRange,
};

impl Jsx<'_> {
    pub(in crate::plugins::react) fn lower_expression(
        &mut self,
        expression: Expr,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Expr> {
        // Direct JSX children and attributes share this receiver. Expressions
        // in braces re-enter the driver with their own enclosing scopes.
        self.can_add_self =
            self.options.development && self.options.source_self && can_add_self(ctx);
        match ctx.ast.expr_data(expression) {
            ExprData::JsxElement(element) => Some(self.lower_element(element, ctx)),
            ExprData::JsxFragment(fragment) => Some(self.lower_fragment(fragment, ctx)),
            _ => None,
        }
    }

    fn lower_element(&mut self, element: JsxElement, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        let span = element.span(ctx.ast);
        let opening = element.opening_element(ctx.ast);
        let name = self.lower_element_name(opening.name(ctx.ast), ctx);
        let attributes = opening.attributes(ctx.ast);
        let children = element.children(ctx.ast);
        let automatic_fallback =
            !self.bindings.is_classic() && self.has_key_after_spread(attributes, ctx.ast);
        let context = LoweringContext {
            opening_end: opening.span(ctx.ast).end,
            automatic_fallback,
        };
        self.lower_jsx(span, Some(name), attributes, children, context, ctx)
    }

    fn lower_fragment(&mut self, fragment: JsxFragment, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        let span = fragment.span(ctx.ast);
        self.lower_jsx(
            span,
            None,
            SubRange::empty(),
            fragment.children(ctx.ast),
            LoweringContext {
                opening_end: span.start,
                automatic_fallback: false,
            },
            ctx,
        )
    }

    fn lower_jsx(
        &mut self,
        span: Span,
        name: Option<Expr>,
        attributes: SubRange<swc_next_ecma_ast::JsxAttributeItem>,
        children: SubRange<JsxChild>,
        context: LoweringContext,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let classic = self.bindings.is_classic() || context.automatic_fallback;
        let mut arguments = Vec::with_capacity(children.len() + 2);

        let mut properties = Vec::with_capacity(attributes.len() + 3);
        let mut key = None;
        let source_self = self.options.development && self.options.source_self;
        let inject_self = name.is_some()
            && source_self
            && (!classic || !has_attribute(attributes, "__self", ctx.ast));
        let inject_source = name.is_some()
            && source_self
            && (!classic || !has_attribute(attributes, "__source", ctx.ast));
        let direct_spread = classic && attributes.len() == 1 && !(inject_self || inject_source);
        let mut direct_props = None;
        let mut flattened_props_end = None;
        for attribute_id in attributes.iter() {
            let attribute = ctx.ast.get_node_in_sub_range(attribute_id);
            match ctx.ast.jsx_attribute_item_data(attribute) {
                JsxAttributeItemData::JsxAttribute(attribute) => {
                    let is_key = self.attribute_is_key(attribute.name(ctx.ast), ctx.ast);
                    // Babel 8 rejects shorthand `key` in both classic and automatic runtimes.
                    if is_key && attribute.value(ctx.ast).is_none() {
                        ctx.report(Diagnostic::error(
                            "Please provide an explicit key value. Using `key` as shorthand for `key={true}` is not allowed.",
                            attribute.name(ctx.ast).span(ctx.ast),
                        ));
                    }
                    if !classic && is_key {
                        key = Some(self.lower_attribute_value(attribute.value(ctx.ast), ctx));
                        continue;
                    }
                    let property_span = attribute.span(ctx.ast);
                    let property_key = self.lower_attribute_name(attribute.name(ctx.ast), ctx);
                    let value = self.lower_attribute_value(attribute.value(ctx.ast), ctx);
                    let shorthand = is_shorthand_property(property_key, value, ctx.ast);
                    properties.push(ObjectPropertyKind::ObjectProperty(ctx.ast.object_property(
                        property_span,
                        property_key,
                        value,
                        PropertyKind::Init,
                        false,
                        shorthand,
                        false,
                    )));
                }
                JsxAttributeItemData::JsxSpreadAttribute(spread) => {
                    let argument = spread.argument(ctx.ast);
                    if direct_spread && !has_proto_property(argument, ctx.ast) {
                        direct_props = Some(argument);
                    } else if let ExprData::ObjectExpression(object) = ctx.ast.expr_data(argument)
                        && !has_proto_property(argument, ctx.ast)
                        && !has_accessor_property(object, ctx.ast)
                    {
                        if attributes.len() == 1 {
                            flattened_props_end = Some(argument.span(ctx.ast).end);
                        }
                        for property_id in object.properties(ctx.ast).iter() {
                            properties.push(ctx.ast.get_node_in_sub_range(property_id));
                        }
                    } else {
                        ctx.activate(Feature::ObjectRestSpread);
                        properties.push(ObjectPropertyKind::SpreadElement(
                            ctx.ast.spread_element(spread.span(ctx.ast), argument),
                        ));
                    }
                }
            }
        }
        // Automatic runtime includes children in the props object.
        let properties_end = if classic {
            context.opening_end
        } else {
            span.end
        };
        let attributes_span = Span::new(span.start, properties_end);
        let mut properties_span = properties.first().map_or(attributes_span, |property| {
            let property_start = property.span(ctx.ast).start;
            let start = if ctx.ast.comments().is_empty() {
                property_start
            } else {
                leading_property_comment_start(ctx.ast, span.start, property_start)
            };
            Span::new(start, properties_end)
        });
        if let Some(end) = flattened_props_end {
            properties_span.end = end;
        }

        if classic {
            if inject_self && self.can_add_self {
                let value = ctx.ast.expr_this_expression(DUMMY_SP);
                properties.push(object_property(ctx.ast, "__self", value, DUMMY_SP));
            }
            if inject_source {
                let source = self.source_object(span.start, ctx);
                properties.push(object_property(ctx.ast, "__source", source, DUMMY_SP));
            }
        }

        if classic {
            let props = if let Some(props) = direct_props {
                props
            } else if properties.is_empty() {
                ctx.ast.expr_null_literal(DUMMY_SP)
            } else {
                let properties = ctx.ast.add_sub_range(properties);
                ctx.ast.expr_object_expression(properties_span, properties)
            };
            arguments.push(Argument::Expr(props));
            for child_id in children.iter() {
                let child = ctx.ast.get_node_in_sub_range(child_id);
                if let Some(argument) = self.lower_child(child, ctx) {
                    arguments.push(argument);
                }
            }
            let callee = self.runtime_helper(RuntimeHelper::CreateElement, ctx);
            let name = name.unwrap_or_else(|| self.runtime_helper(RuntimeHelper::Fragment, ctx));
            arguments.insert(0, Argument::Expr(name));
            return call(ctx.ast, span, callee, arguments, self.pure);
        }

        let mut lowered_children = Vec::with_capacity(children.len());
        for child_id in children.iter() {
            let child = ctx.ast.get_node_in_sub_range(child_id);
            if let Some(child) = self.lower_child(child, ctx) {
                lowered_children.push(Some(child));
            }
        }
        let child_count = lowered_children.len();
        let single_expression = match lowered_children.as_slice() {
            [Some(child)] => child.as_expr(ctx.ast),
            _ => None,
        };
        // A single spread child also requires an array and the `jsxs` helper.
        let use_jsxs = child_count != 0 && single_expression.is_none();
        if child_count != 0 {
            let value = single_expression.unwrap_or_else(|| {
                let elements = ctx.ast.add_sub_range(lowered_children);
                ctx.ast.expr_array_expression(span, elements)
            });
            properties.push(object_property(ctx.ast, "children", value, DUMMY_SP));
        }
        let properties = ctx.ast.add_sub_range(properties);
        let props = ctx.ast.expr_object_expression(properties_span, properties);
        arguments.push(Argument::Expr(props));
        if self.options.development {
            let key = key.unwrap_or_else(|| void_zero(ctx.ast));
            arguments.push(Argument::Expr(key));
            arguments.push(Argument::Expr(
                ctx.ast.expr_boolean_literal(DUMMY_SP, use_jsxs),
            ));
            if inject_source {
                let source = self.source_object(span.start, ctx);
                arguments.push(Argument::Expr(source));
            }
            if inject_self && self.can_add_self {
                if !inject_source {
                    arguments.push(Argument::Expr(void_zero(ctx.ast)));
                }
                arguments.push(Argument::Expr(ctx.ast.expr_this_expression(DUMMY_SP)));
            }
        } else if let Some(key) = key {
            arguments.push(Argument::Expr(key));
        }
        let helper = if self.options.development {
            RuntimeHelper::JsxDev
        } else if use_jsxs {
            RuntimeHelper::Jsxs
        } else {
            RuntimeHelper::Jsx
        };
        let name = name.unwrap_or_else(|| self.runtime_helper(RuntimeHelper::Fragment, ctx));
        let callee = self.runtime_helper(helper, ctx);
        arguments.insert(0, Argument::Expr(name));
        call(ctx.ast, span, callee, arguments, self.pure)
    }

    fn lower_element_name(&mut self, name: JsxElementName, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        match ctx.ast.jsx_element_name_data(name) {
            JsxElementNameData::JsxIdentifier(identifier) => {
                let text = ctx.ast.get_utf8(identifier.name(ctx.ast));
                if text == "this" {
                    ctx.ast.expr_this_expression(identifier.span(ctx.ast))
                } else if text.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                    || text.contains('-')
                {
                    string_expression(ctx.ast, identifier.span(ctx.ast), text)
                } else {
                    let name = identifier.name(ctx.ast);
                    ctx.read_name(name, identifier.span(ctx.ast))
                }
            }
            JsxElementNameData::JsxMemberExpression(member) => {
                self.lower_member_expression(member, ctx)
            }
            JsxElementNameData::JsxNamespacedName(name) => {
                self.check_namespace(name.span(ctx.ast), ctx);
                let namespace = ctx.ast.get_utf8(name.namespace(ctx.ast).name(ctx.ast));
                let local = ctx.ast.get_utf8(name.name(ctx.ast).name(ctx.ast));
                let value = format!("{namespace}:{local}");
                string_expression(ctx.ast, name.span(ctx.ast), &value)
            }
        }
    }

    fn lower_member_expression(
        &mut self,
        member: JsxMemberExpression,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let object = match ctx
            .ast
            .jsx_member_expression_object_data(member.object(ctx.ast))
        {
            JsxMemberExpressionObjectData::JsxIdentifier(identifier) => {
                let name = ctx.ast.get_utf8(identifier.name(ctx.ast));
                if name == "this" {
                    ctx.ast.expr_this_expression(identifier.span(ctx.ast))
                } else {
                    let name = identifier.name(ctx.ast);
                    ctx.read_name(name, identifier.span(ctx.ast))
                }
            }
            JsxMemberExpressionObjectData::JsxMemberExpression(object) => {
                self.lower_member_expression(object, ctx)
            }
        };
        let property = member.property(ctx.ast);
        let property_name = property.name(ctx.ast);
        let property = ctx
            .ast
            .identifier_name(property.span(ctx.ast), property_name);
        ctx.ast.expr_member_expression(
            member.span(ctx.ast),
            object,
            PropertyKey::IdentifierName(property),
            false,
            false,
        )
    }

    fn lower_attribute_name(
        &mut self,
        name: swc_next_ecma_ast::JsxAttributeName,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> PropertyKey {
        match ctx.ast.jsx_attribute_name_data(name) {
            JsxAttributeNameData::JsxIdentifier(identifier) => {
                let text = ctx.ast.get_utf8(identifier.name(ctx.ast));
                if text.contains('-') {
                    string_property(ctx.ast, identifier.span(ctx.ast), text)
                } else {
                    let name = identifier.name(ctx.ast);
                    PropertyKey::IdentifierName(
                        ctx.ast.identifier_name(identifier.span(ctx.ast), name),
                    )
                }
            }
            JsxAttributeNameData::JsxNamespacedName(name) => {
                self.check_namespace(name.span(ctx.ast), ctx);
                let namespace = ctx.ast.get_utf8(name.namespace(ctx.ast).name(ctx.ast));
                let local = ctx.ast.get_utf8(name.name(ctx.ast).name(ctx.ast));
                let value = format!("{namespace}:{local}");
                string_property(ctx.ast, name.span(ctx.ast), &value)
            }
        }
    }

    fn check_namespace(&mut self, span: Span, ctx: &mut TransformCtx<'_, '_>) {
        if self.options.throw_if_namespace {
            ctx.report(Diagnostic::error(
                "Namespace tags are not supported by default because React's JSX does not support them. Set `throwIfNamespace: false` to allow this tag.",
                span,
            ));
        }
    }

    fn lower_attribute_value(
        &mut self,
        value: Option<swc_next_ecma_ast::JsxAttributeValue>,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let Some(value) = value else {
            return ctx.ast.expr_boolean_literal(DUMMY_SP, true);
        };
        match ctx.ast.jsx_attribute_value_data(value) {
            JsxAttributeValueData::StringLiteral(literal) => {
                let value = ctx.ast.get_wtf8(literal.value(ctx.ast)).to_string_lossy();
                if let std::borrow::Cow::Borrowed(text) = &value
                    && !text.contains(['&', '\n'])
                {
                    return ctx.ast.expr_string_literal(
                        literal.span(ctx.ast),
                        literal.value(ctx.ast),
                        swc_next_ecma_ast::AstUtf8::EMPTY,
                    );
                }
                let decoded = text::normalize_attribute_value(&value);
                string_expression(ctx.ast, literal.span(ctx.ast), &decoded)
            }
            JsxAttributeValueData::JsxExpressionContainer(container) => container
                .expression(ctx.ast)
                .as_expr(ctx.ast)
                .unwrap_or_else(|| ctx.ast.expr_boolean_literal(container.span(ctx.ast), true)),
            JsxAttributeValueData::JsxElement(element) => self.lower_element(element, ctx),
            JsxAttributeValueData::JsxFragment(fragment) => self.lower_fragment(fragment, ctx),
        }
    }

    fn lower_child(&mut self, child: JsxChild, ctx: &mut TransformCtx<'_, '_>) -> Option<Argument> {
        let expression = match ctx.ast.jsx_child_data(child) {
            JsxChildData::JsxText(text_node) => {
                let value = ctx.ast.get_utf8(text_node.value(ctx.ast));
                if !value.contains(['\r', '\n', '\t', '&']) {
                    return Some(Argument::Expr(ctx.ast.expr_string_literal(
                        text_node.span(ctx.ast),
                        text_node.value(ctx.ast).into(),
                        swc_next_ecma_ast::AstUtf8::EMPTY,
                    )));
                }
                let value = text::normalize_jsx_text(value)?;
                string_expression(ctx.ast, text_node.span(ctx.ast), &value)
            }
            JsxChildData::JsxExpressionContainer(container) => {
                match ctx.ast.jsx_expression_data(container.expression(ctx.ast)) {
                    JsxExpressionData::Expr(expression) => expression,
                    JsxExpressionData::JsxEmptyExpression(_) => return None,
                }
            }
            JsxChildData::JsxSpreadChild(spread) => {
                return Some(
                    ctx.ast
                        .argument_spread_element(spread.span(ctx.ast), spread.expression(ctx.ast)),
                );
            }
            JsxChildData::JsxElement(element) => self.lower_element(element, ctx),
            JsxChildData::JsxFragment(fragment) => self.lower_fragment(fragment, ctx),
        };
        Some(Argument::Expr(expression))
    }

    fn attribute_is_key(&self, name: swc_next_ecma_ast::JsxAttributeName, ast: &Ast<'_>) -> bool {
        name.as_jsx_identifier(ast)
            .is_some_and(|identifier| ast.get_utf8(identifier.name(ast)) == "key")
    }

    fn has_key_after_spread(
        &self,
        attributes: SubRange<swc_next_ecma_ast::JsxAttributeItem>,
        ast: &Ast<'_>,
    ) -> bool {
        let mut saw_spread = false;
        for attribute_id in attributes.iter() {
            let attribute = ast.get_node_in_sub_range(attribute_id);
            match ast.jsx_attribute_item_data(attribute) {
                JsxAttributeItemData::JsxSpreadAttribute(_) => saw_spread = true,
                JsxAttributeItemData::JsxAttribute(attribute)
                    if saw_spread && self.attribute_is_key(attribute.name(ast), ast) =>
                {
                    return true;
                }
                JsxAttributeItemData::JsxAttribute(_) => {}
            }
        }
        false
    }
}

// Reading `this` in a derived constructor can throw before `super()`.
// Arrows inherit the constructor's receiver, ordinary functions do not.
fn can_add_self(ctx: &TransformCtx<'_, '_>) -> bool {
    let mut path = ctx.receiver_path();
    if let Some(NodeKindData::Function(function)) = path.next()
        && let Some(NodeKindData::MethodDefinition(method)) = path.next()
        && method.value(ctx.ast) == function
        && method.kind(ctx.ast) == MethodDefinitionKind::Constructor
        && let Some(NodeKindData::ClassBody(_)) = path.next()
        && let Some(NodeKindData::Class(class)) = path.next()
    {
        return class.super_class(ctx.ast).is_none();
    }
    true
}

fn has_attribute(attributes: SubRange<JsxAttributeItem>, name: &str, ast: &Ast<'_>) -> bool {
    attributes.iter().any(|id| {
        ast.get_node_in_sub_range(id)
            .as_jsx_attribute(ast)
            .and_then(|attribute| attribute.name(ast).as_jsx_identifier(ast))
            .is_some_and(|identifier| ast.get_utf8(identifier.name(ast)) == name)
    })
}

// Keep optional comment searches out of the JSX call-building frame.
#[inline(never)]
fn leading_property_comment_start(ast: &Ast<'_>, element_start: u32, property_start: u32) -> u32 {
    let comments = ast.comments();
    let first = comments.partition_point(|comment| comment.span.start < element_start);
    comments[first..]
        .iter()
        .take_while(|comment| comment.span.start <= property_start)
        .find(|comment| {
            (comment.kind == CommentKind::Line || comment.attached_to == property_start)
                && comment.span.end <= property_start
        })
        .map_or(property_start, |comment| comment.span.start)
}
