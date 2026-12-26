//! The host owns delimiters, control-flow headers and nested markup.
use super::*;

pub(super) fn keyword_arg<'a>(text: &'a str, keyword: &str) -> Option<&'a str> {
    text.strip_prefix(keyword)
        .filter(|s| s.starts_with(space))
        .map(str::trim_start)
}

impl<'a> Formatter<'a, '_> {
    pub(super) fn interpolation(
        &self,
        node: Node<'_>,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        self.write_interpolation(node, false, w)
    }

    pub(super) fn write_interpolation(
        &self,
        node: Node<'_>,
        shared_group: bool,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let raw = node.text(self.source);
        if node.damaged || !self.context.embedding_enabled() && !self.html_layout() {
            w.literal_text(raw);
            return Ok(());
        }
        if self.dialect() == Dialect::Svelte && self.svelte_declaration(raw, w)? {
            return Ok(());
        }
        if self.dialect() == Dialect::Astro {
            if siblings(node.children).any(|n| matches!(n.kind, R(S::Element(_)))) {
                return self.astro_markup_expression(node, w);
            }
            if astro::host_expression(raw, w) {
                return Ok(());
            }
        }
        let Some(body) = node.find(T(K::Expression)) else {
            w.literal_text(raw);
            return Ok(());
        };
        let source = body.text(self.source).trim();
        let double = matches!(self.dialect(), Dialect::Vue | Dialect::Angular);
        let spread = if double {
            None
        } else {
            source.strip_prefix("...")
        };
        if source.is_empty() {
            w.literal_text(raw);
            return Ok(());
        }
        let Some(doc) = self.interpolation_doc(spread.unwrap_or(source))? else {
            if double {
                let inside = body.text(self.source);
                let end = inside.trim_end_matches([' ', '\t']);
                let line = end
                    .strip_suffix("\r\n")
                    .or_else(|| end.strip_suffix(['\r', '\n']));
                w.group(false, |w| {
                    w.text("{{");
                    if let Some(rest) = line {
                        w.literal_text(rest);
                        w.hard_line();
                    } else {
                        w.literal_text(inside);
                        w.soft_line();
                    }
                    w.text("}}");
                });
            } else {
                w.literal_text(raw);
            }
            return Ok(());
        };
        if !double {
            w.text("{");
            if spread.is_some() {
                w.text("...");
            }
            w.write_doc(&doc);
            w.text("}");
            return Ok(());
        }
        let write = |w: &mut Writer<'a>| {
            w.text("{{");
            w.indent(|w| {
                w.line();
                w.write_doc(&doc);
            });
            w.line();
            w.text("}}");
        };
        if shared_group {
            write(w);
        } else {
            w.group(false, write);
        }
        Ok(())
    }

    pub(super) fn control(
        &self,
        node: Node<'_>,
        continued: bool,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let mut rest = node.children;
        while let Some((header, tail)) = split(rest) {
            if header.kind == R(S::BlockEnd) {
                w.text(header.text(self.source));
                break;
            }
            match self.dialect() {
                Dialect::Angular => self.angular_header(header, w)?,
                Dialect::Svelte => self.svelte_header(header, w)?,
                _ => w.literal_text(header.text(self.source)),
            }
            let mut body = tail;
            while let Some((next, remaining)) = split(body) {
                if matches!(next.kind, R(S::BlockHeader | S::BlockEnd)) {
                    break;
                }
                body = remaining;
            }
            let children = &tail[..tail.len() - body.len()];
            if continued
                && siblings(children)
                    .all(|n| n.kind == T(K::Text) && n.text(self.source).trim_ascii().is_empty())
            {
                w.hard_line();
            } else {
                self.control_children(children, w)?;
            }
            rest = body;
        }
        Ok(())
    }
}
