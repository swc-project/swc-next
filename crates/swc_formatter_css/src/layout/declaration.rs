//! Declarations and statements, including values that must stay verbatim.

use super::{
    CSS_SPACE, Entry, Formatter, Items, K, Mode, Node, Properties, Region, S, Token, Writer,
    preprocessor::{comment, strip_comma},
    siblings, span_text, text,
    value::groups,
};
use crate::Dialect;

impl<'a, const EXTENDED: bool> Formatter<'a, EXTENDED> {
    fn opaque_custom(&self, value: Node<'_>) -> bool {
        let mut children = siblings(value.children);
        let Some(first) = children.next() else {
            return true;
        };
        if EXTENDED && first.kind == Region(S::Interpolation) {
            return true;
        }
        // Opaque token sequences are observable through var() and through
        // preprocessor substitution. A bracketed object has its own layout.
        if matches!(first.kind, Region(S::Parentheses | S::Brackets)) {
            return !first.children.iter().any(|n| n.kind == Region(S::Braces));
        }
        if !EXTENDED || self.options.dialect != Dialect::Less {
            // Preserve whitespace between components as well as the spelling
            // of individual tokens. A parsed declaration block has its own
            // grammar, as does the priority of an otherwise empty value.
            return match first.kind {
                Token(K::Delim('!')) | Region(S::Block) => false,
                Token(K::Comment) => {
                    children.any(|n| !matches!(n.kind, Token(K::Comment) | Region(S::Block)))
                }
                _ => true,
            };
        }
        if matches!(
            first.kind,
            Token(K::Url | K::Variable | K::AtKeyword | K::Delim('*' | '/'))
        ) {
            return true;
        }
        if matches!(first.kind, Token(K::String))
            && !(EXTENDED && self.text(first.span).starts_with('`'))
        {
            return true;
        }
        if !matches!(
            first.kind,
            Token(K::Ident | K::Dimension | K::Number | K::Percentage | K::Hash)
                | Region(S::Function)
        ) {
            return false;
        }
        let Some(next) = children.next() else {
            return false;
        };
        match next.kind {
            Token(K::Delim('/')) => false,
            Token(K::Delim('!')) => !children.next().is_some_and(|n| {
                n.kind == Token(K::Ident) && self.text(n.span).eq_ignore_ascii_case("important")
            }),
            _ => true,
        }
    }

    // Only the separator and optional priority lie outside the contents
    // compared by style(). Borrow a single component including any internal
    // whitespace, even for familiar functions such as calc().
    fn custom_component(&self, value: Node<'_>) -> Option<(&'a str, bool)> {
        let first = siblings(value.children).next()?;
        if !matches!(
            first.kind,
            Token(K::Ident | K::Hash | K::Dimension | K::Number | K::Percentage)
                | Region(S::Function)
        ) {
            return None;
        }
        let important = match &value.children[first.children.len() + 1..] {
            [] => false,
            [bang, flag]
                if bang.kind == Token(K::Delim('!'))
                    && flag.kind == Token(K::Ident)
                    && self.text(flag.span).eq_ignore_ascii_case("important") =>
            {
                true
            }
            _ => return None,
        };
        Some((self.text(first.span), important))
    }

    // Interpolations can supply a property name or a prefix for the next
    // declaration. Keep an omitted terminator on that final declaration.
    pub(super) fn open_template_declaration(
        &self,
        w: &mut Writer<'a>,
        declaration: Node<'_>,
        prefixed: bool,
    ) -> bool {
        let mut parts = siblings(declaration.children);
        let (Some(name), Some(colon), Some(value), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return false;
        };
        if name.kind != Token(K::Ident)
            || colon.kind != Token(K::Colon)
            || !(prefixed || self.text(name.span).contains('\u{e000}'))
            || value.children.iter().any(comment)
        {
            return false;
        }
        w.text(self.text(name.span));
        w.text(": ");
        self.declaration_value(w, name, value, value.children, false);
        true
    }

