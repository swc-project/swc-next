use super::{Error, Grammar, Interpolation, K, Parser, S, entity, space, spaces};

/// How to read a slash immediately before '>' in an unquoted value.
#[derive(Clone, Copy)]
pub(super) enum TrailingSlash {
    Value,
    SelfClosing,
    /// Astro keeps the slash in the value and also closes the element.
    ValueAndClose,
    /// Svelte accepts href=/> as a link to / but r=50/> as a closed tag.
    AfterValue,
}

/// Attribute forms that can be combined by the template grammars.
#[derive(Clone, Copy)]
pub(super) struct AttributeSyntax {
    pub(super) require_quoted: bool,
    pub(super) trailing_slash: TrailingSlash,
    pub(super) adjacent_after_value: bool,
    pub(super) comments: bool,
    pub(super) braced: bool,
    pub(super) backticks: bool,
    pub(super) interpolation: Option<Interpolation>,
}

impl AttributeSyntax {
    pub(super) const PLAIN: Self = Self {
        require_quoted: false,
        trailing_slash: TrailingSlash::SelfClosing,
        adjacent_after_value: false,
        comments: false,
        braced: false,
        backticks: false,
        interpolation: None,
    };

    #[inline(always)]
    pub(super) fn ends_unquoted(self, rest: &[u8], has_value: bool) -> bool {
        if space(rest[0]) || matches!(rest[0], b'<' | b'>') {
            return true;
        }
        rest.starts_with(b"/>")
            && match self.trailing_slash {
                TrailingSlash::Value | TrailingSlash::ValueAndClose => false,
                TrailingSlash::SelfClosing => true,
                TrailingSlash::AfterValue => has_value,
            }
    }

    pub(super) fn self_closing_len(self, source: &str, pos: usize) -> Option<usize> {
        let (before, rest) = source.as_bytes().split_at(pos);
        if rest.starts_with(b"/>") {
            return Some(2);
        }
        // With an unquoted Astro value the slash has already been emitted.
        (matches!(self.trailing_slash, TrailingSlash::ValueAndClose)
            && before.ends_with(b"/")
            && rest.starts_with(b">"))
        .then_some(1)
    }
}

#[derive(Default)]
pub(super) struct Attributes {
    pub(super) literal: bool,
    pub(super) html_annotation: bool,
    pub(super) preprocessor: bool,
    pub(super) checked_pre: bool,
}

impl<'a, E, T: FnMut(crate::Event) -> Result<(), E>> Parser<'a, T> {
    pub(super) fn attributes<G: Grammar>(
        &mut self,
        syntax: AttributeSyntax,
        literal: bool,
    ) -> Result<Attributes, E> {
        let mut attrs = Attributes::default();
        let mut separated = false;
        loop {
            let before = self.pos;
            self.whitespace()?;
            let rest = self.rest();
            if matches!(rest.as_bytes(), [] | [b'<' | b'>', ..] | [b'/', b'>', ..]) {
                return Ok(attrs);
            }
            if !separated && before == self.pos {
                self.error(Error::InvalidAttribute)?;
            }
            separated = false;

            if syntax.comments && rest.starts_with('/') {
                if rest.starts_with("//") {
                    self.take(K::Comment, rest.find(['\r', '\n']).unwrap_or(rest.len()))?;
                    continue;
                }
                if rest.starts_with("/*") {
                    self.delimited(K::Comment, 2, "*/", Error::UnterminatedComment)?;
                    separated = true;
                    continue;
                }
            }

            // Spread and shorthand attributes have no separate name or '='.
            if rest.starts_with('{') && syntax.braced {
                self.start(S::Attribute)?;
                self.interpolation(Interpolation::Braces)?;
                self.end(S::Attribute)?;
                continue;
            }
            let name = G::attribute_name(rest);
            if name.is_empty() {
                self.error(Error::InvalidAttribute)?;
                self.take(K::Invalid, 1)?;
                continue;
            }
            let tail = &rest[name.len()..];
            let directive = !literal && G::directive(&mut attrs, name, tail);
            let kind = if directive {
                S::Directive
            } else {
                S::Attribute
            };
            self.start(kind)?;
            self.take(K::AttributeName, name.len())?;
            let tail = tail.as_bytes();
            let gap = spaces(tail);
            let value = if let Some(rest) = tail[gap..].strip_prefix(b"=") {
                self.take(K::Whitespace, gap)?;
                self.take(K::Equals, 1)?;
                separated = syntax.adjacent_after_value;
                Some(self.attribute_value(syntax, rest)?)
            } else {
                if syntax.require_quoted {
                    self.error(Error::MissingAttributeValue)?;
                }
                None
            };
            self.end(kind)?;
            if name == "encoding" {
                attrs.html_annotation = value.is_some_and(super::foreign::html_encoding);
            }
            G::attribute_value(&mut attrs, name, value);
        }
    }

