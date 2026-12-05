use std::{borrow::Cow, fmt, ops::Range};

use swc_next_allocator::Allocator;
use swc_next_formatter_core::{Doc, PrintOptions};

use crate::{
    DispatchOutcome, DocumentProducer, EmbeddedDispatcher, EmbeddedError, EmbeddedOptions,
    EmbeddedOutcome, EmbeddedRequest, FormatSession, InputKind, PreserveReason, RangeDocument,
    RangeDocumentProducer, TemplateDocument, TemplateRequest,
};

/// Per-input view of a formatting session and its embedded-language services.
///
/// The storage lifetime is independent of the borrowed dispatcher lifetime.
/// Copies share the arena and services, with their own layout and depth values.
/// Embedded dispatch derives a child context. Producing a document on that
/// child retains its depth.
/// Debug output displays effective configuration and depth, omitting arena and
/// dispatcher internals.
#[derive(Clone, Copy)]
pub struct FormatContext<'a, 'services> {
    session: &'a FormatSession,
    dispatcher: Option<&'services dyn EmbeddedDispatcher>,
    embedded_options: EmbeddedOptions,
    print_options: PrintOptions,
    input_kind: InputKind,
    depth: u8,
}

impl<'a, 'services> FormatContext<'a, 'services> {
    pub(crate) fn root(
        session: &'a FormatSession,
        dispatcher: Option<&'services dyn EmbeddedDispatcher>,
        embedded_options: EmbeddedOptions,
    ) -> Self {
        Self {
            session,
            dispatcher,
            embedded_options,
            print_options: session.print_options(),
            input_kind: InputKind::Document,
            depth: 0,
        }
    }

    /// Returns the shared arena. Allocations do not run destructors.
    pub fn allocator(self) -> &'a Allocator {
        self.session.allocator()
    }

    /// Returns layout options inherited by this input and its children.
    pub fn print_options(self) -> PrintOptions {
        self.print_options
    }

    /// Changes layout for this context and its descendants, retaining depth
    /// and services. Other contexts from the same session are unaffected.
    #[must_use]
    pub fn with_print_options(self, print_options: PrintOptions) -> Self {
        Self {
            print_options,
            ..self
        }
    }

    /// Returns this input's envelope. Roots are complete documents; children
    /// carry the kind requested by their parent. This does not select a parser.
    pub fn input_kind(self) -> InputKind {
        self.input_kind
    }

    /// Root inputs have depth zero; the first embedded input has depth one.
    pub fn depth(self) -> u8 {
        self.depth
    }

    /// Produces a document without resetting the current embedding context.
    pub fn produce<P: DocumentProducer + ?Sized>(
        self,
        producer: &P,
        source: &'a str,
        options: &P::Options,
    ) -> Result<Doc<'a>, P::Error> {
        producer.produce(self, source, options)
    }

    /// Produces a range in this input's existing session and embedding context.
    pub fn produce_range<P: RangeDocumentProducer + ?Sized>(
        self,
        producer: &P,
        source: &'a str,
        requested: Range<usize>,
        options: &P::Options,
    ) -> Result<Option<RangeDocument<'a>>, P::RangeError> {
        producer.produce_range(self, source, requested, options)
    }

    /// Dispatches one embedded input on a derived child context.
    ///
    /// Borrowed source remains borrowed. Owned source is copied into the arena
    /// once, allowing a producer's temporary transformed input to outlive the
    /// call. Language identifiers are only borrowed for the dispatch call.
    ///
    /// Disabled dispatch and missing dispatchers preserve the original input
    /// without invoking a provider or copying source. Providers decide which
    /// languages and inputs they support. Preservation returns no substitute
    /// Doc: the parent retains its original syntax, escaping and whitespace.
    /// Formatted Docs are not trimmed, printed or otherwise rewritten here.
    ///
    /// # Errors
    ///
    /// Returns a depth-limit error before invoking a provider beyond the budget.
    /// Provider errors propagate unchanged; they are never converted to fallback.
    pub fn embed(
        self,
        language: &str,
        source: impl Into<Cow<'a, str>>,
        input_kind: InputKind,
    ) -> Result<EmbeddedOutcome<'a>, EmbeddedError> {
        self.embed_with(language, input_kind, |arena| match source.into() {
            Cow::Borrowed(source) => source,
            Cow::Owned(source) => arena.alloc_str(&source),
        })
    }

    /// Dispatches an embedded input whose source is prepared on demand.
    ///
    /// The host calls `prepare_source` once, immediately before invoking the
    /// dispatcher. The closure can borrow session-lived text or copy temporary
    /// text into the supplied arena for use by the returned Doc.
    ///
    /// Disabled or missing dispatchers preserve the original input. The depth
    /// limit and provider errors follow the same rules as [`Self::embed`].
    pub fn embed_with(
        self,
        language: &str,
        input_kind: InputKind,
        prepare_source: impl FnOnce(&'a Allocator) -> &'a str,
    ) -> Result<EmbeddedOutcome<'a>, EmbeddedError> {
        self.dispatch(input_kind, |child, dispatcher| {
            let source = prepare_source(child.allocator());
            dispatcher.dispatch(child, EmbeddedRequest { language, source })
        })
    }

    /// Whether embedded inputs can reach a dispatcher in this context.
    pub fn embedding_enabled(self) -> bool {
        self.embedded_options.enabled && self.dispatcher.is_some()
    }

    /// Dispatches one structured template under the same depth and fallback
    /// policy as [`Self::embed`].
    pub fn embed_template(
        self,
        request: TemplateRequest<'a, '_>,
    ) -> Result<DispatchOutcome<TemplateDocument<'a>>, EmbeddedError> {
        self.dispatch(InputKind::Fragment, |child, dispatcher| {
            dispatcher.dispatch_template(child, request)
        })
    }

    fn dispatch<T>(
        self,
        input_kind: InputKind,
        run: impl FnOnce(Self, &dyn EmbeddedDispatcher) -> Result<DispatchOutcome<T>, EmbeddedError>,
    ) -> Result<DispatchOutcome<T>, EmbeddedError> {
        if !self.embedded_options.enabled {
            return Ok(DispatchOutcome::PreserveOriginal(PreserveReason::Disabled));
        }
        let Some(dispatcher) = self.dispatcher else {
            return Ok(DispatchOutcome::PreserveOriginal(
                PreserveReason::NoDispatcher,
            ));
        };
        if self.depth >= self.embedded_options.max_depth {
            return Err(EmbeddedError::depth_limit(self.embedded_options.max_depth));
        }
        run(
            Self {
                input_kind,
                depth: self.depth + 1,
                ..self
            },
            dispatcher,
        )
    }
}

impl fmt::Debug for FormatContext<'_, '_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FormatContext")
            .field("print_options", &self.print_options)
            .field("embedded_options", &self.embedded_options)
            .field("input_kind", &self.input_kind)
            .field("depth", &self.depth)
            .field("has_dispatcher", &self.dispatcher.is_some())
            .finish_non_exhaustive()
    }
}
