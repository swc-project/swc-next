//! Component grammar and token spelling shared by selectors and values.

use super::{
    CSS_SPACE, Formatter, K, Mode, Node, Region, S, Spelling, Token, Writer, inside, one_of,
    siblings, text,
};
use crate::Dialect;

// CSS Modules can match both bare and functional scope operators
// case-sensitively. Lowercasing an unknown pseudo could change the scope.
fn module_scope(name: &str) -> bool {
    one_of(name, &["global", "local"])
}

impl<'a, const EXTENDED: bool> Formatter<'a, EXTENDED> {
    pub(super) fn trailing_comment(&self, end: u32) -> bool {
        let tail = self.source[end as usize..].trim_start_matches([' ', '\t']);
        let tail = tail
            .strip_prefix(';')
            .unwrap_or(tail)
            .trim_start_matches([' ', '\t']);
        tail.starts_with("/*") || EXTENDED && tail.starts_with("//")
    }

    fn bare_substitution(&self, node: Node<'_>) -> bool {
        matches!(node.children, [open, name, close]
            if name.kind == Token(K::Ident)
                && open.span.end == name.span.start
                && name.span.end == close.span.start
                && one_of(self.text(open.span), &["var(", "env("])
                && (self.flat || (!self.trailing_comment(node.span.end)
                    && (!EXTENDED || (node.span.end - node.span.start) as usize <= self.width))))
    }

    // A comma or semicolon adjacent to an unchanged value can share its
    // borrowed text instruction. The break after a comma stays independent.
    pub(super) fn single_value(
        &self,
        w: &mut Writer<'a>,
        node: Node<'_>,
        mode: Mode,
        tail: &'static str,
    ) {
        if (node.kind == Token(K::Ident)
            && mode != Mode::Feature
            && (!EXTENDED || !self.text(node.span).bytes().any(|c| c.is_ascii_uppercase())))
            || EXTENDED && matches!(node.kind, Token(K::Variable | K::AtKeyword))
            || (node.kind == Region(S::Function) && self.bare_substitution(node))
        {
            let end = node.span.end as usize;
            if self.source[end..].starts_with(tail) {
                w.text(&self.source[node.span.start as usize..end + tail.len()]);
                return;
            }
            w.text(self.text(node.span));
        } else if matches!(node.kind, Token(K::Number | K::Percentage | K::Dimension))
            && mode != Mode::Selector
            && (!EXTENDED || self.spelling != Spelling::Literal)
        {
            // A single component cannot be glued to another number.
            text::number(
                w,
                self.text(node.span),
                EXTENDED && self.spelling != Spelling::Css,
            );
        } else {
            self.component(w, node, None, mode);
        }
        w.text(tail);
    }

