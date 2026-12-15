mod markdown_template;

use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_parser::Options as ParserOptions;
use swc_next_formatter_core::Doc;
use swc_next_formatter_host::{
    DispatchOutcome, DispatchResult, EmbeddedDispatcher, FallbackReason, FormatContext, InputKind,
    TemplateDocument, TemplateRequest, TextRequest,
};
use swc_next_formatter_js::{
    EcmaDocumentProducer, FormatError, FormatErrorKind, SyntaxOptions as JsSyntaxOptions,
};
use swc_next_formatter_json::{
    JsonDocumentProducer, SourceKind, SyntaxOptions as JsonSyntaxOptions,
};
use swc_next_formatter_markdown::{
    MarkdownDocumentProducer, SyntaxOptions as MarkdownSyntaxOptions,
};

/// Routes embedded documents to the native formatters and supplies their syntax options.
#[derive(Clone, Copy, Debug, Default)]
pub struct BuiltinFormatters {
    /// Options used when the selected producer is JavaScript or TypeScript.
    pub js: JsSyntaxOptions,
    /// Options used when the selected producer is JSON or JSONC.
    pub json: JsonSyntaxOptions,
    /// Options used when the selected producer is Markdown.
    pub markdown: MarkdownSyntaxOptions,
}

impl EmbeddedDispatcher for BuiltinFormatters {
    fn dispatch_text<'a>(
        &self,
        context: FormatContext<'a, '_>,
        request: TextRequest<'a, '_>,
    ) -> DispatchResult<Doc<'a>> {
        let unsupported = DispatchOutcome::Fallback(FallbackReason::Unsupported);
        if context.input_kind() != InputKind::Document {
            return Ok(unsupported);
        }
        let (lang, source_type) = match request.language.to_ascii_lowercase().as_str() {
            language @ ("json" | "jsonc" | "json-stringify") => {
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
            "md" | "markdown" => {
                return context
                    .produce(&MarkdownDocumentProducer, request.source, &self.markdown)
                    .map(DispatchOutcome::Formatted);
            }
            "js" | "javascript" | "jsx" => (Lang::Jsx, SourceType::Unambiguous),
            "mjs" => (Lang::Jsx, SourceType::Module),
            "cjs" => (Lang::Jsx, SourceType::CommonJs),
            "ts" | "typescript" | "angular-ts" => (Lang::Ts, SourceType::Unambiguous),
            "mts" => (Lang::Ts, SourceType::Module),
            "cts" => (Lang::Ts, SourceType::CommonJs),
            "tsx" => (Lang::Tsx, SourceType::Unambiguous),
            _ => return Ok(unsupported),
        };
        let producer = EcmaDocumentProducer::new(ParserOptions {
            lang,
            source_type,
            ..Default::default()
        });
        match context
            .produce(&producer, request.source, &self.js)
            .map_err(FormatError::into_kind)
        {
            Ok(doc) => Ok(DispatchOutcome::Formatted(doc)),
            Err(FormatErrorKind::Embedded(error)) => Err(error),
            Err(_) => Ok(unsupported),
        }
    }

    fn dispatch_template<'a>(
        &self,
        context: FormatContext<'a, '_>,
        request: TemplateRequest<'a, '_>,
    ) -> DispatchResult<TemplateDocument<'a>> {
        match (request.language, request.quasis) {
            ("markdown", [quasi]) => markdown_template::format(context, *quasi, self.markdown),
            _ => Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported)),
        }
    }
}
