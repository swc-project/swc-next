mod range;

pub use range::{FormatRangeError, PluginRangeDocument, ast_range_to_doc};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{AstCtx, NodeKind, Severity};
use swc_next_ecma_parser::{
    CommentMode, FragmentContext, NoTokenParserConfig, Options as ParserOptions, Parser,
};
use swc_next_formatter_core::{Doc, Writer};
use swc_next_formatter_host::{DocumentProducer, FormatContext, FormatSession, TemplateRequest};

use crate::{
    FormatError, FormatErrorKind, FormatOptions, SyntaxOptions,
    formatter::{EmbeddedTemplates, Formatter},
};

/// Layout owned by the host of an embedded expression.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ExpressionLayout {
    /// The host supplies all surrounding punctuation.
    Inline,
    /// The host provides delimiters. The guest can break around a literal
    /// or a leading comment, and must end any trailing line comment.
    Delimited,
    /// Quote-delimited binding with optional breaks inside the quotes.
    Attribute,
    /// In this binding a nested single pipe leads the next step.
    PipeAttribute,
    /// An operand inside a host-provided attribute group.
    AttributePart,
    /// Avoid producing an accidental closing delimiter in a double-brace
    /// interpolation. The host knows if its own object ends after this operand.
    Interpolation { followed_by_brace: bool },
    /// Preserve an explicit statement boundary on handler references.
    TerminatedHandler,
    /// The host indents the whole condition, including logical operands.
    Condition,
    /// Protect standalone values in a statement-like event handler.
    Action,
}

/// Produces JavaScript and TypeScript documents in a generic host session.
///
/// Parser settings belong to this producer. Syntax options are supplied for
/// each document, while layout comes from the session. Comment collection and
/// parenthesis preservation are always enabled.
///
/// Whole-program Docs omit a leading BOM. In an embedded context, the
/// parent supplies the final line break. Range documents include any BOM
/// covered by the replacement.
///
/// ```
/// use swc_next_formatter_js::{EcmaDocumentProducer, SyntaxOptions};
/// use swc_next_formatter_core::PrintOptions;
/// use swc_next_formatter_host::FormatSession;
///
/// let session = FormatSession::new(PrintOptions::default());
/// let producer = EcmaDocumentProducer::default();
/// let document = session.produce(&producer, "const answer=42", &SyntaxOptions::default())?;
/// assert!(document.encode().starts_with(b"SWCD"));
/// # Ok::<(), swc_next_formatter_js::FormatError>(())
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct EcmaDocumentProducer {
    parser_options: ParserOptions,
    fragment_context: FragmentContext,
}

impl EcmaDocumentProducer {
    pub fn new(parser_options: ParserOptions) -> Self {
        Self {
            parser_options,
            fragment_context: FragmentContext::TopLevel,
        }
    }

    /// Select the enclosing context for embedded programs and expressions.
    #[must_use]
    pub fn with_fragment_context(mut self, fragment_context: FragmentContext) -> Self {
        self.fragment_context = fragment_context;
        self
    }

