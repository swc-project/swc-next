//! Astro component tags and embedded content.
use super::*;

/// Astro's tokenizer can leave RCDATA inside an expression, even inside
/// a quoted string. Once it does, line breaks can change how it interprets
/// the rest of the document. Keep the original input across that boundary.
pub(super) fn has_ambiguous_rcdata(root: Node<'_>, source: &str) -> bool {
    for (index, entry) in root.children.iter().enumerate() {
        if !matches!(
            entry.kind,
            R(S::Element(Namespace::Html | Namespace::MathMl))
        ) {
            continue;
        }
        let (element, _) = split(&root.children[index..]).unwrap();
        let Some((tag, body)) = split(element.children) else {
            continue;
        };
        let name = tag.tag_name(source);
        if matches!(name, "title" | "textarea")
            && siblings(body)
                .any(|n| n.kind == R(S::Interpolation) && contains_end_tag(n.text(source), name))
        {
            return true;
        }
    }
    false
}

fn contains_end_tag(expression: &str, name: &str) -> bool {
    expression.split("</").skip(1).any(|tail| {
        let Some((candidate, rest)) = tail.as_bytes().split_at_checked(name.len()) else {
            return false;
        };
        candidate.eq_ignore_ascii_case(name.as_bytes())
            && rest
                .first()
                .is_some_and(|&b| matches!(b, b'>' | b'/') || b.is_ascii_whitespace())
    })
}

pub(super) fn doctype<'a>(source: &'a str, w: &mut Writer<'a>) {
    if let Some(tail) = source
        .get(9..)
        .and_then(|s| s.trim_start().strip_suffix('>'))
        && tail
            .get(..4)
            .is_some_and(|s| s.eq_ignore_ascii_case("html"))
    {
        w.text("<!doctype html");
        w.text(&tail[4..]);
        w.text(">");
    } else {
        w.literal_text(source);
    }
}

impl<'a> Formatter<'a, '_> {
    pub(super) fn astro_self_closing(&self, tag: Node<'_>) -> bool {
        let name = tag.tag_name(self.source);
        if matches!(name, "script" | "style") {
            return false;
        }
        name.starts_with(char::is_uppercase)
            || name.contains('.')
            || tag.attribute(self.source, "set:html").is_some()
            || tag.attribute(self.source, "set:text").is_some()
    }

    pub(super) fn astro_sass(&self, raw: &'a str) -> Doc<'a> {
        let text = self
            .dedent_prose(raw)
            .trim_start_matches(['\r', '\n'])
            .trim_ascii_end();
        let mut w = Writer::new(self.context.allocator());
        let mut blank = false;
        for (i, line) in text.lines().enumerate() {
            if line.trim_ascii().is_empty() {
                blank = true;
                continue;
            }
            if i > 0 {
                w.hard_line();
            }
            if blank {
                w.hard_line();
            }
            w.text(line);
            blank = false;
        }
        w.finish()
    }
}

// In Astro an explicit space at an inline boundary must survive a line break.
pub(super) fn content_edges(
    contents: &str,
    adjacent_text: bool,
) -> (children::Edge, children::Edge) {
    use children::Edge;
    let start = contents.trim_start_matches([' ', '\t']);
    let end = contents.trim_end_matches([' ', '\t']);
    // Wrapping an inline link against adjacent prose can insert a visible
    // space before the next word or punctuation.
    let tight = if adjacent_text {
        Edge::None
    } else {
        Edge::Soft
    };
    let lead = if start.len() < contents.len() && !start.starts_with(['\r', '\n']) {
        Edge::AstroLeading
    } else {
        tight
    };
    let tail = if end.len() < contents.len() && !end.ends_with(['\r', '\n']) {
        Edge::AstroTrailing
    } else {
        tight
    };
    (lead, tail)
}

pub(super) fn class_names<'a>(value: &'a str, w: &mut Writer<'a>) {
    for (i, line) in value.trim_ascii().lines().enumerate() {
        let names = line.trim_ascii_start();
        if i > 0 {
            w.literal_line();
            w.text(&line[..line.len() - names.len()]);
        }
        for (idx, word) in names.split_ascii_whitespace().enumerate() {
            if idx > 0 {
                w.space();
            }
            w.text(word);
        }
    }
}

