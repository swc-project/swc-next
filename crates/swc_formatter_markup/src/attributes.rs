//! Attribute syntax owns the quotes. Guests only see the contents.
use super::*;
use syntax::unquote;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Content {
    Filled,
    Empty,
    Tight,
    Whitespace,
    Collapsed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Bracket {
    Own,
    Deferred,
    Preserve,
}

pub(super) struct Opening<'a> {
    pub name: &'a str,
    pub html: bool,
    pub vue_block: bool,
    pub bracket: Bracket,
    pub marker: EndMarker,
    pub shape: Content,
    pub group: Option<GroupId>,
}

impl<'a> Formatter<'a, '_> {
    pub(super) fn start_tag(
        &self,
        tag: Node<'_>,
        ignored: Option<&str>,
        opening: Opening<'a>,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let name = opening.name;
        let attributes = siblings(tag.children)
            .filter(|n| matches!(n.kind, R(S::Attribute | S::Directive) | T(K::Comment)));
        let mut count = 0;
        let mut line_comment = false;
        let mut own_line = false;
        let mut prev_end = tag.span.start;
        for attr in attributes.clone() {
            count += 1;
            own_line |= attr.kind == T(K::Comment)
                && self.source[prev_end as usize..attr.span.start as usize].contains(['\r', '\n']);
            prev_end = attr.span.end;
            line_comment |= attr.kind == T(K::Comment) && attr.text(self.source).starts_with("//");
        }
        let closing = opening.shape == Content::Collapsed
            || tag
                .children
                .last()
                .is_some_and(|n| matches!(n.kind, T(K::SelfClosingTagEnd | K::VoidTagEnd)));
        let separate = self.options.single_attribute_per_line && count > 1 && !opening.vue_block;
        let script_src = name == "script"
            && count == 1
            && opening.shape != Content::Filled
            && matches!(
                self.dialect(),
                Dialect::Html | Dialect::Angular | Dialect::Vue
            )
            && tag.attribute(self.source, "src").is_some();
        let ignored = ignored.map(|names| {
            names
                .split_whitespace()
                .collect::<std::collections::HashSet<_>>()
        });
        // XML may break before the final bracket even without attributes.
        let can_break = count != 0 || self.dialect() == Dialect::Xml;
        let write = |w: &mut Writer<'a>| {
            w.text("<");
            w.text(name);
            if count != 0 {
                w.indent(|w| {
                    let mut previous = None;
                    for attr in attributes {
                        let suffix = attr.kind == T(K::Comment)
                            && attr.text(self.source).starts_with("//")
                            && previous.is_some_and(|end| {
                                !self.source[end..attr.span.start as usize].contains(['\r', '\n'])
                            });
                        previous = Some(attr.span.end as usize);
                        if script_src || suffix {
                            w.space();
                        } else {
                            w.line();
                        }
                        let key = attr.attribute_name(self.source).unwrap_or("");
                        if attr.damaged
                            || attr.kind == T(K::Comment)
                            || ignored
                                .as_ref()
                                .is_some_and(|names| names.is_empty() || names.contains(key))
                        {
                            w.literal_text(attr.text(self.source));
                        } else if key.is_empty() {
                            if let Some(expr) = attr.find(R(S::Interpolation)) {
                                self.interpolation(expr, w)?;
                            } else {
                                w.literal_text(attr.text(self.source));
                            }
                        } else {
                            let key = self.attribute_name(key, &opening);
                            if let Some(value) = attr.attribute_value() {
                                if self.dialect() == Dialect::Xml {
                                    xml::attribute(
                                        attr.text(self.source),
                                        key,
                                        value.text(self.source),
                                        w,
                                    );
                                    continue;
                                }
                                if self.dialect() == Dialect::Svelte
                                    && self.svelte_attribute(key, value, w)?
                                {
                                    continue;
                                }
                                w.text(key);
                                w.text("=");
                                self.value(value, &opening, key, attr.kind == R(S::Directive), w)?;
                            } else {
                                w.text(key);
                            }
                        }
                    }
                    Ok::<_, EmbeddedError>(())
                })?;
            }
            if closing {
                if opening.marker != EndMarker::Own
                    || !can_break
                    || self.options.bracket_same_line
                        && !line_comment
                        && self.dialect() != Dialect::Astro
                {
                    w.space();
                } else {
                    w.line();
                }
                if opening.marker != EndMarker::Deferred {
                    w.text("/>");
                }
            } else if opening.bracket != Bracket::Deferred {
                if !script_src
                    && can_break
                    && ((!self.options.bracket_same_line || opening.shape == Content::Tight)
                        && opening.bracket != Bracket::Preserve
                        || line_comment)
                {
                    w.soft_line();
                }
                w.text(">");
                if self.dialect() == Dialect::Svelte
                    && self.options.bracket_same_line
                    && opening.shape == Content::Empty
                    && count > 0
                    && !line_comment
                {
                    w.soft_line();
                }
            }
            Ok(())
        };
        // A named group can still control the edges of a hugged interpolation.
        if can_break || opening.group.is_some() {
            w.group_with_id(
                (separate || line_comment || own_line).into(),
                opening.group,
                write,
            )
        } else {
            write(w)
        }
    }

    fn attribute_interpolations(
        &self,
        node: Node<'_>,
        trim_class: bool,
    ) -> Result<Option<Doc<'a>>, EmbeddedError> {
        let raw = node.text(self.source);
        let value = syntax::unquote(raw);
        let mut cursor = node.span.start as usize + usize::from(value.len() < raw.len());
        let value = if trim_class {
            value.trim_end_matches([' ', '\t'])
        } else {
            value
        };
        let end = cursor + value.len();
        let mut w = Writer::new(self.context.allocator());
        for interpolation in siblings(node.children).filter(|n| n.kind == R(S::Interpolation)) {
            if interpolation.damaged {
                return Ok(None);
            }
            w.literal_text(&self.source[cursor..interpolation.span.start as usize]);
            cursor = interpolation.span.end as usize;
            let Some(body) = interpolation.find(T(K::Expression)) else {
                return Ok(None);
            };
            let source = body.text(self.source).trim();
            if self.dialect() == Dialect::Svelte {
                let Some(doc) = self.operand(source, expression::Site::AttributePart)? else {
                    return Ok(None);
                };
                // Entity escaping inside a Svelte expression changes the JS source.
                if doc.any_text(|s| s.contains('"')) {
                    return Ok(None);
                }
                w.text("{");
                w.write_doc(&doc);
                w.text("}");
            } else if let Some(doc) =
                self.angular_expression(source, expression::Site::AttributePart)?
            {
                w.group(false, |w| {
                    w.text("{{");
                    w.indent(|w| {
                        w.line();
                        w.write_doc(&doc);
                    });
                    w.line();
                    w.text("}}");
                });
            } else {
                w.literal_text(interpolation.text(self.source));
            }
        }
        w.literal_text(&self.source[cursor..end]);
        Ok(Some(w.finish()))
    }

    fn attribute_name(&self, key: &'a str, opening: &Opening<'_>) -> &'a str {
        if !opening.html
            || !key.as_bytes().iter().any(u8::is_ascii_uppercase)
            || !Self::known_html_tag(opening.name)
        {
            return key;
        }
        let lower = key.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "id" | "class"
                | "name"
                | "type"
                | "style"
                | "title"
                | "src"
                | "href"
                | "rel"
                | "lang"
                | "charset"
                | "content"
                | "alt"
                | "value"
                | "async"
                | "defer"
                | "disabled"
                | "checked"
                | "required"
                | "readonly"
                | "http-equiv"
                | "width"
                | "height"
                | "target"
                | "role"
                | "tabindex"
                | "onclick"
                | "for"
                | "selected"
                | "placeholder"
                | "autofocus"
                | "hidden"
        ) {
            self.context.allocator().alloc_str(&lower)
        } else {
            key
        }
    }

    fn value(
        &self,
        node: Node<'_>,
        opening: &Opening<'a>,
        key: &str,
        directive: bool,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let tag = opening.name;
        let raw = node.text(self.source);
        let value = unquote(raw);
        // A substitution may supply an entire unquoted value. Keep quoted
        // values on the ordinary quote path, without parsing them as code.
        let has_slot = self.contains_slot(raw);
        if has_slot && raw.len() == value.len()
            || raw.starts_with('`') && self.dialect() == Dialect::Astro
        {
            w.literal_text(raw);
            return Ok(());
        }
        if let Some(expr) = node.find(R(S::Interpolation)) {
            let mixed_svelte =
                self.dialect() == Dialect::Svelte && raw != value && !value.contains('"');
            let trim_class = mixed_svelte && key == "class" && !tag.starts_with(char::is_uppercase);
            if (self.dialect() == Dialect::Angular || mixed_svelte)
                && self.context.embedding_enabled()
                && let Some(doc) = self.attribute_interpolations(node, trim_class)?
            {
                write_quoted(doc, w);
                return Ok(());
            }
            if expr.span == node.span && matches!(self.dialect(), Dialect::Astro | Dialect::Svelte)
            {
                return self.interpolation(expr, w);
            }
            if mixed_svelte {
                w.text("\"");
                let value = if trim_class {
                    value.trim_end_matches([' ', '\t'])
                } else {
                    value
                };
                w.literal_text(value);
                w.text("\"");
                return Ok(());
            }
            // Quotes inside mixed template expressions belong to the guest.
            w.literal_text(raw);
            return Ok(());
        }
        let value = if value.contains('&') && (value.contains("&quot;") || value.contains("&apos;"))
        {
            self.context
                .allocator()
                .alloc_str(&value.replace("&quot;", "\"").replace("&apos;", "'"))
        } else {
            value
        };
        // An interpolated value is not a complete attribute in its own grammar.
        // This applies to class tokenization as well as embedded parsers.
        let format_html_value = !has_slot && self.html_layout();
        if format_html_value && self.context.embedding_enabled() {
            let plain = || !value.contains('&') && !value.contains("{{");
            if key == "style"
                && plain()
                && let Some(doc) = self.guest("css-attribute", value, InputKind::Fragment)?
            {
                write_quoted(doc, w);
                return Ok(());
            }
            if key == "srcset"
                && matches!(tag, "img" | "source")
                && plain()
                && !value.contains('"')
                && self.srcset(value, w)
            {
                return Ok(());
            }
            if key == "allow" && tag == "iframe" && plain() && !value.contains('"') {
                html::allow(value, w);
                return Ok(());
            }
            let doc = if html::event_attribute(key) {
                self.event_handler(value.trim())?
            } else {
                match self.dialect() {
                    Dialect::Angular if node.kind == R(S::AttributeValue) => {
                        self.angular_binding(key, value)?
                    }
                    Dialect::Vue => self.vue_binding(opening, key, directive, value.trim())?,
                    _ => None,
                }
            };
            if let Some(doc) = doc {
                write_quoted(doc, w);
                return Ok(());
            }
        }
        let single = self.options.jsx_single_quote
            && matches!(self.dialect(), Dialect::Astro | Dialect::Svelte);
        let (preferred, alternate) = if single { ("'", "\"") } else { ("\"", "'") };
        // A plain quoted value cannot contain its own delimiter. Interpolations
        // returned above, and decoding a quote entity shortens the value.
        let original_quote = if raw.len() == value.len() + 2 {
            raw.get(..1)
        } else {
            None
        };
        let available = |quote: &str| original_quote == Some(quote) || !value.contains(quote);
        let (quote, escape) = if available(preferred) {
            (preferred, false)
        } else if available(alternate) {
            (alternate, false)
        } else if value.matches(preferred).count() > value.matches(alternate).count() {
            (alternate, true)
        } else {
            (preferred, true)
        };
        // Keep the existing width boundaries for Unicode text.
        if original_quote == Some(quote)
            && raw.is_ascii()
            && (key != "class" || has_normalized_class_spacing(value))
        {
            w.literal_text(raw);
            return Ok(());
        }
        w.text(quote);
        if escape {
            w.literal_text(value.replace(quote, if quote == "\"" { "&quot;" } else { "&apos;" }));
        } else if self.dialect() == Dialect::Svelte
            && key == "class"
            && !tag.starts_with(char::is_uppercase)
        {
            svelte::class_names(value, w);
        } else if self.dialect() == Dialect::Astro
            && key == "class"
            && !value.contains("{{")
            && !value.trim_ascii().is_empty()
        {
            astro::class_names(value, w);
        } else if key == "class"
            && format_html_value
            && !value.trim_ascii().is_empty()
            && !value.contains("{{")
        {
            for (index, class) in value.split_ascii_whitespace().enumerate() {
                if index != 0 {
                    w.space();
                }
                w.text(class);
            }
        } else {
            w.literal_text(value);
        }
        w.text(quote);
        Ok(())
    }
}

// All dialects preserve single spaces between class names. Leave
// other whitespace, including newlines, to the dialect's formatter.
fn has_normalized_class_spacing(value: &str) -> bool {
    let mut after_space = true;
    for byte in value.bytes() {
        if byte.is_ascii_whitespace() && (after_space || byte != b' ') {
            return false;
        }
        after_space = byte == b' ';
    }
    !after_space
}

fn write_quoted<'a>(doc: Doc<'a>, w: &mut Writer<'a>) {
    w.text("\"");
    if doc.any_text(|s| s.contains('"')) {
        w.write_doc(&doc.map_text(|s| {
            if s.contains('"') {
                s.replace('"', "&quot;").into()
            } else {
                s.into()
            }
        }));
    } else {
        w.write_doc(&doc);
    }
    w.text("\"");
}
