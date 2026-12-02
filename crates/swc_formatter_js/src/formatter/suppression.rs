//! Ignore targets resolved at their owning syntax boundaries.

use swc_next_ecma_ast::{Ast, Comment, CommentKind, Span};

use super::{
    Formatter,
    comments::SourceCommentText,
    diagnostics::LineConstraint,
    source::{is_source_horizontal_whitespace, is_source_whitespace},
};
use crate::{FormatError, document::Writer};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ContentMode {
    Formatted,
    Verbatim,
}

#[derive(Clone, Copy)]
pub(super) enum DelimitedFollowing {
    Node,
    ModuleSpecifier,
    End,
}

#[derive(Clone, Copy)]
pub(super) enum ListPredecessor {
    Opening(u32),
    Item(Span),
}

#[derive(Clone, Copy)]
pub(super) struct DelimitedSourceGap {
    pub(super) source: Span,
    pub(super) end: u32,
    pub(super) following: LineConstraint,
    pub(super) ends_in_line_comment: bool,
    pub(super) leading_line: bool,
    pub(super) contains_line: bool,
    break_parent: bool,
}

#[derive(Clone, Copy)]
pub(super) struct DelimitedSuppression {
    pub(super) preceding: Option<Span>,
    pub(super) following: ContentMode,
}

impl DelimitedSuppression {
    pub(super) fn item_mode(item: Span, leading: ContentMode, tail: Option<Self>) -> ContentMode {
        if tail.is_some_and(|source| source.preceding == Some(item)) {
            ContentMode::Verbatim
        } else {
            leading
        }
    }
}

/// Source-run placement is intrinsic; the consumer decides whether it supplies
/// the terminal boundary needed by an own-line trailing suppression.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TrailingSuppression {
    Inline,
    Terminal,
}

#[derive(Clone, Copy)]
pub(super) enum SuppressionPosition {
    OwnLine,
    EndOfLine,
    Inline,
}

pub(super) fn is_suppression_comment(ast: &Ast<'_>, comment: Comment) -> bool {
    let value = ast.get_utf8(comment.value(ast.source().as_bytes()));
    is_suppression_value(value)
}

fn is_suppression_value(value: &str) -> bool {
    is_suppression_marker(value.trim_start_matches(is_ignore_whitespace))
}

fn is_ignore_whitespace(character: char) -> bool {
    is_source_whitespace(character) && character != '\u{85}'
}

fn is_suppression_marker(marker: &str) -> bool {
    marker
        .strip_prefix("prettier-ignore")
        .is_some_and(|suffix| suffix.chars().all(is_ignore_whitespace))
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
    Coverage,
}

