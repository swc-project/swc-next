use std::{error::Error, fmt};

use swc_next_formatter_core::{Doc, Writer};

use crate::FormatContext;

/// The envelope a parent asks a child producer to format.
///
/// The dispatcher selects the parser. The root source owns its leading BOM.
/// For text embedding, the parent supplies the surrounding syntax. A structured
/// [`TemplateDocument`] supplies its delimiters, and the parent supplies the
/// interpolations.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub enum InputKind {
    /// A complete language document, such as the contents of a code fence.
    Document,
    /// Content within another language's syntax, such as a template body.
    Fragment,
}

/// Where the current input came from, independently of its grammar.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub enum InputOrigin {
    /// No surrounding syntax needs to be communicated to the producer.
    Unspecified,
    /// A code fence contains a complete document in the guest language.
    CodeFence,
}

/// Policy inherited by all embedded calls in one root context.
#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub struct EmbeddedOptions {
    /// Whether a configured dispatcher may be invoked.
    pub enabled: bool,
    /// Maximum nested dispatch depth, excluding the root producer.
    /// Zero rejects the first enabled dispatch; siblings do not share a counter.
    pub max_depth: u8,
}

impl Default for EmbeddedOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            max_depth: 8,
        }
    }
}

/// Source text for an embedded document or fragment, with its language identifier.
///
/// Source is valid for the session borrow; the language identifier need only
/// survive this call. The child context carries the requested [`InputKind`].
/// Debug output includes the language and source byte length, omitting source text.
#[derive(Clone, Copy)]
pub struct TextRequest<'a, 'request> {
    /// Opaque to the host. The application maps names and aliases to producers.
    pub language: &'request str,
    pub source: &'a str,
}

impl fmt::Debug for TextRequest<'_, '_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TextRequest")
            .field("language", &self.language)
            .field("source_len", &self.source.len())
            .finish_non_exhaustive()
    }
}

/// Why the parent uses its ordinary layout for an embedded input.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FallbackReason {
    /// Embedded formatting is disabled for this operation.
    Disabled,
    /// The application did not install an embedded-language dispatcher.
    NoDispatcher,
    /// The provider declines the language, envelope or input. This includes
    /// child parse failures when the provider requests fallback.
    Unsupported,
}

/// The outcome of an embedded formatting request.
/// Debug output reports the choice without traversing documents.
pub enum DispatchOutcome<T> {
    /// Use the provider's output, including an empty document.
    Formatted(T),
    /// Use the layout the parent would produce for this site with embedding disabled.
    Fallback(FallbackReason),
}

/// A dispatch decision, or an operational failure from the host or provider.
pub type DispatchResult<T> = Result<DispatchOutcome<T>, EmbeddedError>;

/// Separate a guest from its opening and closing lines. The host supplies
/// both delimiters. The last line of the body can end in significant spaces.
pub fn write_fenced_body<'a>(writer: &mut Writer<'a>, body: Doc<'a>) {
    writer.hard_line();
    if !body.is_empty() {
        writer.write_doc(&body.normalize_literal_lines());
        writer.literal_line_with_indent();
    }
}

impl<T> fmt::Debug for DispatchOutcome<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Formatted(_) => formatter.debug_tuple("Formatted").finish_non_exhaustive(),
            Self::Fallback(reason) => formatter.debug_tuple("Fallback").field(reason).finish(),
        }
    }
}

/// One literal segment between interpolations. Offsets are UTF-8 byte positions
/// in the parent source. Raw line endings are normalized to LF.
#[derive(Clone, Copy, Debug)]
pub struct TemplateQuasi<'a> {
    pub start: u32,
    pub end: u32,
    pub raw: &'a str,
    /// Escape-decoded text when it can be represented as UTF-8.
    pub cooked: Option<&'a str>,
}

/// A recognized template and its literal segments. The parent owns every expression
/// between adjacent quasis. The UTF-8 byte range `start..end` includes the backticks
/// and is relative to the current JavaScript input.
/// Debug output includes the language, byte range and number of quasis.
#[derive(Clone, Copy)]
pub struct TemplateRequest<'a, 'request> {
    /// Language selected by the parent, such as `css` or `angular`. The dispatcher
    /// maps it to the guest formatter's parser.
    pub language: &'request str,
    pub start: u32,
    pub end: u32,
    pub quasis: &'request [TemplateQuasi<'a>],
}

impl fmt::Debug for TemplateRequest<'_, '_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TemplateRequest")
            .field("language", &self.language)
            .field("range", &(self.start..self.end))
            .field("quasi_count", &self.quasis.len())
            .finish_non_exhaustive()
    }
}

/// How a successful template participates in an enclosing call or arrow.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TemplateLayout {
    /// Keep the ordinary JavaScript parent layout, as for an empty template.
    Ordinary,
    /// Keep the template against the enclosing call or arrow when possible.
    Hug,
    /// Use the separate argument or arrow-body layout when available.
    Separate,
}

/// A complete, unprinted template including its delimiters. Use
/// [`Writer::interpolation_slot`](swc_next_formatter_core::Writer::interpolation_slot)
/// for each interpolation. Every layout must contain each slot once, in source order.
pub struct TemplateDocument<'a> {
    pub doc: Doc<'a>,
    pub layout: TemplateLayout,
}

