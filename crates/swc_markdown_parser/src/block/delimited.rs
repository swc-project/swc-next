//! Boundary recognition for delimited extensions over explicitly projected lines.

use std::iter;

use super::{trim, visible};
use crate::{BlockExtension, BlockKind, Dialect, SourceLine, Span};

#[derive(Default)]
pub(super) struct DelimitedBlocks {
    // Liquid openers up to the next delimiter share its row and closing span.
    // A delimiter followed by more text keeps those openers inline.
    liquid: [Option<LiquidEnd>; 2],
}

#[derive(Clone, Copy)]
struct LiquidEnd {
    row: usize,
    closing: Option<Span>,
    first_lazy: Option<usize>,
}

pub(super) enum DelimitedBlock {
    Liquid {
        opening: Span,
        closing: Span,
        end: usize,
    },
    Math {
        fence: MathFence,
        // Markdown can accept the opener before looking for a closing row.
        closing: Option<(usize, Span)>,
    },
    Interrupted {
        first_lazy: usize,
    },
}

impl DelimitedBlocks {
    pub(super) fn at(
        &mut self,
        source: &str,
        lines: &[SourceLine],
        row: usize,
        dialect: Dialect,
    ) -> Option<DelimitedBlock> {
        self.open(
            source,
            visible(source, lines[0])?,
            row,
            lines[1..].iter().copied(),
            dialect,
        )
    }

    pub(super) fn open(
        &mut self,
        source: &str,
        visible_line: SourceLine,
        row: usize,
        following: impl Iterator<Item = SourceLine>,
        dialect: Dialect,
    ) -> Option<DelimitedBlock> {
        if visible_line.lazy {
            return None;
        }
        let text = visible_line.content.text(source);
        if text.starts_with('$') {
            let fence = MathFence::open(text, visible_line.content.start, dialect)?;
            let closing = if dialect == Dialect::Extended {
                match fence.find_end(source, row + 1, following) {
                    MathEnd::Closed(end, closing) => Some((end, closing)),
                    MathEnd::Interrupted(first_lazy) => {
                        return Some(DelimitedBlock::Interrupted { first_lazy });
                    }
                    MathEnd::Unclosed(_) => return None,
                }
            } else {
                None
            };
            return Some(DelimitedBlock::Math { fence, closing });
        }

        let delimiter = liquid_block_delimiter(text)?;
        // A valid closer beyond a missing prefix identifies an interrupted block.
        let lines = iter::once(visible_line).chain(following);
        let LiquidEnd {
            row: end,
            closing,
            first_lazy,
        } = self.liquid_end(source, delimiter, row, lines);
        let closing = closing?;
        if let Some(first_lazy) = first_lazy {
            return Some(DelimitedBlock::Interrupted { first_lazy });
        }
        let start = visible_line.content.start;
        Some(DelimitedBlock::Liquid {
            opening: Span::new(start, start + 2),
            closing,
            end,
        })
    }

    fn liquid_end(
        &mut self,
        source: &str,
        delimiter: &str,
        row: usize,
        lines: impl Iterator<Item = SourceLine>,
    ) -> LiquidEnd {
        let slot = &mut self.liquid[usize::from(delimiter == "}}")];
        slot.filter(|end| end.row >= row && end.first_lazy.is_none_or(|lazy| lazy > row))
            .unwrap_or_else(|| {
                let mut end = LiquidEnd {
                    row,
                    closing: None,
                    first_lazy: None,
                };
                for line in lines {
                    if line.lazy {
                        end.first_lazy.get_or_insert(end.row);
                    }
                    if let Some((prefix, tail)) = line.content.text(source).split_once(delimiter) {
                        let start = line.content.start + prefix.len();
                        end.closing = tail
                            .trim()
                            .is_empty()
                            .then(|| Span::new(start, start + delimiter.len()));
                        break;
                    }
                    end.row += 1;
                }
                // Without a delimiter, the first unavailable row ends the search.
                if end.closing.is_none() {
                    end.first_lazy = None;
                }
                *slot = Some(end);
                end
            })
    }
}