    pub(super) fn component(
        &self,
        w: &mut Writer<'a>,
        node: Node<'_>,
        previous: Option<Node<'_>>,
        mode: Mode,
    ) {
        let text = self.text(node.span);
        match node.kind {
            Token(K::Hash | K::Ident) if EXTENDED && self.spelling == Spelling::SassScript => {
                w.text(text);
            }
            Token(
                K::Number | K::Dimension | K::Percentage | K::Hash | K::String | K::Url | K::Ident,
            ) if EXTENDED && self.spelling == Spelling::Literal => {
                w.literal_text(text);
            }
            Region(S::Parentheses) if mode == Mode::Condition => self.condition_group(w, node),
            Region(S::Parentheses) => {
                let inner = match mode {
                    Mode::Feature | Mode::Media => Mode::Feature,
                    Mode::Import => Mode::Arguments,
                    _ if EXTENDED && previous.is_some_and(|p| self.text(p.span) == "with") => {
                        Mode::Configuration
                    }
                    // Both boundaries of @scope contain selector lists.
                    Mode::Selector | Mode::Directive | Mode::Control => mode,
                    _ if EXTENDED && self.options.dialect == Dialect::Less => Mode::Arguments,
                    Mode::Map
                        if EXTENDED && previous.is_some_and(|p| p.kind == Token(K::Colon)) =>
                    {
                        Mode::Map
                    }
                    Mode::MapKey if EXTENDED => Mode::MapKey,
                    Mode::Arguments if EXTENDED => Mode::ArgumentList,
                    _ if EXTENDED => Mode::List,
                    Mode::Math => Mode::Math,
                    _ => Mode::Map,
                };
                self.grouped(w, node, inner);
            }
            Region(S::Function) => self.function(w, node, mode),
            Region(S::Interpolation)
                if EXTENDED
                    && mode == Mode::Attribute
                    && previous.is_some_and(|p| {
                        p.kind == Token(K::Delim('='))
                            && (self.options.dialect == Dialect::Scss
                                || !self.source[..p.span.start as usize]
                                    .ends_with(['^', '$', '*', '~', '|']))
                    }) =>
            {
                let quote = if self.options.single_quote { "'" } else { "\"" };
                w.text(quote);
                w.text(text);
                w.text(quote);
            }
            Region(S::Interpolation)
                if EXTENDED
                    && inside(node)
                        .last()
                        .is_some_and(|n| n.kind == Token(K::LineComment)) =>
            {
                // Trimming the newline here would comment out the closing brace.
                w.literal_text(text);
            }
            Region(S::Interpolation)
                if EXTENDED
                    && (mode == Mode::Selector || self.options.dialect == Dialect::Scss) =>
            {
                self.binding().interpolation(w, node, mode);
            }
            Region(S::Brackets) if mode == Mode::Selector => {
                if node.children.iter().any(|n| n.kind == Token(K::Comment)) {
                    w.literal_text(text);
                } else {
                    w.text("[");
                    self.sequence(w, inside(node), Mode::Attribute);
                    w.text("]");
                }
            }
            // A glued subscript can be a lookup in a plugin-defined path.
            Region(S::Brackets)
                if !EXTENDED
                    && previous.is_some_and(|n| {
                        n.span.end == node.span.start
                            && matches!(n.kind, Token(K::Ident) | Region(S::Function | S::Brackets))
                    }) =>
            {
                w.literal_text(text)
            }
            Region(S::Brackets | S::Braces) if !EXTENDED => {
                w.text(&text[..1]);
                if mode == Mode::Grid && text[1..].starts_with(CSS_SPACE) {
                    w.space();
                }
                self.list(w, inside(node), Mode::Object);
                w.text(&text[text.len() - 1..]);
            }
            Region(S::Block) if EXTENDED => Self {
                properties: super::Properties::CaseSensitive,
                ..*self
            }
            .block(w, node),
            Region(S::Block) => self.block(w, node),
            Region(S::Brackets | S::Interpolation) if matches!(node.children,[open,sole,close] if matches!(sole.kind,Token(K::Ident|K::AtKeyword|K::Variable)) && open.span.end==sole.span.start && sole.span.end==close.span.start) => {
                w.text(text)
            }
            Region(S::Brackets | S::Braces | S::Interpolation) => {
                w.text(self.text(node.children[0].span));
                if EXTENDED
                    && node.kind == Region(S::Brackets)
                    && inside(node)
                        .first()
                        .is_some_and(|n| n.kind == Token(K::Comment))
                {
                    w.space();
                }
                w.group(false, |w| self.sequence(w, inside(node), Mode::Object));
                w.text(&text[text.len() - 1..]);
            }
            Token(K::String) if EXTENDED && self.options.dialect == Dialect::Less => {
                self.less_string(w, text, previous.map(|n| n.kind), self.keep_nested_quotes)
            }
            // Every host placeholder contains U+E001. Its runtime value may
            // contain the other quote, so keep the original delimiters.
            Token(K::String) if EXTENDED && self.template && text.contains('\u{e001}') => {
                w.literal_text(text)
            }
            Token(K::String)
                if EXTENDED && self.options.dialect == Dialect::Scss && text.contains("#{") =>
            {
                self.interpolated_string(w, text)
            }
            Token(K::String) => text::string(w, text, self.options.single_quote),
            Token(K::Ident)
                if mode == Mode::Attribute
                    && previous.is_some_and(|n| n.kind == Token(K::Delim('='))) =>
            {
                let q = if self.options.single_quote { "'" } else { "\"" };
                w.text(q);
                w.text(text);
                w.text(q);
            }
            Token(K::Ident)
                if !text.starts_with("--")
                    && (mode == Mode::Selector
                        && previous.is_some_and(|n| n.kind == Token(K::Colon))
                        && !module_scope(text)
                        || (EXTENDED || self.context == super::Context::CustomMedia)
                            && mode == Mode::Feature
                            && previous.is_none()) =>
            {
                text::lowercase(w, text)
            }
            Token(K::Ident)
                if !EXTENDED
                    && matches!(mode, Mode::Value | Mode::Font)
                    && previous.is_some_and(|n| n.kind == Token(K::Delim('!')))
                    && text.eq_ignore_ascii_case("important")
                    && self.source[node.span.end as usize..]
                        .trim_start_matches(CSS_SPACE)
                        .starts_with([';', '}']) =>
            {
                w.text("important")
            }
            Token(K::Ident)
                if EXTENDED
                    && mode != Mode::Selector
                    && (self.spelling == Spelling::Css
                        && one_of(
                            text,
                            &["initial", "unset", "inherit", "revert", "revert-layer"],
                        )
                        || previous.is_some_and(|p| p.kind == Token(K::Delim('!')))
                            && one_of(text, &["important", "default", "global"])) =>
            {
                text::lowercase(w, text)
            }
            Token(K::Hash)
                if EXTENDED
                    && self.options.dialect == Dialect::Less
                    && self.source[node.span.end as usize..].starts_with(['.', '[']) =>
            {
                w.text(text)
            }
            Token(K::Hash) if mode != Mode::Selector => text::hash(w, text),
            Token(K::Number | K::Dimension | K::Percentage) if mode != Mode::Selector => {
                // Keep both ends of a glued numeric run such as a version.
                if matches!(
                    &self.source.as_bytes()[node.span.end as usize..],
                    [b'.', b'0'..=b'9', ..]
                ) || text.starts_with('.')
                    && previous.is_some_and(|p| {
                        p.span.end == node.span.start
                            && matches!(
                                p.kind,
                                Token(
                                    K::Delim('.')
                                        | K::Ident
                                        | K::Hash
                                        | K::Variable
                                        | K::Number
                                        | K::AtKeyword
                                        | K::Dimension
                                )
                            )
                    })
                {
                    w.text(text);
                } else {
                    text::number(w, text, EXTENDED && self.spelling != Spelling::Css)
                }
            }
            Token(K::Url) if text.starts_with("url(") => {
                let inner = &text[4..text.len() - 1];
                let trimmed = inner.trim_matches(CSS_SPACE);
                if inner.contains("\\(")
                    || inner.contains("\\)")
                    || inner.len() == trimmed.len()
                    || trimmed.ends_with('\\')
                {
                    w.text(text);
                } else {
                    w.text("url(");
                    w.text(trimmed);
                    w.text(")");
                }
            }
            Token(K::Ident | K::Delim(_) | K::Colon | K::Hash | K::Variable) => w.text(text),
            _ => w.literal_text(text),
        }
    }

