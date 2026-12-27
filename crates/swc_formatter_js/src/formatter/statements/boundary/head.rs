//! Guard placement at a statement's emitted head and its leading comments.

use swc_next_ecma_ast::{Comment, CommentKind};

use super::super::{
    PreparedStatement, StatementBoundary, StatementPrinting, StatementSequenceKind,
};
use crate::formatter::Formatter;
use crate::formatter::comments::{CommentBinding, NodeHead};
use crate::formatter::expressions::ExpressionStart;
use crate::formatter::line_layout::LineConstraint;
use crate::formatter::source::is_source_whitespace;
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
    ) {
        if matches!(self.expression, ExpressionStart::StatementBarrier { .. }) {
            return;
        }
        self.expression = if previous.has_terminator() || previous.guards_expression() {
            ExpressionStart::StatementGuarded
        } else {
            ExpressionStart::StatementPending
        };
    }

    #[inline(always)]
    pub(in crate::formatter::statements) fn resolve(
        formatter: &Formatter<'_, '_>,
        preceding: Option<(StatementBoundary, LineConstraint)>,
        first: Option<&StatementSequenceKind<'_>>,
        current: &PreparedStatement<'_>,
        mode: ContentMode,
        leading: &[Comment],
    ) -> Self {
        let mut start = Self::GUARDED;
        if formatter.options.semicolons == Semicolons::AsNeeded {
            let first_case = matches!(first, Some(StatementSequenceKind::Case { .. }));
            // The case opening can already have emitted the first statement's
            // ignore packet. Its colon separates that target from prior code.
            let mut guarded = first_case
                && current.printing == StatementPrinting::Suppressed
                && leading.is_empty();
            if let Some((boundary, constraint)) = preceding {
                start.terminate_previous = constraint == LineConstraint::SameLine
                    && !boundary.has_terminator()
                    && current.item.is_nonempty(formatter.ast);
                guarded |= start.terminate_previous || boundary.guards_expression();
            }
            if !guarded {
                start.expression = ExpressionStart::StatementPending;
            }
            if mode == ContentMode::Verbatim
                && first_case
                && leading.iter().any(|comment| {
                    comment.kind == CommentKind::Line && formatter.has_suppression_in(comment.span)
                })
            {
                start.expression = ExpressionStart::StatementGuarded;
            }
        }
        if current
            .prologue
            .needs_barrier(current.item, mode, formatter.ast)
        {
            start.expression = ExpressionStart::StatementBarrier {
                terminate_previous: first.is_none()
                    && !start.terminate_previous
                    && preceding.is_some_and(|(boundary, _)| !boundary.has_terminator()),
            };
        }
        start
    }
}

impl ExpressionStart {
    /// Split the leading comments at the guard, if it must precede an annotation.
    pub(in crate::formatter) fn guard_prefix_len(
        self,
        formatter: &Formatter<'_, '_>,
        head: &NodeHead<'_>,
        binding: CommentBinding,
    ) -> Option<usize> {
        let comments = head.comments;
        if !self.needs_statement_guard() || comments.is_empty() {
            return None;
        }
        let source = formatter.ast.source();
        let barrier = matches!(self, Self::StatementBarrier { .. });
        if (barrier || source.as_bytes().get(head.content_start as usize) == Some(&b'('))
            && comments.iter().any(|&comment| formatter.is_jsdoc(comment))
        {
            return Some(0);
        }
        if barrier {
            return None;
        }

        // Cross only the optimizer annotations adjacent to this expression.
        // Earlier comments may belong to the file header, and an existing
        // semicolon may already separate a marker from this expression.
        let mut end = head.content_start;
        let mut start = None;
        for (index, comment) in comments.iter().enumerate().rev() {
            if !comment.is_annotation(source)
                || !source
                    .get(comment.span.end as usize..end as usize)
                    .is_some_and(|gap| gap.chars().all(is_source_whitespace))
            {
                break;
            }
            start = Some(index);
            end = comment.span.start;
        }
        let start = start?;

        // Keep an ignore directive with its target, but leave any preceding
        // file header ahead of the guard.
        if !binding.allows_relocation(None)
            && let Some(bound) = comments[..start].iter().position(|comment| {
                !formatter
                    .comment_binding(std::slice::from_ref(comment), None)
                    .allows_relocation(None)
            })
        {
            return Some(bound);
        }
        Some(start)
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
