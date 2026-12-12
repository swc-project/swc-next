//! Immutable source-line coverage for line-scoped lint directives.

use std::num::NonZeroU32;

use super::coverage::{CoverageCommand, CoverageLines};
use swc_next_ecma_ast::{Comment, CommentKind, Span};

use super::Formatter;
use super::line_layout::LineConstraint;
use super::source::{is_directive_whitespace, is_source_whitespace};

const LINE_TERMINATORS: [char; 4] = ['\n', '\r', '\u{2028}', '\u{2029}'];

#[derive(Clone, Copy)]
struct SourceLine {
    start: usize,
    end: usize,
    next: usize,
}

impl SourceLine {
    fn containing(source: &str, offset: usize, lower_bound: usize) -> Self {
        let start =
            source[lower_bound..offset]
                .rfind(LINE_TERMINATORS)
                .map_or(lower_bound, |index| {
                    let terminator = lower_bound + index;
                    let width = if source.as_bytes()[terminator].is_ascii() {
                        1
                    } else {
                        '\u{2028}'.len_utf8()
                    };
                    terminator + width
                });
        Self::from_start(source, start, offset)
    }

    fn from_start(source: &str, start: usize, search_start: usize) -> Self {
        let end = source[search_start..]
            .find(LINE_TERMINATORS)
            .map_or(source.len(), |index| search_start + index);
        let next = match source.as_bytes().get(end) {
            Some(b'\r') if source.as_bytes().get(end + 1) == Some(&b'\n') => end + 2,
            Some(b'\r' | b'\n') => end + 1,
            Some(_) => end + '\u{2028}'.len_utf8(),
            None => end,
        };
        Self { start, end, next }
    }
}

#[derive(Clone, Copy)]
struct LineOrigin {
    marker: Option<Span>,
    multiple: bool,
}

