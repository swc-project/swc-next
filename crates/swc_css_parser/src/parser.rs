//! CSS nesting and preprocessor statements can require looking past a colon.
//! Queue that ambiguous prefix once. The ordinary component parser drains
//! the queue in order, without retokenizing or replaying sink callbacks.

use smallvec::SmallVec;

use crate::{
    AtRuleKind as At, Dialect, ErrorKind as Error, Event, EventKind, Sink, SyntaxKind as S,
    TokenKind as K,
    lexer::{Lexer, Token, custom_name},
    span_text,
};

pub(super) const MAX_DEPTH: usize = 128;

/// Parse a stylesheet with a custom [Sink]. At more than 128 nested blocks
/// or component values the parser emits a diagnostic and continues emitting
/// tokens without assigning more nested roles until the group closes.
///
/// # Panics
///
/// Panics before the first event if the input exceeds [u32::MAX] bytes.
pub fn parse_with(source: &str, sink: &mut (impl Sink + ?Sized)) {
    stylesheet::<false, false>(source, sink, Dialect::Css);
}

/// Parse CSS with PostCSS extensions such as root declarations, nested
/// properties, plugin directives, variables and computed URLs. The standard
/// [crate::parse] grammar and its diagnostics remain independent.
///
/// # Panics
///
/// Panics before the first event if the input exceeds [u32::MAX] bytes.
pub fn parse_postcss(source: &str, mut emit: impl FnMut(Event)) {
    parse_postcss_with(source, &mut emit);
}

/// Like [parse_postcss] with a custom [Sink].
///
/// # Panics
///
/// Panics before the first event if the input exceeds [u32::MAX] bytes.
pub fn parse_postcss_with(source: &str, sink: &mut (impl Sink + ?Sized)) {
    stylesheet::<false, true>(source, sink, Dialect::Css);
}