    pub(super) fn declaration(
        &self,
        w: &mut Writer<'a>,
        declaration: Node<'_>,
        items: &mut Items,
        ignore: bool,
    ) {
        let mut children = siblings(declaration.children);
        let name = children.next().unwrap();
        let colon = children.find(|node| node.kind == Token(K::Colon)).unwrap();
        let value = children.next().unwrap();
        let raw = self.text(value.span);
        if self.properties == Properties::Module && declaration.kind == Region(S::Declaration) {
            // The ICSS loader reads the declaration value as text. Preserve
            // internal spaces, quotes, numeric spelling and case.
            if ignore
                || self.text(declaration.span).contains('\\')
                || EXTENDED
                    && declaration
                        .children
                        .iter()
                        .any(|n| n.kind == Token(K::LineComment))
            {
                self.verbatim(w, items, self.text(declaration.span));
                return;
            }
            let head = span_text(self.source, name.span.start..colon.span.start);
            w.literal_text(head.trim_end_matches(CSS_SPACE));
            let value = raw.trim_matches(CSS_SPACE);
            w.text(if value.is_empty() { ":" } else { ": " });
            w.literal_text(value);
            w.text(";");
            return;
        }
        // A second top-level colon can be an unfinished edit (missing ';').
        // Retain it and unusual brace values as a single original declaration.
        let custom = declaration.kind == Region(S::CustomProperty);
        let escaped = raw.contains('\\');
        // A Less variable can carry a selector, including a pseudo-class
        // colon or the absence of a descendant combinator at a comment.
        let substitution = if EXTENDED {
            self.spelling == super::Spelling::LessBinding
                && (raw.contains(':')
                    && siblings(value.children).any(|n| n.kind == Token(K::Colon))
                    || value
                        .children
                        .first()
                        .is_some_and(|n| n.kind == Token(K::Delim('.'))))
        } else {
            name.kind == Token(K::Variable)
                && value
                    .children
                    .first()
                    .is_some_and(|n| matches!(n.kind, Token(K::Delim('*' | '/'))))
        };
        if substitution {
            self.verbatim(w, items, self.text(declaration.span));
            return;
        }
        if EXTENDED
            && raw.contains('/')
            && raw.contains("//")
            && (custom && self.options.dialect == Dialect::Scss
                || value.children.windows(2).any(|p| {
                    p[0].kind == Token(K::LineComment)
                        && matches!(p[1].kind, Token(K::Comma | K::RBracket))
                })
                || children.clone().next().is_some()
                    && value
                        .children
                        .last()
                        .is_some_and(|n| n.kind == Token(K::LineComment)))
        {
            self.verbatim(w, items, self.text(declaration.span));
            return;
        }
        // Less evaluates its arguments before emitting CSS.
        if custom
            && (!EXTENDED || self.options.dialect != Dialect::Less)
            && !ignore
            && !escaped
            && name.kind == Token(K::Ident)
            && span_text(self.source, name.span.end..colon.span.start)
                .trim_matches(CSS_SPACE)
                .is_empty()
            && let Some((component, important)) = self.custom_component(value)
        {
            w.text(self.text(name.span));
            w.text(": ");
            w.literal_text(component);
            w.text(if important { " !important;" } else { ";" });
            return;
        }
        // Less substitutes a single string without its delimiters, but reads
        // a list or function with the nested quotes intact. This applies to
        // both variable and property references.
        let values = if EXTENDED
            && (self.spelling == super::Spelling::LessBinding || self.property_interpolation)
            && value.children.len() > 1
        {
            &Self {
                keep_nested_quotes: true,
                ..*self
            }
        } else {
            self
        };
        // Single components (including a function with nested arguments)
        // cannot need a fill at declaration level. Avoid scanning them as a
        // list and allocating an indent/group around the same component.
        if !ignore
            && !escaped
            && (matches!(declaration.kind, Region(S::Declaration | S::CustomProperty))
                || EXTENDED && declaration.kind == Region(S::VariableDeclaration))
            && (name.kind == Token(K::Ident)
                || EXTENDED && matches!(name.kind, Token(K::Variable | K::AtKeyword)))
            && name.span.end == colon.span.start
            && let Some(only) = siblings(value.children).next()
            && value.children.len() == only.children.len() + 1
            && (matches!(
                only.kind,
                Token(K::Ident | K::Hash | K::Number | K::Dimension | K::Percentage)
                    | Region(S::Function)
            ) || EXTENDED
                && !custom
                && matches!(
                    only.kind,
                    Token(K::AtKeyword | K::Variable | K::String | K::Url)
                        | Region(S::Parentheses | S::Interpolation)
                ))
        {
            let property = self.text(name.span);
            // Borrow a canonical property and separator in one instruction.
            // Whitespace after the colon is otherwise normalized separately.
            if !custom
                && self.properties == Properties::Style
                && name.kind == Token(K::Ident)
                && property.as_bytes().iter().any(u8::is_ascii_uppercase)
            {
                text::lowercase(w, property);
                w.text(": ");
            } else if self.source.as_bytes().get(colon.span.end as usize) == Some(&b' ') {
                w.text(span_text(self.source, name.span.start..colon.span.end + 1));
            } else {
                w.text(property);
                w.text(": ");
            }
            let mode = if only.children.is_empty() {
                Mode::Value
            } else {
                Mode::property(property, custom)
            };
            if EXTENDED
                && matches!(only.kind, Region(S::Function | S::Parentheses))
                && self.fits_flat(property.len(), value.children)
                && !self.source[declaration.span.end as usize..]
                    .trim_start_matches([' ', '\t'])
                    .starts_with('/')
            {
                Self {
                    flat: true,
                    ..*values
                }
                .component(w, only, None, mode);
                w.text(";");
            } else {
                values.single_value(w, only, mode, ";");
            }
            return;
        }
        // A function body supplied as plugin data is opaque. Normalize only
        // the outer braces, never its internal grammar, strings or comments.
        if custom
            && !ignore
            && !escaped
            && let mut list = siblings(value.children)
            && let (Some(call), Some(body), None) = (list.next(), list.next(), list.next())
            && call.kind == Region(S::Function)
            && self.text(call.span).starts_with("function(")
            && body.kind == Region(S::Braces)
            && name.span.end == colon.span.start
        {
            w.text(self.text(name.span));
            w.text(": ");
            w.literal_text(self.text(call.span));
            w.text(" {");
            let code = span_text(self.source, body.span.start + 1..body.span.end - 1);
            w.literal_text(code.trim_matches(CSS_SPACE));
            w.text("};");
            return;
        }
        if EXTENDED
            && !ignore
            && (!escaped
                || !custom
                    && !value.children.iter().any(|n| {
                        matches!(n.kind,Token(k) if !matches!(k,K::String|K::Url))
                            && self.text(n.span).contains('\\')
                    }))
            && declaration.kind != Region(S::PropertyGroup)
            && (!custom
                || (!self.opaque_custom(value)
                    && !siblings(value.children).any(|n| n.kind == Region(S::Braces))))
        {
            // Either operand of Sass addition can supply a string. Keep the
            // spelling of concatenated values even outside interpolation.
            let formatter = if self.options.dialect == Dialect::Scss
                && value
                    .children
                    .iter()
                    .any(|n| n.kind == Token(K::Delim('+')))
            {
                &self.binding()
            } else {
                values
            };
            formatter.dialect_declaration(w, name, colon, value, children.next().is_some(), custom);
            return;
        }
        let keep_custom = custom
            && (escaped
                || self.opaque_custom(value)
                || raw
                    .trim_matches(CSS_SPACE)
                    .eq_ignore_ascii_case("!important"));
        if ignore
            || keep_custom
            || siblings(value.children)
                .any(|node| node.kind == Token(K::Colon) || node.kind == Region(S::Braces))
        {
            if EXTENDED
                && custom
                && !ignore
                && !escaped
                && self.options.dialect == Dialect::Scss
                && let Some(only) = siblings(value.children).next()
                && only.kind == Region(S::Interpolation)
                && only.children.len() + 1 == value.children.len()
                && siblings(super::inside(only)).any(|n| n.kind == Region(S::Function))
            {
                // Only the interpolation is SassScript. Preserve whitespace
                // on either side of it in the raw custom property.
                w.literal_text(span_text(
                    self.source,
                    declaration.span.start..only.span.start,
                ));
                self.component(w, only, None, Mode::Font);
                w.literal_text(span_text(self.source, only.span.end..declaration.span.end));
            } else if !ignore
                && custom
                && let [bang, flag] = value.children
                && bang.kind == Token(K::Delim('!'))
                && flag.kind == Token(K::Ident)
                && self.text(flag.span).eq_ignore_ascii_case("important")
            {
                // In an otherwise empty custom property even the whitespace
                // before the priority annotation is part of its value.
                w.literal_text(span_text(
                    self.source,
                    declaration.span.start..flag.span.start,
                ));
                w.text("important");
                w.literal_text(span_text(self.source, flag.span.end..declaration.span.end));
            } else {
                w.literal_text(self.text(declaration.span));
            }
            if children.next().is_some() {
                return;
            }
            if custom && !ignore && !raw.ends_with(CSS_SPACE) {
                w.text(";");
            } else {
                items.owns_closing_gap = true;
            }
            return;
        }
        if EXTENDED
            || name.kind != Token(K::Ident)
            || name.span.end != colon.span.start
                && span_text(self.source, name.span.end..colon.span.start).starts_with(['$', '+'])
        {
            // Interpolation and Less merge operators can split a property name
            // across several tokens. Preserve their spelling and adjacency.
            let head = span_text(self.source, name.span.start..colon.span.start);
            if EXTENDED
                && declaration.kind == Region(S::PropertyGroup)
                && head.trim_end_matches(CSS_SPACE) == self.text(name.span)
            {
                if name.kind == Token(K::Ident) {
                    text::lowercase(w, self.text(name.span));
                } else {
                    self.component(w, name, None, Mode::Selector);
                }
            } else if !EXTENDED && name.kind == Token(K::Variable) && head.contains("/*") {
                w.text(self.text(name.span));
                w.literal_text(head[self.text(name.span).len()..].trim_matches(CSS_SPACE));
            } else if head.contains('\\') || head.contains("//") {
                w.literal_text(head);
            } else {
                w.literal_text(head.trim_end_matches(CSS_SPACE));
            }
        } else {
            if custom || self.properties != Properties::Style {
                w.text(self.text(name.span));
            } else {
                text::lowercase(w, self.text(name.span));
            }
            let gap = span_text(self.source, name.span.end..colon.span.start);
            if gap.contains('/') {
                w.literal_text(gap.trim_start_matches(CSS_SPACE));
            }
        }
        w.text(":");
        if !EXTENDED && declaration.kind != Region(S::PropertyGroup) && !escaped {
            if !value.children.is_empty() {
                self.value(w, self.text(name.span), value, custom);
            }
            w.text(";");
            return;
        }
        w.space();
        if declaration.kind == Region(S::PropertyGroup) {
            if !value.children.is_empty() {
                self.list(w, value.children, Mode::Value);
                w.space();
            }
            self.block(w, children.next().expect("nested property block"));
            if children.next().is_some() {
                w.text(";");
            }
            return;
        }
        // A line break can trim an escaped space or become a hex escape's
        // terminator. Keep the original component boundaries in either case.
        if escaped
            && siblings(value.children).any(|n| {
                !matches!(n.kind, Token(K::String | K::Url)) && self.text(n.span).contains('\\')
            })
        {
            if EXTENDED
                && children.next().is_none()
                && let Some(last) = siblings(value.children).last()
                && last.kind == Token(K::LineComment)
            {
                let raw = span_text(self.source, value.span.start..last.span.end);
                w.literal_text(raw.trim_start_matches(CSS_SPACE));
                return;
            }
            w.literal_text(raw.trim_start_matches(CSS_SPACE));
        } else if !EXTENDED && (raw.contains("\\(") || raw.contains("\\)")) && raw.contains(',') {
            w.literal_text(raw.trim_matches(CSS_SPACE));
        } else if EXTENDED {
            self.statement(w, value.children, children.next().is_some());
            return;
        } else {
            self.list(w, value.children, Mode::Value);
        }
        w.text(";");
    }

