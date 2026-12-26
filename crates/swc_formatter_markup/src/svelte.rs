//! Svelte-specific tag syntax.
use super::*;

impl<'a> Formatter<'a, '_> {
    pub(super) fn svelte_attribute(
        &self,
        key: &'a str,
        value: Node<'_>,
        w: &mut Writer<'a>,
    ) -> Result<bool, EmbeddedError> {
        let Some(expr) = value.find(R(S::Interpolation)) else {
            return Ok(false);
        };
        if expr.damaged || syntax::unquote(value.text(self.source)) != expr.text(self.source) {
            return Ok(false);
        }
        if key.starts_with("bind:")
            && let Some(body) = expr.find(T(K::Expression))
            && let Some((get, set)) =
                swc_next_markup_parser::split_expression_once(body.text(self.source), ",")
            && let Some(get) = self.interpolation_doc(get.trim())?
            && let Some(set) = self.interpolation_doc(set.trim())?
        {
            w.text(key);
            w.text("={");
            w.group(false, |w| {
                w.indent(|w| {
                    w.soft_line();
                    w.group(false, |w| {
                        w.write_doc(&get);
                        w.text(",");
                        w.line();
                        w.write_doc(&set);
                    });
                });
                w.soft_line();
            });
            w.text("}");
            return Ok(true);
        }
        let name = expr
            .find(T(K::Expression))
            .map(|n| n.text(self.source).trim());
        if name == Some(key)
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$'))
        {
            w.text("{");
            w.text(key);
            w.text("}");
        } else if let Some((prefix, local)) = key.split_once(':')
            && matches!(prefix, "class" | "bind" | "style" | "let")
            && name == Some(local)
        {
            w.text(key);
        } else {
            w.text(key);
            w.text("=");
            self.interpolation(expr, w)?;
        }
        Ok(true)
    }
}

pub(super) fn preserve_whitespace(root: Node<'_>, source: &str) -> bool {
    siblings(root.children)
        .find_map(|node| {
            let tag = node.find(R(S::StartTag))?;
            if tag.tag_name(source) != "svelte:options" {
                return None;
            }
            tag.attribute(source, "preserveWhitespace")
        })
        .is_some_and(|s| s != "{false}")
}

pub(super) fn class_names<'a>(value: &'a str, w: &mut Writer<'a>) {
    let mut blank = false;
    for (index, line) in value.split('\n').enumerate() {
        if index != 0 {
            if blank {
                w.literal_line_with_indent();
            } else {
                w.hard_line();
            }
        }
        blank = line.trim_ascii().is_empty();
        for (i, name) in line.split_ascii_whitespace().enumerate() {
            if i != 0 {
                w.space();
            }
            w.text(name);
        }
    }
}

impl<'a> Formatter<'a, '_> {
    pub(super) fn svelte_declaration(
        &self,
        raw: &'a str,
        w: &mut Writer<'a>,
    ) -> Result<bool, EmbeddedError> {
        let Some(content) = raw.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
            return Ok(false);
        };
        let declaration = content.trim().strip_prefix('@').unwrap_or(content.trim());
        if !["const", "let"]
            .iter()
            .any(|key| template::keyword_arg(declaration, key).is_some())
        {
            return Ok(false);
        }
        let language = if self.typescript {
            "ts-declaration"
        } else {
            "js-declaration"
        };
        let Some(doc) = self.guest(language, declaration, InputKind::Fragment)? else {
            return Ok(false);
        };
        w.text(if content.trim().starts_with('@') {
            "{@"
        } else {
            "{"
        });
        w.write_doc(&doc);
        w.text("}");
        Ok(true)
    }

    pub(super) fn svelte_header(
        &self,
        header: Node<'_>,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let raw = header.text(self.source);
        let Some(inner) = raw.strip_suffix('}') else {
            w.literal_text(raw);
            return Ok(());
        };
        let binding = if let Some(rest) = inner.strip_prefix("{#each ") {
            swc_next_markup_parser::split_expression_once(rest, " as ").map(|(_, r)| r)
        } else if let Some(rest) = inner.strip_prefix("{#await ") {
            swc_next_markup_parser::split_expression_once(rest, " then ").map(|(_, r)| r)
        } else {
            inner
                .strip_prefix("{:then ")
                .or_else(|| inner.strip_prefix("{:catch "))
        };
        let lang = if self.typescript {
            "ts-parameters"
        } else {
            "js-parameters"
        };
        if let Some(binding) = binding
            && binding.trim_start().starts_with(['{', '['])
            && swc_next_markup_parser::split_expression_once(binding, ",").is_none()
            && let Some(doc) = self.guest(lang, binding.trim(), InputKind::Fragment)?
        {
            w.literal_text(&inner[..inner.len() - binding.len()]);
            w.write_doc(&doc.remove_lines());
            w.text("}");
        } else {
            w.literal_text(raw);
        }
        Ok(())
    }
}
