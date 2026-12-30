//! Format CSS, SCSS and Less as text with [`format()`] or produce a layout
//! document with [`CssDocumentProducer`].
//!
//! Unknown at-rules and opaque custom values preserve their source spelling.
//! The first syntax diagnostic stops formatting. A successful result does
//! not establish browser support for a selector or property.

#![deny(clippy::all)]
#![deny(unused)]

mod layout;
mod syntax;

use std::fmt;

pub use swc_next_css_parser::Dialect;
use swc_next_css_parser::Span;
use swc_next_formatter_core::{Doc, PrintOptions, Writer};
use swc_next_formatter_host::{
    DispatchOutcome, DispatchResult, DocumentProducer, EmbeddedDispatcher, EmbeddedError,
    EmbeddedOptions, FallbackReason, FormatContext, FormatSession, FrontMatter, FrontMatterSlot,
    write_front_matter,
};

/// CSS-specific choices independent of the shared printer.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SyntaxOptions {
    /// The default [`Dialect::Css`] accepts PostCSS extensions during
    /// formatting, as does [`Dialect::PostCss`].
    pub dialect: Dialect,
    /// Prefer single quotes when both styles need the same number of escapes.
    pub single_quote: bool,
    /// Print optional trailing commas in multiline SCSS maps and their lists.
    pub trailing_commas: bool,
}

impl Default for SyntaxOptions {
    fn default() -> Self {
        Self {
            dialect: Dialect::Css,
            single_quote: false,
            trailing_commas: true,
        }
    }
}

/// Options for a standalone stylesheet.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct FormatOptions {
    pub layout: PrintOptions,
    pub syntax: SyntaxOptions,
    /// Control embedded languages in front matter.
    pub embedded: EmbeddedOptions,
}

/// The first syntax problem in the original UTF-8 source.
#[derive(Clone, Copy, Debug)]
pub struct Error {
    pub span: Span,
    pub message: &'static str,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.message, self.span.start)
    }
}

impl std::error::Error for Error {}

/// Format a complete stylesheet, preserving its leading BOM and front matter.
/// Use [`format_with_dispatcher`] to format the header as well.
pub fn format(source: &str, options: FormatOptions) -> Result<String, Error> {
    format_standalone(source, options, None)
}

/// Format a stylesheet, delegating supported front matter to the host.
pub fn format_with_dispatcher(
    source: &str,
    options: FormatOptions,
    dispatcher: &dyn EmbeddedDispatcher,
) -> Result<String, Error> {
    format_standalone(source, options, Some(dispatcher))
}

fn format_standalone(
    source: &str,
    options: FormatOptions,
    dispatcher: Option<&dyn EmbeddedDispatcher>,
) -> Result<String, Error> {
    let session = FormatSession::new(options.layout);
    let context = match dispatcher {
        Some(host) => session.context_with_dispatcher(host, options.embedded),
        None => session.context(),
    };
    let writer = write_file(context, source, options.syntax)?;
    // Minified stylesheets grow as indentation and separators are inserted.
    let extra = source.len() / 4;
    let capacity = source.len().saturating_add(extra + 1);
    Ok(writer.with_doc(|doc| doc.print_with_capacity(options.layout, capacity)))
}

/// Invalid byte selection or stylesheet diagnostic.
pub type FormatRangeError = swc_next_formatter_host::FormatRangeError<Error>;

/// Produce a CSS document without a file-leading BOM.
/// The enclosing formatter supplies the final line break for embedded inputs.
#[derive(Clone, Copy, Debug, Default)]
pub struct CssDocumentProducer;

// The grammar root determines what can be parsed. The surrounding
// document determines which line breaks belong to the CSS body.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Boundary {
    File,
    Embedded,
    Attribute,
}

impl Boundary {
    fn for_input(context: FormatContext<'_, '_>) -> Self {
        if context.is_embedded() {
            Self::Embedded
        } else {
            Self::File
        }
    }
}

struct Document {
    root: syntax::Root,
    boundary: Boundary,
    has_front_matter: bool,
}

impl Document {
    fn stylesheet(context: FormatContext<'_, '_>, has_front_matter: bool) -> Self {
        Self {
            root: syntax::Root::Stylesheet,
            boundary: Boundary::for_input(context),
            has_front_matter,
        }
    }

    fn style_block(context: FormatContext<'_, '_>) -> Self {
        Self {
            root: syntax::Root::StyleBlock,
            boundary: Boundary::for_input(context),
            has_front_matter: false,
        }
    }

    fn write<'a>(
        self,
        w: &mut Writer<'a>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<(), Error> {
        match options.dialect {
            Dialect::Css | Dialect::PostCss => {
                layout::Formatter::<false>::new(source, options).document(w, self)
            }
            Dialect::Scss | Dialect::Less => {
                layout::Formatter::<true>::new(source, options).document(w, self)
            }
        }
    }
}

