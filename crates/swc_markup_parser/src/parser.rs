mod angular;
mod astro;
mod attributes;
mod cursor;
mod declarations;
mod expressions;
mod foreign;
mod html;
mod stack;
mod svelte;
mod tags;
mod vue;
mod xml;

use crate::{
    Dialect, ErrorKind as Error, Namespace, ParseOptions, Sink, SyntaxKind as S, TokenKind as K,
};
use attributes::{AttributeSyntax, Attributes, TrailingSlash};
use cursor::{entity, scan_name, space, spaces};
use expressions::Interpolation;
use foreign::ChildNamespace;
use stack::{Context, Frame, Open};
use tags::{Content, Element, TagSyntax};

/// Parse a file using a custom [Sink]. All regions are balanced even after
/// errors. At 256 nested regions the remaining input is one invalid token.
///
/// # Panics
///
/// Panics before the first event if the input exceeds [u32::MAX] bytes.
pub fn parse_with(source: &str, options: ParseOptions, sink: &mut (impl Sink + ?Sized)) {
    parse(source, options, S::Document, sink);
}

/// Parse template contents with no component file envelope.
///
/// # Panics
///
/// Panics before the first event if the input exceeds [u32::MAX] bytes.
pub fn parse_fragment_with(source: &str, options: ParseOptions, sink: &mut (impl Sink + ?Sized)) {
    parse(source, options, S::Fragment, sink);
}

fn parse(source: &str, options: ParseOptions, root: S, sink: &mut (impl Sink + ?Sized)) {
    u32::try_from(source.len()).expect("markup source exceeds u32::MAX bytes");
    let mut p = Parser {
        source,
        sink,
        pos: 0,
        stack: Vec::new(),
        boundaries: Default::default(),
    };
    p.start(root);
    if source.starts_with('\u{feff}') {
        p.take(K::Bom, '\u{feff}'.len_utf8());
    }
    match options.dialect {
        Dialect::Html => p.children(html::Html { root }),
        Dialect::Xml => p.children(xml::Xml),
        Dialect::Vue => p.children(vue::Vue::new(root)),
        Dialect::Astro => p.astro(root),
        Dialect::Svelte => p.children(svelte::Svelte),
        Dialect::Angular => p.children(angular::Angular),
    }
    p.unwind(0);
    p.end(root);
}

struct Parser<'a, 's, T: ?Sized> {
    source: &'a str,
    sink: &'s mut T,
    pos: usize,
    stack: Vec<Frame<'a>>,
    boundaries: crate::code::Boundaries,
}

/// A document selects its grammar once. Grammar state belongs to the
/// document, while the stack carries the context of each nested region.
trait Grammar: Sized {
    const ROOT: Context = Context::TEMPLATE;
    const ATTRIBUTES: AttributeSyntax = AttributeSyntax::PLAIN;
    const INTERPOLATION: Option<Interpolation> = None;

    fn tag_syntax(&self) -> TagSyntax {
        TagSyntax::Component
    }

    fn doctype(&mut self, _name: &str) {}

    /// Template grammars reuse HTML's element vocabulary by default.
    /// XML supplies its own rules, even for names like `br` or `svg`.
    fn element<'a>(&mut self, name: &'a str, parent: ChildNamespace) -> Element<'a> {
        html::element(name, parent, self.tag_syntax())
    }

    /// Whether a new start tag implicitly ends an open HTML element.
    fn closes(&self, open: &str, next: &str) -> bool {
        html::closes(open, next)
    }

    /// Stack depth at which to emit an end tag with an omitted start tag.
    fn omitted_start(&self, _name: &str, _stack: &[Frame<'_>]) -> Option<usize> {
        None
    }

    fn raw(&self, _name: &str, _at_root: bool, _attrs: &Attributes) -> bool {
        false
    }

    fn template<T: Sink + ?Sized>(&mut self, _p: &mut Parser<'_, '_, T>) -> bool {
        false
    }

    fn next_delimiter(bytes: &[u8]) -> Option<usize> {
        memchr::memchr3(b'<', b'&', b'{', bytes)
    }

    fn attribute_syntax(_tag: &str, _at_root: bool) -> AttributeSyntax {
        Self::ATTRIBUTES
    }

    fn attribute_name(text: &str) -> &str {
        scan_name(text)
    }

    fn directive(_attrs: &mut Attributes, _name: &str, _tail: &str) -> bool {
        false
    }

    fn attribute_value(_attrs: &mut Attributes, _name: &str, _value: Option<&str>) {}
}

impl<T: Sink + ?Sized> Parser<'_, '_, T> {
    fn children<G: Grammar>(&mut self, mut grammar: G) {
        while self.pos < self.source.len() {
            if self.stack.len() >= 256 {
                self.error(Error::NestingLimit);
                self.take(K::Invalid, self.rest().len());
                break;
            }
            let before = self.pos;
            self.child(&mut grammar);
            debug_assert!(self.pos > before);
        }
    }

    fn child<G: Grammar>(&mut self, grammar: &mut G) {
        let rest = self.rest();
        let context = self.context::<G>();
        // A template can resume in code or an ICU case header before the
        // next byte has any meaning as markup.
        if !context.literal && grammar.template(self) {
            return;
        }
        if rest.starts_with('<') && self.markup(grammar) {
            return;
        }
        if let Some(n) = entity(rest) {
            self.take(K::Entity, n);
            return;
        }
        // Consume a character even when an opener was literal. Delimiters
        // are ASCII, so the next match is always on a character boundary.
        let bytes = &rest.as_bytes()[1..];
        let n = if context.literal {
            memchr::memchr2(b'<', b'&', bytes)
        } else {
            G::next_delimiter(bytes)
        };
        self.take(K::Text, n.map_or(rest.len(), |n| n + 1));
    }
}
