//! Format TOML in source order. Literal spelling is preserved by default.
//! Use [`format()`] for a file, [`format_range`] for an edit, or [`TomlDocumentProducer`]
//! to embed an unprinted document.
//!
//! ```
//! use swc_next_formatter_toml::format;
//!
//! let output = format("ports=[80,443]", Default::default())?;
//! assert_eq!(output, "ports = [80, 443]\n");
//! # Ok::<(), swc_next_formatter_toml::Error>(())
//! ```

#![forbid(unsafe_code)]

mod layout;
mod range;
mod syntax;

use std::fmt;

use swc_next_formatter_core::{Doc, LineEnding, PrintOptions, Writer};
use swc_next_formatter_host::{DocumentProducer, FormatContext, FormatSession};
use swc_next_toml_parser::{ErrorKind, ParseOptions, Span, Version, parse};

pub use range::{FormatRangeError, format_range};

/// Grammar accepted on input and allowed when breaking inline tables.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Target {
    /// Read 1.1. Only break inline tables with existing breaks or comments
    /// between fields. Newlines inside their values do not count.
    #[default]
    Preserve,
    /// Require TOML 1.0 and keep inline table separators on one line.
    V1_0,
    /// Allow the printer to break inline tables to fit the line width.
    V1_1,
}

/// Preferred delimiters for quoted keys and single-line strings. A change
/// that would require interpreting or adding escapes is always skipped.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum QuoteStyle {
    #[default]
    Preserve,
    Single,
    Double,
}

/// Separator between the date and time of a local or offset date-time.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum DateTimeDelimiter {
    #[default]
    Preserve,
    T,
    Space,
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum CommentStyle {
    #[default]
    Preserve,
    /// Separate the comment marker from its text. Keep directive prefixes intact.
    Spaced,
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum CollectionLayout {
    /// Keep existing breaks and add a trailing comma in expanded collections.
    #[default]
    Preserve,
    /// Reflow to fit the width. A trailing comma forces expansion where the
    /// target allows it. Do not add trailing commas when wrapping.
    Auto,
}

/// Options independent of the shared document layout.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SyntaxOptions {
    pub target: Target,
    pub quote_style: QuoteStyle,
    pub date_time_delimiter: DateTimeDelimiter,
    pub comment_style: CommentStyle,
    pub collection_layout: CollectionLayout,
    /// Insert a blank line before a table and its leading comment block.
    /// Keep an empty parent next to an immediately following child header.
    pub separate_tables: bool,
    /// Separate the contents of flat inline tables from their braces.
    pub bracket_spacing: bool,
    /// Number of spaces before a comment on the same line as its entry.
    pub trailing_comment_spaces: u8,
}

impl SyntaxOptions {
    /// TOML layout shared by the Prettier plugin and its fixture runner.
    /// Uses the host's `singleQuote` and `bracketSpacing` choices.
    pub const fn prettier(single_quote: bool, bracket_spacing: bool) -> Self {
        Self {
            target: Target::Preserve,
            quote_style: if single_quote {
                QuoteStyle::Single
            } else {
                QuoteStyle::Double
            },
            date_time_delimiter: DateTimeDelimiter::T,
            comment_style: CommentStyle::Spaced,
            collection_layout: CollectionLayout::Auto,
            separate_tables: true,
            bracket_spacing,
            trailing_comment_spaces: 2,
        }
    }
}

