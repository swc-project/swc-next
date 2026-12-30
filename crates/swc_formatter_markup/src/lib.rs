//! Build layouts for HTML, XML and component templates.
//!
//! Use [`MarkupDocumentProducer`] with the dialect from [`SyntaxOptions`].
//! The host can supply formatters for scripts, styles and template expressions.
//! Unsupported expressions, mixed XML content and regions affected by parser
//! recovery keep their source spelling.

#![deny(clippy::all)]
#![deny(unused)]

mod angular;
mod astro;
mod attributes;
mod children;
mod element;
mod embedded;
mod expression;
mod handlebars;
mod html;
mod svelte;
mod syntax;
mod template;
mod vue;
mod xml;

pub use handlebars::handlebars_to_doc;
use swc_next_formatter_core::{Doc, GroupId, Writer};
use swc_next_formatter_host::{
    DocumentProducer, EmbeddedError, FormatContext, FrontMatter, FrontMatterSlot, InputKind,
    write_front_matter,
};
pub use swc_next_markup_parser::Dialect;
use swc_next_markup_parser::{Namespace, SyntaxKind as S, TokenKind as K};

use syntax::{
    Kind::{Region as R, Token as T},
    Node, siblings, split,
};

/// Invalid source bounds or a failure from an embedded formatter.
pub type FormatRangeError = swc_next_formatter_host::FormatRangeError<EmbeddedError>;

/// When whitespace boundaries between HTML children can be changed.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum HtmlWhitespaceSensitivity {
    /// Respect the default display of built-in HTML elements.
    #[default]
    Css,
    /// Treat every boundary as significant.
    Strict,
    /// Allow breaks around all elements.
    Ignore,
}

/// Grammar and markup layout choices. File options belong to the host.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct SyntaxOptions {
    /// Grammar for the document and its template fragments.
    pub dialect: Dialect,
    /// Controls whether a line break can introduce a space between children.
    /// Under the default policy, text next to scripts and processing
    /// instructions stays adjacent when a space would be visible.
    pub html_whitespace_sensitivity: HtmlWhitespaceSensitivity,
    /// Keep the closing angle bracket on the line of the last attribute.
    pub bracket_same_line: bool,
    /// Break tags that have more than one attribute.
    pub single_attribute_per_line: bool,
    /// Prefer single quotes for JSX-style component attributes.
    pub jsx_single_quote: bool,
    /// Indent the bodies of top-level script and style blocks in Vue files.
    pub vue_indent_script_and_style: bool,
}

/// Builds a document borrowing the session and source.
///
/// Within SVG, `xml:space="preserve"` applies to descendants until reset
/// with `xml:space="default"`. A script or style without a guest keeps
/// its original indentation when reindenting could change a literal.
#[derive(Clone, Copy, Debug, Default)]
pub struct MarkupDocumentProducer;

impl DocumentProducer for MarkupDocumentProducer {
    type Options = SyntaxOptions;
    type Error = EmbeddedError;

    fn produce<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: &SyntaxOptions,
    ) -> Result<Doc<'a>, EmbeddedError> {
        self.write(context, source, *options).map(Writer::finish)
    }
}

impl MarkupDocumentProducer {
    /// Build instructions without a file BOM. Only standalone documents add a final newline.
    pub fn write<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<Writer<'a>, EmbeddedError> {
        self.write_with_front_matter(context, source, options, None)
    }

    /// Optionally defer a complete HTML header to an external printer.
    pub fn write_with_front_matter<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
        slot: Option<&mut FrontMatterSlot<'a>>,
    ) -> Result<Writer<'a>, EmbeddedError> {
        self.write_input(context, source, options, false, slot)
            .map(|(writer, _)| writer)
    }

    /// The template host reserves U+E000 and U+E001 around numbered slots.
    /// These are legal string data but cannot masquerade as JS identifiers.
    /// A script using a slot as code therefore takes the normal guest fallback.
    /// The host owns surrounding whitespace and indentation of multiple roots.
    /// Static `style` and `class` values can be formatted. Interpolations
    /// protect the containing attribute value from normalization.
    pub fn write_template<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
    ) -> Result<(Writer<'a>, bool), EmbeddedError> {
        self.write_input(context, source.trim_ascii(), options, true, None)
    }

    fn write_input<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        options: SyntaxOptions,
        template: bool,
        slot: Option<&mut FrontMatterSlot<'a>>,
    ) -> Result<(Writer<'a>, bool), EmbeddedError> {
        u32::try_from(source.len()).map_err(EmbeddedError::new)?;
        let kind = if template {
            InputKind::Fragment
        } else {
            context.input_kind()
        };
        let fragment = kind == InputKind::Fragment;
        let mut w = Writer::new(context.allocator());
        let (mut f, header) = Formatter::from_source(context, source, options, kind);
        f.template = template;
        let has_body = !f.source.trim_ascii().is_empty();
        if let Some(header) = header {
            write_front_matter(&mut w, context, header, slot)?;
            if has_body {
                w.hard_line();
                w.hard_line();
            } else if !context.is_embedded() {
                w.hard_line();
            }
        }
        let entries = syntax::parse(f.source, options.dialect, fragment);
        let Some(root) = f.prepare(&entries, kind) else {
            w.literal_text(f.verbatim(0, f.source));
            return Ok((w, false));
        };
        if has_body {
            // Each indexed region typically emits both text and layout instructions.
            w.reserve_instructions(entries.len() * 2);
            f.root(root, fragment, &mut w)?;
            f.finish_document(root, kind, &mut w);
        } else if fragment && !f.source.is_empty() {
            w.space();
        }
        let multiple = fragment && siblings(root.children).nth(1).is_some();
        Ok((w, multiple))
    }
}

