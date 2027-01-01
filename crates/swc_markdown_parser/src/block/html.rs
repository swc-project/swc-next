use super::visible;
use crate::{SourceLine, inline};

#[derive(Clone, Copy)]
pub(super) enum HtmlEnd {
    Marker(&'static str),
    RawTag,
    Blank,
    CompleteTag,
}
impl HtmlEnd {
    pub(super) fn closes_on(self, source: &str, line: SourceLine) -> bool {
        match self {
            Self::Marker(end) => line.content_text(source).contains(end),
            Self::RawTag => has_raw_end_tag(line.content_text(source)),
            Self::Blank | Self::CompleteTag => line.blank(source),
        }
    }
}

fn is_raw_tag_name(name: &str) -> bool {
    ["pre", "script", "style", "textarea"]
        .iter()
        .any(|tag| name.eq_ignore_ascii_case(tag))
}

fn has_raw_end_tag(text: &str) -> bool {
    text.match_indices("</").any(|(start, _)| {
        let tail = &text[start + 2..];
        let name_end = tail.bytes().take_while(u8::is_ascii_alphabetic).count();
        tail.as_bytes().get(name_end) == Some(&b'>') && is_raw_tag_name(&tail[..name_end])
    })
}

pub(super) fn complete_html_tag(source: &str, line: SourceLine) -> bool {
    visible(source, line, crate::Dialect::Markdown)
        .is_some_and(|line| is_standalone_html_tag(line.content_text(source)))
}

/// Whether a line at the start of a block would open a type 7 HTML block.
pub fn is_standalone_html_tag(text: &str) -> bool {
    matches!(html_mode(text), Some(HtmlEnd::CompleteTag))
}

/// Whether the start of this line opens an HTML block inside an existing paragraph.
pub fn html_interrupts_paragraph(line: &str) -> bool {
    html_mode(line).is_some_and(|mode| !matches!(mode, HtmlEnd::CompleteTag))
}

/// Whether a new line here can interrupt a paragraph under either CommonMark
/// or GFM. GFM additionally lists `source` in HTML block start condition 6.
pub fn html_interrupts_after_reflow(line: &str) -> bool {
    classify(line, true).is_some_and(|mode| !matches!(mode, HtmlEnd::CompleteTag))
}

pub(super) fn html_mode(s: &str) -> Option<HtmlEnd> {
    classify(s, false)
}

fn classify(s: &str, protect_gfm: bool) -> Option<HtmlEnd> {
    let rest = s.strip_prefix('<')?;
    for (open, close) in [("!--", "-->"), ("?", "?>"), ("![CDATA[", "]]>")] {
        if rest.starts_with(open) {
            return Some(HtmlEnd::Marker(close));
        }
    }
    if inline::starts_html_declaration(s) {
        return Some(HtmlEnd::Marker(">"));
    }
    let closing_tag = rest.strip_prefix('/');
    let name = closing_tag.unwrap_or(rest);
    let end = name
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-')
        .count();
    let (tag, tail) = name.split_at(end);
    let raw_boundary = matches!(tail.as_bytes().first(), None | Some(b'>' | b' ' | b'\t'));
    if tag.is_empty() || (!raw_boundary && !tail.starts_with("/>")) {
        return None;
    }
    if closing_tag.is_none() && is_raw_tag_name(tag) {
        // A raw opening tag also cannot start a type 7 block.
        return raw_boundary.then_some(HtmlEnd::RawTag);
    }
    const BLOCK: &[&str] = &[
        "address",
        "article",
        "aside",
        "base",
        "basefont",
        "blockquote",
        "body",
        "caption",
        "center",
        "col",
        "colgroup",
        "dd",
        "details",
        "dialog",
        "dir",
        "div",
        "dl",
        "dt",
        "fieldset",
        "figcaption",
        "figure",
        "footer",
        "form",
        "frame",
        "frameset",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "head",
        "header",
        "hr",
        "html",
        "iframe",
        "legend",
        "li",
        "link",
        "main",
        "menu",
        "menuitem",
        "nav",
        "noframes",
        "ol",
        "optgroup",
        "option",
        "p",
        "param",
        "search",
        "section",
        "summary",
        "table",
        "tbody",
        "td",
        "tfoot",
        "th",
        "thead",
        "title",
        "tr",
        "track",
        "ul",
    ];
    if BLOCK.iter().any(|name| tag.eq_ignore_ascii_case(name))
        || protect_gfm && tag.eq_ignore_ascii_case("source")
    {
        return Some(HtmlEnd::Blank);
    }
    // A complete standalone tag can start its own block, but cannot interrupt a paragraph.
    inline::html_tag(s.as_bytes())
        .ok()
        .filter(|&end| {
            s.as_bytes()[end..]
                .iter()
                .all(|byte| matches!(byte, b' ' | b'\t'))
        })
        .map(|_| HtmlEnd::CompleteTag)
}
