//! Emit the ordered prefix selected by the statement list. The remaining
//! comments are the following head, even if a child claimed an earlier prefix.

use swc_next_ecma_ast::{CommentKind, Span};

use super::{Formatter, StatementComments};
use crate::formatter::comments::ExpressionTail;
use crate::formatter::line_layout::LineConstraint;
use crate::formatter::statements::{PrintedStatement, StatementBoundary};
use crate::{FormatError, document::Writer};

pub(in crate::formatter::statements) struct StatementTailLayout<'a> {
    pub(in crate::formatter::statements) limit: u32,
    pub(in crate::formatter::statements) has_following: bool,
    pub(in crate::formatter::statements) comments: Option<&'a StatementComments>,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    #[inline]
    pub(in crate::formatter::statements) fn format_statement_tail(
        &mut self,
        printed: &mut PrintedStatement<'ast>,
        layout: StatementTailLayout<'_>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<LineConstraint>, FormatError> {
        if printed.pending.is_none()
            && printed.punctuation_tail.is_none()
            && self
                .comments
                .first_between(Span::new(printed.boundary.end(), layout.limit))?
                .is_none()
        {
            return Ok(None);
        }
        self.format_statement_comments(printed, layout, writer)
    }

    fn format_statement_comments(
        &mut self,
        printed: &mut PrintedStatement<'ast>,
        layout: StatementTailLayout<'_>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<LineConstraint>, FormatError> {
        let start = printed.boundary.end();
        let pending = printed.pending.take();
        let released = pending.as_ref().map(|tail| tail.source_end);
        let available = self
            .comments
            .between(Span::new(released.unwrap_or(start), layout.limit))?;
        let inherited = pending.as_ref().map_or(0, |tail| tail.comments.len());
        let comments = if let Some(gap) = layout.comments.filter(|_| layout.has_following) {
            let count =
                available.partition_point(|comment| comment.span.end <= gap.owners.trailing_end);
            &available[..count.max(inherited)]
        } else {
            // At the closing delimiter own-line comments can stay on their lines.
            let end = available
                .get(..inherited)
                .and_then(|comments| comments.last())
                .map_or(start, |comment| start.max(comment.span.end));
            let count = if layout.has_following {
                available[inherited..]
                    .iter()
                    .take_while(|comment| !self.source_position_starts_line(comment.span.start))
                    .count()
            } else {
                self.inline_comment_prefix(&available[inherited..], end)
                    .len()
            };
            &available[..inherited + count]
        };
        let end = comments
            .last()
            .map_or(start, |comment| start.max(comment.span.end));
        if let Some(operator) = printed.punctuation_tail.take() {
            let completion = (!comments.is_empty()).then_some(ExpressionTail {
                source_end: released.unwrap_or(start),
                comments,
            });
            self.format_punctuation_tail_with_pending(operator, completion, writer)?;
        } else if !comments.is_empty()
            && self.format_separated_comments(
                ";",
                comments,
                layout.comments.map(|gap| &gap.owners),
                released,
                writer,
            )?
        {
            printed.boundary = StatementBoundary::SourceEnd {
                end,
                has_terminator: true,
            };
        }
        printed.boundary = printed.boundary.with_end(end);
        if released.is_some()
            && (!layout.has_following || comments.len() < available.len())
            && let Some(last) = comments.last()
            && last.kind == CommentKind::Line
        {
            let empty = self.comments.first().is_some_and(|next| {
                next.span.start < layout.limit
                    && self.next_line_is_empty(last.span.end, next.span.start)
            });
            return Ok(Some(LineConstraint::NewLine(if empty { 2 } else { 1 })));
        }
        Ok(None)
    }
}
