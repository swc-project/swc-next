//! Ignore targets resolved at their owning syntax boundaries.

use swc_next_ecma_ast::{Comment, CommentKind, Span};

use super::{
    Formatter,
    comments::{GapOwnership, InputPlacement, SourceCommentText},
    line_layout::LineConstraint,
    source::{is_source_horizontal_whitespace, is_source_whitespace},
};
use crate::{FormatError, document::Writer};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ContentMode {
    Formatted,
    Verbatim,
}

#[derive(Clone, Copy)]
pub(super) enum DelimitedFollowing {
    Node,
    End,
}

#[derive(Clone, Copy)]
pub(super) enum ListPredecessor {
    Opening(u32),
    Item(Span),
}

#[derive(Clone, Copy)]
pub(super) struct DelimitedSourceGap {
    pub(super) source: Span,
    pub(super) end: u32,
    pub(super) following: LineConstraint,
    pub(super) leading_line: bool,
    pub(super) contains_line: bool,
    break_parent: bool,
}

#[derive(Clone, Copy)]
pub(super) struct DelimitedSuppression {
    pub(super) preceding: Option<Span>,
    pub(super) following: ContentMode,
}

impl DelimitedSuppression {
    pub(super) fn from_owners(target: Span, owners: GapOwnership) -> Option<Self> {
        let preceding = (owners.targets.preceding == ContentMode::Verbatim).then_some(target);
        let following = owners.targets.following;
        (preceding.is_some() || following == ContentMode::Verbatim).then_some(Self {
            preceding,
            following,
        })
    }

    pub(super) fn item_mode(item: Span, leading: ContentMode, tail: Option<Self>) -> ContentMode {
        if tail.is_some_and(|source| source.preceding == Some(item)) {
            ContentMode::Verbatim
        } else {
            leading
        }
    }
}

