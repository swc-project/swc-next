//! Read TOML 1.1 (default) or 1.0 in source order, preserving whitespace,
//! comments and malformed text.
//!
//! Use [`events`] for a closure or implement [`Sink`] to inspect escapes as well.
//! Only tokens consume input. On completion, even after recovery, they cover
//! the entire source and all regions are balanced.
//!
//! ```
//! use std::ops::ControlFlow::{Break, Continue};
//! use swc_next_toml_parser::{EventKind, KeyRole, TokenKind, events, parse, span_text};
//!
//! let source = "[package]\nname = 'demo'";
//! let key = parse(source, Default::default(), events(|event| match event.kind {
//!     EventKind::Token(TokenKind::Key { role: KeyRole::Property, .. }) => {
//!         Break(span_text(source, event.span))
//!     }
//!     _ => Continue(()),
//! }));
//! assert_eq!(key, Break("name"));
//! ```

#![forbid(unsafe_code)]

mod lexer;
mod parser;
mod scalar;
mod syntax;

pub use swc_next_event_parser::Response;
pub use syntax::{ErrorKind, IntegerRadix, KeyRole, KeyStyle, ScalarKind, SyntaxKind, TokenKind};

/// Half-open UTF-8 byte offsets in the original source, including its optional BOM.
pub type Span = std::range::Range<u32>;

pub fn span_text(source: &str, span: impl Into<Span>) -> &str {
    let span = span.into();
    &source[span.start as usize..span.end as usize]
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Version {
    V1_0,
    #[default]
    V1_1,
}

/// Version restrictions produce diagnostics without changing token roles.
/// Comments in the input never switch grammars.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct ParseOptions {
    pub version: Version,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    /// Zero-width boundary before the region's first token.
    Start(SyntaxKind),
    /// Nonempty source text. Recovery never synthesizes punctuation.
    Token(TokenKind),
    /// Zero-width boundary after the last token, even for incomplete regions.
    End(SyntaxKind),
    /// The offending text or a zero-width insertion point. Diagnostics can
    /// overlap tokens or refer back to an earlier comma.
    Error(ErrorKind),
}

/// Receives synchronous callbacks. Pass `&mut sink` to inspect its state afterwards.
pub trait Sink<R: Response = ()> {
    fn event(&mut self, event: Event) -> R;

    /// An escape inside a double-quoted key or basic string, before the
    /// enclosing token. Includes the backslash and, for a continuation, the
    /// first line ending. Invalid escapes first emit [`ErrorKind::InvalidEscape`].
    /// Validity follows TOML 1.1 even when a 1.0 restriction is reported.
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

/// Parse one document, returning the sink's [`Response`].
///
/// A sink returning `()` continues after errors. `Break` or `Err` from either
/// callback stops immediately, without closing open regions. Parsing checks
/// syntax only. It does not resolve keys, tables or decoded values.
///
/// ```
/// use swc_next_toml_parser::{EventKind, events, parse};
///
/// let result = parse("ports = [80", Default::default(), events(|event| match event.kind {
///     EventKind::Error(kind) => Err((kind, event.span)),
///     _ => Ok(()),
/// }));
/// assert_eq!(result.unwrap_err().1, (11..11).into());
/// ```
///
/// # Panics
///
/// Panics before the first callback if the source exceeds [`u32::MAX`] bytes.
pub fn parse<R: Response>(source: &str, options: ParseOptions, sink: impl Sink<R>) -> R {
    u32::try_from(source.len()).expect("TOML source exceeds u32::MAX bytes");
    R::from_result(parser::Parser::new(source, options.version, sink).run())
}

#[cfg(test)]
mod tests;
