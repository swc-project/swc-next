//! Immutable source-line coverage for diagnostic directives.

use swc_next_ecma_ast::{Comment, CommentKind, Span};

use super::Formatter;
use super::line_layout::LineConstraint;
use super::source::{is_directive_whitespace, is_source_whitespace};
use crate::FormatError;

pub(super) struct DiagnosticLines {
    lines: Vec<DiagnosticLine>,
    directive_ends: Vec<u32>,
    statement_terminators: Vec<u32>,
}

pub(super) struct DiagnosticLine {
    pub(super) span: Span,
    sensitive_start: u32,
    directive_end: u32,
    terminal_suffix_start: u32,
    opening_tokens: Option<Span>,
    pub(super) has_directive: bool,
    /// Coverage reaches a later nonblank source line beyond line comments.
    pub(super) has_following_content: bool,
}

impl DiagnosticLine {
    pub(super) fn is_covered(&self) -> bool {
        self.sensitive_start == self.span.start
    }
}

/// Original list punctuation and its immutable covered-source frontier.
#[derive(Clone, Copy)]
pub(super) struct TerminalCloseBoundary {
    close: u32,
    releasable_end: Option<u32>,
}

pub(super) enum TerminalPacketClose {
    Group,
    Source,
}

/// One immutable physical directive and its covered source-code interval.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct DiagnosticCoverage {
    directive_end: u32,
    span: Span,
}

impl DiagnosticCoverage {
    pub(super) fn contains(self, span: Span) -> bool {
        self.span.start <= span.start && span.end <= self.span.end
    }
}

impl DiagnosticLines {
    pub(super) fn new(source: &str, comments: &[Comment], directive_ends: Vec<u32>) -> Self {
        let mut lines = Vec::new();
        let mut statement_terminators = Vec::new();
        if directive_ends.is_empty() {
            return Self {
                lines,
                directive_ends,
                statement_terminators,
            };
        }
        let mut directives = directive_ends.iter().copied().peekable();
        let mut boundaries = source
            .match_indices(['\n', '\r', '\u{2028}', '\u{2029}'])
            .peekable();
        let mut start = 0;
        let mut covered: Option<(u32, usize)> = None;
        let mut comment_index = 0;
        loop {
            let (end, next_start) = match boundaries.next() {
                Some((end, terminator)) => {
                    let mut next = end + terminator.len();
                    if terminator == "\r" && boundaries.peek() == Some(&(next, "\n")) {
                        boundaries.next();
                        next += 1;
                    }
                    (end, next)
                }
                None => (source.len(), source.len()),
            };
            let mut directive_end = None;
            while let Some(comment_end) =
                directives.next_if(|&comment_end| comment_end as usize <= end)
            {
                directive_end.get_or_insert(comment_end);
            }
            let sensitive = match (covered, directive_end) {
                (Some((owner, _)), _) => Some((start as u32, owner)),
                (None, Some(owner)) => Some((owner, owner)),
                (None, None) => None,
            };
            if let Some((sensitive_start, owner)) = sensitive {
                let (terminal_suffix_start, opening_tokens, terminator) = covered_line_tokens(
                    source,
                    comments,
                    &mut comment_index,
                    start,
                    end,
                    sensitive_start,
                );
                if covered.is_some()
                    && let Some(terminator) = terminator
                {
                    statement_terminators.push(terminator);
                }
                lines.push(DiagnosticLine {
                    span: Span::new(start as u32, end as u32),
                    sensitive_start,
                    directive_end: owner,
                    terminal_suffix_start,
                    opening_tokens,
                    has_directive: directive_end.is_some(),
                    has_following_content: false,
                });
            }
            let text = source[start..end].trim_matches(is_directive_whitespace);
            let skips_line = text.is_empty() || text.starts_with("//");
            if let Some((_, owner_line)) = covered
                && !skips_line
            {
                lines[owner_line].has_following_content = true;
            }
            covered = directive_end
                .map(|owner| (owner, lines.len() - 1))
                .or_else(|| covered.filter(|_| skips_line));
            if end == source.len() || covered.is_none() && directives.peek().is_none() {
                break;
            }
            start = next_start;
        }
        Self {
            lines,
            directive_ends,
            statement_terminators,
        }
    }