impl LineOrigin {
    fn record(origin: &mut Option<Self>, marker: Option<Span>) {
        if let Some(first) = origin {
            first.multiple = true;
        } else {
            *origin = Some(Self {
                marker,
                multiple: false,
            });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LintLineKind {
    MarkerSuffix,
    SameLine,
    NextLine,
}

#[derive(Clone, Copy)]
struct LintLine {
    span: Span,
    /// The sole trailing same-line marker or preceding next-line marker.
    marker: Option<Span>,
    kind: LintLineKind,
}

fn push_line(
    lines: &mut Vec<LintLine>,
    line: SourceLine,
    origin: Option<LineOrigin>,
    kind: LintLineKind,
) {
    if line.start == line.end {
        return;
    }
    let Some(origin) = origin else { return };
    let span = Span::new(line.start as u32, line.end as u32);
    if let Some(previous) = lines.last_mut().filter(|previous| previous.span == span) {
        previous.marker = None;
        if kind == LintLineKind::NextLine {
            previous.kind = kind;
        }
    } else {
        lines.push(LintLine {
            span,
            marker: origin.marker.filter(|_| !origin.multiple),
            kind,
        });
    }
}

fn push_covered_lines(
    source: &str,
    comments: &mut &[Comment],
    lines: &mut Vec<LintLine>,
    line: SourceLine,
    same_line: Option<LineOrigin>,
    next_line: Option<LineOrigin>,
) {
    push_line(lines, line, same_line, LintLineKind::SameLine);
    if next_line.is_some() && line.next < source.len() {
        let target = SourceLine::from_start(source, line.next, line.next);
        // The source suffix before a covered line cannot acquire an extra
        // break. Keep this geometry separate from the line ESLint suppresses.
        if let Some(marker) = next_line.and_then(|origin| origin.marker)
            && (marker.end as usize) < line.end
            && lines.last().is_none_or(|last| last.span.end <= marker.end)
            && line_has_code(source, comments, marker.end as usize, line.end)
            && line_has_code(source, comments, target.start, target.end)
        {
            lines.push(LintLine {
                span: Span::new(marker.end, line.end as u32),
                marker: None,
                kind: LintLineKind::MarkerSuffix,
            });
        }
        push_line(lines, target, next_line, LintLineKind::NextLine);
    }
}

fn line_has_code(source: &str, comments: &mut &[Comment], mut start: usize, end: usize) -> bool {
    while let [comment, rest @ ..] = *comments {
        if comment.span.end as usize > start {
            break;
        }
        *comments = rest;
    }
    let has_code = |start, end| {
        start < end
            && !source[start..end]
                .trim_matches(is_source_whitespace)
                .is_empty()
    };
    for comment in comments
        .iter()
        .take_while(|comment| (comment.span.start as usize) < end)
    {
        if has_code(start, comment.span.start as usize) {
            return true;
        }
        start = (comment.span.end as usize).min(end);
    }
    has_code(start, end)
}

#[derive(Clone, Copy)]
pub(super) enum LintLineDirective {
    SameLine,
    NextLine,
}

#[derive(Clone, Copy)]
pub(super) enum CommentDirective {
    LintLine(LintLineDirective),
    LintRange,
    Coverage(CoverageCommand),
}

fn eslint_directive(marker: &str) -> Option<CommentDirective> {
    let value = marker.strip_prefix("eslint-")?;
    let (rest, directive) = if let Some(rest) = value.strip_prefix("disable") {
        if let Some(rest) = rest.strip_prefix("-next-line") {
            (
                rest,
                CommentDirective::LintLine(LintLineDirective::NextLine),
            )
        } else if let Some(rest) = rest.strip_prefix("-line") {
            (
                rest,
                CommentDirective::LintLine(LintLineDirective::SameLine),
            )
        } else {
            (rest, CommentDirective::LintRange)
        }
    } else {
        (value.strip_prefix("enable")?, CommentDirective::LintRange)
    };
    rest.chars()
        .next()
        .is_none_or(is_source_whitespace)
        .then_some(directive)
}

#[derive(Clone, Copy)]
struct DirectiveMarker {
    span: Span,
    kind: CommentDirective,
}

struct EffectiveLineDirectives {
    list_extent: Span,
    has_next_line: bool,
}

#[derive(Clone, Copy, Default)]
pub(super) struct RuntimeListLint {
    pub(super) owns_marker: bool,
    pub(super) protect_items: bool,
}

#[derive(Default)]
pub(super) struct LintLineCoverage {
    lines: Vec<LintLine>,
    /// A grouped continuation can leave a preceding next-line target with its caller.
    layout_start: u32,
    suppression_markers: Vec<Span>,
    directives: Vec<DirectiveMarker>,
    // Raw directive facts include invalid multiline same-line markers;
    // only effective line markers enter this source-ordered index.
    line_markers: Vec<u32>,
    // The first marker through the last possible target bounds both list queries.
    effective: Option<EffectiveLineDirectives>,
}

/// Lexical markers found by the file's comment pass, before line coverage.
#[derive(Default)]
pub(super) struct LintCommentMarkers {
    suppression_markers: Vec<Span>,
    directives: Vec<DirectiveMarker>,
}

impl LintCommentMarkers {
    pub(super) fn coverage_lines<'ast>(
        &self,
        source: &str,
        allocator: &'ast swc_next_allocator::Allocator,
    ) -> CoverageLines<'ast> {
        let markers = self
            .directives
            .iter()
            .filter_map(|marker| match marker.kind {
                CommentDirective::Coverage(command) => Some((marker.span.start, command)),
                _ => None,
            });
        CoverageLines::new(source, markers, allocator)
    }

    pub(super) fn record(&mut self, comment: Comment, value: &str) {
        let kind = if comment.kind == CommentKind::Block
            && let Some(command) = CoverageCommand::parse(value)
        {
            CommentDirective::Coverage(command)
        } else {
            let marker = value.trim_start_matches(is_source_whitespace);
            match marker.as_bytes().first() {
                Some(b'p') => {
                    if value.trim_matches(is_directive_whitespace) == "prettier-ignore" {
                        self.suppression_markers.push(comment.span);
                    }
                    return;
                }
                Some(b'e') => match eslint_directive(marker) {
                    Some(directive) => directive,
                    None => return,
                },
                _ => return,
            }
        };
        self.directives.push(DirectiveMarker {
            span: comment.span,
            kind,
        });
    }
}

impl LintLineCoverage {
    pub(super) fn new(source: &str, mut comments: &[Comment], markers: LintCommentMarkers) -> Self {
        let LintCommentMarkers {
            suppression_markers,
            directives,
        } = markers;
        let mut line_markers = Vec::new();
        let mut lines = Vec::new();
        let mut line: Option<SourceLine> = None;
        let mut has_next_line = false;
        let mut same_line = None;
        let mut next_line = None;
        for (index, &DirectiveMarker { span, kind }) in directives.iter().enumerate() {
            let CommentDirective::LintLine(kind) = kind else {
                continue;
            };
            // A same-line directive is invalid in a multiline block. A
            // next-line directive instead uses the comment's ending line.
            if matches!(kind, LintLineDirective::SameLine)
                && source[span.start as usize..span.end as usize]
                    .contains(['\r', '\n', '\u{2028}', '\u{2029}'])
            {
                continue;
            }
            line_markers.push(index as u32);
            let offset = span.end as usize;
            // Reuse each line for all of its markers; later searches cannot
            // revisit the preceding line even when a comment spans lines.
            if line.is_none_or(|line| offset > line.end) {
                let lower_bound = if let Some(previous) = line {
                    push_covered_lines(
                        source,
                        &mut comments,
                        &mut lines,
                        previous,
                        same_line,
                        next_line,
                    );
                    previous.next
                } else {
                    0
                };
                line = Some(SourceLine::containing(source, offset, lower_bound));
                same_line = None;
                next_line = None;
            }
            match kind {
                LintLineDirective::SameLine => {
                    let is_suffix = line.is_some_and(|line| {
                        source[offset..line.end]
                            .chars()
                            .all(super::source::is_source_horizontal_whitespace)
                    });
                    LineOrigin::record(&mut same_line, is_suffix.then_some(span));
                }
                LintLineDirective::NextLine => {
                    has_next_line = true;
                    LineOrigin::record(&mut next_line, Some(span));
                }
            }
        }
        if let Some(line) = line {
            push_covered_lines(
                source,
                &mut comments,
                &mut lines,
                line,
                same_line,
                next_line,
            );
        }
        let effective = line_markers
            .first()
            .zip(line_markers.last())
            .map(|(&first, &last)| {
                let last_marker = directives[last as usize].span.end;
                let end = lines
                    .last()
                    .map_or(last_marker, |line| last_marker.max(line.span.end));
                EffectiveLineDirectives {
                    list_extent: Span::new(directives[first as usize].span.start, end),
                    has_next_line,
                }
            });
        Self {
            lines,
            layout_start: 0,
            suppression_markers,
            directives,
            effective,
            line_markers,
        }
    }

