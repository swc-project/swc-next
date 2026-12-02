//! A source comma can have different comment owners on either side, including an array hole.

use super::{
    DelimitedClose, ElisionLayout, FollowingItem, ItemBoundary, ListLayout, PreparedItem,
    Separator, SeparatorSpacing, TrailingCommaPolicy,
};
use crate::formatter::Formatter;
use crate::formatter::comments::{
    ArrayCommentOwner, CommentRunLayout, ExpressionTail, PreparedSeparatorGap, PreparedTrailingRun,
    SourceSeparatorTransition,
};
use crate::formatter::diagnostics::{TerminalCloseBoundary, TerminalPacketClose};
use crate::formatter::expressions::{ExpressionOutput, ExpressionRightEdge};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::suppression::{ContentMode, DelimitedFollowing};
use crate::{FormatError, document::Writer};
use swc_next_ecma_ast::{Comment, CommentKind, Span};

#[derive(Clone, Copy)]
struct TerminalPacket {
    closing: LineConstraint,
    /// The real comma, when the output policy owns it at this position.
    comma: Option<u32>,
}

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
    #[cold]
    pub(in crate::formatter) fn runtime_array_item_close(
        &self,
        item: &PreparedItem,
        tail: Option<&ExpressionTail<'ast>>,
        planned: Option<DelimitedClose>,
        closing: Option<TerminalCloseBoundary>,
    ) -> Option<DelimitedClose> {
        planned
            .or_else(|| {
                closing.and_then(|_| self.covered_runtime_list_close(item.item_span, item.span.end))
            })
            .or_else(|| self.runtime_lint_close(item, tail))
    }

    pub(in crate::formatter) fn finish_array_item(
        &mut self,
        item: PreparedItem,
        output: ExpressionOutput<'ast>,
        array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        placement: Option<DelimitedClose>,
        closing: Option<TerminalCloseBoundary>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        let constraint = placement
            .map(|placement| placement.constraint(self, item.item_span.end, item.span.end));
        let mut boundary = self.finish_delimited_item_with_boundary(
            item,
            output,
            array_comments,
            placement,
            closing,
            writer,
        )?;
        boundary.terminal_close = constraint.or(boundary.terminal_close);
        Ok(boundary)
    }

    fn prepare_source_separator_transition(
        &self,
        comments: &[Comment],
        source: Span,
        destination: Span,
        comma: u32,
    ) -> Option<SourceSeparatorTransition> {
        if self.diagnostic_line_is_sensitive(destination.start) {
            let following = comments.partition_point(|comment| comment.span.start <= comma);
            if !self.diagnostic_line_is_sensitive(comma)
                || self
                    .diagnostic_head_reset_coverage(
                        &comments[following..],
                        comma,
                        destination.start,
                    )
                    .is_none()
            {
                return None;
            }
        }
        Some(SourceSeparatorTransition {
            source,
            destination,
            comma,
            pre_packet_empty: false,
            following_gap: None,
        })
    }

    pub(in crate::formatter) fn finish_delimited_item(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        self.finish_delimited_item_with_boundary(
            item,
            ExpressionOutput::closed(tail),
            None,
            None,
            None,
            writer,
        )
    }

    /// A line comment before a declarator's real comma ends before punctuation.
    pub(in crate::formatter) fn finish_declarator_item(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        if let FollowingItem::Node(next) = item.following
            && !item.source_following
            && item
                .suppression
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
                && !self.has_line_directive_in(Span::new(start, comma))
                && !comments
                    .iter()
                    .take_while(|comment| comment.span.end <= comma)
                    .any(|&comment| self.comment_is_diagnostic_directive(comment))
            {
                self.format_source_token_gap(start, comma, false, writer)?;
                writer.text(",");
                return Ok(ItemBoundary {
                    end: comma + 1,
                    separator: Separator::Line,
                    following_mode: item
                        .suppression
                        .map_or(ContentMode::Formatted, |source| source.following),
                    elisions: ElisionLayout::Formatted,
                    transition: None,
                    terminal_close: None,
                });
            }
        }
        self.finish_delimited_item(item, tail, writer)
    }

    pub(in crate::formatter) fn covered_runtime_list_close(
        &self,
        last: Span,
        close: u32,
    ) -> Option<DelimitedClose> {
        let line = self.lint_line_at(last.end.checked_sub(1)?)?;
        if line.end <= close || !self.has_line_directive_in(Span::new(close + 1, line.end)) {
            return None;
        }
        Some(DelimitedClose::Lint {
            closing: LineConstraint::SameLine,
            comma: self.find_source_token(Span::new(last.end, close), ","),
        })
    }

    pub(in crate::formatter) fn finish_delimited_item_with_closing(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        closing: DelimitedClose,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        self.finish_delimited_item_with_boundary(
            item,
            ExpressionOutput::closed(tail),
            None,
            Some(closing),
            closing.terminal(),
            writer,
        )
    }

    #[inline]
    pub(in crate::formatter) fn finish_runtime_argument(
        &mut self,
        item: PreparedItem,
        output: ExpressionOutput<'ast>,
        closing: DelimitedClose,
        protect_runtime_items: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        let closing = if protect_runtime_items
            && !matches!(
                closing,
                DelimitedClose::Fixed(_) | DelimitedClose::Lint { .. }
            ) {
            self.runtime_lint_close(&item, output.pending.as_ref())
                .unwrap_or(closing)
        } else {
            closing
        };
        self.finish_delimited_item_with_boundary(
            item,
            output,
            None,
            Some(closing),
            closing.terminal(),
            writer,
        )
    }

    /// A protected runtime list resolves its physical closing gap after its last value.
    #[cold]
    pub(in crate::formatter) fn runtime_lint_close(
        &self,
        item: &PreparedItem,
        tail: Option<&ExpressionTail<'ast>>,
    ) -> Option<DelimitedClose> {
        if !matches!(item.following, FollowingItem::End)
            || self.diagnostic_range_is_sensitive(item.span)
        {
            return None;
        }
        let end = tail.map_or(item.item_span.end, |tail| tail.source_end);
        let comments = self.source_comments_in_range(Span::new(end, item.span.end));
        let end = comments.last().map_or(end, |comment| comment.span.end);
        let comma = self.find_source_token(Span::new(item.item_span.end, item.span.end), ",");
        let closing = self
            .lint_closing_constraint(end, item.span.end)
            .or_else(|| {
                let comma = comma?;
                self.lint_line_at(comma)?;
                Some(self.source_line_constraint(end.max(comma + 1), item.span.end))
            })?;
        Some(DelimitedClose::Lint { closing, comma })
    }

    /// Keep the terminal line in scope while the selected item actually prints its operands.
    pub(in crate::formatter) fn format_runtime_item<T>(
        &mut self,
        item: &PreparedItem,
        write: impl FnOnce(&mut Self) -> Result<T, FormatError>,
    ) -> Result<T, FormatError> {
        if !self.has_lint_line_directives() {
            return write(self);
        }
        self.with_covered_item_end(item.item_span.end, self.runtime_terminal_line(item), write)
    }

    /// A missing-comma diagnostic targets the last token, even if the list closer is on another line.
    #[cold]
    pub(in crate::formatter) fn runtime_terminal_line(&self, item: &PreparedItem) -> Option<Span> {
        if !matches!(item.following, FollowingItem::End) || item.mode != ContentMode::Formatted {
            return None;
        }
        self.lint_line_at(item.item_span.end.checked_sub(1)?)
    }

    #[cold]
    pub(in crate::formatter) fn runtime_terminal_packet(
        &self,
        item: &PreparedItem,
        end: u32,
        line: Span,
    ) -> Option<DelimitedClose> {
        let gap = Span::new(item.item_span.end, item.span.end);
        if !(line.start < end && end <= gap.start) || self.diagnostic_range_is_sensitive(item.span)
        {
            return None;
        }
        let comments = self.source_comments_in_range(gap);
        let comma = self
            .find_comma(gap, comments)
            .filter(|&comma| comma < line.end);
        if gap.end >= line.end && comma.is_none() {
            return None;
        }
        let end = comments
            .last()
            .map_or(end, |comment| comment.span.end)
            .max(comma.map_or(end, |comma| comma + 1));
        Some(DelimitedClose::Lint {
            closing: self.source_line_constraint(end, gap.end),
            comma,
        })
    }

    fn format_empty_delimited_separator(
        &self,
        has_more: bool,
        trailing_comma: TrailingCommaPolicy,
        spacing: SeparatorSpacing,
        comma: impl FnOnce() -> Option<u32>,
        gap_end: u32,
        writer: &mut Writer<'ast>,
    ) -> Separator {
        let mut separator = Separator::Line;
        if has_more || matches!(trailing_comma, TrailingCommaPolicy::Required) {
            writer.text(",");
            if spacing.empty_line(|| {
                comma().is_some_and(|comma| self.next_line_is_empty(comma + 1, gap_end))
            }) {
                separator = Separator::EmptyLine;
            }
        } else if let TrailingCommaPolicy::IfBreak(target) = trailing_comma {
            writer.if_break_for(target, ",");
        }
        separator
    }

    fn missing_comma_lint_line(&self, source_gap: Span, token_end: u32) -> Option<Span> {
        let line = self.lint_line_at(token_end.checked_sub(1)?)?;
        self.find_source_token(source_gap, ",")
            .is_none()
            .then_some(line)
    }

    fn prepare_terminal_packet(
        &self,
        boundary: TerminalCloseBoundary,
        item_end: u32,
        packet_end: u32,
        comma: Option<u32>,
        trailing_comma: TrailingCommaPolicy,
        close: u32,
    ) -> Option<TerminalPacket> {
        let placement = self.terminal_packet_close(boundary, item_end, packet_end)?;
        let written_comma =
            comma.filter(|_| !matches!(trailing_comma, TrailingCommaPolicy::Forbidden));
        let closing = match placement {
            TerminalPacketClose::Group => LineConstraint::Unconstrained,
            TerminalPacketClose::Source => {
                let after_packet = comma.filter(|&comma| packet_end <= comma);
                match (after_packet, written_comma) {
                    (Some(comma), Some(_)) => self.source_line_constraint(comma + 1, close),
                    (Some(comma), None) => {
                        self.terminal_comma_close_constraint(boundary, packet_end, comma)
                    }
                    (None, _) => match self.source_line_constraint(packet_end, close) {
                        LineConstraint::NewLine(_)
                            if comma.is_none()
                                && matches!(trailing_comma, TrailingCommaPolicy::IfBreak(_)) =>
                        {
                            LineConstraint::NewLine(1)
                        }
                        constraint => constraint,
                    },
                }
            }
        };
        Some(TerminalPacket {
            closing,
            comma: written_comma,
        })
    }

    fn finish_delimited_item_with_boundary(
        &mut self,
        item: PreparedItem,
        output: ExpressionOutput<'ast>,
        mut array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        closing: Option<DelimitedClose>,
        terminal_closing: Option<TerminalCloseBoundary>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        let PreparedItem {
            item_span,
            following,
            span,
            mode,
            trailing_comma,
            omit_source_terminal_comma,
            suppression,
            separator_spacing,
            source_following,
            layout,
            ..
        } = item;
        let tail = output.pending;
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
        if let (true, Some(following_start)) = (source_following, following_start) {
            let gap = Span::new(item_span.end, following_start);
            self.format_expression_tail(tail, writer)?;
            let mut source = self.prepare_delimited_source_gap(gap, DelimitedFollowing::Node);
            source.following = self.source_line_constraint(source.end, gap.end);
            let source = self.format_prepared_delimited_source_gap(source, writer)?;
            return Ok(ItemBoundary {
                end: source.end,
                separator: Separator::Source(source.following),
                following_mode: ContentMode::Verbatim,
                transition: None,
                terminal_close: None,
                elisions: match following {
                    FollowingItem::Elision { holes, .. } => ElisionLayout::Source(holes),
                    _ => ElisionLayout::Formatted,
                },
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
                terminal_close: None,
                elisions: match following {
                    FollowingItem::Elision { holes, .. } => ElisionLayout::Source(holes),
                    _ => ElisionLayout::Formatted,
                },
            });
        }
        let comments = self.comments.between(gap)?;
        let source_constrained = self.diagnostic_range_is_sensitive(span);
        let terminal_gap = (!has_more
            && !matches!(trailing_comma, TrailingCommaPolicy::Required)
            && self.has_lint_line_directives())
        .then_some(Span::new(item_span.end, gap.end));
        // A missing comma is diagnosed at the last token, including the closer
        // of a multiline item. Its own opener can be on any preceding line.
        let covered_end = terminal_gap.and_then(|gap| {
            let end = match output.right_edge {
                ExpressionRightEdge::CoveredClosing(end) => end,
                _ => content_end,
            };
            self.missing_comma_lint_line(gap, end)
        });
        let trailing_comma = if covered_end.is_some() {
            TrailingCommaPolicy::Forbidden
        } else {
            trailing_comma
        };
        let covered_close = covered_end.and_then(|line| {
            let end = comments
                .last()
                .map_or(content_end, |comment| comment.span.end);
            // Joining the list closer to the last token also removes a
            // missing-comma diagnostic for a multiline list.
            (end <= line.end).then(|| self.source_line_constraint(end, gap.end))
        });
        if comments.is_empty()
            && mode == ContentMode::Formatted
            && !source_constrained
            && !matches!(following, FollowingItem::Elision { .. })
            && !matches!(closing, Some(DelimitedClose::Lint { .. }))
        {
            // A fixed same-line close leaves no place for a break-only trailing comma.
            let trailing_comma = match (closing, trailing_comma) {
                (
                    Some(DelimitedClose::Fixed(LineConstraint::SameLine)),
                    TrailingCommaPolicy::IfBreak(_),
                ) => TrailingCommaPolicy::Forbidden,
                _ => trailing_comma,
            };
            let spacing = separator_spacing.for_attachment(true, || suppression.is_some());
            let separator = self.format_empty_delimited_separator(
                has_more,
                trailing_comma,
                spacing,
                || self.find_comma(gap, comments),
                gap.end,
                writer,
            );
            return Ok(ItemBoundary {
                end: content_end,
                separator,
                following_mode,
                elisions: ElisionLayout::Formatted,
                transition: None,
                terminal_close: covered_close,
            });
        }
        // A covered type-list closer on the item's line still governs its
        // optional comma. A broken group alone cannot justify the punctuation.
        let preserve_optional_comma = matches!(closing, Some(DelimitedClose::SourceComma(_)))
            && matches!(following, FollowingItem::End)
            && source_constrained
            && self.diagnostic_range_is_sensitive(item_span)
            && {
                let source_gap = Span::new(item_span.end, span.end);
                self.find_source_token(source_gap, ",").is_none()
            }
            && {
                let end = comments
                    .last()
                    .map_or(content_end, |comment| comment.span.end);
                !matches!(trailing_comma, TrailingCommaPolicy::IfBreak(_))
                    || !closing.is_some_and(|closing| {
                        closing.constraint(self, end, span.end) == LineConstraint::SameLine
                    })
            };
        let closing = if preserve_optional_comma {
            None
        } else {
            closing
        };
        let terminal_closing = if preserve_optional_comma {
            None
        } else {
            terminal_closing
        };
        let release_terminal = !source_constrained
            || mode == ContentMode::Formatted
                && suppression.is_none()
                && !matches!(trailing_comma, TrailingCommaPolicy::Required)
                && !self.diagnostic_range_is_sensitive(item_span);
        let terminal_closing = terminal_closing
            .filter(|_| matches!(following, FollowingItem::End) && source_constrained);
        let lint_terminal = match (following, closing) {
            (FollowingItem::End, Some(DelimitedClose::Lint { closing, comma })) => {
                Some(TerminalPacket { closing, comma })
            }
            _ => None,
        };
        // A pending expression tail can start inside the real item's raw range.
        // Only punctuation beyond that range can be the array's optional comma.
        let comma = if terminal_closing.is_some() {
            let after_item = comments.partition_point(|comment| comment.span.end <= item_span.end);
            self.find_comma(Span::new(item_span.end, gap.end), &comments[after_item..])
        } else {
            self.find_comma(gap, comments)
        };
        // A terminal Line already owns its physical newline. An inline Block
        // can share the closer's line, so resolve its punctuation and close as
        // one boundary even if the optional comma is currently on its far side.
        let terminal_packet = if let Some(packet) = lint_terminal {
            Some(packet)
        } else if let (true, Some(boundary), Some(last)) =
            (release_terminal, terminal_closing, comments.last())
            && last.kind == CommentKind::Block
            && !matches!(closing, Some(DelimitedClose::SourceComma(_)))
        {
            self.prepare_terminal_packet(
                boundary,
                item_span.end,
                last.span.end,
                comma,
                trailing_comma,
                gap.end,
            )
        } else {
            None
        };
        let terminal_packet_comma = terminal_packet.as_ref().and_then(|packet| packet.comma);
        let terminal_close = terminal_packet
            .as_ref()
            .map(|packet| packet.closing)
            .or_else(|| {
                terminal_closing.and_then(|closing| {
                    let end = comments
                        .last()
                        .map_or(content_end, |comment| comment.span.end);
                    match comma {
                        Some(comma) if self.diagnostic_line_is_sensitive(comma) => {
                            Some(self.terminal_comma_close_constraint(closing, end, comma))
                        }
                        None => {
                            let constraint = self.terminal_close_constraint(closing, end);
                            // A generated optional comma owns the same terminal exterior
                            // as a real comma on the next pass, even for a covered item.
                            if matches!(trailing_comma, TrailingCommaPolicy::IfBreak(_))
                                && matches!(constraint, LineConstraint::NewLine(_))
                            {
                                Some(LineConstraint::NewLine(1))
                            } else {
                                Some(constraint)
                            }
                        }
                        Some(_) => None,
                    }
                })
            })
            .or(covered_close);
        let trailing_comma = if lint_terminal.is_some_and(|packet| packet.comma.is_some()) {
            TrailingCommaPolicy::Required
        } else if (terminal_packet.is_none() || lint_terminal.is_some())
            && (release_terminal || closing.is_some())
            && !has_more
            && matches!(trailing_comma, TrailingCommaPolicy::IfBreak(_))
            && terminal_close
                .or_else(|| {
                    closing.map(|closing| {
                        let end = comments
                            .last()
                            .map_or(content_end, |comment| comment.span.end);
                        closing.constraint(self, end, span.end)
                    })
                })
                .is_some_and(|constraint| constraint == LineConstraint::SameLine)
        {
            TrailingCommaPolicy::Forbidden
        } else {
            trailing_comma
        };
        // Prepare the next owner's complete packet before either side claims it.
        // Its head is uncovered or retains independent post-comma coverage.
        let mut transition = match following {
            FollowingItem::Node(next)
                if mode == ContentMode::Formatted
                    && suppression.is_none()
                    && !self.diagnostic_line_is_sensitive(item_span.end)
                    && !self.diagnostic_line_is_sensitive(content_end) =>
            {
                comma.and_then(|comma| {
                    self.prepare_source_separator_transition(comments, gap, next, comma)
                })
            }
            _ => None,
        };
        let separator_coverage_released = transition
            .as_ref()
            .is_some_and(|transition| self.diagnostic_line_is_sensitive(transition.comma));
        let constrained = lint_terminal.is_some()
            || source_constrained
                && !separator_coverage_released
                && (terminal_packet.is_some() || !release_terminal || terminal_close.is_none());
        let elision = if matches!(following, FollowingItem::Elision { .. })
            && suppression.is_none()
            && !constrained
        {
            comma.and_then(|comma| self.prepare_elision_boundary(comments, gap, comma))
        } else {
            None
        };
        let preserve_comma = if let Some(packet) = &terminal_packet {
            packet.comma.is_some()
        } else {
            constrained || matches!(following, FollowingItem::Elision { .. }) && elision.is_none()
        };
        // An option that forbids call or parameter commas also owns a covered
        // terminal comma; other diagnostic boundaries retain their source token.
        let protected_comma = comma.filter(|&position| {
            terminal_packet.is_none()
                && constrained
                && self.diagnostic_line_is_sensitive(position)
                && (has_more
                    || !omit_source_terminal_comma
                    || mode != ContentMode::Formatted
                    || suppression.is_some())
        });
        let trailing_limit = if let Some(comma) = terminal_packet_comma {
            comma
        } else if let Some(elision) = &elision {
            elision.comma
        } else if matches!(following, FollowingItem::Elision { .. }) {
            comma.unwrap_or(gap.end)
        } else {
            gap.end
        };
        let ordinary_attachment = mode == ContentMode::Formatted
            && !constrained
            && (!matches!(following, FollowingItem::Elision { .. }) || elision.is_some());
        let separator_spacing = separator_spacing.for_attachment(ordinary_attachment, || {
            suppression.is_some() || self.content_mode(comments) == ContentMode::Verbatim
        });
        if comments.is_empty() && ordinary_attachment {
            let separator = self.format_empty_delimited_separator(
                has_more,
                trailing_comma,
                separator_spacing,
                || comma,
                gap.end,
                writer,
            );
            return Ok(ItemBoundary {
                end: elision.as_ref().map_or(content_end, |elision| {
                    content_end.max(elision.separator + 1)
                }),
                separator,
                following_mode,
                terminal_close,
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
            let (trailing, leading) = self.split_separator_comments(
                comments,
                before_separator,
                content_end,
                following_start,
            );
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
                if comment.span.start >= trailing_limit
                    || following_span.is_some()
                        && self.separator_comment_starts_following(
                            *comment,
                            index,
                            before_separator,
                        )
                {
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
        let optimizer_run = (ordinary_attachment && elision.is_none())
            .then(|| self.prepare_delimited_optimizer_run(comments, tail.as_ref(), comma))
            .flatten();
        let prepared_run = optimizer_run.map(|run| (&comments[..0], run)).or_else(|| {
            if !prepare_run {
                return None;
            }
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
        });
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
        // The real list owner chooses spacing before this packet is claimed.
        // Calls inspect the original argument end; type lists use canonical spacing.
        let pre_packet_empty = separator_spacing.empty_line(|| {
            let before_packet_empty = transition.is_some()
                && ordinary_attachment
                && !canonical_run
                && comments
                    .get(boundary_count)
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
        });
        let required_comma = has_more
            || protected_comma.is_some()
            || matches!(trailing_comma, TrailingCommaPolicy::Required);
        let mut end = boundary_end;
        if (required_comma || terminal_packet_comma.is_some())
            && let Some(comma) = comma
            && (preserve_comma || separator_coverage_released || elision.is_some())
            && comments
                .get(boundary_count)
                .is_none_or(|comment| comment.span.start >= comma)
        {
            end = end.max(comma + 1);
        }
        if let Some(transition) = transition.as_mut() {
            transition.pre_packet_empty = pre_packet_empty;
            let owner_start = comments
                .get(boundary_count)
                .map_or(transition.destination.start, |comment| comment.span.start);
            let bare_gap = separator_coverage_released
                && boundary_count == comments.len()
                && !canonical_run
                && !inline_line
                && !pre_packet_empty
                && boundary_end <= transition.comma
                && !self.next_line_is_empty(boundary_end, transition.comma);
            let layout = if bare_gap {
                LineConstraint::Unconstrained
            } else {
                // A moved comma does not consume the gap after its queued Line.
                let gap_start = if separator_coverage_released && inline_line {
                    boundary_end
                } else {
                    end
                };
                self.source_separator_constraint(gap_start, owner_start, Some(transition))
            };
            transition.following_gap = Some(PreparedSeparatorGap {
                owner_start,
                layout,
            });
        }
        let boundary = self.comments.take(boundary_count);
        let (trailing, before_comma) = if let Some((blocks, _)) = &prepared_run {
            (*blocks, &boundary[..0])
        } else {
            boundary.split_at(trailing_count)
        };
        // A queued line suffix is emitted after the comma. Only a trailing
        // block can move the comma itself to another covered physical line.
        let trailing_comma = if let Some(gap) = terminal_gap
            && matches!(trailing_comma, TrailingCommaPolicy::IfBreak(_))
            && let Some(block) = trailing
                .iter()
                .rfind(|comment| comment.kind == CommentKind::Block)
            && self.missing_comma_lint_line(gap, block.span.end).is_some()
        {
            TrailingCommaPolicy::Forbidden
        } else {
            trailing_comma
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
        // The leading side of a real comma can occupy a separate line even
        // when the comma precedes its first Block on that line. Carry that
        // ownership into fill so its separator cannot flatten the packet.
        let leading = &comments[boundary_count..];
        let own_line = leading.iter().any(|comment| {
            comment.kind == CommentKind::Line || self.layout_line_starts_line(comment.span.start)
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
            Separator::OwnLineComment
        } else {
            Separator::Line
        };
        let suffix_precedes_comma =
            comma.is_none_or(|comma| boundary.last().is_some_and(|last| last.span.end <= comma));
        if required_comma || terminal_packet_comma.is_some() {
            // Source gaps that need a physical line force the group to emit
            // its conditional comma. Flat gaps need no visible punctuation.
            let source_comma = protected_comma.or(terminal_packet_comma);
            if let Some(comma) = source_comma
                && boundary.is_empty()
            {
                self.source_line_constraint(content_end, comma).write(
                    writer,
                    FlatSeparator::Empty,
                    |_| {},
                );
            }
            if !separator_coverage_released
                && let Some(comma) = comma
                && let Some(last) = boundary.last()
                && last.span.end <= comma
            {
                let comma_gap = if terminal_packet_comma.is_some() {
                    self.source_line_constraint(last.span.end, comma)
                } else {
                    self.line_constraint(last.span.end, comma)
                };
                // A constrained source break flushes the suffix before the comma.
                if matches!(comma_gap, LineConstraint::NewLine(_)) {
                    trailing_suffix_pending = false;
                }
                comma_gap.write(writer, FlatSeparator::Empty, |writer| {
                    if before_comma
                        .last()
                        .is_some_and(|comment| comment.kind == CommentKind::Line)
                    {
                        writer.hard_line();
                    }
                });
            }
            if matches!(following, FollowingItem::Elision { .. })
                && trailing_suffix_pending
                && suffix_precedes_comma
            {
                writer.hard_line();
                trailing_suffix_pending = false;
            }
            if required_comma {
                writer.text(",");
                if pre_packet_empty {
                    separator = Separator::EmptyLine;
                }
            } else if let TrailingCommaPolicy::IfBreak(target) = trailing_comma {
                writer.if_break_for(target, ",");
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
            separator = Separator::TrailingLine;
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
                let has_separator = !constrained
                    || required_comma
                    || matches!(trailing_comma, TrailingCommaPolicy::IfBreak(_));
                let gap_start = comma
                    .filter(|&comma| has_separator && comma < first.span.start)
                    .map_or(end, |comma| end.max(comma + 1));
                if constrained {
                    // An omitted comma leaves the preceding emitted comment as
                    // the packet's frontier, including its line termination.
                    if let Some(&previous) =
                        boundary.last().filter(|last| last.span.end == gap_start)
                    {
                        self.comment_gap_after(previous, first.span.start, writer);
                    } else {
                        self.comment_gap(gap_start, first.span.start, writer);
                    }
                } else {
                    writer.hard_line();
                    if self.previous_line_is_empty(gap_start, first.span.start) {
                        writer.hard_line();
                    }
                }
                if constrained {
                    self.format_comment_run(own_line, CommentRunLayout::Source, writer)?;
                } else if own_line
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
            terminal_close,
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
            .all(|&comment| self.comment_roles(comment).is_empty())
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
    /// Runtime items retain their covered source line and punctuation.
    /// A line-scoped marker also owns its adjoining source gap.
    pub(in crate::formatter) fn protect_runtime_item(&self, item: &mut PreparedItem) {
        let left = item.item_span.end;
        let covered_line = left.checked_sub(1).and_then(|end| self.lint_line_at(end));
        if item.item_span.start < left
            && covered_line.is_some_and(|line| line.start <= item.item_span.start)
        {
            item.set_leading_mode(ContentMode::Verbatim);
        }
        let Some(next) = item.following.node() else {
            return;
        };
        let right = next.start;
        if left == 0 || left > right || right as usize >= self.ast.source().len() {
            return;
        }
        let gap = Span::new(left, right);
        // Covered-line spans exclude terminators, so containment also proves
        // that this source gap has no semantic line break.
        let covered = covered_line.is_some_and(|line| right <= line.end);
        let semantic_gap = !covered && self.has_line_directive_in(gap);
        if covered || semantic_gap {
            item.set_leading_mode(ContentMode::Verbatim);
            item.source_following = true;
        } else if self
            .lint_line_at(right)
            .is_some_and(|line| left <= line.start)
        {
            // Keep an uncovered predecessor off the following covered line.
            item.source_following = true;
        }
    }
}
