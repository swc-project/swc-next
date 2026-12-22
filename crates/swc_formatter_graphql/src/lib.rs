//! Format GraphQL parser events as source text or reusable layout documents.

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
    /// Only format files with a leading `# @format` or `# @prettier` pragma.
    pub require_pragma: bool,
    /// Add a leading `# @format` pragma if the file has none.
    pub insert_pragma: bool,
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

fn has_pragma(source: &str) -> bool {
    source
        .trim_start_matches('\u{feff}')
        .trim_start()
        .split(['\r', '\n'])
        .next()
        .and_then(|line| line.strip_prefix('#'))
        .is_some_and(|pragma| matches!(pragma.trim(), "@format" | "@prettier"))
}

/// Format an executable document or schema. Preserve the original file-leading BOM.
pub fn format(source: &str, options: FormatOptions) -> Result<String, Error> {
    if options.require_pragma && !has_pragma(source) {
        return Ok(source.to_owned());
    }
    let session = FormatSession::new(options.layout);
    let mut writer = Writer::new(session.allocator());
    if source.starts_with('\u{feff}') {
        writer.text("\u{feff}");
    }
    if options.insert_pragma && !has_pragma(source) && !source.trim().is_empty() {
        writer.text("# @format");
        writer.hard_line();
        writer.hard_line();
    }
    write_document(&mut writer, source, options.syntax)?;
    Ok(writer.with_doc(|doc| doc.print_with_capacity(options.layout, source.len())))
}

/// Produce a GraphQL layout document without the file-leading BOM or pragma insertion.
#[derive(Clone, Copy, Debug, Default)]
pub struct GraphqlDocumentProducer;

impl GraphqlDocumentProducer {
    /// Build instructions for immediate printing or encoding with [`Writer::with_doc`].
    pub fn write<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<Writer<'a>, Error> {
        let mut writer = Writer::new(context.allocator());
        write_document(&mut writer, source, options)?;
        Ok(writer)
    }
}

fn write_document<'a>(
    writer: &mut Writer<'a>,
    source: &'a str,
    options: SyntaxOptions,
) -> Result<(), Error> {
    let (tokens, ignore_markers) = syntax::parse(source)?;
    writer.reserve_instructions(tokens.len().saturating_mul(2));
    Formatter {
        source,
        options,
        ignore_markers,
    }
    .document(writer, &tokens);
    Ok(())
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
