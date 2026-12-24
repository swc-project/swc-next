use std::{borrow::Cow, fmt, range::Range};

use swc_next_allocator::Allocator;
use swc_next_formatter_core::{Doc, PrintOptions};

use crate::{
    DispatchOutcome, DispatchResult, DocumentProducer, EmbeddedDispatcher, EmbeddedError,
    EmbeddedOptions, FallbackReason, FormatSession, InputKind, InputOrigin, RangeDocument,
    RangeDocumentProducer, TemplateDocument, TemplateRequest, TextRequest,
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
    input_origin: InputOrigin,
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
            input_origin: InputOrigin::Unspecified,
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

    /// Returns the origin of this input only. Each child receives its own origin.
    pub fn input_origin(self) -> InputOrigin {
        self.input_origin
    }

    /// Supplies the origin when the enclosing document is handled by another host.
    #[must_use]
    pub fn with_input_origin(self, input_origin: InputOrigin) -> Self {
        Self {
            input_origin,
            ..self
        }
    }

    /// Root inputs have depth zero; the first embedded input has depth one.
    pub fn depth(self) -> u8 {
        self.depth
    }

    /// Whether an enclosing document owns the layout around this input.
    /// An embedded input can still be a complete document in its own grammar.
    pub fn is_embedded(self) -> bool {
        self.depth != 0
    }

    /// Whether embedded inputs can reach a dispatcher in this context.
    pub fn embedding_enabled(self) -> bool {
        self.embedded_options.enabled && self.dispatcher.is_some()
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
        requested: impl Into<Range<u32>>,
        options: &P::Options,
    ) -> Result<Option<RangeDocument<'a>>, P::RangeError> {
        producer.produce_range(self, source, requested.into(), options)
    }

    /// Dispatches one embedded input on a derived child context.
    ///
    /// Borrowed source remains borrowed. Owned source is copied into the arena
    /// once, allowing a producer's temporary transformed input to outlive the
    /// call. Language identifiers are only borrowed for the dispatch call.
    ///
    /// Disabled dispatch and missing dispatchers select the parent's fallback
    /// before copying source. A provider can also request that fallback.
    /// The parent composes the returned body and supplies its surrounding line breaks.
    ///
    /// # Errors
    ///
    /// Returns a depth-limit error before invoking a provider beyond the budget.
    /// Provider errors propagate unchanged; they are never converted to fallback.
    pub fn embed_text(
        self,
        language: &str,
        input_kind: InputKind,
        source: impl Into<Cow<'a, str>>,
    ) -> DispatchResult<Doc<'a>> {
        self.embed_text_with(language, input_kind, text_source(source))
    }

    /// Dispatches the contents of a code fence as a complete document.
    pub fn embed_code_fence(
        self,
        language: &str,
        source: impl Into<Cow<'a, str>>,
    ) -> DispatchResult<Doc<'a>> {
        self.dispatch_text(
            language,
            InputKind::Document,
            InputOrigin::CodeFence,
            text_source(source),
        )
    }

    /// Dispatches an embedded input whose source is prepared on demand.
    ///
    /// The host calls `prepare_source` once, immediately before invoking the
    /// dispatcher. The closure can borrow session-lived text or copy temporary
    /// text into the supplied arena for use by the returned Doc.
    ///
    /// Disabled or missing dispatchers select the parent's fallback. The depth
    /// limit and provider errors follow the same rules as [`Self::embed_text`].
    pub fn embed_text_with(
        self,
        language: &str,
        input_kind: InputKind,
        prepare_source: impl FnOnce(&'a Allocator) -> &'a str,
    ) -> DispatchResult<Doc<'a>> {
        self.dispatch_text(
            language,
            input_kind,
            InputOrigin::Unspecified,
            prepare_source,
        )
    }

    fn dispatch_text(
        self,
        language: &str,
        input_kind: InputKind,
        input_origin: InputOrigin,
        prepare_source: impl FnOnce(&'a Allocator) -> &'a str,
    ) -> DispatchResult<Doc<'a>> {
        self.dispatch(input_kind, input_origin, |child, dispatcher| {
            let source = prepare_source(child.allocator());
            dispatcher.dispatch_text(child, TextRequest { language, source })
        })
    }

    /// Dispatches one structured template under the same depth and fallback
    /// policy as [`Self::embed_text`].
    pub fn embed_template(
        self,
        request: TemplateRequest<'a, '_>,
    ) -> DispatchResult<TemplateDocument<'a>> {
        self.dispatch(
            InputKind::Fragment,
            InputOrigin::Unspecified,
            |child, dispatcher| dispatcher.dispatch_template(child, request),
        )
    }

    fn dispatch<T>(
        self,
        input_kind: InputKind,
        input_origin: InputOrigin,
        run: impl FnOnce(Self, &dyn EmbeddedDispatcher) -> DispatchResult<T>,
    ) -> DispatchResult<T> {
        if !self.embedded_options.enabled {
            return Ok(DispatchOutcome::Fallback(FallbackReason::Disabled));
        }
        let Some(dispatcher) = self.dispatcher else {
            return Ok(DispatchOutcome::Fallback(FallbackReason::NoDispatcher));
        };
        if self.depth >= self.embedded_options.max_depth {
            return Err(EmbeddedError::depth_limit(self.embedded_options.max_depth));
        }
        run(
            Self {
                input_kind,
                input_origin,
                depth: self.depth + 1,
                ..self
            },
            dispatcher,
        )
    }
}

fn text_source<'a>(source: impl Into<Cow<'a, str>>) -> impl FnOnce(&'a Allocator) -> &'a str {
    move |arena| match source.into() {
        Cow::Borrowed(source) => source,
        Cow::Owned(source) => arena.alloc_str(&source),
    }
}

impl fmt::Debug for FormatContext<'_, '_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FormatContext")
            .field("print_options", &self.print_options)
            .field("embedded_options", &self.embedded_options)
            .field("input_kind", &self.input_kind)
            .field("input_origin", &self.input_origin)
            .field("depth", &self.depth)
            .field("has_dispatcher", &self.dispatcher.is_some())
            .finish_non_exhaustive()
    }
}
