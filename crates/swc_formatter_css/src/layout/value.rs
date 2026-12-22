//! Layout at component boundaries. A comma separates groups, while whitespace
//! inside each group can wrap independently. Never split a function's tokens
//! when finding separators in the enclosing list.

use super::{Entry, Formatter, K, Mode, Node, Region, S, Token, Writer, blank_line, siblings};
use swc_next_css_parser::span_text;

pub(super) fn groups(mut parts: &[Entry]) -> impl Iterator<Item = (&[Entry], bool)> {
    std::iter::from_fn(move || {
        if parts.is_empty() {
            return None;
        }
        let mut end = 0;
        for n in siblings(parts) {
            if n.kind == Token(K::Comma) {
                let group = &parts[..end];
                parts = &parts[end + 1..];
                return Some((group, true));
            }
            end += n.children.len() + 1;
        }
        Some((std::mem::take(&mut parts), false))
    })
}

fn comma(parts: &[Entry]) -> bool {
    siblings(parts).any(|n| n.kind == Token(K::Comma))
}

impl Mode {
    pub(super) fn property(name: &str, custom: bool) -> Self {
        if custom || name.eq_ignore_ascii_case("font") {
            Mode::Font
        } else if name.eq_ignore_ascii_case("grid")
            || name
                .get(..13)
                .is_some_and(|s| s.eq_ignore_ascii_case("grid-template"))
        {
            Mode::Grid
        } else {
            Mode::Value
        }
    }
}

impl<'a, const EXTENDED: bool> Formatter<'a, EXTENDED> {
    // A sign after a comma is a continuation in the value layout, even
    // when CSS consumed it as part of one name or dimension.
    pub(super) fn split_list(&self, parts: &[Entry]) -> bool {
        groups(parts).enumerate().any(|(index, (group, _))| {
            let mut items = siblings(group);
            let Some(first) = items.next() else {
                return false;
            };
            if let Some(next) = items.next() {
                return !EXTENDED
                    || next.kind != Region(S::Brackets) && first.kind != Token(K::Delim('.'));
            }
            index != 0
                && matches!(
                    first.kind,
                    Token(K::Ident | K::Number | K::Dimension | K::Percentage)
                )
                && self.text(first.span).starts_with(['-', '+'])
        })
    }

    pub(super) fn value(&self, w: &mut Writer<'a>, name: &str, value: Node<'_>, custom: bool) {
        let mut parts = value.children;
        let mode = Mode::property(name, custom);
        // PostCSS keeps comments between the colon and value with the
        // declaration head. Keep their line breaks and original adjacency.
        let mut first = 0;
        while first + 1 < parts.len() && parts[first].kind == Token(K::Comment) {
            first += 1;
        }
        if first != 0 {
            w.literal_text(span_text(
                self.source,
                value.span.start..parts[first - 1].span.end,
            ));
            parts = &parts[first..];
        }
        // Keep a run of trailing annotations together on a continuation
        // when a multiline head already occupies part of the value line.
        if first != 0
            && parts.last().is_some_and(|n| n.kind == Token(K::Comment))
            && self.newline(value.span.start, parts[0].span.start)
        {
            let count = parts
                .iter()
                .rev()
                .take_while(|e| e.kind == Token(K::Comment))
                .count();
            let (main, tail) = parts.split_at(parts.len() - count);
            if !main.is_empty() && !main.iter().any(|e| e.kind == Token(K::Comment)) {
                w.space();
                self.css_list(w, main, mode);
                w.indent(|w| {
                    w.hard_line();
                    self.words(w, tail, mode, true);
                });
                return;
            }
        }
        if parts.last().is_some_and(|n| n.kind == Token(K::Comment))
            && siblings(parts).any(|n| n.kind == Token(K::Delim('!')))
        {
            w.space();
            self.sequence(w, parts, mode);
            w.literal_text(span_text(
                self.source,
                parts.last().unwrap().span.end..value.span.end,
            ));
            return;
        }
        if name.eq_ignore_ascii_case("composes") || name.eq_ignore_ascii_case("unicode-range") {
            w.space();
            w.group(false, |w| self.sequence(w, parts, mode));
            return;
        }
        let has_comma = comma(parts);
        let split = has_comma && !custom && (name.starts_with('$') || self.split_list(parts));
        let grid = mode == Mode::Grid && {
            let mut end = None;
            siblings(parts).any(|n| {
                end.replace(n.span.end)
                    .is_some_and(|e| self.newline(e, n.span.start))
            })
        };
        if split || grid {
            w.indent(|w| {
                for (part, more) in groups(parts) {
                    w.hard_line();
                    self.words(w, part, mode, true);
                    if more {
                        w.text(",");
                    }
                }
            });
        } else if has_comma && self.trailing_comment(value.span.end) {
            w.group(false, |w| {
                w.indent(|w| {
                    w.line();
                    self.css_list(w, parts, mode);
                })
            });
        } else {
            w.space();
            // A short flat declaration needs no speculative fill or indent.
            let bound =
                name.len() + (value.span.end - value.span.start) as usize + 3 * parts.len() + 3;
            if bound < self.width && mode != Mode::Grid && !has_comma && first == 0 {
                self.words(w, parts, mode, false);
            } else {
                self.css_list(w, parts, mode);
            }
        }
    }

