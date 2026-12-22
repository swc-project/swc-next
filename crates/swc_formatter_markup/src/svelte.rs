//! Svelte-specific tag syntax.
use super::*;

pub(super) fn preserve_whitespace(root: Node<'_>, source: &str) -> bool {
    siblings(root.children)
        .find_map(|node| {
            let tag = node.find(R(S::StartTag))?;
            if tag.tag_name(source) != "svelte:options" {
                return None;
            }
            tag.attribute(source, "preserveWhitespace")
        })
        .is_some_and(|s| s != "{false}")
}

pub(super) fn class_names<'a>(value: &'a str, w: &mut Writer<'a>) {
    let mut blank = false;
    for (index, line) in value.split('\n').enumerate() {
        if index != 0 {
            if blank {
                w.literal_line_with_indent();
            } else {
                w.hard_line();
            }
        }
        blank = line.trim_ascii().is_empty();
        for (i, name) in line.split_ascii_whitespace().enumerate() {
            if i != 0 {
                w.space();
            }
            w.text(name);
        }
    }
}
