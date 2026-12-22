//! Format CSS, SCSS or Less, or produce a reusable layout document.
//!
//! The parser reports recoverable syntax errors to event consumers. Formatting
//! fails on the first diagnostic so a caller can keep the original source.

#![deny(clippy::all)]
#![deny(unused)]

mod front_matter;
mod layout;
mod syntax;

use front_matter::FrontMatter;
use std::fmt;

pub use swc_next_css_parser::Dialect;
use swc_next_css_parser::Span;
use swc_next_formatter_core::{Doc, PrintOptions, Writer};
use swc_next_formatter_host::{
    DocumentProducer, EmbeddedDispatcher, EmbeddedOptions, FormatContext, FormatSession,
};

/// CSS-specific choices independent of the shared printer.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SyntaxOptions {
    /// Select the grammar explicitly. Defaults to standard CSS.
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
    /// Only format a stylesheet with a leading format pragma.
    pub require_pragma: bool,
    /// Insert a format pragma unless the stylesheet begins with @charset.
    pub insert_pragma: bool,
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

fn starts_charset(source: &str) -> bool {
    source
        .as_bytes()
        .get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case(b"@charset"))
}

/// Whether the stylesheet body starts with a format pragma.
pub fn has_pragma(source: &str) -> bool {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    body_has_pragma(FrontMatter::parse(source).map_or(source, |header| header.rest))
}

fn body_has_pragma(source: &str) -> bool {
    source
        .trim_start()
        .strip_prefix("/*")
        .and_then(|s| s.split_once("*/"))
        .is_some_and(|(body, _)| {
            matches!(
                body.trim_matches([' ', '\t', '\n', '\r', '*']),
                "@format" | "@prettier"
            )
        })
}

/// Format a complete stylesheet, preserving the optional leading UTF-8 BOM.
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
    let content = source.strip_prefix('\u{feff}').unwrap_or(source);
    let header = FrontMatter::parse(content);
    let body = header.map_or(content, |h| h.rest);
    let pragma = (options.require_pragma || options.insert_pragma) && body_has_pragma(body);
    if options.require_pragma && !pragma {
        return Ok(source.to_owned());
    }
    let session = FormatSession::new(options.layout);
    let mut writer = Writer::new(session.allocator());
    if content.len() != source.len() {
        writer.text("\u{feff}");
    }
    let context = match dispatcher {
        Some(host) => session.context_with_dispatcher(host, options.embedded),
        None => session.context(),
    };
    if let Some(header) = header {
        header.write(&mut writer, context)?;
    }
    // A charset declaration must stay at the very beginning of the file.
    if options.insert_pragma
        && !pragma
        && !body.trim().is_empty()
        && !starts_charset(body.trim_start())
    {
        writer.text("/* @format */");
        writer.hard_line();
        writer.hard_line();
    }
    write_body(
        &mut writer,
        context.print_options(),
        source,
        header.map_or(source, |h| h.rest),
        options.syntax,
    )?;
    // Minified stylesheets grow as indentation and separators are inserted.
    let extra = source.len() / 4;
    let capacity = source.len().saturating_add(extra + 1);
    Ok(writer.with_doc(|doc| doc.print_with_capacity(options.layout, capacity)))
}

/// Invalid byte selection or stylesheet diagnostic.
pub type FormatRangeError = swc_next_formatter_host::FormatRangeError<Error>;

/// Produce a CSS document without a file-leading BOM or pragma insertion.
#[derive(Clone, Copy, Debug, Default)]
pub struct CssDocumentProducer;

impl CssDocumentProducer {
    /// Produce declarations and nested rules without surrounding braces.
    /// The fragment has no file-level pragmas, BOM or front matter.
    pub fn write_style_block<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<Writer<'a>, Error> {
        let mut writer = Writer::new(context.allocator());
        write_items(
            &mut writer,
            context.print_options(),
            source,
            options,
            syntax::Root::StyleBlock,
        )?;
        Ok(writer)
    }

    /// Format a CSS-in-JS template using SCSS syntax. The host reserves
    /// U+E000 and U+E001 for inline and standalone substitutions.
    pub fn write_template<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        mut options: SyntaxOptions,
    ) -> Result<Writer<'a>, Error> {
        options.dialect = Dialect::Scss;
        let mut writer = Writer::new(context.allocator());
        let mut formatter =
            layout::Formatter::<true>::new(source, options, context.print_options());
        formatter.template = true;
        formatter.document(&mut writer, syntax::Root::StyleBlock)?;
        Ok(writer)
    }

    /// Build instructions for immediate printing or encoding.
    pub fn write<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<Writer<'a>, Error> {
        let mut writer = Writer::new(context.allocator());
        let body = if let Some(header) = FrontMatter::parse(source) {
            header.write(&mut writer, context)?;
            header.rest
        } else {
            source
        };
        write_body(&mut writer, context.print_options(), source, body, options)?;
        Ok(writer)
    }
}

fn write_body<'a>(
    w: &mut Writer<'a>,
    layout: PrintOptions,
    source: &'a str,
    body: &'a str,
    options: SyntaxOptions,
) -> Result<(), Error> {
    write_items(w, layout, body, options, syntax::Root::Stylesheet).map_err(|mut error| {
        let offset = (source.len() - body.len()) as u32;
        error.span.start += offset;
        error.span.end += offset;
        error
    })
}

fn write_items<'a>(
    w: &mut Writer<'a>,
    layout: PrintOptions,
    body: &'a str,
    options: SyntaxOptions,
    root: syntax::Root,
) -> Result<(), Error> {
    match options.dialect {
        Dialect::Css | Dialect::PostCss => {
            layout::Formatter::<false>::new(body, options, layout).document(w, root)
        }
        Dialect::Scss | Dialect::Less => {
            layout::Formatter::<true>::new(body, options, layout).document(w, root)
        }
    }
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
