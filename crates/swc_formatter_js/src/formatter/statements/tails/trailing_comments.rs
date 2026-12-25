//! The statement owns the released expression tail and the comments after its punctuation.

use swc_next_ecma_ast::{Comment, CommentKind, Span};

use super::OmittedStatementTail;
use crate::formatter::Formatter;
use crate::formatter::comments::{CommentBinding, CommentRoles, CommentRunLayout, ExpressionTail};
use crate::formatter::line_layout::LineConstraint;
use crate::formatter::source::is_source_whitespace;
use crate::formatter::statements::PrintedStatement;
use crate::{FormatError, document::Writer};

/// The removed source closer lies between the released tail and the following comments.
#[derive(Clone, Copy)]
struct ReleasedCloser {
    tail_end: u32,
    source_end: u32,
}

/// The rest of the source packet is left pending for the next head.
struct StatementTail<'ast> {
    comments: &'ast [Comment],
    end: u32,
    released_from: Option<u32>,
    binding: CommentBinding,
    gap_after_line: bool,
    diagnostic_end: Option<u32>,
}

impl StatementTail<'_> {
    fn empty(end: u32) -> Self {
        Self {
            comments: &[],
            end,
            released_from: None,
            binding: CommentBinding::Unbound,
            gap_after_line: false,
            diagnostic_end: None,
        }
    }

    /// A line suffix owns the gap to the next unclaimed comment after emission.
    fn following_gap(&self, formatter: &Formatter<'_, '_>, limit: u32) -> Option<LineConstraint> {
        let last = self.comments.last()?;
        self.released_from?;
        let diagnostic = self.diagnostic_end == Some(last.span.end);
        if last.kind == CommentKind::Line && (self.gap_after_line || diagnostic) {
            let empty = formatter.comments.first().is_some_and(|next| {
                next.span.start < limit
                    && formatter.next_line_is_empty(last.span.end, next.span.start)
            });
            Some(LineConstraint::NewLine(if empty { 2 } else { 1 }))
        } else if diagnostic {
            let next = formatter
                .comments
                .first()
                .map_or(limit, |next| next.span.start.min(limit));
            match formatter.line_constraint(last.span.end, next) {
                gap @ LineConstraint::NewLine(_) => Some(gap),
                _ => None,
            }
        } else {
            None
        }
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter::statements) fn format_statement_tail(
        &mut self,
        printed: &mut PrintedStatement<'ast>,
        source_end: u32,
        limit: u32,
        has_following: bool,
        omitted: Option<&OmittedStatementTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<LineConstraint>, FormatError> {
        let start = printed.boundary.end();
        if omitted.is_none()
            && printed.pending.is_none()
            && printed.punctuation_tail.is_none()
            && self
                .comments
                .first_between(Span::new(start, limit))?
                .is_none()
        {
            return Ok(None);
        }
        let selected = if let Some(omitted) = omitted {
            self.select_omitted_statement_tail(
                omitted,
                start,
                printed.pending.take(),
                has_following,
            )?
        } else {
            self.select_statement_tail(
                Span::new(start, limit),
                source_end,
                printed.boundary.has_terminator(),
                has_following,
                printed.pending.take(),
            )?
        };

        let comments = selected.comments;
        if let Some(operator) = printed.punctuation_tail.take() {
            let completion = (!comments.is_empty()).then_some(ExpressionTail {
                source_end: selected.released_from.unwrap_or(start),
                comments,
            });
            self.format_punctuation_tail_with_pending(operator, completion, writer)?;
        } else if let Some(last) = comments.last() {
            self.comments.claim(comments)?;
            if let Some(start) = selected.released_from {
                self.format_comment_run(comments, CommentRunLayout::ReleasedTail(start), writer)?;
            } else if selected.binding.allows_relocation(None)
                && self
                    .comment_binding(comments, Span::new(start, last.span.end), None)
                    .allows_relocation(None)
            {
                self.format_inline_trailing_comments(comments, writer)?;
            } else {
                self.format_comment_run(comments, CommentRunLayout::SourceAfter(start), writer)?;
            }
        }
        printed.boundary = printed.boundary.with_end(selected.end);
        Ok(selected.following_gap(self, limit))
    }

    pub(in crate::formatter::statements) fn prepare_omitted_statement_tail(
        &self,
        start: u32,
        statements: Span,
        following: Option<u32>,
        end: u32,
    ) -> OmittedStatementTail<'ast> {
        let limit = following.unwrap_or(end);
        let comments = self.source_comments_in_range(Span::new(start, limit));
        let mut gap_start = start;
        for comment in comments {
            if self.line_breaks(gap_start, comment.span.start) != 0 {
                break;
            }
            gap_start = comment.span.end;
        }
        let before = comments.partition_point(|comment| comment.span.end <= statements.end);
        let after = self.statement_comment_prefix(
            &comments[before..],
            Span::new(statements.end, limit),
            statements.end,
            following.is_some(),
            None,
        );
        let mut count = 0;
        let mut previous = start;
        for comment in &comments[..before + after.len()] {
            if following.is_some()
                && self.has_target_annotations
                && self.comment_has_target_annotation(*comment)
            {
                break;
            }
            let gap = self.source(Span::new(previous, comment.span.start));
            if gap
                .rsplit_once(['\n', '\r'])
                .is_some_and(|(_, line)| line.chars().all(is_source_whitespace))
            {
                break;
            }
            previous = comment.span.end;
            count += 1;
        }
        let has_following_comments = count < comments.len();
        let comments = &comments[..count];
        let end = comments.last().map_or(start, |comment| comment.span.end);
        OmittedStatementTail {
            comments,
            binding: self.comment_binding(comments, Span::new(start, end), None),
            source_gap: Span::new(gap_start, limit),
            has_following_comments,
        }
    }

    fn select_omitted_statement_tail(
        &self,
        omitted: &OmittedStatementTail<'ast>,
        start: u32,
        pending: Option<ExpressionTail<'ast>>,
        has_following: bool,
    ) -> Result<StatementTail<'ast>, FormatError> {
        let released_from = pending.as_ref().map(|pending| pending.source_end);
        let end = omitted
            .comments
            .last()
            .map_or(start, |comment| start.max(comment.span.end));
        let end = pending
            .and_then(|pending| pending.comments.last())
            .map_or(end, |comment| end.max(comment.span.end));
        let comments = self
            .comments
            .between(Span::new(released_from.unwrap_or(start), end))?;
        Ok(StatementTail {
            comments,
            end,
            released_from,
            binding: omitted.binding,
            gap_after_line: !has_following || omitted.has_following_comments,
            diagnostic_end: None,
        })
    }

    fn select_statement_tail(
        &self,
        span: Span,
        source_end: u32,
        has_terminator: bool,
        has_following: bool,
        pending: Option<ExpressionTail<'ast>>,
    ) -> Result<StatementTail<'ast>, FormatError> {
        if has_following
            && self.has_target_annotations
            && let Some(tail) = &pending
            && self.optimizer_only_tail(tail.comments)
        {
            // Leave the entire packet pending so the following head prints its ASI guard first.
            return Ok(StatementTail::empty(tail.source_end));
        }
        let released_from = pending.as_ref().map(|tail| tail.source_end);
        let comments = self
            .comments
            .between(Span::new(released_from.unwrap_or(span.start), span.end))?;
        let available = comments.len();
        let diagnostic_end = pending
            .as_ref()
            .and_then(|tail| tail.comments.last())
            .filter(|last| {
                has_following
                    && last.span.end < source_end
                    && self.comment_is_diagnostic_directive(**last)
                    && self.line_breaks(last.span.end, source_end) != 0
                    && self.line_breaks(source_end, span.end) == 0
            })
            .map(|last| last.span.end);
        let comments = match pending {
            Some(tail)
                if has_terminator
                    && matches!(
                        self.comment_binding(
                            tail.comments,
                            Span::new(tail.source_end, source_end),
                            None
                        ),
                        CommentBinding::SourceBound
                    ) =>
            {
                // The released run and the source suffix now share one post-terminator boundary.
                let closer = tail
                    .comments
                    .last()
                    .filter(|_| diagnostic_end.is_none())
                    .map(|last| ReleasedCloser {
                        tail_end: last.span.end,
                        source_end,
                    });
                let prefix = self.statement_comment_prefix(
                    comments,
                    Span::new(tail.source_end, span.end),
                    tail.source_end,
                    has_following,
                    closer,
                );
                if prefix.is_empty() && has_following {
                    return Ok(StatementTail::empty(tail.source_end));
                }
                &comments[..prefix.len().max(tail.comments.len())]
            }
            Some(tail) => {
                let (inherited, following) = comments.split_at(tail.comments.len());
                let start = diagnostic_end.unwrap_or_else(|| {
                    inherited
                        .last()
                        .map_or(span.start, |last| span.start.max(last.span.end))
                });
                let following = self.statement_comment_prefix(
                    following,
                    Span::new(start, span.end),
                    source_end,
                    has_following,
                    None,
                );
                &comments[..inherited.len() + following.len()]
            }
            None => self.statement_comment_prefix(comments, span, source_end, has_following, None),
        };
        Ok(StatementTail {
            end: comments
                .last()
                .map_or(span.start, |last| span.start.max(last.span.end)),
            comments,
            released_from,
            binding: CommentBinding::Unbound,
            gap_after_line: !has_following || comments.len() < available,
            diagnostic_end,
        })
    }

    fn optimizer_only_tail(&self, comments: &[Comment]) -> bool {
        let mut optimizer = false;
        for &comment in comments {
            let roles = self.comment_roles(comment);
            if !CommentRoles::OPTIMIZER.contains(roles) {
                return false;
            }
            optimizer |= roles.contains(CommentRoles::OPTIMIZER);
        }
        optimizer
    }

    fn statement_comment_prefix(
        &self,
        comments: &'ast [Comment],
        span: Span,
        statement_end: u32,
        has_following: bool,
        released_closer: Option<ReleasedCloser>,
    ) -> &'ast [Comment] {
        if !has_following && released_closer.is_none() {
            return self.inline_comment_prefix(comments, span.start);
        }
        let mut end = span.start;
        let mut count = 0;
        let line = if has_following && !comments.is_empty() {
            statement_end
                .checked_sub(1)
                .and_then(|offset| self.lint_line_at(offset))
        } else {
            None
        };
        let mut same_line_marker = false;
        for (index, comment) in comments.iter().enumerate() {
            if has_following
                && self.has_target_annotations
                && self.comment_has_target_annotation(*comment)
            {
                if same_line_marker {
                    count = index;
                }
                break;
            }
            if self.line_breaks(end, comment.span.start) != 0 {
                break;
            }
            if same_line_marker
                && line.is_some_and(|line| comment.span.end > line.end)
                && (self.is_next_line_directive(comment.span)
                    || self.has_suppression_in(comment.span))
            {
                // A following command keeps its target after its closing line.
                count = index;
                break;
            }
            let following = comments
                .get(index + 1)
                .map_or(span.end, |next| next.span.start);
            let gap_start = released_closer
                .filter(|gap| gap.tail_end == comment.span.end && gap.source_end <= following)
                .map_or(comment.span.end, |gap| gap.source_end);
            // The directive belongs to this statement only when both occupy
            // the same semantic source line. Its packet ends at that line.
            same_line_marker |= line.is_some_and(|line| {
                line.start <= comment.span.start
                    && comment.span.end <= line.end
                    && self.has_line_directive_in(comment.span)
                    && !self.is_next_line_directive(comment.span)
            });
            if comment.kind == CommentKind::Line
                || self.line_breaks(gap_start, following) != 0
                || same_line_marker
                    && (line.is_some_and(|line| comment.span.end > line.end)
                        || self.source_line_breaks(gap_start, following) != 0)
            {
                count = index + 1;
                break;
            }
            end = gap_start;
            if !has_following || comment.span.end < statement_end {
                count = index + 1;
            }
        }
        &comments[..count]
    }
}
