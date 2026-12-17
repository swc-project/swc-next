use super::*;
use std::borrow::Cow;
use swc_next_allocator::wtf8::{Wtf8, Wtf8Buf};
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
        raw != value
            && n::jsx::decode_jsx_entities_wtf8(raw)
                .and_then(|decoded| decoded.as_str().map(str::to_owned))
                .as_deref()
                == Some(value)
    }) {
        return value.into();
    }
    if let Some(decoded) = n::jsx::decode_jsx_entities_wtf8(value)
        && let Some(text) = decoded.as_str()
    {
        return std::borrow::Cow::Owned(text.to_owned());
    }
    n::jsx::decode_jsx_entities_utf8(value).map_or_else(|| value.into(), Into::into)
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

fn read_jsx_text_child(text: n::JsxText, c: &Context) -> Result<b::JSXChild> {
    let s = text.span(c.ast);
    let value = c.ast.get_utf8(text.value(c.ast));
    let raw = c.ast.source().get(s.start as usize..s.end as usize);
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
        let base = c.base(text);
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
    Ok(b::JSXChild::JSXText(text.read(c)?))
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
impl Codec<b::JSXChild> for n::JsxChild {
    fn read(self, c: &Context) -> Result<b::JSXChild> {
        use n::JsxChildData as D;
        Ok(match c.ast.jsx_child_data(self) {
            D::JsxText(text) => read_jsx_text_child(text, c)?,
            D::JsxExpressionContainer(v) => b::JSXChild::JSXExpressionContainer(v.read(c)?),
            D::JsxSpreadChild(v) => b::JSXChild::JSXSpreadChild(v.read(c)?),
            D::JsxElement(v) => b::JSXChild::JSXElement(v.read(c)?),
            D::JsxFragment(v) => b::JSXChild::JSXFragment(v.read(c)?),
        })
    }
    fn write(v: &b::JSXChild, c: &mut Context) -> Result<Self> {
        fn spread_span(base: &BaseNode, c: &Context) -> Option<n::Span> {
            let span = span(base);
            if span.is_dummy() {
                None
            } else {
                c.spread_children.get(&(span.start, span.end)).copied()
            }
        }
        match v {
            b::JSXChild::JSXElement(v) => {
                if let Some(child_span) = spread_span(&v.base, c) {
                    let expression = Codec::write(&b::Expression::JSXElement(v.clone()), c)?;
                    return Ok(n::JsxChild::JsxSpreadChild(
                        c.ast.jsx_spread_child(child_span, expression),
                    ));
                }
                Ok(n::JsxChild::JsxElement(Codec::write(v, c)?))
            }
            b::JSXChild::JSXFragment(v) => {
                if let Some(child_span) = spread_span(&v.base, c) {
                    let expression = Codec::write(&b::Expression::JSXFragment(v.clone()), c)?;
                    return Ok(n::JsxChild::JsxSpreadChild(
                        c.ast.jsx_spread_child(child_span, expression),
                    ));
                }
                Ok(n::JsxChild::JsxFragment(Codec::write(v, c)?))
            }
            b::JSXChild::JSXExpressionContainer(v) => {
                if let Some(n::NodeKindData::JsxText(old)) = c.original(&v.base) {
                    let s = old.span(c.ast);
                    let raw = c.ast.source().get(s.start as usize..s.end as usize);
                    let value = decoded(c.ast.get_utf8(old.value(c.ast)), raw).into_owned();
                    let base = c.base(old);
                    let text = b::JSXText { base, value };
                    return Ok(n::JsxChild::JsxText(n::JsxText::write(&text, c)?));
                }
                if let Some(child_span) = spread_span(&v.base, c)
                    && let b::JSXExpressionContainerExpr::Expression(expr) = &v.expression
                {
                    let expression = Codec::write(expr, c)?;
                    return Ok(n::JsxChild::JsxSpreadChild(
                        c.ast.jsx_spread_child(child_span, expression),
                    ));
                }
                Ok(n::JsxChild::JsxExpressionContainer(Codec::write(v, c)?))
            }
            b::JSXChild::JSXSpreadChild(v) => Ok(n::JsxChild::JsxSpreadChild(Codec::write(v, c)?)),
            b::JSXChild::JSXText(v) => Ok(n::JsxChild::JsxText(Codec::write(v, c)?)),
        }
    }
}

fn read_attribute(v: n::JsxAttributeValueData, c: &Context) -> Result<b::JSXAttributeValue> {
    let n::JsxAttributeValueData::StringLiteral(s) = v else {
        return Err("invalid JSX attribute value");
    };
    let mut value: b::StringLiteral = s.read(c)?;
    if let Some(text) = value.value.as_str() {
        let raw = c.ast.get_utf8(s.raw(c.ast));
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
