//! A run is a fact about the input. Its owner is relative to the syntax
//! boundary that supplies the candidates. Neither depends on emission progress.

use swc_next_ecma_ast::{Comment, CommentKind, Span};

use crate::formatter::{
    Formatter,
    source::is_source_horizontal_whitespace,
    suppression::{ContentMode, DelimitedFollowing},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::formatter) enum InputPlacement {
    Leading,
    Trailing,
    Inline,
}

/// Positions in the enclosing grammar, independent of the output line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::formatter) enum CommentOwner {
    Preceding,
    Following,
    Enclosing,
}

impl InputPlacement {
    pub(in crate::formatter) fn owner(
        self,
        has_preceding: bool,
        has_following: bool,
        before_separator: bool,
    ) -> CommentOwner {
        match (has_preceding, has_following) {
            (false, false) => CommentOwner::Enclosing,
            (false, true) => CommentOwner::Following,
            (true, false) => CommentOwner::Preceding,
            (true, true) => match self {
                Self::Trailing => CommentOwner::Preceding,
                Self::Inline if before_separator => CommentOwner::Preceding,
                Self::Leading | Self::Inline => CommentOwner::Following,
            },
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::formatter) struct CommentRun<'a> {
    pub(in crate::formatter) comments: &'a [Comment],
    pub(in crate::formatter) following: u32,
}

impl CommentRun<'_> {
    pub(in crate::formatter) fn last(self) -> Comment {
        self.comments[self.comments.len() - 1]
    }

    pub(in crate::formatter) fn placement(self, formatter: &Formatter<'_, '_>) -> InputPlacement {
        formatter.source_comment_run_position(self.comments[0], self.last(), self.following)
    }

    pub(in crate::formatter) fn followed_by(
        self,
        formatter: &Formatter<'_, '_>,
        token: char,
    ) -> bool {
        formatter
            .source(Span::new(self.last().span.end, self.following))
            .trim_start_matches(is_source_horizontal_whitespace)
            .starts_with(token)
    }
}

/// Owners are relative to the parent currently formatting its children.
/// Project a directive only after the grammar has selected an owner.
#[derive(Clone, Copy)]
pub(in crate::formatter) struct CommentTargets {
    pub(in crate::formatter) preceding: ContentMode,
    pub(in crate::formatter) following: ContentMode,
    pub(in crate::formatter) enclosing: ContentMode,
}

impl CommentTargets {
    fn protect(&mut self, owner: CommentOwner) {
        match owner {
            CommentOwner::Preceding => self.preceding = ContentMode::Verbatim,
            CommentOwner::Following => self.following = ContentMode::Verbatim,
            CommentOwner::Enclosing => self.enclosing = ContentMode::Verbatim,
        }
    }
}

/// Fold runs in source order. Most gaps split into a trailing prefix and
/// a leading suffix. When they overlap, grouping by owner would reorder
/// comments. A second trailing run after a line comment also needs a token.
#[derive(Clone, Copy)]
pub(in crate::formatter) struct GapOwnership {
    pub(in crate::formatter) targets: CommentTargets,
    pub(in crate::formatter) trailing_end: u32,
    pub(in crate::formatter) leading_start: u32,
    // Start of the final trailing run when the two sides interleave.
    pub(in crate::formatter) trailing_restart: u32,
    trailing: TrailingLayout,
}

#[derive(Clone, Copy)]
enum TrailingLayout {
    Inline,
    LineComment,
    Separated,
}

impl GapOwnership {
    pub(in crate::formatter) fn new(span: Span) -> Self {
        Self {
            targets: CommentTargets {
                preceding: ContentMode::Formatted,
                following: ContentMode::Formatted,
                enclosing: ContentMode::Formatted,
            },
            trailing_end: span.start,
            leading_start: span.end,
            trailing_restart: span.end,
            trailing: TrailingLayout::Inline,
        }
    }

    pub(in crate::formatter) fn record(
        &mut self,
        formatter: &Formatter<'_, '_>,
        owner: CommentOwner,
        comments: &[Comment],
    ) {
        let Some(first) = comments.first() else {
            return;
        };
        let last = comments[comments.len() - 1];
        match owner {
            CommentOwner::Preceding => {
                self.trailing_end = last.span.end;
                self.trailing_restart = first.span.start;
                self.trailing =
                    if !matches!(self.trailing, TrailingLayout::Inline) || self.overlaps() {
                        TrailingLayout::Separated
                    } else if last.kind == CommentKind::Line {
                        TrailingLayout::LineComment
                    } else {
                        TrailingLayout::Inline
                    };
            }
            CommentOwner::Following | CommentOwner::Enclosing => {
                self.leading_start = self.leading_start.min(first.span.start);
            }
        }
        if formatter.has_suppression
            && formatter.has_suppression_in(Span::new(first.span.start, last.span.end))
        {
            self.targets.protect(owner);
        }
    }

