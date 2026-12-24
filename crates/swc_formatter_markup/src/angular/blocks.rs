//! Angular control headers, ICU expressions and local declarations.
use super::*;

impl<'a> Formatter<'a, '_> {
    pub(crate) fn expansion(
        &self,
        node: Node<'_>,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let (Some(subject), Some(kind)) = (node.find(T(K::Expression)), node.find(T(K::Keyword)))
        else {
            w.literal_text(node.text(self.source));
            return Ok(());
        };
        w.group(false, |w| {
            w.text("{");
            w.text(subject.text(self.source).trim());
            w.text(", ");
            w.text(kind.text(self.source));
            w.text(",");
            w.indent(|w| {
                for case in siblings(node.children).filter(|n| n.kind == R(S::ExpansionCase)) {
                    w.line();
                    self.expansion_case(case, w)?;
                }
                Ok::<_, EmbeddedError>(())
            })?;
            w.soft_line();
            w.text("}");
            Ok(())
        })
    }

    pub(crate) fn expansion_case(
        &self,
        node: Node<'_>,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let Some((key, tail)) = split(node.children) else {
            return Ok(());
        };
        let Some((_, body)) = split(tail) else {
            w.literal_text(node.text(self.source));
            return Ok(());
        };
        let Some((end, nodes)) = body.split_last() else {
            w.literal_text(node.text(self.source));
            return Ok(());
        };
        if node.damaged || end.kind != T(K::Delimiter) {
            w.literal_text(node.text(self.source));
            return Ok(());
        }
        w.text(key.text(self.source));
        w.text(" {");
        w.group(false, |w| {
            w.indent(|w| {
                w.soft_line();
                self.case_children(nodes, w)
            })?;
            w.soft_line();
            Ok::<_, EmbeddedError>(())
        })?;
        w.text("}");
        Ok(())
    }

    pub(crate) fn let_declaration(
        &self,
        node: Node<'_>,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        if let Some(value) = node.find(T(K::Expression))
            && let Some((name, source)) = value.text(self.source).split_once('=')
            && !name.trim().is_empty()
        {
            // A line comment before the semicolon belongs to the RHS.
            // Moving the terminator ahead of it changes the next parse.
            if trailing_comment(source.trim()).1.is_some() {
                w.literal_text(node.text(self.source));
                return Ok(());
            }
            let doc = self.condition(source)?;
            w.group(false, |w| {
                w.text("@let ");
                w.text(name.trim());
                w.text(" =");
                w.indent(|w| {
                    w.line();
                    if let Some(doc) = doc {
                        w.write_doc(&doc);
                    } else {
                        w.literal_text(source.trim());
                    }
                });
                w.text(";");
            });
        } else {
            w.literal_text(node.text(self.source));
        }
        Ok(())
    }

    pub(crate) fn angular_header(
        &self,
        node: Node<'_>,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let text = node.text(self.source);
        let Some(keyword) = node.find(T(K::Keyword)) else {
            w.literal_text(text);
            return Ok(());
        };
        let key = keyword.text(self.source);
        let tail = text[key.len()..].trim();
        if key == "@default"
            && let Some(value) = tail.strip_suffix(';')
            && let Some(arg) = value.trim().strip_prefix("never")
        {
            let arg = arg.trim();
            if arg.is_empty() {
                w.text("@default never;");
                return Ok(());
            }
            if let Some(expr) = arg.strip_prefix('(').and_then(|s| s.strip_suffix(')'))
                && let Some(doc) = self.angular_expression(expr.trim(), Site::Inline)?
            {
                w.text("@default never(");
                w.write_doc(&doc);
                w.text(");");
                return Ok(());
            }
        }
        if !tail.starts_with(['(', '{']) {
            w.literal_text(text.trim_end());
            return Ok(());
        }
        let key = if key.starts_with("@else") && key.ends_with("if") {
            "@else if"
        } else {
            key
        };
        w.text(key);
        if tail.starts_with('(') {
            w.text(" (");
            if let Some(expr) = node.find(T(K::Expression)) {
                let body = expr.text(self.source);
                if key == "@for"
                    && self.context.embedding_enabled()
                    && let Some(doc) = self.microsyntax(body, false)?
                {
                    w.write_doc(&self.wrap_binding(doc));
                } else if matches!(key, "@if" | "@else if" | "@case" | "@switch" | "@for")
                    && self.context.embedding_enabled()
                {
                    w.group(false, |w| {
                        w.indent(|w| {
                            w.soft_line();
                            for (index, part) in expression::parts(body, ";")
                                .filter(|s| !s.is_empty())
                                .enumerate()
                            {
                                if index != 0 {
                                    w.text(";");
                                    w.line();
                                }
                                if let Some(name) = keyword_arg(part, "as") {
                                    w.text("as ");
                                    w.text(name);
                                } else if let Some(doc) = self.condition(part)? {
                                    w.write_doc(&doc);
                                } else {
                                    w.literal_text(part);
                                }
                            }
                            Ok::<_, EmbeddedError>(())
                        })?;
                        w.soft_line();
                        Ok::<_, EmbeddedError>(())
                    })?;
                } else {
                    w.literal_text(body.trim());
                }
            }
            w.text(")");
        }
        if tail.ends_with('{') {
            w.text(" {");
        }
        Ok(())
    }
}