    #[inline]
    pub(super) fn owns_statement_terminator(&self, end: u32) -> bool {
        self.statement_terminators.binary_search(&end).is_ok()
    }

    pub(super) fn external_opening_tokens(&self, opening: u32) -> Option<(usize, Span)> {
        let index = self.lines.partition_point(|line| line.span.end < opening);
        let line = self.lines.get(index)?;
        let tokens = line.opening_tokens?;
        (line.span.start <= opening && tokens.start == opening).then_some((index, tokens))
    }

    pub(super) fn len(&self) -> usize {
        self.lines.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub(super) fn covered_lines(&self) -> impl Iterator<Item = &DiagnosticLine> {
        self.lines.iter().filter(|line| line.is_covered())
    }

    pub(super) fn document_close(&self, source: &str) -> Option<u32> {
        if self.is_empty() {
            return None;
        }
        source
            .trim_end_matches(|c| is_source_whitespace(c) || c == ';')
            .char_indices()
            .next_back()
            .filter(|&(_, c)| matches!(c, ')' | ']' | '}'))
            .map(|(position, _)| position as u32)
    }

    fn terminal_suffix_at(&self, position: u32) -> Option<&DiagnosticLine> {
        let index = self.lines.partition_point(|line| line.span.end < position);
        self.lines.get(index).filter(|line| {
            line.span.start <= position
                && line.sensitive_start <= position
                && line.terminal_suffix_start <= position
        })
    }

    fn sensitive_at(&self, position: u32) -> bool {
        let index = self.lines.partition_point(|line| line.span.end < position);
        self.lines
            .get(index)
            .is_some_and(|line| line.span.start <= position && line.sensitive_start <= position)
    }

    /// Coverage starts on a later physical line; the directive's own suffix is
    /// sensitive to layout but is not itself a covered line.
    fn covered_line_at(&self, position: u32) -> Option<&DiagnosticLine> {
        let index = self.lines.partition_point(|line| line.span.end < position);
        self.lines
            .get(index)
            .filter(|line| line.span.start <= position && line.is_covered())
    }
}

// Each covered line and parser comment is visited monotonically. Unknown
// source characters (including quotes, regex slashes and template backticks)
// end the terminal suffix. The same scan records whether covered tokens
// consist entirely of opening parentheses, excluding actual comment trivia.
fn covered_line_tokens(
    source: &str,
    comments: &[Comment],
    comment_index: &mut usize,
    start: usize,
    end: usize,
    sensitive_start: u32,
) -> (u32, Option<Span>, Option<u32>) {
    while comments
        .get(*comment_index)
        .is_some_and(|comment| comment.span.end as usize <= start)
    {
        *comment_index += 1;
    }
    let mut position = start;
    let mut suffix = start;
    let mut tokens: Option<Span> = None;
    let mut only_opening = true;
    while position < end {
        let comment = comments.get(*comment_index);
        if let Some(comment) = comment
            && comment.span.start as usize <= position
        {
            position = (comment.span.end as usize).min(end);
            if comment.span.end as usize <= end {
                *comment_index += 1;
            }
            continue;
        }
        let gap_end = comment.map_or(end, |comment| (comment.span.start as usize).min(end));
        for (offset, character) in source[position..gap_end].char_indices() {
            let token_start = (position + offset) as u32;
            if token_start >= sensitive_start && !is_source_whitespace(character) {
                let token_end = token_start + character.len_utf8() as u32;
                only_opening &= character == '(';
                match &mut tokens {
                    Some(tokens) => tokens.end = token_end,
                    None => tokens = Some(Span::new(token_start, token_end)),
                }
            }
            if !is_source_whitespace(character) && !matches!(character, ')' | ']' | '}' | ',' | ';')
            {
                suffix = position + offset + character.len_utf8();
            }
        }
        position = gap_end;
    }
    // A first semicolon on a line of terminal punctuation can itself be a diagnostic target.
    let terminator = tokens
        .filter(|tokens| suffix == start && source.as_bytes()[tokens.start as usize] == b';')
        .map(|tokens| tokens.start + 1);
    (suffix as u32, tokens.filter(|_| only_opening), terminator)
}

pub(super) fn is_diagnostic_directive(source: &str, kind: CommentKind) -> bool {
    let marker = match kind {
        CommentKind::Line => source
            .strip_prefix("///")
            .or_else(|| source.strip_prefix("//"))
            .unwrap_or(source),
        CommentKind::Block => {
            if !source.contains('@') {
                return false;
            }
            source
                .rsplit_once(['\n', '\r', '\u{2028}', '\u{2029}'])
                .map_or(source, |(_, last)| last)
                .trim_start_matches(is_directive_whitespace)
                .trim_start_matches(['/', '*'])
        }
    };
    let marker = marker.trim_start_matches(is_directive_whitespace);
    marker.starts_with("@ts-ignore") || marker.starts_with("@ts-expect-error")
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn diagnostic_external_opening_tokens(&self, opening: u32) -> Option<Span> {
        self.diagnostic_lines
            .external_opening_tokens(opening)
            .map(|(_, tokens)| tokens)
    }

    pub(super) fn released_terminal_close(&self, outer: Span, inner: Span) -> Option<u32> {
        let current = self.terminal_close?;
        if outer.end.checked_sub(1) != Some(current) {
            return None;
        }
        let inner = inner.end.checked_sub(1)?;
        matches!(
            self.ast.source().as_bytes().get(inner as usize),
            Some(b')' | b']' | b'}')
        )
        .then_some(inner)
    }

    /// Only the value of a released pair inherits its final delimiter. Restore
    /// the enclosing delimiter before printing a sibling, including on error.
    pub(super) fn with_terminal_close<T>(
        &mut self,
        close: Option<u32>,
        write: impl FnOnce(&mut Self) -> Result<T, FormatError>,
    ) -> Result<T, FormatError> {
        let Some(close) = close else {
            return write(self);
        };
        let previous = self.terminal_close.replace(close);
        let result = write(self);
        self.terminal_close = previous;
        result
    }

    pub(super) fn terminal_close_boundary(
        &self,
        content: Span,
        prepare_last: impl FnOnce() -> Option<(Span, u32)>,
    ) -> TerminalCloseBoundary {
        // Only a covered source closer can release its terminal item. Keep
        // ordinary lists out of the item and comment ownership preparation.
        let last = self
            .diagnostic_lines
            .terminal_suffix_at(content.end)
            .is_some()
            .then(prepare_last)
            .flatten();
        let releasable_end = last.and_then(|(last, head_start)| {
            let terminal = Span::new(last.start, content.end);
            let leading = Span::new(head_start, last.start);
            (self.source_comments_in_range(terminal).is_empty()
                && !self
                    .source_comments_in_range(leading)
                    .iter()
                    .any(|&comment| self.has_suppression_in(comment.span)))
            .then_some(last.end)
        });
        TerminalCloseBoundary {
            close: content.end,
            releasable_end,
        }
    }

    pub(super) fn terminal_close_constraint(
        &self,
        boundary: TerminalCloseBoundary,
        end: u32,
    ) -> LineConstraint {
        let constraint = self.line_constraint(end, boundary.close);
        if constraint == LineConstraint::SameLine
            && self.terminal_close == Some(boundary.close)
            && boundary.releasable_end.is_some_and(|last| end >= last)
        {
            LineConstraint::Unconstrained
        } else {
            constraint
        }
    }

    /// An inline terminal packet can release its closer to the group when
    /// placing a line there cannot displace a later covered source line.
    pub(super) fn terminal_packet_close(
        &self,
        boundary: TerminalCloseBoundary,
        item_end: u32,
        packet_end: u32,
    ) -> Option<TerminalPacketClose> {
        if !matches!(
            self.ast.source().as_bytes().get(boundary.close as usize),
            Some(b')' | b']')
        ) {
            return None;
        }
        let lines = &self.diagnostic_lines.lines;
        let line = lines.get(lines.partition_point(|line| line.span.end < packet_end))?;
        if line.span.start > item_end
            || line.sensitive_start == line.span.start
            || line.directive_end <= item_end
            || line.directive_end > packet_end
        {
            return None;
        }
        if boundary.close <= line.span.end && !line.has_following_content {
            Some(TerminalPacketClose::Group)
        } else {
            Some(TerminalPacketClose::Source)
        }
    }

    /// Removing an optional real comma does not turn its two gaps into a blank.
    /// The original closing owner still decides whether that gap is constrained.
    pub(super) fn terminal_comma_close_constraint(
        &self,
        boundary: TerminalCloseBoundary,
        end: u32,
        comma: u32,
    ) -> LineConstraint {
        let constraint = self.terminal_close_constraint(boundary, end);
        if end <= comma && matches!(constraint, LineConstraint::NewLine(_)) {
            let before = self.source_line_breaks(end, comma);
            let after = self.source_line_breaks(comma + 1, boundary.close);
            // The post-comma exterior belongs to the close, not the source packet.
            LineConstraint::NewLine(before.max(after.min(1)))
        } else {
            constraint
        }
    }

    pub(super) fn diagnostic_line_is_sensitive(&self, position: u32) -> bool {
        self.diagnostic_lines.sensitive_at(position)
    }

    pub(super) fn diagnostic_line_is_covered(&self, position: u32) -> bool {
        self.diagnostic_lines.covered_line_at(position).is_some()
    }

    /// A covered list can exceed the width without breaking. Its optional
    /// comma only belongs to a layout that can move the closing delimiter.
    pub(super) fn diagnostic_keeps_list_inline(&self, content: Span) -> bool {
        !self.diagnostic_lines.is_empty()
            && self.terminal_close != Some(content.end)
            && self
                .diagnostic_lines
                .covered_line_at(content.start)
                .is_some_and(|line| content.end < line.span.end)
    }

    /// An interior directive can cover the closer on a line after the operand.
    pub(super) fn diagnostic_covers_closing_line(&self, enclosure: Span, content_end: u32) -> bool {
        self.diagnostic_lines
            .covered_line_at(enclosure.end - 1)
            .is_some_and(|line| {
                content_end <= line.span.start && enclosure.start < line.directive_end
            })
    }

    /// The sensitive physical line whose remaining source tokens are terminal punctuation.
    pub(super) fn diagnostic_terminal_suffix_line(&self, end: u32) -> Option<&DiagnosticLine> {
        self.diagnostic_lines.terminal_suffix_at(end)
    }

    pub(super) fn line_constraint(&self, start: u32, end: u32) -> LineConstraint {
        if !self.diagnostic_line_is_sensitive(start) {
            LineConstraint::Unconstrained
        } else {
            self.source_line_constraint(start, end)
        }
    }

    pub(super) fn source_line_constraint(&self, start: u32, end: u32) -> LineConstraint {
        match self.source_line_breaks(start, end) {
            0 => LineConstraint::SameLine,
            count => LineConstraint::NewLine(count),
        }
    }

    /// A receiver's generated pair uses the source opener's line relationship.
    /// The opener itself may be the only token on a covered line.
    pub(super) fn receiver_parentheses_constraints(
        &self,
        span: Span,
    ) -> (LineConstraint, LineConstraint) {
        if self.diagnostic_lines.is_empty() {
            return (LineConstraint::Unconstrained, LineConstraint::Unconstrained);
        }
        let before =
            self.ast.source()[..span.start as usize].trim_end_matches(is_source_whitespace);
        let opening = if before.ends_with('(') {
            self.line_constraint(before.len() as u32, span.start)
        } else {
            LineConstraint::Unconstrained
        };
        (opening, self.expression_closing_constraint(span.end))
    }

    /// A generated expression frame takes its closing gap from the source pair
    /// when that gap borders a diagnostic-sensitive line.
    pub(super) fn expression_closing_constraint(&self, end: u32) -> LineConstraint {
        if !self.diagnostic_line_is_sensitive(end) {
            return LineConstraint::Unconstrained;
        }
        let source = &self.ast.source()[end as usize..];
        let following = source.trim_start_matches(is_source_whitespace);
        if following.starts_with(')') {
            self.source_line_constraint(end, end + (source.len() - following.len()) as u32)
        } else {
            LineConstraint::Unconstrained
        }
    }

    pub(super) fn line_constraint_after_comments(
        &self,
        comments: &[Comment],
        start: u32,
        end: u32,
    ) -> LineConstraint {
        let previous = comments.last().map_or(start, |comment| comment.span.end);
        if comments
            .last()
            .is_some_and(|comment| comment.kind == CommentKind::Line)
        {
            self.source_line_constraint(previous, end)
        } else {
            self.line_constraint(previous, end)
        }
    }

    pub(super) fn diagnostic_range_is_sensitive(&self, span: Span) -> bool {
        let lines = &self.diagnostic_lines.lines;
        let first = lines.partition_point(|line| line.span.end < span.start);
        lines
            .get(first)
            .is_some_and(|line| line.sensitive_start <= span.end)
    }

    pub(super) fn opening_line_constraint(&self, span: Span) -> LineConstraint {
        if !self.diagnostic_line_is_sensitive(span.start) {
            return LineConstraint::Unconstrained;
        }
        let content = self.source(span).trim_start_matches(is_source_whitespace);
        self.line_constraint(span.start, span.end - content.len() as u32)
    }

    /// An interior packet can carry next-line coverage to the same retained head.
    /// Inline block directives do not reset coverage until the following line.
    pub(super) fn diagnostic_head_reset_coverage(
        &self,
        comments: &[Comment],
        opening: u32,
        head: u32,
    ) -> Option<DiagnosticCoverage> {
        let first = comments.first()?;
        if first.span.start <= opening {
            return None;
        }
        self.diagnostic_head_coverage(comments, head)
    }

    pub(super) fn diagnostic_head_coverage(
        &self,
        comments: &[Comment],
        head: u32,
    ) -> Option<DiagnosticCoverage> {
        let first = comments.first()?;
        let last = comments.last().unwrap_or(first);
        if last.span.end > head {
            return None;
        }
        let ends = &self.diagnostic_lines.directive_ends;
        let count = ends.partition_point(|&end| end <= last.span.end);
        let &end = count.checked_sub(1).and_then(|index| ends.get(index))?;
        if end < first.span.end || self.source_line_breaks(end, head) == 0 {
            return None;
        }
        let lines = &self.diagnostic_lines.lines;
        let index = lines.partition_point(|line| line.span.end < head);
        let line = lines.get(index)?;
        (line.directive_end == end && line.sensitive_start <= head && line.span.start <= head)
            .then_some(DiagnosticCoverage {
                directive_end: end,
                span: Span::new(line.sensitive_start, line.span.end),
            })
    }

    pub(super) fn diagnostic_directive_immediately_before(&self, position: u32) -> bool {
        let ends = &self.diagnostic_lines.directive_ends;
        let count = ends.partition_point(|&end| end <= position);
        ends[..count].last().is_some_and(|&end| {
            self.source(Span::new(end, position))
                .chars()
                .all(is_source_whitespace)
        })
    }

    pub(super) fn comment_is_diagnostic_directive(&self, comment: Comment) -> bool {
        self.diagnostic_lines
            .directive_ends
            .binary_search(&comment.span.end)
            .is_ok()
    }
}