    pub(super) fn css_list(&self, w: &mut Writer<'a>, parts: &[Entry], mode: Mode) {
        if mode == Mode::Media {
            w.group(false, |w| {
                w.indent(|w| {
                    for (part, more) in groups(parts) {
                        self.media(w, part, false);
                        if more {
                            w.text(",");
                            w.line();
                        }
                    }
                })
            });
        } else if mode == Mode::Selector {
            if comma(parts) {
                w.group(false, |w| w.indent(|w| self.arguments(w, parts, mode)));
            } else {
                self.compound(w, parts);
            }
        } else if comma(parts) {
            w.group(false, |w| {
                w.indent(|w| {
                    w.fill(|w| {
                        let mut first = true;
                        for (group, more) in groups(parts) {
                            if !first {
                                w.fill_entry(|w| w.line());
                            }
                            first = false;
                            w.fill_entry(|w| {
                                if EXTENDED
                                    && (mode == Mode::Object
                                        || mode == Mode::Directive
                                            && !more
                                            && group
                                                .last()
                                                .is_some_and(|n| n.kind == Token(K::RParen)))
                                {
                                    self.sequence(w, group, mode);
                                } else if mode == Mode::Import && self.short_url_import(group) {
                                    w.group(false, |w| w.fill(|w| self.row(w, group, mode, true)));
                                } else {
                                    self.words(w, group, mode, true);
                                }
                                if more {
                                    w.text(",");
                                }
                            });
                        }
                    })
                })
            });
        } else if mode == Mode::Import && self.short_url_import(parts) {
            w.group(false, |w| w.fill(|w| self.row(w, parts, mode, true)));
        } else {
            self.words(w, parts, mode, true);
        }
    }

    // A single modifier continues the url() group at its current
    // indentation. Longer queries have a separate continuation level.
    fn short_url_import(&self, parts: &[Entry]) -> bool {
        let mut nodes = siblings(parts);
        matches!((nodes.next(), nodes.next(), nodes.next()), (Some(url), Some(modifier), None)
            if modifier.kind != Token(K::Comment)
                && (url.kind == Token(K::Url)
                    || url.kind == Region(S::Function) && self.text(url.children[0].span).eq_ignore_ascii_case("url(")))
    }

    fn media(&self, w: &mut Writer<'a>, parts: &[Entry], feature: bool) {
        let mut prev: Option<Node<'_>> = None;
        let mut feature_name = feature;
        for n in siblings(parts) {
            if let Some(p) = prev {
                let gap = span_text(self.source, p.span.end..n.span.start);
                if feature
                    && gap.contains(['\r', '\n'])
                    && (n.kind == Token(K::Comment) || p.kind == Token(K::Comment))
                {
                    w.literal_text(gap);
                } else if n.kind != Token(K::Colon)
                    && !(matches!(p.kind, Token(K::Delim('>' | '<')))
                        && n.kind == Token(K::Delim('='))
                        && gap.is_empty())
                    && (!gap.is_empty()
                        || (p.kind == Token(K::Colon) && n.kind != Token(K::Comment))
                        || p.kind == Region(S::Parentheses)
                        || matches!(n.kind, Token(K::Delim('>' | '<' | '=')))
                        || matches!(p.kind, Token(K::Delim('>' | '<' | '='))))
                {
                    w.space();
                }
            }
            if n.kind == Region(S::Parentheses) {
                w.text("(");
                let inner = super::inside(n);
                let pad = feature && !inner.is_empty();
                if pad && n.span.start + 1 < inner[0].span.start {
                    w.space();
                }
                self.media(w, inner, true);
                if pad && inner.last().unwrap().span.end + 1 < n.span.end {
                    w.space();
                }
                w.text(")");
            } else if n.kind == Token(K::Ident)
                && feature_name
                && !self.text(n.span).starts_with("--")
            {
                super::text::lowercase(w, self.text(n.span));
            } else {
                self.component(w, n, prev, Mode::Media);
            }
            feature_name &= n.kind == Token(K::Comment);
            prev = Some(n);
        }
    }

