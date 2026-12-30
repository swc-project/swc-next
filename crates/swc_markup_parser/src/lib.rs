//! Parse HTML, XML and component templates in source order.
//!
//! Choose a [`Dialect`] for the file, then call [`parse`] with [`events`] or a
//! custom [`Sink`]. Use [`parse_fragment`] when the input is already inside
//! a component's template. Expressions retain their original whitespace.
//!
//! ```
//! use swc_next_markup_parser::{EventKind, ParseOptions, TokenKind, events, parse, span_text};
//!
//! let source = "<p>Hello {{ user.name }}</p>";
//! let mut expressions = Vec::new();
//! parse(source, ParseOptions::ANGULAR, events(|event| {
//!     if event.kind == EventKind::Token(TokenKind::Expression) {
//!         expressions.push(span_text(source, event.span));
//!     }
//! }));
//! assert_eq!(expressions, [" user.name "]);
//! ```

#![forbid(unsafe_code)]

mod code;
mod parser;
mod syntax;

pub use parser::{parse, parse_fragment};
pub use swc_next_event_parser::Response;
pub use syntax::{BlockKind, ErrorKind, Namespace, SyntaxKind, TokenKind};

/// Split a template expression at the first top-level separator. Strings,
/// comments and balanced groups are skipped. A single pipe excludes JS
/// logical-or and assignment operators. A space matches any ASCII
/// whitespace separator.
pub fn split_expression_once<'a>(text: &'a str, separator: &str) -> Option<(&'a str, &'a str)> {
    if separator.is_empty() || !separator.is_ascii() {
        return None;
    }
    let at =
        code::Boundaries::default().expression_len(text, 0, separator, code::Mode::Expression)?;
    Some((&text[..at], &text[at + separator.len()..]))
}

/// Grammar selected by the caller. The parser never guesses from source text.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Dialect {
    #[default]
    Html,
    Xml,
    Vue,
    Astro,
    Svelte,
    Angular,
}

impl Dialect {
    /// Match a lowercase extension without the leading dot. For compound
    /// suffixes such as `.component.html` use [Self::from_path].
    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension {
            "htm" | "html" => Some(Self::Html),
            "xml" | "xht" | "xhtml" | "svg" | "xsl" | "xslt" | "xsd" | "atom" | "rss"
            | "mathml" | "mml" => Some(Self::Xml),
            "vue" => Some(Self::Vue),
            "astro" => Some(Self::Astro),
            "svelte" => Some(Self::Svelte),
            "component.html" => Some(Self::Angular),
            _ => None,
        }
    }

    /// Infer the dialect from the file name, ignoring ASCII case.
    pub fn from_path(path: impl AsRef<std::path::Path>) -> Option<Self> {
        let name = path.as_ref().file_name()?.to_str()?.to_ascii_lowercase();
        if name.ends_with(".component.html") {
            return Some(Self::Angular);
        }
        Self::from_extension(name.rsplit_once('.')?.1)
    }
}

/// Select a template grammar. Embedded SVG and MathML can change the active
/// [`Namespace`] while keeping the surrounding template syntax.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct ParseOptions {
    pub dialect: Dialect,
}

impl ParseOptions {
    pub const HTML: Self = Self {
        dialect: Dialect::Html,
    };
    pub const XML: Self = Self {
        dialect: Dialect::Xml,
    };
    pub const VUE: Self = Self {
        dialect: Dialect::Vue,
    };
    pub const ASTRO: Self = Self {
        dialect: Dialect::Astro,
    };
    pub const SVELTE: Self = Self {
        dialect: Dialect::Svelte,
    };
    pub const ANGULAR: Self = Self {
        dialect: Dialect::Angular,
    };
}

/// Half-open UTF-8 byte offsets into the original input.
pub type Span = std::range::Range<u32>;

/// Read the original spelling of an event span or a `start..end` range.
pub fn span_text(source: &str, span: impl Into<Span>) -> &str {
    let span = span.into();
    &source[span.start as usize..span.end as usize]
}

swc_next_event_parser::define_sink!(Event);

/// An event in the original source. Omitted end tags have no token text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    /// Tokens partition the input. Boundaries and errors have zero width.
    pub span: Span,
}

/// Region boundaries, source tokens and recovery diagnostics.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    Start(SyntaxKind),
    End(SyntaxKind),
    Token(TokenKind),
    Error(ErrorKind),
}

#[cfg(test)]
mod tests;