    pub(super) fn statement(&self, w: &mut Writer<'a>, nodes: &[Entry], terminated: bool) {
        // Keep an omitted terminator after a silent comment omitted. Inserting
        // one before the comment would move it out of the original value.
        if EXTENDED && self.options.dialect == crate::Dialect::Less && !nodes.is_empty() {
            let first = nodes.first().unwrap();
            if nodes
                .iter()
                .any(|n| n.kind == Token(K::Ident) && self.text(n.span) == "when")
            {
                self.less_signature(w, nodes);
                w.text(";");
                return;
            }
            if first.kind == Token(K::Delim('.'))
                && let Some(call) = siblings(nodes).nth(1)
                && call.kind == Region(S::Function)
                && nodes.len() == 2 + call.children.len()
                && siblings(super::inside(call))
                    .any(|e| matches!(e.kind, Token(K::Comma | K::Colon)))
            {
                w.text(".");
                self.less_argument(w, call, true);
                w.text(";");
                return;
            }
            if first.kind == Region(S::Function)
                || nodes.iter().any(|n| {
                    matches!(n.kind, Region(S::Braces | S::Interpolation))
                        || n.kind == Token(K::AtKeyword)
                })
            {
                let end = nodes.last().unwrap().span.end;
                w.literal_text(span_text(self.source, first.span.start..end));
                w.text(";");
                return;
            }
        }
        if !terminated
            && let Some(last) = siblings(nodes).last()
            && last.kind == Token(K::LineComment)
        {
            self.list(w, &nodes[..nodes.len() - 1], Mode::Value);
            w.space();
            w.literal_text(self.text(last.span));
            return;
        }
        self.list(w, nodes, Mode::Value);
        w.text(";");
    }

