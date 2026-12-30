//! Connect language producers to the document printer.
//!
//! Use [`FormatSession::produce`] for a whole document or
//! [`FormatSession::produce_range`] for a replacement in the original source.
//! The session owns the storage. Each [`DocumentProducer`] chooses legal
//! breaks and the printer resolves them.
//!
//! To format embedded languages, install an [`EmbeddedDispatcher`] with
//! [`FormatSession::context_with_dispatcher`]. The parent identifies embedded
//! input and supplies its delimiters. The dispatcher selects the child producer.

#![deny(clippy::all)]
#![deny(unused)]

mod context;
mod embedded;
mod front_matter;
mod range;

use std::{fmt, range::Range};

use swc_next_allocator::Allocator;
use swc_next_formatter_core::{Doc, DocumentBufferError, LineEnding, PrintOptions};

pub use context::FormatContext;
pub use embedded::{
    DispatchOutcome, DispatchResult, EmbeddedDispatcher, EmbeddedError, EmbeddedErrorKind,
    EmbeddedOptions, FallbackReason, InputKind, InputOrigin, TemplateDocument, TemplateLayout,
    TemplateQuasi, TemplateRequest, TextRequest, write_fenced_body,
};
pub use front_matter::{FrontMatterSlot, write_front_matter};
pub use range::{
    FormatEdit, FormatRangeError, RangeDocument, RangeDocumentProducer, selected_text,
};
pub use swc_next_front_matter::FrontMatter;

/// Build a document from source and language-specific syntax options.
///
/// Changing print width, indentation width or indentation style must leave
/// the document unchanged. Use [`FormatContext::line_ending`] when a change
/// of line ending could alter a literal value.
///
/// The document can borrow the source and session storage. It must remain
/// valid after the producer, options, temporary parse state and dispatcher
/// are dropped. [`Writer::write_doc`](swc_next_formatter_core::Writer::write_doc)
/// remaps group IDs when composing documents. Label IDs belong to the caller.
pub trait DocumentProducer {
    /// Language-specific document construction options, excluding shared layout.
    type Options: ?Sized;
    /// Parsing or document construction failure reported by this producer.
    type Error;

    /// Produces a complete layout document using the current context.
    fn produce<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: &Self::Options,
    ) -> Result<Doc<'a>, Self::Error>;
}

/// Storage and print settings for one formatting operation.
///
/// Print or encode documents while the session and their source text or
/// encoded buffers are still alive.
pub struct FormatSession {
    allocator: Allocator,
    print_options: PrintOptions,
}

impl FormatSession {
    /// Create a session with the settings to use for the final print.
    pub fn new(print_options: PrintOptions) -> Self {
        Self {
            allocator: Allocator::new(),
            print_options,
        }
    }

    /// Create a session for an external printer. Supply the same line ending
    /// here and when printing so escaped newlines preserve their values.
    pub fn for_document(line_ending: LineEnding) -> Self {
        Self::new(PrintOptions {
            line_ending,
            ..Default::default()
        })
    }

    /// Returns the arena for document and producer storage.
    ///
    /// Arena allocations do not run destructors. Producers must release
    /// resources requiring `Drop` themselves rather than putting them here.
    pub fn allocator(&self) -> &Allocator {
        &self.allocator
    }

    /// Returns the session's options for final printing.
    pub fn print_options(&self) -> PrintOptions {
        self.print_options
    }

    /// Creates a root context without an embedded-language dispatcher.
    pub fn context(&self) -> FormatContext<'_, 'static> {
        FormatContext::root(self, None, EmbeddedOptions::default())
    }

    /// Creates a root context with application-provided embedded dispatch.
    ///
    /// Documents borrow the session and their source, independently of the
    /// dispatcher lifetime. Nested producers must use the child context passed
    /// to the dispatcher to retain the recursion budget and shared services.
    pub fn context_with_dispatcher<'a, 'services>(
        &'a self,
        dispatcher: &'services dyn EmbeddedDispatcher,
        options: EmbeddedOptions,
    ) -> FormatContext<'a, 'services> {
        FormatContext::root(self, Some(dispatcher), options)
    }

    /// Produces a document without erasing language-specific options or errors.
    pub fn produce<'a, P: DocumentProducer + ?Sized>(
        &'a self,
        producer: &P,
        source: &'a str,
        options: &P::Options,
    ) -> Result<Doc<'a>, P::Error> {
        self.context().produce(producer, source, options)
    }

    /// Produces the document and source boundaries for one range-capable language.
    pub fn produce_range<'a, P: RangeDocumentProducer + ?Sized>(
        &'a self,
        producer: &P,
        source: &'a str,
        requested: impl Into<Range<u32>>,
        options: &P::Options,
    ) -> Result<Option<RangeDocument<'a>>, P::RangeError> {
        self.context()
            .produce_range(producer, source, requested, options)
    }

    /// Decodes a document, borrowing text from the supplied buffer.
    pub fn decode<'a>(&'a self, buffer: &'a [u8]) -> Result<Doc<'a>, DocumentBufferError> {
        Doc::decode(&self.allocator, buffer)
    }
}

impl Default for FormatSession {
    fn default() -> Self {
        Self::new(PrintOptions::default())
    }
}

impl fmt::Debug for FormatSession {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FormatSession")
            .field("print_options", &self.print_options)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;