    fn list_owns_line(&self, span: Span, directives: &EffectiveLineDirectives) -> bool {
        span.end > directives.list_extent.start
            && span.start < directives.list_extent.end
            && (self.has_line_directive_in(span)
                || directives.has_next_line
                    && self
                        .entry_at(span.start)
                        .is_some_and(|line| line.kind == LintLineKind::NextLine))
    }

    fn first_intersection(&self, span: Span) -> Option<usize> {
        let start = span.start.max(self.layout_start);
        if start >= span.end
            || self
                .lines
                .first()
                .is_none_or(|line| span.end <= line.span.start)
            || self.lines.last().is_some_and(|line| line.span.end <= start)
        {
            return None;
        }
        let first = self.lines.partition_point(|line| line.span.end <= start);
        (self.lines[first].span.start < span.end).then_some(first)
    }

    /// Only lines on which ESLint suppresses diagnostics.
    pub(super) fn intersects(&self, span: Span) -> bool {
        let Some(first) = self.first_intersection(span) else {
            return false;
        };
        self.lines[first].kind != LintLineKind::MarkerSuffix
            || self
                .lines
                .get(first + 1)
                .is_some_and(|next| next.span.start < span.end)
    }

    /// Includes the code between an inline directive and its covered line.
    fn layout_intersects(&self, span: Span) -> bool {
        self.first_intersection(span).is_some()
    }

    #[cold]
    fn touches_gap(&self, start: u32, end: u32) -> bool {
        let start = start.max(self.layout_start);
        if start > end {
            return false;
        }
        let first = self.lines.partition_point(|line| line.span.end <= start);
        self.lines
            .get(first)
            .is_some_and(|line| line.span.start <= end)
    }

    fn entry_at(&self, offset: u32) -> Option<LintLine> {
        if offset < self.layout_start {
            return None;
        }
        let first = self.lines.partition_point(|line| line.span.end <= offset);
        self.lines
            .get(first)
            .filter(|line| line.span.start <= offset)
            .copied()
    }

    fn line_at(&self, offset: u32) -> Option<Span> {
        self.entry_at(offset).map(|line| line.span)
    }

    fn first_marker_at_or_after(&self, start: u32) -> Option<&DirectiveMarker> {
        let first = self
            .line_markers
            .partition_point(|&index| self.directives[index as usize].span.start < start);
        self.line_markers
            .get(first)
            .map(|&index| &self.directives[index as usize])
    }

    fn has_line_directive_in(&self, span: Span) -> bool {
        self.first_marker_at_or_after(span.start)
            .is_some_and(|marker| marker.span.end <= span.end)
    }

