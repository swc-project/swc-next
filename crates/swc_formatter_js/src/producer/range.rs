use std::{error::Error, fmt, ops::Range};

use swc_next_ecma_ast::{AstCtx, Span};
use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{FormatContext, RangeDocument, RangeDocumentProducer};

use super::{EcmaDocumentProducer, ast_to_writer};
use crate::{FormatError, FormatOptions, SyntaxOptions, formatter::Formatter};

/// An invalid source selection or a failure to format its program.
#[derive(Debug)]
pub enum FormatRangeError {
    InvalidRange {
        requested: Range<usize>,
        source_len: usize,
    },
    Format(FormatError),
}

impl fmt::Display for FormatRangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRange {
                requested,
                source_len,
            } => {
                write!(
                    f,
                    "invalid UTF-8 byte range {requested:?} for source of length {source_len}"
                )
            }
            Self::Format(error) => error.fmt(f),
        }
    }
}

impl Error for FormatRangeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Format(error) => Some(error),
            Self::InvalidRange { .. } => None,
        }
    }
}

impl From<FormatError> for FormatRangeError {
    fn from(error: FormatError) -> Self {
        Self::Format(error)
    }
}

impl RangeDocumentProducer for EcmaDocumentProducer {
    type RangeError = FormatRangeError;

    fn produce_range<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        requested: Range<usize>,
        syntax: &SyntaxOptions,
    ) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
        let Some(span) = checked_span(source, requested)? else {
            return Ok(None);
        };
        let ast = self.parse_in(context, source)?;
        selected_document(ast, span, context, *syntax).map_err(Into::into)
    }
}

/// Build an unprinted range document in an existing program. The AST must
/// retain the source, parentheses, and comments described by [`ast_to_writer`].
pub fn ast_range_to_doc<'a>(
    ast: &'a AstCtx<'_>,
    requested: Range<usize>,
    context: FormatContext<'a, '_>,
    syntax: SyntaxOptions,
) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
    let Some(span) = checked_span(ast.source(), requested)? else {
        return Ok(None);
    };
    selected_document(ast, span, context, syntax).map_err(Into::into)
}

fn checked_span(source: &str, requested: Range<usize>) -> Result<Option<Span>, FormatRangeError> {
    if source.len() > u32::MAX as usize || source.get(requested.clone()).is_none() {
        return Err(FormatRangeError::InvalidRange {
            requested,
            source_len: source.len(),
        });
    }
    Ok((!requested.is_empty()).then(|| Span::new(requested.start as u32, requested.end as u32)))
}

fn selected_document<'a>(
    ast: &'a AstCtx<'_>,
    span: Span,
    context: FormatContext<'a, '_>,
    syntax: SyntaxOptions,
) -> Result<Option<RangeDocument<'a>>, FormatError> {
    let source = ast.source();
    if span.start == 0 && span.end as usize == source.len() {
        let mut doc = ast_to_writer(ast, context, syntax)?.finish();
        if source.starts_with('\u{feff}') {
            let mut writer = Writer::new(context.allocator());
            writer.text("\u{feff}");
            writer.write_doc(&doc);
            doc = writer.finish();
        }
        return Ok(Some(RangeDocument::new(0..source.len(), "", "", doc)));
    }
    // SAFETY: The formatter only reads handles obtained from this program.
    let ast = unsafe { ast.ast() };
    let options = FormatOptions::from_parts(context.print_options(), syntax);
    Formatter::new(ast, options, context.allocator()).format_program_range(span)
}