// An explicit horizontal gap is the source form of a broken inline edge.
// Keep it atomic when reading it back, just as when writing the edge.
pub(super) fn explicit_gap(raw: &str) -> Option<&str> {
    let inner = raw.strip_prefix('{')?.strip_suffix('}')?.trim_ascii();
    horizontal_gap(inner)
}

fn horizontal_gap(inner: &str) -> Option<&str> {
    let text = syntax::unquote(inner);
    if text.len() == inner.len() || text.is_empty() {
        return None;
    }
    text.bytes()
        .all(|b| matches!(b, b' ' | b'\t'))
        .then_some(text)
}

// Layout whitespace and comment-only braces belong to the template.
pub(super) fn host_expression<'a>(raw: &'a str, w: &mut Writer<'a>) -> bool {
    let Some(inner) = raw.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
        return false;
    };
    let text = inner.trim_ascii();
    if let Some(gap) = horizontal_gap(text) {
        w.text("{\"");
        w.text(gap);
        w.text("\"}");
        return true;
    }
    if let Some(rest) = text.strip_prefix("/*")
        && rest
            .split_once("*/")
            .is_some_and(|(_, tail)| tail.is_empty())
    {
        w.text("{");
        w.literal_text(text);
        w.text("}");
        return true;
    }
    if !text.starts_with("//")
        || !text
            .lines()
            .all(|line| line.trim_start().starts_with("//") || line.trim().is_empty())
    {
        return false;
    }
    w.text("{");
    w.indent(|w| {
        for line in text.lines() {
            if !line.trim().is_empty() {
                w.hard_line();
                w.text(line.trim());
            }
        }
    });
    w.hard_line();
    w.text("}");
    true
}

