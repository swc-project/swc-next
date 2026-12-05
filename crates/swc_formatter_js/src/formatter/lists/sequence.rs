//! Source-ordered traversal of a comma-delimited list.

use swc_next_ecma_ast::{Comment, CommentKind, Span};

use super::{
    DelimitedClose, FollowingItem, ItemBoundary, ItemOpening, ListLayout, PreparedItem, Separator,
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
    pub(in crate::formatter) source_gap: Span,
    pub(in crate::formatter) comma: Option<u32>,
}

impl<'ast> SequenceHead<'ast> {
    /// Select the gap and comments on this member's side of the source separator.
    pub(in crate::formatter) fn after_separator(&self) -> (u32, &'ast [Comment]) {
        let start = self.comma.map_or(self.source_gap.start, |comma| comma + 1);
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
    /// Locate the line before the member's remaining comments from the actual separator.
    pub(in crate::formatter) fn source_line_before_head(
        &self,
        formatter: &Formatter<'_, '_>,
        head: &SequenceHead<'_>,
    ) -> Result<Option<LineConstraint>, FormatError> {
        let start = self.sequence.position.end;
        let Some(first) = formatter
            .comments
            .first_between(Span::new(start, head.source_gap.end))?
        else {
            return Ok(None);
        };
        // Comments still pending before the comma measure from the previous
        // item. Comments after the comma retain their own side of the gap.
        let start = head
            .comma
            .filter(|&comma| comma < first.span.start)
            .map_or(start, |comma| start.max(comma + 1));
        Ok(Some(
            formatter.source_line_constraint(start, first.span.start),
        ))
    }

    fn line_constraint(
        &self,
        formatter: &Formatter<'_, '_>,
        start: u32,
        source_line: Option<LineConstraint>,
    ) -> Result<LineConstraint, FormatError> {
        if let Some(constraint) = source_line {
            return Ok(constraint);
        }
        let position = &self.sequence.position;
        if position.transition.is_some()
            || self.sequence.may_have_diagnostic_constraint(position.end)
        {
            return Ok(position.separator_constraint(formatter, start)?.1);
        }
        Ok(LineConstraint::Unconstrained)
    }

    pub(in crate::formatter) fn write<'ast>(
        self,
        formatter: &Formatter<'ast, '_>,
        start: u32,
        source_line: Option<LineConstraint>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let constraint = self.line_constraint(formatter, start, source_line)?;
        ListLayout::Lines.separator(self.separator, constraint, writer);
        Ok(())
    }

    /// An independent source blank remains with the list. Only the last newline
    /// before a leading bar can take the place of the member's opening.
    pub(in crate::formatter) fn write_before_member_line<'ast>(
        self,
        formatter: &Formatter<'ast, '_>,
        start: u32,
        before_line: u32,
        source_line: Option<LineConstraint>,
        writer: &mut Writer<'ast>,
    ) -> Result<bool, FormatError> {
        let constraint = self.line_constraint(formatter, start, source_line)?;
        let end = self.sequence.position.end;
        let shared_blank = matches!(self.separator, Separator::EmptyLine)
            && constraint == LineConstraint::Unconstrained
            && !formatter.previous_line_is_empty(end, before_line)
            && formatter
                .comments
                .first_between(Span::new(end, start))?
                .is_none();
        let separator = if shared_blank {
            Separator::Line
        } else {
            self.separator
        };
        ListLayout::Lines.separator(separator, constraint, writer);
        Ok(shared_blank)
    }
}

/// The opening can supply a mode. After a real item, its separator owns the next mode.
pub(in crate::formatter) struct ListPosition {
    pub(in crate::formatter) end: u32,
    pub(in crate::formatter) terminal_close: Option<LineConstraint>,
    pub(in crate::formatter) separator: Option<Separator>,
    following_mode: ContentMode,
    pub(in crate::formatter) transition: Option<SourceSeparatorTransition>,
}

impl ListPosition {
    pub(in crate::formatter) fn new(start: u32, opening_mode: ContentMode) -> Self {
        Self {
            end: start,
            terminal_close: None,
            separator: None,
            following_mode: opening_mode,
            transition: None,
        }
    }

