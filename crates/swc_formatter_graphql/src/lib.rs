//! Format GraphQL operations, fragments and schema definitions with
//! [`format()`]. Use [`format_range`] for a selection or [`GraphqlDocumentProducer`]
//! to compose an unprinted document in a host session.
//!
//! ```
//! use swc_next_formatter_graphql::format;
//!
//! let text = format("query Q{viewer{id}}", Default::default())?;
//! assert_eq!(text, "query Q {\n  viewer {\n    id\n  }\n}\n");
//! # Ok::<(), swc_next_formatter_graphql::Error>(())
//! ```

#![deny(clippy::all)]
#![deny(unused)]

mod layout;
mod range;
mod string;
mod syntax;

use std::fmt;

use swc_next_formatter_core::{Doc, PrintOptions, Writer};
use swc_next_formatter_host::{DocumentProducer, FormatContext, FormatSession};
use swc_next_graphql_parser::Span;

use layout::Formatter;
pub use range::{FormatRangeError, format_range};

/// GraphQL layout choices independent of the shared printer.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SyntaxOptions {
    /// Separate a nonempty object value from its braces in flat layout.
    pub bracket_spacing: bool,
}

impl Default for SyntaxOptions {
    fn default() -> Self {
        Self {
            bracket_spacing: true,
        }
    }
}

/// Options for a standalone GraphQL document.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct FormatOptions {
    pub layout: PrintOptions,
    pub syntax: SyntaxOptions,
}

/// The first parser diagnostic in the original UTF-8 input.
#[derive(Clone, Copy, Debug)]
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

/// Format an executable document or schema, preserving the file-leading BOM.
/// Fragment arguments are accepted. The first syntax diagnostic returns
/// an [`Error`] with byte offsets into the supplied source.
pub fn format(source: &str, options: FormatOptions) -> Result<String, Error> {
    let session = FormatSession::new(options.layout);
    let mut writer = Writer::new(session.allocator());
    if source.starts_with('\u{feff}') {
        writer.text("\u{feff}");
    }
    let token_count = write_document(&mut writer, source, options.syntax, true)?;
    // Estimate spacing and indentation from significant tokens so long
    // comments and string contents do not inflate the extra capacity.
    let whitespace = token_count.saturating_add(token_count / 2);
    let capacity = source.len().saturating_add(whitespace);
    Ok(writer.with_doc(|doc| doc.print_with_capacity(options.layout, capacity)))
}

/// Produce a GraphQL layout document without the file-leading BOM.
#[derive(Clone, Copy, Debug, Default)]
pub struct GraphqlDocumentProducer;

impl GraphqlDocumentProducer {
    /// Build instructions for immediate printing or encoding with [`Writer::with_doc`].
    /// An enclosing document supplies the final line break for embedded GraphQL.
    pub fn write<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<Writer<'a>, Error> {
        let mut writer = Writer::new(context.allocator());
        write_document(&mut writer, source, options, !context.is_embedded())?;
        Ok(writer)
    }
}

// Return the number of significant tokens for sizing standalone output.
fn write_document<'a>(
    writer: &mut Writer<'a>,
    source: &'a str,
    options: SyntaxOptions,
    final_line: bool,
) -> Result<usize, Error> {
    let parsed = syntax::parse(source)?;
    let token_count = parsed.tokens.len();
    if token_count == 0 {
        return Ok(0);
    }
    // Allow two instructions per token for text and spacing. Comments are
    // outside the token index, and descriptions often put delimiters on
    // separate lines.
    let entries = token_count.saturating_add(parsed.comments_and_descriptions);
    writer.reserve_instructions(entries.saturating_mul(2));
    Formatter {
        source,
        options,
        ignore_markers: parsed.ignore_markers,
    }
    .definitions(writer, &parsed.tokens, 0, source.len() as u32);
    if final_line {
        writer.hard_line();
    }
    Ok(token_count)
}

impl DocumentProducer for GraphqlDocumentProducer {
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
