//! HTML element categories, end-tag omission and foreign content.

use std::borrow::Cow;

use super::{
    AttributeSyntax, ChildNamespace, Content, Context, Element, Grammar, Namespace, Open, Parser,
    S, TagSyntax, TrailingSlash, space,
};

pub(super) struct Html {
    pub(super) root: S,
}

impl Grammar for Html {
    const ROOT: Context = Context {
        namespace: ChildNamespace::Inherit(Namespace::Html),
        literal: true,
    };
    const ATTRIBUTES: AttributeSyntax = AttributeSyntax {
        trailing_slash: TrailingSlash::Value,
        ..AttributeSyntax::PLAIN
    };

    fn tag_syntax(&self) -> TagSyntax {
        TagSyntax::Html
    }

    fn closes(&self, open: &str, next: &str) -> bool {
        closes_in_html(open, next)
    }

    fn omitted_start(&self, name: &str, stack: &[Open<'_>]) -> Option<usize> {
        if self.root != S::Document {
            return None;
        }
        omitted_start(name, stack)
    }
}

/// Document wrappers can omit just their start tag. Close any optional
/// descendants before emitting the written end tag, without inventing a DOM.
pub(super) fn omitted_start(name: &str, stack: &[Open<'_>]) -> Option<usize> {
    let depth = if name.eq_ignore_ascii_case("html") {
        0
    } else if name.eq_ignore_ascii_case("head") || name.eq_ignore_ascii_case("body") {
        usize::from(matches!(stack.first(),
            Some(Open::Element { name, .. }) if name.eq_ignore_ascii_case("html")))
    } else {
        return None;
    };
    let tail = &stack[depth..];
    if !tail.is_empty() && name.eq_ignore_ascii_case("head") {
        return None;
    }
    tail.iter()
        .all(|f| matches!(f, Open::Element { optional: true, .. }))
        .then_some(depth)
}

pub(super) fn element(name: &str, parent: ChildNamespace, syntax: TagSyntax) -> Element<'_> {
    let fold = syntax == TagSyntax::Html || parent == ChildNamespace::Inherit(Namespace::Svg);
    let key = tag_key(name, fold);
    let namespace = parent.resolve(&key);
    Element {
        namespace,
        content: content(namespace, &key, syntax),
        key,
    }
}

impl<E, T: FnMut(crate::Event) -> Result<(), E>> Parser<'_, T> {
    pub(super) fn close_optional(&mut self, next: &str, grammar: &impl Grammar) -> Result<(), E> {
        let html = grammar.tag_syntax() == TagSyntax::Html;
        while let Some((top, parents)) = self.stack.split_last() {
            let Some(name) = optional_name(top) else {
                break;
            };
            let open = tag_key(name, html);
            // A paragraph can omit its end tag at the end of a list item or
            // table cell. Only its direct parent can supply that boundary.
            let closes = grammar.closes(&open, next)
                || html
                    && open == "p"
                    && parents
                        .last()
                        .and_then(optional_name)
                        .is_some_and(|parent| grammar.closes(&tag_key(parent, true), next));
            if !closes {
                break;
            }
            self.pop();
            self.end(S::Element(Namespace::Html))?;
        }
        Ok(())
    }
}

fn optional_name<'a>(frame: &Open<'a>) -> Option<&'a str> {
    match *frame {
        Open::Element {
            name,
            optional: true,
            ..
        } => Some(name),
        _ => None,
    }
}

fn tag_key(name: &str, fold: bool) -> Cow<'_, str> {
    // Uppercase component names such as <Input> do not inherit HTML
    // void-element rules. Only built-in names need ASCII folding.
    if fold && name.len() <= 16 && name.bytes().any(|c| c.is_ascii_uppercase()) {
        return Cow::Owned(name.to_ascii_lowercase());
    }
    Cow::Borrowed(name)
}