    fn gap_owns_next_line(&self, gap: Span) -> bool {
        let Some(line) = self
            .entry_at(gap.end)
            .filter(|line| line.kind == LintLineKind::NextLine)
        else {
            return false;
        };
        if let Some(marker) = line.marker {
            return gap.start <= marker.start && marker.end <= gap.end;
        }
        // A multiply covered line has no sole marker. Since a next-line directive
        // covers this line, the last such marker before it came from the previous line.
        let end = self
            .line_markers
            .partition_point(|&index| self.directives[index as usize].span.end <= line.span.start);
        self.line_markers[..end]
            .iter()
            .rev()
            .map(|&index| &self.directives[index as usize])
            .take_while(|marker| gap.start <= marker.span.start)
            .any(|marker| {
                matches!(
                    marker.kind,
                    CommentDirective::LintLine(LintLineDirective::NextLine)
                )
            })
    }

    fn is_next_line_directive(&self, span: Span) -> bool {
        self.first_marker_at_or_after(span.start)
            .is_some_and(|marker| {
                marker.span == span
                    && matches!(
                        marker.kind,
                        CommentDirective::LintLine(LintLineDirective::NextLine)
                    )
            })
    }

    fn first_directive_at_or_after(&self, start: u32) -> Option<&DirectiveMarker> {
        let first = self
            .directives
            .partition_point(|marker| marker.span.start < start);
        self.directives.get(first)
    }

    fn comment_directive(&self, span: Span) -> Option<CommentDirective> {
        self.first_directive_at_or_after(span.start)
            .filter(|marker| marker.span == span)
            .map(|marker| marker.kind)
    }

    fn has_comment_directive_in(&self, span: Span) -> bool {
        self.first_directive_at_or_after(span.start)
            .is_some_and(|marker| marker.span.end <= span.end)
    }

    pub(super) fn has_coverage_command_in(&self, span: Span) -> bool {
        let first = self
            .directives
            .partition_point(|marker| marker.span.start < span.start);
        self.directives[first..]
            .iter()
            .take_while(|marker| marker.span.end <= span.end)
            .any(|marker| matches!(marker.kind, CommentDirective::Coverage(_)))
    }

    fn has_suppression(&self, span: Span) -> bool {
        let first = self
            .suppression_markers
            .partition_point(|marker| marker.start < span.start);
        self.suppression_markers
            .get(first)
            .is_some_and(|marker| marker.end <= span.end)
    }

    pub(super) fn has_suppressions(&self) -> bool {
        !self.suppression_markers.is_empty()
    }
}

impl Formatter<'_, '_> {
    pub(super) fn lint_line_intersects(&self, span: Span) -> bool {
        self.lint_lines.layout_intersects(span)
    }

    pub(super) fn has_lint_line_directives(&self) -> bool {
        self.lint_lines.effective.is_some()
    }

    pub(super) fn comment_directive(&self, comment: Comment) -> Option<CommentDirective> {
        self.lint_lines.comment_directive(comment.span)
    }

    pub(super) fn has_comment_directive_in(&self, span: Span) -> bool {
        self.lint_lines.has_comment_directive_in(span)
    }

    pub(super) fn has_line_directive_in(&self, span: Span) -> bool {
        self.has_lint_line_directives() && self.lint_lines.has_line_directive_in(span)
    }

    pub(super) fn is_next_line_directive(&self, span: Span) -> bool {
        let lines = &self.lint_lines;
        lines
            .effective
            .as_ref()
            .is_some_and(|directives| directives.has_next_line)
            && lines.is_next_line_directive(span)
    }

    pub(super) fn lint_line_at(&self, offset: u32) -> Option<Span> {
        self.lint_lines.line_at(offset)
    }

    pub(super) fn lint_marker_suffix_at(&self, offset: u32) -> Option<Span> {
        self.lint_lines
            .entry_at(offset)
            .filter(|line| line.kind == LintLineKind::MarkerSuffix)
            .map(|line| line.span)
    }

    pub(super) fn lint_next_line_at(&self, offset: u32) -> Option<Span> {
        self.lint_lines
            .entry_at(offset)
            .filter(|line| line.kind == LintLineKind::NextLine)
            .map(|line| line.span)
    }

    pub(super) fn lint_next_line_covers(&self, offset: u32) -> bool {
        self.lint_next_line_at(offset).is_some()
    }

    /// A child on a covered line owns the trailing same-line marker inside it.
    pub(super) fn trailing_lint_line_start(&self, child: Span) -> Option<u32> {
        let line = self.lint_lines.entry_at(child.start)?;
        let marker = line.marker?;
        (line.kind != LintLineKind::NextLine
            && child.start <= marker.start
            && marker.end <= child.end)
            .then_some(line.span.start)
    }

