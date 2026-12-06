use std::ops::Range;

use swc_next_ecma_ast::AstCtx;
use swc_next_ecma_parser::Options as ParserOptions;
use swc_next_formatter_host::{EmbeddedDispatcher, EmbeddedOptions, FormatSession};
pub use swc_next_formatter_js::FormatRangeError;
use swc_next_formatter_js::{EcmaDocumentProducer, ast_range_to_doc};

use super::FormatOptions;

pub use crate::FormatEdit;
use crate::printed_edit;

/// Format the statements selected by a half-open UTF-8 byte range in `source`.
///
/// The edit covers the intersecting statements in the innermost statement list
/// and their attached comments. A selection within a block expands to its
/// braces if it touches either brace or covers only whitespace between
/// statements. Selecting a brace of a class static block expands to the
/// enclosing statement. Apply it with
/// `source.replace_range(edit.source_range, &edit.replacement)`. Empty,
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
    format_range_with_dispatcher(
        source,
        requested,
        parser_options,
        options,
        &super::builtins(options),
        EmbeddedOptions::default(),
    )
}

/// Format a selection and resolve its embedded languages through the supplied dispatcher.
pub fn format_range_with_dispatcher(
    source: &str,
    requested: Range<usize>,
    parser_options: ParserOptions,
    options: FormatOptions,
    dispatcher: &dyn EmbeddedDispatcher,
    embedded: EmbeddedOptions,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    let session = FormatSession::new(options.into());
    let doc = session
        .context_with_dispatcher(dispatcher, embedded)
        .produce_range(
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
    format_ast_range_with_dispatcher(
        ast,
        requested,
        options,
        &super::builtins(options),
        EmbeddedOptions::default(),
    )
}

/// Format a selection in an existing AST under the same policy as [`format_range_with_dispatcher`].
pub fn format_ast_range_with_dispatcher(
    ast: &AstCtx<'_>,
    requested: Range<usize>,
    options: FormatOptions,
    dispatcher: &dyn EmbeddedDispatcher,
    embedded: EmbeddedOptions,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    let session = FormatSession::new(options.into());
    let doc = ast_range_to_doc(
        ast,
        requested,
        session.context_with_dispatcher(dispatcher, embedded),
        options.into(),
    )?;
    Ok(doc.and_then(|doc| printed_edit(ast.source(), doc, session.print_options())))
}
