//! Guard placement at a statement's emitted head and its leading comments.

use swc_next_ecma_ast::Comment;

use super::super::{PreparedStatement, StatementBoundary};
use crate::formatter::Formatter;
use crate::formatter::comments::NodeHead;
use crate::formatter::expressions::ExpressionStart;
use crate::formatter::suppression::ContentMode;
use crate::{FormatError, Semicolons, document::Writer};

pub(in crate::formatter::statements) struct StatementStart {
    pub(in crate::formatter::statements) expression: ExpressionStart,
    pub(in crate::formatter::statements) terminate_previous: bool,
}

impl StatementStart {
    pub(in crate::formatter::statements) const GUARDED: Self = Self {
        expression: ExpressionStart::StatementGuarded,
        terminate_previous: false,
    };

    pub(in crate::formatter::statements) fn after_unformatted(
        &mut self,
        previous: StatementBoundary,
        needs_previous_terminator: impl FnOnce() -> Result<bool, FormatError>,
    ) -> Result<(), FormatError> {
        if matches!(self.expression, ExpressionStart::StatementBarrier { .. }) {
            return Ok(());
        }
        let guarded = previous.has_terminator() || previous.guards_expression();
        self.terminate_previous = !guarded && needs_previous_terminator()?;
        self.expression = if guarded || self.terminate_previous {
            ExpressionStart::StatementGuarded
        } else {
            ExpressionStart::StatementPending
        };
        Ok(())
    }

    #[inline(always)]
    pub(in crate::formatter::statements) fn resolve(
        formatter: &Formatter<'_, '_>,
        preceding: Option<StatementBoundary>,
        current: &PreparedStatement,
        mode: ContentMode,
    ) -> Self {
        let mut start = Self::GUARDED;
        if formatter.options.semicolons == Semicolons::AsNeeded
            && !preceding.is_some_and(StatementBoundary::guards_expression)
        {
            start.expression = ExpressionStart::StatementPending;
        }
        if current.needs_directive_barrier(formatter, mode) {
            start.expression = ExpressionStart::StatementBarrier {
                terminate_previous: preceding.is_some_and(|boundary| !boundary.has_terminator()),
            };
        }
        start
    }
}

/// The expression decides whether it needs a guard. Its annotation binding
/// decides which side of the statement boundary can supply one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::formatter) enum GuardPlacement {
    Expression,
    /// First source position at which a comment must follow the guard.
    BeforeComment(u32),
    /// Source start of the head whose annotation crosses a line.
    PreviousStatement(u32),
}

impl Formatter<'_, '_> {
    /// The complete lexical head stays with a bound JSDoc, including any
    /// directive that would change targets if separated by punctuation.
    pub(in crate::formatter) fn statement_jsdoc_index(&self, head: &NodeHead<'_>) -> Option<usize> {
        if !self.has_head_annotations {
            return None;
        }
        let mut index = head.comments.len();
        let mut bound = false;
        for comment in self.lexical_head_comments(head.comments, head.content_start) {
            bound = bound || self.is_jsdoc(comment);
            index -= 1;
        }
        bound.then_some(index)
    }
}

impl GuardPlacement {
    pub(in crate::formatter::statements) fn for_asi(
        formatter: &Formatter<'_, '_>,
        comments: &[Comment],
        target: u32,
    ) -> Self {
        let Some(index) = comments
            .iter()
            .position(|&comment| formatter.is_head_annotation(comment))
        else {
            return Self::Expression;
        };
        if formatter.source_line_breaks(comments[index].span.start, target) != 0 {
            return Self::PreviousStatement(comments[index].span.start);
        }
        Self::BeforeComment(comments[index].span.start)
    }
}

impl ExpressionStart {
    /// Resolve the pending statement guard and return the first comment
    /// that must follow it, if any.
    pub(in crate::formatter) fn resolve_head_guard(
        &mut self,
        formatter: &Formatter<'_, '_>,
        head: &NodeHead<'_>,
        placement: Option<GuardPlacement>,
    ) -> Option<usize> {
        if !self.needs_statement_guard() || head.comments.is_empty() {
            return None;
        }
        if matches!(self, Self::StatementBarrier { .. }) {
            // A directive barrier is an independent empty statement.
            return formatter.statement_jsdoc_index(head);
        }
        let placement = placement.unwrap_or_else(|| {
            // A list start or newly exposed expression has no prepared predecessor.
            GuardPlacement::for_asi(formatter, head.comments, head.content_start)
        });
        match placement {
            GuardPlacement::PreviousStatement(_) => {
                // A list start has no previous expression to separate.
                *self = Self::StatementGuarded;
                None
            }
            GuardPlacement::BeforeComment(position) => {
                // The previous statement may already have consumed a prefix.
                let index = head
                    .comments
                    .partition_point(|comment| comment.span.start < position);
                (index < head.comments.len()).then_some(index)
            }
            GuardPlacement::Expression => None,
        }
    }

    pub(in crate::formatter) fn needs_statement_guard(self) -> bool {
        matches!(self, Self::StatementBarrier { .. }) || self.needs_asi_guard()
    }

    /// Terminating a prior directive does not itself create an empty statement.
    pub(in crate::formatter) fn write_statement_guard(self, writer: &mut Writer<'_>) {
        let guard = if matches!(
            self,
            Self::StatementBarrier {
                terminate_previous: true
            }
        ) {
            ";;"
        } else {
            ";"
        };
        writer.text(guard);
    }

    pub(in crate::formatter) fn needs_asi_guard(self) -> bool {
        matches!(self, Self::StatementPending | Self::StatementGuard)
    }

    /// Resolve a pending guard only when the actual formatted or copied head is known.
    #[inline]
    pub(in crate::formatter) fn guard_for_head(
        self,
        continues: impl FnOnce() -> Result<bool, FormatError>,
    ) -> Result<Option<Self>, FormatError> {
        let needed =
            matches!(self, Self::StatementBarrier { .. }) || self.needs_asi_guard() && continues()?;
        Ok(needed.then_some(self))
    }
}
