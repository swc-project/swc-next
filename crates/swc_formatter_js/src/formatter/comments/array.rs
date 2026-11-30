//! Source runs shared by numeric array qualification and separator placement.

use swc_next_ecma_ast::{Comment, CommentKind, Span};

use super::{
    Formatter, LineAttachment, PreparedLineFact, PreparedTrailingRun, SourceCommentRun,
    is_source_whitespace,
};

/// A real array item resets source protection; commas and whitespace do not.
struct SourceCommentPrefix {
    previous: Comment,
    ordinary: bool,
}

/// One selected array borrows the source facts for its numeric children.
/// A separator can prepare a Line that belongs to a later comment packet.
pub(in crate::formatter) struct ArrayCommentOwner<'ast> {
    remaining: &'ast [Comment],
    first_end: u32,
    last_start: u32,
    run: Option<SourceCommentRun>,
    prefix: Option<SourceCommentPrefix>,
    pending: Option<PreparedLineFact>,
    reference_inline_trailing: bool,
}

impl<'ast> ArrayCommentOwner<'ast> {
    pub(in crate::formatter) fn new(
        comments: &'ast [Comment],
        first_end: u32,
        last_start: u32,
    ) -> Self {
        Self {
            remaining: comments,
            first_end,
            last_start,
            run: None,
            prefix: None,
            pending: None,
            reference_inline_trailing: false,
        }
    }

    fn advance(
        &mut self,
        formatter: &Formatter<'ast, '_>,
        comment: Comment,
    ) -> Option<PreparedLineFact> {
        let fact = formatter.prepare_array_comment(comment, &mut self.run, &mut self.prefix);
        if let Some(fact) = fact {
            let has_preceding = comment.span.start >= self.first_end;
            let has_following = comment.span.end <= self.last_start;
            self.reference_inline_trailing |= !fact.current_starts_line
                && fact.attachment(has_preceding, has_following) == LineAttachment::Trailing;
        }
        fact
    }

    fn prepare(
        &mut self,
        formatter: &Formatter<'ast, '_>,
        comment: Comment,
    ) -> Option<PreparedLineFact> {
        if let Some(fact) = self.pending
            && fact.comment.span == comment.span
        {
            return Some(fact);
        }
        let mut result = None;
        while let Some((&next, rest)) = self.remaining.split_first()
            && next.span.end <= comment.span.end
        {
            self.remaining = rest;
            let fact = self.advance(formatter, next);
            if next.span == comment.span {
                result = fact;
            }
        }
        if let Some(fact) = result {
            debug_assert!(
                self.pending.is_none(),
                "an array's prepared Line must reach its real owner before a later Line",
            );
            self.pending = Some(fact);
        }
        result
    }

    pub(in crate::formatter) fn prepare_trailing_run(
        &mut self,
        formatter: &Formatter<'ast, '_>,
        comments: &'ast [Comment],
        source_end: u32,
        trailing_limit: u32,
        has_following: bool,
    ) -> Option<PreparedTrailingRun<'ast>> {
        formatter.select_delimited_trailing_run(
            comments,
            source_end,
            trailing_limit,
            has_following,
            |comment| {
                let fact = self.prepare(formatter, comment);
                (fact, self.run.as_ref().is_none_or(|run| run.ordinary))
            },
        )
    }

    pub(super) fn consume(
        &mut self,
        formatter: &Formatter<'ast, '_>,
        comment: Comment,
    ) -> Option<PreparedLineFact> {
        let fact = self.prepare(formatter, comment);
        debug_assert!(
            comment.kind != CommentKind::Line || fact.is_some(),
            "an array-owned Line must reach its renderer with its prepared source fact",
        );
        if fact.is_some() {
            self.pending = None;
        }
        fact
    }

    // Raw and nested owners claim comments directly. Stop at their actual
    // cursor so a released tail or a following packet keeps its prepared Line.
    pub(in crate::formatter) fn finish_claimed(&mut self, formatter: &Formatter<'ast, '_>) {
        let end = formatter.comments.claimed_end();
        if self
            .pending
            .is_some_and(|fact| fact.comment.span.end <= end)
        {
            self.pending = None;
        }
        while let Some((&comment, rest)) = self.remaining.split_first()
            && comment.span.end <= end
        {
            self.remaining = rest;
            self.advance(formatter, comment);
        }
    }

    pub(in crate::formatter) fn finish(mut self, formatter: &Formatter<'ast, '_>) -> bool {
        self.finish_claimed(formatter);
        debug_assert!(
            self.pending.is_none() && self.remaining.is_empty(),
            "closing a numeric array claims its complete comment stream"
        );
        !self.reference_inline_trailing
    }
}

impl Formatter<'_, '_> {
    fn prepare_array_comment(
        &self,
        comment: Comment,
        run: &mut Option<SourceCommentRun>,
        prefix: &mut Option<SourceCommentPrefix>,
    ) -> Option<PreparedLineFact> {
        let mut ordinary = self.comment_roles(comment).is_empty();
        if let Some(previous) = prefix
            && self
                .source(Span::new(previous.previous.span.end, comment.span.start))
                .chars()
                .all(|character| is_source_whitespace(character) || character == ',')
        {
            ordinary &= previous.ordinary;
        }
        *prefix = Some(SourceCommentPrefix {
            previous: comment,
            ordinary,
        });
        let mut fact = self.prepare_source_comment(comment, run)?;
        if !ordinary {
            // Source-owned packets retain physical gaps instead of releasing
            // a Line across indentation that the renderer will normalize.
            fact.current_starts_line = self.source_position_starts_line(comment.span.start);
            fact.run_starts_line = self.source_position_starts_line(fact.run_start);
        }
        Some(fact)
    }

    pub(in crate::formatter) fn array_has_inline_line_comments(
        &self,
        comments: &[Comment],
        first_end: u32,
    ) -> bool {
        let mut run = None;
        let mut prefix = None;
        comments.iter().any(|&comment| {
            self.prepare_array_comment(comment, &mut run, &mut prefix)
                .is_some_and(|fact| comment.span.start >= first_end && !fact.current_starts_line)
        })
    }
}
