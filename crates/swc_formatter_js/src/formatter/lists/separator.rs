//! A source comma can have different comment owners on either side, including an array hole.

use super::{
    DelimitedClose, ElisionLayout, FollowingItem, ItemBoundary, ListLayout, PreparedItem,
    RuntimeItemProtection, Separator, SeparatorSpacing, TrailingCommaPolicy,
};
use crate::formatter::Formatter;
use crate::formatter::comments::{
    ArrayCommentOwner, CommentRunLayout, ExpressionTail, PreparedSeparatorGap, PreparedTrailingRun,
    SourceSeparatorTransition,
};
use crate::formatter::diagnostics::{TerminalCloseBoundary, TerminalPacketClose};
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
    pub(in crate::formatter) fn finish_array_item(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        closing: Option<TerminalCloseBoundary>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        self.finish_delimited_item_with_boundary(item, tail, array_comments, None, closing, writer)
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
        self.finish_delimited_item_with_boundary(item, tail, None, None, None, writer)
    }

    /// A line comment before a declarator's real comma ends before punctuation.
    pub(in crate::formatter) fn finish_declarator_item(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        if let FollowingItem::Node(next) = item.following
            && item.source_following_mode.is_none()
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

    pub(in crate::formatter) fn finish_delimited_item_with_closing(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        closing: DelimitedClose,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        self.finish_delimited_item_with_boundary(
            item,
            tail,
            None,
            Some(closing),
            closing.terminal(),
            writer,
        )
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

    #[cold]
    fn runtime_terminal_line(&self, item: &PreparedItem) -> Option<Span> {
        if !matches!(item.following, FollowingItem::End) || item.mode != ContentMode::Formatted {
            return None;
        }
        self.lint_line_at(item.item_span.end.checked_sub(1)?)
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
            terminal_close: None,
            elisions: match item.following {
                FollowingItem::Elision { holes, .. } => ElisionLayout::Source(holes),
                _ => ElisionLayout::Formatted,
            },
        })
    }

    fn finish_delimited_item_with_boundary(
        &mut self,
        item: PreparedItem,
        tail: Option<ExpressionTail<'ast>>,
        mut array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        closing: Option<DelimitedClose>,
        terminal_closing: Option<TerminalCloseBoundary>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        if let Some(mode) = item.source_following_mode
            && let Some(next) = item.following.node()
        {
            return self.finish_source_following_gap(&item, next, mode, tail, writer);
        }
        let PreparedItem {
            item_span,
            following,
            span,
            mode,
            trailing_comma,
            omit_source_terminal_comma,
            suppression,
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
        let enclosing_close = if !has_more
            && !source_constrained
            && !matches!(closing, Some(DelimitedClose::Fixed(_)))
            && self.has_lint_line_directives()
        {
            self.enclosing_lint_close(
                span,
                comments
                    .last()
                    .map_or(content_end, |comment| comment.span.end),
            )
            // A plain list can break after its opener. Only a directive
            // targeting the closer itself should constrain that edge.
            .filter(|constraint| {
                !matches!(closing, Some(DelimitedClose::Source))
                    || *constraint != LineConstraint::SameLine
            })
        } else {
            None
        };
        if comments.is_empty()
            && mode == ContentMode::Formatted
            && !source_constrained
            && !matches!(following, FollowingItem::Elision { .. })
        {
            // A fixed same-line close leaves no place for a break-only trailing comma.
            let trailing_comma = match (
                enclosing_close.map(DelimitedClose::Fixed).or(closing),
                trailing_comma,
            ) {
                (
                    Some(DelimitedClose::Fixed(LineConstraint::SameLine)),
                    TrailingCommaPolicy::IfBreak(_),
                ) => TrailingCommaPolicy::Forbidden,
                _ => trailing_comma,
            };
            let separator = Self::format_empty_delimited_separator(
                has_more,
                trailing_comma,
                separator_spacing,
                suppression.is_some(),
                || {
                    self.find_comma(gap, comments)
                        .is_some_and(|comma| self.next_line_is_empty(comma + 1, gap.end))
                },
                writer,
            );
            return Ok(ItemBoundary {
                end: content_end,
                separator,
                following_mode,
                elisions: ElisionLayout::Formatted,
                transition: None,
                terminal_close: enclosing_close,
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
        let terminal_packet = if let (true, Some(boundary), Some(last)) =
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
        } else if !has_more
            && !comments.is_empty()
            && !source_constrained
            && matches!(trailing_comma, TrailingCommaPolicy::IfBreak(_))
            && self.has_lint_line_directives()
            && let Some(comma) =
                comma.filter(|&comma| self.lint_attaches_to_detached_comma(item_span.end, comma))
        {
            // The comma starts or ends the directive's line. A fixed enclosing
            // frame measures its closing gap from the last printed token or comment.
            let closing = if matches!(closing, Some(DelimitedClose::Fixed(_))) {
                let end = comments
                    .last()
                    .map_or(comma + 1, |last| last.span.end.max(comma + 1));
                self.source_line_constraint(end, gap.end)
            } else {
                enclosing_close.unwrap_or(LineConstraint::Unconstrained)
            };
            Some(TerminalPacket {
                closing,
                comma: Some(comma),
            })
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
            .or(enclosing_close);
        let trailing_comma = if terminal_packet.is_none()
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
        let constrained = terminal_packet.is_some()
            || source_constrained
                && !separator_coverage_released
                && (!release_terminal || terminal_close.is_none());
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
    pub(in crate::formatter) fn protect_runtime_item(
        &self,
        item: &mut PreparedItem,
        protection: RuntimeItemProtection,
    ) -> Option<Span> {
        let left = item.item_span.end;
        let covered_line = left.checked_sub(1).and_then(|end| self.lint_line_at(end));
        if protection != RuntimeItemProtection::Separator
            && item.item_span.start < left
            && covered_line.is_some_and(|line| line.start <= item.item_span.start)
        {
            item.set_leading_mode(ContentMode::Verbatim);
        }
        let Some(next) = item.following.node() else {
            return covered_line.filter(|_| {
                matches!(item.following, FollowingItem::End) && item.mode == ContentMode::Formatted
            });
        };
        let right = next.start;
        if left == 0 || left > right || right as usize >= self.ast.source().len() {
            return None;
        }
        let gap = Span::new(left, right);
        // Covered-line spans exclude terminators, so containment also proves
        // that this source gap has no semantic line break.
        let covered = covered_line.is_some_and(|line| right <= line.end);
        if covered || self.has_line_directive_in(gap) {
            if protection == RuntimeItemProtection::AdjacentOperands {
                item.set_leading_mode(ContentMode::Verbatim);
            }
        } else if !self
            .lint_line_at(right)
            .is_some_and(|line| left <= line.start)
        {
            return None;
        }
        match protection {
            RuntimeItemProtection::AdjacentOperands => {
                item.source_following_mode = Some(ContentMode::Verbatim)
            }
            // The argument list owns the separator. Each value retains its
            // own content mode, including an ignore bound on either side.
            RuntimeItemProtection::ContainedOperand | RuntimeItemProtection::Separator => {
                item.retain_coverage_gap()
            }
        }
        None
    }
}