impl<'a> Formatter<'a, '_> {
    pub(super) fn astro_markup_expression(
        &self,
        node: Node<'_>,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let raw = node.text(self.source);
        let inner = raw.strip_prefix('{').and_then(|s| s.strip_suffix('}'));
        if let Some(inner) = inner
            && let Some(doc) = self.astro_tsx(node, inner)?
        {
            w.text("{");
            w.write_doc(&doc);
            w.text("}");
            return Ok(());
        }
        // Astro attribute names and shorthands need not be legal JSX.
        // A JS piece on either side of markup need not be an expression.
        let mut elements = siblings(node.children).filter(|n| matches!(n.kind, R(S::Element(_))));
        if let Some(only) = elements.next()
            && elements.next().is_none()
            && !only.damaged
            && inner.is_some_and(|s| s.trim_ascii() == only.text(self.source))
        {
            w.text("{");
            self.element(only, Position::default(), w)?;
            w.text("}");
            return Ok(());
        }
        for n in siblings(node.children) {
            if matches!(n.kind, R(S::Element(_))) && !n.damaged {
                self.element(n, Position::default(), w)?;
            } else {
                w.literal_text(n.text(self.source));
            }
        }
        Ok(())
    }

    // Only adjacent elements form an implicit fragment, never two JS operands.
    // Keep the original expression borrowed when it is already valid TSX.
    fn astro_tsx(&self, node: Node<'_>, inner: &'a str) -> Result<Option<Doc<'a>>, EmbeddedError> {
        let mut tsx = Tsx {
            source: self.source,
            cursor: node.span.start + 1,
            text: String::new(),
            slots: expression::Slots::default(),
        };
        let mut children = node.children;
        let mut fragment = false;
        while let Some((element, tail)) = split(children) {
            let entries = &children[..children.len() - tail.len()];
            children = tail;
            if !matches!(element.kind, R(S::Element(_))) {
                continue;
            }
            let adjacent = children.first().is_some_and(|next| {
                matches!(next.kind, R(S::Element(_))) && next.span.start == element.span.end
            });
            if adjacent && !fragment {
                tsx.copy_to(element.span.start).push_str("<>");
            }
            if !self.tsx_element(entries, &mut tsx)? {
                return Ok(None);
            }
            if !adjacent && fragment {
                tsx.copy_to(element.span.end).push_str("</>");
            }
            fragment = adjacent;
        }
        let source = if tsx.text.is_empty() {
            inner
        } else {
            tsx.copy_to(node.span.end - 1);
            self.context.allocator().alloc_str(&tsx.text)
        };
        let Some(doc) = self.guest("tsx-expression", source, InputKind::Fragment)? else {
            return Ok(None);
        };
        Ok(tsx
            .slots
            .fill(inner, doc, Writer::new(self.context.allocator())))
    }

    // Walk the flattened region once. A slot owns its whole subtree, including
    // both tags when JSX layout could add whitespace to a preserved body.
    fn tsx_element(
        &self,
        mut entries: &[syntax::Entry],
        tsx: &mut Tsx<'a>,
    ) -> Result<bool, EmbeddedError> {
        let mut start_tag = None;
        while let Some((entry, rest)) = split(entries) {
            entries = &entries[1..];
            match entry.kind {
                R(S::Element(namespace)) => {
                    let Some((tag, body)) = split(entry.children) else {
                        continue;
                    };
                    start_tag = Some(tag);
                    if !body.is_empty() && self.preserve_body(tag, namespace, false) {
                        if entry.damaged {
                            return Ok(false);
                        }
                        let mut w = Writer::new(self.context.allocator());
                        self.element(entry, Position::default(), &mut w)?;
                        tsx.slot(entry, w.finish());
                        entries = rest;
                    }
                }
                // A slash attached to an unquoted value belongs to that value.
                // The TSX closing marker then needs its own slash.
                T(K::VoidTagEnd | K::SelfClosingTagEnd) if entry.text(self.source) == ">" => {
                    tsx.copy_to(entry.span.start).push_str(" /");
                }
                R(S::AttributeValue) => {
                    let value = entry.text(self.source);
                    if !value.starts_with(['"', '\'', '`', '{']) {
                        if value.contains('"') {
                            return Ok(false);
                        }
                        let text = tsx.copy_to(entry.span.start);
                        text.push('"');
                        text.push_str(value);
                        text.push('"');
                        tsx.cursor = entry.span.end;
                    }
                }
                R(S::Attribute | S::Directive) if entry.text(self.source).starts_with('{') => {
                    let Some(expr) = entry.find(R(S::Interpolation)) else {
                        continue;
                    };
                    let Some(body) = expr.find(T(K::Expression)) else {
                        continue;
                    };
                    let name = body.text(self.source).trim();
                    if name.is_empty()
                        || !name
                            .chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$'))
                    {
                        continue;
                    }
                    let mut w = Writer::new(self.context.allocator());
                    w.text("{");
                    w.text(name);
                    w.text("}");
                    tsx.slot(entry, w.finish());
                    entries = rest;
                }
                T(K::RawText) if let Some(tag) = start_tag => {
                    let Some(doc) = self.raw_content(tag, entry.text(self.source), false)? else {
                        return Ok(false);
                    };
                    let mut w = Writer::new(self.context.allocator());
                    w.break_parent();
                    w.write_doc(&doc);
                    tsx.slot(entry, w.finish());
                }
                _ => {}
            }
        }
        Ok(true)
    }
}

/// Source ranges replaced by markup Docs are opaque to the TSX producer.
struct Tsx<'a> {
    source: &'a str,
    cursor: u32,
    text: String,
    slots: expression::Slots<'a>,
}

impl<'a> Tsx<'a> {
    fn copy_to(&mut self, offset: u32) -> &mut String {
        self.text
            .push_str(&self.source[self.cursor as usize..offset as usize]);
        self.cursor = offset;
        &mut self.text
    }

    fn slot(&mut self, node: Node<'_>, doc: Doc<'a>) {
        self.copy_to(node.span.start);
        let raw = node.kind == T(K::RawText);
        if raw {
            self.text.push('\n');
        }
        self.slots.push(&mut self.text, doc);
        if raw {
            self.text.push('\n');
        }
        self.cursor = node.span.end;
    }
}
