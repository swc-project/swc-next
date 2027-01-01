//! Produce layout documents for JavaScript, JSX, TypeScript and TSX.
//!
//! Use [`EcmaDocumentProducer`] to parse source in a formatting session or
//! [`ast_to_writer`] when the caller already has a program with its original
//! source, comments and parentheses. Use [`format_to_doc_buffer`] when
//! the printer runs across a binding boundary.
//!
//! Unsupported syntax and exhausted nesting budgets return
//! [`FormatErrorKind::Unsupported`].

#![deny(clippy::all)]
#![deny(unused)]

mod document;
mod formatter;
mod options;
mod producer;

use std::{error::Error, fmt};

use swc_next_ecma_ast::{Diagnostic, NodeKind, Span};

pub use options::{
    ArrowParentheses, FormatOptions, IndentStyle, IndentWidth, InvalidIndentWidth, LineEnding,
    ObjectWrap, OperatorPosition, QuoteProperties, QuoteStyle, Semicolons, SyntaxOptions,
    TrailingCommas,
};
pub use producer::{
    EcmaDocumentProducer, ExpressionLayout, FormatRangeError, MdxBlock, PluginDocument,
    PluginRangeDocument, ast_range_to_doc, ast_to_doc_with_embeds, ast_to_writer,
    format_to_doc_buffer, format_to_doc_buffer_with_embeds, mdx_to_doc, try_mdx_to_doc,
};

/// The independent call layout decisions for an accepted embedded template.
#[derive(Clone, Copy, Debug)]
pub struct TemplateCallLayout {
    /// UTF-8 byte offset of the opening backtick.
    pub start: u32,
    /// Whether the fluent chain may format the callee independently.
    pub release_callee: bool,
    /// Whether the guest requests a break before inserting JavaScript expressions.
    /// Omit this to retain the source layout.
    pub breaks: Option<bool>,
}

/// Prettier version used as the output oracle for [`FormatOptions::prettier`].
pub const PRETTIER_COMPATIBILITY_VERSION: &str = "3.10.2";

pub use swc_next_formatter_core::DOCUMENT_FORMAT_VERSION;

/// A formatting failure. Inspect [`Self::kind`] to distinguish a parser
/// diagnostic from unsupported syntax or a host error.
#[derive(Debug)]
pub struct FormatError(Box<FormatErrorKind>);

/// The diagnostics, host error, or unsupported syntax that stopped formatting.
#[derive(Debug)]
pub enum FormatErrorKind {
    Parse(Vec<Diagnostic>),
    Embedded(swc_next_formatter_host::EmbeddedError),
    Unsupported {
        construct: &'static str,
        kind: Option<NodeKind>,
        span: Span,
    },
}

impl FormatError {
    #[cold]
    fn new(kind: FormatErrorKind) -> Self {
        Self(Box::new(kind))
    }

    /// Borrows the diagnostics or error details.
    pub fn kind(&self) -> &FormatErrorKind {
        &self.0
    }

    /// Takes ownership of the diagnostics or error details.
    pub fn into_kind(self) -> FormatErrorKind {
        *self.0
    }

    #[cold]
    fn embedded(error: swc_next_formatter_host::EmbeddedError) -> Self {
        Self::new(FormatErrorKind::Embedded(error))
    }

    #[cold]
    pub(crate) fn unsupported(construct: &'static str, kind: Option<NodeKind>, span: Span) -> Self {
        Self::new(FormatErrorKind::Unsupported {
            construct,
            kind,
            span,
        })
    }
}

impl fmt::Display for FormatError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind() {
            FormatErrorKind::Embedded(error) => error.fmt(formatter),
            FormatErrorKind::Parse(diagnostics) => write!(
                formatter,
                "cannot format source with {} parse error(s)",
                diagnostics.len()
            ),
            FormatErrorKind::Unsupported {
                construct, span, ..
            } => write!(
                formatter,
                "formatting {construct} at {}..{} is not implemented",
                span.start, span.end
            ),
        }
    }
}

impl Error for FormatError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self.kind() {
            FormatErrorKind::Embedded(error) => Some(error),
            _ => None,
        }
    }
}
