use std::{error::Error, fmt, ops::Range};

use swc_next_ecma_ast::{AstCtx, Span};
use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{FormatContext, RangeDocument, RangeDocumentProducer};

use super::{
    EcmaDocumentProducer, PluginDocument, ast_to_writer, prepare_document, program_formatter,
};
use crate::{FormatError, SyntaxOptions, formatter::EmbeddedTemplates};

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
/// retain the source, parentheses, and comments described by [`super::ast_to_writer`].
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
        let writer = ast_to_writer(ast, context, syntax)?;
        return Ok(Some(whole_range(source, context, writer)));
    }
    prepare_range(
        ast,
        span,
        context,
        syntax,
        context.embedding_enabled().then_some(&[][..]),
    )?
    .map(|selected| {
        selected.resolve(context, |formatted| {
            Ok(prepare_range(ast, span, context, syntax, Some(formatted))?
                .expect("the same source range has already been selected"))
        })
    })
    .transpose()
}

/// The selected source range, its replacement Doc, and any deferred template records.
pub struct PluginRangeDocument<'a> {
    selection: RangeDocument<'a>,
    templates: Option<Box<EmbeddedTemplates<'a>>>,
}

impl<'a> From<RangeDocument<'a>> for PluginRangeDocument<'a> {
    fn from(selection: RangeDocument<'a>) -> Self {
        Self {
            selection,
            templates: None,
        }
    }
}

impl<'a> PluginRangeDocument<'a> {
    pub fn source_range(&self) -> Range<usize> {
        self.selection.source_range()
    }

    /// Append the host's UTF-16 bounds after the template records.
    pub fn encode(self, range_record: [u8; 8]) -> Result<Vec<u8>, FormatError> {
        super::encode_plugin_doc(
            self.selection.into_document(),
            self.templates.as_deref(),
            Some(range_record),
        )
    }

    fn resolve(
        self,
        context: FormatContext<'a, '_>,
        with_call_layouts: impl FnOnce(&'a [u32]) -> Result<Self, FormatError>,
    ) -> Result<RangeDocument<'a>, FormatError> {
        let Some(templates) = self.templates.filter(|templates| !templates.is_empty()) else {
            return Ok(self.selection);
        };
        self.selection.try_map_document(|doc| {
            templates
                .resolve(doc, context, |formatted| {
                    let selected = with_call_layouts(formatted)?;
                    Ok((
                        selected.selection.into_document(),
                        selected.templates.expect("collecting embedded templates"),
                    ))
                })
                .map(Writer::finish)
        })
    }
}

fn whole_range<'a>(
    source: &'a str,
    context: FormatContext<'a, '_>,
    writer: Writer<'a>,
) -> RangeDocument<'a> {
    let mut doc = writer.finish();
    if source.starts_with('\u{feff}') {
        let mut writer = Writer::new(context.allocator());
        writer.text("\u{feff}");
        writer.write_doc(&doc);
        doc = writer.finish();
    }
    RangeDocument::new(0..source.len(), "", "", doc)
}

fn prepare_range<'a>(
    ast: &'a AstCtx<'_>,
    span: Span,
    context: FormatContext<'a, '_>,
    syntax: SyntaxOptions,
    formatted_arguments: Option<&'a [u32]>,
) -> Result<Option<PluginRangeDocument<'a>>, FormatError> {
    let source = ast.source();
    if span.start == 0 && span.end as usize == source.len() {
        let PluginDocument { writer, templates } =
            prepare_document(ast, context, syntax, formatted_arguments)?;
        return Ok(Some(PluginRangeDocument {
            selection: whole_range(source, context, writer),
            templates,
        }));
    }
    let mut formatter = program_formatter(ast, context, syntax, formatted_arguments);
    let selected = formatter.format_program_range(span)?;
    Ok(selected.map(|selection| PluginRangeDocument {
        selection,
        templates: formatter.embedded_templates,
    }))
}

impl EcmaDocumentProducer {
    /// Selects the same range as the native host and exports the templates inside that edit.
    /// Pass `None` to disable embedding or an empty slice to collect the initial document.
    /// On a second pass, supply the sorted UTF-8 byte offsets of the opening backticks
    /// for multiline call arguments whose embedded documents the host accepted.
    pub fn produce_range_for_plugin<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        requested: Range<usize>,
        syntax: SyntaxOptions,
        formatted_arguments: Option<&'a [u32]>,
    ) -> Result<Option<PluginRangeDocument<'a>>, FormatRangeError> {
        let Some(span) = checked_span(source, requested)? else {
            return Ok(None);
        };
        let ast = self.parse_in(context, source)?;
        prepare_range(ast, span, context, syntax, formatted_arguments).map_err(Into::into)
    }
}
