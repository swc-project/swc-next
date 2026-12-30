//! Read JSON or JSONC tokens and diagnostics directly from source.
//!
//! With [`events`], [`parse`] can return a slice of the original number
//! without converting it to a machine integer. Implement [`Sink::escape`]
//! to inspect escapes inside keys and string values.
//!
//! ```
//! use std::ops::ControlFlow::{Break, Continue};
//! use swc_next_json_parser::{EventKind, ParseOptions, events, parse, span_text};
//!
//! let source = r#"{"count": 9007199254740993}"#;
//! let first = parse(source, ParseOptions::JSON, events(|event| {
//!     if event.kind == EventKind::Integer {
//!         return Break(span_text(source, event.span));
//!     }
//!     Continue(())
//! }));
//! assert_eq!(first, Break("9007199254740993"));
//! ```

#![deny(clippy::all)]
#![deny(unused)]

mod parser;
mod scan;

use std::fmt;

pub use swc_next_event_parser::Response;

/// [`Self::JSONC`] enables comments and trailing commas. Start with
/// [`Self::JSON`] to enable either extension independently. Both accept
/// one file-leading UTF-8 BOM.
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

/// A token or diagnostic. Strings include their quotes, numbers include any
/// sign, and comments exclude line terminators.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
// Keep token dispatch on a byte even though diagnostics carry a payload.
#[repr(u8)]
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
    /// A diagnostic. Its span may overlap tokens, refer to an earlier comma,
    /// or be empty at end of input.
    Error(ErrorKind),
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
pub trait Sink<R: Response = ()> {
    /// Tokens arrive in source order without overlap. Diagnostics can overlap
    /// tokens. Whitespace and the leading BOM are skipped.
    ///
    /// If parsing continues after a diagnostic, the parser can emit an
    /// incomplete token or an [`EventKind::Invalid`] token. Recovery never
    /// inserts synthetic tokens.
    fn event(&mut self, event: Event) -> R;

    /// Called for each escape, including the backslash, while scanning a key
    /// or string and before delivering its enclosing event. An invalid escape
    /// first emits [`ErrorKind::InvalidEscape`]. Stopping there skips this call.
    fn escape(&mut self, _span: Span, _valid: bool) -> R {
        R::CONTINUE
    }
}

impl<R: Response, S: Sink<R> + ?Sized> Sink<R> for &mut S {
    #[inline(always)]
    fn event(&mut self, event: Event) -> R {
        (**self).event(event)
    }

    #[inline(always)]
    fn escape(&mut self, span: Span, valid: bool) -> R {
        (**self).escape(span, valid)
    }
}

swc_next_event_parser::define_events!(Sink, Event);

/// Parse a JSON document, returning the sink's [`Response`].
///
/// A sink returning `()` receives diagnostics and continues. Stop at the
/// first error to validate the document. Stopping early leaves the suffix
/// unchecked. Inputs longer than [`u32::MAX`] bytes produce only a
/// [`SourceTooLarge`](ErrorKind::SourceTooLarge) diagnostic at byte zero.
///
/// ```
/// use swc_next_json_parser::{events, parse, Error, EventKind, ParseOptions};
///
/// let result = parse("[1,]", ParseOptions::JSON, events(|event| match event.kind {
///     EventKind::Error(kind) => Err(Error { kind, span: event.span }),
///     _ => Ok(()),
/// }));
/// assert_eq!(result.unwrap_err().span, (2..3).into());
/// ```
pub fn parse<R: Response>(source: &str, options: ParseOptions, mut sink: impl Sink<R>) -> R {
    if source.len() > u32::MAX as usize {
        return sink.event(Event {
            kind: EventKind::Error(ErrorKind::SourceTooLarge),
            span: Span::default(),
        });
    }
    R::from_result(parser::Parser::new(source, options, sink).run())
}

#[cfg(test)]
mod tests;