// Specialize the CSS scanner and parser so a plain stylesheet never pays for
// dialect dispatch in its token loop. SCSS and Less share the extended path.
pub(super) fn stylesheet<const EXTENDED: bool, const POSTCSS: bool>(
    source: &str,
    sink: &mut (impl Sink + ?Sized),
    dialect: Dialect,
) {
    u32::try_from(source.len()).expect("CSS source exceeds u32::MAX bytes");
    let mut lexer = Lexer::<EXTENDED, POSTCSS>::new(source, dialect);
    let mut parser = Parser {
        source,
        sink,
        token: lexer.next(),
        lexer,
        pending: Lookahead::new(),
        depth: 0,
    };
    parser.start(S::Stylesheet);
    // A front matter header can otherwise be mistaken for a long selector
    // ending at the first rule block. Leave it to the embedding language.
    if EXTENDED
        && source
            .strip_prefix('\u{feff}')
            .unwrap_or(source)
            .strip_prefix("---")
            .is_some_and(|tail| tail.starts_with(['\n', '\r']))
    {
        parser.error(Error::Unexpected);
    }
    parser.items(Body::Rules);
    parser.end(S::Stylesheet);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Body {
    Rules,
    Style,
}

// A normal declaration fits in the fixed prefix. Keep that prefix in
// place even for a long selector, so draining the queue only needs the
// read index, without repeatedly checking the storage variant.
const INLINE_TOKENS: usize = 64;
struct Lookahead {
    prefix: [Token; INLINE_TOKENS],
    overflow: Vec<Token>,
    read: usize,
    len: usize,
}

impl Lookahead {
    fn new() -> Self {
        Self {
            prefix: [Token {
                kind: K::Eof,
                span: (0..0).into(),
            }; INLINE_TOKENS],
            overflow: Vec::new(),
            read: 0,
            len: 0,
        }
    }

    fn get(&self, index: usize) -> Token {
        debug_assert!(index < self.len);
        if index < INLINE_TOKENS {
            self.prefix[index]
        } else {
            self.overflow[index - INLINE_TOKENS]
        }
    }

    fn push(&mut self, token: Token) {
        if self.len < INLINE_TOKENS {
            self.prefix[self.len] = token;
        } else {
            if self.len == INLINE_TOKENS {
                self.start_overflow();
            }
            self.overflow.push(token);
        }
        self.len += 1;
    }

    // Only reset the spill buffer for a lookahead that actually needs it.
    // Draining ordinary declarations touches just the inline prefix.
    #[cold]
    fn start_overflow(&mut self) {
        self.overflow.clear();
        self.overflow.reserve(INLINE_TOKENS);
    }

    fn pop(&mut self) -> Option<Token> {
        if self.len == 0 {
            return None;
        }
        let t = self.get(self.read);
        self.read += 1;
        if self.read == self.len {
            self.read = 0;
            self.len = 0;
        }
        Some(t)
    }
}

struct Parser<'a, 's, T: ?Sized, const EXTENDED: bool, const POSTCSS: bool> {
    source: &'a str,
    sink: &'s mut T,
    lexer: Lexer<'a, EXTENDED, POSTCSS>,
    token: Token,
    pending: Lookahead,
    depth: usize,
}

impl<T: Sink + ?Sized, const EXTENDED: bool, const POSTCSS: bool>
    Parser<'_, '_, T, EXTENDED, POSTCSS>
{
    fn boundary(&mut self, kind: EventKind) {
        let at = self.token.span.start;
        self.sink.event(Event {
            kind,
            span: (at..at).into(),
        });
    }

    fn start(&mut self, kind: S) {
        self.boundary(EventKind::Start(kind));
    }

    fn end(&mut self, kind: S) {
        self.boundary(EventKind::End(kind));
    }

    #[cold]
    fn error(&mut self, error: Error) {
        self.boundary(EventKind::Error(error));
    }

    #[inline(always)]
    fn bump(&mut self) {
        let Token { kind, span } = self.token;
        match kind {
            K::Eof => unreachable!(),
            K::BadUrl => self.error(Error::InvalidUrl),
            K::BadString => self.error(Error::InvalidString),
            K::BadComment => self.error(Error::UnterminatedComment),
            K::BadEscape => self.error(Error::InvalidEscape),
            _ => {}
        }
        self.sink.event(Event {
            kind: EventKind::Token(kind),
            span,
        });
        self.token = self.pending.pop().unwrap_or_else(|| self.lexer.next());
    }

    fn eat(&mut self, kind: K) -> bool {
        if self.token.kind != kind {
            return false;
        }
        self.bump();
        true
    }

    fn expect(&mut self, kind: K) {
        if !self.eat(kind) {
            self.error(Error::Expected(kind));
        }
    }

    #[inline(always)]
    fn ahead(&mut self, offset: usize) -> K {
        let index = self.pending.read + offset;
        if index < self.pending.len {
            return self.pending.get(index).kind;
        }
        debug_assert_eq!(index, self.pending.len);
        let token = self.lexer.next();
        self.pending.push(token);
        token.kind
    }

    fn next_significant(&mut self) -> (usize, K) {
        let mut i = 0;
        loop {
            let kind = self.ahead(i);
            if !kind.is_trivia() {
                return (i, kind);
            }
            i += 1;
        }
    }

    // A colon in a type selector (e.g. a:hover) can look like a declaration.
    // Only inspect this item's head. Nested rules start at the first exposed
    // brace. In style blocks a dashed name and colon always commit to a
    // custom property, whose value may contain arbitrary blocks.
    fn item_kind(&mut self, body: Body) -> S {
        if EXTENDED {
            return self.preprocessor_item(body);
        }
        if POSTCSS
            && (matches!(self.token.kind, K::Variable | K::Delim('*' | '+' | '$'))
                || body == Body::Style
                    && matches!(self.token.kind, K::Hash | K::Colon | K::Delim('.')))
        {
            return self.postcss_item();
        }
        if self.token.kind != K::Ident {
            return S::QualifiedRule;
        }
        let custom = custom_name(span_text(self.source, self.token.span));
        if !POSTCSS && body == Body::Rules && !custom {
            return S::QualifiedRule;
        }
        let (i, next) = self.next_significant();
        if next != K::Colon {
            if POSTCSS && i == 0 && matches!(next, K::Delim('$' | '+')) {
                return self.postcss_item();
            }
            return S::QualifiedRule;
        }
        if custom {
            if POSTCSS && body == Body::Rules {
                let mut next = i + 1;
                while self.ahead(next).is_trivia() {
                    next += 1;
                }
                // A block-valued mixin can occur at the root. A pseudo
                // selector after the colon still starts an invalid rule.
                if self.ahead(next) == K::LBrace {
                    return S::CustomProperty;
                }
            }
            return match body {
                Body::Style => S::CustomProperty,
                Body::Rules => S::InvalidRule,
            };
        }
        let kind = self.before_block(i + 1, S::Declaration);
        // At the root an unterminated declaration can equally be a selector
        // being typed (a:hover). Require an explicit statement terminator.
        if POSTCSS
            && body == Body::Rules
            && kind == S::Declaration
            && self.pending.len > 0
            && self.pending.get(self.pending.len - 1).kind == K::Eof
        {
            return S::QualifiedRule;
        }
        kind
    }

    // PostCSS plugins can form a property name from adjacent tokens,
    // including $(name) substitutions. A following block still distinguishes
    // a nested selector from a declaration with the same prefix.
    fn postcss_item(&mut self) -> S {
        let mut named = matches!(self.token.kind, K::Ident | K::Hash | K::Variable);
        let mut substitution = self.token.kind == K::Delim('$');
        let mut i = 0;
        loop {
            if substitution {
                if self.ahead(i) != K::LParen
                    || self.ahead(i + 1) != K::Ident
                    || self.ahead(i + 2) != K::RParen
                {
                    return S::QualifiedRule;
                }
                i += 3;
                named = true;
            }
            let k = self.ahead(i);
            substitution = k == K::Delim('$');
            match k {
                K::Ident | K::Variable | K::Dimension | K::Number => named = true,
                K::Delim('$' | '-' | '+' | '.') => {}
                _ => break,
            }
            i += 1;
        }
        while self.ahead(i).is_trivia() {
            i += 1;
        }
        if named && self.ahead(i) == K::Colon {
            self.before_block(i + 1, S::Declaration)
        } else {
            S::QualifiedRule
        }
    }

    // Look only as far as the first exposed block or statement terminator.
    // A Less mixin can have exactly the same head as a qualified rule.
    fn before_block(&mut self, mut i: usize, statement: S) -> S {
        let mut empty = true;
        let start = i;
        loop {
            let k = self.ahead(i);
            i += 1;
            match k {
                K::Eof | K::Semicolon | K::RBrace | K::RParen | K::RBracket => break,
                // A Less detached ruleset can be assigned to @page too.
                K::LBrace if empty && statement == S::VariableDeclaration => break,
                K::LBrace if statement == S::Declaration => {
                    // In SCSS only an adjacent pseudo-class or pseudo-element
                    // can turn this property prefix into a nested selector.
                    if EXTENDED && self.lexer.dialect == Dialect::Scss {
                        return match self.ahead(start) {
                            K::Ident | K::Function | K::Colon | K::InterpolationStart => {
                                S::QualifiedRule
                            }
                            _ => S::PropertyGroup,
                        };
                    }
                    if POSTCSS && (empty || self.ahead(start) == K::Whitespace) {
                        return S::PropertyGroup;
                    }
                    // A lone block is allowed as a declaration value.
                    if empty {
                        break;
                    }
                    return S::QualifiedRule;
                }
                K::LBrace => return S::QualifiedRule,
                K::Function | K::LParen | K::LBracket | K::InterpolationStart => {
                    if !self.lookahead_group(&mut i, k) {
                        break;
                    }
                }
                k if k.is_trivia() => continue,
                _ => {}
            }
            empty = false;
        }
        statement
    }

    // Only balanced components need a delimiter stack. Stop at a mismatch,
    // leaving recovery to the ordinary parser when it drains the queue.
    fn lookahead_group(&mut self, i: &mut usize, first: K) -> bool {
        let mut parents = SmallVec::<[K; 8]>::new();
        let mut close = match first {
            K::LBracket => K::RBracket,
            K::InterpolationStart => K::RBrace,
            _ => K::RParen,
        };
        if self.depth == MAX_DEPTH {
            return false;
        }
        loop {
            let k = self.ahead(*i);
            *i += 1;
            match k {
                K::Function | K::LParen | K::LBracket | K::LBrace | K::InterpolationStart => {
                    if self.depth + parents.len() + 1 == MAX_DEPTH {
                        return false;
                    }
                    parents.push(close);
                    close = match k {
                        K::LBracket => K::RBracket,
                        K::InterpolationStart | K::LBrace => K::RBrace,
                        _ => K::RParen,
                    };
                }
                K::RParen | K::RBracket | K::RBrace => {
                    if close != k {
                        return false;
                    }
                    let Some(parent) = parents.pop() else {
                        return true;
                    };
                    close = parent;
                }
                K::Eof => return false,
                _ => {}
            }
        }
    }

    fn preprocessor_item(&mut self, body: Body) -> S {
        let less = self.lexer.dialect == Dialect::Less;
        let first = self.token.kind;
        let mut i = 0;
        if less
            && (matches!(first, K::Hash | K::Delim('.' | '#' | '&'))
                || (matches!(first, K::Dimension | K::Number)
                    && span_text(self.source, self.token.span).starts_with('.')))
        {
            return self.before_block(0, S::MixinCall);
        }
        if less && first == K::Function {
            return S::MixinCall;
        }
        if !(less && first == K::Number)
            && !matches!(
                first,
                K::Ident | K::Variable | K::InterpolationStart | K::Delim('*')
            )
        {
            return S::QualifiedRule;
        }
        let mut variable = first == K::Variable;
        let mut interpolation = usize::from(first == K::InterpolationStart);
        let mut gap = false;
        // Names can consist of several adjacent interpolations and identifiers.
        // Only a colon outside interpolation ends a property name.
        loop {
            let k = self.ahead(i);
            match k {
                K::Eof => break,
                k if interpolation == 0 && k.is_trivia() => gap = true,
                K::Delim('+') if less && interpolation == 0 => gap = false,
                _ if gap && k != K::Colon => break,
                K::InterpolationStart => interpolation += 1,
                K::LBrace if interpolation > 0 => interpolation += 1,
                K::RBrace if interpolation > 0 => interpolation -= 1,
                _ if interpolation > 0 => {}
                K::Colon => {
                    if variable {
                        return S::VariableDeclaration;
                    }
                    if custom_name(span_text(self.source, self.token.span)) {
                        return if body == Body::Style {
                            S::CustomProperty
                        } else {
                            S::InvalidRule
                        };
                    }
                    return self.before_block(i + 1, S::Declaration);
                }
                K::Ident | K::Dimension | K::Number | K::Delim('-') => {}
                K::Delim('.') if !less && self.ahead(i + 1) == K::Variable => {
                    variable = true;
                    i += 1;
                }
                _ => break,
            }
            if interpolation + self.depth > MAX_DEPTH {
                break;
            }
            i += 1;
        }
        S::QualifiedRule
    }

    fn items(&mut self, body: Body) {
        loop {
            let token = self.token.kind;
            match token {
                K::Eof => return,
                K::RBrace if self.depth != 0 => return,
                K::RBrace => {
                    self.error(Error::Unexpected);
                    self.bump();
                }
                K::Cdo | K::Cdc if self.depth == 0 => self.bump(),
                K::Semicolon | K::Bom | K::Comment | K::LineComment | K::Whitespace => self.bump(),
                K::AtKeyword => self.at_rule(body),
                K::Delim('@')
                    if EXTENDED
                        && self.lexer.dialect == Dialect::Scss
                        && self.ahead(0) == K::InterpolationStart =>
                {
                    self.at_rule(body)
                }
                _ => match self.item_kind(body) {
                    S::QualifiedRule => self.qualified_rule(),
                    S::InvalidRule => self.invalid_rule(),
                    S::MixinCall if EXTENDED => self.mixin_call(),
                    kind => self.declaration(kind),
                },
            }
        }
    }

    fn mixin_call(&mut self) {
        self.start(S::MixinCall);
        // A standalone Less function such as each() is complete at its
        // matching ')'. An omitted semicolon must not absorb the next rule.
        if self.token.kind == K::Function {
            self.component();
            if self.token.kind.is_trivia() && self.next_significant().1 == K::Semicolon {
                while self.token.kind.is_trivia() {
                    self.bump();
                }
            }
        } else {
            self.prelude();
        }
        self.eat(K::Semicolon);
        self.end(S::MixinCall);
    }

    // Only interpret a custom value as a declaration list if one complete
    // block is its entire value. In particular, a following nested rule
    // without a semicolon belongs to the same opaque component sequence.
    fn declaration_block(&mut self) -> bool {
        let mut i = 0;
        #[derive(Clone, Copy, PartialEq)]
        enum State {
            Name,
            Colon,
            FirstValue,
            Value,
        }
        let mut state = State::Name;
        let mut depth = 0;
        loop {
            let token = self.ahead(i);
            i += 1;
            match token {
                K::Eof | K::LBrace => return false,
                K::RBrace if depth == 0 => {
                    if !matches!(state, State::Name | State::Value) {
                        return false;
                    }
                    while self.ahead(i) == K::Whitespace {
                        i += 1;
                    }
                    return matches!(self.ahead(i), K::Eof | K::RBrace | K::Semicolon);
                }
                k if k.is_trivia() => continue,
                K::Ident if state == State::Name => state = State::Colon,
                K::Colon if state == State::Colon => state = State::FirstValue,
                _ if matches!(state, State::Name | State::Colon) => return false,
                K::LParen | K::Function | K::LBracket => {
                    depth += 1;
                    state = State::Value;
                }
                K::RParen | K::RBracket if depth > 0 => depth -= 1,
                K::Semicolon if depth == 0 => {
                    if state != State::Value {
                        return false;
                    }
                    state = State::Name;
                }
                _ => state = State::Value,
            }
        }
    }

    fn declaration(&mut self, kind: S) {
        self.start(kind);
        if !EXTENDED {
            self.bump();
        }
        if EXTENDED || POSTCSS && self.token.kind != K::Colon {
            while !matches!(
                self.token.kind,
                K::Colon | K::Eof | K::RBrace | K::Semicolon | K::LBrace
            ) {
                self.component();
            }
        } else {
            while self.token.kind.is_trivia() {
                self.bump();
            }
        }
        // Switch before consuming ':' since bump lexes the following token.
        let raw_value =
            EXTENDED && kind == S::CustomProperty && self.lexer.dialect == Dialect::Scss;
        let previous = self.lexer.raw_value;
        if raw_value {
            self.lexer.raw_value = true;
        }
        self.expect(K::Colon);
        self.start(S::Value);
        let mut empty = true;
        while !matches!(self.token.kind, K::Eof | K::RBrace | K::Semicolon) {
            if (EXTENDED || POSTCSS) && self.token.kind == K::LBrace {
                if kind == S::PropertyGroup {
                    break;
                }
                if empty && kind == S::VariableDeclaration && self.lexer.dialect == Dialect::Less {
                    // A detached ruleset is a complete value even when its
                    // optional terminator is followed by another statement.
                    self.group(S::Block, K::RBrace, Some(Body::Style));
                    empty = false;
                    break;
                }
                if empty && kind == S::CustomProperty && self.declaration_block() {
                    self.group(S::Block, K::RBrace, Some(Body::Style));
                    empty = false;
                    continue;
                }
            }
            empty &= self.token.kind.is_trivia();
            self.component();
        }
        if empty
            && !(POSTCSS && self.token.kind == K::Semicolon)
            && ((kind == S::Declaration && !(EXTENDED && self.lexer.dialect == Dialect::Less))
                || (EXTENDED && kind == S::VariableDeclaration))
        {
            self.error(Error::ExpectedValue);
        }
        if raw_value {
            self.lexer.raw_value = previous;
        }
        self.end(S::Value);
        if (EXTENDED || POSTCSS) && kind == S::PropertyGroup && self.token.kind == K::LBrace {
            self.group(S::Block, K::RBrace, Some(Body::Style));
        }
        self.eat(K::Semicolon);
        self.end(kind);
    }

    // In a rule list the dashed-name/colon prefix is invalid. Discard only
    // through its own block, unlike a custom value which runs to a semicolon.
    fn invalid_rule(&mut self) {
        self.start(S::InvalidRule);
        self.error(Error::Unexpected);
        self.prelude();
        if self.token.kind == K::LBrace {
            self.component();
        } else {
            self.eat(K::Semicolon);
        }
        self.end(S::InvalidRule);
    }

    fn qualified_rule(&mut self) {
        self.start(S::QualifiedRule);
        self.start(S::SelectorList);
        loop {
            self.start(S::Selector);
            let mut empty = true;
            while !matches!(
                self.token.kind,
                K::Eof | K::Comma | K::Semicolon | K::LBrace | K::RBrace
            ) {
                empty &= self.token.kind.is_trivia();
                self.component();
            }
            if empty {
                self.error(Error::ExpectedSelector);
            }
            self.end(S::Selector);
            if self.token.kind != K::Comma {
                break;
            }
            if EXTENDED
                && self.lexer.dialect == Dialect::Scss
                && self.next_significant().1 == K::LBrace
            {
                // A trailing comma does not introduce an empty selector.
                self.bump();
                while self.token.kind.is_trivia() {
                    self.bump();
                }
                break;
            }
            self.bump();
        }
        self.end(S::SelectorList);
        if self.token.kind == K::LBrace {
            self.group(S::Block, K::RBrace, Some(Body::Style));
        } else {
            self.error(Error::Expected(K::LBrace));
            self.eat(K::Semicolon);
        }
        self.end(S::QualifiedRule);
    }

    fn prelude(&mut self) {
        while !matches!(
            self.token.kind,
            K::Eof | K::Semicolon | K::LBrace | K::RBrace
        ) {
            self.component();
        }
    }

    // In an unquoted import a protocol-relative reference can consume
    // both the closing parenthesis and terminator as one silent comment.
    // Keep that last component opaque. A real unclosed group must still
    // produce its normal diagnostic, and recovery cannot cross a rule.
    fn import_reference(&mut self) -> bool {
        if self.token.kind != K::Function {
            return false;
        }
        let mut i = 0;
        while self.ahead(i) == K::Whitespace {
            i += 1;
        }
        if self.ahead(i) == K::Semicolon {
            i += 1;
            while self.ahead(i) == K::Whitespace {
                i += 1;
            }
        }
        if self.ahead(i) != K::LineComment {
            return false;
        }
        let comment = span_text(self.source, self.pending.get(self.pending.read + i).span);
        let Some(target) = comment.trim_end().strip_suffix(");") else {
            return false;
        };
        if target.len() <= 2 || target.contains(char::is_whitespace) {
            return false;
        }
        let mut next = i + 1;
        while self.ahead(next) == K::Whitespace {
            next += 1;
        }
        if self.ahead(next) != K::Eof {
            return false;
        }
        for _ in 0..=i + 1 {
            self.bump();
        }
        true
    }

    fn at_rule(&mut self, parent: Body) {
        let name = &span_text(self.source, self.token.span)[1..];
        let mut at = if EXTENDED && self.lexer.dialect == Dialect::Scss && directive(name) {
            At::Scss
        } else {
            at_rule_kind(name)
        };
        if EXTENDED {
            if at == At::Unknown {
                at = match name {
                    "-moz-keyframes" | "-o-keyframes" => At::Keyframes,
                    "document"
                    | "-moz-document"
                    | "host"
                    | "-ms-viewport"
                    | "viewport"
                    | "top-left-corner"
                    | "top-left"
                    | "top-center"
                    | "top-right"
                    | "top-right-corner"
                    | "bottom-left-corner"
                    | "bottom-left"
                    | "bottom-center"
                    | "bottom-right"
                    | "bottom-right-corner"
                    | "left-top"
                    | "left-middle"
                    | "left-bottom"
                    | "right-top"
                    | "right-middle"
                    | "right-bottom" => At::Descriptors,
                    _ => At::Unknown,
                };
            }
            if self.lexer.dialect == Dialect::Less {
                let (i, next) = self.next_significant();
                match next {
                    K::Colon
                        if !name.eq_ignore_ascii_case("page")
                            || self.before_block(i + 1, S::VariableDeclaration)
                                != S::QualifiedRule =>
                    {
                        return self.declaration(S::VariableDeclaration);
                    }
                    // A detached ruleset call has an adjacent empty argument
                    // list. Its variable name can also be a CSS keyword.
                    K::LParen if i == 0 && self.ahead(1) == K::RParen => {
                        return self.mixin_call();
                    }
                    _ => {}
                }
            }
        }
        if POSTCSS && at == At::Unknown {
            at = match name {
                "font-feature-values"
                | "stylistic"
                | "styleset"
                | "character-variant"
                | "swash"
                | "ornaments"
                | "annotation"
                | "viewport"
                | "-ms-viewport"
                | "nest"
                | "utility"
                | "define-mixin" => At::Descriptors,
                _ if directive(name) => At::Scss,
                _ => At::Unknown,
            };
        }
        self.start(S::AtRule(at));
        self.bump();
        self.start(S::Prelude);
        if EXTENDED && at == At::Scss && !matches!(name, "else" | "content" | "at-root") {
            while self.token.kind.is_trivia() {
                self.bump();
            }
            if matches!(
                self.token.kind,
                K::LBrace | K::RBrace | K::Eof | K::Semicolon
            ) {
                self.error(Error::ExpectedValue);
            }
        }
        if EXTENDED && at == At::Import {
            while !matches!(
                self.token.kind,
                K::Eof | K::Semicolon | K::LBrace | K::RBrace
            ) {
                if self.import_reference() {
                    self.end(S::Prelude);
                    self.end(S::AtRule(at));
                    return;
                }
                self.component();
            }
        } else {
            self.prelude();
        }
        self.end(S::Prelude);
        if self.token.kind == K::LBrace {
            match at {
                At::Unknown
                    if EXTENDED
                        && (self.lexer.dialect == Dialect::Less
                            && (self.before_block(0, S::Declaration) == S::QualifiedRule
                                || self.declaration_block())
                            || self.ahead(0) == K::RBrace) =>
                {
                    self.group(S::Block, K::RBrace, Some(Body::Style))
                }
                At::Import if POSTCSS => self.group(S::Block, K::RBrace, Some(Body::Style)),
                At::Unknown | At::Import | At::Namespace => self.component(),
                // An @scope block accepts declarations even at the stylesheet root.
                At::Descriptors | At::Scope | At::Scss => {
                    self.group(S::Block, K::RBrace, Some(Body::Style))
                }
                At::Keyframes => self.group(S::Block, K::RBrace, Some(Body::Rules)),
                _ => self.group(S::Block, K::RBrace, Some(parent)),
            }
        } else if EXTENDED && at == At::Scss {
            if matches!(
                name,
                "mixin" | "function" | "if" | "else" | "for" | "each" | "while" | "at-root"
            ) {
                self.error(Error::Expected(K::LBrace));
            }
            self.eat(K::Semicolon);
        } else if !(POSTCSS && at == At::Unknown && self.token.kind == K::RBrace) {
            self.expect(K::Semicolon);
        }
        self.end(S::AtRule(at));
    }

    #[inline(always)]
    fn component(&mut self) {
        match self.token.kind {
            K::Function => self.group(S::Function, K::RParen, None),
            K::LParen => self.group(S::Parentheses, K::RParen, None),
            K::LBracket => self.group(S::Brackets, K::RBracket, None),
            K::LBrace => self.group(S::Braces, K::RBrace, None),
            K::InterpolationStart if EXTENDED => self.group(S::Interpolation, K::RBrace, None),
            K::RParen | K::RBracket => {
                self.error(Error::Unexpected);
                self.bump();
            }
            _ => self.bump(),
        }
    }

    fn group(&mut self, kind: S, close: K, body: Option<Body>) {
        if self.depth == MAX_DEPTH {
            self.skip_group();
            return;
        }
        self.start(kind);
        let interpolation = EXTENDED && kind == S::Interpolation && self.lexer.raw_value;
        if interpolation {
            self.lexer.raw_value = false;
        }
        self.bump();
        self.depth += 1;
        if let Some(body) = body {
            self.items(body);
        } else {
            if EXTENDED && kind == S::Interpolation {
                while self.token.kind.is_trivia() {
                    self.bump();
                }
                if self.token.kind == close {
                    self.error(Error::ExpectedValue);
                }
            }
            // Leave a block closer for the enclosing rule when a function
            // or bracket is incomplete, so the next rule can still be read.
            while self.token.kind != close && !matches!(self.token.kind, K::Eof | K::RBrace) {
                self.component();
            }
        }
        if interpolation {
            self.lexer.raw_value = true;
        }
        self.expect(close);
        self.depth -= 1;
        self.end(kind);
    }

    fn skip_group(&mut self) {
        self.error(Error::NestingLimit);
        let mut depth = 1;
        self.bump();
        while depth != 0 && self.token.kind != K::Eof {
            match self.token.kind {
                K::Function | K::LBrace | K::LBracket | K::LParen | K::InterpolationStart => {
                    depth += 1
                }
                K::RBrace | K::RBracket | K::RParen => depth -= 1,
                _ => {}
            }
            self.bump();
        }
    }
}

fn at_rule_kind(name: &str) -> At {
    const NAMES: &[(&str, At)] = &[
        ("media", At::Media),
        ("supports", At::Supports),
        ("container", At::Container),
        ("layer", At::Layer),
        ("scope", At::Scope),
        ("starting-style", At::StartingStyle),
        ("keyframes", At::Keyframes),
        ("-webkit-keyframes", At::Keyframes),
        ("font-face", At::Descriptors),
        ("property", At::Descriptors),
        ("page", At::Descriptors),
        ("font-palette-values", At::Descriptors),
        ("counter-style", At::Descriptors),
        ("position-try", At::Descriptors),
        ("import", At::Import),
        ("namespace", At::Namespace),
    ];
    NAMES
        .iter()
        .find_map(|&(word, kind)| name.eq_ignore_ascii_case(word).then_some(kind))
        .unwrap_or(At::Unknown)
}

fn directive(name: &str) -> bool {
    matches!(
        name,
        "mixin"
            | "include"
            | "function"
            | "return"
            | "if"
            | "else"
            | "for"
            | "each"
            | "while"
            | "extend"
            | "content"
            | "use"
            | "forward"
            | "debug"
            | "warn"
            | "error"
            | "at-root"
    )
}
