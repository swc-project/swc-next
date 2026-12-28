//! Source-ordered traversal of a comma-delimited list.

use swc_next_ecma_ast::{Comment, Span};

use super::{
    DelimitedClose, FollowingItem, ItemBoundary, ItemHead, ItemOpening, ListLayout, PreparedItem,
    Separator, TrailingCommaPolicy,
};
use crate::formatter::{
    Formatter,
    comments::{ExpressionTail, SourceSeparatorTransition},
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

pub(in crate::formatter) struct SequenceSeparator {
    end: u32,
    separator: Separator,
}

impl SequenceSeparator {
    /// Locate the line before the member's remaining comments from the actual separator.
    pub(in crate::formatter) fn source_line_before_head(
        &self,
        formatter: &Formatter<'_, '_>,
        head: &SequenceHead<'_>,
    ) -> Result<Option<LineConstraint>, FormatError> {
        let start = self.end;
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

    fn resolve(&self, source_line: Option<LineConstraint>) -> Separator {
        match (self.separator, source_line) {
            (Separator::Line | Separator::EmptyLine, Some(line))
                if line != LineConstraint::Unconstrained =>
            {
                Separator::Source(line)
            }
            _ => self.separator,
        }
    }

    pub(in crate::formatter) fn write(
        self,
        source_line: Option<LineConstraint>,
        writer: &mut Writer<'_>,
    ) {
        ListLayout::Lines.separator(self.resolve(source_line), writer);
    }

    /// An independent source blank remains with the list. Only the last source
    /// newline can take the place of the member's opening.
    pub(in crate::formatter) fn write_before_member_line<'ast>(
        self,
        formatter: &Formatter<'ast, '_>,
        start: u32,
        before_line: u32,
        source_line: Option<LineConstraint>,
        writer: &mut Writer<'ast>,
    ) -> Result<bool, FormatError> {
        let separator = self.resolve(source_line);
        let end = self.end;
        let shared_blank = matches!(separator, Separator::EmptyLine)
            && !formatter.previous_line_is_empty(end, before_line)
            && formatter
                .comments
                .first_between(Span::new(end, start))?
                .is_none();
        let separator = if shared_blank {
            Separator::Line
        } else {
            separator
        };
        ListLayout::Lines.separator(separator, writer);
        Ok(shared_blank)
    }
}

/// The opening can supply a mode. After a real item, its separator owns the next mode.
pub(in crate::formatter) struct ListPosition {
    pub(in crate::formatter) end: u32,
    pub(in crate::formatter) separator: Option<Separator>,
    following_mode: ContentMode,
    pub(in crate::formatter) transition: Option<SourceSeparatorTransition>,
}

impl ListPosition {
    pub(in crate::formatter) fn new(start: u32, opening_mode: ContentMode) -> Self {
        Self {
            end: start,
            separator: None,
            following_mode: opening_mode,
            transition: None,
        }
    }

    pub(in crate::formatter) fn item_opening(&self) -> ItemOpening {
        ItemOpening {
            head: if self.separator.is_none() {
                ItemHead::First
            } else {
                ItemHead::Source
            },
            separator_transition: self.transition,
            layout: ListLayout::Lines,
        }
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
    pub(in crate::formatter) fn new(content: Span) -> Self {
        let closing = DelimitedClose::Source;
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

    #[cold]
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

    pub(in crate::formatter) fn separator(&self) -> Option<SequenceSeparator> {
        self.position.separator.map(|separator| SequenceSeparator {
            end: self.position.end,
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
        let end = self.position.end;
        let dangling = match source_dangling {
            Some(comments) => formatter.comments.claim_pending(comments)?,
            None => formatter
                .comments
                .claim_between(Span::new(end, self.content.end))?,
        };
        formatter.format_list_dangling(self.position.separator.map(|_| end), dangling, writer)?;
        Ok(self.closing.constraint())
    }
}
