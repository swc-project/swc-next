//! Astro front matter, component attributes and markup inside expressions.

use super::{
    AttributeSyntax, Attributes, Error, Grammar, Interpolation, K, Open, Parser, S, Sink,
    TagSyntax, TrailingSlash, spaces,
};
use crate::code::{Boundary, Code};

pub(super) struct Astro;

impl Grammar for Astro {
    const INTERPOLATION: Option<Interpolation> = Some(Interpolation::Braces);
    const ATTRIBUTES: AttributeSyntax = AttributeSyntax {
        trailing_slash: TrailingSlash::ValueAndClose,
        adjacent_after_value: true,
        braced: true,
        backticks: true,
        ..AttributeSyntax::PLAIN
    };

    fn tag_syntax(&self) -> TagSyntax {
        TagSyntax::Fragment
    }

    fn closes(&self, _open: &str, _next: &str) -> bool {
        // Astro keeps source nesting, including components and slots in head.
        false
    }

    fn template<T: Sink + ?Sized>(&mut self, p: &mut Parser<'_, '_, T>) -> bool {
        if matches!(p.stack.last().map(|f| &f.open), Some(Open::Expression(_))) {
            p.astro_code(self);
        } else if p.rest().starts_with('{') {
            p.start(S::Interpolation);
            p.take(K::Delimiter, 1);
            p.push::<Self>(Open::Expression(Code::default()));
        } else {
            return false;
        }
        true
    }

    fn directive(_attrs: &mut Attributes, name: &str, _tail: &str) -> bool {
        matches!(
            name.split_once(':'),
            Some((
                "class" | "client" | "define" | "is" | "server" | "set" | "transition",
                _
            ))
        )
    }

    fn attribute_value(attrs: &mut Attributes, name: &str, _value: Option<&str>) {
        if name == "is:raw" {
            attrs.literal = true;
        }
    }

    fn raw(&self, _name: &str, _at_root: bool, attrs: &Attributes) -> bool {
        attrs.literal
    }
}

impl<T: Sink + ?Sized> Parser<'_, '_, T> {
    pub(super) fn astro(&mut self, root: S) {
        if root == S::Document {
            self.front_matter();
        }
        self.children(Astro);
    }

    /// An Astro expression can alternate between code and element children.
    /// Keep its group stack while parsing each child, including fragments.
    fn astro_code(&mut self, grammar: &mut Astro) {
        let rest = self.rest();
        let Open::Expression(code) = &mut self.stack.last_mut().unwrap().open else {
            unreachable!()
        };
        match code.astro(rest) {
            Boundary::Markup(n) => {
                self.take(K::Expression, n);
                self.start_tag(grammar);
            }
            Boundary::End(n) => {
                self.take(K::Expression, n);
                self.take(K::Delimiter, 1);
                self.stack.pop();
                self.end(S::Interpolation);
            }
            Boundary::Missing => {
                self.take(K::Invalid, rest.len());
                // Unwinding at EOF reports the missing closing brace.
            }
        }
    }

    fn front_matter(&mut self) {
        let rest = self.rest();
        let leading = spaces(rest);
        let Some(first) = fence(&rest[leading..]) else {
            return;
        };
        self.take(K::Whitespace, leading);
        self.start(S::FrontMatter);
        self.take(K::FrontMatterFence, first);
        let body = self.rest();
        for i in memchr::memchr2_iter(b'\r', b'\n', body.as_bytes()) {
            if let Some(len) = fence(&body[i + 1..]) {
                self.take(K::RawText, i + 1);
                self.take(K::FrontMatterFence, len);
                self.end(S::FrontMatter);
                return;
            }
        }
        self.error(Error::UnterminatedFrontMatter);
        self.take(K::RawText, body.len());
        self.end(S::FrontMatter);
    }
}

fn fence(text: &str) -> Option<usize> {
    let tail = text.strip_prefix("---")?;
    let rest = tail.trim_start_matches([' ', '\t']);
    (rest.is_empty() || rest.starts_with(['\r', '\n'])).then_some(text.len() - rest.len())
}
