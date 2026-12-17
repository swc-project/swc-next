//! Parse GraphQL operations, fragments and schema definitions as syntax events.
//!
//! Use [`parse`] with a closure or [`parse_with`] with a custom [`Sink`].
//! Tokens preserve the original spelling, including comments and commas.
//! Whitespace and byte order marks between tokens remain in the source.
//! [`Owner`] distinguishes names such as fields and aliases without a syntax tree.
//! Both entry points also accept experimental fragment arguments.
//!
//! Syntax errors are events. The parser closes incomplete regions and tries
//! to resume at the next definition. The parser tracks up to 128 nested
//! selection sets, list types and composite values. Beyond that limit it scans
//! for the closing delimiter without tracking inner roles.
//! String tokens retain their original spelling. Use [`decode_escape`] to read
//! individual escapes. The parser does not resolve names or validate a schema.
//!
//! ```
//! use swc_next_graphql_parser::{Event, EventKind, Sink, Span, SyntaxKind, parse_with, span_text};
//!
//! #[derive(Default)]
//! struct Aliases(Vec<Span>);
//!
//! impl Sink for Aliases {
//!     fn event(&mut self, event: Event) {
//!         if let EventKind::Token { kind: SyntaxKind::Ident, owner } = event.kind
//!             && owner.parent == Some(SyntaxKind::Alias)
//!         {
//!             self.0.push(event.span);
//!         }
//!     }
//! }
//!
//! let source = "{ title: name }";
//! let mut aliases = Aliases::default();
//! parse_with(source, &mut aliases);
//! assert_eq!(span_text(source, aliases.0[0]), "title");
//! ```

#![forbid(unsafe_code)]

mod lexer;
mod parser;
mod recovery;
mod syntax;

pub use lexer::decode_escape;
pub use parser::parse_with;
pub use syntax::{Owner, Region, SyntaxKind};

/// Half-open UTF-8 byte offsets into the original input.
pub type Span = std::range::Range<u32>;

/// Read the original spelling of a source span or a `start..end` range.
pub fn span_text(source: &str, span: impl Into<Span>) -> &str {
    let span = span.into();
    &source[span.start as usize..span.end as usize]
}

/// Parse one GraphQL document, calling `emit` for each event in source order.
///
/// # Panics
///
/// Panics before emitting any events if the input exceeds [`u32::MAX`] bytes.
pub fn parse(source: &str, mut emit: impl FnMut(Event)) {
    parse_with(source, &mut emit);
}

/// Receives events synchronously in source order. Closures can also be sinks.
pub trait Sink {
    fn event(&mut self, event: Event);
}

impl<F: FnMut(Event)> Sink for F {
    #[inline]
    fn event(&mut self, event: Event) {
        self(event);
    }
}

/// A syntax event in the original document.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    /// Tokens have disjoint, nonempty spans. Region boundaries and errors
    /// have zero width. Use [`span_text`] to read gaps between events.
    pub span: Span,
}

/// A token, region boundary or diagnostic in the event stream.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    /// Before the first token of a region, including its opening delimiter.
    Start(Region),
    /// After the last token, including the closing delimiter and any trailing
    /// non-null marker on a list type. Incomplete regions also receive an end.
    End(Region),
    /// A source token and its grammatical context.
    Token { kind: SyntaxKind, owner: Owner },
    /// A missing token or malformed syntax. Diagnostics are best effort and
    /// parsing continues after an error.
    Error(ErrorKind),
}

/// A syntax problem at the event's byte offset.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    Unexpected,
    Expected(SyntaxKind),
    InvalidNumber,
    InvalidString,
    NestingLimit,
}

#[cfg(test)]
mod tests;
