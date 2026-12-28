//! A source comma can have different comment owners on either side, including an array hole.

use super::{
    DelimitedClose, ElisionLayout, FollowingItem, ItemBoundary, ListLayout, PreparedItem,
    Separator, SeparatorSpacing, TrailingCommaPolicy,
};
use crate::formatter::Formatter;
use crate::formatter::comments::{
    ArrayCommentOwner, CommentRunLayout, ExpressionTail, PreparedTrailingRun,
    SourceSeparatorTransition,
};
use crate::formatter::line_layout::LineConstraint;
use crate::formatter::suppression::{ContentMode, DelimitedFollowing};
use crate::{FormatError, document::Writer};
use swc_next_ecma_ast::{Comment, CommentKind, Span};

struct PreparedElision {
    comma: u32,
    separator: u32,
    before_separator: usize,
}

impl PreparedElision {
    fn layout(self) -> ElisionLayout {
        ElisionLayout::Located {
            comma: self.comma,
            separator: self.separator,
        }
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter) fn finish_array_item(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        self.finish_delimited_item_with_boundary(item, tail, array_comments, None, writer)
    }

    pub(in crate::formatter) fn finish_delimited_item(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        self.finish_delimited_item_with_boundary(item, tail, None, None, writer)
    }

    /// A line comment before a declarator's real comma ends before punctuation.
    pub(in crate::formatter) fn finish_declarator_item(
        &mut self,
        mut item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        if let FollowingItem::Node(next) = item.following
            && item.source_following_mode.is_none()
            && item
                .suppression()
                .as_ref()
                .is_none_or(|source| source.preceding.is_none())
        {
            let start = tail
                .as_ref()
                .map_or(item.item_span.end, |tail| tail.source_end);
            let gap = Span::new(start, next.start);
            let comments = self.comments.in_range(gap);
            if let Some(line) = comments
                .iter()
                .find(|comment| comment.kind == CommentKind::Line)
                && let Some(comma) = self.find_comma(gap, comments)
                && line.span.end <= comma
            {
                if item.owners.is_none() {
                    item.owners = item
                        .following
                        .ownership(self, item.item_span, item.span.end);
                }
                if item.owners.is_some_and(|owners| owners.needs_separator()) {
                    return self.finish_delimited_item(item, tail, writer);
                }
                self.format_source_token_gap(start, comma, false, writer)?;
                writer.text(",");
                return Ok(ItemBoundary {
                    end: comma + 1,
                    separator: Separator::Line,
                    following_mode: item
                        .suppression()
                        .map_or(ContentMode::Formatted, |source| source.following),
                    elisions: ElisionLayout::Formatted,
                    transition: None,
                });
            }
        }
        self.finish_delimited_item(item, tail, writer)
    }

    pub(in crate::formatter) fn finish_delimited_item_with_closing(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        closing: DelimitedClose,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        self.finish_delimited_item_with_boundary(item, tail, None, Some(closing), writer)
    }

    fn format_empty_delimited_separator(
        has_more: bool,
        trailing_comma: TrailingCommaPolicy,
        spacing: SeparatorSpacing,
        suppressed: bool,
        source_empty: impl FnOnce() -> bool,
        writer: &mut Writer<'ast>,
    ) -> Separator {
        let mut separator = Separator::Line;
        if has_more || matches!(trailing_comma, TrailingCommaPolicy::Required) {
            writer.text(",");
            if spacing.empty_line(false, || suppressed, source_empty) {
                separator = Separator::EmptyLine;
            }
        } else if let TrailingCommaPolicy::IfBreak(target) = trailing_comma {
            writer.if_break_for(target, ",");
        }
        separator
    }

    #[cold]
    fn finish_source_following_gap(
        &mut self,
        item: &PreparedItem,
        next: Span,
        following_mode: ContentMode,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        let gap = Span::new(item.item_span.end, next.start);
        self.format_expression_tail(tail, writer)?;
        let mut source = self.prepare_delimited_source_gap(gap, DelimitedFollowing::Node);
        source.following = self.source_line_constraint(source.end, gap.end);
        let source = self.format_prepared_delimited_source_gap(source, writer)?;
        Ok(ItemBoundary {
            end: source.end,
            separator: Separator::Source(source.following),
            following_mode,
            transition: None,
            elisions: match item.following {
                FollowingItem::Elision { holes, .. } => ElisionLayout::Source(holes),
                _ => ElisionLayout::Formatted,
            },
        })
    }

