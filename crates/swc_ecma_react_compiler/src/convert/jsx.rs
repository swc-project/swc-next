use super::*;
node!(JsxElement, jsx_element => JSXElement { opening_element, children, closing_element; self_closing = None });
impl Codec<b::JSXOpeningElement> for n::JsxOpeningElement {
    fn read(self, c: &Context) -> Result<b::JSXOpeningElement> {
        Ok(b::JSXOpeningElement {
            base: c.base(self),
            name: self.name(c.ast).read(c)?,
            type_parameters: self.type_arguments(c.ast).read(c)?,
            attributes: self.attributes(c.ast).read(c)?,
            self_closing: self.self_closing(c.ast),
        })
    }
    fn write(v: &b::JSXOpeningElement, c: &mut Context) -> Result<Self> {
        let name = Codec::write(&v.name, c)?;
        let attrs = Codec::write(&v.attributes, c)?;
        let ty = match c.typed_node(&v.base, n::NodeKind::JsxOpeningElement) {
            Some(n::NodeKindData::JsxOpeningElement(n)) => n.type_arguments(c.ast),
            _ => Codec::write(&v.type_parameters, c)?,
        };
        Ok(c.ast
            .jsx_opening_element(span(&v.base), name, ty, attrs, v.self_closing))
    }
}
node!(JsxClosingElement, jsx_closing_element => JSXClosingElement { name });
node!(JsxFragment, jsx_fragment => JSXFragment { opening_fragment, children, closing_fragment });
node!(JsxOpeningFragment, jsx_opening_fragment => JSXOpeningFragment {  });
node!(JsxClosingFragment, jsx_closing_fragment => JSXClosingFragment {  });
node!(JsxIdentifier, jsx_identifier => JSXIdentifier { name });
node!(JsxMemberExpression, jsx_member_expression => JSXMemberExpression { object, property });
node!(JsxNamespacedName, jsx_namespaced_name => JSXNamespacedName { namespace, name });
node!(JsxAttribute, jsx_attribute => JSXAttribute { name, value });
node!(JsxSpreadAttribute, jsx_spread_attribute => JSXSpreadAttribute { argument });
node!(JsxExpressionContainer, jsx_expression_container => JSXExpressionContainer { expression });
node!(JsxEmptyExpression, jsx_empty_expression => JSXEmptyExpression {  });
node!(JsxSpreadChild, jsx_spread_child => JSXSpreadChild { expression });
fn decoded<'a>(value: &'a str, raw: Option<&str>) -> std::borrow::Cow<'a, str> {
    // Next can keep source lexemes or decode entities while parsing. Avoid
    // decoding twice (e.g. &amp;amp;) in the latter case.
    if raw.is_some_and(|raw| {
        raw != value && n::jsx::decode_jsx_entities_utf8(raw).as_deref() == Some(value)
    }) {
        return value.into();
    }
    n::jsx::decode_jsx_entities_utf8(value).map_or_else(|| value.into(), Into::into)
}
impl Codec<b::JSXText> for n::JsxText {
    fn read(self, c: &Context) -> Result<b::JSXText> {
        let s = self.span(c.ast);
        let value = c.ast.get_utf8(self.value(c.ast));
        let raw = c.ast.source().get(s.start as usize..s.end as usize);
        Ok(b::JSXText {
            base: c.base(self),
            value: decoded(value, raw).into_owned(),
        })
    }
    fn write(v: &b::JSXText, c: &mut Context) -> Result<Self> {
        let s = span(&v.base);
        let raw = c.ast.source().get(s.start as usize..s.end as usize);
        let text = if let Some(raw) = raw
            && decoded(raw, None) == v.value
        {
            c.ast.add_utf8(raw)
        } else {
            let escaped = v
                .value
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('{', "&#123;")
                .replace('}', "&#125;");
            c.ast.add_utf8(&escaped)
        };
        Ok(c.ast.jsx_text(s, text))
    }
}
boxed!(JsxElement, JSXElement);
boxed!(JsxMemberExpression, JSXMemberExpression);
boxed!(JsxMemberExpressionObject, JSXMemberExprObject);
variants!(JsxElementName, JsxElementNameData, jsx_element_name_data => JSXElementName {
    JsxIdentifier => JSXIdentifier,
    JsxMemberExpression => JSXMemberExpression,
    JsxNamespacedName => JSXNamespacedName
});
variants!(JsxMemberExpressionObject, JsxMemberExpressionObjectData, jsx_member_expression_object_data => JSXMemberExprObject {
    JsxIdentifier => JSXIdentifier,
    JsxMemberExpression => JSXMemberExpression
});
variants!(JsxAttributeItem, JsxAttributeItemData, jsx_attribute_item_data => JSXAttributeItem {
    JsxAttribute => JSXAttribute,
    JsxSpreadAttribute => JSXSpreadAttribute
});
variants!(JsxAttributeName, JsxAttributeNameData, jsx_attribute_name_data => JSXAttributeName {
    JsxIdentifier => JSXIdentifier,
    JsxNamespacedName => JSXNamespacedName
});
variants!(JsxAttributeValue, JsxAttributeValueData, jsx_attribute_value_data => JSXAttributeValue {
    JsxExpressionContainer => JSXExpressionContainer,
    JsxElement => JSXElement,
    JsxFragment => JSXFragment
}; read_attribute, write_attribute);
variants!(JsxExpression, JsxExpressionData, jsx_expression_data => JSXExpressionContainerExpr {
    Expr => Expression,
    JsxEmptyExpression => JSXEmptyExpression
});
variants!(JsxChild, JsxChildData, jsx_child_data => JSXChild {
    JsxText => JSXText,
    JsxExpressionContainer => JSXExpressionContainer,
    JsxSpreadChild => JSXSpreadChild,
    JsxElement => JSXElement,
    JsxFragment => JSXFragment
});

fn read_attribute(v: n::JsxAttributeValueData, c: &Context) -> Result<b::JSXAttributeValue> {
    let n::JsxAttributeValueData::StringLiteral(s) = v else {
        return Err("invalid JSX attribute value");
    };
    let mut value: b::StringLiteral = s.read(c)?;
    if let Some(text) = value.value.as_str() {
        let raw = c.ast.get_utf8(s.raw(c.ast));
        let raw = raw.get(1..raw.len().saturating_sub(1));
        if let std::borrow::Cow::Owned(s) = decoded(text, raw) {
            value.value = s.into();
        }
    }
    Ok(b::JSXAttributeValue::StringLiteral(value))
}
fn write_attribute(v: &b::JSXAttributeValue, c: &mut Context) -> Result<n::JsxAttributeValue> {
    let b::JSXAttributeValue::StringLiteral(s) = v else {
        return Err("invalid JSX attribute value");
    };
    if let Some(n::NodeKindData::StringLiteral(old)) = c.original(&s.base) {
        return Ok(n::JsxAttributeValue::StringLiteral(old));
    }
    let literal = n::StringLiteral::write(s, c)?;
    // The compiler hands back decoded strings. The JSX transform treats a
    // quoted attribute as raw JSX and decodes entities again, so keep strings
    // containing `&` in an expression container.
    if c.ast
        .get_wtf8(literal.value(c.ast))
        .as_str()
        .is_some_and(|value| value.contains('&'))
    {
        let span = span(&s.base);
        let expression = n::JsxExpression::Expr(n::Expr::StringLiteral(literal));
        return Ok(n::JsxAttributeValue::JsxExpressionContainer(
            c.ast.jsx_expression_container(span, expression),
        ));
    }
    Ok(n::JsxAttributeValue::StringLiteral(literal))
}
