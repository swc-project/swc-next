//! Claimed expression comments whose final position belongs to enclosing punctuation.

use swc_next_ecma_ast::Comment;

use super::{ExpressionTail, PreparedCommentAdjacency};
use crate::FormatError;
use crate::document::{ConditionTarget, Fragment, GroupId, Writer, record};
use crate::formatter::Formatter;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::formatter) enum PunctuationDestination {
    Local,
    Terminator,
}

/// A parent receives a claimed packet only when it owns the following punctuation.
pub(in crate::formatter) struct PunctuationTail<'ast> {
    comments: &'ast [Comment],
    text: Fragment<'ast>,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter) fn format_optional_operand_tail(
        &mut self,
        tail: ExpressionTail<'ast>,
        group: GroupId,
        writer: &mut Writer<'ast>,
    ) -> Result<&'ast PunctuationTail<'ast>, FormatError> {
        let comments = tail.comments;
        let (text, ()) =
            writer.record_with_value(|writer| self.format_expression_tail(Some(tail), writer))?;
        let empty = record(writer, |_| {});
        let target = ConditionTarget::Group(group);
        writer.if_break_doc(target, text, empty);
        let flat = record(writer, |writer| writer.if_break_doc(target, empty, text));
        Ok(self.allocator.alloc(PunctuationTail {
            comments,
            text: flat,
        }))
    }

    pub(in crate::formatter) fn format_punctuation_tail_with_pending(
        &mut self,
        operator: &PunctuationTail<'ast>,
        pending: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedCommentAdjacency, FormatError> {
        writer.write_fragment(operator.text);
        let adjacency = pending.as_ref().map_or_else(
            || PreparedCommentAdjacency::after_comments(operator.comments),
            |tail| PreparedCommentAdjacency::after_comments(tail.comments),
        );
        self.format_expression_tail(pending, writer)?;
        Ok(adjacency)
    }
}