    /// Format one embedded expression without program punctuation or a
    /// trailing newline. Decline fragments whose comments need a host boundary.
    pub fn expression<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        syntax: SyntaxOptions,
    ) -> Option<Doc<'a>> {
        self.expression_with_layout(context, source, syntax, ExpressionLayout::Inline)
    }

    /// Format a standalone HTML binding. Literal roots own their internal
    /// breaks; other roots may expand between the surrounding quotes.
    pub fn attribute_expression<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        syntax: SyntaxOptions,
    ) -> Option<Doc<'a>> {
        self.expression_with_layout(context, source, syntax, ExpressionLayout::Attribute)
    }

    /// Format one complete expression in the given host layout.
    pub fn expression_with_layout<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        syntax: SyntaxOptions,
        layout: ExpressionLayout,
    ) -> Option<Doc<'a>> {
        let options = ParserOptions {
            comments: CommentMode::Flat,
            preserve_parens: true,
            ..self.parser_options
        };
        let parsed = Parser::init(context.allocator(), source, options, NoTokenParserConfig)
            .parse_expression_fragment(self.fragment_context)
            .ok()?;
        if !parsed.comments().is_empty()
            && matches!(
                layout,
                ExpressionLayout::Inline
                    | ExpressionLayout::AttributePart
                    | ExpressionLayout::Interpolation { .. }
            )
        {
            return None;
        }
        const { assert!(!std::mem::needs_drop::<AstCtx<'_>>()) };
        let ast = context.allocator().alloc(parsed);
        let mut formatter = program_formatter(ast, context, syntax, None);
        let mut writer = Writer::new(context.allocator());
        formatter.format_expression_fragment(&mut writer, layout)?;
        Some(writer.finish())
    }

    /// Parse a handler once as a statement list. A lone expression statement
    /// uses the host's expression quotes and needs no surrounding semicolons.
    pub fn handler<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        syntax: SyntaxOptions,
        expression_quotes: crate::QuoteStyle,
    ) -> Result<Writer<'a>, FormatError> {
        let parsed = self.parse_in(context, source)?;
        write_program(parsed, context, syntax, |formatter, writer| {
            formatter.format_handler(writer, expression_quotes)
        })
    }

    /// Format binding patterns and their type annotations without
    /// introducing function or program syntax.
    pub fn parameters<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        syntax: SyntaxOptions,
    ) -> Option<Doc<'a>> {
        let options = ParserOptions {
            comments: CommentMode::Flat,
            preserve_parens: true,
            ..self.parser_options
        };
        let parsed = Parser::init(context.allocator(), source, options, NoTokenParserConfig)
            .parse_parameters()
            .ok()?;
        if !parsed.comments().is_empty() {
            return None;
        }
        let ast = context.allocator().alloc(parsed);
        let mut formatter = program_formatter(ast, context, syntax, None);
        let mut writer = Writer::new(context.allocator());
        formatter.format_parameter_fragment(&mut writer)?;
        Some(writer.finish())
    }

    /// Format TypeScript type parameters whose delimiters are owned by the host.
    pub fn type_parameters<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        syntax: SyntaxOptions,
    ) -> Option<Doc<'a>> {
        let options = ParserOptions {
            comments: CommentMode::Flat,
            preserve_parens: true,
            ..self.parser_options
        };
        let parsed = Parser::init(context.allocator(), source, options, NoTokenParserConfig)
            .parse_type_parameters()
            .ok()?;
        let ast = context.allocator().alloc(parsed);
        let mut formatter = program_formatter(ast, context, syntax, None);
        let mut writer = Writer::new(context.allocator());
        formatter.format_type_parameter_fragment(&mut writer)?;
        Some(writer.finish())
    }

    /// Parses source and builds its formatting instructions.
    ///
    /// The writer borrows the source and session storage. Use [`Writer::with_doc`]
    /// to consume the document immediately or [`Writer::finish`] to retain it.
    ///
    /// # Errors
    ///
    /// Returns an error if parsing or document construction fails.
    pub fn write<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        syntax: SyntaxOptions,
    ) -> Result<Writer<'a>, FormatError> {
        let ast = self.parse_in(context, source)?;
        ast_to_writer(ast, context, syntax)
    }

    /// Parse a complete program with the comments and parentheses needed by the formatter.
    pub fn parse<'a>(
        &self,
        allocator: &'a Allocator,
        source: &'a str,
    ) -> Result<AstCtx<'a>, FormatError> {
        let options = ParserOptions {
            comments: CommentMode::Flat,
            preserve_parens: true,
            ..self.parser_options
        };
        let parsed = Parser::init(allocator, source, options, NoTokenParserConfig)
            .parse_program_fragment(self.fragment_context);
        if parsed
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
        {
            return Err(FormatError::new(FormatErrorKind::Parse(parsed.diagnostics)));
        }
        Ok(parsed.ast)
    }

    fn parse_in<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
    ) -> Result<&'a AstCtx<'a>, FormatError> {
        // The AST and all of its backing collections use arena storage. Keep
        // its header in the session too, so the Doc can outlive this call.
        // Reject future Drop fields rather than silently leaking their resources.
        const { assert!(!std::mem::needs_drop::<AstCtx<'_>>()) };
        let ast = self.parse(context.allocator(), source)?;
        Ok(context.allocator().alloc(ast))
    }

    /// Produce a JS document whose embedded templates can be resolved by a host.
    pub fn produce_with_embeds<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        syntax: SyntaxOptions,
    ) -> Result<PluginDocument<'a>, FormatError> {
        ast_to_doc_with_embeds(self.parse_in(context, source)?, context, syntax)
    }
}

