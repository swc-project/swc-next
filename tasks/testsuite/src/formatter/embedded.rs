use std::{cell::OnceCell, collections::HashMap, io, sync::Mutex};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use swc_next_allocator::CloneIn;
use swc_next_ecma_ast::AstCtx;
use swc_next_formatter::js::{
    FormatErrorKind, FormatRangeError, format_ast_range_with_dispatcher,
    format_ast_with_dispatcher, format_range_with_dispatcher, format_with_dispatcher,
};
use swc_next_formatter_core::{Doc, Writer};
use swc_next_formatter_host::{
    DispatchOutcome, DispatchResult, EmbeddedDispatcher, EmbeddedError, EmbeddedOptions,
    FallbackReason, FormatContext, TemplateDocument, TemplateLayout, TemplateRequest,
};

use super::{
    FormatCase, FormatSourceError, OptionSet, options::FixtureOptions, prettier::PrettierWorker,
};
use crate::util::crate_root;

#[derive(Serialize)]
struct Request<'a> {
    source: &'a str,
    options: &'a OptionSet,
    parser: &'static str,
    filepath: &'a str,
}

#[derive(Deserialize)]
struct Guest {
    start: u32,
    parser: Option<String>,
    raw: Vec<String>,
    cooked: Vec<Option<String>>,
    document: Option<String>,
    layout: Option<Layout>,
    #[serde(default)]
    labels: Vec<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Layout {
    Ordinary,
    Hug,
    Separate,
}

#[derive(Default)]
pub(super) struct EmbedHost {
    worker: Mutex<Option<PrettierWorker>>,
}

impl EmbedHost {
    pub(super) fn format(
        &self,
        case: &FormatCase,
        source: &str,
        ast: Option<&AstCtx<'_>>,
        options: &FixtureOptions,
    ) -> Result<String, FormatSourceError> {
        let dispatcher = FixtureDispatcher {
            host: self,
            request: Request {
                source,
                options: &case.options,
                parser: if case.parser_options.lang.is_typescript() {
                    "typescript"
                } else {
                    "babel"
                },
                filepath: &case.relative_path,
            },
            guests: OnceCell::new(),
        };
        let policy = EmbeddedOptions {
            enabled: options.embeds,
            ..Default::default()
        };
        super::range::format_selection(
            source,
            case.range.clone(),
            || match ast {
                Some(ast) => format_ast_with_dispatcher(ast, options.js, &dispatcher, policy),
                None => format_with_dispatcher(
                    source,
                    case.parser_options,
                    options.js,
                    &dispatcher,
                    policy,
                ),
            },
            |range| match ast {
                Some(ast) => {
                    format_ast_range_with_dispatcher(ast, range, options.js, &dispatcher, policy)
                }
                None => format_range_with_dispatcher(
                    source,
                    range,
                    case.parser_options,
                    options.js,
                    &dispatcher,
                    policy,
                ),
            },
        )
        .map_err(|error| match error {
            FormatRangeError::Format(error)
                if matches!(error.kind(), FormatErrorKind::Embedded(_)) =>
            {
                FormatSourceError::Harness(error.to_string())
            }
            other => FormatSourceError::Formatter(other),
        })
    }

    fn collect(&self, request: &Request<'_>) -> Result<HashMap<u32, Guest>, String> {
        let bytes = serde_json::to_vec(request).map_err(|e| e.to_string())?;
        let mut slot = self.worker.lock().map_err(|e| e.to_string())?;
        let worker = match &mut *slot {
            Some(worker) => worker,
            None => slot.insert(PrettierWorker::start(
                &crate_root().join("scripts/prettier-js-embeds.mjs"),
            )?),
        };
        let guests: Vec<Guest> = worker.request(&bytes)?;
        Ok(guests
            .into_iter()
            .map(|guest| (guest.start, guest))
            .collect())
    }

    pub(super) fn finish(self) -> Result<(), String> {
        if let Some(worker) = self.worker.into_inner().map_err(|e| e.to_string())? {
            worker.finish()?;
        }
        Ok(())
    }
}

struct FixtureDispatcher<'a> {
    host: &'a EmbedHost,
    request: Request<'a>,
    guests: OnceCell<Result<HashMap<u32, Guest>, String>>,
}

