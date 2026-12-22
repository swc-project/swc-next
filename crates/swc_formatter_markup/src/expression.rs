//! Template operators belong to the host. Only complete operands go to
//! the JS producer, which can decline a fragment without losing its source.
use super::*;
use swc_next_markup_parser::split_expression_once;

pub(super) fn parts<'a>(source: &'a str, separator: &'static str) -> impl Iterator<Item = &'a str> {
    let mut rest = Some(source);
    std::iter::from_fn(move || {
        let text = rest.take()?;
        if let Some((part, tail)) = split_expression_once(text, separator) {
            rest = Some(tail);
            Some(part.trim())
        } else {
            Some(text.trim())
        }
    })
}

impl<'a> Formatter<'a, '_> {
    pub(super) fn event_handler(&self, value: &'a str) -> Result<Option<Doc<'a>>, EmbeddedError> {
        if value.is_empty() || has_character_reference(value) {
            return Ok(None);
        }
        // The enclosing template selects the handler language, even when
        // the root document is a Markdown fence or another component.
        let language = match (self.dialect(), self.typescript) {
            (Dialect::Vue, true) => "vue-ts-event",
            (Dialect::Vue, false) => "vue-js-event",
            _ => "js-event",
        };
        Ok(self
            .guest(language, value, InputKind::Fragment)?
            .map(|doc| self.wrap_binding(doc)))
    }

    pub(super) fn wrap_binding(&self, doc: Doc<'a>) -> Doc<'a> {
        let mut w = Writer::new(self.context.allocator());
        w.group(false, |w| {
            w.indent(|w| {
                w.soft_line();
                w.write_doc(&doc);
            });
            w.soft_line();
        });
        w.finish()
    }

    pub(super) fn interpolation_doc(
        &self,
        source: &'a str,
    ) -> Result<Option<Doc<'a>>, EmbeddedError> {
        if !self.context.embedding_enabled() {
            return Ok(None);
        }
        match self.dialect() {
            Dialect::Astro => self.guest("ts-delimited", source, InputKind::Fragment),
            _ => self.operand(source),
        }
    }

    fn operand(&self, source: &'a str) -> Result<Option<Doc<'a>>, EmbeddedError> {
        if source.is_empty() {
            return Ok(None);
        }
        // Decoding HTML references requires knowing the surrounding dialect.
        // Keep unknown references intact, including references inside strings.
        if self.html_layout() && has_character_reference(source) {
            return Ok(None);
        }

        let language = if self.typescript {
            "ts-expression"
        } else {
            "js-expression"
        };
        self.guest(language, source, InputKind::Fragment)
    }
}

fn has_character_reference(source: &str) -> bool {
    source.contains('&')
        && source.split("&&").any(|piece| {
            piece.split('&').skip(1).any(|rest| {
                let name = rest.trim_start_matches('#');
                let end = name
                    .find(|c: char| !c.is_ascii_alphanumeric())
                    .unwrap_or(name.len());
                end > 0 && name[end..].starts_with(';')
            })
        })
}