impl CssDocumentProducer {
    /// Produce declarations and nested rules without surrounding braces.
    /// The fragment has no BOM or front matter.
    pub fn write_style_block<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<Writer<'a>, Error> {
        let mut writer = Writer::new(context.allocator());
        Document::style_block(context).write(&mut writer, source, options)?;
        Ok(writer)
    }

    /// Format an HTML style attribute. Declarations can share a line, and
    /// the final semicolon is printed only when the value breaks.
    pub fn write_style_attribute<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        mut options: SyntaxOptions,
    ) -> Result<Writer<'a>, Error> {
        options.dialect = Dialect::Css;
        let source = source.trim_matches([' ', '\t', '\n', '\r', '\x0c']);
        let document = Document {
            root: syntax::Root::StyleBlock,
            boundary: Boundary::Attribute,
            has_front_matter: false,
        };
        let mut writer = Writer::new(context.allocator());
        document.write(&mut writer, source, options)?;
        Ok(writer)
    }

    /// Format a CSS-in-JS template using SCSS syntax. The host reserves
    /// U+E000 and U+E001 for inline and standalone substitutions.
    /// Interpolations can introduce quotes at runtime, so the original
    /// string delimiters matter even when the literal parts look safe.
    pub fn write_template<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        mut options: SyntaxOptions,
    ) -> Result<Writer<'a>, Error> {
        options.dialect = Dialect::Scss;
        let mut writer = Writer::new(context.allocator());
        let mut formatter = layout::Formatter::<true>::new(source, options);
        formatter.template = true;
        formatter.document(&mut writer, Document::style_block(context))?;
        Ok(writer)
    }

    /// Build instructions for immediate printing or encoding.
    pub fn write<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<Writer<'a>, Error> {
        self.write_with_front_matter(context, source, options, None)
    }

    /// Optionally defer a complete header to an external printer.
    pub fn write_with_front_matter<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
        slot: Option<&mut FrontMatterSlot<'a>>,
    ) -> Result<Writer<'a>, Error> {
        write_stylesheet(context, source, source, options, slot).map_err(Error::from)
    }

    /// Format an embedded stylesheet. The parent can preserve invalid CSS,
    /// but failures from a nested formatter must reach the caller.
    pub fn dispatch<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> DispatchResult<Doc<'a>> {
        match write_stylesheet(context, source, source, options, None) {
            Ok(writer) => Ok(DispatchOutcome::Formatted(writer.finish())),
            Err(StylesheetError::Syntax(_)) => {
                Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported))
            }
            Err(StylesheetError::FrontMatter { error, .. }) => Err(error),
        }
    }
}

enum StylesheetError {
    Syntax(Error),
    FrontMatter { span: Span, error: EmbeddedError },
}

// The standalone and range APIs report diagnostics in stylesheet coordinates.
impl From<StylesheetError> for Error {
    fn from(error: StylesheetError) -> Self {
        match error {
            StylesheetError::Syntax(error) => error,
            StylesheetError::FrontMatter { span, .. } => Self {
                span,
                message: "Cannot format stylesheet front matter",
            },
        }
    }
}

fn write_file<'a>(
    context: FormatContext<'a, '_>,
    source: &'a str,
    options: SyntaxOptions,
) -> Result<Writer<'a>, Error> {
    let content = source.strip_prefix('\u{feff}').unwrap_or(source);
    write_stylesheet(context, source, content, options, None).map_err(Error::from)
}

fn write_stylesheet<'a>(
    context: FormatContext<'a, '_>,
    source: &'a str,
    content: &'a str,
    options: SyntaxOptions,
    slot: Option<&mut FrontMatterSlot<'a>>,
) -> Result<Writer<'a>, StylesheetError> {
    let mut writer = Writer::new(context.allocator());
    if content.len() != source.len() {
        writer.text("\u{feff}");
    }
    let (header, body) = FrontMatter::split(content);
    if let Some(header) = header {
        write_front_matter(&mut writer, context, header, slot).map_err(|error| {
            let start = source.len() - content.len();
            let end = start + header.raw.len();
            StylesheetError::FrontMatter {
                span: (start as u32..end as u32).into(),
                error,
            }
        })?;
    }
    let document = Document::stylesheet(context, header.is_some());
    document
        .write(&mut writer, body, options)
        .map_err(|mut error| {
            let offset = (source.len() - body.len()) as u32;
            error.span.start += offset;
            error.span.end += offset;
            StylesheetError::Syntax(error)
        })?;
    Ok(writer)
}

impl DocumentProducer for CssDocumentProducer {
    type Options = SyntaxOptions;
    type Error = Error;

    fn produce<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: &SyntaxOptions,
    ) -> Result<Doc<'a>, Error> {
        self.write(context, source, *options).map(Writer::finish)
    }
}
