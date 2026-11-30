//! Source-ordered traversal of a comma-delimited list.

use swc_next_ecma_ast::{Comment, CommentKind, Span};

use super::{
    DelimitedClose, FollowingItem, ItemBoundary, ListLayout, PreparedItem, Separator,
    TrailingCommaPolicy,
};
use crate::formatter::{
    Formatter,
    comments::{CommentRunLayout, ExpressionTail, SourceSeparatorTransition},
    line_layout::LineConstraint,
    suppression::ContentMode,
};
use crate::{FormatError, document::Writer};

pub(in crate::formatter) struct SequenceHead<'ast> {
    pub(in crate::formatter) at_opening: bool,
    pub(in crate::formatter) comments: &'ast [Comment],
    pub(in crate::formatter) mode: ContentMode,
    source_gap: Span,
}

impl<'ast> SequenceHead<'ast> {
    /// Select the gap and comments on this member's side of the source separator.
    pub(in crate::formatter) fn after_separator(
        &self,
        formatter: &Formatter<'ast, '_>,
    ) -> (u32, &'ast [Comment]) {
        let mut start = self.source_gap.start;
        if !self.at_opening
            && let Some(comma) = formatter.find_comma(self.source_gap, self.comments)
        {
            start = comma + 1;
        }
        let before = self
            .comments
            .partition_point(|comment| comment.span.end <= start);
        (start, &self.comments[before..])
    }
}

pub(in crate::formatter) struct SequenceSeparator<'sequence> {
    sequence: &'sequence DelimitedSequence,
    separator: Separator,
}

impl SequenceSeparator<'_> {
    pub(in crate::formatter) fn write<'ast>(
        self,
        formatter: &Formatter<'ast, '_>,
        start: u32,
        source_line: Option<LineConstraint>,
        writer: &mut Writer<'ast>,
    ) -> Result<(Span, LineConstraint), FormatError> {
        let gap = Span::new(self.sequence.end, start);
        let constraint = if let Some(constraint) = source_line {
            constraint
        } else {
            let comment = formatter.comments.first_between(gap)?;
            let transition = self.sequence.transition.as_ref();
            if transition.is_some() || self.sequence.may_have_diagnostic_constraint(gap.start) {
                let next = comment.map_or(gap.end, |comment| comment.span.start);
                formatter.source_separator_constraint(gap.start, next, transition)
            } else {
                LineConstraint::Unconstrained
            }
        };
        ListLayout::Lines.separator(self.separator, constraint, writer);
        Ok((gap, self.separator.line_constraint(constraint)))
    }
}

pub(in crate::formatter) struct DelimitedSequence {
    content: Span,
    closing: DelimitedClose,
    /// The raw member end is independent of the comments claimed at its boundary.
    source_end: u32,
    end: u32,
    separator: Option<Separator>,
    following_mode: ContentMode,
    transition: Option<SourceSeparatorTransition>,
    terminal_close: Option<LineConstraint>,
}

impl DelimitedSequence {
    pub(in crate::formatter) fn new(
        formatter: &Formatter<'_, '_>,
        content: Span,
        prepare_last: impl FnOnce() -> Option<(Span, u32)>,
    ) -> Self {
        let closing = if formatter.diagnostic_range_is_sensitive(content) {
            DelimitedClose::SourceComma(formatter.terminal_close_boundary(content, prepare_last))
        } else {
            DelimitedClose::Source
        };
        Self {
            content,
            closing,
            source_end: content.start,
            end: content.start,
            separator: None,
            following_mode: ContentMode::Formatted,
            transition: None,
            terminal_close: None,
        }
    }

