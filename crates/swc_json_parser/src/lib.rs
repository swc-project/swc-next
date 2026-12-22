//! A single-pass JSON and JSONC parser. Events borrow their spelling from the
//! original source through byte spans. Parsing needs only a stack of open
//! containers, even when keys repeat or numbers exceed machine precision.
//!
//! Use [parse] for validation and formatting, or implement [Sink] to observe
//! escapes and recover from syntax errors.

#![deny(clippy::all)]
#![deny(unused)]

mod parser;
mod scan;

use std::fmt;

/// Independent extensions to JSON. Both modes tolerate one file-leading UTF-8 BOM.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct ParseOptions {
    pub allow_comments: bool,
    pub allow_trailing_commas: bool,
}

impl ParseOptions {
    pub const JSON: Self = Self {
        allow_comments: false,
        allow_trailing_commas: false,
    };
    pub const JSONC: Self = Self {
        allow_comments: true,
        allow_trailing_commas: true,
    };
}

/// Half-open UTF-8 byte offsets into the original input.
pub type Span = std::range::Range<u32>;

/// Read the original spelling of an event, escape or diagnostic.
pub fn span_text(source: &str, span: Span) -> &str {
    &source[span.start as usize..span.end as usize]
}

/// One source token. Strings include their quotes, numbers include any sign,
/// and comments include their delimiters but exclude line terminators.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    ObjectStart,
    ObjectEnd,
    ArrayStart,
    ArrayEnd,
    Key,
    String,
    /// Digits with an optional minus sign, including `-0`. No size limit beyond the source.
    Integer,
    /// A number with a fraction or exponent, even when its value is integral.
    Number,
    True,
    False,
    Null,
    Colon,
    Comma,
    LineComment,
    BlockComment,
    /// Unrecognized source text encountered during recovery.
    Invalid,
}

/// A JSON syntax error. Missing input at EOF has an empty span.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Error {
    pub kind: ErrorKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    SourceTooLarge,
    ExpectedValue,
    ExpectedKey,
    ExpectedColon,
    ExpectedCommaOrEnd,
    UnexpectedToken,
    TrailingContent,
    TrailingComma,
    CommentNotAllowed,
    UnterminatedComment,
    UnterminatedString,
    ControlCharacter,
    InvalidEscape,
    InvalidNumber,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ErrorKind::*;
        let message = match self {
            SourceTooLarge => "source is too large for 32-bit byte offsets",
            ExpectedValue => "expected a JSON value",
            ExpectedKey => "expected a quoted object key",
            ExpectedColon => "expected a colon after the object key",
            ExpectedCommaOrEnd => "expected a comma or closing delimiter",
            UnexpectedToken => "unexpected token",
            TrailingContent => "unexpected content after the JSON value",
            TrailingComma => "trailing comma is not allowed",
            CommentNotAllowed => "comments are not allowed",
            UnterminatedComment => "unterminated block comment",
            UnterminatedString => "unterminated string",
            ControlCharacter => "unescaped control character in string",
            InvalidEscape => "invalid string escape",
            InvalidNumber => "invalid JSON number",
        };
        f.write_str(message)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at {}..{}", self.kind, self.span.start, self.span.end)
    }
}

impl std::error::Error for Error {}

/// Receives events as the parser consumes the input.
pub trait Sink {
    /// Tokens arrive in source order without overlap. Whitespace and the
    /// leading BOM are skipped. Recovery never inserts synthetic tokens.
    fn event(&mut self, event: Event);

    /// Called for each escape, including the backslash, while scanning a key
    /// or string and before delivering its enclosing event.
    fn escape(&mut self, _span: Span, _valid: bool) {}

    /// Return Ok(()) to continue parsing after a diagnostic. When recovering,
    /// containers and strings may be incomplete. The default stops immediately.
    fn error(&mut self, error: Error) -> Result<(), Error> {
        Err(error)
    }
}

impl<F: FnMut(Event)> Sink for F {
    #[inline]
    fn event(&mut self, event: Event) {
        self(event);
    }
}

/// Parse one document, stopping at its first error. Earlier events may already
/// have been delivered when parsing fails.
///
/// ~~~
/// use swc_next_json_parser::{parse, span_text, EventKind, ParseOptions};
///
/// let source = r#"{"n": -0.50e+2}"#;
/// let mut number = None;
/// parse(source, ParseOptions::JSON, |event| {
///     if matches!(event.kind, EventKind::Integer | EventKind::Number) {
///         number = Some(span_text(source, event.span));
///     }
/// }).unwrap();
/// assert_eq!(number, Some("-0.50e+2"));
/// ~~~
pub fn parse(
    source: &str,
    options: ParseOptions,
    mut emit: impl FnMut(Event),
) -> Result<(), Error> {
    parse_with(source, options, &mut emit)
}

/// Parse one document with a custom sink. Returns the first error that the
/// sink declined to recover from, or success if it accepted the entire stream.
/// Inputs longer than [u32::MAX] bytes fail before any sink callbacks.
pub fn parse_with(source: &str, options: ParseOptions, sink: &mut impl Sink) -> Result<(), Error> {
    if source.len() > u32::MAX as usize {
        return Err(Error {
            kind: ErrorKind::SourceTooLarge,
            span: Span::default(),
        });
    }
    parser::Parser::new(source, options, sink).run()
}

#[cfg(test)]
mod tests;
