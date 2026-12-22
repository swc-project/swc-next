//! Parse CSS, SCSS or Less into balanced regions and a lossless token stream.
//! Use [parse] with a closure or [parse_with] with a custom [Sink].
//! [ParseOptions] selects the grammar independently of the input.
//!
//! Tokens partition the input, including whitespace, comments and an optional
//! leading BOM. Start and end events surround their delimiters. Errors are
//! best effort. They do not stop parsing or imply browser-level validation.
//!
//! ~~~
//! use swc_next_css_parser::{EventKind, ParseOptions, SyntaxKind, parse, span_text};
//!
//! let source = ".card { color: #abc }";
//! let mut start = 0;
//! parse(source, ParseOptions::CSS, |event| match event.kind {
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
mod syntax;

pub use parser::{parse_style_block_with, parse_with};
pub use syntax::{AtRuleKind, SyntaxKind, TokenKind};

/// Grammar of a standalone stylesheet. CSS never infers a dialect from its contents.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Dialect {
    #[default]
    Css,
    /// CSS with plugin extensions such as root declarations, nested
    /// properties, variables and computed URLs.
    PostCss,
    Scss,
    Less,
}

impl Dialect {
    /// Infer the syntax from a lowercase file extension without the leading dot.
    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension {
            "css" | "wxss" => Some(Self::Css),
            "pcss" | "postcss" => Some(Self::PostCss),
            "scss" => Some(Self::Scss),
            "less" => Some(Self::Less),
            _ => None,
        }
    }
}

/// Parser configuration. The default grammar is standard CSS.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct ParseOptions {
    pub dialect: Dialect,
}

impl ParseOptions {
    pub const CSS: Self = Self {
        dialect: Dialect::Css,
    };
    pub const POSTCSS: Self = Self {
        dialect: Dialect::PostCss,
    };
    pub const SCSS: Self = Self {
        dialect: Dialect::Scss,
    };
    pub const LESS: Self = Self {
        dialect: Dialect::Less,
    };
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
pub fn parse(source: &str, options: ParseOptions, mut emit: impl FnMut(Event)) {
    parse_with(source, options, &mut emit);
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
