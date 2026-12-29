//! Vue single-file components, templates and directives in HTML documents.

use super::{
    AttributeSyntax, Attributes, ChildNamespace, Element, Grammar, Interpolation, Open, Parser, S,
    TagSyntax, html, space,
};

pub(super) enum Vue {
    Undecided,
    Sfc,
    Template,
    Html,
}

impl Vue {
    pub(super) fn new(root: S) -> Self {
        if root == S::Document {
            Self::Undecided
        } else {
            Self::Template
        }
    }
}

impl Grammar for Vue {
    const INTERPOLATION: Option<Interpolation> = Some(Interpolation::Vue);
    const ATTRIBUTES: AttributeSyntax = html::Html::ATTRIBUTES;

    fn tag_syntax(&self) -> TagSyntax {
        match self {
            Self::Html => TagSyntax::Html,
            Self::Undecided | Self::Sfc | Self::Template => TagSyntax::CaseInsensitiveComponent,
        }
    }

    fn doctype(&mut self, name: &str) {
        if matches!(self, Self::Undecided) && name.eq_ignore_ascii_case("html") {
            *self = Self::Html;
        }
    }

    fn element<'a>(&mut self, name: &'a str, parent: ChildNamespace) -> Element<'a> {
        // Only the first element can select HTML mode. Later root elements
        // named html are custom SFC blocks and keep their raw contents.
        if matches!(self, Self::Undecided) {
            *self = if name.eq_ignore_ascii_case("html") {
                Self::Html
            } else {
                Self::Sfc
            };
        }
        html::element(name, parent, self.tag_syntax())
    }

    fn closes(&self, open: &str, next: &str) -> bool {
        matches!(self, Self::Html) && html::closes_in_html(open, next)
    }

    fn omitted_start(&self, name: &str, stack: &[Open<'_>]) -> Option<usize> {
        match self {
            Self::Html => html::omitted_start(name, stack),
            _ => None,
        }
    }

    fn template<E, T: FnMut(crate::Event) -> Result<(), E>>(
        &mut self,
        p: &mut Parser<'_, T>,
    ) -> Result<bool, E> {
        if !p.rest().starts_with("{{") {
            return Ok(false);
        }
        p.interpolation(Interpolation::Vue)?;
        Ok(true)
    }

    fn attribute_name(text: &str) -> &str {
        // Quotes can be part of a dynamic directive argument. Vue also
        // retains them when recovering an ordinary attribute name.
        let len = text
            .bytes()
            .take_while(|&b| !space(b) && !matches!(b, b'/' | b'>' | b'<' | b'='))
            .count();
        &text[..len]
    }

    fn directive(attrs: &mut Attributes, name: &str, tail: &str) -> bool {
        if !name.starts_with("v-") && !name.starts_with([':', '@', '#', '.']) {
            return false;
        }
        // v-pre applies to the entire opening tag. Look ahead only on the
        // first directive, before committing to its role.
        if !attrs.checked_pre {
            attrs.checked_pre = true;
            attrs.literal = name == "v-pre" || has_v_pre(tail);
        }
        !attrs.literal || name == "v-pre"
    }

    fn attribute_value(attrs: &mut Attributes, name: &str, value: Option<&[u8]>) {
        if name == "lang" {
            attrs.preprocessor =
                value.is_some_and(|v| !v.is_empty() && !v.eq_ignore_ascii_case(b"html"));
        }
    }

    fn raw(&self, name: &str, at_root: bool, attrs: &Attributes) -> bool {
        matches!(self, Self::Sfc) && at_root && (name != "template" || attrs.preprocessor)
    }
}

/// Vue consumes the mismatching character of a partial RCDATA end tag
/// as text. Only another '<' restarts the match at that character.
pub(super) fn rcdata_delimiter(bytes: &[u8], name: &str) -> Option<usize> {
    let mut pos = 0;
    while let Some(next) = memchr::memchr3(b'<', b'&', b'{', &bytes[pos..]) {
        pos += next;
        if bytes[pos] != b'<' {
            return Some(pos);
        }
        pos += 1;
        for expected in std::iter::once(b'/').chain(name.bytes()) {
            let &actual = bytes.get(pos)?;
            if actual == b'<' {
                break;
            }
            pos += 1;
            if !actual.eq_ignore_ascii_case(&expected) {
                break;
            }
        }
    }
    None
}

fn has_v_pre(mut tail: &str) -> bool {
    while let Some(i) = memchr::memchr3(b'>', b'"', b'\'', tail.as_bytes()) {
        let part = &tail.as_bytes()[..i];
        if memchr::memchr_iter(b'v', part).any(|p| {
            p > 0
                && space(part[p - 1])
                && part[p..].strip_prefix(b"v-pre").is_some_and(|rest| {
                    rest.first()
                        .is_none_or(|&c| space(c) || matches!(c, b'/' | b'='))
                })
        }) {
            return true;
        }
        let quote = tail.as_bytes()[i];
        if quote == b'>' {
            break;
        }
        let Some(n) = memchr::memchr(quote, &tail.as_bytes()[i + 1..]) else {
            break;
        };
        tail = &tail[i + 2 + n..];
    }
    false
}