    /// Include the following token's start when resolving physical line ownership.
    #[inline]
    pub(super) fn lint_gap_is_covered(&self, start: u32, end: u32) -> bool {
        let lines = &self.lint_lines;
        start <= end
            && lines
                .lines
                .first()
                .is_some_and(|line| line.span.start <= end)
            && lines.lines.last().is_some_and(|line| start < line.span.end)
            && lines.touches_gap(start, end)
    }

    #[inline]
    pub(super) fn lint_gap_constraint(&self, start: u32, end: u32) -> Option<LineConstraint> {
        self.lint_gap_is_covered(start, end)
            .then(|| self.source_line_constraint(start, end))
    }

    /// A gap cannot split covered tokens or pull an uncovered token onto their line.
    #[inline]
    pub(super) fn token_gap_constraint(&self, start: u32, end: u32) -> LineConstraint {
        if self.lint_lines.lines.is_empty() && self.diagnostic_lines.is_empty() {
            return LineConstraint::Unconstrained;
        }
        if self.lint_gap_is_covered(start.saturating_sub(1), end) {
            self.source_line_constraint(start, end)
        } else {
            self.line_constraint(start, end)
        }
    }

    /// A next-line directive can cover either edge of a comment gap.
    pub(super) fn lint_next_line_gap_constraint(
        &self,
        comment_end: u32,
        next_start: u32,
    ) -> Option<LineConstraint> {
        let lines = &self.lint_lines;
        if comment_end > next_start
            || lines
                .effective
                .as_ref()
                .is_none_or(|directives| !directives.has_next_line)
        {
            return None;
        }
        [comment_end.saturating_sub(1), next_start]
            .into_iter()
            .any(|edge| {
                lines
                    .entry_at(edge)
                    .is_some_and(|line| line.kind == LintLineKind::NextLine)
            })
            .then(|| self.source_line_constraint(comment_end, next_start))
    }

    /// A directive targeting the header keyword owns that header's physical line.
    #[inline]
    pub(super) fn lint_header_line_end(&self, keyword_end: u32) -> Option<NonZeroU32> {
        let lines = &self.lint_lines;
        if lines
            .effective
            .as_ref()
            .is_none_or(|directives| !directives.has_next_line)
        {
            return None;
        }
        NonZeroU32::new(self.lint_next_line_at(keyword_end.checked_sub(1)?)?.end)
    }

    pub(super) fn lint_control_header_line_end(
        &self,
        keyword_end: u32,
        closing_end: u32,
        body_start: u32,
    ) -> Option<NonZeroU32> {
        let line = self.lint_lines.entry_at(keyword_end.checked_sub(1)?)?;
        if line.kind == LintLineKind::NextLine {
            return NonZeroU32::new(line.span.end);
        }
        // A block marker between `)` and the body is not a line suffix
        // when the opening brace follows it on the same line.
        if line.kind == LintLineKind::SameLine
            && closing_end < line.span.end
            && self.has_line_directive_in(Span::new(closing_end, body_start.min(line.span.end)))
        {
            return NonZeroU32::new(line.span.end);
        }
        let marker = line.marker.filter(|marker| body_start < marker.start)?;
        let gap = self
            .source(Span::new(body_start, marker.start))
            .strip_prefix('{')?;
        if !gap
            .chars()
            .all(super::source::is_source_horizontal_whitespace)
        {
            return None;
        }
        NonZeroU32::new(line.span.end)
    }

    /// The following token is on the line targeted by a marker inside this gap.
    pub(super) fn lint_gap_owns_next_line(&self, gap: Span) -> bool {
        gap.start < gap.end
            && self
                .lint_lines
                .effective
                .as_ref()
                .is_some_and(|directives| directives.has_next_line)
            && self.lint_lines.gap_owns_next_line(gap)
    }

    /// A list owns its markers and can also start on the explicit target of a
    /// next-line directive. A later suffix outside the list belongs to its parent.
    pub(super) fn lint_list_owns_line(&self, span: Span) -> bool {
        let lines = &self.lint_lines;
        lines
            .effective
            .as_ref()
            .is_some_and(|directives| lines.list_owns_line(span, directives))
    }

    pub(super) fn runtime_list_lint(&self, list: Span, content: Span) -> RuntimeListLint {
        let lines = &self.lint_lines;
        let Some(directives) = &lines.effective else {
            return RuntimeListLint::default();
        };
        let owns_marker = lines.list_owns_line(list, directives);
        // A marker owned by the containing expression can still cover its operands.
        RuntimeListLint {
            owns_marker,
            protect_items: owns_marker || lines.layout_intersects(content),
        }
    }

