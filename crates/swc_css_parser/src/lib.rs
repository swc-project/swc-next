//! Parse CSS, PostCSS, SCSS and Less into source tokens and balanced regions.
//!
//! Use [`parse`] for a stylesheet or [`parse_style_block`] for the contents of a
//! rule. Pass [`events`] or a custom [`Sink`]. To recover a declaration including
//! its internal whitespace, slice between the two boundary events.
//!
//! ```
//! use swc_next_css_parser::{EventKind, ParseOptions, SyntaxKind, events, parse, span_text};
//!
//! let source = ".card { color: #abc }";
//! let mut declaration = None;
//! let mut start = 0;
//! parse(source, ParseOptions::CSS, events(|event| match event.kind {
//!     EventKind::Start(SyntaxKind::Declaration) => start = event.span.start,
//!     EventKind::End(SyntaxKind::Declaration) => {
//!         declaration = Some(span_text(source, start..event.span.end));
//!     }
//!     _ => {}
//! }));
//! assert_eq!(declaration, Some("color: #abc "));
//! ```

#![forbid(unsafe_code)]

mod lexer;
mod parser;
mod recovery;
mod syntax;

pub use parser::{parse, parse_style_block};
pub use swc_next_event_parser::Response;
pub use syntax::{AtRuleKind, SyntaxKind, TokenKind};

/// Select the grammar explicitly or use [`Dialect::from_extension`].
/// In SCSS and Less, interpolation inside a string or an unquoted URL
/// stays in the enclosing token.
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

swc_next_event_parser::define_sink!(Event);

/// A boundary, token or diagnostic in the original stylesheet.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    /// Only token events consume input. Boundaries have zero width.
    pub span: Span,
}

/// Tokens partition the entire source, including a leading BOM and malformed
/// input. Region boundaries surround their delimiters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    Start(SyntaxKind),
    End(SyntaxKind),
    Token(TokenKind),
    /// Covers the current token, or an empty range at EOF. If parsing
    /// continues, the parser still emits the token as usual.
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
