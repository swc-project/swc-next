use super::visible;
use crate::{SourceLine, inline};

#[derive(Clone, Copy)]
pub(super) enum HtmlEnd {
    Marker(&'static str),
    RawTag(&'static str),
    Blank,
    CompleteTag,
}
impl HtmlEnd {
    pub(super) fn closes_on(self, source: &str, line: SourceLine) -> bool {
        match self {
            Self::Marker(end) => line.content.text(source).contains(end),
            Self::RawTag(end) => line
                .content
                .text(source)
                .as_bytes()
                .windows(end.len())
                .any(|bytes| bytes.eq_ignore_ascii_case(end.as_bytes())),
            Self::Blank | Self::CompleteTag => line.blank(source),
        }
    }
}

pub(super) fn complete_html_tag(source: &str, line: SourceLine) -> bool {
    visible(source, line).is_some_and(|line| is_standalone_html_tag(line.content.text(source)))
}

/// Whether a line at the start of a block would open a type 7 HTML block.
pub fn is_standalone_html_tag(text: &str) -> bool {
    matches!(html_mode(text), Some(HtmlEnd::CompleteTag))
}

/// Whether the start of this line opens an HTML block inside an existing paragraph.
pub fn html_interrupts_paragraph(line: &str) -> bool {
    html_mode(line).is_some_and(|mode| !matches!(mode, HtmlEnd::CompleteTag))
}

pub(super) fn html_mode(s: &str) -> Option<HtmlEnd> {
    let rest = s.strip_prefix('<')?;
    for (open, close) in [("!--", "-->"), ("?", "?>"), ("![CDATA[", "]]>")] {
        if rest.starts_with(open) {
            return Some(HtmlEnd::Marker(close));
        }
    }
    if rest
        .strip_prefix('!')
        .and_then(|s| s.as_bytes().first())
        .is_some_and(u8::is_ascii_alphabetic)
    {
        return Some(HtmlEnd::Marker(">"));
    }
    let name = rest.strip_prefix('/').unwrap_or(rest);
    let end = name
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-')
        .count();
    if end == 0
        || name
            .as_bytes()
            .get(end)
            .is_some_and(|b| !matches!(b, b'>' | b' ' | b'\t' | b'/'))
    {
        return None;
    }
    let tag = &name[..end];
    if !rest.starts_with('/') {
        for (raw, closing) in [
            ("pre", "</pre>"),
            ("script", "</script>"),
            ("style", "</style>"),
            ("textarea", "</textarea>"),
        ] {
            if tag.eq_ignore_ascii_case(raw) {
                return Some(HtmlEnd::RawTag(closing));
            }
        }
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
        "hgroup",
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
    if BLOCK.iter().any(|name| tag.eq_ignore_ascii_case(name)) {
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