    pub(super) fn runtime_call_lint(
        &self,
        list: Span,
        content: Span,
        callee_end: u32,
        opening: Option<Span>,
    ) -> (RuntimeListLint, Option<LineConstraint>) {
        let lint = self.runtime_list_lint(list, content);
        let opening = opening.filter(|_| lint.protect_items).and_then(|gap| {
            if lint.owns_marker
                && let Some(owned) = self.lint_list_opening_constraint(gap)
            {
                return Some(owned);
            }
            // A suffix beyond the call can cover both the callee and its first operand.
            // Breaking after the opener would leave the callee outside that line.
            let line = self.lint_line_at(callee_end.checked_sub(1)?)?;
            (gap.end < line.end).then_some(LineConstraint::SameLine)
        });
        (lint, opening)
    }

    /// Once the head starts the target line, an independently grouped continuation
    /// can wrap. Directives inside that continuation still govern their own lines.
    #[cold]
    pub(super) fn with_lint_continuation<T>(
        &mut self,
        head_end: u32,
        opening: u32,
        write: impl FnOnce(&mut Self, bool) -> T,
    ) -> T {
        if let Some(line) = head_end
            .checked_sub(1)
            .and_then(|offset| self.lint_lines.entry_at(offset))
            && line.kind == LintLineKind::NextLine
            && line.marker.is_some()
            && opening < line.span.end
        {
            let previous = std::mem::replace(&mut self.lint_lines.layout_start, line.span.end);
            let result = write(self, true);
            self.lint_lines.layout_start = previous;
            result
        } else {
            write(self, false)
        }
    }

    pub(super) fn lint_list_opening_constraint(&self, gap: Span) -> Option<LineConstraint> {
        if !self.lint_list_owns_line(Span::new(gap.start.checked_sub(1)?, gap.end)) {
            return None;
        }
        self.lint_opening_constraint(gap.start, gap.end)
    }

    pub(super) fn lint_opening_constraint(&self, start: u32, first: u32) -> Option<LineConstraint> {
        if start == 0 || start > first || !self.lint_line_intersects(Span::new(start - 1, start)) {
            return None;
        }
        let next = self
            .source_comments_in_range(Span::new(start, first))
            .first()
            .map_or(first, |comment| comment.span.start);
        Some(self.source_line_constraint(start, next))
    }

    /// A directive can cover tokens on both sides of the brace even when
    /// its comment belongs to the header, a child, or an enclosing list.
    pub(super) fn lint_brace_owns_line(
        &self,
        brace: u32,
        body: Span,
        enclosing_header: Option<Span>,
        adjacent_item: impl FnOnce() -> Option<Span>,
    ) -> bool {
        let Some(line) = self.lint_lines.entry_at(brace) else {
            return false;
        };
        let Some(marker) = line.marker else {
            return true;
        };
        let opening = brace == body.start;
        let adjacent = adjacent_item();
        let covers_adjacent = adjacent.is_some_and(|item| {
            let edge = if opening { item.start } else { item.end - 1 };
            line.span.start <= edge && edge < line.span.end
        });
        if line.kind == LintLineKind::NextLine
            && enclosing_header.is_some_and(|head| {
                head.start <= marker.start && marker.end <= head.end && line.span.start < head.end
            })
        {
            return covers_adjacent;
        }
        if body.end <= marker.start {
            // The brace shares coverage with the body item even when the
            // marker follows the parent's punctuation.
            return covers_adjacent
                || self
                    .source(Span::new(body.end, marker.start))
                    .chars()
                    .all(super::source::is_source_whitespace);
        }
        let child_contains_marker = adjacent.is_some_and(|item| {
            item.start <= marker.start
                && marker.end <= item.end
                && (item.start < line.span.start || line.span.end < item.end)
        });
        !child_contains_marker
            || covers_adjacent
                && opening
                && enclosing_header.is_some_and(|head| line.span.start <= head.start)
    }

    /// A marker inside the last parameter or an empty list belongs to that
    /// source node even when the closing delimiter shares its target line.
    pub(super) fn parameter_lint_owner(
        &self,
        list: Span,
        owner: impl FnOnce() -> Option<Span>,
    ) -> Option<Span> {
        let line = self.lint_lines.entry_at(list.end.checked_sub(1)?)?;
        let marker = line
            .marker
            .filter(|_| line.kind == LintLineKind::NextLine)?;
        let owner = owner()?;
        (owner.start <= marker.start && marker.end <= owner.end && line.span.start < owner.end)
            .then_some(owner)
    }