    // Keep each grammar's value syntax visible when dispatching to the
    // quoted scanner. Most values begin with a quote immediately after '='.
    #[inline(always)]
    fn attribute_value(&mut self, syntax: AttributeSyntax, rest: &[u8]) -> Result<&'a [u8], E> {
        let first = match rest {
            &[quote @ (b'"' | b'\''), ..] => quote,
            _ => {
                let gap = spaces(rest);
                self.take(K::Whitespace, gap)?;
                let bytes = &rest[gap..];
                if bytes.is_empty() || syntax.ends_unquoted(bytes, false) {
                    self.error(Error::MissingAttributeValue)?;
                    return Ok(b"");
                }
                bytes[0]
            }
        };
        self.start(S::AttributeValue)?;
        let value = match first {
            _ if matches!(syntax.interpolation, Some(Interpolation::Angular)) => {
                self.angular_attribute_value(first)?
            }
            b'"' | b'\'' => self.quoted_value(first, syntax.interpolation)?,
            b'`' if syntax.backticks => self.quoted_value(first, Some(Interpolation::Template))?,
            b'{' if syntax.braced && syntax.interpolation.is_none() => {
                let start = self.pos;
                self.interpolation(Interpolation::Braces)?;
                &self.source.as_bytes()[start..self.pos]
            }
            _ => {
                if syntax.require_quoted {
                    self.error(Error::UnquotedAttribute)?;
                }
                self.unquoted_value(syntax)?
            }
        };
        self.end(S::AttributeValue)?;
        Ok(value)
    }

    fn unquoted_value(&mut self, syntax: AttributeSyntax) -> Result<&'a [u8], E> {
        let start = self.pos;
        let bytes = self.source.as_bytes();
        let mut i = start;
        while i < bytes.len() && !syntax.ends_unquoted(&bytes[i..], i != start) {
            if bytes[i] == b'{'
                && let Some(delimiter) = syntax.interpolation
                && bytes[i..].starts_with(delimiter.open().as_bytes())
            {
                self.take(K::AttributeText, i - self.pos)?;
                self.interpolation(delimiter)?;
                i = self.pos;
            } else {
                i += 1;
            }
        }
        self.take(K::AttributeText, i - self.pos)?;
        Ok(&bytes[start..i])
    }

    fn quoted_value(
        &mut self,
        quote: u8,
        interpolation: Option<Interpolation>,
    ) -> Result<&'a [u8], E> {
        self.take(K::Quote, 1)?;
        let start = self.pos;
        let source = self.source.as_bytes();
        loop {
            let bytes = &source[self.pos..];
            let n = if quote == b'`' {
                memchr::memchr3(quote, b'\\', b'$', bytes)
            } else if interpolation.is_some() {
                memchr::memchr3(quote, b'&', b'{', bytes)
            } else {
                memchr::memchr2(quote, b'&', bytes)
            }
            .unwrap_or(bytes.len());
            self.take(K::AttributeText, n)?;
            let Some(&c) = bytes.get(n) else {
                self.error(Error::UnterminatedAttribute)?;
                return Ok(&source[start..self.pos]);
            };
            if c == quote {
                let value = &source[start..self.pos];
                self.take(K::Quote, 1)?;
                return Ok(value);
            }
            if let Some(n) = entity(&bytes[n..]) {
                self.take(K::Entity, n)?;
            } else if let Some(delimiter) = interpolation
                && bytes[n..].starts_with(delimiter.open().as_bytes())
            {
                self.interpolation(delimiter)?;
            } else if c == b'\\' && bytes.get(n + 1).is_some_and(u8::is_ascii) {
                self.take(K::AttributeText, 2)?;
            } else {
                self.take(K::AttributeText, 1)?;
            }
        }
    }
}