impl EmbeddedDispatcher for FixtureDispatcher<'_> {
    fn dispatch_template<'a>(
        &self,
        context: FormatContext<'a, '_>,
        request: TemplateRequest<'a, '_>,
    ) -> DispatchResult<TemplateDocument<'a>> {
        let guests = self
            .guests
            .get_or_init(|| self.host.collect(&self.request))
            .as_ref()
            .map_err(|e| EmbeddedError::new(io::Error::other(e.clone())))?;
        let Some(guest) = guests.get(&request.start) else {
            return Err(EmbeddedError::new(io::Error::other(format!(
                "missing Prettier template at byte {}",
                request.start
            ))));
        };
        let expected_parser = match request.language {
            "css" => "scss",
            language => language,
        };
        if guest
            .parser
            .as_deref()
            .is_some_and(|parser| parser != expected_parser)
            || guest
                .raw
                .iter()
                .map(String::as_str)
                .ne(request.quasis.iter().map(|q| q.raw))
            || guest
                .cooked
                .iter()
                .map(|s| s.as_deref())
                .ne(request.quasis.iter().map(|q| q.cooked))
        {
            return Err(EmbeddedError::new(io::Error::other(format!(
                "template inputs differ at byte {}",
                request.start
            ))));
        }
        let (Some(encoded), Some(layout)) = (&guest.document, &guest.layout) else {
            return Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported));
        };
        let bytes = STANDARD.decode(encoded).map_err(EmbeddedError::new)?;
        let arena = context.allocator();
        let mut doc =
            Doc::decode(arena, bytes.as_slice().clone_in(arena)).map_err(EmbeddedError::new)?;
        if !guest.labels.is_empty() {
            // The wire format gives each opaque JS label its own ID. Translate
            // these transport IDs to the guest's source interpolation indices.
            let mut writer = Writer::new(arena);
            let root = writer.import_doc(&doc);
            let replacements: Vec<_> = guest
                .labels
                .iter()
                .map(|&index| Some(writer.interpolation_slot(index)))
                .collect();
            writer.write_fragment(writer.resolve_labels(root, &replacements));
            doc = writer.finish();
        }
        let layout = match layout {
            Layout::Ordinary => TemplateLayout::Ordinary,
            Layout::Hug => TemplateLayout::Hug,
            Layout::Separate => TemplateLayout::Separate,
        };
        Ok(DispatchOutcome::Formatted(TemplateDocument { doc, layout }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::options::format_options;

    fn format(host: &EmbedHost, source: &str, width: u16) -> String {
        let options = OptionSet::from([("printWidth".to_owned(), width.into())]);
        let guest = FixtureDispatcher {
            host,
            request: Request {
                source,
                options: &options,
                parser: "babel",
                filepath: "input.js",
            },
            guests: OnceCell::new(),
        };
        let options = format_options(&options, source).unwrap();
        format_with_dispatcher(
            source,
            Default::default(),
            options.js,
            &guest,
            Default::default(),
        )
        .unwrap()
    }

    #[test]
    #[ignore = "requires the pinned Prettier fixtures and npm dependencies"]
    fn template_layout() {
        let host = EmbedHost::default();

        let source = "const Button=styled.button`color:${({theme})=>theme.primary};padding:8px;`";
        let output = format(&host, source, 80);
        assert_eq!(
            output,
            "const Button = styled.button`\n  color: ${({ theme }) => theme.primary};\n  padding: 8px;\n`;\n"
        );

        let gradient = "css`background: linear-gradient(${color}, blue);`";
        let output = format(&host, gradient, 46);
        assert_eq!(
            output,
            "css`\n  background: linear-gradient(${color}, blue);\n`;\n"
        );

        let output = format(&host, gradient, 45);
        assert_eq!(
            output,
            "css`\n  background: linear-gradient(\n    ${color},\n    blue\n  );\n`;\n"
        );

        let source = "const x = a.d(css`color:red`).e(css`margin:0`);";
        let output = format(&host, source, 80);
        assert_eq!(
            output,
            "const x = a\n  .d(css`\n    color: red;\n  `)\n  .e(css`\n    margin: 0;\n  `);\n"
        );
        assert_eq!(format(&host, &output, 80), output);

        let source = "css`background: linear-gradient(${theme.color}, blue);`";
        let output = format(&host, source, 46);
        assert_eq!(
            output,
            "css`\n  background: linear-gradient(\n    ${theme.color},\n    blue\n  );\n`;\n"
        );

        let source = "css`color:${choose(css`a{b:c}`)};`";
        let output = format(&host, source, 80);
        assert_eq!(
            output,
            "css`\n  color: ${choose(css`\n    a {\n      b: c;\n    }\n  `)};\n`;\n"
        );

        let source = "css`--x:\"@prettier-placeholder-0-id\"; width:${a+b}px;`";
        let output = format(&host, source, 80);
        assert_eq!(
            output,
            "css`--x:\"@prettier-placeholder-0-id\"; width:${a + b}px;`;\n"
        );

        host.finish().unwrap();
    }
}