    /// Keep a real closing token with the covered source line before it.
    pub(super) fn lint_closing_constraint(&self, end: u32, close: u32) -> Option<LineConstraint> {
        if end == 0 || end > close {
            return None;
        }
        self.lint_line_at(end - 1)
            .filter(|line| close < line.end)
            .map(|_| LineConstraint::SameLine)
    }

    /// A closer can be the first token after a directive. A marker owned by
    /// the last item only constrains that item, even if the closer shares its line.
    pub(super) fn enclosing_lint_close(&self, content: Span, end: u32) -> Option<LineConstraint> {
        if !self.has_lint_line_directives() || end > content.end {
            return None;
        }
        if matches!(
            self.lint_adjacent_to_token(content.end),
            Some(LintLineDirective::NextLine)
        ) && self.source_line_breaks(end, content.end) != 0
        {
            return Some(LineConstraint::NewLine(1));
        }
        let line = self.lint_lines.entry_at(end.checked_sub(1)?)?;
        if content.end >= line.span.end
            || line
                .marker
                .is_some_and(|marker| content.start <= marker.end && marker.end <= content.end)
        {
            return None;
        }
        Some(LineConstraint::SameLine)
    }

    /// A comma on a later source line can itself be adjacent to the directive.
    pub(super) fn lint_attaches_to_detached_comma(&self, item_end: u32, position: u32) -> bool {
        item_end < position
            && self.lint_adjacent_to_token(position).is_some()
            && self.source_line_breaks(item_end, position) != 0
    }

    fn lint_adjacent_to_token(&self, position: u32) -> Option<LintLineDirective> {
        let line = self.lint_lines.entry_at(position)?;
        let marker = line.marker?;
        if line.kind == LintLineKind::NextLine {
            return self
                .source(Span::new(line.span.start, position))
                .chars()
                .all(super::source::is_source_horizontal_whitespace)
                .then_some(LintLineDirective::NextLine);
        }
        (position < marker.start
            && self
                .source(Span::new(position, marker.start))
                .chars()
                .skip(1)
                .all(super::source::is_source_horizontal_whitespace))
        .then_some(LintLineDirective::SameLine)
    }

    pub(super) fn has_suppression_in(&self, span: Span) -> bool {
        self.has_suppression && self.lint_lines.has_suppression(span)
    }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::{Lang, Span};
    use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options, Parser};

    use super::{LintLineCoverage, LintLineKind};
    use crate::formatter::comments::{CommentCursor, FileCommentAnalysis};

    fn coverage(source: &str) -> (&str, LintLineCoverage) {
        let allocator = Allocator::new();
        let options = Options {
            lang: Lang::Ts,
            comments: CommentMode::Flat,
            ..Options::default()
        };
        let parsed = Parser::init(&allocator, source, options, NoTokenParserConfig).parse();
        assert!(parsed.diagnostics.is_empty());
        // SAFETY: All inspected comments come from this unmodified parsed AST.
        (
            source,
            FileCommentAnalysis::new(unsafe { parsed.ast.ast() }, &allocator, false).lint_lines,
        )
    }

    fn text_span(source: &str, text: &str) -> Span {
        let start = source.find(text).unwrap() as u32;
        Span::new(start, start + text.len() as u32)
    }

    #[test]
    fn source_directive_comments() {
        let source = "a, /* eslint-disable-next-line */\nb";
        let allocator = Allocator::new();
        let options = Options {
            comments: CommentMode::Flat,
            ..Options::default()
        };
        let parsed = Parser::init(&allocator, source, options, NoTokenParserConfig).parse();
        assert!(parsed.diagnostics.is_empty());
        // SAFETY: The parsed AST is not modified while its comments are queried.
        let ast = unsafe { parsed.ast.ast() };
        let span = ast.comments()[0].span;
        let mut cursor = CommentCursor::new(ast.comments());
        let coverage = FileCommentAnalysis::new(ast, &allocator, false).lint_lines;

        assert!(coverage.has_line_directive_in(span));
        cursor.take(1);
        assert!(cursor.in_range(span).is_empty());
        assert!(coverage.has_line_directive_in(span));
        assert!(!coverage.has_line_directive_in(Span::new(0, span.start)));
    }