    // A nested condition starts with a group or function, optionally after
    // "not". In a declaration test, selector() can be a user-defined Sass
    // function in the value.
    fn condition_group(&self, w: &mut Writer<'a>, node: Node<'_>) {
        let mut parts = siblings(inside(node))
            .filter(|part| !matches!(part.kind, Token(K::Comment | K::LineComment)));
        let mut head = parts.next();
        if let Some(part) = head
            && part.kind == Token(K::Ident)
        {
            let name = self.text(part.span);
            if name.eq_ignore_ascii_case("not") {
                head = parts.next();
            } else if name.starts_with("--")
                && parts.next().is_some_and(|p| p.kind == Token(K::Colon))
            {
                // A lone identifier lets us format the colon and comments.
                // Otherwise even a space or comma can be the entire value,
                // and Sass rejects the declaration if we remove it.
                if parts.next().is_some_and(|p| p.kind == Token(K::Ident)) && parts.next().is_none()
                {
                    self.binding().grouped(w, node, Mode::Feature);
                } else {
                    w.literal_text(self.text(node.span));
                }
                return;
            }
        }
        let mode = if head.is_some_and(|p| matches!(p.kind, Region(S::Parentheses | S::Function))) {
            Mode::Condition
        } else {
            Mode::Feature
        };
        self.grouped(w, node, mode);
    }