/// JavaScript embedded directly in a Markdown document.
#[derive(Clone, Copy)]
pub enum MdxBlock {
    Esm,
    Jsx,
}

/// Decline invalid fragments and failed embeds so the caller can preserve their source.
/// Use [`try_mdx_to_doc`] to propagate failures from nested formatters.
pub fn mdx_to_doc<'a>(
    context: FormatContext<'a, '_>,
    source: &'a str,
    syntax: SyntaxOptions,
    kind: MdxBlock,
) -> Option<Doc<'a>> {
    try_mdx_to_doc(context, source, syntax, kind).ok().flatten()
}

/// Format an MDX module or JSX block. Return `Ok(None)` for a fragment
/// that cannot be interpreted as the requested kind of block.
///
/// # Errors
///
/// Returns a JavaScript formatting error if document construction or an
/// embedded template formatter fails.
pub fn try_mdx_to_doc<'a>(
    context: FormatContext<'a, '_>,
    source: &'a str,
    syntax: SyntaxOptions,
    kind: MdxBlock,
) -> Result<Option<Doc<'a>>, FormatError> {
    use swc_next_ecma_ast::{Lang, SourceType, StmtData};
    let producer = EcmaDocumentProducer::new(ParserOptions {
        lang: Lang::Jsx,
        source_type: SourceType::Module,
        ..Default::default()
    });
    // Adjacent JSX siblings are valid here. Their synthetic parent never
    // enters the Markdown source map or appears in the resulting Doc.
    let source = match kind {
        MdxBlock::Esm => source,
        MdxBlock::Jsx => context.allocator().alloc_str(&format!("<>{source}</>")),
    };
    let Ok(parsed) = producer.parse_in(context, source) else {
        return Ok(None);
    };
    match kind {
        MdxBlock::Esm => {
            // SAFETY: All handles below come from this one parsed program.
            let ast = unsafe { parsed.ast() };
            let program = ast.root_program();
            if !program.directives(ast).is_empty()
                || !program.body(ast).iter().all(|id| {
                    matches!(
                        ast.stmt_data(ast.get_node_in_sub_range(id)),
                        StmtData::ImportDeclaration(_)
                            | StmtData::ExportDefaultDeclaration(_)
                            | StmtData::ExportNamedDeclaration(_)
                            | StmtData::ExportAllDeclaration(_)
                    )
                })
            {
                return Ok(None);
            }
            Ok(Some(ast_to_writer(parsed, context, syntax)?.finish()))
        }
        MdxBlock::Jsx => {
            let mut writer = Writer::new(context.allocator());
            let mut printer = program_formatter(parsed, context, syntax, None);
            Ok(printer
                .format_mdx_jsx(&mut writer)
                .map(|()| writer.finish()))
        }
    }
}

impl DocumentProducer for EcmaDocumentProducer {
    type Options = SyntaxOptions;
    type Error = FormatError;

    fn produce<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: &SyntaxOptions,
    ) -> Result<Doc<'a>, FormatError> {
        self.write(context, source, *options).map(Writer::finish)
    }
}

/// Builds formatting instructions from an existing program AST.
///
/// The AST must have a program root, as produced by
/// [`swc_next_ecma_parser::Parser::parse`], and must retain its original source,
/// complete comments parsed with [`swc_next_ecma_parser::CommentMode::Flat`],
/// and parentheses parsed with `preserve_parens: true`. Missing comments or
/// parentheses can lose annotations or change which expression they apply to.
/// Use [`EcmaDocumentProducer`] to enable both parsing requirements automatically.
///
/// The writer borrows the AST and session storage. The instructions omit a
/// leading BOM. Use [`Writer::with_doc`] to consume the document immediately
/// or [`Writer::finish`] to retain it.
///
/// # Errors
///
/// Returns [`crate::FormatErrorKind::Unsupported`] if document construction fails.
///
/// # Panics
///
/// Panics if the AST has no root or its root is not a program.
pub fn ast_to_writer<'a>(
    ast: &'a AstCtx<'_>,
    context: FormatContext<'a, '_>,
    syntax: SyntaxOptions,
) -> Result<Writer<'a>, FormatError> {
    write_program(ast, context, syntax, |formatter, writer| {
        formatter.format_program(writer)
    })
}