fn content(ns: Namespace, name: &str, syntax: TagSyntax) -> Content {
    if ns != Namespace::Html {
        return match (ns, name) {
            (Namespace::Svg, "script" | "style") => Content::Raw,
            _ => Content::Normal,
        };
    }
    match name {
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta"
        | "source" | "track" | "wbr" | "param" => Content::Void,
        "basefont" | "bgsound" | "frame" | "keygen" if syntax == TagSyntax::Html => Content::Void,
        "caption" | "rb" | "rtc" if syntax == TagSyntax::Html => Content::Optional,
        "script" if syntax == TagSyntax::Html => Content::Script,
        "html" | "head" | "body" | "li" | "dt" | "dd" | "p" | "rt" | "rp" | "optgroup"
        | "option" | "colgroup" | "thead" | "tbody" | "tfoot" | "tr" | "td" | "th" => {
            Content::Optional
        }
        "script" | "style" | "iframe" | "noembed" | "noframes" | "xmp" => Content::Raw,
        "title" | "textarea" => Content::Rcdata,
        "plaintext" => Content::Plaintext,
        _ => Content::Normal,
    }
}

pub(super) fn closes_in_html(open: &str, next: &str) -> bool {
    match open {
        "head" => !matches!(
            next,
            "base"
                | "basefont"
                | "bgsound"
                | "link"
                | "meta"
                | "title"
                | "noscript"
                | "noframes"
                | "script"
                | "style"
                | "template"
        ),
        "rb" | "rt" | "rp" => matches!(next, "rb" | "rt" | "rp" | "rtc"),
        "rtc" => matches!(next, "rb" | "rtc"),
        "p" if matches!(next, "dialog" | "xmp") => true,
        _ => closes(open, next),
    }
}

pub(super) fn closes(open: &str, next: &str) -> bool {
    match open {
        "li" => next == "li",
        "dt" | "dd" => matches!(next, "dt" | "dd"),
        "rt" | "rp" => matches!(next, "rt" | "rp"),
        "option" => matches!(next, "option" | "optgroup" | "hr"),
        "optgroup" => matches!(next, "optgroup" | "hr"),
        "caption" => matches!(
            next,
            "caption" | "col" | "colgroup" | "thead" | "tbody" | "tfoot" | "tr"
        ),
        "colgroup" => !matches!(next, "col" | "template"),
        "thead" | "tbody" => matches!(next, "tbody" | "tfoot"),
        "tr" => matches!(next, "tr" | "tbody" | "tfoot"),
        "td" | "th" => matches!(next, "td" | "th" | "tr" | "tbody" | "tfoot"),
        "p" => matches!(
            next,
            "address"
                | "article"
                | "aside"
                | "blockquote"
                | "details"
                | "div"
                | "dl"
                | "fieldset"
                | "figcaption"
                | "figure"
                | "footer"
                | "form"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "header"
                | "hgroup"
                | "hr"
                | "main"
                | "menu"
                | "nav"
                | "ol"
                | "p"
                | "pre"
                | "search"
                | "section"
                | "table"
                | "ul"
        ),
        _ => false,
    }
}

/// In double-escaped script data the first matching end tag switches
/// back to escaped text. Only a subsequent end tag can close the element.
pub(super) fn script_len(text: &str) -> usize {
    enum State {
        Data,
        Escaped,
        DoubleEscaped,
    }
    let mut state = State::Data;
    let bytes = text.as_bytes();
    for i in memchr::memchr2_iter(b'<', b'>', bytes) {
        if bytes[i] == b'>' {
            if bytes[..i].ends_with(b"--") {
                state = State::Data;
            }
            continue;
        }
        let tail = &bytes[i + 1..];
        if matches!(state, State::Data) && tail.starts_with(b"!--") {
            state = State::Escaped;
            continue;
        }
        let closing = tail.starts_with(b"/");
        let tag = &tail[usize::from(closing)..];
        let Some((name, &[end, ..])) = tag.split_at_checked(b"script".len()) else {
            continue;
        };
        if !name.eq_ignore_ascii_case(b"script") || !(space(end) || matches!(end, b'/' | b'>')) {
            continue;
        }
        match (&state, closing) {
            (State::DoubleEscaped, true) => state = State::Escaped,
            (_, true) => return i,
            (State::Escaped, false) => state = State::DoubleEscaped,
            _ => {}
        }
    }
    bytes.len()
}