    fn function(&self, w: &mut Writer<'a>, node: Node<'_>, parent: Mode) {
        let opener = self.text(node.children[0].span);
        // A style query compares a custom property's token sequence. The
        // declaration may live in another stylesheet or be supplied by JS.
        if opener.eq_ignore_ascii_case("style(") {
            w.literal_text(self.text(node.span));
            return;
        }
        if parent == Mode::Import && opener.eq_ignore_ascii_case("supports(") {
            self.condition_group(w, node);
            return;
        }
        if parent == Mode::Condition && opener.eq_ignore_ascii_case("selector(") {
            self.grouped(w, node, Mode::Selector);
            return;
        }
        if EXTENDED && parent == Mode::Condition && one_of(opener, &["and(", "or(", "not("]) {
            w.literal_text(self.text(node.span));
            return;
        }
        if !EXTENDED {
            // Plugin arguments can contain wildcards rather than products.
            if matches!(opener, "--value(" | "--modifier(") {
                w.literal_text(self.text(node.span));
                return;
            }
            // A substitution with a nonempty fallback carries arbitrary
            // tokens. A single name in canonical form needs no inner group.
            if self.bare_substitution(node) {
                w.text(self.text(node.span));
                return;
            }
            if opener.eq_ignore_ascii_case("var(") || opener.eq_ignore_ascii_case("env(") {
                let args = inside(node);
                if args.last().is_some_and(|arg| arg.kind != Token(K::Comma))
                    && siblings(args).any(|n| n.kind == Token(K::Comma))
                {
                    w.literal_text(self.text(node.span));
                    return;
                }
            }
            if matches!(parent, Mode::Condition | Mode::Feature)
                && one_of(opener, &["not(", "and(", "or("])
            {
                w.text(&opener[..opener.len() - 1]);
                w.text(" (");
                self.group_contents(w, "(", inside(node), Mode::Feature);
                w.text(")");
                return;
            }
            if parent == Mode::Import && self.text(node.span)[opener.len()..].starts_with("//") {
                w.literal_text(self.text(node.span));
                return;
            }
            if parent == Mode::Selector
                && one_of(
                    opener,
                    &[
                        "nth-child(",
                        "nth-last-child(",
                        "nth-of-type(",
                        "nth-last-of-type(",
                    ],
                )
            {
                self.nth(w, node, opener);
                return;
            }
            let mode = match parent {
                Mode::Selector => Mode::Selector,
                _ if parent != Mode::Font
                    && one_of(
                        opener,
                        &[
                            "calc(",
                            "min(",
                            "max(",
                            "clamp(",
                            "-webkit-calc(",
                            "-moz-calc(",
                        ],
                    ) =>
                {
                    Mode::Math
                }
                Mode::Directive | Mode::Arguments => Mode::Arguments,
                Mode::Font => Mode::Font,
                _ => Mode::Value,
            };
            self.grouped(w, node, mode);
            return;
        }
        if parent == Mode::Selector
            && self.options.dialect == Dialect::Less
            && self.source[..node.span.start as usize].ends_with('.')
        {
            self.less_argument(w, node, true);
            return;
        }
        if parent == Mode::Selector
            && one_of(
                opener,
                &[
                    "nth-child(",
                    "nth-last-child(",
                    "nth-of-type(",
                    "nth-last-of-type(",
                ],
            )
        {
            self.nth(w, node, opener);
            return;
        }
        if self.options.dialect == Dialect::Less
            && opener.eq_ignore_ascii_case("extend(")
            && matches!(parent, Mode::Selector | Mode::Value)
        {
            w.text(opener);
            let parts = inside(node);
            if siblings(parts).any(|n| n.kind == Token(K::Comma)) {
                w.group(parent == Mode::Value, |w| {
                    w.indent(|w| {
                        w.soft_line();
                        self.arguments(w, parts, Mode::Selector);
                    });
                    w.soft_line();
                });
            } else {
                self.compound(w, parts);
            }
            w.text(")");
            return;
        }
        let mode = match parent {
            Mode::Selector
                if one_of(
                    opener,
                    &[
                        "is(",
                        "where(",
                        "not(",
                        "has(",
                        "extend(",
                        "matches(",
                        "any(",
                        "host(",
                        "host-context(",
                        "slotted(",
                    ],
                ) =>
            {
                Mode::Selector
            }
            Mode::Selector if module_scope(&opener[..opener.len() - 1]) => {
                if opener.bytes().any(|c| c.is_ascii_uppercase()) {
                    w.literal_text(self.text(node.span));
                    return;
                }
                Mode::Selector
            }
            Mode::Font
                if self.options.dialect == Dialect::Scss
                    && opener.eq_ignore_ascii_case("calc(") =>
            {
                Mode::Font
            }
            _ if opener.eq_ignore_ascii_case("calc(")
                || self.options.dialect == Dialect::Less
                    && one_of(opener, &["min(", "max(", "clamp("]) =>
            {
                Mode::Math
            }
            _ if one_of(opener, &["var(", "env("]) => {
                if self.bare_substitution(node)
                    || inside(node)
                        .last()
                        .is_some_and(|n| n.kind == Token(K::Comma))
                {
                    w.literal_text(self.text(node.span));
                    return;
                }
                Mode::Value
            }
            _ => Mode::Arguments,
        };
        if mode == Mode::Selector {
            // Only pseudo-functions use selector spelling. The name of a
            // selector query belongs to the enclosing condition.
            text::lowercase(w, opener);
            self.finish_group(w, node, opener, mode);
        } else if mode == Mode::Arguments && self.options.dialect == Dialect::Scss {
            self.binding().grouped(w, node, mode);
        } else if self.spelling == Spelling::LessBinding && inside(node).len() > 1 {
            Self {
                keep_nested_quotes: true,
                ..*self
            }
            .grouped(w, node, mode);
        } else {
            self.grouped(w, node, mode);
        }
    }

    pub(super) fn grouped(&self, w: &mut Writer<'a>, node: Node<'_>, mode: Mode) {
        let opener = if node.kind == Region(S::Parentheses) {
            "("
        } else {
            self.text(node.children[0].span)
        };
        w.text(opener);
        self.finish_group(w, node, opener, mode);
    }

    fn finish_group(&self, w: &mut Writer<'a>, node: Node<'_>, opener: &str, mode: Mode) {
        let inner = inside(node);
        if !EXTENDED {
            self.group_contents(w, opener, inner, mode);
        } else if !inner.is_empty() {
            self.preprocessor_group(w, opener, inner, mode);
        }
        w.text(")");
    }
}
