//! Claimed expression comments whose final position belongs to enclosing punctuation.

use swc_next_ecma_ast::{Comment, CommentKind};

use super::{CommentOpening, ExpressionTail, PreparedCommentAdjacency};
use crate::FormatError;
use crate::document::{ConditionTarget, Fragment, GroupId, Writer, record};
use crate::formatter::{Formatter, line_layout::FlatSeparator};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::formatter) enum PunctuationDestination {
    Local,
    Terminator,
    ForHeader,
    ControlledBody,
}

enum TailPlacement {
    OperatorLine {
        destination: PunctuationDestination,
        flat_group: Option<GroupId>,
    },
    /// The operand already prints this packet when its parentheses expand.
    FlatOperand,
}

/// A parent receives a claimed packet only when it owns the following punctuation.
pub(in crate::formatter) struct PunctuationTail<'ast> {
    comments: &'ast [Comment],
    placement: TailPlacement,
    text: Fragment<'ast>,
}

impl<'ast> PunctuationTail<'ast> {
    pub(in crate::formatter) fn operator_line(
        comments: &'ast [Comment],
        destination: PunctuationDestination,
        flat_group: Option<GroupId>,
        text: Fragment<'ast>,
    ) -> Self {
        Self {
            comments,
            placement: TailPlacement::OperatorLine {
                destination,
                flat_group,
            },
            text,
        }
    }

    pub(in crate::formatter) fn comments(&self) -> &'ast [Comment] {
        self.comments
    }

    pub(in crate::formatter) fn destination(&self) -> PunctuationDestination {
        match self.placement {
            TailPlacement::OperatorLine { destination, .. } => destination,
            TailPlacement::FlatOperand => PunctuationDestination::Terminator,
        }
    }

    pub(in crate::formatter) fn flat_group(&self) -> Option<GroupId> {
        match self.placement {
            TailPlacement::OperatorLine { flat_group, .. } => flat_group,
            TailPlacement::FlatOperand => None,
        }
    }
}

#[derive(Default)]
pub(in crate::formatter) struct PreparedOperatorTailCompletion<'ast> {
    pub(in crate::formatter) prefix: Option<ExpressionTail<'ast>>,
    pub(in crate::formatter) following: Option<ExpressionTail<'ast>>,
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
            placement: TailPlacement::FlatOperand,
            text: flat,
        }))
    }

    pub(in crate::formatter) fn format_deferred_operator_tail(
        &self,
        tail: &PunctuationTail<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedCommentAdjacency, FormatError> {
        debug_assert!(matches!(
            tail.placement,
            TailPlacement::OperatorLine {
                flat_group: None,
                ..
            }
        ));
        writer.line_suffix_boundary();
        CommentOpening::Needed.line_suffix(writer, |writer| writer.write_fragment(tail.text));
        Ok(PreparedCommentAdjacency::after_comments(tail.comments()))
    }

    pub(in crate::formatter) fn format_deferred_operator_head(
        &self,
        tail: &PunctuationTail<'ast>,
        next_start: u32,
        writer: &mut Writer<'ast>,
    ) {
        let comment = tail.comments[0];
        writer.line_suffix_boundary();
        writer.write_fragment(tail.text);
        self.prepare_leading_comment_gap(comment.span, comment.kind, next_start, true)
            .gap
            .constraint()
            .write_breakable(writer, FlatSeparator::Space);
    }

    pub(in crate::formatter) fn prepare_operator_tail_completion(
        &self,
        pending: Option<ExpressionTail<'ast>>,
    ) -> PreparedOperatorTailCompletion<'ast> {
        if let Some(tail) = pending {
            let mut end = tail.source_end;
            let count = tail
                .comments
                .iter()
                .take_while(|comment| {
                    let inline = comment.kind == CommentKind::Block
                        && self.line_breaks(end, comment.span.start) == 0;
                    if inline {
                        end = comment.span.end;
                    }
                    inline
                })
                .count();
            PreparedOperatorTailCompletion {
                prefix: (count != 0).then_some(ExpressionTail {
                    source_end: tail.source_end,
                    comments: &tail.comments[..count],
                }),
                following: (count != tail.comments.len()).then_some(ExpressionTail {
                    source_end: end,
                    comments: &tail.comments[count..],
                }),
            }
        } else {
            PreparedOperatorTailCompletion::default()
        }
    }

    /// Value-owned inline blocks precede the displaced line suffix; later
    /// comments follow its completed adjacency at this punctuation boundary.
    pub(in crate::formatter) fn format_punctuation_tail_with_pending(
        &mut self,
        operator: &PunctuationTail<'ast>,
        pending: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedCommentAdjacency, FormatError> {
        if matches!(operator.placement, TailPlacement::FlatOperand) {
            writer.write_fragment(operator.text);
            let adjacency = pending.as_ref().map_or_else(
                || PreparedCommentAdjacency::after_comments(operator.comments),
                |tail| PreparedCommentAdjacency::after_comments(tail.comments),
            );
            self.format_expression_tail(pending, writer)?;
            return Ok(adjacency);
        }
        let completion = self.prepare_operator_tail_completion(pending);
        self.format_expression_tail(completion.prefix, writer)?;
        let pending = completion.following;
        let adjacency = self.format_deferred_operator_tail(operator, writer)?;
        let following = pending
            .as_ref()
            .map(|tail| PreparedCommentAdjacency::after_comments(tail.comments));
        self.format_expression_tail_after(pending, adjacency, writer)?;
        Ok(following.unwrap_or(adjacency))
    }
}