fn write_program<'a>(
    ast: &'a AstCtx<'_>,
    context: FormatContext<'a, '_>,
    syntax: SyntaxOptions,
    format: impl FnOnce(&mut Formatter<'a, '_>, &mut Writer<'a>) -> Result<(), FormatError>,
) -> Result<Writer<'a>, FormatError> {
    let mut formatter = program_formatter(
        ast,
        context,
        syntax,
        context.embedding_enabled().then_some(&[][..]),
    );
    if formatter.embedded_templates.is_some() {
        formatter.template_host = Some(&context);
    }
    let mut writer = Writer::new(context.allocator());
    format(&mut formatter, &mut writer)?;
    if let Some(templates) = formatter.embedded_templates
        && !templates.is_empty()
    {
        return resolve_program_templates(templates, writer, ast, context, syntax);
    }
    Ok(writer)
}

#[cold]
fn resolve_program_templates<'a>(
    templates: Box<EmbeddedTemplates<'a>>,
    writer: Writer<'a>,
    ast: &'a AstCtx<'_>,
    context: FormatContext<'a, '_>,
    syntax: SyntaxOptions,
) -> Result<Writer<'a>, FormatError> {
    templates.resolve(writer.finish(), context, |formatted| {
        let prepared = prepare_document(ast, context, syntax, Some(formatted))?;
        Ok((
            prepared.writer.finish(),
            prepared.templates.expect("collecting embedded templates"),
        ))
    })
}

/// Parse source and encode an unprinted document for the SWCFMT Prettier adapter.
///
/// The binary protocol is internal and must match the JavaScript decoder version.
/// All borrowed source and document storage is released before returning.
pub fn format_to_doc_buffer(
    source: &str,
    parser_options: ParserOptions,
    options: FormatOptions,
) -> Result<Vec<u8>, FormatError> {
    let session = FormatSession::new(options.into());
    let producer = EcmaDocumentProducer::new(parser_options);
    let writer = producer.write(session.context(), source, options.into())?;
    Ok(writer.with_doc(|doc| doc.encode()))
}

/// A JS document and the template sites a host may resolve before printing.
pub struct PluginDocument<'a> {
    writer: Writer<'a>,
    templates: Option<Box<EmbeddedTemplates<'a>>>,
}

impl<'a> PluginDocument<'a> {
    pub fn has_embeds(&self) -> bool {
        self.templates
            .as_deref()
            .is_some_and(|templates| !templates.is_empty())
    }

    /// The ordinary JavaScript document, including each template's source fallback.
    pub fn into_doc(self) -> Doc<'a> {
        self.writer.finish()
    }

    /// Encode the root, template sites, and complete JS interpolation fragments together.
    pub fn encode(self) -> Result<Vec<u8>, FormatError> {
        self.encode_with_template_data(|_, _| {})
    }

    /// As in [`Self::encode`], with host data appended to each template record.
    pub fn encode_with_template_data(
        self,
        template_data: fn(TemplateRequest<'_, '_>, &mut Vec<u8>),
    ) -> Result<Vec<u8>, FormatError> {
        self.writer
            .with_doc(|doc| encode_plugin_doc(doc, self.templates.as_deref(), None, template_data))
    }
}

fn encode_plugin_doc<'a>(
    doc: Doc<'a>,
    templates: Option<&EmbeddedTemplates<'a>>,
    range_record: Option<[u8; 8]>,
    template_data: fn(TemplateRequest<'_, '_>, &mut Vec<u8>),
) -> Result<Vec<u8>, FormatError> {
    if let Some(templates) = templates
        && !templates.is_empty()
    {
        return templates.encode(doc, range_record, template_data);
    }
    doc.encode_with_label_data(range_record.as_slice())
        .map_err(|_| FormatError::unsupported("document size", None, Default::default()))
}

/// Build the same plugin document as [`EcmaDocumentProducer::produce_with_embeds`]
/// from an existing program. The AST requirements are those of [`ast_to_writer`].
pub fn ast_to_doc_with_embeds<'a>(
    ast: &'a AstCtx<'_>,
    context: FormatContext<'a, '_>,
    syntax: SyntaxOptions,
) -> Result<PluginDocument<'a>, FormatError> {
    prepare_document(ast, context, syntax, Some(&[]))
}

