//! Astro component tags and embedded content.
use super::*;

pub(super) fn doctype<'a>(source: &'a str, w: &mut Writer<'a>) {
    if let Some(tail) = source
        .get(9..)
        .and_then(|s| s.trim_start().strip_suffix('>'))
        && tail
            .get(..4)
            .is_some_and(|s| s.eq_ignore_ascii_case("html"))
    {
        w.text("<!doctype html");
        w.text(&tail[4..]);
        w.text(">");
    } else {
        w.literal_text(source);
    }
}

impl<'a> Formatter<'a, '_> {
    pub(super) fn astro_self_closing(&self, tag: Node<'_>) -> bool {
        let name = tag.tag_name(self.source);
        if matches!(name, "script" | "style") {
            return false;
        }
        name.starts_with(char::is_uppercase)
            || name.contains('.')
            || tag.attribute(self.source, "set:html").is_some()
            || tag.attribute(self.source, "set:text").is_some()
    }

    pub(super) fn astro_sass(&self, raw: &'a str) -> Doc<'a> {
        let text = self
            .dedent_prose(raw)
            .trim_start_matches(['\r', '\n'])
            .trim_ascii_end();
        let mut w = Writer::new(self.context.allocator());
        let mut blank = false;
        for (i, line) in text.lines().enumerate() {
            if line.trim_ascii().is_empty() {
                blank = true;
                continue;
            }
            if i > 0 {
                w.hard_line();
            }
            if blank {
                w.hard_line();
            }
            w.text(line);
            blank = false;
        }
        w.finish()
    }
}

// In Astro an explicit space at an inline boundary must survive a line break.
pub(super) fn content_edges(
    contents: &str,
    adjacent_text: bool,
) -> (children::Edge, children::Edge) {
    use children::Edge;
    let start = contents.trim_start_matches([' ', '\t']);
    let end = contents.trim_end_matches([' ', '\t']);
    // Wrapping an inline link against adjacent prose can insert a visible
    // space before the next word or punctuation.
    let tight = if adjacent_text {
        Edge::None
    } else {
        Edge::Soft
    };
    let lead = if start.len() < contents.len() && !start.starts_with(['\r', '\n']) {
        Edge::AstroLeading
    } else {
        tight
    };
    let tail = if end.len() < contents.len() && !end.ends_with(['\r', '\n']) {
        Edge::AstroTrailing
    } else {
        tight
    };
    (lead, tail)
}

pub(super) fn class_names<'a>(value: &'a str, w: &mut Writer<'a>) {
    for (i, line) in value.trim_ascii().lines().enumerate() {
        let names = line.trim_ascii_start();
        if i > 0 {
            w.literal_line();
            w.text(&line[..line.len() - names.len()]);
        }
        for (idx, word) in names.split_ascii_whitespace().enumerate() {
            if idx > 0 {
                w.space();
            }
            w.text(word);
        }
    }
}
