//! CSS nesting and preprocessor statements can require looking past a colon.
//! Queue that ambiguous prefix once. The ordinary component parser drains
//! the queue in order, without retokenizing or replaying sink callbacks.

use crate::{
    AtRuleKind as At, Dialect, ErrorKind as Error, Event, EventKind, ParseOptions, Response, Sink,
    Span, SyntaxKind as S, TokenKind as K,
    lexer::{Lexer, Token, ascii_prefix, custom_name},
    recovery::closes_group,
    span_text,
};

pub(super) const MAX_DEPTH: usize = 128;

/// Parse a stylesheet in source order. On completion all regions are balanced,
/// even after syntax errors. At the nesting limit, the parser reports an error
/// and emits tokens without deeper roles until the group closes.
/// Unknown at-rule bodies and preprocessor expressions are component values.
///
/// # Panics
///
/// Panics before the first event if the input exceeds [u32::MAX] bytes.
pub fn parse<R: Response>(source: &str, options: ParseOptions, sink: impl Sink<R>) -> R {
    parse_body(source, options, sink, Body::Rules)
}

/// Parse the contents of a style block without its outer braces. The root
/// remains [SyntaxKind::Stylesheet](crate::SyntaxKind::Stylesheet), but
/// declarations and nested rules are valid directly inside it. All spans
/// refer to the supplied fragment.
///
/// # Panics
///
/// Panics before the first event if the input exceeds [u32::MAX] bytes.
pub fn parse_style_block<R: Response>(
    source: &str,
    options: ParseOptions,
    sink: impl Sink<R>,
) -> R {
    parse_body(source, options, sink, Body::Style)
}

fn parse_body<R: Response>(
    source: &str,
    options: ParseOptions,
    sink: impl Sink<R>,
    body: Body,
) -> R {
    let emit = crate::emitter(sink);
    let dialect = options.dialect;
    R::from_result(match dialect {
        Dialect::Css => stylesheet::<false, false, _>(source, emit, dialect, body),
        Dialect::PostCss => stylesheet::<false, true, _>(source, emit, dialect, body),
        Dialect::Scss | Dialect::Less => stylesheet::<true, false, _>(source, emit, dialect, body),
    })
}