/// Application-provided routing between language producers.
///
/// The parent identifies the embedded language. The dispatcher resolves
/// aliases and selects a parser and syntax options. Implement either path
/// or both. The default methods decline the request.
///
/// | Parent calls | Dispatcher receives | Formatted result |
/// | --- | --- | --- |
/// | [`FormatContext::embed_text`] | [`Self::dispatch_text`] with a [`TextRequest`] | [`Doc`] for the body |
/// | [`FormatContext::embed_template`] | [`Self::dispatch_template`] with a [`TemplateRequest`] | [`TemplateDocument`] with delimiters and interpolation slots |
///
/// The host supplies a child context with shared storage and services, the output
/// line ending and one additional depth level. Invoke child producers through that
/// context. Use [`FormatContext::embed_text`] or [`FormatContext::embed_template`]
/// for further embedded calls.
/// Return an unprinted document so the parent can compose it before layout.
/// Use [`Writer::literal_text`] for verbatim source so its line endings become
/// structural lines before the parent adds its own delimiters.
///
/// Return [`DispatchOutcome::Fallback`] to decline an input, including a
/// parse failure that the parent can preserve. Return `Err` for failures
/// that must reach the caller. An empty formatted document replaces the
/// input with empty output.
///
/// ```
/// use swc_next_formatter_core::{Doc, Writer};
/// use swc_next_formatter_host::{
///     DispatchOutcome, DispatchResult, EmbeddedDispatcher, EmbeddedError, EmbeddedOptions,
///     FallbackReason, FormatContext, FormatSession, InputKind, TextRequest,
/// };
///
/// struct TextDispatcher;
/// impl EmbeddedDispatcher for TextDispatcher {
///     fn dispatch_text<'a>(
///         &self,
///         context: FormatContext<'a, '_>,
///         request: TextRequest<'a, '_>,
///     ) -> DispatchResult<Doc<'a>> {
///         if request.language != "text" {
///             return Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported));
///         }
///         let mut writer = Writer::new(context.allocator());
///         writer.literal_text(request.source);
///         Ok(DispatchOutcome::Formatted(writer.finish()))
///     }
/// }
///
/// let session = FormatSession::default();
/// let dispatcher = TextDispatcher;
/// let context = session.context_with_dispatcher(&dispatcher, EmbeddedOptions::default());
/// let outcome = context.embed_text("text", InputKind::Fragment, String::from("embedded λ"))?;
/// let DispatchOutcome::Formatted(document) = outcome else {
///     panic!("expected the text guest to handle this fragment");
/// };
/// assert_eq!(document.print(session.print_options()), "embedded λ");
/// # Ok::<(), EmbeddedError>(())
/// ```
pub trait EmbeddedDispatcher {
    /// Formats the body of a document or fragment. Omit the file's final line
    /// break, but keep breaks required by the syntax, such as after a line
    /// comment before a closing delimiter. The parent owns the surrounding layout.
    /// Template-only providers can use the default.
    fn dispatch_text<'a>(
        &self,
        _context: FormatContext<'a, '_>,
        _request: TextRequest<'a, '_>,
    ) -> DispatchResult<Doc<'a>> {
        Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported))
    }

    /// Formats a structured template on a child fragment context. A provider
    /// can delegate guest syntax to another formatter and return its unprinted Doc.
    /// The default selects the parent's ordinary template layout.
    fn dispatch_template<'a>(
        &self,
        _context: FormatContext<'a, '_>,
        _request: TemplateRequest<'a, '_>,
    ) -> DispatchResult<TemplateDocument<'a>> {
        Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported))
    }
}

/// An operational failure during embedded formatting.
#[derive(Debug)]
pub struct EmbeddedError {
    cause: ErrorCause,
}

#[derive(Debug)]
enum ErrorCause {
    DepthLimit { max_depth: u8 },
    Provider(Box<dyn Error + Send + Sync>),
}

/// Classification of an embedded execution failure.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum EmbeddedErrorKind {
    /// The next dispatch would exceed the root context's recursion budget.
    DepthLimit { max_depth: u8 },
    /// An application or language service failed; inspect the error source.
    Provider,
}

impl EmbeddedError {
    /// Creates a provider failure from a concrete error, retaining it as the source.
    /// Use `EmbeddedError::from` to take ownership of an already boxed error.
    pub fn new(source: impl Error + Send + Sync + 'static) -> Self {
        let source: Box<dyn Error + Send + Sync> = Box::new(source);
        Self::from(source)
    }

    /// Distinguish a depth limit from a failure reported by the provider.
    pub fn kind(&self) -> EmbeddedErrorKind {
        match self.cause {
            ErrorCause::DepthLimit { max_depth } => EmbeddedErrorKind::DepthLimit { max_depth },
            ErrorCause::Provider(_) => EmbeddedErrorKind::Provider,
        }
    }

    pub(crate) fn depth_limit(max_depth: u8) -> Self {
        Self {
            cause: ErrorCause::DepthLimit { max_depth },
        }
    }
}

/// Takes ownership of an already boxed provider failure without boxing it again.
impl From<Box<dyn Error + Send + Sync>> for EmbeddedError {
    fn from(source: Box<dyn Error + Send + Sync>) -> Self {
        Self {
            cause: ErrorCause::Provider(source),
        }
    }
}

impl fmt::Display for EmbeddedError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.cause {
            ErrorCause::DepthLimit { max_depth } => {
                write!(
                    formatter,
                    "embedded formatting exceeded the depth limit ({max_depth})"
                )
            }
            ErrorCause::Provider(source) => {
                write!(formatter, "embedded formatter failed: {source}")
            }
        }
    }
}

impl Error for EmbeddedError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.cause {
            ErrorCause::DepthLimit { .. } => None,
            ErrorCause::Provider(source) => Some(source.as_ref()),
        }
    }
}
