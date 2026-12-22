//! SCSS and Less operator spacing, interpolation and literal spelling.

use super::{
    CSS_SPACE, Entry, Formatter, K, Mode, Node, Region, S, Token, Writer, inside, siblings,
    span_text, text,
};
use crate::{Dialect, syntax::Kind};

#[derive(Clone, Copy)]
enum Gap {
    None,
    Space,
    FixedSpace,
    Plus,
    Line,
    HardLine,
}

impl Gap {
    fn space_if(space: bool) -> Self {
        if space { Self::Space } else { Self::None }
    }

    fn separates_words(self) -> bool {
        matches!(self, Self::Space | Self::Plus)
    }
}

pub(super) fn comment(entry: &Entry) -> bool {
    matches!(entry.kind, Token(K::Comment | K::LineComment))
}

pub(super) fn strip_comma(parts: &[Entry]) -> &[Entry] {
    match parts.split_last() {
        Some((n, rest)) if n.kind == Token(K::Comma) && !rest.is_empty() => rest,
        _ => parts,
    }
}

impl<'a, const EXTENDED: bool> Formatter<'a, EXTENDED> {
    pub(super) fn interpolation(&self, w: &mut Writer<'a>, node: Node<'_>, mode: Mode) {
        let inner = inside(node);
        let text = self.text(node.span);
        if mode == Mode::Url {
            w.literal_text(text);
            return;
        }
        if mode == Mode::Selector {
            let open = self.text(node.children[0].span);
            w.text(open);
            if text[open.len()..].starts_with(CSS_SPACE) {
                w.space();
            }
            self.sequence(w, inner, Mode::Object);
            if text[..text.len() - 1].ends_with(CSS_SPACE) {
                w.space();
            }
            w.text("}");
            return;
        }
        let call = self.source[node.span.end as usize..].starts_with('(');
        if !call
            && matches!(inner, [n] if matches!(n.kind, Token(K::Variable | K::Ident | K::AtKeyword))
            && n.span.start == node.span.start + 2 && n.span.end + 1 == node.span.end)
        {
            w.text(self.text(node.span));
            return;
        }
        w.text("#{");
        let write = |w: &mut Writer<'a>| {
            if let [note, rest @ ..] = inner
                && note.kind == Token(K::Comment)
                && !rest.is_empty()
            {
                w.literal_text(self.text(note.span));
                w.space();
                self.sequence(w, rest, Mode::Object);
            } else {
                self.sequence(w, inner, Mode::Object);
            }
        };
        if !self.flat
            && matches!(
                mode,
                Mode::Value | Mode::Arguments | Mode::Font | Mode::Condition
            )
            && siblings(inner).any(|n| n.kind == Region(S::Function))
        {
            // A suffix after '}' cannot break an inner call's argument list.
            w.indent(|w| w.fill(|w| w.fill_entry(write)));
        } else if inner.iter().any(|n| n.kind == Token(K::LineComment)) {
            w.indent(write);
        } else {
            w.group(false, write);
        }
        if call {
            w.space();
        }
        w.text("}");
    }

    pub(super) fn less_signature(&self, w: &mut Writer<'a>, nodes: &[Entry]) {
        if nodes.len() > 1 && !nodes.iter().any(comment) {
            w.group(false, |w| {
                w.indent(|w| self.signature_parts(w, nodes, true))
            });
        } else {
            self.signature_parts(w, nodes, false);
        }
    }

    fn signature_parts(&self, w: &mut Writer<'a>, nodes: &[Entry], wrap: bool) {
        let Some(first) = nodes.first() else { return };
        // Keep adjacent source text together until a break or a rewritten
        // literal. A same-line `and` keeps the whitespace before it.
        let mut start = first.span.start;
        let mut end = start;
        let mut guard = false;
        for node in siblings(nodes) {
            let keyword = (node.kind == Token(K::Ident)).then(|| self.text(node.span));
            if end < node.span.start
                && (keyword != Some("and") || self.newline(end, node.span.start))
            {
                w.literal_text(span_text(self.source, start..end));
                if wrap {
                    w.line();
                } else {
                    w.space();
                }
                start = node.span.start;
            }
            guard |= keyword == Some("when");
            if !node.children.is_empty() {
                start = if guard {
                    self.less_argument_edits::<false>(w, node, start)
                } else {
                    self.less_argument_edits::<true>(w, node, start)
                };
            }
            end = node.span.end;
        }
        w.literal_text(span_text(self.source, start..end));
    }

    pub(super) fn less_argument(&self, w: &mut Writer<'a>, node: Node<'_>) {
        let start = self.less_argument_edits::<true>(w, node, node.span.start);
        w.literal_text(span_text(self.source, start..node.span.end));
    }

    // A binding preserves bare numbers. A guard normalizes them as expressions.
    // Return the start of the unwritten suffix so the signature can extend it
    // across sibling nodes without splitting the source into separate Docs.
    fn less_argument_edits<const BINDING: bool>(
        &self,
        w: &mut Writer<'a>,
        node: Node<'_>,
        mut start: u32,
    ) -> u32 {
        // A semicolon makes commas part of the value instead of argument
        // separators. Inspect the top level only if the call has a string.
        let mut separator = None;
        let mut nested_end = 0;
        for (i, part) in node.children.iter().enumerate() {
            if matches!(
                part.kind,
                Region(S::Function | S::Parentheses | S::Brackets)
            ) {
                nested_end = nested_end.max(part.span.end);
                continue;
            }
            if !matches!(part.kind, Token(K::String | K::Dimension))
                && (BINDING || part.kind != Token(K::Number))
            {
                continue;
            }
            let text = self.text(part.span);
            if part.kind == Token(K::Number) && text.as_bytes().iter().all(u8::is_ascii_digit) {
                continue;
            }
            w.literal_text(span_text(self.source, start..part.span.start));
            if matches!(part.kind, Token(K::Dimension | K::Number)) {
                text::number(w, text, BINDING);
            } else {
                let prev = node.children[..i].last().map(|n| n.kind);
                let next = node.children.get(i + 1).map(|n| n.kind);
                let delimiter = *separator.get_or_insert_with(|| {
                    if siblings(node.children).any(|n| n.kind == Token(K::Semicolon)) {
                        Token(K::Semicolon)
                    } else {
                        Token(K::Comma)
                    }
                });
                let scalar = part.span.start >= nested_end
                    && (prev == Some(delimiter)
                        || matches!(prev, Some(Token(K::Function | K::LParen | K::Colon))))
                    && (next == Some(delimiter) || next == Some(Token(K::RParen)));
                self.less_string(w, text, prev, BINDING && !scalar);
            }
            start = part.span.end;
        }
        start
    }

    pub(super) fn less_string(
        &self,
        w: &mut Writer<'a>,
        value: &'a str,
        previous: Option<Kind>,
        composite: bool,
    ) {
        let quote = if self.options.single_quote { "'" } else { "\"" };
        let inner = &value[1..value.len() - 1];
        // Less substitutes the raw contents of a variable or property. The
        // receiving string needs its delimiter and the source needs its escapes,
        // even when only one side is selected. The ~ operator strips the
        // delimiters, so only the contents of an escaped string are observable.
        let quoted = previous != Some(Token(K::Delim('~')));
        if value.starts_with('`')
            || value.starts_with(quote)
            || quoted && composite
            || inner.bytes().enumerate().any(|(i, byte)| match byte {
                b'\'' | b'"' => true,
                b'@' | b'$' if quoted => inner.as_bytes().get(i + 1) == Some(&b'{'),
                _ => false,
            })
        {
            w.literal_text(value);
        } else {
            w.text(quote);
            w.literal_text(inner);
            w.text(quote);
        }
    }

    // Resolve syntax before layout. A break can replace a space but cannot
    // change which tokens touch, or turn a signed operand into an operator.
    fn dialect_parts<'t>(
        &self,
        parts: &'t [Entry],
        mode: Mode,
    ) -> impl Iterator<Item = (Gap, Node<'t>)> + Clone {
        let mut previous: Option<Node<'t>> = None;
        let mut before = None;
        let mut nodes = siblings(parts);
        let mut operator = false;
        std::iter::from_fn(
            #[inline(always)]
            move || {
                loop {
                    let mut node = nodes.next()?;
                    let separator = if let Some(prev) = previous {
                        let scss = self.options.dialect == Dialect::Scss;
                        let gap = prev.span.end < node.span.start;
                        // A decimal point may precede the three dots of a rest argument.
                        if scss
                            && node.kind == Token(K::Delim('.'))
                            && prev.kind == Token(K::Number)
                            && !gap
                            && (!self.source[node.span.start as usize..].starts_with("...")
                                || self.source[node.span.start as usize..].starts_with("...."))
                            && nodes.clone().next().is_none_or(|n| {
                                n.span.start > node.span.end || n.kind == Token(K::Delim('.'))
                            })
                        {
                            continue;
                        }
                        let left = matches!(prev.kind, Region(S::Function))
                            || prev.kind == Token(K::Variable) && scss
                            || prev.kind == Token(K::AtKeyword) && gap;
                        let separator = if prev.kind == Token(K::LineComment) {
                            operator = false;
                            Gap::HardLine
                        } else if prev.kind == Token(K::Comment)
                            && matches!(node.kind, Token(K::Delim('+' | '-')))
                        {
                            // A sign attached to the end of a comment is binary.
                            // Whitespace here could turn it into a signed list item.
                            Gap::space_if(gap)
                        } else if operator {
                            operator = false;
                            Gap::space_if(node.kind != Region(S::Interpolation) || gap)
                        } else if node.kind == Token(K::Number)
                            && self.text(node.span).starts_with('+')
                            && left
                            && mode != Mode::Math
                        {
                            node.span.start += 1;
                            Gap::Plus
                        } else if let Token(K::Delim(op @ ('/' | '+' | '*'))) = node.kind
                            && mode != Mode::Font
                            && (op != '*' || prev.kind == Token(K::AtKeyword))
                        {
                            let next = nodes.clone().next().map(|n| n.kind);
                            let right = matches!(
                                next,
                                Some(Region(S::Function) | Token(K::AtKeyword | K::Variable))
                            );
                            let mixed = op == '/'
                                && matches!(mode, Mode::List | Mode::ArgumentList)
                                && (prev.kind == Region(S::Interpolation))
                                    != (next == Some(Region(S::Interpolation)));
                            let variable = prev.kind == Token(K::Variable) && scss;
                            operator = mixed
                                || right
                                    && !(op == '/'
                                        && variable
                                        && !gap
                                        && next == Some(Token(K::Variable)))
                                || (left && (!variable || op != '/' || gap))
                                || op == '/'
                                    && matches!(
                                        prev.kind,
                                        Region(S::Brackets) | Token(K::AtKeyword)
                                    )
                                || op == '*' && prev.kind == Token(K::AtKeyword) && gap
                                || op == '/' && mode == Mode::Math
                                || op == '+' && mode == Mode::Url;
                            Gap::space_if(gap || operator && prev.kind != Region(S::Interpolation))
                        } else {
                            self.dialect_separator(prev, node, mode, before)
                        };
                        match separator {
                            Gap::Space
                                if matches!(node.kind, Token(K::Delim('+' | '-' | '*' | '/')))
                                    || mode == Mode::Math
                                        && prev.kind == Token(K::Delim('-'))
                                        && node.kind == Region(S::Function) =>
                            {
                                Gap::FixedSpace
                            }
                            other => other,
                        }
                    } else {
                        Gap::None
                    };
                    before = previous;
                    previous = Some(node);
                    return Some((separator, node));
                }
            },
        )
    }

    pub(super) fn dialect_sequence(&self, w: &mut Writer<'a>, parts: &[Entry], mode: Mode) {
        if let Some(only) = siblings(parts).next()
            && only.children.len() + 1 == parts.len()
        {
            self.single_value(w, only, mode, "");
            return;
        }
        self.dialect_row::<false>(w, parts, mode);
    }

    pub(super) fn dialect_words(&self, w: &mut Writer<'a>, parts: &[Entry], mode: Mode) {
        self.dialect_row::<true>(w, parts, mode);
    }

    fn dialect_row<const WRAP: bool>(&self, w: &mut Writer<'a>, parts: &[Entry], mode: Mode) {
        let mut previous: Option<Node<'_>> = None;
        let mut before: Option<Node<'_>> = None;
        let mut items = self.dialect_parts(parts, mode);
        let mut current = items.next().map(|(_, n)| n);
        // A single glued word (such as a module-qualified call) has no
        // continuation indent of its own. Keep the first resolved boundary
        // for the writer instead of restarting the spacing rules.
        let mut items = items.peekable();
        let fill = WRAP
            && (mode == Mode::Math
                || items.peek().is_some_and(|(gap, _)| gap.separates_words())
                || items.clone().skip(1).any(|(gap, _)| gap.separates_words()));
        let mut entry = |w: &mut Writer<'a>| {
            while let Some(node) = current.take() {
                match node.kind {
                    Token(K::Variable | K::AtKeyword | K::Delim(_) | K::Colon) => {
                        w.text(self.text(node.span))
                    }
                    Token(K::Ident)
                        if self.options.dialect == Dialect::Less
                            && previous.is_some_and(|n| n.kind == Token(K::Delim('!')))
                            && before.is_some_and(|n| {
                                n.kind == Token(K::AtKeyword) && n.span.end + 1 == node.span.start
                            }) =>
                    {
                        w.text(self.text(node.span))
                    }
                    Token(K::Ident)
                        if mode != Mode::Feature
                            && !self
                                .text(node.span)
                                .bytes()
                                .any(|ch| ch.is_ascii_uppercase()) =>
                    {
                        w.text(self.text(node.span))
                    }
                    _ => self.component(w, node, previous, mode),
                }

                before = previous;
                previous = Some(node);
                let Some((gap, next)) = items.next() else {
                    break;
                };
                current = Some(next);
                if WRAP && gap.separates_words() {
                    if matches!(gap, Gap::Plus) {
                        w.text(" +");
                    }
                    return true;
                }
                match gap {
                    Gap::None => {}
                    Gap::Space | Gap::FixedSpace => w.space(),
                    Gap::Plus => w.text(" + "),
                    Gap::Line => w.line(),
                    Gap::HardLine => w.hard_line(),
                }
            }
            false
        };
        if fill {
            w.indent(|w| {
                w.fill(|w| {
                    while w.fill_entry(&mut entry) {
                        w.fill_entry(|w| w.line());
                    }
                })
            });
        } else {
            entry(w);
        }
    }

    #[inline(always)]
    fn dialect_separator(
        &self,
        prev: Node<'_>,
        node: Node<'_>,
        mode: Mode,
        before: Option<Node<'_>>,
    ) -> Gap {
        let gap = prev.span.end < node.span.start;
        let less = self.options.dialect == Dialect::Less;
        match (prev.kind, node.kind) {
            (_, Token(K::Comment)) if mode == Mode::Url => Gap::None,
            (Token(K::Comment), Region(S::Function)) if !less && mode == Mode::Url => Gap::None,
            (Token(K::Delim('~')), Token(K::Comment | K::LineComment)) if less => Gap::None,
            (Token(K::Comment), Token(K::String | K::Comment))
                if less && before.is_some_and(|n| n.kind == Token(K::Delim('~'))) =>
            {
                Gap::Space
            }
            (Token(K::Delim('+' | '-')), Token(K::LineComment)) if !gap => Gap::None,
            (Token(K::Delim('!')), Token(K::Comment)) if gap => Gap::Space,
            (Token(K::Delim('/')), _) if !less && mode == Mode::Font => {
                Gap::space_if(gap && before.is_some_and(|p| p.span.end < prev.span.start))
            }
            (Token(K::Delim('/')), Region(S::Parentheses)) if !less => Gap::Space,
            (Token(K::Number | K::Dimension | K::Percentage | K::Variable), Token(K::Comment))
                if !matches!(mode, Mode::Selector | Mode::Attribute) =>
            {
                Gap::Space
            }
            (Token(K::Ident), Token(K::Comment))
                if self.source[node.span.end as usize..]
                    .trim_start_matches(super::CSS_SPACE)
                    .starts_with([':', ';']) =>
            {
                Gap::Space
            }
            (Token(K::Comment), _)
                if mode != Mode::Url
                    && before.is_some_and(|p| {
                        matches!(p.kind, Token(K::Colon | K::Delim('+' | '-')))
                    })
                    && !matches!(node.kind, Token(K::Comma | K::Semicolon | K::Colon)) =>
            {
                Gap::Space
            }
            (Token(K::Comment), Region(S::Interpolation)) if !less && mode == Mode::Value => {
                Gap::Space
            }
            (_, Token(K::LineComment))
                if matches!(mode, Mode::Directive | Mode::Value)
                    && self.newline(prev.span.end, node.span.start) =>
            {
                Gap::HardLine
            }
            (_, Token(K::LineComment)) => Gap::Space,
            (_, Token(K::Comma | K::Semicolon | K::Colon)) => Gap::None,
            (Token(K::Comma), _) if self.flat => Gap::Space,
            (Token(K::Comma), _) => Gap::Line,
            (Token(K::Colon), Region(S::Function))
                if less
                    && self
                        .text(node.children[0].span)
                        .eq_ignore_ascii_case("extend(") =>
            {
                Gap::None
            }
            (Token(K::Semicolon | K::Colon), _) => Gap::Space,
            (_, Token(K::Delim('.')))
                if !less && self.source[node.span.start as usize..].starts_with("...") =>
            {
                Gap::None
            }
            (Token(K::Ident), Token(K::Delim('*'))) if mode == Mode::Directive && !gap => Gap::None,
            (Token(K::Delim('!')), _) => Gap::None,
            (Token(K::AtKeyword), Token(K::Delim('!'))) if less && !gap => Gap::None,
            (_, Token(K::Delim('!'))) => Gap::Space,
            (Region(S::Function), Region(S::Brackets)) if less && mode == Mode::Condition => {
                Gap::Space
            }
            (_, Region(S::Brackets))
                if less && !matches!(mode, Mode::Grid | Mode::Condition | Mode::Feature) =>
            {
                Gap::space_if(
                    prev.kind == Region(S::Function)
                        && (inside(node).is_empty()
                            || matches!(mode, Mode::Directive | Mode::Condition))
                        || gap
                            && !matches!(
                                prev.kind,
                                Region(S::Function | S::Brackets) | Token(K::AtKeyword | K::Hash)
                            ),
                )
            }
            (Token(K::Delim('~')), Token(K::String)) if less => {
                Gap::space_if(mode == Mode::Feature && gap)
            }
            (Token(K::String), Region(S::Function)) | (Region(S::Function), Token(K::String))
                if mode == Mode::Value =>
            {
                Gap::Space
            }
            (Token(K::Delim('*')), _)
                if less && before.is_some_and(|n| n.kind == Token(K::AtKeyword)) =>
            {
                Gap::space_if(gap)
            }
            (Token(K::String), Token(K::String)) => {
                Gap::space_if(!less || self.text(prev.span).trim_matches(['\'', '"']) != "~")
            }
            (Token(K::Delim('+')), Token(K::Dimension | K::Number)) if before.is_none() => {
                Gap::None
            }
            (Region(S::Interpolation), Token(K::Delim('*')))
            | (Token(K::Delim('*')), Region(S::Interpolation)) => Gap::space_if(gap),
            (Token(K::Delim('*')), _) | (_, Token(K::Delim('*'))) => Gap::Space,
            (Token(K::Delim('/')), _) | (_, Token(K::Delim('/'))) if mode == Mode::Math => {
                Gap::Space
            }
            (Token(K::Delim('<' | '>')), Token(K::Delim('='))) if !gap => Gap::None,
            (Token(K::Delim('>' | '<' | '=')), _) | (_, Token(K::Delim('>' | '<' | '=')))
                if mode == Mode::Condition =>
            {
                Gap::Space
            }
            (Token(K::Delim('-' | '+')), _)
                if !less
                    && before.is_none_or(|n| {
                        matches!(n.kind, Token(K::Delim('+' | '-' | '*' | '/')))
                    })
                    && !matches!(node.kind, Region(S::Function) | Token(K::Ident)) =>
            {
                Gap::None
            }
            (Region(S::Parentheses), Token(K::Delim('=' | '>' | '<'))) if !less => Gap::Space,
            _ if gap => Gap::Space,
            _ => Gap::None,
        }
    }

    pub(super) fn interpolated_string(&self, w: &mut Writer<'a>, value: &'a str) {
        let inner = &value[1..value.len() - 1];
        let delimiter = value.as_bytes()[0] as char;
        if inner.contains(delimiter)
            && !inner.contains(['\\', if delimiter == '"' { '\'' } else { '"' }])
        {
            let quote = if self.options.single_quote { "'" } else { "\"" };
            // Quoted fragments inside an interpolation are strings too.
            // Only their delimiters can change, even for numeric text.
            if value.starts_with(quote) {
                w.literal_text(value);
                return;
            }
            w.text(quote);
            for (index, part) in inner.split(delimiter).enumerate() {
                if index > 0 {
                    w.text(quote);
                }
                w.literal_text(part);
            }
            w.text(quote);
        } else if inner.contains(['"', '\'']) {
            w.literal_text(value);
        } else {
            text::string(w, value, self.options.single_quote);
        }
    }
}
