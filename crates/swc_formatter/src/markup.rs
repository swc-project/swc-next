//! Format HTML, XML and component templates with shared embedded-language dispatch.
use swc_next_formatter_core::PrintOptions;
use swc_next_formatter_host::{EmbeddedDispatcher, EmbeddedError, EmbeddedOptions, FormatSession};
pub use swc_next_formatter_markup::{
    Dialect, HtmlWhitespaceSensitivity, MarkupDocumentProducer, SyntaxOptions,
};

use crate::{BuiltinFormatters, print_source_document};

/// Options for formatting a complete markup document.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct FormatOptions {
    /// Layout used when printing the complete Doc.
    pub layout: PrintOptions,
    /// The default dialect is HTML.
    pub syntax: SyntaxOptions,
    /// Whether to format embedded languages and how deeply they may nest.
    pub embedded: EmbeddedOptions,
}

/// Format a complete document, using the native formatters for embedded code.
pub fn format(source: &str, options: FormatOptions) -> Result<String, EmbeddedError> {
    let builtins = BuiltinFormatters {
        markup: options.syntax,
        ..Default::default()
    };
    format_with_dispatcher(source, options, &builtins)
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