    pub(super) fn group_contents(
        &self,
        w: &mut Writer<'a>,
        opener: &str,
        inner: &[Entry],
        mode: Mode,
    ) {
        if inner.is_empty() {
            return;
        }
        if opener.eq_ignore_ascii_case("url(") {
            self.sequence(w, inner, mode);
            return;
        }
        // A literal newline inside a comment must not force the commas
        // and parentheses of an otherwise short call onto separate lines.
        if mode == Mode::Value
            && let Some(last) = inner.last()
            && last.kind == Token(K::Comment)
            && (last.span.end - inner[0].span.start) as usize + opener.len() + inner.len() * 2
                < self.width
            && self.newline(last.span.start, last.span.end)
        {
            for (group, more) in groups(inner) {
                self.words(w, group, mode, false);
                if more {
                    w.text(", ");
                }
            }
            return;
        }
        let force =
            mode == Mode::Selector && opener.eq_ignore_ascii_case("selector(") && comma(inner);
        w.group(force, |w| {
            w.indent(|w| {
                w.soft_line();
                self.arguments(w, inner, mode);
            });
            w.soft_line();
        });
    }

    pub(super) fn arguments(&self, w: &mut Writer<'a>, inner: &[Entry], mode: Mode) {
        let mut preserve_blank = false;
        let mut offset = 0;
        for (group, more) in groups(inner) {
            if offset != 0 {
                let prev = inner[offset - 1].span;
                if preserve_blank
                    && group
                        .first()
                        .is_some_and(|n| blank_line(span_text(self.source, prev.end..n.span.start)))
                {
                    w.hard_line();
                    w.hard_line();
                } else {
                    w.line();
                }
            }
            offset += group.len() + 1;
            if mode == Mode::Selector {
                self.compound(w, group);
            } else if let Some(only) = siblings(group).next()
                && group.len() == 1 + only.children.len()
            {
                preserve_blank = false;
                self.single_value(w, only, mode, if more { "," } else { "" });
                continue;
            } else {
                preserve_blank = true;
                self.words(w, group, mode, true);
            }
            if more {
                w.text(",");
            }
        }
    }

    pub(super) fn words(&self, w: &mut Writer<'a>, parts: &[Entry], mode: Mode, wrap: bool) {
        if parts.is_empty() {
            return;
        }
        if matches!(
            mode,
            Mode::Condition | Mode::Feature | Mode::Directive | Mode::Arguments | Mode::Map
        ) {
            let mut list = siblings(parts);
            if let (Some(first), Some(second), None) = (list.next(), list.next(), list.next())
                && second.kind == Region(S::Parentheses)
                && self.text(first.span).eq_ignore_ascii_case("not")
            {
                w.text(self.text(first.span));
                w.space();
                self.component(w, second, Some(first), mode);
                return;
            }
            if let [key, colon, body @ ..] = parts
                && key.kind == Token(K::Variable)
                && colon.kind == Token(K::Colon)
                && let mut items = siblings(body)
                && let (Some(map), None) = (items.next(), items.next())
                && map.kind == Region(S::Parentheses)
            {
                w.text(self.text(key.span));
                w.text(": ");
                self.component(w, map, None, mode);
                return;
            }
        }
        if mode == Mode::Grid {
            let mut previous: Option<Node<'_>> = None;
            for part in siblings(parts) {
                if let Some(prev) = previous {
                    if self.newline(prev.span.end, part.span.start) {
                        w.hard_line();
                    } else if prev.span.end < part.span.start {
                        w.space();
                    }
                }
                self.component(w, part, previous, mode);
                previous = Some(part);
            }
            return;
        }
        if let Some(only) = siblings(parts).next()
            && parts.len() == 1 + only.children.len()
        {
            self.component(w, only, None, mode);
        } else if !wrap {
            self.row(w, parts, mode, false);
        } else {
            w.group(false, |w| {
                w.indent(|w| w.fill(|w| self.row(w, parts, mode, true)))
            });
        }
    }