    pub(super) fn dialect_declaration(
        &self,
        w: &mut Writer<'a>,
        name: Node<'_>,
        colon: Node<'_>,
        value: Node<'_>,
        terminated: bool,
        custom: bool,
    ) {
        let property = self.text(name.span);
        let scss = self.options.dialect == Dialect::Scss;
        let head = span_text(self.source, name.span.start..colon.span.start);
        if name.span.end == colon.span.start
            && matches!(name.kind, Token(K::Ident | K::Variable | K::AtKeyword))
        {
            if !custom && self.properties == Properties::Style && name.kind == Token(K::Ident) {
                text::lowercase(w, property);
            } else {
                w.text(property);
            }
        } else if !scss
            && head.trim_end_matches(CSS_SPACE).ends_with(['+', '_'])
            && let Some((base, suffix)) = head.trim_end_matches(CSS_SPACE).rsplit_once('+')
            && matches!(suffix, "" | "_")
        {
            w.text(base.trim_end_matches(CSS_SPACE));
            w.text("+");
            w.text(suffix);
        } else if matches!(name.kind, Token(K::Ident | K::Variable)) && !head.contains(['{', '+']) {
            if custom || self.properties != Properties::Style || name.kind == Token(K::Variable) {
                w.text(property);
            } else {
                text::lowercase(w, property);
            }
            let gap = head[property.len()..].trim_start_matches(CSS_SPACE);
            if gap.starts_with("//") {
                w.space();
            }
            w.literal_text(gap);
        } else {
            w.literal_text(head.trim_end_matches(CSS_SPACE));
        }
        let mut nodes = value.children;
        if nodes.is_empty() {
            w.text(":;");
            return;
        }
        if nodes.len() >= 2
            && nodes[0].kind == Token(K::Ident)
            && nodes[1].kind == Token(K::Colon)
            && self.text(nodes[0].span).eq_ignore_ascii_case("progid")
        {
            w.text(": ");
            w.literal_text(self.text(value.span).trim_matches(CSS_SPACE));
            w.text(";");
            return;
        }
        w.text(":");
        if scss
            && !custom
            && nodes[0].kind == Region(S::Brackets)
            && let Some(first) = siblings(nodes).next()
            && siblings(super::inside(first)).any(|n| n.kind == Token(K::Comma))
            && !siblings(nodes)
                .skip(1)
                .any(|n| matches!(n.kind, Token(K::Comma | K::Delim(_))))
            && nodes
                .last()
                .is_some_and(|n| n.kind != Token(K::LineComment))
        {
            self.bracket_value(w, first, &nodes[1 + first.children.len()..]);
            w.text(";");
            return;
        }
        let leading = nodes.iter().take_while(|e| comment(e)).count();
        let leading_list = leading > 0
            && leading < nodes.len()
            && siblings(nodes).any(|n| n.kind == Token(K::Comma))
            && self.split_list(&nodes[leading..]);
        if leading > 0
            && leading < nodes.len()
            && (!leading_list
                || nodes[leading - 1].kind == Token(K::LineComment)
                    && !self.newline(colon.span.end, nodes[leading - 1].span.start))
        {
            let note = &nodes[leading - 1];
            if note.kind == Token(K::LineComment) && !self.newline(colon.span.end, note.span.start)
            {
                w.space();
                w.literal_text(span_text(self.source, nodes[0].span.start..note.span.end));
            } else {
                w.literal_text(span_text(self.source, colon.span.end..note.span.end));
            }
            nodes = &nodes[leading..];
            if note.kind != Token(K::LineComment) {
                w.space();
            } else if nodes[0].kind == Region(S::Block) {
                w.hard_line();
            } else if !leading_list {
                w.indent(|w| w.hard_line());
            }
        } else {
            w.space();
        }
        if !terminated && nodes.len() > 1 && nodes.last().unwrap().kind == Token(K::Comment) {
            let (last, main) = nodes.split_last().unwrap();
            self.list(w, main, Mode::Value);
            w.text("; ");
            w.literal_text(self.text(last.span));
            return;
        }
        self.declaration_value(w, name, value, nodes, custom);
        if !terminated
            && nodes
                .last()
                .is_some_and(|n| n.kind == Token(K::LineComment))
        {
            return;
        }
        if !scss
            && name.kind != Token(K::AtKeyword)
            && nodes.last().is_some_and(|n| n.kind == Token(K::Comment))
            && self.text(value.span).ends_with(CSS_SPACE)
        {
            w.space();
        }
        w.text(";");
    }

