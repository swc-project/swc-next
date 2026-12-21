//! Parse CSS, SCSS or Less into balanced regions and a lossless token stream.
//! Use [parse] for CSS or [Dialect::parse] to select the grammar explicitly.
//!
//! Tokens partition the input, including whitespace, comments and an optional
//! leading BOM. Start and end events surround their delimiters. Errors are
//! best effort. They do not stop parsing or imply browser-level validation.
//!
//! ~~~
//! use swc_next_css_parser::{EventKind, SyntaxKind, parse, span_text};
//!
//! let source = ".card { color: #abc }";
//! let mut start = 0;
//! parse(source, |event| match event.kind {
//!     EventKind::Start(SyntaxKind::Declaration) => start = event.span.start,
//!     EventKind::End(SyntaxKind::Declaration) => {
//!         assert_eq!(span_text(source, start..event.span.end), "color: #abc ");
//!     }
//!     _ => {}
//! });
//! ~~~

#![forbid(unsafe_code)]

mod lexer;
mod parser;
mod recovery;

pub use parser::{parse_postcss, parse_postcss_with, parse_with};

/// Grammar of a standalone stylesheet. CSS never infers a dialect from its contents.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Dialect {
    #[default]
    Css,
    Scss,
    Less,
}

impl Dialect {
    /// Infer the syntax from a lowercase file extension without the leading dot.
    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension {
            "css" | "wxss" | "pcss" | "postcss" => Some(Self::Css),
            "scss" => Some(Self::Scss),
            "less" => Some(Self::Less),
            _ => None,
        }
    }

    /// Like [parse], with an explicit grammar.
    pub fn parse(self, source: &str, mut emit: impl FnMut(Event)) {
        self.parse_with(source, &mut emit);
    }

    /// Like [parse_with], with an explicit grammar.
    pub fn parse_with(self, source: &str, sink: &mut (impl Sink + ?Sized)) {
        match self {
            Self::Css => parse_with(source, sink),
            Self::Scss | Self::Less => parser::stylesheet::<true, false>(source, sink, self),
        }
    }
}

/// Half-open UTF-8 byte offsets into the original input.
pub type Span = std::range::Range<u32>;

/// Read the original spelling of a span or a range literal.
pub fn span_text(source: &str, span: impl Into<Span>) -> &str {
    let span = span.into();
    &source[span.start as usize..span.end as usize]
}

/// Call `emit` synchronously for each event in source order.
///
/// # Panics
///
/// Panics before the first event if the input exceeds [u32::MAX] bytes.
pub fn parse(source: &str, mut emit: impl FnMut(Event)) {
    parse_with(source, &mut emit);
}

/// Receives syntax events as the parser consumes the input.
pub trait Sink {
    fn event(&mut self, event: Event);
}

impl<F: FnMut(Event)> Sink for F {
    #[inline]
    fn event(&mut self, event: Event) {
        self(event);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    /// Every token has a nonempty span. Boundaries and errors have zero width.
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    Start(SyntaxKind),
    End(SyntaxKind),
    Token(TokenKind),
    Error(ErrorKind),
}

/// Grammar regions. A declaration includes its semicolon when present.
/// A value includes all trivia following the colon, up to the terminator.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyntaxKind {
    Stylesheet,
    AtRule(AtRuleKind),
    Prelude,
    QualifiedRule,
    /// A rule excluded by the custom property ambiguity rule in CSS Syntax.
    InvalidRule,
    SelectorList,
    Selector,
    Block,
    Declaration,
    CustomProperty,
    Value,
    Function,
    Parentheses,
    Brackets,
    Braces,
    /// SCSS or Less variable binding, including its value.
    VariableDeclaration,
    /// SCSS nested property, e.g. `font: { size: 1rem }`.
    PropertyGroup,
    /// Less mixin invocation or standalone extend.
    MixinCall,
    /// Interpolation outside a string or URL, including both delimiters.
    Interpolation,
}

/// Distinguishes prelude and block grammars. Unknown bodies are balanced
/// component values, with no assumptions about rules or declarations.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AtRuleKind {
    Media,
    Supports,
    Container,
    Layer,
    Scope,
    StartingStyle,
    Keyframes,
    Descriptors,
    Import,
    Namespace,
    Unknown,
    /// SCSS control flow, mixin, function or other language directive.
    Scss,
}

/// CSS Syntax tokens plus source trivia and malformed tokens. A function
/// token includes the opening parenthesis. Unquoted URLs are single tokens.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TokenKind {
    Bom,
    Whitespace,
    Comment,
    /// A SCSS or Less silent comment. The newline belongs to the following whitespace.
    LineComment,
    Ident,
    Function,
    AtKeyword,
    Hash,
    String,
    Url,
    Number,
    Percentage,
    Dimension,
    Cdo,
    Cdc,
    Colon,
    Semicolon,
    Comma,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    LParen,
    RParen,
    Delim(char),
    BadString,
    BadUrl,
    BadComment,
    BadEscape,
    /// A dollar-prefixed SCSS variable or Less property reference.
    Variable,
    /// The two-byte opener of a SCSS or Less interpolation.
    InterpolationStart,
    /// End-of-input sentinel. Never emitted as a token.
    Eof,
}

impl TokenKind {
    pub fn is_trivia(self) -> bool {
        matches!(
            self,
            Self::Whitespace | Self::Comment | Self::Bom | Self::LineComment
        )
    }
}

/// A syntax problem at the current byte offset.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    Unexpected,
    Expected(TokenKind),
    ExpectedSelector,
    ExpectedValue,
    InvalidString,
    InvalidUrl,
    InvalidEscape,
    UnterminatedComment,
    NestingLimit,
}

#[cfg(test)]
mod tests;
