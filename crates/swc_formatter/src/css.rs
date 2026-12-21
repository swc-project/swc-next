//! Standalone stylesheet formatting with native front matter support.

pub use swc_next_formatter_css::{
    CssDocumentProducer, Dialect, Error, FormatOptions, SyntaxOptions, format_with_dispatcher,
};

use crate::BuiltinFormatters;

/// Format a CSS, SCSS or Less document with the built-in embedded formatters.
pub fn format(source: &str, options: FormatOptions) -> Result<String, Error> {
    if !source
        .strip_prefix('\u{feff}')
        .unwrap_or(source)
        .starts_with("---")
    {
        return swc_next_formatter_css::format(source, options);
    }
    let mut host = BuiltinFormatters::default();
    host.yaml.single_quote = options.syntax.single_quote;
    format_with_dispatcher(source, options, &host)
}
