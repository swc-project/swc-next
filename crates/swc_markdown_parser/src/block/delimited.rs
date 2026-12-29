//! Boundary recognition for delimited extensions over explicitly projected lines.

use std::iter;

use super::{trim, visible};
use crate::{BlockEvent, BlockMath, SourceLine, Span, Syntax, span_text};

#[derive(Default)]
pub(super) struct DelimitedBlocks {
    // Liquid openers up to the next delimiter share its row and closing span.
    // A delimiter followed by more text keeps those openers inline.
    liquid: [Option<LiquidEnd>; 2],
}

#[derive(Clone, Copy)]
struct LiquidEnd {
    // First row of the proven suffix in this projection.
    from: usize,
    // The closing row, or the last row actually inspected.
    row: usize,
    closing: LiquidClosing,
    first_lazy: Option<usize>,
}

#[derive(Clone, Copy)]
enum LiquidClosing {
    Block(Span),
    Inline,
    Missing,
}

pub(super) enum DelimitedBlock {
    Liquid {
        opening: Span,
        closing: Span,
        end: usize,
    },
    Math {
        fence: MathFence,
        // Fenced math can accept the opener before looking for a closing row.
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
        syntax: &Syntax,
    ) -> Option<DelimitedBlock> {
        self.open(
            source,
            visible(source, lines[0], syntax.dialect)?,
            row,
            lines[1..].iter().copied(),
            syntax,
        )
    }

    pub(super) fn open(
        &mut self,
        source: &str,
        visible_line: SourceLine,
        row: usize,
        following: impl Iterator<Item = SourceLine>,
        syntax: &Syntax,
    ) -> Option<DelimitedBlock> {
        if visible_line.lazy {
            return None;
        }
        let text = visible_line.content_text(source);
        if text.starts_with('$') {
            return DelimitedBlock::math(source, visible_line, row, following, syntax);
        }

        if !syntax.extensions.liquid {
            return None;
        }
        let delimiter = liquid_block_delimiter(text)?;
        self.liquid(source, delimiter, visible_line, row, following)
    }

    pub(super) fn liquid(
        &mut self,
        source: &str,
        delimiter: &str,
        visible_line: SourceLine,
        row: usize,
        following: impl Iterator<Item = SourceLine>,
    ) -> Option<DelimitedBlock> {
        // A valid closer beyond a missing prefix identifies an interrupted block.
        let LiquidEnd {
            row: end,
            closing,
            first_lazy,
            ..
        } = self.liquid_end(source, delimiter, row, visible_line, following);
        let LiquidClosing::Block(closing) = closing else {
            return None;
        };
        if let Some(first_lazy) = first_lazy {
            return Some(DelimitedBlock::Interrupted { first_lazy });
        }
        let start = visible_line.content.start;
        Some(DelimitedBlock::Liquid {
            opening: Span::from(start..start + 2),
            closing,
            end,
        })
    }

    pub(super) fn liquid_closes_inline(
        &mut self,
        source: &str,
        delimiter: &str,
        line: SourceLine,
        row: usize,
        following: impl Iterator<Item = SourceLine>,
    ) -> bool {
        matches!(
            self.liquid_end(source, delimiter, row, line, following)
                .closing,
            LiquidClosing::Inline
        )
    }

    fn liquid_end(
        &mut self,
        source: &str,
        delimiter: &str,
        row: usize,
        first: SourceLine,
        following: impl Iterator<Item = SourceLine>,
    ) -> LiquidEnd {
        let slot = &mut self.liquid[usize::from(delimiter == "}}")];
        if let Some(mut end) = slot.filter(|end| (end.from..=end.row).contains(&row)) {
            if end.first_lazy.is_some_and(|lazy| lazy <= row) {
                // The closing row still applies after a missing prefix.
                // Advance to the next missing prefix within the proven range.
                end.from = row;
                end.first_lazy = following
                    .take(end.row - row)
                    .position(|line| line.lazy)
                    .map(|offset| row + 1 + offset);
                *slot = Some(end);
            }
            return end;
        }

        let mut end = LiquidEnd {
            from: row,
            row,
            closing: LiquidClosing::Missing,
            first_lazy: None,
        };
        for (row, line) in (row..).zip(iter::once(first).chain(following)) {
            end.row = row;
            if line.lazy {
                end.first_lazy.get_or_insert(row);
            }
            if let Some((prefix, tail)) = line.content_text(source).split_once(delimiter) {
                let start = line.content.start + prefix.len() as u32;
                end.closing = if tail.trim().is_empty() {
                    LiquidClosing::Block(Span::from(start..start + delimiter.len() as u32))
                } else {
                    LiquidClosing::Inline
                };
                break;
            }
        }
        if !matches!(end.closing, LiquidClosing::Block(_)) {
            end.first_lazy = None;
        }
        *slot = Some(end);
        end
    }
}

