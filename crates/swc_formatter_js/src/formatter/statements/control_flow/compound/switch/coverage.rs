//! Physical lines owned by coverage directives inside a switch.

use super::Formatter;
use crate::formatter::suppression::CommentDirective;
use swc_next_ecma_ast::Span;

#[derive(Default)]
pub(super) struct SwitchCoverage {
    lines: Vec<Span>,
}

impl SwitchCoverage {
    pub(super) fn new(formatter: &Formatter<'_, '_>, switch: Span) -> Self {
        if !formatter.has_comment_directive_in(switch) {
            return Self::default();
        }
        let mut markers = formatter
            .source_comments_in_range(switch)
            .iter()
            .copied()
            .filter(|&comment| {
                matches!(
                    formatter.comment_directive(comment),
                    Some(CommentDirective::Coverage)
                )
            })
            .peekable();
        let Some(first) = markers.peek() else {
            return Self::default();
        };
        let source = formatter.ast.source();
        let start = source[..first.span.start as usize]
            .rfind('\n')
            .map_or(0, |index| index + 1);
        let switch_end = switch.end as usize;
        let end = source[switch_end..]
            .find('\n')
            .map_or(source.len(), |index| switch_end + index + 1);
        let mut ends: Vec<_> = source[start..end]
            .match_indices('\n')
            .map(|(index, _)| start + index + 1)
            .collect();
        if ends.last() != Some(&end) {
            ends.push(end);
        }
        let mut lines: Vec<Span> = Vec::new();
        let mut current = 0;
        for marker in markers {
            let offset = marker.span.start as usize;
            while ends[current] <= offset {
                current += 1;
            }
            let start = current.checked_sub(1).map_or(start, |index| ends[index]);
            let before = &source[start..offset];
            let source = formatter.source(marker.span);
            let following = following_lines(source, before);
            let last = current.saturating_add(following).min(ends.len() - 1);
            let physical = Span::new(start as u32, ends[last] as u32);
            if let Some(previous) = lines.last_mut().filter(|last| physical.start <= last.end) {
                previous.end = previous.end.max(physical.end);
            } else {
                lines.push(physical);
            }
        }
        Self { lines }
    }

    pub(super) fn intersects(&self, span: Span) -> bool {
        let first = self.lines.partition_point(|line| line.end <= span.start);
        self.lines
            .get(first)
            .is_some_and(|line| line.start < span.end)
    }

    pub(super) fn ranges(&self, span: Span) -> &[Span] {
        let start = self.lines.partition_point(|line| line.end <= span.start);
        let end = self.lines.partition_point(|line| line.start < span.end);
        &self.lines[start..end]
    }

    pub(super) fn retains_gap(&self, gap: Span) -> bool {
        self.intersects(Span::new(gap.start, gap.end.saturating_add(1)))
    }
}

fn following_lines(comment: &str, before: &str) -> usize {
    let Some((tool, command)) = comment.strip_prefix("/* ").and_then(|s| s.split_once(' ')) else {
        return 0;
    };
    let Some(count) = command.strip_prefix("ignore next") else {
        return 0;
    };
    // A c8 inline command covers its own line. Node also accepts an inline
    // command for the next line, so preserve both consumers' source ranges.
    if tool != "node:coverage"
        && before
            .bytes()
            .any(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return 0;
    }
    let mut digits = count
        .strip_prefix(' ')
        .unwrap_or_default()
        .bytes()
        .take_while(u8::is_ascii_digit)
        .peekable();
    if digits.peek().is_none() {
        return 1;
    }
    digits.fold(0usize, |value, digit| {
        value
            .saturating_mul(10)
            .saturating_add((digit - b'0') as usize)
    })
}
