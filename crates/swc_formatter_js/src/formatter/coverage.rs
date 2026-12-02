//! Physical lines counted by c8, V8 and Node coverage comments.

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::Span;

use super::{Formatter, line_layout::FlatSeparator};
use crate::document::Writer;

#[derive(Clone, Copy)]
pub(super) enum CoverageCommand {
    MarkerLine,
    Next { count: u32, inline: bool },
}

impl CoverageCommand {
    pub(super) fn parse(value: &str) -> Option<Self> {
        let (count, inline) = match value.as_bytes() {
            [b' ', tool @ (b'c' | b'v' | b'|'), ..] => {
                let mode = value[2..].strip_prefix("8 ignore ")?;
                if mode.starts_with("start") || mode.starts_with("stop") {
                    return Some(Self::MarkerLine);
                }
                // The consumer's range markers also accept a pipe, while
                // its counted commands require c8 or v8.
                if *tool == b'|' {
                    return None;
                }
                (mode.strip_prefix("next")?, false)
            }
            [b' ', b'n', ..] => {
                let command = value.strip_prefix(" node:coverage ")?;
                if command.starts_with("disable") || command.starts_with("enable") {
                    return Some(Self::MarkerLine);
                }
                (command.strip_prefix("ignore next")?, true)
            }
            _ => return None,
        };
        let mut digits = count
            .strip_prefix(' ')
            .unwrap_or_default()
            .bytes()
            .take_while(u8::is_ascii_digit)
            .peekable();
        let count = if digits.peek().is_none() {
            1
        } else {
            digits.fold(0u32, |n, digit| {
                n.saturating_mul(10).saturating_add(u32::from(digit - b'0'))
            })
        };
        Some(Self::Next { count, inline })
    }

    fn following_lines(self, after_word: bool) -> u32 {
        match self {
            // c8 treats a marker after code as a same-line marker. Node also
            // accepts its inline command for the following lines.
            Self::Next { count, inline } if inline || !after_word => count,
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct CoverageLines<'ast> {
    lines: &'ast [Span],
}

impl<'ast> CoverageLines<'ast> {
    pub(super) fn is_empty(self) -> bool {
        self.lines.is_empty()
    }

    pub(super) fn new(
        source: &str,
        mut markers: impl Iterator<Item = (u32, CoverageCommand)>,
        allocator: &'ast Allocator,
    ) -> Self {
        let Some(first) = markers.next() else {
            return Self::default();
        };
        let mut marker = Some(first);
        let mut start = source[..first.0 as usize]
            .rfind('\n')
            .map_or(0, |end| end + 1);
        let mut remaining = 0u32;
        let mut lines = allocator.vec::<Span>();
        // Coverage consumers count LF-delimited physical lines, including blanks.
        for line in source[start..].split_inclusive('\n') {
            let end = start + line.len();
            let mut covered = remaining > 0;
            remaining = remaining.saturating_sub(1);
            let mut earlier_marker = false;
            while let Some((offset, command)) =
                marker.filter(|&(offset, _)| (offset as usize) < end)
            {
                // Every earlier command on this line contains an ASCII word.
                let after_word = earlier_marker
                    || source[start..offset as usize]
                        .bytes()
                        .any(|b| b.is_ascii_alphanumeric() || b == b'_');
                earlier_marker = true;
                remaining = remaining.max(command.following_lines(after_word));
                covered = true;
                marker = markers.next();
            }
            if covered {
                if let Some(previous) = lines.last_mut().filter(|last| last.end == start as u32) {
                    previous.end = end as u32;
                } else {
                    lines.push(Span::new(start as u32, end as u32));
                }
            }
            if marker.is_none() && remaining == 0 {
                break;
            }
            start = end;
        }
        Self {
            lines: lines.into_bump_slice(),
        }
    }

    pub(super) fn intersects(self, span: Span) -> bool {
        !self.ranges(span).is_empty()
    }

    /// Adjacent covered lines share an index entry. Only a span without an LF
    /// can use a single-line layout for its original coverage.
    pub(super) fn covers_single_line(self, source: &str, span: Span) -> bool {
        self.ranges(span).first().is_some_and(|range| {
            range.start <= span.start
                && span.end <= range.end
                && !source[span.start as usize..span.end as usize].contains('\n')
        })
    }

    pub(super) fn ranges(self, span: Span) -> &'ast [Span] {
        if self.lines.is_empty() {
            return &[];
        }
        ranges_in(self.lines, span)
    }

    pub(super) fn retains_gap(self, gap: Span) -> bool {
        !self.lines.is_empty() && gap_is_covered(self.lines, gap)
    }

    /// Ordinary comment gaps collapse repeated blank lines. A counted command
    /// needs each LF up to the end of its range before the following token.
    pub(super) fn counted_blank_lines(self, source: &str, gap: Span) -> Option<usize> {
        let line = *self.ranges(gap).first()?;
        if line.start > gap.start {
            return None;
        }
        counted_blank_lines_in(source, gap, gap.end.min(line.end))
    }
}

impl<'ast> Formatter<'ast, '_> {
    /// Write the whitespace between two source contributions on counted lines.
    #[cold]
    pub(super) fn write_coverage_gap(
        &self,
        gap: Span,
        flat: FlatSeparator,
        writer: &mut Writer<'ast>,
    ) {
        if let Some(lines) = self
            .coverage_lines
            .counted_blank_lines(self.ast.source(), gap)
        {
            for _ in 0..lines {
                writer.hard_line();
            }
        } else {
            self.source_line_constraint(gap.start, gap.end)
                .write_breakable(writer, flat);
        }
    }
}

#[cold]
fn counted_blank_lines_in(source: &str, gap: Span, covered_end: u32) -> Option<usize> {
    let lines = memchr::memchr_iter(
        b'\n',
        &source.as_bytes()[gap.start as usize..covered_end as usize],
    )
    .count();
    (lines > 2
        && source[gap.start as usize..gap.end as usize]
            .chars()
            .all(super::source::is_source_whitespace))
    .then_some(lines)
}

/// The following token can share its covered line with the preceding gap.
pub(super) fn gap_is_covered(ranges: &[Span], gap: Span) -> bool {
    let first = ranges.partition_point(|line| line.end <= gap.start);
    ranges.get(first).is_some_and(|line| line.start <= gap.end)
}

#[cold]
pub(super) fn ranges_in(ranges: &[Span], span: Span) -> &[Span] {
    let start = ranges.partition_point(|line| line.end <= span.start);
    let candidates = &ranges[start..];
    &candidates[..candidates.partition_point(|line| line.start < span.end)]
}
