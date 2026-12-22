use std::{cell::RefCell, convert::Infallible, error::Error, io};

use swc_next_formatter_core::{Doc, LineEnding, PrintOptions, Writer};

use crate::{
    DispatchOutcome, DispatchResult, DocumentProducer, EmbeddedDispatcher, EmbeddedError,
    EmbeddedErrorKind, EmbeddedOptions, FallbackReason, FormatContext, FormatSession, InputKind,
    InputOrigin, TemplateQuasi, TemplateRequest, TextRequest,
};

struct TextProducer;

impl DocumentProducer for TextProducer {
    type Options = ();
    type Error = Infallible;

    fn produce<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        (): &(),
    ) -> Result<Doc<'a>, Self::Error> {
        let mut writer = Writer::new(context.allocator());
        writer.literal_text(source);
        Ok(writer.finish())
    }
}

struct ParentProducer;

struct ParentOptions {
    language: &'static str,
    input_kind: InputKind,
}

const TEXT: ParentOptions = ParentOptions {
    language: "text",
    input_kind: InputKind::Fragment,
};

impl DocumentProducer for ParentProducer {
    type Options = ParentOptions;
    type Error = EmbeddedError;

    fn produce<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: &ParentOptions,
    ) -> Result<Doc<'a>, Self::Error> {
        let outcome = context.embed_text(options.language, options.input_kind, source)?;
        let mut writer = Writer::new(context.allocator());
        writer.text("[");
        match outcome {
            DispatchOutcome::Formatted(document) => writer.write_doc(&document),
            DispatchOutcome::Fallback(_) => writer.literal_text(source),
        }
        writer.text("]");
        Ok(writer.finish())
    }
}

#[derive(Debug, PartialEq)]
struct Call {
    language: String,
    depth: u8,
    input_kind: InputKind,
    origin: InputOrigin,
    layout: PrintOptions,
}

#[derive(Default)]
struct Dispatcher {
    calls: RefCell<Vec<Call>>,
}

impl EmbeddedDispatcher for Dispatcher {
    fn dispatch_text<'a>(
        &self,
        context: FormatContext<'a, '_>,
        request: TextRequest<'a, '_>,
    ) -> DispatchResult<Doc<'a>> {
        self.calls.borrow_mut().push(Call {
            language: request.language.to_owned(),
            depth: context.depth(),
            input_kind: context.input_kind(),
            origin: context.input_origin(),
            layout: context.print_options(),
        });
        match request.language {
            "text" => {
                let document = context.produce(&TextProducer, request.source, &()).unwrap();
                Ok(DispatchOutcome::Formatted(document))
            }
            "empty" => {
                let document = context.produce(&TextProducer, "", &()).unwrap();
                Ok(DispatchOutcome::Formatted(document))
            }
            "nested" => {
                let document = context.produce(&ParentProducer, request.source, &TEXT)?;
                Ok(DispatchOutcome::Formatted(document))
            }
            "recursive" => context.embed_text("recursive", InputKind::Document, request.source),
            "nested-error" => context.embed_text("error", InputKind::Fragment, request.source),
            "error" => Err(EmbeddedError::new(io::Error::from(
                io::ErrorKind::BrokenPipe,
            ))),
            "boxed-error" => {
                let result: Result<Doc<'a>, Box<dyn Error + Send + Sync>> =
                    Err(Box::new(io::Error::from(io::ErrorKind::PermissionDenied)));
                Ok(DispatchOutcome::Formatted(result?))
            }
            _ => Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported)),
        }
    }
}

fn parent<'a>(
    context: FormatContext<'a, '_>,
    source: &'a str,
    options: &ParentOptions,
) -> Result<Doc<'a>, EmbeddedError> {
    context.produce(&ParentProducer, source, options)
}