    #[inline]
    fn finish_delimited_item_with_boundary(
        &mut self,
        mut item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        closing: Option<DelimitedClose>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        if let Some(mode) = item.source_following_mode
            && let Some(next) = item.following.node()
        {
            return self.finish_source_following_gap(&item, next, mode, tail, writer);
        }
        // A fixed same-line close leaves no place for a break-only comma.
        if matches!(
            closing,
            Some(DelimitedClose::Fixed(LineConstraint::SameLine))
        ) && matches!(item.trailing_comma, TrailingCommaPolicy::IfBreak(_))
        {
            item.trailing_comma = TrailingCommaPolicy::Forbidden;
        }

        // With no source comments or holes the list owns just a comma
        // and an optional blank line. No attachment or projection is needed.
        if item.mode == ContentMode::Formatted
            && tail.is_none()
            && item.owners.is_none()
            && matches!(item.following, FollowingItem::Node(_) | FollowingItem::End)
        {
            let gap = item.trailing_gap();
            if self.comments.first_between(gap)?.is_none() {
                let separator = Self::format_empty_delimited_separator(
                    matches!(item.following, FollowingItem::Node(_)),
                    item.trailing_comma,
                    item.separator_spacing,
                    false,
                    || {
                        // An empty line requires the comma and two line endings.
                        gap.end - gap.start >= 3
                            && self
                                .find_comma(gap, &[])
                                .is_some_and(|comma| self.next_line_is_empty(comma + 1, gap.end))
                    },
                    writer,
                );
                return Ok(ItemBoundary {
                    end: item.item_span.end,
                    separator,
                    following_mode: ContentMode::Formatted,
                    elisions: ElisionLayout::Formatted,
                    transition: None,
                });
            }
        }
        self.finish_delimited_item_comments(item, tail, array_comments, writer)
    }