fn prepare_document<'a>(
    ast: &'a AstCtx<'_>,
    context: FormatContext<'a, '_>,
    syntax: SyntaxOptions,
    formatted_arguments: Option<&'a [u32]>,
) -> Result<PluginDocument<'a>, FormatError> {
    let mut formatter = program_formatter(ast, context, syntax, formatted_arguments);
    let mut writer = Writer::new(context.allocator());
    formatter.format_program(&mut writer)?;
    Ok(PluginDocument {
        writer,
        templates: formatter.embedded_templates,
    })
}

fn contains_node_kind(kinds: &[NodeKind], target: NodeKind) -> bool {
    const { assert!(size_of::<NodeKind>() == 1) };
    // SAFETY: `NodeKind` is `#[repr(u8)]`.
    let bytes = unsafe { std::slice::from_raw_parts(kinds.as_ptr().cast::<u8>(), kinds.len()) };
    memchr::memchr(target as u8, bytes).is_some()
}

fn program_formatter<'a, 'host>(
    ast: &'a AstCtx<'_>,
    context: FormatContext<'a, '_>,
    syntax: SyntaxOptions,
    formatted_arguments: Option<&'a [u32]>,
) -> Formatter<'a, 'host> {
    // SAFETY: The formatter only reads handles obtained from this AST.
    let ast = unsafe { ast.ast() };
    let templates = formatted_arguments
        .filter(|_| contains_node_kind(&ast.node_kinds().raw, NodeKind::TemplateLiteral))
        .map(EmbeddedTemplates::new);
    Formatter::for_program(
        ast,
        syntax,
        context.allocator(),
        context.print_options().line_ending,
        context.input_origin(),
        context.is_embedded(),
        templates,
    )
}

/// Produces a JavaScript plugin document with deferred embedded templates and their
/// interpolation fragments in the same SWCD buffer.
pub fn format_to_doc_buffer_with_embeds(
    source: &str,
    parser_options: ParserOptions,
    options: FormatOptions,
) -> Result<Vec<u8>, FormatError> {
    let session = FormatSession::new(options.into());
    EcmaDocumentProducer::new(parser_options)
        .produce_with_embeds(session.context(), source, options.into())?
        .encode()
}

#[cfg(test)]
mod tests {
    use super::*;
    use swc_next_ecma_ast::Lang;

    fn reprint(source: &str, options: FormatOptions) -> String {
        let parser = ParserOptions {
            lang: Lang::Ts,
            ..Default::default()
        };
        let base = FormatOptions {
            experimental_ternaries: options.experimental_ternaries,
            ..FormatOptions::prettier()
        };
        let encoded = format_to_doc_buffer(source, parser, base).unwrap();
        let direct = format_to_doc_buffer(source, parser, options).unwrap();
        assert_eq!(encoded, direct);
        let session = FormatSession::new(options.into());
        session.decode(&encoded).unwrap().print(options.into())
    }

    #[test]
    fn indentation() {
        let spaces = FormatOptions {
            line_width: 19,
            indent_width: 4.try_into().unwrap(),
            ..FormatOptions::prettier()
        };
        let tabs = FormatOptions {
            indent_style: crate::IndentStyle::Tab,
            ..spaces
        };
        let experimental = FormatOptions {
            experimental_ternaries: true,
            ..tabs
        };

        let nested = "type X = A extends B ? C extends D ? E : F : G;";
        let output = reprint(nested, spaces);
        assert!(output.contains("\n            ? E"));

        let output = reprint(nested, tabs);
        assert!(output.contains("\n\t\t\t? E"));

        let ternary = "const x = condition ? consequent : alternate;";
        let output = reprint(ternary, experimental);
        assert!(output.contains("\n\t:\talternate;"));

        let template = "const x = `\n\t${\n  call(first, second, third)\n}`;";
        let output = reprint(template, spaces);
        assert!(output.contains("\n        first,"));
    }

    fn collects_templates(producer: &EcmaDocumentProducer, source: &str) -> bool {
        let session = FormatSession::default();
        let doc = producer
            .produce_with_embeds(session.context(), source, SyntaxOptions::default())
            .unwrap();
        doc.templates.is_some()
    }

    #[test]
    fn template_collection() {
        let typescript = EcmaDocumentProducer::new(ParserOptions {
            lang: Lang::Ts,
            ..Default::default()
        });
        assert!(!collects_templates(&typescript, "// See `value`.\nrun();"));

        assert!(!collects_templates(
            &typescript,
            "type Id = `id-${number}`;"
        ));

        assert!(collects_templates(
            &typescript,
            "styled.button`color: red`;"
        ));
    }
}
