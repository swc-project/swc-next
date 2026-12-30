//! Format stylesheets with built-in YAML front matter support. To handle
//! TOML headers, supply a host through [`format_with_dispatcher`].
//!
//! ```
//! use swc_next_formatter::css::{self, Dialect, FormatOptions};
//!
//! let mut options = FormatOptions::default();
//! options.syntax.dialect = Dialect::Scss;
//! assert_eq!(css::format("$x:1;", options)?, "$x: 1;\n");
//! # Ok::<(), css::Error>(())
//! ```

use std::range::Range;

pub use swc_next_formatter_css::{
    CssDocumentProducer, Dialect, Error, FormatOptions, FormatRangeError, SyntaxOptions,
    format_with_dispatcher,
};

use swc_next_formatter_host::{FormatSession, FrontMatter, selected_text};

pub use crate::FormatEdit;
use crate::{BuiltinFormatters, printed_edit};

/// Format a CSS, SCSS or Less document with the built-in embedded formatters.
pub fn format(source: &str, options: FormatOptions) -> Result<String, Error> {
    if !FrontMatter::has_prefix(source.strip_prefix('\u{feff}').unwrap_or(source)) {
        return swc_next_formatter_css::format(source, options);
    }
    let mut host = BuiltinFormatters::default();
    host.yaml.single_quote = options.syntax.single_quote;
    format_with_dispatcher(source, options, &host)
}

/// Format the innermost complete stylesheet items intersecting a UTF-8 byte
/// selection. Empty selections, gaps, ignored items and identical output
/// yield no edit. Only an explicit whole-file selection formats front matter.
/// An edit covering the whole file includes a final newline.
pub fn format_range(
    source: &str,
    requested: impl Into<Range<u32>>,
    options: FormatOptions,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    let requested = requested.into();
    if selected_text::<Error>(source, requested)?.is_empty() {
        return Ok(None);
    }
    if requested.start == 0 && requested.end as usize == source.len() {
        let replacement = format(source, options)?;
        return Ok((replacement != source).then_some(FormatEdit {
            source_range: requested,
            replacement,
        }));
    }
    let session = FormatSession::new(options.layout);
    let selection =
        session.produce_range(&CssDocumentProducer, source, requested, &options.syntax)?;
    Ok(selection.and_then(|doc| printed_edit(source, doc, options.layout)))
}
