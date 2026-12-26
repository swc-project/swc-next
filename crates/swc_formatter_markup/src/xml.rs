//! XML character data includes the whitespace between child elements.
//! Only markup itself can acquire layout breaks in strict mode.
use super::*;

// A descendant can restore normal processing even inside a preserved subtree.
pub(super) fn preserve_space(value: Option<&str>, inherited: bool) -> bool {
    match value {
        Some("preserve") => true,
        Some("default") => false,
        _ => inherited,
    }
}

pub(super) enum Content {
    Text,
    Guest(&'static str),
    Mixed { preserve: bool },
}

pub(super) fn content(
    tag: Node<'_>,
    nodes: &[syntax::Entry],
    source: &str,
    inherited: bool,
) -> Content {
    let preserve = || {
        let space = tag.attribute_matching(source, |key| key == "xml:space");
        preserve_space(space, inherited)
    };
    if matches!(nodes, [entry] if entry.kind == T(K::Text)) {
        if let Some(language) = xml_language(tag, source)
            && !preserve()
        {
            return Content::Guest(language);
        }
        return Content::Text;
    }
    Content::Mixed {
        preserve: preserve(),
    }
}

// Only elements can be formatted in mixed content. Text and other comments
// cannot consume a directive protecting the next element.
pub(super) fn elements<'t>(
    nodes: &'t [syntax::Entry],
    source: &'t str,
) -> impl Iterator<Item = Node<'t>> {
    let mut in_range = false;
    let mut ignore_next = false;
    siblings(nodes).filter(move |node| {
        match node.comment(source) {
            Some("prettier-ignore-start") => in_range = true,
            Some("prettier-ignore-end") => in_range = false,
            Some("prettier-ignore") => ignore_next = true,
            _ => {}
        }
        matches!(node.kind, R(S::Element(_)))
            && !in_range
            && !std::mem::take(&mut ignore_next)
            && !node.damaged
    })
}

impl<'a> Formatter<'a, '_> {
    fn xml_guest(
        &self,
        language: &str,
        contents: &'a str,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        if !contents.trim_ascii().is_empty()
            && let Some(doc) =
                self.guest(language, self.dedent_prose(contents), InputKind::Document)?
            && !doc.is_empty()
            && !doc.any_text(|s| s.contains(['<', '&']) || s.contains("]]>"))
        {
            w.literal_line();
            w.dedent_to_root(|w| w.write_doc(&doc.replace_end_of_line()));
            w.hard_line();
        } else {
            w.literal_text(contents);
        }
        Ok(())
    }

    pub(super) fn xml_children(
        &self,
        tag: Node<'_>,
        nodes: &[syntax::Entry],
        contents: &'a str,
        inherited: bool,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let preformatted = match content(tag, nodes, self.source, inherited) {
            Content::Text => {
                w.literal_text(contents);
                return Ok(());
            }
            Content::Guest(language) => return self.xml_guest(language, contents, w),
            Content::Mixed { preserve } => preserve,
        };
        w.indent(|w| {
            let mut start = tag.span.end as usize;
            for node in elements(nodes, self.source) {
                w.literal_text(&self.source[start..node.span.start as usize]);
                self.element(
                    node,
                    Position {
                        preformatted,
                        ..Position::default()
                    },
                    w,
                )?;
                start = node.span.end as usize;
            }
            w.literal_text(&self.source[start..tag.span.end as usize + contents.len()]);
            Ok(())
        })
    }
}

fn xml_language(tag: Node<'_>, source: &str) -> Option<&'static str> {
    match tag.tag_name(source) {
        "javascript" => Some("js"),
        "yaml" => Some("yaml"),
        "json" => Some("json"),
        "script" => match tag.attribute_matching(source, |key| key == "type")? {
            "text/javascript" => Some("js"),
            "text/typescript" => Some("ts"),
            _ => None,
        },
        "style" if tag.attribute_matching(source, |key| key == "type") == Some("text/css") => {
            Some("css")
        }
        _ => None,
    }
}

pub(super) fn attribute<'a>(raw: &'a str, key: &'a str, value: &'a str, w: &mut Writer<'a>) {
    // XML preserves names and quotes. An ASCII attribute without spaces
    // around '=' can be written as one span with the same display width.
    let text = if raw.len() == key.len() + 1 + value.len() && raw.is_ascii() {
        raw
    } else {
        w.text(key);
        w.text("=");
        value
    };
    // A newline inside a quoted value is data, not a layout break.
    if text.contains('\r') {
        w.text(text.replace("\r\n", "\n").replace('\r', "\n"));
    } else {
        w.text(text);
    }
}

fn quoted(source: &str) -> Option<(&str, &str)> {
    let source = source.trim_ascii_start();
    let quote = source.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    let end = source[1..].find(quote)? + 2;
    Some(source.split_at(end))
}

pub(super) fn declaration<'a>(raw: &'a str, w: &mut Writer<'a>) {
    if let Some(body) = raw.strip_prefix("<?xml").and_then(|s| s.strip_suffix("?>"))
        && body.starts_with(space)
    {
        // The XML declaration has at most three pseudo-attributes. Validate
        // the complete declaration before emitting any part of it.
        let mut rest = body.trim_ascii();
        let mut attrs = [("", ""); 3];
        let mut count = 0;
        while !rest.is_empty() && count < attrs.len() {
            let Some((name, value)) = rest.split_once('=') else {
                break;
            };
            let name = name.trim_ascii_end();
            let Some((value, tail)) = quoted(value) else {
                break;
            };
            if !matches!(name, "version" | "encoding" | "standalone")
                || !tail.is_empty() && !tail.starts_with(space)
            {
                break;
            }
            attrs[count] = (name, value);
            count += 1;
            rest = tail.trim_ascii_start();
        }
        if rest.is_empty() && count > 0 {
            w.group(false, |w| {
                w.text("<?xml");
                w.indent(|w| {
                    for &(name, value) in &attrs[..count] {
                        w.line();
                        w.text(name);
                        w.text("=");
                        w.text(value);
                    }
                });
                w.line();
                w.text("?>");
            });
            return;
        }
    }
    // Never tokenize the internal DTD subset as a sequence of identifiers.
    if let Some(body) = raw
        .strip_prefix("<!DOCTYPE")
        .and_then(|s| s.strip_suffix('>'))
        && body.starts_with(space)
        && !body.contains('[')
        && let Some((name, rest)) = body.trim_ascii().split_once(space)
        && let Some((kind, value)) = rest.trim_ascii_start().split_once(space)
        && matches!(kind, "PUBLIC" | "SYSTEM")
        && let Some((first, rest)) = quoted(value)
    {
        let second = if kind == "PUBLIC" {
            quoted(rest)
                .filter(|(_, tail)| tail.trim_ascii().is_empty())
                .map(|(value, _)| value)
        } else {
            None
        };
        if second.is_some() || kind == "SYSTEM" && rest.is_empty() {
            w.text("<!DOCTYPE ");
            w.text(name);
            w.space();
            w.group(false, |w| {
                w.group(false, |w| {
                    w.text(kind);
                    w.indent(|w| {
                        w.line();
                        w.text(first);
                    });
                });
                if let Some(second) = second {
                    w.indent(|w| {
                        w.line();
                        w.text(second);
                    });
                }
            });
            w.text(">");
            return;
        }
    }
    w.literal_text(raw);
}