    #[cold]
    fn finish_delimited_item_comments(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        mut array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        let suppression = item.suppression();
        let PreparedItem {
            item_span,
            following,
            span,
            mode,
            trailing_comma,
            omit_source_terminal_comma: _,
            owners,
            separator_spacing,
            layout,
            ..
        } = item;
        let following_span = following.node();
        let has_more = !matches!(
            following,
            FollowingItem::End | FollowingItem::ResolvedTerminal(_)
        );
        let content_end = tail.as_ref().map_or(item_span.end, |tail| tail.source_end);
        let following_start = following_span.map(|span| span.start);
        let gap = Span::new(content_end, following_start.unwrap_or(span.end));
        let following_mode = suppression
            .as_ref()
            .map_or(ContentMode::Formatted, |source| source.following);
        let preceding = suppression.as_ref().and_then(|source| source.preceding);
        let comments = self.comments.between(gap)?;
        let owners = if !comments.is_empty()
            && owners.is_none()
            && matches!(following, FollowingItem::Node(_))
        {
            following.ownership(self, item_span, span.end)
        } else {
            owners
        };
        if matches!(following, FollowingItem::Node(_))
            && let Some(owners) = owners.as_ref().filter(|owners| owners.needs_separator())
        {
            self.format_expression_tail(tail, writer)?;
            let (trailing, _) = owners.split(self.comments.pending_suffix(comments));
            self.format_separated_comments(",", trailing, Some(owners), None, writer)?;
            return Ok(ItemBoundary {
                end: owners.trailing_end,
                separator: Separator::HardLine,
                following_mode,
                transition: None,
                elisions: ElisionLayout::Formatted,
            });
        }
        if matches!(following, FollowingItem::ResolvedTerminal(_))
            || preceding.is_some()
                && (following_span.is_some() || matches!(following, FollowingItem::Elision { .. }))
        {
            let gap = Span::new(item_span.end, gap.end);
            let own_line = tail.as_ref().is_some_and(|tail| {
                self.comment_run_has_own_line_tail(tail.comments, tail.source_end)
            });
            self.format_expression_tail(tail, writer)?;
            if own_line {
                writer.hard_line();
            }
            let source = self.format_delimited_source_gap(
                gap,
                following_span.map_or(DelimitedFollowing::End, |_| DelimitedFollowing::Node),
                writer,
            )?;
            return Ok(ItemBoundary {
                end: source.end,
                separator: Separator::Source(source.following),
                following_mode,
                transition: None,
                elisions: match following {
                    FollowingItem::Elision { holes, .. } => ElisionLayout::Source(holes),
                    _ => ElisionLayout::Formatted,
                },
            });
        }
        let comma = self.find_comma(gap, comments);
        // Prepare the next owner’s packet before either side claims it.
        let transition = match following {
            FollowingItem::Node(next)
                if mode == ContentMode::Formatted && suppression.is_none() =>
            {
                comma.map(|comma| SourceSeparatorTransition {
                    source: gap,
                    destination: next,
                    comma,
                })
            }
            _ => None,
        };
        let elision = if matches!(following, FollowingItem::Elision { .. }) && suppression.is_none()
        {
            comma.and_then(|comma| self.prepare_elision_boundary(comments, gap, comma))
        } else {
            None
        };
        let preserve_comma =
            matches!(following, FollowingItem::Elision { .. }) && elision.is_none();
        let trailing_limit = if let Some(elision) = &elision {
            elision.comma
        } else if matches!(following, FollowingItem::Elision { .. }) {
            comma.unwrap_or(gap.end)
        } else {
            gap.end
        };
        let ordinary_attachment = mode == ContentMode::Formatted
            && (!matches!(following, FollowingItem::Elision { .. }) || elision.is_some());
        if comments.is_empty() && ordinary_attachment {
            let separator = Self::format_empty_delimited_separator(
                has_more,
                trailing_comma,
                separator_spacing,
                suppression.is_some(),
                || comma.is_some_and(|comma| self.next_line_is_empty(comma + 1, gap.end)),
                writer,
            );
            return Ok(ItemBoundary {
                end: elision.as_ref().map_or(content_end, |elision| {
                    content_end.max(elision.separator + 1)
                }),
                separator,
                following_mode,
                elisions: elision.map_or(ElisionLayout::Formatted, PreparedElision::layout),
                transition: None,
            });
        }
        // Partition by the real separator once, before either owner selects a run.
        let before_separator = elision.as_ref().map_or_else(
            || {
                comma.map_or(comments.len(), |comma| {
                    comments.partition_point(|comment| comment.span.end <= comma)
                })
            },
            |elision| elision.before_separator,
        );
        let (trailing_count, physical_break, inline_line) = if elision.is_some() {
            // The source separator divides the packet; comments on its
            // before side stay before punctuation rather than becoming suffixes.
            (0, false, false)
        } else if ordinary_attachment {
            let (trailing, leading) = match owners {
                Some(owners) if following_span.is_some() => owners.split(comments),
                _ => self.split_separator_comments(
                    comments,
                    before_separator,
                    content_end,
                    following_start,
                ),
            };
            let end = trailing
                .last()
                .map_or(content_end, |comment| comment.span.end);
            let physical_break = leading
                .first()
                .is_some_and(|comment| self.line_breaks(end, comment.span.start) != 0);
            let inline_line = trailing
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Line);
            (trailing.len(), physical_break, inline_line)
        } else {
            let mut inline_end = content_end;
            let mut trailing_count = 0;
            let mut physical_break = false;
            let mut inline_line = false;
            for (index, comment) in comments.iter().enumerate() {
                if comment.span.start >= trailing_limit {
                    break;
                }
                if self.line_breaks(inline_end, comment.span.start) != 0 {
                    physical_break = true;
                    break;
                }
                inline_end = comment.span.end;
                if comment.kind == CommentKind::Line {
                    trailing_count = index + 1;
                    inline_line = true;
                    break;
                }
                if following_span.is_none()
                    || comma.is_none_or(|position| comment.span.start < position)
                {
                    trailing_count = index + 1;
                }
            }
            (trailing_count, physical_break, inline_line)
        };
        let prepare_run = (physical_break || inline_line) && ordinary_attachment;
        let prepared_run = if prepare_run {
            let has_following = following_span.is_some();
            let run = match array_comments.as_deref_mut() {
                Some(owner) => owner.prepare_trailing_run(
                    self,
                    comments,
                    content_end,
                    trailing_limit,
                    has_following,
                ),
                None => self.prepare_delimited_trailing_run(
                    comments,
                    content_end,
                    trailing_limit,
                    has_following,
                ),
            };
            run.map(PreparedTrailingRun::split_at_line)
        } else {
            None
        };
        let canonical_run = prepared_run.is_some();
        let boundary_count = match (elision.as_ref(), prepared_run.as_ref()) {
            (Some(elision), _) => elision.before_separator,
            (None, Some((blocks, run))) => {
                debug_assert!(
                    blocks.len() + run.len() >= trailing_count,
                    "a canonical trailing run must include the complete legacy inline prefix",
                );
                blocks.len() + run.len()
            }
            (None, None) => comma
                .filter(|_| preserve_comma)
                .map_or(trailing_count, |_| before_separator.max(trailing_count)),
        };
        let boundary_end = comments[..boundary_count]
            .last()
            .map_or(content_end, |comment| comment.span.end);
        let leading = &comments[boundary_count..];
        // The real list owner chooses spacing before this packet is claimed.
        // Calls inspect the original argument end; type lists use canonical spacing.
        let source_empty = || {
            let before_packet_empty = transition.is_some()
                && ordinary_attachment
                && !canonical_run
                && leading
                    .first()
                    .is_some_and(|first| self.next_line_is_empty(boundary_end, first.span.start));
            before_packet_empty
                || comma.is_some_and(|comma| {
                    let after_comma =
                        comments.partition_point(|comment| comment.span.start <= comma);
                    let next = comments
                        .get(boundary_count.max(after_comma))
                        .map_or(gap.end, |comment| comment.span.start);
                    let start = (comma + 1).max(boundary_end);
                    start < next && self.next_line_is_empty(start, next)
                })
        };
        let pre_packet_empty = if ordinary_attachment {
            separator_spacing.empty_line(
                !leading.is_empty(),
                || suppression.is_some() || self.content_mode(comments) == ContentMode::Verbatim,
                source_empty,
            )
        } else {
            source_empty()
        };
        let required_comma = has_more || matches!(trailing_comma, TrailingCommaPolicy::Required);
        let mut end = boundary_end;
        if required_comma
            && let Some(comma) = comma
            && (preserve_comma || elision.is_some())
            && comments
                .get(boundary_count)
                .is_none_or(|comment| comment.span.start >= comma)
        {
            end = end.max(comma + 1);
        }
        let boundary = self.comments.take(boundary_count);
        let (trailing, before_comma) = if let Some((blocks, _)) = &prepared_run {
            (*blocks, &boundary[..0])
        } else {
            boundary.split_at(trailing_count)
        };
        let trailing_end = trailing
            .last()
            .map_or(content_end, |comment| comment.span.end);
        // A trailing run ends at its first Line; a following source packet
        // consumes the intervening boundary before the comma.
        let mut trailing_suffix_pending = before_comma.is_empty()
            && trailing
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Line);
        // Trailing blocks belong to the preceding item. Only a broken list
        // places the separator between the item and those blocks.
        let attach = following_span.is_some()
            && ordinary_attachment
            && before_comma.is_empty()
            && !trailing.is_empty()
            && prepared_run.is_none()
            && !matches!(following, FollowingItem::Elision { .. });
        if attach {
            writer.if_break(",");
        }
        self.format_inline_trailing_comments(trailing, writer)?;
        if let Some(first) = before_comma.first() {
            let layout = if elision.is_some() {
                self.comment_gap(trailing_end, first.span.start, writer);
                // A pending Line suffix would flush after the comma. This
                // complete source-side packet must finish before it instead.
                CommentRunLayout::Source
            } else {
                CommentRunLayout::SourceAfter(trailing_end)
            };
            self.format_comment_run(before_comma, layout, writer)?;
        }
        // A group break can put an inline prefix at the start of a line.
        // Keep that break optional when the prefix still shares the item's line.
        let own_line = leading.iter().any(|comment| {
            if comment.kind == CommentKind::Line {
                return true;
            }
            if !self.layout_line_starts_line(comment.span.start) {
                return false;
            }
            match following {
                FollowingItem::Node(next) => self.line_breaks(comment.span.start, next.start) != 0,
                _ => true,
            }
        });
        let detached_fill_block = !own_line
            && matches!(layout, ListLayout::Fill)
            && ordinary_attachment
            && physical_break
            && boundary_count >= before_separator
            && following_start
                .zip(leading.last())
                .is_some_and(|(next, last)| self.line_breaks(last.span.end, next) != 0);
        let mut separator = if own_line || detached_fill_block {
            Separator::HardLine
        } else {
            Separator::Line
        };
        let suffix_precedes_comma =
            comma.is_none_or(|comma| boundary.last().is_some_and(|last| last.span.end <= comma));
        if required_comma {
            if let Some(comma) = comma
                && boundary.last().is_some_and(|last| last.span.end <= comma)
                && before_comma
                    .last()
                    .is_some_and(|comment| comment.kind == CommentKind::Line)
            {
                writer.hard_line();
            }
            if matches!(following, FollowingItem::Elision { .. })
                && trailing_suffix_pending
                && suffix_precedes_comma
            {
                writer.hard_line();
                trailing_suffix_pending = false;
            }
            if !attach {
                writer.text(",");
            } else {
                writer.if_flat(",");
            }
            if pre_packet_empty {
                separator = Separator::EmptyLine;
            }
        } else if let TrailingCommaPolicy::IfBreak(target) = trailing_comma {
            if before_comma
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Line)
            {
                writer.hard_line();
                trailing_suffix_pending = false;
            }
            writer.if_break_for(target, ",");
        }
        if let Some((_, run)) = prepared_run {
            // The next real separator owns its mandatory suffix termination.
            self.format_prepared_trailing_run(run, writer)?;
            trailing_suffix_pending = true;
        }
        if trailing_suffix_pending && !matches!(separator, Separator::EmptyLine) {
            separator = Separator::HardLine;
        }
        if !has_more
            || !preserve_comma
                && following_span.is_none()
                && !matches!(following, FollowingItem::Elision { .. })
        {
            let own_line = self.comments.between(Span::new(end, span.end))?;
            if let Some(first) = own_line.first() {
                if let Some(owner) = array_comments.as_deref_mut() {
                    // A Line prepared during separator lookahead can belong to
                    // this packet. Retire the earlier claims before taking it.
                    owner.finish_claimed(self);
                }
                self.comments.take(own_line.len());
                let gap_start = comma
                    .filter(|&comma| comma < first.span.start)
                    .map_or(end, |comma| end.max(comma + 1));
                writer.hard_line();
                if self.previous_line_is_empty(gap_start, first.span.start) {
                    writer.hard_line();
                }
                if own_line
                    .iter()
                    .any(|comment| comment.kind == CommentKind::Line)
                {
                    self.format_source_dangling_comments(own_line, array_comments, writer)?;
                } else {
                    self.format_comment_run(own_line, CommentRunLayout::OwnLineTrailing, writer)?;
                }
                end = own_line.last().map_or(end, |last| last.span.end);
            }
        }
        Ok(ItemBoundary {
            end,
            separator,
            following_mode,
            elisions: elision.map_or(ElisionLayout::Formatted, PreparedElision::layout),
            transition,
        })
    }

    fn prepare_elision_boundary(
        &self,
        comments: &[Comment],
        gap: Span,
        separator: u32,
    ) -> Option<PreparedElision> {
        let before_separator = comments.partition_point(|comment| comment.span.end <= separator);
        let comma = self.find_comma(
            Span::new(separator + 1, gap.end),
            &comments[before_separator..],
        )?;
        let before_hole = comments.partition_point(|comment| comment.span.end <= comma);
        let packet = &comments[before_separator..before_hole];
        if !packet
            .iter()
            .all(|&comment| !self.has_suppression_in(comment.span))
        {
            return None;
        }
        // Both commas are source syntax. The real item owns only its
        // before-separator packet; the hole owns the packet after that comma.
        Some(PreparedElision {
            comma,
            separator,
            before_separator,
        })
    }
}
