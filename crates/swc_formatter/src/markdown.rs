//! Format Markdown or MDX with embedded code.
//!
//! Set [`SyntaxOptions::dialect`] before customizing extensions. For parsed
//! input, [`format_ast`] and [`format_ast_range`] honor the grammar stored in
//! the [`Document`]. Use [`SyntaxOptions::parse`] to match source formatting.
//!
//! ```
//! use swc_next_formatter::markdown::{self, Dialect, FormatOptions};
//!
//! let mut options = FormatOptions::default();
//! options.syntax.dialect = Dialect::Mdx;
//! let source = "#  Welcome\n\n<Banner />\n";
//! let document = options.syntax.parse(source);
//! let output = markdown::format_ast(&document, options)?;
//! assert_eq!(output, markdown::format(source, options)?);
//! # Ok::<(), swc_next_formatter_host::EmbeddedError>(())
//! ```

use std::range::Range;

use swc_next_formatter_core::{Doc, PrintOptions};
use swc_next_formatter_host::{EmbeddedDispatcher, EmbeddedError, EmbeddedOptions, FormatSession};
use swc_next_formatter_markdown::ast_to_writer;
pub use swc_next_formatter_markdown::{
    BlockKind, BlockMath, Dialect, Document, Extensions, FormatRangeError, FrontMatterStyle,
    InlineMath, Limits, MarkdownDocumentProducer, ParseOptions, ProseWrap, Strikethrough, Syntax,
    SyntaxOptions, parse_document, parse_document_with_options,
};

pub use crate::FormatEdit;
use crate::{BuiltinFormatters, print_source_document_with_capacity, printed_edit};

/// Options for Markdown formatting.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct FormatOptions {
    /// Layout shared by the Markdown document and its fences.
    pub layout: PrintOptions,
    /// Input grammar, prose wrapping and punctuation.
    pub syntax: SyntaxOptions,
    /// Whether to format embedded code and how deeply it may nest.
    pub embedded: EmbeddedOptions,
}

/// Format Markdown or MDX with [`BuiltinFormatters`]. Code fences with
/// unknown languages keep their contents. Use [`format_with_dispatcher`]
/// to provide another embedded formatter.
pub fn format(source: &str, options: FormatOptions) -> Result<String, EmbeddedError> {
    format_with_dispatcher(
        source,
        options,
        &BuiltinFormatters::for_markdown(options.syntax),
    )
}

/// Format a previously parsed document, preserving its file-leading BOM.
pub fn format_ast(ast: &Document<'_>, options: FormatOptions) -> Result<String, EmbeddedError> {
    format_ast_with_dispatcher(
        ast,
        options,
        &BuiltinFormatters::for_markdown(options.syntax),
    )
}

/// Format the top-level blocks intersecting one half-open UTF-8 byte range.
/// Lists, block quotes, tables and fences are formatted as units. Adjacent
/// lists of the same kind are grouped to preserve their distinct markers.
/// Empty, wholly ignored and unchanged selections yield no edit. Selecting the
/// entire file uses the whole-document layout, including its final line ending.
pub fn format_range(
    source: &str,
    requested: impl Into<Range<u32>>,
    options: FormatOptions,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    format_range_with_dispatcher(
        source,
        requested,
        options,
        &BuiltinFormatters::for_markdown(options.syntax),
    )
}

/// Format a range using the original source and definitions in a parsed document.
pub fn format_ast_range(
    ast: &Document<'_>,
    requested: impl Into<Range<u32>>,
    options: FormatOptions,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    format_ast_range_with_dispatcher(
        ast,
        requested,
        options,
        &BuiltinFormatters::for_markdown(options.syntax),
    )
}

/// Format a source selection with the supplied host for selected embedded blocks.
pub fn format_range_with_dispatcher(
    source: &str,
    requested: impl Into<Range<u32>>,
    options: FormatOptions,
    dispatcher: &dyn EmbeddedDispatcher,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    let session = FormatSession::new(options.layout);
    let context = session.context_with_dispatcher(dispatcher, options.embedded);
    let doc = context.produce_range(
        &MarkdownDocumentProducer,
        source,
        requested,
        &options.syntax,
    )?;
    Ok(doc.and_then(|doc| printed_edit(source, doc, options.layout)))
}

/// Format a parsed selection with the supplied host for selected embedded blocks.
pub fn format_ast_range_with_dispatcher(
    ast: &Document<'_>,
    requested: impl Into<Range<u32>>,
    options: FormatOptions,
    dispatcher: &dyn EmbeddedDispatcher,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    let session = FormatSession::new(options.layout);
    let context = session.context_with_dispatcher(dispatcher, options.embedded);
    let doc =
        swc_next_formatter_markdown::ast_range_to_doc(ast, requested, context, options.syntax)?;
    Ok(doc.and_then(|doc| printed_edit(ast.source(), doc, options.layout)))
}

/// Format source using the supplied host for all embedded documents.
pub fn format_with_dispatcher(
    source: &str,
    options: FormatOptions,
    dispatcher: &dyn EmbeddedDispatcher,
) -> Result<String, EmbeddedError> {
    let session = FormatSession::new(options.layout);
    let context = session.context_with_dispatcher(dispatcher, options.embedded);
    let writer = MarkdownDocumentProducer.write(context, source, options.syntax)?;
    Ok(writer.with_doc(|doc| print_markdown_document(source, doc, options.layout)))
}

/// Format a parsed document using the supplied host, preserving its file-leading BOM.
pub fn format_ast_with_dispatcher(
    ast: &Document<'_>,
    options: FormatOptions,
    dispatcher: &dyn EmbeddedDispatcher,
) -> Result<String, EmbeddedError> {
    let session = FormatSession::new(options.layout);
    let context = session.context_with_dispatcher(dispatcher, options.embedded);
    let writer = ast_to_writer(ast, context, options.syntax)?;
    Ok(writer.with_doc(|doc| print_markdown_document(ast.source(), doc, options.layout)))
}

fn print_markdown_document(source: &str, document: Doc<'_>, options: PrintOptions) -> String {
    // A little room for added spaces and line endings avoids doubling the output buffer.
    let capacity = source.len() + source.len() / 512;
    print_source_document_with_capacity(source, document, options, capacity)
}