/// Ownership of the final tag delimiter at a tight sibling boundary.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum EndMarker {
    #[default]
    Own,
    Attached,
    /// The parent prints the delimiter next to the following text.
    Deferred,
}

#[derive(Clone, Copy, Default)]
struct Position<'a> {
    top: bool,
    comment: Option<&'a str>,
    marker: EndMarker,
    preformatted: bool,
}

struct Formatter<'a, 'host> {
    source: &'a str,
    context: FormatContext<'a, 'host>,
    options: SyntaxOptions,
    typescript: bool,
    html_document: bool,
    metadata_only: bool,
    preserve_whitespace: bool,
    template: bool,
}

fn space(ch: char) -> bool {
    ch.is_ascii_whitespace()
}

fn has_space(text: &str) -> bool {
    text.bytes().any(|b| b.is_ascii_whitespace())
}

impl<'a, 'host> Formatter<'a, 'host> {
    // Slot delimiters are ordinary text outside a template.
    fn contains_slot(&self, text: &str) -> bool {
        self.template && text.contains('\u{e000}')
    }

    fn from_source(
        context: FormatContext<'a, 'host>,
        source: &'a str,
        options: SyntaxOptions,
        kind: InputKind,
    ) -> (Self, Option<FrontMatter<'a>>) {
        let source = source.strip_prefix('\u{feff}').unwrap_or(source);
        let (header, source) = if kind == InputKind::Document && options.dialect == Dialect::Html {
            FrontMatter::split(source)
        } else {
            (None, source)
        };
        let formatter = Self {
            source,
            context,
            options,
            typescript: options.dialect == Dialect::Astro,
            html_document: options.dialect == Dialect::Html,
            metadata_only: false,
            preserve_whitespace: false,
            template: false,
        };
        (formatter, header)
    }

    // The script language, document mode and whitespace policy can be
    // determined by nodes outside a selection.
    fn prepare<'t>(&mut self, entries: &'t [syntax::Entry], kind: InputKind) -> Option<Node<'t>> {
        let (root, _) = split(entries).expect("markup always has a root");
        if root.damaged
            || self.options.dialect == Dialect::Astro
                && astro::has_ambiguous_rcdata(root, self.source)
        {
            return None;
        }
        if kind == InputKind::Document && self.options.dialect == Dialect::Html {
            self.metadata_only = self.has_only_metadata(root.children);
        }
        if matches!(self.options.dialect, Dialect::Vue | Dialect::Svelte) {
            if self.options.dialect == Dialect::Vue {
                self.html_document = siblings(root.children)
                    .find(|n| matches!(n.kind, R(S::Element(_)) | T(K::Doctype)))
                    .is_some_and(|n| {
                        n.kind == T(K::Doctype)
                            || n.find(R(S::StartTag)).is_some_and(|tag| {
                                tag.tag_name(self.source).eq_ignore_ascii_case("html")
                            })
                    });
            }
            if self.options.dialect == Dialect::Svelte {
                self.preserve_whitespace = svelte::preserve_whitespace(root, self.source);
            }
            self.typescript = siblings(root.children).any(|node| {
                let Some(tag) = node.find(R(S::StartTag)) else {
                    return false;
                };
                tag.tag_name(self.source) == "script"
                    && matches!(
                        tag.attribute(self.source, "lang"),
                        Some("ts" | "tsx" | "typescript")
                    )
            });
        }
        Some(root)
    }

    fn dialect(&self) -> Dialect {
        self.options.dialect
    }

    // A parent supplies the closing line even for plaintext and unfinished
    // source. Preserve any whitespace that precedes the line endings.
    fn verbatim(&self, start: u32, raw: &'a str) -> &'a str {
        if self.context.is_embedded() && start as usize + raw.len() == self.source.len() {
            raw.trim_end_matches(['\r', '\n'])
        } else {
            raw
        }
    }

    fn finish_document(&self, root: Node<'_>, kind: InputKind, w: &mut Writer<'a>) {
        if kind == InputKind::Document && !self.context.is_embedded() && !self.verbatim_tail(root) {
            w.hard_line();
        }
    }

    // A trailing newline would become part of plaintext or an unfinished
    // source region. Walk only the last branch, including optional end tags.
    fn verbatim_tail(&self, mut node: Node<'_>) -> bool {
        while node.span.end as usize == self.source.len() {
            if node.damaged {
                return true;
            }
            let Some(last) = siblings(node.children).last() else {
                return false;
            };
            if node.kind == R(S::Element(Namespace::Html))
                && matches!(last.kind, R(S::StartTag) | T(K::RawText))
                && node
                    .find(R(S::StartTag))
                    .is_some_and(|tag| tag.tag_name(self.source).eq_ignore_ascii_case("plaintext"))
            {
                return true;
            }
            node = last;
        }
        false
    }
}
