//! Format HTML, XML and component templates with shared embedded-language dispatch.
use std::range::Range;

use swc_next_formatter_core::PrintOptions;
use swc_next_formatter_host::{EmbeddedDispatcher, EmbeddedError, EmbeddedOptions, FormatSession};
pub use swc_next_formatter_markup::{
    Dialect, FormatRangeError, HtmlWhitespaceSensitivity, MarkupDocumentProducer, SyntaxOptions,
};

pub use crate::FormatEdit;
use crate::{BuiltinFormatters, print_source_document, printed_edit};

/// Options for formatting markup documents and selections.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct FormatOptions {
    /// Layout used to print the Doc.
    pub layout: PrintOptions,
    /// The default dialect is HTML.
    pub syntax: SyntaxOptions,
    /// Whether to format embedded languages and how deeply they may nest.
    pub embedded: EmbeddedOptions,
}

/// Format a complete document, using the native formatters for embedded code.
pub fn format(source: &str, options: FormatOptions) -> Result<String, EmbeddedError> {
    format_with_dispatcher(source, options, &host(options.syntax))
}

/// Format with a caller-supplied host. The file owns its BOM.
pub fn format_with_dispatcher(
    source: &str,
    options: FormatOptions,
    dispatcher: &dyn EmbeddedDispatcher,
) -> Result<String, EmbeddedError> {
    let session = FormatSession::new(options.layout);
    let context = session.context_with_dispatcher(dispatcher, options.embedded);
    let writer = MarkupDocumentProducer.write(context, source, options.syntax)?;
    Ok(writer.with_doc(|doc| print_source_document(source, doc, options.layout)))
}

/// Format the innermost complete markup nodes intersecting a UTF-8 byte
/// selection. Empty selections, whitespace between nodes, ignored regions
/// and unchanged output yield no edit. An explicit whole-file selection also
/// formats front matter and applies the file's final line ending.
pub fn format_range(
    source: &str,
    requested: impl Into<Range<u32>>,
    options: FormatOptions,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    format_range_with_dispatcher(source, requested, options, &host(options.syntax))
}

/// Format a selection with the same guest services as the complete file.
pub fn format_range_with_dispatcher(
    source: &str,
    requested: impl Into<Range<u32>>,
    options: FormatOptions,
    dispatcher: &dyn EmbeddedDispatcher,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    let session = FormatSession::new(options.layout);
    let context = session.context_with_dispatcher(dispatcher, options.embedded);
    let selection =
        context.produce_range(&MarkupDocumentProducer, source, requested, &options.syntax)?;
    Ok(selection.and_then(|doc| printed_edit(source, doc, options.layout)))
}

fn host(markup: SyntaxOptions) -> BuiltinFormatters {
    BuiltinFormatters {
        markup,
        ..Default::default()
    }
}
