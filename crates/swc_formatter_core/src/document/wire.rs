//! Version-0 identifiers belong to the transport, not to native scope kinds.

use super::RichIndentKind;

// Bound the space string a decoder may need to synthesize from a single count.
pub(super) const MAX_SPACE_INDENT: u32 = u16::MAX as u32;

pub(super) fn rich_indent_tag(kind: RichIndentKind) -> u8 {
    match kind {
        RichIndentKind::AlignText => 23,
        RichIndentKind::Dedent => 24,
        RichIndentKind::MarkRoot => 25,
        RichIndentKind::DedentToRoot => 26,
        RichIndentKind::SpaceIndent(Some(width)) if width.get() > MAX_SPACE_INDENT => 23,
        RichIndentKind::SpaceIndent(_) => 30,
    }
}

pub(super) fn rich_indent_kind(tag: u8) -> Option<RichIndentKind> {
    match tag {
        23 => Some(RichIndentKind::AlignText),
        24 => Some(RichIndentKind::Dedent),
        25 => Some(RichIndentKind::MarkRoot),
        26 => Some(RichIndentKind::DedentToRoot),
        _ => None,
    }
}
