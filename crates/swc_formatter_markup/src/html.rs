//! HTML document and attribute microsyntax. The enclosing tag owns quotes.
use super::*;

impl<'a> Formatter<'a, '_> {
    // An Outlook conditional may span multiple comments. Only reflow
    // self-contained fragments. Unmatched markup must stay opaque.
    pub(super) fn conditional_comment(
        &self,
        raw: &'a str,
        break_delimiter: bool,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let Some((header, tail)) = raw.split_once("]>") else {
            w.literal_text(raw);
            return Ok(());
        };
        if tail == "<!-->" {
            w.text(header.trim_ascii_end());
            if break_delimiter {
                w.hard_line();
            }
            w.text("]><!-->");
            return Ok(());
        }
        let Some(body) = tail.strip_suffix("<![endif]-->") else {
            w.literal_text(raw);
            return Ok(());
        };
        let entries = syntax::parse(body, Dialect::Html, true);
        let (root, _) = split(&entries).unwrap();
        if entries.iter().any(|n| n.damaged)
            || siblings(root.children).any(|n| {
                matches!(n.kind, R(S::Element(_)))
                    && n.find(R(S::EndTag)).is_none()
                    && n.children
                        .last()
                        .is_some_and(|entry| entry.kind == T(K::TagEnd))
            })
        {
            w.literal_text(raw);
            return Ok(());
        }
        let inner = Formatter {
            source: body,
            options: SyntaxOptions {
                dialect: Dialect::Html,
                ..self.options
            },
            html_document: true,
            ..*self
        };
        let inline = self.options.html_whitespace_sensitivity != HtmlWhitespaceSensitivity::Ignore
            && !body.starts_with(space);
        let borrow_end = inline
            && !body.ends_with(space)
            && root
                .children
                .last()
                .is_some_and(|n| matches!(n.kind, T(K::VoidTagEnd | K::SelfClosingTagEnd)));
        w.group(false, |w| {
            w.text(header.trim_ascii_end());
            if !inline {
                w.text("]>");
            }
            w.indent(|w| {
                w.soft_line();
                if inline {
                    w.text("]>");
                }
                inner.conditional_children(root.children, borrow_end, w)
            })?;
            if !inline || borrow_end {
                w.soft_line();
            }
            if borrow_end {
                w.text("/>");
            }
            w.text("<![endif]-->");
            Ok(())
        })
    }

    // A comma can occur in the URL itself. Read through the first
    // whitespace before looking for a descriptor or the next candidate.
    pub(super) fn srcset(&self, mut value: &'a str, w: &mut Writer<'a>) -> bool {
        let mut candidates = Vec::new();
        let mut unit = None;
        let (mut longest_url, mut longest_integer) = (0, 0);
        value = value.trim_ascii_start();
        while !value.is_empty() {
            let (token, rest) = value.split_at(value.find(space).unwrap_or(value.len()));
            let (url, desc) = if let Some(url) = token.strip_suffix(',') {
                value = rest.trim_ascii_start();
                (url, "")
            } else {
                let (descriptor, tail) = rest.split_once(',').unwrap_or((rest, ""));
                value = tail.trim_ascii_start();
                (token, descriptor.trim_ascii())
            };
            if url.is_empty() || url.ends_with(',') {
                return false;
            }
            let digits = if let Some(suffix @ ('w' | 'h' | 'x')) = desc.chars().last() {
                let number = &desc[..desc.len() - 1];
                if unit.is_some_and(|previous| previous != suffix)
                    || number.is_empty()
                    || !number
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b == b'.' && suffix == 'x'))
                    || !number
                        .parse::<f64>()
                        .is_ok_and(|n| n > 0.0 && n.is_finite())
                {
                    return false;
                }
                unit = Some(suffix);
                number.find('.').unwrap_or(number.len())
            } else if desc.is_empty() {
                0
            } else {
                return false;
            };
            let length = url.encode_utf16().count();
            longest_url = longest_url.max(length);
            longest_integer = longest_integer.max(digits);
            candidates.push((url, desc, length, digits));
        }
        if candidates.is_empty() {
            return false;
        }
        // Align decimal points only when the containing group breaks.
        // Share one run of padding between all candidates.
        let padding = self
            .context
            .allocator()
            .alloc_str(&" ".repeat(longest_url + longest_integer));
        w.text("\"");
        w.group(false, |w| {
            w.indent(|w| {
                w.soft_line();
                for (i, (url, descriptor, len, digits)) in candidates.into_iter().enumerate() {
                    if i != 0 {
                        w.text(",");
                        w.line();
                    }
                    w.text(url);
                    if !descriptor.is_empty() {
                        w.space();
                        w.if_break(&padding[len + digits..]);
                        w.text(descriptor);
                    }
                }
            });
            w.soft_line();
        });
        w.text("\"");
        true
    }
}
pub(super) fn doctype<'a>(text: &'a str, w: &mut Writer<'a>) {
    let Some(body) = text.get(9..text.len().saturating_sub(1)).map(str::trim) else {
        w.literal_text(text);
        return;
    };
    if body.eq_ignore_ascii_case("html") {
        w.text("<!doctype html>");
    } else if body
        .get(..4)
        .is_some_and(|n| n.eq_ignore_ascii_case("html"))
        && body[4..].starts_with(space)
        && !body.contains('[')
    {
        w.text("<!DOCTYPE html");
        let mut rest = body[4..].trim_ascii_start();
        while !rest.is_empty() {
            let len = if rest.starts_with(['\'', '"']) {
                rest[1..].find(&rest[..1]).map_or(rest.len(), |i| i + 2)
            } else {
                rest.find(space).unwrap_or(rest.len())
            };
            w.space();
            w.text(&rest[..len]);
            rest = rest[len..].trim_ascii_start();
        }
        w.text(">");
    } else {
        w.literal_text(text);
    }
}

pub(super) fn allow<'a>(value: &'a str, w: &mut Writer<'a>) {
    w.text("\"");
    let mut declarations = value
        .split(';')
        .map(str::trim_ascii)
        .filter(|s| !s.is_empty())
        .peekable();
    if declarations.peek().is_some() {
        w.group(false, |w| {
            w.indent(|w| {
                w.soft_line();
                for (idx, declaration) in declarations.enumerate() {
                    if idx != 0 {
                        w.text(";");
                        w.line();
                    }
                    for (index, word) in declaration.split_ascii_whitespace().enumerate() {
                        if index != 0 {
                            w.space();
                        }
                        w.text(word);
                    }
                }
                w.if_break(";");
            });
            w.soft_line();
        });
    }
    w.text("\"");
}
pub(super) fn event_attribute(key: &str) -> bool {
    matches!(
        key,
        "onclick"
            | "ondblclick"
            | "onkeyup"
            | "onkeydown"
            | "onkeypress"
            | "onfocus"
            | "onblur"
            | "onchange"
            | "onload"
            | "onerror"
            | "oninput"
            | "onmouseover"
            | "onmouseout"
            | "onmousemove"
            | "onmousedown"
            | "onmouseup"
            | "onsubmit"
            | "onreset"
            | "onscroll"
            | "onresize"
            | "onselect"
            | "onabort"
            | "ontouchstart"
            | "ontouchend"
            | "onmouseenter"
            | "onmouseleave"
            | "oncontextmenu"
    )
}
