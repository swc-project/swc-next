//! Map the markup producer's fragment requests to native parser and Doc
//! options. Delimiters, attributes and template operators stay in markup.
use super::*;
use swc_next_ecma_parser::FragmentContext;
use swc_next_formatter_js::{ExpressionLayout, QuoteStyle, TrailingCommas};

impl BuiltinFormatters {
    pub(super) fn markup_fragment<'a>(
        &self,
        context: FormatContext<'a, '_>,
        request: TextRequest<'a, '_>,
    ) -> DispatchResult<Doc<'a>> {
        use ExpressionLayout::*;
        let unsupported = DispatchOutcome::Fallback(FallbackReason::Unsupported);
        let source = request.source;
        let (lang, layout) = match request.language {
            "css-attribute" => {
                let options = CssSyntaxOptions {
                    single_quote: true,
                    ..self.css
                };
                return Ok(CssDocumentProducer
                    .write_style_attribute(context, source, options)
                    .map_or(unsupported, |w| DispatchOutcome::Formatted(w.finish())));
            }
            "astro-frontmatter" => {
                let producer = EcmaDocumentProducer::new(ParserOptions {
                    lang: Lang::Ts,
                    source_type: SourceType::Module,
                    ..Default::default()
                })
                .with_fragment_context(FragmentContext::AsyncFunction);
                return self.js_program(context, source, producer);
            }
            "js-declaration" | "ts-declaration" => {
                let lang = if request.language == "ts-declaration" {
                    Lang::Ts
                } else {
                    Lang::Js
                };
                let producer = EcmaDocumentProducer::new(ParserOptions {
                    lang,
                    source_type: SourceType::Module,
                    ..Default::default()
                });
                let mut declaration = *self;
                declaration.js.semicolons = swc_next_formatter_js::Semicolons::AsNeeded;
                return declaration.js_program(context, source, producer);
            }
            "js-event" | "vue-js-event" | "vue-ts-event" => {
                let lang = if request.language == "vue-ts-event" {
                    Lang::Ts
                } else {
                    Lang::Js
                };
                let producer = EcmaDocumentProducer::new(ParserOptions {
                    lang,
                    source_type: SourceType::Script,
                    ..Default::default()
                })
                .with_fragment_context(FragmentContext::Function);
                let mut syntax = self.js;
                if request.language.starts_with("vue-") {
                    syntax.quote_style = QuoteStyle::Single;
                }
                return match producer
                    .handler(context, source, syntax, QuoteStyle::Single)
                    .map_err(FormatError::into_kind)
                {
                    Ok(w) => Ok(DispatchOutcome::Formatted(w.finish())),
                    Err(FormatErrorKind::Embedded(e)) => Err(e),
                    Err(_) => Ok(unsupported),
                };
            }
            "js-parameters" | "ts-parameters" | "ts-type-parameters" => {
                let producer = EcmaDocumentProducer::new(ParserOptions {
                    lang: if request.language.starts_with("ts-") {
                        Lang::Ts
                    } else {
                        Lang::Js
                    },
                    source_type: SourceType::Module,
                    ..Default::default()
                });
                let mut syntax = self.js;
                syntax.quote_style = QuoteStyle::Single;
                let doc = if request.language == "ts-type-parameters" {
                    producer.type_parameters(context, source, syntax)
                } else {
                    producer.parameters(context, source, syntax)
                };
                return Ok(doc.map_or(unsupported, DispatchOutcome::Formatted));
            }
            "js-expression" => (Lang::Js, Inline),
            "ts-expression" | "angular-expression" => (Lang::Ts, Inline),
            "angular-interpolation" => (
                Lang::Ts,
                Interpolation {
                    followed_by_brace: false,
                },
            ),
            "angular-before-brace" => (
                Lang::Ts,
                Interpolation {
                    followed_by_brace: true,
                },
            ),
            "tsx-expression" => (Lang::Tsx, Delimited),
            "ts-delimited" => (Lang::Ts, Delimited),
            "js-attribute" => (Lang::Js, Attribute),
            "js-attribute-part" => (Lang::Js, AttributePart),
            "angular-attribute" => (Lang::Ts, PipeAttribute),
            "ts-attribute" => (Lang::Ts, Attribute),
            "ts-attribute-part" | "angular-attribute-part" => (Lang::Ts, AttributePart),
            "angular-action" => (Lang::Ts, Action),
            "angular-condition" | "ts-condition" => (Lang::Ts, Condition),
            "js-condition" => (Lang::Js, Condition),
            "js-handler" => (Lang::Js, TerminatedHandler),
            "ts-handler" => (Lang::Ts, TerminatedHandler),
            _ => return Ok(unsupported),
        };
        let mut syntax = self.js;
        if matches!(
            layout,
            Attribute | PipeAttribute | AttributePart | Action | TerminatedHandler
        ) {
            syntax.quote_style = QuoteStyle::Single;
        }
        if request.language.starts_with("angular-") && syntax.trailing_commas == TrailingCommas::All
        {
            syntax.trailing_commas = TrailingCommas::Es5;
        }
        let producer = EcmaDocumentProducer::new(ParserOptions {
            lang,
            source_type: SourceType::Module,
            ..Default::default()
        });
        let doc = producer.expression_with_layout(context, source, syntax, layout);
        Ok(doc.map_or(unsupported, DispatchOutcome::Formatted))
    }
}
