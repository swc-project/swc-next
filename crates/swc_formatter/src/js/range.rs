use std::ops::Range;

use swc_next_ecma_ast::AstCtx;
use swc_next_ecma_parser::Options as ParserOptions;
use swc_next_formatter_core::PrintOptions;
use swc_next_formatter_host::{FormatSession, RangeDocument};
pub use swc_next_formatter_js::FormatRangeError;
use swc_next_formatter_js::{EcmaDocumentProducer, ast_range_to_doc};

use super::FormatOptions;

/// One replacement in the original source. Offsets are half-open UTF-8 byte offsets.
#[derive(Debug, PartialEq, Eq)]
pub struct FormatEdit {
    pub source_range: Range<usize>,
    pub replacement: String,
}

/// Format the statements selected by a half-open UTF-8 byte range in `source`.
///
/// The edit covers the intersecting statements in the innermost statement list
/// containing the selection, together with their attached comments. Apply it
/// with `source.replace_range(edit.source_range, &edit.replacement)`. Empty,
/// unchanged, and wholly ignored selections yield `Ok(None)`. Selecting the
/// entire source produces the same text as [`super::format`], including its
/// final line ending.
///
/// Reversed, out-of-bounds, or non-character boundaries are errors. A nonempty
/// selection parses the complete program, including code outside the selection.
pub fn format_range(
    source: &str,
    requested: Range<usize>,
    parser_options: ParserOptions,
    options: FormatOptions,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    let session = FormatSession::new(options.into());
    let doc = session.produce_range(
        &EcmaDocumentProducer::new(parser_options),
        source,
        requested,
        &options.into(),
    )?;
    Ok(doc.and_then(|doc| printed_edit(source, doc, session.print_options())))
}

/// Format a source selection in an already parsed program.
///
/// Uses the same selection and result contract as [`format_range`]. The AST
/// must retain its original source, flat comments, and parentheses as described
/// by [`super::format_ast`].
///
/// # Panics
///
/// Panics if a nonempty selection is formatted from a non-program root.
pub fn format_ast_range(
    ast: &AstCtx<'_>,
    requested: Range<usize>,
    options: FormatOptions,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    let session = FormatSession::new(options.into());
    let doc = ast_range_to_doc(ast, requested, session.context(), options.into())?;
    Ok(doc.and_then(|doc| printed_edit(ast.source(), doc, session.print_options())))
}

fn printed_edit(source: &str, doc: RangeDocument<'_>, options: PrintOptions) -> Option<FormatEdit> {
    let source_range = doc.source_range();
    let replacement = doc.print(options);
    (source[source_range.clone()] != replacement).then_some(FormatEdit {
        source_range,
        replacement,
    })
}
