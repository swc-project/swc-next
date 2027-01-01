mod css_template;
mod graphql_template;
pub(crate) mod markdown_template;
mod markup;
mod markup_template;

use std::borrow::Cow;

use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_parser::Options as ParserOptions;
use swc_next_formatter_core::Doc;
use swc_next_formatter_css::{
    CssDocumentProducer, Dialect as CssDialect, SyntaxOptions as CssSyntaxOptions,
};
use swc_next_formatter_graphql::{GraphqlDocumentProducer, SyntaxOptions as GraphqlSyntaxOptions};
use swc_next_formatter_host::{
    DispatchOutcome, DispatchResult, EmbeddedDispatcher, FallbackReason, FormatContext, InputKind,
    TemplateDocument, TemplateQuasi, TemplateRequest, TextRequest,
};
use swc_next_formatter_js::{
    EcmaDocumentProducer, FormatError, FormatErrorKind, QuoteStyle,
    SyntaxOptions as JsSyntaxOptions,
};
use swc_next_formatter_json::{
    JsonDocumentProducer, SourceKind, SyntaxOptions as JsonSyntaxOptions,
};
use swc_next_formatter_markdown::{
    Dialect, MarkdownDocumentProducer, SyntaxOptions as MarkdownSyntaxOptions,
};
use swc_next_formatter_markup::{
    Dialect as MarkupDialect, MarkupDocumentProducer, SyntaxOptions as MarkupSyntaxOptions,
};
use swc_next_formatter_toml::{SyntaxOptions as TomlSyntaxOptions, TomlDocumentProducer};
use swc_next_formatter_yaml::{SyntaxOptions as YamlSyntaxOptions, YamlDocumentProducer};

/// Routes embedded documents and templates to native producers.
///
/// The parent identifies the embedded language. This dispatcher chooses
/// the producer and its syntax settings. Front matter and code fences of
/// the same language share options. The host preserves unsupported content.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct BuiltinFormatters {
    /// Options used when the selected producer is JavaScript or TypeScript.
    pub js: JsSyntaxOptions,
    /// Options for stylesheet fences and templates. The host selects the dialect.
    pub css: CssSyntaxOptions,
    /// Options for GraphQL templates and fenced documents.
    pub graphql: GraphqlSyntaxOptions,
    /// Options used when the selected producer is JSON or JSONC.
    pub json: JsonSyntaxOptions,
    /// Markdown and MDX share prose and quote settings. Extension overrides
    /// apply only to the configured dialect, including in nested documents.
    pub markdown: MarkdownSyntaxOptions,
    /// Markup options for embedded documents and templates.
    pub markup: MarkupSyntaxOptions,
    /// Options used for TOML fences and front matter.
    pub toml: TomlSyntaxOptions,
    /// Options used for YAML fences and front matter.
    pub yaml: YamlSyntaxOptions,
}

// The parent can preserve invalid JavaScript. Nested formatter failures
// must reach the caller even when JavaScript is itself embedded.
fn js_fallback<'a>(error: FormatError) -> DispatchResult<Doc<'a>> {
    match error.into_kind() {
        FormatErrorKind::Embedded(error) => Err(error),
        FormatErrorKind::Parse(_) | FormatErrorKind::Unsupported { .. } => {
            Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported))
        }
    }
}