    #[test]
    fn lint_layout_owners() {
        let (source, lines) = coverage("value; // eslint-disable-line");
        let line = lines.entry_at(0).unwrap();
        assert_eq!(
            line.marker,
            Some(text_span(source, "// eslint-disable-line"))
        );

        let (source, lines) = coverage("value /* eslint-disable-line */  \nnext;");
        assert_eq!(
            lines.entry_at(0).unwrap().marker,
            Some(text_span(source, "/* eslint-disable-line */")),
        );

        let (_, lines) = coverage("value /* eslint-disable-line */ + next;");
        assert_eq!(lines.entry_at(0).unwrap().marker, None);

        let (source, lines) = coverage("// eslint-disable-next-line\nvalue;");
        let value = text_span(source, "value");
        assert_eq!(
            lines.entry_at(value.start).unwrap().marker,
            Some(text_span(source, "// eslint-disable-next-line")),
        );

        let (source, lines) = coverage("call(/* eslint-disable-next-line */ key,\nother);");
        assert_eq!(
            lines.entry_at(text_span(source, "key").start).unwrap().kind,
            LintLineKind::MarkerSuffix
        );
        let other = text_span(source, "other");
        assert_eq!(
            lines.entry_at(other.start).unwrap().kind,
            LintLineKind::NextLine
        );
        assert_eq!(
            lines.entry_at(other.start).unwrap().marker,
            Some(text_span(source, "/* eslint-disable-next-line */")),
        );

        let (source, lines) =
            coverage("call(/* eslint-disable-next-line */ key,\n/* note */\nother);");
        assert!(lines.entry_at(text_span(source, "key").start).is_none());
        assert!(lines.entry_at(text_span(source, "other").start).is_none());

        let (source, lines) = coverage(
            "/* eslint-disable-next-line */ call(); // eslint-disable-line\nvalue; // eslint-disable-line",
        );
        let value = text_span(source, "value");
        assert_eq!(lines.entry_at(value.start).unwrap().marker, None);
    }

    #[test]
    fn line_coverage() {
        let (source, lines) = coverage("one; /* eslint-disable-line */ two;\nthree;");
        assert!(lines.intersects(text_span(source, "one")));
        assert!(lines.intersects(text_span(source, "two")));
        assert!(!lines.intersects(text_span(source, "three")));

        let (source, lines) = coverage(
            "α; /* eslint-disable-next-line */ /* eslint-disable-line */\nβ; /* eslint-disable-line */\nγ;",
        );
        let first = text_span(source, "α");
        let second = text_span(source, "β");
        let first_end = source.find('\n').unwrap() as u32;
        let second_end = source.rfind('\n').unwrap() as u32;
        assert_eq!(lines.line_at(first.start), Some(Span::new(0, first_end)));
        assert_eq!(
            lines.line_at(second.start),
            Some(Span::new(first_end + 1, second_end))
        );
        assert_eq!(lines.line_at(first_end), None);
        assert!(!lines.intersects(Span::new(first_end, first_end)));
        assert!(!lines.intersects(text_span(source, "γ")));

        let (source, lines) = coverage("α; /* \u{feff}eslint-disable-line\u{85}rule */\nβ;");
        assert!(lines.intersects(text_span(source, "α")));
        assert!(!lines.intersects(text_span(source, "β")));

        let (_, lines) = coverage("α; /* eslint-disable-lineSuffix */\nβ;");
        assert!(lines.effective.is_none());

        let (source, lines) = coverage("// eslint-disable-next-line\r\none;\r\ntwo;");
        assert!(lines.intersects(text_span(source, "one")));
        assert!(!lines.intersects(text_span(source, "two")));

        let (source, lines) = coverage("/* eslint-disable-next-line */\u{2028}one;\u{2029}two;");
        assert!(lines.intersects(text_span(source, "one")));
        assert!(!lines.intersects(text_span(source, "two")));

        let (source, lines) = coverage("one; // eslint-disable-line\ntwo;");
        assert!(lines.intersects(text_span(source, "one")));
        assert!(!lines.intersects(text_span(source, "two")));

        for newline in ["\n", "\r", "\r\n", "\u{2028}", "\u{2029}"] {
            let source = format!(
                "/* eslint-disable-next-line{newline} no-undef{newline}*/ same;{newline}one;{newline}two;"
            );
            let (_, lines) = coverage(&source);
            assert!(!lines.intersects(text_span(&source, "same")));
            assert!(lines.intersects(text_span(&source, "one")));
            assert!(!lines.intersects(text_span(&source, "two")));
        }

        let (source, lines) = coverage("/* eslint-disable-line\n*/ one;");
        assert!(!lines.intersects(text_span(source, "one")));

        let (source, lines) = coverage("/* eslint-disable-next-line\n*/\n\none;");
        assert!(!lines.intersects(text_span(source, "one")));

        let (source, lines) = coverage("/* prettier-ignore */ one; two;");
        assert!(lines.has_suppression(text_span(source, "/* prettier-ignore */")));
        assert!(!lines.has_suppression(text_span(source, "two")));
    }
}
