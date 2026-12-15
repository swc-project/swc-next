//! Keep the next property or value intact while the parser still validates
//! every token. Range selection must see the same boundaries as the printer.

use swc_next_json_parser::{Event, EventKind::*, span_text};

use super::ends_line_after;

#[derive(Default)]
pub(super) enum Ignore {
    #[default]
    Off,
    Pending,
    Value {
        first: Event,
        depth: u32,
    },
}

pub(super) enum Action {
    Format,
    Skip,
    Verbatim(Event),
}

impl Ignore {
    pub(super) fn in_value(&self) -> bool {
        matches!(self, Self::Value { .. })
    }

    pub(super) fn observe(&mut self, source: &str, event: Event) -> Action {
        if !self.in_value() && matches!(event.kind, LineComment | BlockComment) {
            if is_directive(source, event) {
                *self = Self::Pending;
            }
            return Action::Format;
        }
        if matches!(self, Self::Pending) {
            if matches!(event.kind, Comma | Colon | ObjectEnd | ArrayEnd) {
                *self = Self::Off;
                return Action::Format;
            }
            *self = Self::Value {
                first: event,
                depth: 0,
            };
        }
        let Self::Value { first, depth } = self else {
            return Action::Format;
        };
        match event.kind {
            ObjectStart | ArrayStart => *depth += 1,
            ObjectEnd | ArrayEnd => *depth -= 1,
            Key | Colon | Comma | LineComment | BlockComment => return Action::Skip,
            _ => {}
        }
        if *depth != 0 {
            return Action::Skip;
        }
        let first = *first;
        *self = Self::Off;
        Action::Verbatim(first)
    }
}

pub(super) fn is_directive(source: &str, comment: Event) -> bool {
    let text = span_text(source, comment.span);
    if comment.kind == BlockComment {
        return text[2..text.len() - 2].trim() == "prettier-ignore"
            && !ends_line_after(source, comment, ',');
    }
    if text[2..].trim() != "prettier-ignore" {
        return false;
    }
    // A trailing line comment belongs to the previous item.
    let before = source[..comment.span.start as usize].trim_end_matches([' ', '\t', '\u{feff}']);
    before.is_empty() || before.ends_with(['\r', '\n', '[', '{', ':'])
}