    pub(in crate::formatter) fn separator_constraint(
        &self,
        formatter: &Formatter<'_, '_>,
        start: u32,
    ) -> Result<(Span, LineConstraint), FormatError> {
        let next = formatter
            .comments
            .first_between(Span::new(self.end, start))?
            .map_or(start, |comment| comment.span.start);
        let gap = Span::new(self.end, next);
        let constraint =
            formatter.source_separator_constraint(gap.start, gap.end, self.transition.as_ref());
        Ok((gap, constraint))
    }

    pub(in crate::formatter) fn apply_leading_mode(&self, item: &mut PreparedItem) {
        // A formatted opening inherits the mode from the first item's own source gap.
        if self.separator.is_some() || self.following_mode == ContentMode::Verbatim {
            item.set_leading_mode(self.following_mode);
        }
    }

    pub(in crate::formatter) fn advance(&mut self, boundary: ItemBoundary) {
        self.end = boundary.end;
        self.separator = Some(boundary.separator);
        self.following_mode = boundary.following_mode;
        self.transition = boundary.transition;
        self.terminal_close = boundary.terminal_close;
    }
}

pub(in crate::formatter) struct DelimitedSequence {
    content: Span,
    closing: DelimitedClose,
    /// The raw member end is independent of the comments claimed at its boundary.
    source_end: u32,
    position: ListPosition,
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
            position: ListPosition::new(content.start, ContentMode::Formatted),
        }
    }

    /// A previously printed marker still selects the same member.
    pub(in crate::formatter) fn verbatim_head<'ast>(
        &self,
        formatter: &Formatter<'ast, '_>,
        start: u32,
    ) -> Option<SequenceHead<'ast>> {
        if !formatter.has_suppression && self.position.following_mode == ContentMode::Formatted {
            return None;
        }
        self.verbatim_source_head(formatter, start)
    }

    fn verbatim_source_head<'ast>(
        &self,
        formatter: &Formatter<'ast, '_>,
        start: u32,
    ) -> Option<SequenceHead<'ast>> {
        let at_opening = self.position.separator.is_none();
        let source_gap = Span::new(self.source_end, start);
        let mode = if at_opening {
            formatter.source_content_mode(source_gap)
        } else {
            self.position.following_mode
        };
        if mode == ContentMode::Formatted {
            return None;
        }
        let comments = if formatter.has_suppression {
            formatter.source_comments_in_range(source_gap)
        } else {
            &[]
        };
        let comma = if !at_opening && !comments.is_empty() {
            formatter.find_comma(source_gap, comments)
        } else {
            None
        };
        Some(SequenceHead {
            at_opening,
            comments,
            source_gap,
            comma,
        })
    }

    pub(in crate::formatter) fn separator(&self) -> Option<SequenceSeparator<'_>> {
        self.position.separator.map(|separator| SequenceSeparator {
            sequence: self,
            separator,
        })
    }

    /// The opening rule has emitted the first member's leading comments.
    /// Keep the raw boundary for source ownership and advance only output.
    pub(in crate::formatter) fn finish_opening(&mut self, end: u32) {
        debug_assert!(self.position.separator.is_none());
        self.position.end = end;
    }

    pub(in crate::formatter) fn prepare_item(
        &self,
        formatter: &Formatter<'_, '_>,
        member: Span,
        next: Option<Span>,
        trailing_comma: TrailingCommaPolicy,
        mode: ContentMode,
    ) -> (PreparedItem, ItemOpening) {
        let item = formatter.prepare_list_item(
            member,
            next.map_or(FollowingItem::End, FollowingItem::Node),
            Span::new(self.position.end, self.content.end),
            trailing_comma,
            mode,
            ListLayout::Lines,
        );
        (item, ItemOpening::source(self.position.transition))
    }

    pub(in crate::formatter) fn finish_item<'ast>(
        &mut self,
        formatter: &mut Formatter<'ast, '_>,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let source_end = item.item_span.end;
        let boundary =
            formatter.finish_delimited_item_with_closing(item, tail, self.closing, writer)?;
        self.position.advance(boundary);
        self.source_end = source_end;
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
                .first_between(Span::new(self.position.end, self.content.end))?
                .is_some()
        {
            self.format_dangling(formatter, source_dangling, writer)?
        } else {
            self.position.end
        };
        let constraint = if let Some(constraint) = self.position.terminal_close {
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
        let end = self.position.end;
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
        if self.position.separator.is_some() {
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