pub(super) fn classify_lint_comment(
    value: &str,
    kind: CommentKind,
) -> (bool, Option<CommentDirective>) {
    if kind == CommentKind::Block && is_coverage_directive(value) {
        return (false, Some(CommentDirective::Coverage));
    }
    let marker = value.trim_start_matches(is_source_whitespace);
    match marker.as_bytes().first() {
        // Preserve the ignore recognizer's narrower whitespace rule.
        Some(b'p') => (
            is_suppression_marker(marker)
                && !value[..value.len() - marker.len()].contains('\u{85}'),
            None,
        ),
        Some(b'e') => (false, eslint_directive(marker)),
        _ => (false, None),
    }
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

fn is_coverage_directive(value: &str) -> bool {
    let (prefix, supports_next) = match value.as_bytes() {
        [b' ', b'c', ..] => (" c8 ignore ", true),
        [b' ', b'v', ..] => (" v8 ignore ", true),
        // The coverage consumer's range pattern `[c|v]8` also accepts `|8`.
        [b' ', b'|', ..] => (" |8 ignore ", false),
        [b' ', b'n', ..] => {
            return value.strip_prefix(" node:coverage ").is_some_and(|mode| {
                mode.starts_with("ignore next")
                    || mode.starts_with("disable")
                    || mode.starts_with("enable")
            });
        }
        _ => return false,
    };
    value.strip_prefix(prefix).is_some_and(|mode| {
        supports_next && mode.starts_with("next")
            || mode.starts_with("start")
            || mode.starts_with("stop")
    })
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    #[inline]
    pub(super) fn suppression_position(
        &self,
        comments: &[Comment],
        following_start: u32,
    ) -> Option<SuppressionPosition> {
        if !self.has_suppression {
            return None;
        }
        self.suppressed_comment_runs(comments, following_start)
            .next()
            .map(|(_, position)| position)
    }

    pub(super) fn suppression_positions<'a>(
        &'a self,
        comments: &'a [Comment],
        following_start: u32,
    ) -> impl Iterator<Item = SuppressionPosition> + 'a {
        self.suppressed_comment_runs(comments, following_start)
            .map(|(_, position)| position)
    }

    /// Physical runs stop at punctuation and line breaks and share source placement.
    /// Syntax owners resolve each marker's actual target, including Block/Line differences.
    pub(super) fn suppressed_comment_runs<'a>(
        &'a self,
        comments: &'a [Comment],
        following_start: u32,
    ) -> impl Iterator<Item = (&'a [Comment], SuppressionPosition)> + 'a {
        self.suppression_runs_with_remainder(comments)
            .map(move |(run, remaining)| {
                let following = remaining
                    .first()
                    .map_or(following_start, |comment| comment.span.start);
                let position =
                    self.source_comment_run_position(run[0], run[run.len() - 1], following);
                (run, position)
            })
    }

    fn suppression_runs_with_remainder<'a>(
        &'a self,
        comments: &'a [Comment],
    ) -> impl Iterator<Item = (&'a [Comment], &'a [Comment])> + 'a {
        let mut remaining = if self.has_suppression { comments } else { &[] };
        remaining
            .chunk_by(|left, right| {
                self.source(Span::new(left.span.end, right.span.start))
                    .chars()
                    .all(|character| {
                        is_source_whitespace(character)
                            && !matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}')
                    })
            })
            .filter_map(move |run| {
                remaining = &remaining[run.len()..];
                (self.content_mode(run) == ContentMode::Verbatim).then_some((run, remaining))
            })
    }

    /// Physical placement belongs to the original run and its actual next frontier.
    pub(super) fn source_comment_run_position(
        &self,
        first: Comment,
        last: Comment,
        following: u32,
    ) -> SuppressionPosition {
        if self.source_position_starts_line(first.span.start) {
            SuppressionPosition::OwnLine
        } else if self.comment_run_ends_line(last, following) {
            SuppressionPosition::EndOfLine
        } else {
            SuppressionPosition::Inline
        }
    }

    pub(super) fn comment_run_ends_line(&self, last: Comment, following: u32) -> bool {
        last.kind == CommentKind::Line
            || self
                .source(Span::new(last.span.end, following))
                .chars()
                .find(|&character| {
                    !is_source_whitespace(character)
                        || matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}')
                })
                .is_some_and(|character| matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}'))
    }

    pub(super) fn content_mode(&self, comments: &[Comment]) -> ContentMode {
        if self.has_suppression
            && comments
                .iter()
                .any(|&comment| is_suppression_comment(self.ast, comment))
        {
            ContentMode::Verbatim
        } else {
            ContentMode::Formatted
        }
    }

    /// Whether this source gap selects verbatim content, even after its comments were printed.
    pub(super) fn source_content_mode(&self, gap: Span) -> ContentMode {
        if self.has_suppression_in(gap) {
            ContentMode::Verbatim
        } else {
            ContentMode::Formatted
        }
    }

    pub(super) fn delimited_suppression(
        &self,
        target: Span,
        end: u32,
        following: DelimitedFollowing,
    ) -> Option<DelimitedSuppression> {
        if !self.has_suppression_in(Span::new(target.end, end)) {
            return None;
        }
        Some(self.resolve_delimited_suppression(target, end, following))
    }

    pub(super) fn list_item_mode(
        &self,
        item: Span,
        previous: ListPredecessor,
        next: Option<Span>,
        list_end: u32,
    ) -> ContentMode {
        if !self.has_suppression {
            return ContentMode::Formatted;
        }
        let leading = match previous {
            ListPredecessor::Opening(start) => {
                self.source_content_mode(Span::new(start, item.start))
            }
            ListPredecessor::Item(node) => self
                .delimited_suppression(node, item.start, DelimitedFollowing::Node)
                .map_or(ContentMode::Formatted, |source| source.following),
        };
        let (end, following) = next.map_or((list_end, DelimitedFollowing::End), |node| {
            (node.start, DelimitedFollowing::Node)
        });
        DelimitedSuppression::item_mode(
            item,
            leading,
            self.delimited_suppression(item, end, following),
        )
    }

    fn resolve_delimited_suppression(
        &self,
        target: Span,
        end: u32,
        following: DelimitedFollowing,
    ) -> DelimitedSuppression {
        let span = Span::new(target.end, end);
        let comments = self.source_comments_in_range(span);
        let mut preceding_target = None;
        let mut following_mode = ContentMode::Formatted;
        for (run, remaining) in self.suppression_runs_with_remainder(comments) {
            let after = run[run.len() - 1];
            let next = remaining.first().map_or(end, |comment| comment.span.start);
            let end_of_line = self.comment_run_ends_line(after, next);
            let preceding = matches!(following, DelimitedFollowing::End)
                || matches!(following, DelimitedFollowing::ModuleSpecifier) && end_of_line
                || !self.source_position_starts_line(run[0].span.start)
                    && (end_of_line
                        || self
                            .find_comma(Span::new(after.span.end, end), remaining)
                            .is_some());
            if preceding {
                preceding_target = Some(target);
            } else {
                following_mode = ContentMode::Verbatim;
            }
        }
        DelimitedSuppression {
            preceding: preceding_target,
            following: following_mode,
        }
    }

    /// Preserve an effective trailing ignore's complete delimiter relationship.
    /// Node and slot ownership are resolved before this claims the borrowed run.
    pub(super) fn prepare_delimited_source_gap(
        &self,
        gap: Span,
        following: DelimitedFollowing,
    ) -> DelimitedSourceGap {
        let comments = self.source_comments_in_range(gap);
        let mut source_end = gap.start;
        let mut leading = true;
        let mut leading_line = false;
        let mut saw_line = false;
        let mut contains_line = false;
        for (index, character) in self.source(gap).char_indices() {
            if matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                saw_line = true;
                leading_line |= leading;
            }
            if !is_source_whitespace(character) {
                leading = false;
                source_end = gap.start + index as u32 + character.len_utf8() as u32;
                contains_line = saw_line;
            }
        }
        leading_line &= source_end != gap.start;
        // A line comment owns its trailing horizontal whitespace. The borrowed
        // source span must cover the same comment the cursor will claim.
        let last = comments
            .last()
            .filter(|comment| source_end <= comment.span.end);
        if let Some(comment) = last {
            source_end = comment.span.end;
        }
        let constraint = match following {
            DelimitedFollowing::Node | DelimitedFollowing::ModuleSpecifier if last.is_some() => {
                self.source_line_constraint(source_end, gap.end)
            }
            DelimitedFollowing::Node | DelimitedFollowing::ModuleSpecifier => {
                self.line_constraint(source_end, gap.end)
            }
            DelimitedFollowing::End => LineConstraint::Unconstrained,
        };
        DelimitedSourceGap {
            source: Span::new(gap.start, source_end),
            end: source_end,
            following: constraint,
            ends_in_line_comment: last.is_some_and(|comment| comment.kind == CommentKind::Line),
            leading_line,
            contains_line,
            break_parent: matches!(following, DelimitedFollowing::End)
                && last.is_some_and(|comment| comment.kind == CommentKind::Line),
        }
    }

    pub(super) fn format_prepared_delimited_source_gap(
        &mut self,
        gap: DelimitedSourceGap,
        writer: &mut Writer<'ast>,
    ) -> Result<DelimitedSourceGap, FormatError> {
        self.format_prepared_delimited_source_gap_with_comments(
            gap,
            SourceCommentText::Literal,
            writer,
        )
    }

    pub(super) fn format_prepared_delimited_source_gap_with_comments(
        &mut self,
        gap: DelimitedSourceGap,
        policy: SourceCommentText,
        writer: &mut Writer<'ast>,
    ) -> Result<DelimitedSourceGap, FormatError> {
        if gap.break_parent {
            writer.break_parent();
        }
        let (mut start, comments) = self.claim_source_gap(gap.source, writer)?;
        for &comment in comments {
            let prefix = self.source(Span::new(start, comment.span.start));
            let trimmed = prefix.trim_end_matches(is_source_horizontal_whitespace);
            let before_line = trimmed
                .strip_suffix("\r\n")
                .or_else(|| trimmed.strip_suffix(['\r', '\n', '\u{2028}', '\u{2029}']));
            if let Some(before_line) = before_line {
                // The gap retains its physical lines and punctuation, while
                // an own-line comment belongs to the enclosing syntax indent.
                // The printer trims horizontal indentation before a hard line.
                // Exclude it from the group's width on the first pass as well.
                writer.literal_text(before_line.trim_end_matches([' ', '\t']));
                writer.hard_line();
            } else if !trimmed.is_empty() || !self.source_position_starts_line(start) {
                writer.literal_text(prefix);
            }
            self.format_source_comment_text(comment, policy, writer)?;
            start = comment.span.end;
        }
        writer.literal_text(self.source(Span::new(start, gap.source.end)));
        Ok(gap)
    }

    pub(super) fn format_delimited_source_gap(
        &mut self,
        gap: Span,
        following: DelimitedFollowing,
        writer: &mut Writer<'ast>,
    ) -> Result<DelimitedSourceGap, FormatError> {
        let gap = self.prepare_delimited_source_gap(gap, following);
        self.format_prepared_delimited_source_gap(gap, writer)
    }

    pub(super) fn start_source_gap_on_new_line(
        &self,
        gap: &mut DelimitedSourceGap,
        writer: &mut Writer<'ast>,
    ) {
        let source = self.source(gap.source);
        gap.source.start = gap.source.end
            - source
                .trim_start_matches(is_source_horizontal_whitespace)
                .len() as u32;
        writer.hard_line();
    }

    pub(super) fn trailing_content_mode(&self, span: Span, terminal: bool) -> ContentMode {
        if self.has_suppression
            && self
                .trailing_suppression_from_comments(
                    span,
                    self.source_comments_in_range(span),
                    terminal,
                )
                .is_some()
        {
            ContentMode::Verbatim
        } else {
            ContentMode::Formatted
        }
    }

    pub(super) fn trailing_suppression_from_comments(
        &self,
        span: Span,
        comments: &[Comment],
        terminal: bool,
    ) -> Option<TrailingSuppression> {
        if !self.has_suppression {
            return None;
        }
        let mut previous = span.start;
        let mut position = TrailingSuppression::Inline;
        for comment in comments {
            let gap = self.source(Span::new(previous, comment.span.start));
            if !gap.chars().all(is_source_whitespace) {
                break;
            }
            if position == TrailingSuppression::Inline
                && self.source_line_breaks(previous, comment.span.start) != 0
            {
                if !terminal {
                    break;
                }
                position = TrailingSuppression::Terminal;
            }
            if is_suppression_comment(self.ast, *comment) {
                return Some(position);
            }
            previous = comment.span.end;
        }
        None
    }

    /// Copy a source span whose comments can already belong to an enclosing boundary.
    pub(super) fn format_remaining_verbatim(
        &mut self,
        span: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_verbatim_with_comments(span, self.source_comments_in_range(span), writer)
    }

    /// Copy the selected syntax and trivia while leaving previously emitted comments with their owner.
    pub(super) fn format_verbatim_with_comments(
        &mut self,
        span: Span,
        comments: &'ast [Comment],
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let pending = self.comments.claim_between(span)?;
        let mut start = span.start;
        for comment in &comments[..comments.len() - pending.len()] {
            self.write_verbatim_source(Span::new(start, comment.span.start), writer);
            start = comment.span.end;
        }
        self.write_verbatim_source(Span::new(start, span.end), writer);
        Ok(())
    }

    pub(super) fn format_verbatim(
        &mut self,
        span: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.comments.claim_between(span)?;
        self.write_verbatim_source(span, writer);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{ContentMode, DelimitedFollowing, Formatter, Span};
    use crate::formatter::with_first_statement;

    #[test]
    fn delimited_ignore_targets() {
        let source = "call(first /* prettier-ignore */,\n/* prettier-ignore */ second);";
        with_first_statement(source, |formatter, _| {
            let start = source.find("first").unwrap() as u32;
            let target = Span::new(start, start + 5);
            let end = source.find("second").unwrap() as u32;
            let check = |f: &Formatter<'_, '_>| {
                let relation = f
                    .delimited_suppression(target, end, DelimitedFollowing::Node)
                    .unwrap();
                assert_eq!(relation.preceding, Some(target));
                assert!(relation.following == ContentMode::Verbatim);
            };

            check(formatter);
            formatter.comments.claim(formatter.ast.comments()).unwrap();
            check(formatter);
        });
    }
}