    fn declaration_value(
        &self,
        w: &mut Writer<'a>,
        name: Node<'_>,
        value: Node<'_>,
        mut nodes: &[Entry],
        custom: bool,
    ) {
        let property = self.text(name.span);
        let scss = self.options.dialect == Dialect::Scss;
        let mut mode = Mode::property(property, custom);
        let mut annotation = None;
        if name.kind == Token(K::AtKeyword)
            && let Some((last, rest)) = nodes.split_last()
            && last.kind == Token(K::Comment)
            && !rest.is_empty()
        {
            annotation = Some(self.text(last.span));
            nodes = rest;
        }
        let mut flags = &nodes[nodes.len()..];
        if scss
            && let [main @ .., bang, name] = nodes
            && bang.kind == Token(K::Delim('!'))
            && name.kind == Token(K::Ident)
            && !main.is_empty()
        {
            flags = &nodes[main.len()..];
            nodes = main;
        }
        // A single element followed by a comma is a list in Sass. A
        // trailing comma on a multi-element list is optional.
        let mut singleton = false;
        if scss && !custom && nodes.len() > 1 && nodes.last().unwrap().kind == Token(K::Comma) {
            nodes = strip_comma(nodes);
            singleton = name.kind == Token(K::Variable)
                && !siblings(nodes).any(|n| n.kind == Token(K::Comma));
        }
        if scss
            && nodes.last().is_some_and(|n| n.kind == Token(K::Comment))
            && nodes.iter().any(|n| n.kind == Token(K::Delim('!')))
        {
            self.sequence(w, nodes, mode);
            w.literal_text(span_text(
                self.source,
                nodes.last().unwrap().span.end..value.span.end,
            ));
            return;
        }
        if mode == Mode::Grid && nodes.iter().any(|n| n.kind == Token(K::LineComment)) {
            mode = Mode::Value;
        }
        let multiple = siblings(nodes).any(|n| n.kind == Token(K::Comma));
        let split = multiple
            && !custom
            && !property.eq_ignore_ascii_case("unicode-range")
            && self.split_list(nodes);
        let short = !split && self.short_value(property.len(), value.children);
        let long = !multiple
            && (!short
                || nodes
                    .iter()
                    .any(|n| matches!(n.kind, Token(K::LineComment | K::Colon))));
        if multiple
            && short
            && self.can_flatten(value.children)
            && !self.trailing_comment(value.span.end)
        {
            Self {
                flat: true,
                ..*self
            }
            .dialect_sequence(w, nodes, mode);
        } else if multiple && !split && name.kind == Token(K::AtKeyword) {
            // Pack atomic Less values across lines. A composite item (for
            // example, a selector with an attribute) needs dialect spacing.
            if !short && groups(nodes).all(|(part, _)| part.len() == 1) {
                self.css_list(w, nodes, Mode::Object);
            } else {
                self.list(w, nodes, mode);
            }
        } else if multiple && !custom {
            w.group(split, |w| {
                w.indent(|w| self.declaration_list(w, nodes, mode));
            });
        } else if mode == Mode::Grid {
            self.value_grid(w, nodes);
        } else if siblings(nodes).any(|n| n.kind == Token(K::LineComment)) {
            w.indent(|w| self.list(w, nodes, mode));
        } else if long && siblings(nodes).any(|n| n.kind == Token(K::Comment)) {
            // Break before the comment, never between it and a glued sign.
            self.commented_value(w, nodes, mode);
        } else if long && siblings(nodes).nth(1).is_some() {
            if self.context == super::Context::Control
                && scss
                && nodes.iter().all(|e| e.kind != Token(K::LineComment))
                && siblings(nodes).all(|n| !matches!(n.kind, Token(K::Delim(_))))
            {
                w.group(false, |w| {
                    w.indent(|w| {
                        let mut prev: Option<Node<'_>> = None;
                        for n in siblings(nodes) {
                            if prev.is_some_and(|p| p.span.end < n.span.start) {
                                w.line();
                            }
                            self.component(w, n, prev, mode);
                            prev = Some(n);
                        }
                    })
                });
            } else {
                self.dialect_words(w, nodes, mode);
            }
        } else if multiple {
            self.list(w, nodes, mode);
        } else {
            self.sequence(w, nodes, mode);
        }
        if let Some(note) = annotation {
            w.literal_text(note);
            w.space();
        }
        if singleton {
            w.text(",");
        }
        if !flags.is_empty() {
            w.space();
            self.sequence(w, flags, mode);
        }
    }