impl DelimitedBlock {
    pub(super) fn math(
        source: &str,
        line: SourceLine,
        row: usize,
        following: impl Iterator<Item = SourceLine>,
        syntax: &Syntax,
    ) -> Option<Self> {
        let fence = MathFence::open(line.content_text(source), line.content.start, syntax)?;
        let closing = if fence.mode == BlockMath::Paired {
            match fence.find_end(source, row + 1, following) {
                MathEnd::Closed(end, closing) => Some((end, closing)),
                MathEnd::Interrupted(first_lazy) => return Some(Self::Interrupted { first_lazy }),
                MathEnd::Unclosed(_) => return None,
            }
        } else {
            None
        };
        Some(Self::Math { fence, closing })
    }

    pub(super) fn interrupts_paragraph(&self) -> bool {
        !matches!(self, Self::Interrupted { .. })
    }

    pub(super) fn finish(
        self,
        source: &str,
        lines: &[SourceLine],
        row: usize,
    ) -> Option<(usize, BlockEvent)> {
        Some(match self {
            Self::Liquid {
                opening,
                closing,
                end,
            } => (end - row + 1, BlockEvent::Liquid { opening, closing }),
            Self::Math { fence, closing } => {
                let (end, closing) = match closing {
                    Some((end, span)) => (end, Some(span)),
                    None => match fence.find_end(source, row + 1, lines[1..].iter().copied()) {
                        MathEnd::Closed(end, span) => (end, Some(span)),
                        MathEnd::Unclosed(end) | MathEnd::Interrupted(end) => (end, None),
                    },
                };
                let opening = fence.opening;
                let indent = lines[0].indent(source);
                let body_end = end - row;
                let body = lines[1..body_end]
                    .iter()
                    .map(|line| line.strip(source, indent))
                    .collect();
                (
                    body_end + usize::from(closing.is_some()),
                    BlockEvent::Math {
                        opening_end: opening.end,
                        closing,
                        body,
                    },
                )
            }
            Self::Interrupted { .. } => return None,
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct MathFence {
    opening: Span,
    mode: BlockMath,
    dialect: crate::Dialect,
}

enum MathEnd {
    Closed(usize, Span),
    Interrupted(usize),
    Unclosed(usize),
}

impl MathFence {
    fn open(text: &str, start: u32, syntax: &Syntax) -> Option<Self> {
        let mode = syntax.extensions.block_math;
        let width = math_open(text, mode)?;
        let opening = Span::from(start..start + width as u32);
        Some(Self {
            opening,
            mode,
            dialect: syntax.dialect,
        })
    }

    pub(super) fn closing(self, source: &str, line: SourceLine) -> Option<Span> {
        let span = trim(source, visible(source, line, self.dialect)?.content);
        let text = span_text(source, span);
        let width = (self.opening.end - self.opening.start) as usize;
        (text.len() >= width
            && (self.mode == BlockMath::Fenced || text.len() == width)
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
            if self.mode == BlockMath::Paired && line.blank(source) {
                break;
            }
            if line.lazy {
                if self.mode == BlockMath::Fenced {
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

pub(super) fn math_open(text: &str, mode: BlockMath) -> Option<usize> {
    if mode == BlockMath::Off {
        return None;
    }
    if mode == BlockMath::Paired {
        return (text.trim_end_matches([' ', '\t']) == "$$").then_some(2);
    }
    let width = text.bytes().take_while(|b| *b == b'$').count();
    (width >= 2 && !text[width..].contains('$')).then_some(width)
}

/// Whether the first physical line starts with a math block opener.
pub fn starts_block_math(text: &str, mode: BlockMath) -> bool {
    let visible = text.trim_start_matches(' ');
    text.len() - visible.len() < 4
        && visible.starts_with('$')
        && math_open(visible.split(['\r', '\n']).next().unwrap_or_default(), mode).is_some()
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
