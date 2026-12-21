use super::{Entry, Formatter, K, Mode, Node, Token, Writer, inside, siblings, text};

impl<'a, const EXTENDED: bool> Formatter<'a, EXTENDED> {
    pub(super) fn compound(&self, w: &mut Writer<'a>, parts: &[Entry]) {
        // A single unchanged source slice is sufficient for a run of simple
        // selectors with canonical gaps. Keep break opportunities on long lines.
        if let [first, ..] = parts
            && let Some(last) = parts.last()
            && (last.span.end - first.span.start) as usize + 2 <= self.width
            && !EXTENDED
            && parts.iter().all(|n| {
                matches!(
                    n.kind,
                    Token(K::Ident | K::Hash | K::Delim('.' | '*' | '&' | '-') | K::Colon)
                )
            })
            && parts.windows(2).all(|pair| {
                let [left, right] = pair else { unreachable!() };
                (left.span.end == right.span.start
                    || self
                        .source
                        .get(left.span.end as usize..right.span.start as usize)
                        == Some(" "))
                    && !(left.kind == Token(K::Colon)
                        && self
                            .text(right.span)
                            .as_bytes()
                            .iter()
                            .any(u8::is_ascii_uppercase))
            })
        {
            w.text(self.text((first.span.start..last.span.end).into()));
            return;
        }
        let mut simple = 0;
        let mut prev: Option<Node<'_>> = None;
        let can_break = siblings(parts).any(|n| {
            if !matches!(n.kind, Token(K::Colon | K::Delim('.'))) {
                simple += 1;
            }
            let before = prev.replace(n);
            before.is_some_and(|p| p.span.end < n.span.start || combinator(n))
        });
        if can_break {
            w.group(false, |w| {
                w.indent(|w| {
                    let mut previous = None;
                    for part in siblings(parts) {
                        if let Some(n) = previous {
                            if combinator(n) && combinator(part) && n.span.end == part.span.start {
                                // Keep multi-character combinators together.
                            } else if combinator(n) {
                                w.space();
                            } else if n.kind == Token(K::Delim('|'))
                                && self.source[..n.span.end as usize].ends_with("||")
                                || part.kind == Token(K::Delim('|'))
                                    && self.source[part.span.start as usize..].starts_with("||")
                            {
                                // The column combinator is distinct from a single namespace separator.
                            } else if combinator(part) || n.span.end < part.span.start {
                                w.line();
                            }
                        }
                        self.component(w, part, previous, Mode::Selector);
                        previous = Some(part);
                    }
                })
            });
        } else if simple > 2 {
            w.indent(|w| self.sequence(w, parts, Mode::Selector));
        } else {
            self.sequence(w, parts, Mode::Selector);
        }
    }

    pub(super) fn selector(&self, w: &mut Writer<'a>, selector: Node<'_>, after_comma: bool) {
        let mut parts = selector.children;
        if after_comma {
            if let Some(comment) = siblings(parts).next()
                && matches!(comment.kind, Token(K::Comment | K::LineComment))
                && !self.newline(selector.span.start, comment.span.start)
            {
                w.space();
                w.literal_text(self.text(comment.span));
                parts = &parts[1..];
            }
            w.hard_line();
        }
        // The parser puts list commas outside the selector region.
        if self.context == super::Context::Keyframes
            && let [only] = parts
            && only.kind == Token(K::Ident)
            && super::one_of(self.text(only.span), &["from", "to"])
        {
            text::lowercase(w, self.text(only.span));
        } else if EXTENDED {
            self.list(w, parts, Mode::Selector);
        } else {
            self.compound(w, parts);
        }
    }

    pub(super) fn custom_selector(&self, w: &mut Writer<'a>, nodes: &[Entry]) {
        // A comment may separate a compound selector or start its own
        // continuation. Preserve both edges as for an ordinary selector.
        if nodes.iter().any(|n| n.kind == Token(K::Comment)) {
            w.literal_text(super::span_text(
                self.source,
                nodes[0].span.start..nodes.last().unwrap().span.end,
            ));
            return;
        }
        let mut parts = siblings(nodes);
        if let (Some(colon), Some(name)) = (parts.next(), parts.next())
            && colon.kind == Token(K::Colon)
            && name.kind == Token(K::Ident)
        {
            w.text(":");
            w.text(self.text(name.span));
            if nodes.len() > 2 {
                w.group(false, |w| {
                    w.indent(|w| {
                        w.line();
                        self.arguments(w, &nodes[2..], Mode::Selector);
                    })
                });
            }
        } else {
            self.list(w, nodes, Mode::Selector);
        }
    }

    pub(super) fn nth(&self, w: &mut Writer<'a>, node: Node<'_>, opener: &'a str) {
        text::lowercase(w, opener);
        let inner = inside(node);
        let mut previous: Option<Node<'_>> = None;
        let mut offset = 0;
        for (i, part) in siblings(inner).enumerate() {
            let start = offset;
            offset += 1 + part.children.len();
            let token = self.text(part.span);
            if let Some(prev) = previous {
                if part.kind == Token(K::Ident) && token.eq_ignore_ascii_case("of") {
                    w.space();
                    self.list(w, &inner[start..], Mode::Selector);
                    break;
                }
                if (token.starts_with('+') || EXTENDED && token.starts_with('-'))
                    && self.text(prev.span).ends_with(['n', 'N'])
                {
                    w.space();
                    w.text(&token[..1]);
                    if token.len() > 1 {
                        w.space();
                        w.text(&token[1..]);
                    }
                    previous = Some(part);
                    continue;
                }
                if prev.span.end < part.span.start
                    || (i > 1 && matches!(prev.kind, Token(K::Delim('+' | '-'))))
                {
                    w.space();
                }
            }
            if EXTENDED
                && let Some((n, b)) = token.rsplit_once('-')
                && n.ends_with(['n', 'N'])
                && !b.is_empty()
                && b.bytes().all(|b| b.is_ascii_digit())
            {
                w.text(n);
                w.text(" - ");
                w.text(b);
            } else {
                if EXTENDED && token.ends_with('N')
                    || !EXTENDED && part.kind == Token(K::Dimension) && token.contains('N')
                {
                    text::lowercase(w, token);
                } else {
                    w.literal_text(token);
                }
            }
            previous = Some(part);
        }
        w.text(")");
    }
}

fn combinator(n: Node<'_>) -> bool {
    matches!(n.kind, Token(K::Delim('>' | '+' | '~')))
}
