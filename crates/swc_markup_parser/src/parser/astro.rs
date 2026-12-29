//! Astro front matter, component attributes and markup inside expressions.

use super::{
    AttributeSyntax, Attributes, Error, Grammar, Interpolation, K, Open, Parser, S, TagSyntax,
    TrailingSlash, spaces,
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

    fn template<E, T: FnMut(crate::Event) -> Result<(), E>>(
        &mut self,
        p: &mut Parser<'_, T>,
    ) -> Result<bool, E> {
        if matches!(p.stack.last(), Some(Open::Expression(_))) {
            p.astro_code(self)?;
        } else if p.rest().starts_with('{') {
            p.start(S::Interpolation)?;
            p.take(K::Delimiter, 1)?;
            p.stack.push(Open::Expression(Code::default()));
        } else {
            return Ok(false);
        }
        Ok(true)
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

    fn attribute_value(attrs: &mut Attributes, name: &str, _value: Option<&[u8]>) {
        if name == "is:raw" {
            attrs.literal = true;
        }
    }

    fn raw(&self, _name: &str, _at_root: bool, attrs: &Attributes) -> bool {
        attrs.literal
    }
}

impl<E, T: FnMut(crate::Event) -> Result<(), E>> Parser<'_, T> {
    pub(super) fn astro(&mut self, root: S) -> Result<(), E> {
        if root == S::Document {
            self.front_matter()?;
        }
        self.children(Astro)
    }

    /// An Astro expression can alternate between code and element children.
    /// Keep its group stack while parsing each child, including fragments.
    fn astro_code(&mut self, grammar: &mut Astro) -> Result<(), E> {
        let rest = self.rest();
        let Open::Expression(code) = self.stack.last_mut().unwrap() else {
            unreachable!()
        };
        match code.astro(rest) {
            Boundary::Markup(n) => {
                self.take(K::Expression, n)?;
                self.start_tag(grammar)?;
            }
            Boundary::End(n) => {
                self.take(K::Expression, n)?;
                self.take(K::Delimiter, 1)?;
                self.pop();
                self.end(S::Interpolation)?;
            }
            Boundary::Missing => {
                self.take(K::Invalid, rest.len())?;
                // Unwinding at EOF reports the missing closing brace.
            }
        }
        Ok(())
    }

    fn front_matter(&mut self) -> Result<(), E> {
        let rest = self.rest();
        let leading = spaces(rest);
        let Some(first) = fence(&rest[leading..]) else {
            return Ok(());
        };
        self.take(K::Whitespace, leading)?;
        self.start(S::FrontMatter)?;
        self.take(K::FrontMatterFence, first)?;
        let body = self.rest();
        for i in memchr::memchr2_iter(b'\r', b'\n', body.as_bytes()) {
            if let Some(len) = fence(&body[i + 1..]) {
                self.take(K::RawText, i + 1)?;
                self.take(K::FrontMatterFence, len)?;
                return self.end(S::FrontMatter);
            }
        }
        self.error(Error::UnterminatedFrontMatter)?;
        self.take(K::RawText, body.len())?;
        self.end(S::FrontMatter)
    }
}

fn fence(text: &str) -> Option<usize> {
    let tail = text.strip_prefix("---")?;
    let rest = tail.trim_start_matches([' ', '\t']);
    (rest.is_empty() || rest.starts_with(['\r', '\n'])).then_some(text.len() - rest.len())
}