    fn row(&self, w: &mut Writer<'a>, parts: &[Entry], mode: Mode, wrap: bool) {
        let mut prev = None;
        let mut nodes = self.components(parts, mode).peekable();
        // Inside an at-rule, a value following a comment is a continuation
        // of the list item. In a plain style rule it aligns with the comment.
        let mut leading_comments = mode == Mode::Value && self.context == super::Context::Normal;
        while let Some(node) = nodes.next() {
            let mut write = |w: &mut Writer<'a>| {
                let mut n = node;
                loop {
                    self.component(w, n, prev, mode);
                    leading_comments &= n.kind == Token(K::Comment);
                    let before = prev.replace(n);
                    let Some(&next) = nodes.peek() else {
                        return;
                    };
                    if self.space(mode, before, n, next, || nodes.clone().nth(1)) {
                        let attached = matches!(next.kind, Token(K::Delim('+' | '-' | '*' | '/')))
                            || EXTENDED
                                && mode == Mode::Math
                                && n.kind == Token(K::Delim('-'))
                                && next.kind == Region(S::Function)
                            || n.kind == Token(K::Colon)
                                && mode == Mode::Feature
                                && next.kind == Region(S::Function)
                            || !EXTENDED
                                && matches!(
                                    next.kind,
                                    Token(K::Dimension | K::Number | K::Percentage)
                                )
                                && self.text(next.span).starts_with(['+', '-']);
                        if wrap && !attached {
                            return;
                        }
                        w.space();
                    }
                    n = nodes.next().unwrap();
                }
            };
            if wrap {
                w.fill_entry(write);
                if nodes.peek().is_some() {
                    w.fill_entry(|w| {
                        if leading_comments {
                            w.dedent(|w| w.line());
                        } else {
                            w.line();
                        }
                    });
                }
            } else {
                write(w);
            }
        }
    }

    // CSS tokenizes a leading sign as part of a number. Split a binary
    // operator after a function for layout, but never inside a calc sum.
    fn components<'t>(
        &self,
        parts: &'t [Entry],
        mode: Mode,
    ) -> impl Iterator<Item = Node<'t>> + Clone {
        let mut list = siblings(parts).peekable();
        let mut after_function = false;
        let mut operand = None;
        std::iter::from_fn(move || {
            if let Some(n) = operand.take() {
                return Some(n);
            }
            let mut n = list.next()?;
            if mode == Mode::Feature
                && n.kind == Region(S::Function)
                && super::one_of(self.text(n.children[0].span), &["and(", "or("])
            {
                let mut group = n;
                group.kind = Region(S::Parentheses);
                group.span.start = n.children[0].span.end - 1;
                operand = Some(group);
                n.kind = Token(K::Ident);
                n.span.end = group.span.start;
                n.children = &[];
            } else if n.kind == Token(K::Number) {
                if after_function
                    && matches!(mode, Mode::Value | Mode::Map)
                    && self.text(n.span).starts_with('+')
                {
                    let mut value = n;
                    value.span.start += 1;
                    operand = Some(value);
                    n.span.end = n.span.start + 1;
                    n.kind = Token(K::Delim('+'));
                } else if let Some(dot) = list.peek()
                    && dot.kind == Token(K::Delim('.'))
                    && n.span.end == dot.span.start
                {
                    // PostCSS accepts a trailing decimal point before the
                    // exponent or at the end of a number. Do not merge units.
                    let end = dot.span.end;
                    if let Some(exp) = list.clone().nth(1) {
                        let text = self.text(exp.span);
                        if exp.kind == Token(K::Ident)
                            && exp.span.start == end
                            && text.starts_with(['e', 'E'])
                            && text.len() > 1
                            && text[1..].bytes().all(|b| b.is_ascii_digit())
                        {
                            n.span.end = exp.span.end;
                            list.nth(1);
                        }
                    } else {
                        n.span.end = end;
                        list.next();
                    }
                }
            }
            after_function = n.kind == Region(S::Function);
            Some(n)
        })
    }

    fn space<'t>(
        &self,
        mode: Mode,
        before: Option<Node<'t>>,
        n: Node<'t>,
        next: Node<'t>,
        after: impl Fn() -> Option<Node<'t>>,
    ) -> bool {
        let gap = n.span.end < next.span.start;
        match (n.kind, next.kind) {
            (Region(S::Parentheses), Region(S::Function)) if mode == Mode::Feature => true,
            (Token(K::Ident), Region(S::Parentheses))
                if mode == Mode::Feature
                    && super::one_of(self.text(n.span), &["not", "and", "or"]) =>
            {
                true
            }
            (_, Token(K::Colon)) => false,
            (Token(K::Colon), _) => true,
            (Token(K::Delim('!')), _) if self.text(next.span).eq_ignore_ascii_case("important") => {
                false
            }
            (_, Token(K::Delim('!'))) if mode != Mode::Directive => true,
            (Token(K::Delim('!')), Token(K::Comment)) => gap,
            (Token(K::Comment), _) if before.is_some_and(|b| b.kind == Token(K::Delim('!'))) => gap,
            (Token(K::Comment), _) | (_, Token(K::Comment)) => true,
            (Token(K::Delim('/')), _) if mode == Mode::Font => before.is_some_and(|b| {
                b.span.end < n.span.start && (gap || b.kind == Region(S::Function))
            }),
            (Region(S::Brackets), Token(K::Delim('/'))) if EXTENDED => true,
            (Token(K::Delim('/')), _)
                if EXTENDED && before.is_some_and(|n| n.kind == Region(S::Brackets)) =>
            {
                true
            }
            (Region(S::Function), Token(K::Number))
                if matches!(mode, Mode::Value | Mode::Map)
                    && self.text(next.span).starts_with('+') =>
            {
                true
            }
            (_, Token(K::Delim('+' | '/')))
                if matches!(mode, Mode::Value | Mode::Map)
                    && (n.kind == Region(S::Function)
                        || after().is_some_and(|b| b.kind == Region(S::Function))) =>
            {
                true
            }
            (Token(K::Delim('+' | '/')), _)
                if matches!(mode, Mode::Value | Mode::Map)
                    && (next.kind == Region(S::Function)
                        || before.is_some_and(|b| b.kind == Region(S::Function))) =>
            {
                true
            }
            (_, Token(K::Delim('/'))) | (Token(K::Delim('/')), _) if mode == Mode::Math => true,
            (Token(K::Delim('-')), Region(S::Parentheses))
                if !EXTENDED
                    && before.is_some_and(|b| {
                        matches!(b.kind, Token(K::Number) | Region(S::Parentheses))
                    }) =>
            {
                true
            }
            (Token(K::String), Region(S::Function)) | (Region(S::Function), Token(K::String))
                if mode == Mode::Value =>
            {
                true
            }
            (Token(K::Delim('+')), Token(K::Dimension))
                if before.is_none()
                    && self.source[..n.span.start as usize]
                        .trim_end_matches(super::CSS_SPACE)
                        .ends_with(',') =>
            {
                false
            }
            (Region(S::Interpolation), Token(K::Delim('*')))
            | (Token(K::Delim('*')), Region(S::Interpolation))
                if EXTENDED =>
            {
                gap
            }
            (Token(K::Delim('-' | '+')), Region(S::Parentheses)) if EXTENDED => {
                gap && before
                    .is_some_and(|p| !matches!(p.kind, Token(K::Delim('+' | '-' | '/' | '*'))))
            }
            (_, Token(K::Delim('*'))) if EXTENDED && mode == Mode::Directive => gap,
            (_, Token(K::Delim('*'))) | (Token(K::Delim('*')), _) if mode != Mode::Attribute => {
                true
            }
            (_, Token(K::Delim('+'))) if mode == Mode::Directive => true,
            (Token(K::Delim('+')), _) if mode == Mode::Directive => true,
            (Region(S::Parentheses), Token(K::Delim('=' | '>' | '<'))) => true,
            (Region(S::Parentheses), Token(K::Ident)) => {
                gap || mode == Mode::Feature
                    || (mode == Mode::Value
                        && !before.is_some_and(|b| {
                            matches!(b.kind, Token(K::Delim('$' | '@')))
                                && b.span.end == n.span.start
                        }))
            }
            (Region(S::Function), Token(K::Ident)) if mode == Mode::Import => true,
            (_, Token(K::Delim('.'))) if matches!(mode, Mode::Arguments | Mode::Map) => false,
            _ => gap,
        }
    }
}