impl Default for SyntaxOptions {
    fn default() -> Self {
        Self {
            target: Target::Preserve,
            quote_style: QuoteStyle::Preserve,
            date_time_delimiter: DateTimeDelimiter::Preserve,
            comment_style: CommentStyle::Preserve,
            collection_layout: CollectionLayout::Preserve,
            separate_tables: false,
            bracket_spacing: true,
            trailing_comment_spaces: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct FormatOptions {
    pub layout: PrintOptions,
    pub syntax: SyntaxOptions,
}

/// A syntax error or an unsupported input or output setting.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Error {
    pub span: Span,
    pub message: &'static str,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.message, self.span.start)
    }
}

impl std::error::Error for Error {}

/// Return the first syntax diagnostic without producing a partial result.
/// The file's optional BOM is preserved. Keys and values are not resolved.
pub fn format(source: &str, options: FormatOptions) -> Result<String, Error> {
    let session = FormatSession::new(options.layout);
    let writer = TomlDocumentProducer.write(session.context(), source, options.syntax)?;
    let mut output = writer.with_doc(|doc| doc.print_with_capacity(options.layout, source.len()));
    if source.starts_with('\u{feff}') {
        output.insert(0, '\u{feff}');
    }
    Ok(output)
}

/// Build a TOML document without its leading BOM. The host owns the final
/// newline when embedding the result.
#[derive(Clone, Copy, Debug, Default)]
pub struct TomlDocumentProducer;

impl TomlDocumentProducer {
    /// Produce instructions for immediate printing or encoding with [`Writer::with_doc`].
    pub fn write<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<Writer<'a>, Error> {
        let (mut writer, written) = build(context, source, options, None)?;
        if written.is_some() && !context.is_embedded() {
            writer.hard_line();
        }
        Ok(writer)
    }
}

impl DocumentProducer for TomlDocumentProducer {
    type Options = SyntaxOptions;
    type Error = Error;

    fn produce<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: &SyntaxOptions,
    ) -> Result<Doc<'a>, Error> {
        self.write(context, source, *options).map(Writer::finish)
    }
}

fn build<'a>(
    context: FormatContext<'a, '_>,
    source: &'a str,
    options: SyntaxOptions,
    requested: Option<Span>,
) -> Result<(Writer<'a>, Option<Span>), Error> {
    if source.len() > u32::MAX as usize {
        return Err(Error {
            span: Span::default(),
            message: "TOML source exceeds u32::MAX bytes",
        });
    }
    if context.line_ending() == LineEnding::Cr {
        return Err(Error {
            span: Span::default(),
            message: "TOML requires LF or CRLF line endings",
        });
    }
    let version = match options.target {
        Target::V1_0 => Version::V1_0,
        Target::Preserve | Target::V1_1 => Version::V1_1,
    };
    let mut writer = Writer::new(context.allocator());
    if requested.is_none() {
        // Cap the estimate for files dominated by long strings or comments.
        // A range may emit only one entry, regardless of the file size.
        writer.reserve_instructions((source.len() / 8).min(4096));
    }
    let mut formatter = layout::Formatter::new(writer, source, options, requested);
    let mut index = syntax::Index::new(&mut formatter);
    parse(source, ParseOptions { version }, &mut index).map_err(|(kind, span)| Error {
        span,
        message: message(kind),
    })?;
    Ok(formatter.finish())
}

#[cold]
fn message(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::ExpectedKey => "Expected a TOML key",
        ErrorKind::ExpectedEquals => "Expected '=' after the key",
        ErrorKind::ExpectedValue => "Expected a TOML value",
        ErrorKind::ExpectedComma => "Expected a comma between entries",
        ErrorKind::ExpectedNewline => "Expected a newline after the entry",
        ErrorKind::ExpectedHeaderEnd => "Unclosed TOML header",
        ErrorKind::ExpectedArrayEnd => "Unclosed TOML array",
        ErrorKind::ExpectedInlineTableEnd => "Unclosed TOML inline table",
        ErrorKind::InvalidNumber => "Invalid TOML number",
        ErrorKind::InvalidDateTime => "Invalid TOML date or time",
        ErrorKind::InvalidEscape => "Invalid TOML escape",
        ErrorKind::InvalidNewline => "Invalid TOML line ending",
        ErrorKind::ControlCharacter => "Unescaped control character",
        ErrorKind::UnterminatedString => "Unterminated TOML string",
        ErrorKind::UnsupportedEscape => "Escape requires TOML 1.1",
        ErrorKind::MissingSeconds => "TOML 1.0 requires seconds",
        ErrorKind::MultilineInlineTable => "Multiline inline tables require TOML 1.1",
        ErrorKind::TrailingComma => "Trailing comma in inline table requires TOML 1.1",
        _ => "Unexpected TOML syntax",
    }
}
