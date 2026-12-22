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

/// Host-owned syntax embedded in an otherwise complete guest expression.
/// Only whole identifier tokens may be replaced, and the Doc must contain
/// each substitution exactly once in source order on every layout path.
#[derive(Default)]
pub(super) struct Slots<'a>(Vec<Doc<'a>>);

impl<'a> Slots<'a> {
    const PREFIX: &'static str = "__SWC_MARKUP_SLOT_";

    pub(super) fn push(&mut self, buffer: &mut String, doc: Doc<'a>) {
        use std::fmt::Write;
        write!(buffer, "{}{}", Self::PREFIX, self.0.len()).unwrap();
        self.0.push(doc);
    }

    pub(super) fn fill(self, source: &str, doc: Doc<'a>, mut w: Writer<'a>) -> Option<Doc<'a>> {
        if self.0.is_empty() {
            return Some(doc);
        }
        if source.contains(Self::PREFIX) {
            return None;
        }
        let doc = doc.mark_interpolations(|s| {
            let start = s.find(Self::PREFIX)?;
            let digits = start + Self::PREFIX.len();
            let end = s[digits..]
                .find(|c: char| !c.is_ascii_digit())
                .map_or(s.len(), |n| digits + n);
            let index = s[digits..end].parse::<u32>().ok()?;
            Some(((start..end).into(), index))
        });
        let fragments = self.0.iter().map(|d| w.import_doc(d)).collect::<Vec<_>>();
        let body = w.interpolate(&doc, &fragments)?;
        w.write_fragment(body);
        Some(w.finish())
    }
}

/// The host, including any outer binding group, determines the guest's
/// delimiter and indentation context.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Site {
    Attribute,
    AttributePart,
    Interpolation,
    Inline,
}

impl Site {
    pub(super) fn part(attribute: bool) -> Self {
        if attribute {
            Self::AttributePart
        } else {
            Self::Inline
        }
    }

    pub(super) fn operand(self) -> Self {
        match self {
            Self::Attribute | Self::AttributePart => Self::AttributePart,
            _ => Self::Inline,
        }
    }
}

pub(super) fn pipeline(source: &str) -> Option<(&str, &str)> {
    if !source.contains('|') {
        return None;
    }
    let (head, tail) = split_expression_once(source, "|")?;
    Some((head.trim(), tail))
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
            Dialect::Angular => self.angular_expression(source, Site::Interpolation),
            Dialect::Vue => self.vue_expression(source, Site::Interpolation, true),
            _ => self.operand(source, Site::Inline),
        }
    }

    pub(super) fn operand(
        &self,
        source: &'a str,
        site: Site,
    ) -> Result<Option<Doc<'a>>, EmbeddedError> {
        if source.is_empty() {
            return Ok(None);
        }
        // Decoding HTML references requires knowing the surrounding dialect.
        // Keep unknown references intact, including references inside strings.
        if self.html_layout() && has_character_reference(source) {
            return Ok(None);
        }
        let language = match (self.dialect(), self.typescript, site) {
            (Dialect::Vue, false, Site::Interpolation) => "js-condition",
            (Dialect::Vue, true, Site::Interpolation) => "ts-condition",
            (Dialect::Angular, _, Site::Attribute) => "angular-attribute",
            (Dialect::Angular, _, Site::AttributePart) => "angular-attribute-part",
            (Dialect::Angular, _, Site::Interpolation) => "angular-interpolation",
            (Dialect::Angular, _, Site::Inline) => "angular-expression",
            (_, false, Site::Attribute) => "js-attribute",
            (_, true, Site::Attribute) => "ts-attribute",
            (_, false, Site::AttributePart) => "js-attribute-part",
            (_, true, Site::AttributePart) => "ts-attribute-part",
            (_, false, _) => "js-expression",
            (_, true, _) => "ts-expression",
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