    // Commas own the breaks. Resolve operators only within each item so
    // flat and expanded lists use the same token boundaries.
    fn declaration_list(&self, w: &mut Writer<'a>, nodes: &[Entry], mode: Mode) {
        for (index, (item, more)) in groups(nodes).enumerate() {
            if index == 0 {
                w.soft_line();
            } else {
                w.line();
            }
            if item
                .first()
                .is_some_and(|n| n.kind == Token(K::LineComment))
            {
                let count = item.iter().take_while(|e| comment(e)).count();
                let (notes, rest) = item.split_at(count);
                self.sequence(w, notes, mode);
                if !rest.is_empty() {
                    w.hard_line();
                    if rest.len() == 1 {
                        self.sequence(w, rest, mode);
                    } else {
                        w.indent(|w| self.sequence(w, rest, mode));
                    }
                }
            } else {
                self.sequence(w, item, mode);
            }
            if more {
                w.text(",");
            }
        }
    }

    fn commented_value(&self, w: &mut Writer<'a>, nodes: &[Entry], mode: Mode) {
        w.group(false, |w| {
            w.indent(|w| {
                let mut start = 0;
                let mut pos = 0;
                let mut operand = false;
                for n in siblings(nodes) {
                    if operand && n.kind == Token(K::Comment) {
                        self.sequence(w, &nodes[start..pos], mode);
                        w.line();
                        start = pos;
                    }
                    operand = matches!(
                        n.kind,
                        Token(K::Variable | K::Number | K::Dimension | K::Percentage)
                    );
                    pos += 1 + n.children.len();
                }
                self.sequence(w, &nodes[start..], mode);
            })
        });
    }

    fn value_grid(&self, w: &mut Writer<'a>, nodes: &[Entry]) {
        let mut end = None;
        if siblings(nodes).any(|n| {
            end.replace(n.span.end)
                .is_some_and(|p| self.newline(p, n.span.start))
        }) {
            w.indent(|w| {
                w.hard_line();
                self.words(w, nodes, Mode::Grid, false);
            });
        } else if siblings(nodes).nth(1).is_some()
            && siblings(nodes).all(|n| n.kind == Region(S::Function))
        {
            w.group(false, |w| {
                w.indent(|w| {
                    for node in siblings(nodes) {
                        w.line();
                        self.component(w, node, None, Mode::Grid);
                    }
                })
            });
        } else {
            // A function can break even when the track list stays inline.
            w.indent(|w| self.list(w, nodes, Mode::Grid));
        }
    }
}
