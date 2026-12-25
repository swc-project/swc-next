//! JavaScript syntax owners resolve source line constraints before building the document.

use crate::document::Writer;

/// A source boundary can constrain the line even when its enclosing group fits.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LineConstraint {
    Unconstrained,
    SameLine,
    NewLine(u8),
}

#[derive(Clone, Copy)]
pub(super) enum FlatSeparator {
    Empty,
    Space,
}

impl FlatSeparator {
    pub(super) fn space_if(spaced: bool) -> Self {
        if spaced { Self::Space } else { Self::Empty }
    }

    pub(super) fn write_breakable(self, writer: &mut Writer<'_>) {
        match self {
            Self::Empty => writer.soft_line(),
            Self::Space => writer.line(),
        }
    }
}

impl LineConstraint {
    pub(super) fn required_breaks(self) -> usize {
        match self {
            Self::NewLine(2) => 2,
            Self::NewLine(_) => 1,
            _ => 0,
        }
    }

    pub(super) fn write_breakable(self, writer: &mut Writer<'_>, flat: FlatSeparator) {
        self.write(writer, flat, |writer| flat.write_breakable(writer));
    }

    pub(super) fn write<'a>(
        self,
        writer: &mut Writer<'a>,
        flat: FlatSeparator,
        default: impl FnOnce(&mut Writer<'a>),
    ) {
        match self {
            Self::Unconstrained => default(writer),
            Self::SameLine => {
                if matches!(flat, FlatSeparator::Space) {
                    writer.space();
                }
            }
            Self::NewLine(_) => {
                for _ in 0..self.required_breaks() {
                    writer.hard_line();
                }
            }
        }
    }
}

impl super::Formatter<'_, '_> {
    pub(super) fn source_line_constraint(&self, start: u32, end: u32) -> LineConstraint {
        match self.source_line_breaks(start, end) {
            0 => LineConstraint::SameLine,
            count => LineConstraint::NewLine(count),
        }
    }
}
