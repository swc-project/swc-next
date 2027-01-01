use std::range::Range;

use swc_next_ecma_ast::{AstCtx, Span};
use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{
    FormatContext, RangeDocument, RangeDocumentProducer, TemplateRequest, selected_text,
};

use super::{
    EcmaDocumentProducer, PluginDocument, ast_to_writer, prepare_document, program_formatter,
};
use crate::{FormatError, SyntaxOptions, TemplateCallLayout, formatter::EmbeddedTemplates};

/// An invalid source selection or a failure to format its program.
pub type FormatRangeError = swc_next_formatter_host::FormatRangeError<FormatError>;

impl RangeDocumentProducer for EcmaDocumentProducer {
    type RangeError = FormatRangeError;

    fn produce_range<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        requested: Range<u32>,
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
    requested: impl Into<Range<u32>>,
    context: FormatContext<'a, '_>,
    syntax: SyntaxOptions,
) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
    let Some(span) = checked_span(ast.source(), requested.into())? else {
        return Ok(None);
    };
    selected_document(ast, span, context, syntax).map_err(Into::into)
}

fn checked_span(source: &str, requested: Range<u32>) -> Result<Option<Span>, FormatRangeError> {
    let text = selected_text(source, requested)?;
    Ok((!text.is_empty()).then_some(Span::new(requested.start, requested.end)))
}

fn selected_document<'a>(
    ast: &'a AstCtx<'_>,
    span: Span,
    context: FormatContext<'a, '_>,
    syntax: SyntaxOptions,
) -> Result<Option<RangeDocument<'a>>, FormatError> {
    let source = ast.source();
    if span.start == 0 && span.end == source.len() as u32 {
        let doc = ast_to_writer(ast, context, syntax)?.finish();
        return Ok(Some(RangeDocument::whole(context.allocator(), source, doc)));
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
    /// The selected source extent in UTF-8 bytes, before conversion for the host.
    pub fn source_range(&self) -> Range<u32> {
        self.selection.source_range()
    }

    /// Append the host's UTF-16 bounds after the template records.
    pub fn encode(self, range_record: [u8; 8]) -> Result<Vec<u8>, FormatError> {
        self.encode_with_template_data(range_record, |_, _| {})
    }

    /// As in [`Self::encode`], with host data appended to each template record.
    pub fn encode_with_template_data(
        self,
        range_record: [u8; 8],
        template_data: fn(TemplateRequest<'_, '_>, &mut Vec<u8>),
    ) -> Result<Vec<u8>, FormatError> {
        super::encode_plugin_doc(
            self.selection.into_document(),
            self.templates.as_deref(),
            Some(range_record),
            template_data,
        )
    }

    fn resolve(
        self,
        context: FormatContext<'a, '_>,
        with_call_layouts: impl FnOnce(&'a [TemplateCallLayout]) -> Result<Self, FormatError>,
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

fn prepare_range<'a>(
    ast: &'a AstCtx<'_>,
    span: Span,
    context: FormatContext<'a, '_>,
    syntax: SyntaxOptions,
    call_layouts: Option<&'a [TemplateCallLayout]>,
) -> Result<Option<PluginRangeDocument<'a>>, FormatError> {
    let source = ast.source();
    if span.start == 0 && span.end == source.len() as u32 {
        let PluginDocument { writer, templates } =
            prepare_document(ast, context, syntax, call_layouts)?;
        return Ok(Some(PluginRangeDocument {
            selection: RangeDocument::whole(context.allocator(), source, writer.finish()),
            templates,
        }));
    }
    let mut formatter = program_formatter(ast, context, syntax, call_layouts);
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
        requested: impl Into<Range<u32>>,
        syntax: SyntaxOptions,
        formatted_arguments: Option<&'a [u32]>,
    ) -> Result<Option<PluginRangeDocument<'a>>, FormatRangeError> {
        let layouts = formatted_arguments.map(|offsets| {
            let mut layouts = context.allocator().vec();
            layouts.extend(offsets.iter().map(|&start| TemplateCallLayout {
                start,
                release_callee: true,
                breaks: None,
            }));
            layouts.into_bump_slice()
        });
        self.produce_range_with_template_layouts(context, source, requested, syntax, layouts)
    }

    /// Like [`Self::produce_range_for_plugin`], with independent guest break and
    /// callee decisions. Supply layouts sorted by opening backtick byte offset.
    pub fn produce_range_with_template_layouts<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        requested: impl Into<Range<u32>>,
        syntax: SyntaxOptions,
        call_layouts: Option<&'a [TemplateCallLayout]>,
    ) -> Result<Option<PluginRangeDocument<'a>>, FormatRangeError> {
        let Some(span) = checked_span(source, requested.into())? else {
            return Ok(None);
        };
        let ast = self.parse_in(context, source)?;
        prepare_range(ast, span, context, syntax, call_layouts).map_err(Into::into)
    }
}
