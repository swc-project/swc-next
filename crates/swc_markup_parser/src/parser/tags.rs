use std::borrow::Cow;

use super::{
    Attributes, ChildNamespace, Context, Error, Grammar, K, Namespace, Open, Parser, S, scan_name,
    space,
};

/// The spelling rules for a tag are independent of its namespace.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum TagSyntax {
    Html,
    Component,
    /// Preserve component names but match end tags ignoring ASCII case.
    CaseInsensitiveComponent,
    Fragment,
    Strict,
}

impl TagSyntax {
    fn starts_name(self, c: u8) -> bool {
        c.is_ascii_alphabetic()
            || (self == Self::Fragment && c == b'>')
            || (self != Self::Html && (matches!(c, b'_' | b':' | b'$') || !c.is_ascii()))
    }

    fn ignores_case(self) -> bool {
        matches!(self, Self::Html | Self::CaseInsensitiveComponent)
    }

    fn same(self, a: &[u8], b: &[u8]) -> bool {
        if self.ignores_case() {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Content {
    Normal,
    Void,
    Optional,
    Raw,
    Script,
    Rcdata,
    Plaintext,
}

pub(super) struct Element<'a> {
    /// Normalized once for element classification and child namespaces.
    pub(super) key: Cow<'a, str>,
    pub(super) namespace: Namespace,
    pub(super) content: Content,
}

impl<'a, E, T: FnMut(crate::Event) -> Result<(), E>> Parser<'a, T> {
    pub(super) fn markup<G: Grammar>(&mut self, grammar: &mut G) -> Result<bool, E> {
        let rest = self.rest_bytes();
        match rest.get(1) {
            Some(b'/') => self.end_tag(grammar)?,
            Some(b'!') if rest.starts_with(b"<!--") => {
                self.delimited(K::Comment, 4, "-->", Error::UnterminatedComment)?;
            }
            Some(b'!') if rest.starts_with(b"<![CDATA[") => {
                self.delimited(K::Cdata, 9, "]]>", Error::UnterminatedCdata)?;
            }
            Some(b'!') => {
                if let Some(doctype) = self.declaration()?
                    && self.stack.is_empty()
                {
                    grammar.doctype(doctype);
                }
            }
            Some(b'?') => {
                // HTML ends at the first '>'. The preceding '?' is optional.
                let end = if grammar.tag_syntax() == TagSyntax::Html {
                    ">"
                } else {
                    "?>"
                };
                self.delimited(
                    K::ProcessingInstruction,
                    2,
                    end,
                    Error::UnterminatedDeclaration,
                )?;
            }
            Some(&c) if grammar.tag_syntax().starts_name(c) => self.start_tag(grammar)?,
            _ => {
                if grammar.tag_syntax() == TagSyntax::Strict {
                    self.error(Error::InvalidTag)?;
                }
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn at_tag_end(&self) -> bool {
        self.source.as_bytes().get(self.pos) == Some(&b'>')
    }

    pub(super) fn start_tag<G: Grammar>(&mut self, grammar: &mut G) -> Result<(), E> {
        let name = scan_name(&self.rest()[1..]);
        let parent_ns = self.context.namespace;
        let element = grammar.element(name, parent_ns);
        if parent_ns == ChildNamespace::Inherit(Namespace::Html) {
            self.close_optional(&element.key, grammar)?;
        }
        let syntax = grammar.tag_syntax();
        let parent = self.context;
        let Element {
            namespace, content, ..
        } = element;
        let kind = S::Element(namespace);
        self.start(kind)?;
        self.start(S::StartTag)?;
        self.take(K::TagOpen, 1)?;
        self.take(K::TagName, name.len())?;
        // A tag name cannot consume a slash. Only an attribute can
        // leave an already consumed self-closing slash before '>'.
        let attrs = if self.at_tag_end() {
            Attributes::default()
        } else {
            let attr_syntax = G::attribute_syntax(name, self.stack.is_empty());
            let attrs = self.attributes::<G>(attr_syntax, parent.literal)?;
            if let Some(n) = attr_syntax.self_closing_len(self.source, self.pos) {
                self.take(K::SelfClosingTagEnd, n)?;
                self.end(S::StartTag)?;
                return self.end(kind);
            }
            if !self.at_tag_end() {
                self.error(Error::InvalidTag)?;
                self.end(S::StartTag)?;
                return self.end(kind);
            }
            attrs
        };
        if content == Content::Void {
            self.take(K::VoidTagEnd, 1)?;
            self.end(S::StartTag)?;
            return self.end(kind);
        }
        self.take(K::TagEnd, 1)?;
        self.end(S::StartTag)?;
        if content == Content::Plaintext && syntax == TagSyntax::Html {
            self.take(K::RawText, self.rest().len())?;
            return self.end(kind);
        }
        let children = Context {
            namespace: super::foreign::children(namespace, &element.key, attrs.html_annotation),
            literal: parent.literal || attrs.literal,
        };
        let raw = grammar.raw(name, self.stack.is_empty(), &attrs);
        if content == Content::Rcdata && !raw {
            // RCDATA can only end at its own HTML end tag. Consume that
            // match here, without applying component name rules a second time.
            self.rcdata(name, G::INTERPOLATION.filter(|_| !children.literal))?;
            if self.rest().is_empty() {
                self.error(Error::UnclosedElement)?;
            } else {
                self.end_tag_tokens(name.len(), true)?;
            }
            return self.end(kind);
        }
        self.stack.push(Open::Element {
            name,
            namespace,
            optional: content == Content::Optional,
            parent: std::mem::replace(&mut self.context, children),
        });

        if content == Content::Script {
            self.take(K::RawText, super::html::script_len(self.rest()))?;
        } else if content == Content::Raw || raw {
            self.take(K::RawText, Self::raw_len(self.rest(), name, syntax))?;
        }
        Ok(())
    }

    fn end_tag(&mut self, grammar: &impl Grammar) -> Result<(), E> {
        let bytes = &self.rest_bytes()[2..];
        // The innermost element already gives us the expected name and its
        // length. Scan an independent name only for other closing tags.
        let (len, matched) = match self.stack.last() {
            Some(Open::Element { name, .. }) if matches_end_tag(bytes, name, grammar) => {
                (name.len(), true)
            }
            _ => self.scan_end_tag(grammar)?,
        };
        self.end_tag_tokens(len, false)?;
        if matched && let Open::Element { namespace, .. } = self.pop() {
            self.end(S::Element(namespace))?;
        }
        Ok(())
    }

    // Locate an ancestor, an omitted start tag, or an unexpected end tag.
    #[cold]
    fn scan_end_tag(&mut self, grammar: &impl Grammar) -> Result<(usize, bool), E> {
        let name = scan_name(&self.rest()[2..]);
        let syntax = grammar.tag_syntax();
        let target = self.stack.iter().rposition(|frame| {
            matches!(frame, Open::Element { name: open, .. }
                if syntax.same(open.as_bytes(), name.as_bytes()))
        });
        if let Some(index) = target {
            self.unwind(index + 1)?;
            return Ok((name.len(), true));
        }
        if let Some(depth) = grammar.omitted_start(name, &self.stack) {
            self.unwind(depth)?;
        } else {
            self.error(Error::UnexpectedEndTag)?;
        }
        Ok((name.len(), false))
    }

    #[inline]
    fn end_tag_tokens(&mut self, name_len: usize, rcdata: bool) -> Result<(), E> {
        self.end_tag_prefix(name_len)?;
        self.finish_end_tag(rcdata)
    }

    fn end_tag_prefix(&mut self, name_len: usize) -> Result<(), E> {
        self.start(S::EndTag)?;
        self.take(K::TagOpen, 2)?;
        self.take(K::TagName, name_len)
    }

    fn finish_end_tag(&mut self, rcdata: bool) -> Result<(), E> {
        if self.at_tag_end() || self.end_tag_suffix(rcdata)? {
            self.take(K::TagEnd, 1)?;
        }
        self.end(S::EndTag)
    }

    /// Consume whitespace or a malformed suffix, leaving any '>' for the caller.
    #[cold]
    #[inline(never)]
    fn end_tag_suffix(&mut self, rcdata: bool) -> Result<bool, E> {
        self.whitespace()?;
        if self.at_tag_end() {
            return Ok(true);
        }
        // Once the RCDATA terminator matched, its whitespace-separated
        // suffix belongs to the delimiter, even if it contains '<'.
        if rcdata && let Some(n) = self.rest().find('>') {
            self.take(K::Invalid, n)?;
            return Ok(true);
        }
        self.error(Error::InvalidTag)?;
        let n = self.rest().find(['<', '>']).unwrap_or(self.rest().len());
        self.take(K::Invalid, n)?;
        Ok(self.at_tag_end())
    }

    pub(super) fn rcdata_end(&self, start: usize, name: &str) -> usize {
        start + Self::raw_len(&self.source[start..], name, TagSyntax::Html)
    }

    fn raw_len(text: &str, name: &str, syntax: TagSyntax) -> usize {
        let bytes = text.as_bytes();
        memchr::memchr_iter(b'<', bytes)
            .find(|&i| {
                let Some(tail) = bytes[i..].strip_prefix(b"</") else {
                    return false;
                };
                let Some((candidate, tail)) = tail.split_at_checked(name.len()) else {
                    return false;
                };
                syntax.same(candidate, name.as_bytes())
                    && tail.first().is_some_and(|&b| b == b'>' || space(b))
            })
            .unwrap_or(bytes.len())
    }
}

// A spelling match needs no case conversion or grammar lookup. The
// token emitter consumes whitespace after the name in either path.
#[inline]
fn matches_end_tag(bytes: &[u8], name: &str, grammar: &impl Grammar) -> bool {
    let Some((candidate, suffix)) = bytes.split_at_checked(name.len()) else {
        return false;
    };
    suffix.first().is_some_and(|&b| b == b'>' || space(b))
        && (candidate == name.as_bytes()
            || grammar.tag_syntax().ignores_case()
                && candidate.eq_ignore_ascii_case(name.as_bytes()))
}