    pub(in crate::formatter) fn leading<'ast>(
        &self,
        formatter: &Formatter<'ast, '_>,
        start: u32,
    ) -> SequenceHead<'ast> {
        self.suppression_head(formatter, start, |gap| formatter.comments.in_range(gap))
    }

    /// Locate an ignored member even when its predecessor printed the marker.
    pub(in crate::formatter) fn leading_for_source_placement<'ast>(
        &self,
        formatter: &Formatter<'ast, '_>,
        start: u32,
    ) -> SequenceHead<'ast> {
        self.suppression_head(formatter, start, |gap| {
            formatter.source_comments_in_range(gap)
        })
    }

    fn suppression_head<'ast>(
        &self,
        formatter: &Formatter<'ast, '_>,
        start: u32,
        comments_in: impl FnOnce(Span) -> &'ast [Comment],
    ) -> SequenceHead<'ast> {
        let at_opening = self.separator.is_none();
        let source_gap = Span::new(self.source_end, start);
        let comments = if formatter.has_suppression
            && (at_opening || self.following_mode == ContentMode::Verbatim)
        {
            comments_in(source_gap)
        } else {
            &[]
        };
        let mode = if at_opening && !comments.is_empty() {
            formatter.content_mode(comments)
        } else {
            self.following_mode
        };
        SequenceHead {
            at_opening,
            comments,
            mode,
            source_gap,
        }
    }

    pub(in crate::formatter) fn separator(&self) -> Option<SequenceSeparator<'_>> {
        self.separator.map(|separator| SequenceSeparator {
            sequence: self,
            separator,
        })
    }

    /// A syntax-specific opening may have already printed the first member's leading comments.
    pub(in crate::formatter) fn prepare_item<'ast>(
        &self,
        formatter: &mut Formatter<'ast, '_>,
        member: Span,
        next: Option<Span>,
        trailing_comma: TrailingCommaPolicy,
        leading_written: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedItem, FormatError> {
        let start = if leading_written {
            member.start
        } else {
            self.end
        };
        formatter.prepare_delimited_item(
            member,
            next.map_or(FollowingItem::End, FollowingItem::Node),
            Span::new(start, self.content.end),
            trailing_comma,
            self.transition,
            writer,
        )
    }

    pub(in crate::formatter) fn finish_item<'ast>(
        &mut self,
        formatter: &mut Formatter<'ast, '_>,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let source_end = item.item_span.end;
        let ItemBoundary {
            end,
            separator,
            following_mode,
            transition,
            terminal_close,
            ..
        } = formatter.finish_delimited_item_with_closing(item, tail, self.closing, writer)?;
        self.source_end = source_end;
        self.end = end;
        self.separator = Some(separator);
        self.following_mode = following_mode;
        self.transition = transition;
        self.terminal_close = terminal_close;
        Ok(())
    }

    pub(in crate::formatter) fn finish<'ast>(
        &self,
        formatter: &mut Formatter<'ast, '_>,
        source_dangling: Option<&'ast [Comment]>,
        writer: &mut Writer<'ast>,
    ) -> Result<LineConstraint, FormatError> {
        let end = if source_dangling.is_some()
            || formatter
                .comments
                .first_between(Span::new(self.end, self.content.end))?
                .is_some()
        {
            self.format_dangling(formatter, source_dangling, writer)?
        } else {
            self.end
        };
        let constraint = if let Some(constraint) = self.terminal_close {
            constraint
        } else if !self.may_have_diagnostic_constraint(end) {
            LineConstraint::Unconstrained
        } else {
            self.closing.constraint(formatter, end, self.content.end)
        };
        Ok(constraint)
    }

    #[cold]
    fn format_dangling<'ast>(
        &self,
        formatter: &mut Formatter<'ast, '_>,
        source_dangling: Option<&'ast [Comment]>,
        writer: &mut Writer<'ast>,
    ) -> Result<u32, FormatError> {
        let end = self.end;
        let dangling = match source_dangling {
            Some(comments) => formatter.comments.claim_pending(comments)?,
            None => formatter
                .comments
                .claim_between(Span::new(end, self.content.end))?,
        };
        let Some(last) = dangling.last() else {
            return Ok(end);
        };
        if dangling
            .iter()
            .any(|comment| comment.kind == CommentKind::Line)
        {
            writer.break_parent();
        }
        if self.separator.is_some() {
            formatter.comment_gap(end, dangling[0].span.start, writer);
        }
        formatter.format_comment_run(dangling, CommentRunLayout::Lines, writer)?;
        Ok(last.span.end)
    }

    /// A plain source close certifies the list's interior positions.
    fn may_have_diagnostic_constraint(&self, position: u32) -> bool {
        !matches!(self.closing, DelimitedClose::Source)
            || !(self.content.start..=self.content.end).contains(&position)
    }
}
