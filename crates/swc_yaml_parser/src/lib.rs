//! Parse YAML as a stream of syntax events.
//!
//! Use [`parse`] with a closure or [`parse_with`] with a custom [`Sink`].
//! Events refer to the original UTF-8 source through byte spans. The parser
//! builds no syntax tree and does not resolve tags or decode scalar values.
//!
//! Parsing is tolerant of incomplete documents. A closing flow delimiter
//! closes the innermost flow collection, even on a mismatch. Open collections
//! close at a document marker or end of input. Receiving events does not
//! imply that the source is valid YAML.
//!
//! ```
//! use swc_next_yaml_parser::{Event, EventKind, Sink, Span, parse_with, span_text};
//!
//! struct Comments(Vec<Span>);
//!
//! impl Sink for Comments {
//!     fn event(&mut self, event: Event) {
//!         if event.kind == EventKind::Comment {
//!             self.0.push(event.span);
//!         }
//!     }
//! }
//!
//! let source = "items: [tea, coffee] # menu\n";
//! let mut comments = Comments(Vec::new());
//! parse_with(source, &mut comments);
//! assert_eq!(span_text(source, comments.0[0]), "# menu");
//! ```

#![forbid(unsafe_code)]

mod parser;

pub use parser::parse_with;

/// Half-open UTF-8 byte offsets into the original input.
pub type Span = std::range::Range<u32>;

/// Byte length of the optional UTF-8 BOM skipped at the start of the stream.
/// Event spans still refer to the original input, including this prefix.
pub fn bom_len(source: &str) -> usize {
    if source.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    }
}

/// Read the original spelling of a source span or a `start..end` range.
pub fn span_text(source: &str, span: impl Into<Span>) -> &str {
    let span = span.into();
    &source[span.start as usize..span.end as usize]
}

/// Parse a YAML stream, calling `emit` for each event in source order.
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
    /// Implicit collection boundaries and empty block bodies may have
    /// zero width. Whitespace between events can be read with [`span_text`].
    pub span: Span,
    /// Whether the parser recognized this node as a key when it began.
    /// An empty key can carry its role on a tag or anchor. Otherwise,
    /// properties leave the key role to the node they describe.
    /// Children retain their roles inside a collection key. For implicit
    /// pairs in flow sequences, a later colon can establish a key after
    /// the node was emitted. The separator is always a separate event.
    pub is_key: bool,
}

/// YAML syntax in source order, including comments and explicit indicators.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    Directive,
    /// An explicit `---` marker.
    DocumentStart,
    /// An explicit `...` marker.
    DocumentEnd,
    CollectionStart {
        kind: CollectionKind,
        style: CollectionStyle,
    },
    /// The closing delimiter in flow style, or an empty span for a
    /// dedent, implicit end or recovery boundary.
    CollectionEnd,
    /// A block sequence's `-` indicator.
    SequenceEntry,
    /// An explicit `?` indicator.
    MappingKey,
    /// A `:` separator.
    MappingValue,
    /// A comma inside a flow collection.
    FlowEntry,
    Scalar(Scalar),
    /// The `|` or `>` indicator and any indentation or chomping modifiers.
    BlockHeader,
    /// Raw content, including indentation and original line endings.
    BlockBody(BlockBody),
    Anchor,
    Alias,
    Tag,
    Comment,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CollectionKind {
    Mapping,
    Sequence,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CollectionStyle {
    Block,
    Flow,
}

/// An inline scalar, including its original quoting style.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scalar {
    pub style: ScalarStyle,
    /// The source span contains a physical CR or LF, including during recovery.
    pub multiline: bool,
    /// The spelling contains a doubled single quote or a double-quoted
    /// backslash. The following escape may be invalid or incomplete.
    pub has_escapes: bool,
}

/// Inline scalar syntax. A scalar can continue across physical lines.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScalarStyle {
    Plain,
    SingleQuoted,
    DoubleQuoted,
}

/// Indentation resolved from the header, parent column and body lines.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BlockBody {
    pub content_indent: u32,
    pub indent_kind: BlockIndent,
}

/// How the parser determined a block scalar's content indentation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockIndent {
    /// The header specifies an indentation indicator.
    Explicit,
    /// The first non-empty line determines the indentation.
    Detected,
    /// With no indicator or content, use the longest line of spaces.
    Empty,
}

#[cfg(test)]
mod tests;
