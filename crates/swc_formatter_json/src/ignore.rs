//! Keep the next property or value intact while the parser still validates
//! every token. Range selection must see the same boundaries as the printer.

use swc_next_json_parser::{Event, EventKind::*, span_text};

use super::ends_line_after;

#[derive(Default)]
pub(super) enum Ignore {
    #[default]
    Off,
    Pending(u32),
    Value {
        target: Target,
        depth: u32,
    },
}

#[derive(Clone, Copy)]
pub(super) struct Target {
    pub first: Event,
    /// Start of the first directive attached to this property or value.
    pub directive: u32,
}

pub(super) enum Action {
    Format,
    Skip,
    Verbatim(Target),
}

impl Ignore {
    pub(super) fn in_value(&self) -> bool {
        matches!(self, Self::Value { .. })
    }

    pub(super) fn observe(&mut self, source: &str, event: Event) -> Action {
        if !self.in_value() && matches!(event.kind, LineComment | BlockComment) {
            if matches!(self, Self::Off) && is_directive(source, event) {
                *self = Self::Pending(event.span.start);
            }
            return Action::Format;
        }
        if let Self::Pending(directive) = *self {
            if matches!(event.kind, Comma | Colon | ObjectEnd | ArrayEnd) {
                *self = Self::Off;
                return Action::Format;
            }
            *self = Self::Value {
                target: Target {
                    first: event,
                    directive,
                },
                depth: 0,
            };
        }
        let Self::Value { target, depth } = self else {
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
        let target = *target;
        *self = Self::Off;
        Action::Verbatim(target)
    }
}

pub(super) fn is_directive(source: &str, comment: Event) -> bool {
    const MARKER: &str = "prettier-ignore";
    if comment.span.end - comment.span.start < 2 + MARKER.len() as u32 {
        return false;
    }
    let text = span_text(source, comment.span);
    if comment.kind == BlockComment {
        return text[2..text.len() - 2].trim() == MARKER && !ends_line_after(source, comment, ',');
    }
    if text[2..].trim() != MARKER {
        return false;
    }
    // A trailing line comment belongs to the previous item.
    let before = source[..comment.span.start as usize].trim_end_matches([' ', '\t', '\u{feff}']);
    before.is_empty() || before.ends_with(['\r', '\n', '[', '{', ':'])
}