fn formatted(outcome: DispatchOutcome<Doc<'_>>) -> Doc<'_> {
    match outcome {
        DispatchOutcome::Formatted(document) => document,
        DispatchOutcome::Fallback(_) => panic!("expected a formatted document"),
    }
}

fn io_source(error: &EmbeddedError) -> &io::Error {
    error.source().unwrap().downcast_ref::<io::Error>().unwrap()
}

#[test]
fn session_documents() {
    let options = PrintOptions {
        line_ending: LineEnding::CrLf,
        ..PrintOptions::default()
    };
    let session = FormatSession::new(options);
    let source = String::from("first\nλ");
    let produced = session.produce(&TextProducer, &source, &()).unwrap();
    let buffer = produced.encode();
    let decoded = session.decode(&buffer).unwrap();
    let tail = session.produce(&TextProducer, "last", &()).unwrap();
    let mut writer = Writer::new(session.allocator());
    writer.write_doc(&decoded);
    writer.hard_line();
    writer.write_doc(&tail);
    assert_eq!(
        writer.finish().print(session.print_options()),
        "first\r\nλ\r\nlast"
    );

    assert!(session.decode(b"invalid").is_err());
    let next = session.produce(&TextProducer, "next", &()).unwrap();
    assert_eq!(next.print(session.print_options()), "next");
}

#[test]
fn embedded_dispatch() {
    let session = FormatSession::default();
    let dispatcher = Dispatcher::default();
    let context = session.context_with_dispatcher(&dispatcher, EmbeddedOptions::default());
    let layout = context.print_options();
    assert_eq!(context.depth(), 0);
    assert_eq!(context.input_kind(), InputKind::Document);
    assert_eq!(context.input_origin(), InputOrigin::Unspecified);

    let document = parent(context, "λ", &TEXT).unwrap();
    assert_eq!(document.print(layout), "[λ]");
    assert_eq!(
        *dispatcher.calls.borrow(),
        [Call {
            language: "text".into(),
            depth: 1,
            input_kind: InputKind::Fragment,
            origin: InputOrigin::Unspecified,
            layout,
        }]
    );

    let document = parent(context, "\u{feff}λ", &TEXT).unwrap();
    assert_eq!(document.print(layout), "[\u{feff}λ]");

    dispatcher.calls.borrow_mut().clear();
    let document = formatted(context.embed_code_fence("nested", "λ").unwrap());
    assert_eq!(document.print(layout), "[λ]");
    assert_eq!(
        *dispatcher.calls.borrow(),
        [
            Call {
                language: "nested".into(),
                depth: 1,
                input_kind: InputKind::Document,
                origin: InputOrigin::CodeFence,
                layout
            },
            Call {
                language: "text".into(),
                depth: 2,
                input_kind: InputKind::Fragment,
                origin: InputOrigin::Unspecified,
                layout
            },
        ]
    );
}

#[test]
fn embedded_fallbacks() {
    let session = FormatSession::default();
    let missing = session
        .context()
        .embed_text_with("text", InputKind::Fragment, |_| unreachable!())
        .unwrap();
    assert!(matches!(
        missing,
        DispatchOutcome::Fallback(FallbackReason::NoDispatcher)
    ));

    let original = session.produce(&ParentProducer, "  raw  ", &TEXT).unwrap();
    assert_eq!(original.print(session.print_options()), "[  raw  ]");

    let dispatcher = Dispatcher::default();
    let disabled = EmbeddedOptions {
        enabled: false,
        max_depth: 0,
    };
    let context = session.context_with_dispatcher(&dispatcher, disabled);
    let result = context
        .embed_text_with("text", InputKind::Fragment, |_| unreachable!())
        .unwrap();
    assert!(matches!(
        result,
        DispatchOutcome::Fallback(FallbackReason::Disabled)
    ));
    assert!(dispatcher.calls.borrow().is_empty());

    let context = session.context_with_dispatcher(&dispatcher, EmbeddedOptions::default());
    let result = context
        .embed_text("unknown", InputKind::Document, "raw")
        .unwrap();
    assert!(matches!(
        result,
        DispatchOutcome::Fallback(FallbackReason::Unsupported)
    ));

    let unsupported = ParentOptions {
        language: "unknown",
        input_kind: InputKind::Fragment,
    };
    let original = parent(context, "\u{feff} raw  ", &unsupported).unwrap();
    assert_eq!(original.print(context.print_options()), "[\u{feff} raw  ]");

    let empty = ParentOptions {
        language: "empty",
        input_kind: InputKind::Fragment,
    };
    let document = parent(context, "raw", &empty).unwrap();
    assert_eq!(document.print(context.print_options()), "[]");
}

#[test]
fn embedded_errors() {
    let session = FormatSession::default();
    let dispatcher = Dispatcher::default();
    let context = session.context_with_dispatcher(&dispatcher, EmbeddedOptions::default());
    let failure = ParentOptions {
        language: "nested-error",
        input_kind: InputKind::Fragment,
    };
    let error = parent(context, "raw", &failure).err().unwrap();
    assert_eq!(error.kind(), EmbeddedErrorKind::Provider);
    assert_eq!(io_source(&error).kind(), io::ErrorKind::BrokenPipe);

    let boxed_failure = ParentOptions {
        language: "boxed-error",
        input_kind: InputKind::Fragment,
    };
    let error = parent(context, "raw", &boxed_failure).err().unwrap();
    assert_eq!(error.kind(), EmbeddedErrorKind::Provider);
    assert_eq!(io_source(&error).kind(), io::ErrorKind::PermissionDenied);

    dispatcher.calls.borrow_mut().clear();
    let limited = EmbeddedOptions {
        max_depth: 2,
        ..EmbeddedOptions::default()
    };
    let context = session.context_with_dispatcher(&dispatcher, limited);
    let error = context
        .embed_text("recursive", InputKind::Document, "raw")
        .unwrap_err();
    assert_eq!(error.kind(), EmbeddedErrorKind::DepthLimit { max_depth: 2 });
    assert!(error.source().is_none());
    assert_eq!(
        dispatcher
            .calls
            .borrow()
            .iter()
            .map(|call| call.depth)
            .collect::<Vec<_>>(),
        [1, 2]
    );

    let document = parent(context, "next", &TEXT).unwrap();
    assert_eq!(document.print(context.print_options()), "[next]");
    assert_eq!(dispatcher.calls.borrow().last().unwrap().depth, 1);

    dispatcher.calls.borrow_mut().clear();
    let disabled_budget = EmbeddedOptions {
        max_depth: 0,
        ..EmbeddedOptions::default()
    };
    let context = session.context_with_dispatcher(&dispatcher, disabled_budget);
    let error = context
        .embed_text_with("text", InputKind::Fragment, |_| unreachable!())
        .unwrap_err();
    assert_eq!(error.kind(), EmbeddedErrorKind::DepthLimit { max_depth: 0 });
    assert!(dispatcher.calls.borrow().is_empty());
}

#[test]
fn provider_errors() {
    let source = io::Error::from(io::ErrorKind::BrokenPipe);
    let error = EmbeddedError::new(source);
    assert_eq!(error.kind(), EmbeddedErrorKind::Provider);
    assert_eq!(io_source(&error).kind(), io::ErrorKind::BrokenPipe);

    let source = Box::new(io::Error::from(io::ErrorKind::PermissionDenied));
    let source: Box<dyn Error + Send + Sync> = source;
    let error = EmbeddedError::from(source);
    assert_eq!(error.kind(), EmbeddedErrorKind::Provider);
    assert_eq!(io_source(&error).kind(), io::ErrorKind::PermissionDenied);
}

#[test]
fn debug_output() {
    let session = FormatSession::default();
    let dispatcher = Dispatcher::default();
    let context = session.context_with_dispatcher(&dispatcher, EmbeddedOptions::default());
    let source = "private_source_marker";
    let request = TextRequest {
        language: "text",
        source,
    };

    let _output = format!("{context:?}");
    assert!(dispatcher.calls.borrow().is_empty());

    let output = format!("{request:?}");
    assert!(!output.contains(source));

    let end = source.len() as u32 + 1;
    let quasi = TemplateQuasi {
        start: 1,
        end,
        raw: source,
        cooked: Some(source),
    };
    let request = TemplateRequest {
        language: "text",
        start: 0,
        end: end + 1,
        quasis: &[quasi],
    };
    let output = format!("{request:?}");
    assert!(!output.contains(source));

    let document = context.produce(&TextProducer, source, &()).unwrap();
    let outcome = DispatchOutcome::Formatted(document);
    let output = format!("{outcome:?}");
    assert!(!output.contains(source));
    assert_eq!(formatted(outcome).print(context.print_options()), source);
}

#[test]
fn embedded_storage() {
    let session = FormatSession::default();
    let (owned, prepared) = {
        let dispatcher = Dispatcher::default();
        let language = String::from("text");
        let context = session.context_with_dispatcher(&dispatcher, EmbeddedOptions::default());
        let source = String::from("temporary λ");
        let prepared = context
            .embed_text_with(&language, InputKind::Fragment, |arena| {
                arena.alloc_str(&source)
            })
            .unwrap();
        let owned = context
            .embed_text(&language, InputKind::Fragment, source)
            .unwrap();
        (formatted(owned), formatted(prepared))
    };
    assert_eq!(owned.print(session.print_options()), "temporary λ");
    assert_eq!(prepared.print(session.print_options()), "temporary λ");
}

#[test]
fn embedded_layout() {
    let session = FormatSession::default();
    let dispatcher = Dispatcher::default();
    let context = session.context_with_dispatcher(&dispatcher, EmbeddedOptions::default());
    let layout = PrintOptions {
        line_width: 20,
        line_ending: LineEnding::CrLf,
        ..context.print_options()
    };
    let nested = ParentOptions {
        language: "nested",
        input_kind: InputKind::Document,
    };
    let child = context.with_print_options(layout);
    let document = parent(child, "a\nb", &nested).unwrap();
    assert_eq!(document.print(layout), "[[a\r\nb]]");
    assert_eq!(dispatcher.calls.borrow()[0].layout, layout);
    assert_eq!(dispatcher.calls.borrow()[1].layout, layout);

    let document = parent(context, "a\nb", &TEXT).unwrap();
    assert_eq!(document.print(context.print_options()), "[a\nb]");
    assert_eq!(
        dispatcher.calls.borrow().last().unwrap().layout,
        session.print_options()
    );
}