impl BuiltinFormatters {
    fn js_program<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        producer: EcmaDocumentProducer,
    ) -> DispatchResult<Doc<'a>> {
        context
            .produce(&producer, source, &self.js)
            .map(DispatchOutcome::Formatted)
            .or_else(js_fallback)
    }

    fn markdown_syntax(&self, dialect: Dialect) -> MarkdownSyntaxOptions {
        let mut syntax = self.markdown;
        if syntax.dialect != dialect {
            syntax.dialect = dialect;
            syntax.extensions = None;
        }
        syntax
    }

    /// Share Markdown's quote and prose options with embedded languages.
    pub fn for_markdown(markdown: MarkdownSyntaxOptions) -> Self {
        Self {
            markdown,
            js: JsSyntaxOptions {
                quote_style: if markdown.single_quote {
                    QuoteStyle::Single
                } else {
                    QuoteStyle::Double
                },
                ..Default::default()
            },
            css: CssSyntaxOptions {
                single_quote: markdown.single_quote,
                ..Default::default()
            },
            yaml: YamlSyntaxOptions {
                single_quote: markdown.single_quote,
                prose_wrap: markdown.prose_wrap,
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

impl EmbeddedDispatcher for BuiltinFormatters {
    fn dispatch_text<'a>(
        &self,
        context: FormatContext<'a, '_>,
        request: TextRequest<'a, '_>,
    ) -> DispatchResult<Doc<'a>> {
        let unsupported = DispatchOutcome::Fallback(FallbackReason::Unsupported);
        let markup = match request.language {
            "angular" | "angular-html" => Some(MarkupDialect::Angular),
            other => MarkupDialect::from_extension(other),
        };
        if let Some(dialect) = markup {
            let options = MarkupSyntaxOptions {
                dialect,
                ..self.markup
            };
            return context
                .produce(&MarkupDocumentProducer, request.source, &options)
                .map(DispatchOutcome::Formatted);
        }
        if context.input_kind() == InputKind::Fragment {
            use swc_next_formatter_js::MdxBlock;
            let kind = match request.language {
                "mdx-jsx" => MdxBlock::Jsx,
                "mdx-esm" => MdxBlock::Esm,
                _ => return self.markup_fragment(context, request),
            };
            return swc_next_formatter_js::try_mdx_to_doc(context, request.source, self.js, kind)
                .map(|doc| doc.map_or(unsupported, DispatchOutcome::Formatted))
                .or_else(js_fallback);
        }
        // Like Prettier, match the language as written: `JS` is not `js`.
        let language = match request.language {
            "less-css" => "less",
            other => other,
        };
        if let Some(dialect) = CssDialect::from_extension(language) {
            let options = CssSyntaxOptions {
                dialect,
                ..self.css
            };
            return CssDocumentProducer.dispatch(context, request.source, options);
        }
        let (lang, source_type) = match request.language {
            "handlebars" | "hbs" => {
                let single = self.js.quote_style == QuoteStyle::Single;
                return Ok(swc_next_formatter_markup::handlebars_to_doc(
                    context,
                    request.source,
                    single,
                )
                .map_or(unsupported, DispatchOutcome::Formatted));
            }
            "graphql" | "gql" | "graphqls" => {
                return Ok(context
                    .produce(&GraphqlDocumentProducer, request.source, &self.graphql)
                    .map_or(unsupported, DispatchOutcome::Formatted));
            }
            language @ ("json" | "jsonc" | "json.stringify") => {
                let kind = match language {
                    "json" => SourceKind::Json,
                    "jsonc" => SourceKind::Jsonc,
                    _ => SourceKind::JsonStringify,
                };
                let producer = JsonDocumentProducer::new(kind);
                return Ok(context
                    .produce(&producer, request.source, &self.json)
                    .map_or(unsupported, DispatchOutcome::Formatted));
            }
            "toml" => {
                return Ok(context
                    .produce(&TomlDocumentProducer, request.source, &self.toml)
                    .map_or(unsupported, DispatchOutcome::Formatted));
            }
            "yaml" | "yml" => {
                return Ok(context
                    .produce(&YamlDocumentProducer, request.source, &self.yaml)
                    .map_or(unsupported, DispatchOutcome::Formatted));
            }
            language @ ("md" | "markdown" | "mdx") => {
                let dialect = if language == "mdx" {
                    Dialect::Mdx
                } else {
                    Dialect::Markdown
                };
                let syntax = self.markdown_syntax(dialect);
                return context
                    .produce(&MarkdownDocumentProducer, request.source, &syntax)
                    .map(DispatchOutcome::Formatted);
            }
            "js" | "javascript" | "jsx" => (Lang::Jsx, SourceType::Unambiguous),
            "mjs" => (Lang::Jsx, SourceType::Module),
            "cjs" => (Lang::Jsx, SourceType::CommonJs),
            "ts" | "typescript" | "angular-ts" => (Lang::Ts, SourceType::Unambiguous),
            "mts" => (Lang::Mts, SourceType::Module),
            "cts" => (Lang::Cts, SourceType::CommonJs),
            "tsx" => (Lang::Tsx, SourceType::Unambiguous),
            _ => return Ok(unsupported),
        };
        let producer = EcmaDocumentProducer::new(ParserOptions {
            lang,
            source_type,
            ..Default::default()
        });
        self.js_program(context, request.source, producer)
    }

    fn dispatch_template<'a>(
        &self,
        context: FormatContext<'a, '_>,
        request: TemplateRequest<'a, '_>,
    ) -> DispatchResult<TemplateDocument<'a>> {
        let result = match (request.language, request.quasis) {
            ("css", quasis) => css_template::format(context, quasis, self.css),
            ("graphql", quasis) => graphql_template::format(context, quasis, self.graphql),
            ("markdown", [quasi]) => {
                markdown_template::format(context, *quasi, self.markdown_syntax(Dialect::Markdown))
            }
            ("html" | "angular", quasis) => {
                let dialect = if request.language == "angular" {
                    MarkupDialect::Angular
                } else {
                    MarkupDialect::Html
                };
                markup_template::format(
                    context,
                    quasis,
                    MarkupSyntaxOptions {
                        dialect,
                        ..self.markup
                    },
                )
            }
            _ => Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported)),
        }?;
        // Cooked guests escape delimiters inside each string. Also check
        // joins across fragments before inserting the real substitutions.
        // Raw CSS must preserve its spelling even inside a single string.
        if let DispatchOutcome::Formatted(guest) = &result
            && (guest.doc.may_join_text(b'$', b'{')
                || request.language == "css" && guest.doc.any_text(|s| s.contains("${")))
        {
            return Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported));
        }
        Ok(result)
    }
}

fn escape_template<'a>(doc: Doc<'a>, quasis: &[TemplateQuasi<'_>]) -> Doc<'a> {
    // Cooking an escape usually shortens its quasi. Go straight to the
    // rewrite in that case. Otherwise check every layout for delimiters
    // the guest may have generated before paying for a full rewrite.
    let cooked = quasis
        .iter()
        .any(|q| q.cooked.is_some_and(|text| text.len() != q.raw.len()));
    if cooked || doc.any_text(needs_template_escape) {
        doc.map_text(escape_template_text)
    } else {
        doc
    }
}

fn needs_template_escape(source: &str) -> bool {
    source.bytes().enumerate().any(|(index, byte)| {
        matches!(byte, b'\\' | b'`' | b'\r')
            || (byte == b'$' && source[index + 1..].starts_with('{'))
    })
}

fn escape_template_text(source: &str) -> Cow<'_, str> {
    if !needs_template_escape(source) {
        return Cow::Borrowed(source);
    }
    let mut text = String::with_capacity(source.len());
    for (index, c) in source.char_indices() {
        if c == '\r' {
            text.push_str("\\r");
            continue;
        }
        if matches!(c, '\\' | '`') || (c == '$' && source[index + 1..].starts_with('{')) {
            text.push('\\');
        }
        text.push(c);
    }
    Cow::Owned(text)
}