impl DelimitedBlock {
    pub(super) fn interrupts_paragraph(&self) -> bool {
        !matches!(self, Self::Interrupted { .. })
    }

    pub(super) fn finish(
        self,
        source: &str,
        lines: &[SourceLine],
        row: usize,
    ) -> Option<(usize, BlockKind)> {
        Some(match self {
            Self::Liquid {
                opening,
                closing,
                end,
            } => (
                end - row + 1,
                BlockKind::Extension(BlockExtension::Liquid { opening, closing }),
            ),
            Self::Math { fence, closing } => {
                let (end, closing) = match closing {
                    Some((end, span)) => (end, Some(span)),
                    None => match fence.find_end(source, row + 1, lines[1..].iter().copied()) {
                        MathEnd::Closed(end, span) => (end, Some(span)),
                        MathEnd::Unclosed(end) | MathEnd::Interrupted(end) => (end, None),
                    },
                };
                let opening = fence.opening;
                let first = lines[0];
                let meta = trim(source, Span::new(opening.end, first.content.end));
                let indent = first.indent(source);
                let body_end = end - row;
                let body = lines[1..body_end]
                    .iter()
                    .map(|line| line.strip(source, indent))
                    .collect();
                (
                    body_end + usize::from(closing.is_some()),
                    BlockKind::Extension(BlockExtension::Math {
                        opening,
                        closing,
                        meta: (!meta.is_empty()).then_some(meta),
                        body,
                    }),
                )
            }
            Self::Interrupted { .. } => return None,
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct MathFence {
    opening: Span,
    dialect: Dialect,
}

enum MathEnd {
    Closed(usize, Span),
    Interrupted(usize),
    Unclosed(usize),
}

impl MathFence {
    fn open(text: &str, start: usize, dialect: Dialect) -> Option<Self> {
        let width = math_open(text)?;
        if dialect == Dialect::Extended && text.trim_end_matches([' ', '\t']) != "$$" {
            return None;
        }
        let opening = Span::new(start, start + width);
        Some(Self { opening, dialect })
    }

    pub(super) fn closing(self, source: &str, line: SourceLine) -> Option<Span> {
        let span = trim(source, visible(source, line)?.content);
        let text = span.text(source);
        let width = self.opening.len();
        (text.len() >= width
            && (self.dialect == Dialect::Markdown || text.len() == width)
            && text.bytes().all(|b| b == b'$'))
        .then_some(span)
    }

    fn find_end(
        self,
        source: &str,
        mut row: usize,
        lines: impl Iterator<Item = SourceLine>,
    ) -> MathEnd {
        let mut first_lazy = None;
        for line in lines {
            if self.dialect == Dialect::Extended && line.blank(source) {
                break;
            }
            if line.lazy {
                if self.dialect == Dialect::Markdown {
                    break;
                }
                first_lazy.get_or_insert(row);
            } else if let Some(span) = self.closing(source, line) {
                // A later closer identifies a fence interrupted by a missing
                // prefix. Leave that row outside so adding a prefix cannot
                // turn its prose into math.
                return first_lazy.map_or(MathEnd::Closed(row, span), MathEnd::Interrupted);
            }
            row += 1;
        }
        MathEnd::Unclosed(row)
    }
}

pub(super) fn math_open(text: &str) -> Option<usize> {
    let width = text.bytes().take_while(|b| *b == b'$').count();
    (width >= 2 && !text[width..].contains('$')).then_some(width)
}

/// Whether the first physical line starts with a display math opener.
pub fn starts_display_math(text: &str) -> bool {
    text.starts_with('$')
        && math_open(text.split(['\r', '\n']).next().unwrap_or_default()).is_some()
}

/// The closing delimiter for a potential Liquid block at the start of the text.
/// Non-whitespace after the first closing delimiter keeps the tag inline.
pub fn liquid_block_delimiter(text: &str) -> Option<&'static str> {
    let close = if text.starts_with("{%") {
        "%}"
    } else if text.starts_with("{{") {
        "}}"
    } else {
        return None;
    };
    text.split_once(close)
        .is_none_or(|(_, tail)| tail.trim().is_empty())
        .then_some(close)
}