    pub(in crate::formatter) fn needs_separator(&self) -> bool {
        matches!(self.trailing, TrailingLayout::Separated)
    }

    pub(in crate::formatter) fn overlaps(&self) -> bool {
        self.leading_start < self.trailing_end
    }

    pub(in crate::formatter) fn split<'a>(
        &self,
        comments: &'a [Comment],
    ) -> (&'a [Comment], &'a [Comment]) {
        comments.split_at(comments.partition_point(|c| c.span.end <= self.trailing_end))
    }
}

/// Comma lists and class bodies have different separator tokens. Multiple
/// commas can denote array holes. Each class semicolon separates two runs.
#[derive(Clone, Copy)]
pub(in crate::formatter) enum Separator {
    Comma(Option<u32>),
    Member,
    End,
}

impl Formatter<'_, '_> {
    pub(in crate::formatter) fn delimited_ownership(
        &self,
        target: Span,
        end: u32,
        following: DelimitedFollowing,
    ) -> Option<GapOwnership> {
        let span = Span::new(target.end, end);
        let comments = self.source_comments_in_range(span);
        if comments.is_empty() {
            return None;
        }
        let separator = match following {
            DelimitedFollowing::End => Separator::End,
            DelimitedFollowing::Node => {
                Separator::Comma(self.last_comma_after_comment(comments, end))
            }
        };
        Some(self.separator_ownership(span, comments, separator))
    }

    pub(in crate::formatter) fn separator_ownership(
        &self,
        span: Span,
        comments: &[Comment],
        separator: Separator,
    ) -> GapOwnership {
        let mut gap = GapOwnership::new(span);
        for run in self.comment_runs(comments, span.end) {
            let before = match separator {
                Separator::End => {
                    gap.record(self, CommentOwner::Preceding, run.comments);
                    continue;
                }
                Separator::Member => run.followed_by(self, ';'),
                Separator::Comma(at) => at.is_some_and(|at| run.last().span.end <= at),
            };
            let owner = run.placement(self).owner(true, true, before);
            if owner == CommentOwner::Preceding
                && !before
                && self.has_head_annotations
                && let Some(index) = run.comments.iter().position(|&c| {
                    (c.kind == CommentKind::Block && c.is_annotation(self.ast.source()))
                        || self.is_jsdoc(c) && self.source(c.span).contains('@')
                })
            {
                let (left, right) = run.comments.split_at(index);
                gap.record(self, owner, left);
                gap.record(self, CommentOwner::Following, right);
            } else {
                gap.record(self, owner, run.comments);
            }
        }
        gap
    }

    fn last_comma_after_comment(&self, comments: &[Comment], mut end: u32) -> Option<u32> {
        comments.iter().rev().find_map(|comment| {
            let start = comment.span.end;
            let offset = self.source(Span::new(start, end)).rfind(',');
            end = comment.span.start;
            offset.map(|offset| start + offset as u32)
        })
    }

    /// A separator or source line break ends a run. Never look through the
    /// next comment when checking for punctuation or a line terminator.
    pub(in crate::formatter) fn comment_runs<'a>(
        &'a self,
        comments: &'a [Comment],
        limit: u32,
    ) -> impl Iterator<Item = CommentRun<'a>> + 'a {
        let mut remaining = comments;
        comments
            .chunk_by(|&left, &right| self.source_comment_gap_is_run(left, right))
            .map(move |comments| {
                remaining = &remaining[comments.len()..];
                let following = remaining
                    .first()
                    .map_or(limit, |comment| comment.span.start);
                CommentRun {
                    comments,
                    following,
                }
            })
    }

    pub(in crate::formatter) fn source_comment_run_position(
        &self,
        first: Comment,
        last: Comment,
        following: u32,
    ) -> InputPlacement {
        if self.source_position_starts_line(first.span.start) {
            InputPlacement::Leading
        } else if self.comment_run_ends_line(last, following) {
            InputPlacement::Trailing
        } else {
            InputPlacement::Inline
        }
    }

    pub(in crate::formatter) fn comment_run_ends_line(
        &self,
        last: Comment,
        following: u32,
    ) -> bool {
        last.kind == CommentKind::Line
            || self
                .source(Span::new(last.span.end, following))
                .trim_start_matches(is_source_horizontal_whitespace)
                .starts_with(['\n', '\r', '\u{2028}', '\u{2029}'])
    }
}