// Specialize the CSS scanner and parser so a plain stylesheet never pays for
// dialect dispatch in its token loop. SCSS and Less share the extended path.
fn stylesheet<const EXTENDED: bool, const POSTCSS: bool, E>(
    source: &str,
    emit: impl FnMut(Event) -> Result<(), E>,
    dialect: Dialect,
    body: Body,
) -> Result<(), E> {
    u32::try_from(source.len()).expect("CSS source exceeds u32::MAX bytes");
    let mut lexer = Lexer::<EXTENDED, POSTCSS>::new(source, dialect);
    let mut parser = Parser {
        source,
        emit,
        token: lexer.first(),
        token_start: 0,
        lexer,
        pending: Lookahead::new(),
        depth: 0,
        condition_checked_until: None,
    };
    parser.start(S::Stylesheet)?;
    parser.items(body)?;
    parser.end(S::Stylesheet)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Body {
    Rules,
    Style,
    // The custom property probe has already ruled out nested selectors.
    Declarations,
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
                end: 0,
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

struct Parser<'a, T, const EXTENDED: bool, const POSTCSS: bool> {
    source: &'a str,
    emit: T,
    lexer: Lexer<'a, EXTENDED, POSTCSS>,
    token: Token,
    // Tokens partition the input, including trivia and errors. Lookahead
    // stores just their ends and only bump advances this cursor.
    token_start: u32,
    pending: Lookahead,
    depth: usize,
    // In a conditional prelude, the byte boundary already known to be
    // balanced. Nested groups can reuse the same delimiter check.
    condition_checked_until: Option<u32>,
}

impl<E, T: FnMut(Event) -> Result<(), E>, const EXTENDED: bool, const POSTCSS: bool>
    Parser<'_, T, EXTENDED, POSTCSS>
{
    fn token_span(&self) -> Span {
        (self.token_start..self.token.end).into()
    }

    fn boundary(&mut self, kind: EventKind) -> Result<(), E> {
        let at = self.token_start;
        (self.emit)(Event {
            kind,
            span: (at..at).into(),
        })
    }

    fn start(&mut self, kind: S) -> Result<(), E> {
        self.boundary(EventKind::Start(kind))
    }

    fn end(&mut self, kind: S) -> Result<(), E> {
        self.boundary(EventKind::End(kind))
    }

    fn emit_at_token(&mut self, kind: EventKind) -> Result<(), E> {
        let span = self.token_span();
        (self.emit)(Event { kind, span })
    }

    #[cold]
    fn error(&mut self, error: Error) -> Result<(), E> {
        self.emit_at_token(EventKind::Error(error))
    }

    #[inline(always)]
    fn bump(&mut self) -> Result<(), E> {
        let Token { kind, end } = self.token;
        match kind {
            K::Eof => unreachable!(),
            K::BadUrl => self.error(Error::InvalidUrl)?,
            K::BadString => self.error(Error::InvalidString)?,
            K::BadComment => self.error(Error::UnterminatedComment)?,
            K::BadEscape => self.error(Error::InvalidEscape)?,
            _ => {}
        }
        self.emit_at_token(EventKind::Token(kind))?;
        self.token_start = end;
        self.token = self.pending.pop().unwrap_or_else(|| self.lexer.next());
        Ok(())
    }

    // Return the first non-trivia offset. Each component advances the
    // cursor, so callers can check for an empty region once at the end.
    #[inline]
    fn bump_trivia(&mut self) -> Result<u32, E> {
        while self.token.kind.is_trivia() {
            self.bump()?;
        }
        Ok(self.token_start)
    }

    fn eat(&mut self, kind: K) -> Result<bool, E> {
        if self.token.kind != kind {
            return Ok(false);
        }
        self.bump()?;
        Ok(true)
    }

    fn expect(&mut self, kind: K) -> Result<(), E> {
        if !self.eat(kind)? {
            self.error(Error::Expected(kind))?;
        }
        Ok(())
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

    fn significant_from(&mut self, mut i: usize) -> (usize, K) {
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
        if (EXTENDED || POSTCSS) && body == Body::Declarations && self.token.kind == K::Ident {
            return if custom_name(span_text(self.source, self.token_span())) {
                S::CustomProperty
            } else {
                S::Declaration
            };
        }
        // A directly adjacent colon need not be queued just to inspect the
        // value. The terminator probe can start at the colon itself.
        if body == Body::Style
            && self.token.kind == K::Ident
            && self.pending.len == 0
            && self.lexer.at_colon()
        {
            if custom_name(span_text(self.source, self.token_span())) {
                return S::CustomProperty;
            }
            if self.lexer.has_plain_terminator() {
                return S::Declaration;
            }
            // Preserve the token immediately after ':' for pseudo-classes
            // and property groups. Do not probe the same value twice.
            self.ahead(0);
            return self.before_block_tokens(1, S::Declaration);
        }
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
        let custom = custom_name(span_text(self.source, self.token_span()));
        if !POSTCSS && body == Body::Rules && !custom {
            return S::QualifiedRule;
        }
        let (i, next) = self.significant_from(0);
        if next != K::Colon {
            if POSTCSS && i == 0 && matches!(next, K::Delim('$' | '+')) {
                return self.postcss_item();
            }
            return S::QualifiedRule;
        }
        if custom {
            if POSTCSS && body == Body::Rules {
                return self.postcss_custom_rule(i + 1);
            }
            return match body {
                Body::Style | Body::Declarations => S::CustomProperty,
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

    // A block-valued mixin can occur at the root. A pseudo
    // selector after the colon still starts an invalid rule.
    #[inline(never)]
    fn postcss_custom_rule(&mut self, offset: usize) -> S {
        if self.significant_from(offset).1 == K::LBrace {
            S::CustomProperty
        } else {
            S::InvalidRule
        }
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
        let (i, next) = self.significant_from(i);
        if named && next == K::Colon {
            self.before_block(i + 1, S::Declaration)
        } else {
            S::QualifiedRule
        }
    }

    // Look only as far as the first exposed block or statement terminator.
    // A Less mixin can have exactly the same head as a qualified rule.
    fn before_block(&mut self, i: usize, statement: S) -> S {
        // Only probe at the lexer cursor. If a simple declaration ends
        // before a block can start, its value needs no token queue.
        if statement == S::Declaration
            && self.pending.read + i == self.pending.len
            && self.lexer.has_plain_terminator()
        {
            return statement;
        }
        self.before_block_tokens(i, statement)
    }

    fn before_block_tokens(&mut self, mut i: usize, statement: S) -> S {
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

    fn lookahead_group(&mut self, i: &mut usize, first: K) -> bool {
        closes_group(first, self.depth, || {
            let token = self.ahead(*i);
            *i += 1;
            token
        })
    }

    // Only probe ambiguous braces. Do not enqueue the rest of the sheet:
    // following rules may require a different lexer mode, e.g. SCSS custom values.
    #[cold]
    fn starts_rule_block(&mut self) -> bool {
        let Some(until) = self.condition_checked_until else {
            return false;
        };
        let start = self.token_start;
        if start < until {
            return false;
        }
        let rest = &self.source[start as usize..];
        let mut lexer = Lexer::<EXTENDED, POSTCSS>::new(rest, self.lexer.dialect);
        let mut end = 0;
        if !closes_group(K::LParen, self.depth - 1, || {
            let token = lexer.next();
            end = token.end;
            token.kind
        }) {
            return true;
        }
        self.condition_checked_until = Some(start + end);
        false
    }

    fn preprocessor_item(&mut self, body: Body) -> S {
        let less = self.lexer.dialect == Dialect::Less;
        let first = self.token.kind;
        let mut i = 0;
        if less
            && (matches!(first, K::Hash | K::Delim('.' | '#' | '&'))
                || (matches!(first, K::Dimension | K::Number)
                    && span_text(self.source, self.token_span()).starts_with('.')))
        {
            // The lexer must be just past this token and closes_group must
            // have room to accept a single level of grouping.
            if self.pending.len == 0
                && self.depth < MAX_DEPTH
                && let Some(block) = self.lexer.less_head_has_block()
            {
                return if block {
                    S::QualifiedRule
                } else {
                    S::MixinCall
                };
            }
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
        if first == K::Variable && self.pending.len == 0 && self.lexer.at_colon() {
            return S::VariableDeclaration;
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
                    if custom_name(span_text(self.source, self.token_span())) {
                        return if body != Body::Rules {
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

    fn items(&mut self, body: Body) -> Result<(), E> {
        loop {
            let token = self.token.kind;
            match token {
                K::Eof => return Ok(()),
                K::RBrace if self.depth != 0 => return Ok(()),
                K::RBrace => self.unmatched_closer()?,
                K::Cdo | K::Cdc if self.depth == 0 => self.bump()?,
                K::Semicolon | K::Bom | K::Comment | K::LineComment | K::Whitespace => {
                    self.bump()?
                }
                K::AtKeyword => self.at_rule(body)?,
                K::Delim('@')
                    if EXTENDED
                        && self.lexer.dialect == Dialect::Scss
                        && self.ahead(0) == K::InterpolationStart =>
                {
                    self.at_rule(body)?
                }
                _ => match self.item_kind(body) {
                    S::QualifiedRule => self.qualified_rule()?,
                    S::InvalidRule => self.invalid_rule()?,
                    S::MixinCall if EXTENDED => self.mixin_call()?,
                    kind => self.declaration(kind)?,
                },
            }
        }
    }

    fn mixin_call(&mut self) -> Result<(), E> {
        self.start(S::MixinCall)?;
        // A standalone Less function such as each() is complete at its
        // matching ')'. An omitted semicolon must not absorb the next rule.
        if self.token.kind == K::Function {
            self.component()?;
            if self.token.kind.is_trivia() && self.significant_from(0).1 == K::Semicolon {
                self.bump_trivia()?;
            }
        } else {
            self.prelude()?;
        }
        self.eat(K::Semicolon)?;
        self.end(S::MixinCall)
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
                K::RBrace => return false,
                k if k.is_trivia() => continue,
                K::Ident if state == State::Name => state = State::Colon,
                K::Colon if state == State::Colon => state = State::FirstValue,
                _ if matches!(state, State::Name | State::Colon) => return false,
                K::InterpolationStart => {
                    // These tokens will be replayed by group(). Use SassScript
                    // rules now, so a line comment can hide a closing brace.
                    let raw = std::mem::take(&mut self.lexer.raw_value);
                    let closed = self.lookahead_group(&mut i, token);
                    self.lexer.raw_value = raw;
                    if !closed {
                        return false;
                    }
                    state = State::Value;
                }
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

    fn declaration(&mut self, kind: S) -> Result<(), E> {
        self.start(kind)?;
        if !EXTENDED {
            self.bump()?;
        }
        if EXTENDED || POSTCSS && self.token.kind != K::Colon {
            while !matches!(
                self.token.kind,
                K::Colon | K::Eof | K::RBrace | K::Semicolon | K::LBrace
            ) {
                self.component()?;
            }
        } else {
            self.bump_trivia()?;
        }
        // Switch before consuming ':' since bump lexes the following token.
        let raw_value =
            EXTENDED && kind == S::CustomProperty && self.lexer.dialect == Dialect::Scss;
        let previous = self.lexer.raw_value;
        if raw_value {
            self.lexer.raw_value = true;
        }
        self.expect(K::Colon)?;
        self.start(S::Value)?;
        let start = self.bump_trivia()?;
        while !matches!(self.token.kind, K::Eof | K::RBrace | K::Semicolon) {
            if (EXTENDED || POSTCSS) && self.token.kind == K::LBrace {
                if kind == S::PropertyGroup {
                    break;
                }
                let empty = self.token_start == start;
                if empty && kind == S::VariableDeclaration && self.lexer.dialect == Dialect::Less {
                    // A detached ruleset is a complete value even when its
                    // optional terminator is followed by another statement.
                    self.group(S::Block, K::RBrace, Some(Body::Style))?;
                    break;
                }
                if empty && kind == S::CustomProperty && self.declaration_block() {
                    self.group(S::Block, K::RBrace, Some(Body::Declarations))?;
                    continue;
                }
            }
            self.component()?;
        }
        if self.token_start == start
            && !(POSTCSS && self.token.kind == K::Semicolon)
            && ((kind == S::Declaration && !(EXTENDED && self.lexer.dialect == Dialect::Less))
                || (EXTENDED && kind == S::VariableDeclaration))
        {
            self.error(Error::ExpectedValue)?;
        }
        if raw_value {
            self.lexer.raw_value = previous;
        }
        self.end(S::Value)?;
        if (EXTENDED || POSTCSS) && kind == S::PropertyGroup && self.token.kind == K::LBrace {
            self.group(S::Block, K::RBrace, Some(Body::Style))?;
        }
        self.eat(K::Semicolon)?;
        self.end(kind)
    }

    // In a rule list the dashed-name/colon prefix is invalid. Discard only
    // through its own block, unlike a custom value which runs to a semicolon.
    fn invalid_rule(&mut self) -> Result<(), E> {
        self.start(S::InvalidRule)?;
        self.error(Error::Unexpected)?;
        self.prelude()?;
        if self.token.kind == K::LBrace {
            self.component()?;
        } else {
            self.eat(K::Semicolon)?;
        }
        self.end(S::InvalidRule)
    }

    fn qualified_rule(&mut self) -> Result<(), E> {
        self.start(S::QualifiedRule)?;
        self.start(S::SelectorList)?;
        loop {
            self.start(S::Selector)?;
            let start = self.bump_trivia()?;
            while !matches!(
                self.token.kind,
                K::Eof | K::Comma | K::Semicolon | K::LBrace | K::RBrace
            ) {
                self.component()?;
            }
            if self.token_start == start {
                self.error(Error::ExpectedSelector)?;
            }
            self.end(S::Selector)?;
            if self.token.kind != K::Comma {
                break;
            }
            if EXTENDED
                && self.lexer.dialect == Dialect::Scss
                && self.significant_from(0).1 == K::LBrace
            {
                // A trailing comma does not introduce an empty selector.
                self.bump()?;
                self.bump_trivia()?;
                break;
            }
            self.bump()?;
        }
        self.end(S::SelectorList)?;
        if self.token.kind == K::LBrace {
            self.group(S::Block, K::RBrace, Some(Body::Style))?;
        } else {
            self.error(Error::Expected(K::LBrace))?;
            self.eat(K::Semicolon)?;
        }
        self.end(S::QualifiedRule)
    }

    #[inline]
    fn prelude(&mut self) -> Result<(), E> {
        while !matches!(
            self.token.kind,
            K::Eof | K::Semicolon | K::LBrace | K::RBrace
        ) {
            self.component()?;
        }
        Ok(())
    }

    fn at_rule(&mut self, parent: Body) -> Result<(), E> {
        let name = &span_text(self.source, self.token_span())[1..];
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
                // A variable may have whitespace before the colon. A comment
                // instead starts an at-rule prelude, even before a ruleset.
                let i = usize::from(self.ahead(0) == K::Whitespace);
                match self.ahead(i) {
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
        self.start(S::AtRule(at))?;
        self.bump()?;
        self.start(S::Prelude)?;
        if EXTENDED && at == At::Scss && !matches!(name, "else" | "content" | "at-root") {
            self.bump_trivia()?;
            if matches!(
                self.token.kind,
                K::LBrace | K::RBrace | K::Eof | K::Semicolon
            ) {
                self.error(Error::ExpectedValue)?;
            }
        }
        self.condition_checked_until =
            matches!(at, At::Media | At::Supports | At::Container | At::Scope).then_some(0);
        self.prelude()?;
        self.condition_checked_until = None;
        self.end(S::Prelude)?;
        if self.token.kind == K::LBrace {
            match at {
                At::Import if POSTCSS => self.group(S::Block, K::RBrace, Some(Body::Style))?,
                At::Unknown | At::Import | At::Namespace => self.component()?,
                // An @scope block accepts declarations even at the stylesheet root.
                At::Descriptors | At::Scope | At::Scss => {
                    self.group(S::Block, K::RBrace, Some(Body::Style))?
                }
                At::Keyframes => self.group(S::Block, K::RBrace, Some(Body::Rules))?,
                _ => self.group(S::Block, K::RBrace, Some(parent))?,
            }
        } else if EXTENDED && at == At::Scss {
            if matches!(
                name,
                "mixin" | "function" | "if" | "else" | "for" | "each" | "while" | "at-root"
            ) {
                self.error(Error::Expected(K::LBrace))?;
            }
            self.eat(K::Semicolon)?;
        } else if !(POSTCSS && at == At::Unknown && self.token.kind == K::RBrace) {
            self.expect(K::Semicolon)?;
        }
        self.end(S::AtRule(at))
    }

    #[inline(always)]
    fn component(&mut self) -> Result<(), E> {
        debug_assert!(!matches!(self.token.kind, K::Eof | K::RBrace));
        self.consume_component(None)?;
        Ok(())
    }

    // Leave a block closer for the enclosing rule when a function or
    // bracket is incomplete. Only an opening brace can require lookahead.
    #[inline(always)]
    fn consume_component(&mut self, close: Option<K>) -> Result<bool, E> {
        match self.token.kind {
            K::Eof | K::RBrace if close.is_some() => return Ok(false),
            K::RParen | K::RBracket if close == Some(self.token.kind) => return Ok(false),
            K::Function => self.group(S::Function, K::RParen, None)?,
            K::LParen => self.group(S::Parentheses, K::RParen, None)?,
            K::LBracket => self.group(S::Brackets, K::RBracket, None)?,
            K::LBrace => {
                if close == Some(K::RParen) && self.starts_rule_block() {
                    return Ok(false);
                }
                self.group(S::Braces, K::RBrace, None)?;
            }
            K::InterpolationStart if EXTENDED => self.group(S::Interpolation, K::RBrace, None)?,
            K::RParen | K::RBracket => self.unmatched_closer()?,
            _ => self.bump()?,
        }
        Ok(true)
    }

    #[cold]
    fn unmatched_closer(&mut self) -> Result<(), E> {
        self.error(Error::Unexpected)?;
        self.bump()
    }

    fn group(&mut self, kind: S, close: K, body: Option<Body>) -> Result<(), E> {
        if self.depth == MAX_DEPTH {
            return self.skip_group();
        }
        self.start(kind)?;
        let interpolation = EXTENDED && kind == S::Interpolation && self.lexer.raw_value;
        if interpolation {
            self.lexer.raw_value = false;
        }
        self.bump()?;
        self.depth += 1;
        if let Some(body) = body {
            self.items(body)?;
        } else {
            if EXTENDED && kind == S::Interpolation {
                self.bump_trivia()?;
                if self.token.kind == close {
                    self.error(Error::ExpectedValue)?;
                }
            }
            while self.consume_component(Some(close))? {}
        }
        if interpolation {
            self.lexer.raw_value = true;
        }
        self.expect(close)?;
        self.depth -= 1;
        self.end(kind)
    }

    fn skip_group(&mut self) -> Result<(), E> {
        self.error(Error::NestingLimit)?;
        let mut depth = 1;
        self.bump()?;
        while depth != 0 && self.token.kind != K::Eof {
            match self.token.kind {
                K::Function | K::LBrace | K::LBracket | K::LParen | K::InterpolationStart => {
                    depth += 1
                }
                K::RBrace | K::RBracket | K::RParen => depth -= 1,
                _ => {}
            }
            self.bump()?;
        }
        Ok(())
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
    for &(word, kind) in NAMES {
        if name.eq_ignore_ascii_case(word) {
            return kind;
        }
    }
    if name.contains('\\') {
        for &(word, kind) in NAMES {
            if ascii_prefix(name, word.as_bytes()) == Some(name.len()) {
                return kind;
            }
        }
    }
    At::Unknown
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