/// Source-run placement is intrinsic; the consumer decides whether it supplies
/// the terminal boundary needed by an own-line trailing suppression.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TrailingSuppression {
    Inline,
    Terminal,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn has_suppression_in(&self, span: Span) -> bool {
        let first = self
            .suppressions
            .partition_point(|marker| marker.start < span.start);
        self.suppressions
            .get(first)
            .is_some_and(|marker| marker.end <= span.end)
    }

    #[inline]
    pub(super) fn suppression_position(
        &self,
        comments: &[Comment],
        following_start: u32,
    ) -> Option<InputPlacement> {
        if !self.has_suppression {
            return None;
        }
        self.suppressed_comment_runs(comments, following_start)
            .next()
            .map(|(_, position)| position)
    }

    pub(super) fn suppression_positions<'a>(
        &'a self,
        comments: &'a [Comment],
        following_start: u32,
    ) -> impl Iterator<Item = InputPlacement> + 'a {
        self.suppressed_comment_runs(comments, following_start)
            .map(|(_, position)| position)
    }

    /// Filter complete source runs only after their physical boundaries are known.
    pub(super) fn suppressed_comment_runs<'a>(
        &'a self,
        comments: &'a [Comment],
        following_start: u32,
    ) -> impl Iterator<Item = (&'a [Comment], InputPlacement)> + 'a {
        let comments = if self.has_suppression { comments } else { &[] };
        self.comment_runs(comments, following_start)
            .filter(|run| self.content_mode(run.comments) == ContentMode::Verbatim)
            .map(|run| (run.comments, run.placement(self)))
    }

    pub(super) fn content_mode(&self, comments: &[Comment]) -> ContentMode {
        if self.has_suppression
            && comments
                .iter()
                .any(|&comment| self.has_suppression_in(comment.span))
        {
            ContentMode::Verbatim
        } else {
            ContentMode::Formatted
        }
    }

    /// Whether this source gap selects verbatim content, even after its comments were printed.
    pub(super) fn source_content_mode(&self, gap: Span) -> ContentMode {
        if self.has_suppression && self.has_suppression_in(gap) {
            ContentMode::Verbatim
        } else {
            ContentMode::Formatted
        }
    }

    pub(super) fn delimited_suppression(
        &self,
        target: Span,
        end: u32,
        following: DelimitedFollowing,
    ) -> Option<DelimitedSuppression> {
        if !self.has_suppression || !self.has_suppression_in(Span::new(target.end, end)) {
            return None;
        }
        self.delimited_ownership(target, end, following)
            .and_then(|owners| DelimitedSuppression::from_owners(target, owners))
    }

    pub(super) fn list_item_mode(
        &self,
        item: Span,
        previous: ListPredecessor,
        next: Option<Span>,
        list_end: u32,
    ) -> ContentMode {
        if !self.has_suppression {
            return ContentMode::Formatted;
        }
        let leading = match previous {
            ListPredecessor::Opening(start) => {
                self.source_content_mode(Span::new(start, item.start))
            }
            ListPredecessor::Item(node) => self
                .delimited_suppression(node, item.start, DelimitedFollowing::Node)
                .map_or(ContentMode::Formatted, |source| source.following),
        };
        let (end, following) = next.map_or((list_end, DelimitedFollowing::End), |node| {
            (node.start, DelimitedFollowing::Node)
        });
        DelimitedSuppression::item_mode(
            item,
            leading,
            self.delimited_suppression(item, end, following),
        )
    }

    /// Preserve an effective trailing ignore's complete delimiter relationship.
    /// Node and slot ownership are resolved before this claims the borrowed run.
    pub(super) fn prepare_delimited_source_gap(
        &self,
        gap: Span,
        following: DelimitedFollowing,
    ) -> DelimitedSourceGap {
        // A line comment owns its trailing whitespace. Only trim the source
        // after the final comment, where a separator may still follow it.
        let last = self.source_comments_in_range(gap).last();
        let suffix = last.map_or(gap.start, |comment| comment.span.end);
        let remainder = self
            .source(Span::new(suffix, gap.end))
            .trim_end_matches(is_source_whitespace);
        let source_end = suffix + remainder.len() as u32;
        let last = last.filter(|_| remainder.is_empty());

        // The first line break decides both constraints. A final line
        // comment cannot contain one, so its body need not be scanned.
        let line_comment = last.filter(|comment| comment.kind == CommentKind::Line);
        let limit = line_comment.map_or(source_end, |comment| comment.span.start);
        let mut leading = true;
        let mut leading_line = false;
        let mut contains_line = false;
        for character in self.source(Span::new(gap.start, limit)).chars() {
            if matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                leading_line = leading;
                contains_line = true;
                break;
            }
            leading &= is_source_whitespace(character);
        }
        let constraint = match following {
            DelimitedFollowing::Node if last.is_some() => {
                self.source_line_constraint(source_end, gap.end)
            }
            DelimitedFollowing::Node => LineConstraint::Unconstrained,
            DelimitedFollowing::End => LineConstraint::Unconstrained,
        };
        DelimitedSourceGap {
            source: Span::new(gap.start, source_end),
            end: source_end,
            following: constraint,
            leading_line,
            contains_line,
            break_parent: matches!(following, DelimitedFollowing::End) && line_comment.is_some(),
        }
    }

    pub(super) fn format_prepared_delimited_source_gap(
        &mut self,
        gap: DelimitedSourceGap,
        writer: &mut Writer<'ast>,
    ) -> Result<DelimitedSourceGap, FormatError> {
        self.format_prepared_delimited_source_gap_with_comments(
            gap,
            SourceCommentText::ReindentOwnLine,
            writer,
        )
    }

    pub(super) fn format_prepared_delimited_source_gap_with_comments(
        &mut self,
        gap: DelimitedSourceGap,
        policy: SourceCommentText,
        writer: &mut Writer<'ast>,
    ) -> Result<DelimitedSourceGap, FormatError> {
        if gap.break_parent {
            writer.break_parent();
        }
        self.format_indented_source_gap(gap.source, policy, writer)?;
        Ok(gap)
    }

    pub(super) fn format_delimited_source_gap(
        &mut self,
        gap: Span,
        following: DelimitedFollowing,
        writer: &mut Writer<'ast>,
    ) -> Result<DelimitedSourceGap, FormatError> {
        let gap = self.prepare_delimited_source_gap(gap, following);
        self.format_prepared_delimited_source_gap(gap, writer)
    }

    pub(super) fn start_source_gap_on_new_line(
        &self,
        gap: &mut DelimitedSourceGap,
        writer: &mut Writer<'ast>,
    ) {
        let source = self.source(gap.source);
        gap.source.start = gap.source.end
            - source
                .trim_start_matches(is_source_horizontal_whitespace)
                .len() as u32;
        writer.hard_line();
    }

    pub(super) fn trailing_content_mode(&self, span: Span, terminal: bool) -> ContentMode {
        if self.has_suppression
            && self
                .trailing_suppression_from_comments(
                    span,
                    self.source_comments_in_range(span),
                    terminal,
                )
                .is_some()
        {
            ContentMode::Verbatim
        } else {
            ContentMode::Formatted
        }
    }

    pub(super) fn trailing_suppression_from_comments(
        &self,
        span: Span,
        comments: &[Comment],
        terminal: bool,
    ) -> Option<TrailingSuppression> {
        if !self.has_suppression {
            return None;
        }
        let mut previous = span.start;
        let mut position = TrailingSuppression::Inline;
        for comment in comments {
            let gap = self.source(Span::new(previous, comment.span.start));
            if !gap.chars().all(is_source_whitespace) {
                break;
            }
            if position == TrailingSuppression::Inline
                && self.source_line_breaks(previous, comment.span.start) != 0
            {
                if !terminal {
                    break;
                }
                position = TrailingSuppression::Terminal;
            }
            if self.has_suppression_in(comment.span) {
                return Some(position);
            }
            previous = comment.span.end;
        }
        None
    }

    /// Copy a source span whose comments can already belong to an enclosing boundary.
    pub(super) fn format_remaining_verbatim(
        &mut self,
        span: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_verbatim_with_comments(span, self.source_comments_in_range(span), writer)
    }

    /// Copy the selected syntax and trivia while leaving previously emitted comments with their owner.
    pub(super) fn format_verbatim_with_comments(
        &mut self,
        span: Span,
        comments: &'ast [Comment],
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.preserve_range_in(span);
        let pending = self.comments.claim_between(span)?;
        let mut start = span.start;
        for comment in &comments[..comments.len() - pending.len()] {
            self.write_verbatim_source(Span::new(start, comment.span.start), writer);
            start = comment.span.end;
        }
        self.write_verbatim_source(Span::new(start, span.end), writer);
        Ok(())
    }

    pub(super) fn format_verbatim(
        &mut self,
        span: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.preserve_range_in(span);
        self.comments.claim_between(span)?;
        self.write_verbatim_source(span, writer);
        Ok(())
    }

    fn write_verbatim_source(&self, span: Span, writer: &mut Writer<'ast>) {
        if self.ast.is_jsx() {
            self.write_verbatim_jsx_source(span, writer);
        } else {
            writer.literal_text(self.source(span));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ContentMode, DelimitedFollowing, Formatter, Span};
    use crate::formatter::test_support::with_first_statement;

    #[test]
    fn delimited_ignore_targets() {
        let source = "call(first /* prettier-ignore */,\n/* prettier-ignore */ second);";
        with_first_statement(source, |formatter, _| {
            let start = source.find("first").unwrap() as u32;
            let target = Span::new(start, start + 5);
            let end = source.find("second").unwrap() as u32;
            let check = |f: &Formatter<'_, '_>| {
                let relation = f
                    .delimited_suppression(target, end, DelimitedFollowing::Node)
                    .unwrap();
                assert_eq!(relation.preceding, Some(target));
                assert!(relation.following == ContentMode::Verbatim);
            };

            check(formatter);
            formatter.comments.claim(formatter.ast.comments()).unwrap();
            check(formatter);
        });
    }
}
