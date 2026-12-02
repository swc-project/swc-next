//! Source lookup sees the whole file. Emission claims a prefix in source order.

use swc_next_ecma_ast::{Comment, Span};

use crate::{FormatError, formatter::Formatter};

pub(in crate::formatter) fn comments_in_range(comments: &[Comment], span: Span) -> &[Comment] {
    let candidates = if comments.first().is_some_and(|c| c.span.start < span.start) {
        &comments[comments.partition_point(|c| c.span.start < span.start)..]
    } else {
        comments
    };
    comment_prefix(candidates, |comment| comment.span.end <= span.end)
}

/// Most punctuation gaps contain at most one comment, even in a heavily commented file.
fn comment_prefix(comments: &[Comment], includes: impl Fn(&Comment) -> bool) -> &[Comment] {
    match comments {
        [] => &[],
        [first, ..] if !includes(first) => &[],
        [_, second, ..] if includes(second) => &comments[..comments.partition_point(includes)],
        _ => &comments[..1],
    }
}

#[derive(Clone)]
pub(in crate::formatter) struct CommentCursor<'ast> {
    remaining: &'ast [Comment],
    claimed_end: u32,
}

impl<'ast> CommentCursor<'ast> {
    /// A prepared boundary becomes claimable after its preceding child is printed.
    pub(in crate::formatter) fn claim(
        &mut self,
        comments: &'ast [Comment],
    ) -> Result<(), FormatError> {
        let Some(first) = comments.first() else {
            return Ok(());
        };
        match self.first() {
            Some(pending) if pending.span == first.span => {
                self.take(comments.len());
                Ok(())
            }
            Some(pending) => Err(FormatError::unsupported(
                "comment placement",
                None,
                pending.span,
            )),
            None => unreachable!("prepared comment boundary must remain unconsumed"),
        }
    }

    /// Prepares a later boundary without consuming comments inside its child.
    pub(in crate::formatter) fn in_range(&self, span: Span) -> &'ast [Comment] {
        if self
            .remaining
            .first()
            .is_none_or(|comment| comment.span.end > span.end)
        {
            return &self.remaining[..0];
        }
        comments_in_range(self.remaining, span)
    }

    pub(in crate::formatter) fn new(comments: &'ast [Comment]) -> Self {
        debug_assert!(
            comments
                .windows(2)
                .all(|pair| pair[0].span.end <= pair[1].span.start),
            "AST comments must remain in source order",
        );
        Self {
            remaining: comments,
            claimed_end: 0,
        }
    }

    pub(in crate::formatter) fn first(&self) -> Option<Comment> {
        self.remaining.first().copied()
    }

    pub(in crate::formatter) fn claimed_end(&self) -> u32 {
        self.claimed_end
    }

    pub(in crate::formatter) fn has_claimed_after(&self, position: u32) -> bool {
        self.claimed_end > position
    }

    /// The still-unclaimed suffix of a packet selected from the full source.
    pub(in crate::formatter) fn pending_suffix(&self, source: &'ast [Comment]) -> &'ast [Comment] {
        if source
            .first()
            .is_none_or(|first| first.span.start >= self.claimed_end)
        {
            return source;
        }
        let claimed = source.partition_point(|comment| comment.span.end <= self.claimed_end);
        &source[claimed..]
    }

    fn pending_from(&self, start: u32) -> Result<&'ast [Comment], FormatError> {
        if let Some(comment) = self.remaining.first()
            && comment.span.start < start
        {
            return Err(FormatError::unsupported(
                "comment placement",
                None,
                comment.span,
            ));
        }
        Ok(self.remaining)
    }

    pub(in crate::formatter) fn first_between(
        &self,
        span: Span,
    ) -> Result<Option<Comment>, FormatError> {
        Ok(self
            .pending_from(span.start)?
            .first()
            .copied()
            .filter(|comment| comment.span.end <= span.end))
    }

    pub(in crate::formatter) fn between(&self, span: Span) -> Result<&'ast [Comment], FormatError> {
        Ok(comment_prefix(self.pending_from(span.start)?, |comment| {
            comment.span.end <= span.end
        }))
    }

    /// Earlier children may already have claimed the beginning of this source-owned packet.
    pub(in crate::formatter) fn claim_pending(
        &mut self,
        source: &'ast [Comment],
    ) -> Result<&'ast [Comment], FormatError> {
        let pending = self.pending_suffix(source);
        self.claim(pending)?;
        Ok(pending)
    }

    pub(in crate::formatter) fn claim_between(
        &mut self,
        span: Span,
    ) -> Result<&'ast [Comment], FormatError> {
        let count = self.between(span)?.len();
        Ok(self.take(count))
    }

    pub(in crate::formatter) fn take(&mut self, count: usize) -> &'ast [Comment] {
        let (claimed, remaining) = self.remaining.split_at(count);
        if let Some(last) = claimed.last() {
            self.claimed_end = last.span.end;
            self.remaining = remaining;
        }
        claimed
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    /// The cursor is a search hint. Both sides of the split belong to the full source.
    fn partition_source_comments(
        &self,
        before: impl Fn(&Comment) -> bool,
    ) -> (&'ast [Comment], &'ast [Comment]) {
        let all = self.ast.comments();
        let (claimed, pending) = all.split_at(all.len() - self.comments.remaining.len());
        let index = if pending.first().is_some_and(&before) {
            claimed.len() + pending.partition_point(before)
        } else if claimed.last().is_some_and(|comment| !before(comment)) {
            claimed.partition_point(before)
        } else {
            return (claimed, pending);
        };
        all.split_at(index)
    }

    /// A comment crossing this position belongs to the first slice.
    pub(in crate::formatter) fn split_source_comments_by_start(
        &self,
        position: u32,
    ) -> (&'ast [Comment], &'ast [Comment]) {
        self.partition_source_comments(|comment| comment.span.start < position)
    }

    /// A comment crossing this position belongs to the second slice.
    pub(in crate::formatter) fn split_source_comments_by_end(
        &self,
        position: u32,
    ) -> (&'ast [Comment], &'ast [Comment]) {
        self.partition_source_comments(|comment| comment.span.end <= position)
    }

    /// Line coverage includes a block comment that starts or ends outside the span.
    pub(in crate::formatter) fn source_comments_overlapping(&self, span: Span) -> &'ast [Comment] {
        if span.start >= span.end {
            return &[];
        }
        let (_, rest) = self.split_source_comments_by_end(span.start);
        comment_prefix(rest, |comment| comment.span.start < span.end)
    }

    pub(in crate::formatter) fn source_has_comment_in_range(&self, span: Span) -> bool {
        if span.start == span.end {
            return false;
        }
        let (_, following) = self.split_source_comments_by_start(span.start);
        following
            .first()
            .is_some_and(|comment| comment.span.end <= span.end)
    }

    /// Resolve source ownership and the ordered suffix still available to print.
    pub(in crate::formatter) fn source_and_pending_comments_in_range(
        &self,
        span: Span,
    ) -> Result<(&'ast [Comment], &'ast [Comment]), FormatError> {
        let pending = self.comments.between(span)?;
        let source = if self.comments.has_claimed_after(span.start) {
            comments_in_range(self.ast.comments(), span)
        } else {
            pending
        };
        Ok((source, pending))
    }

    /// Ownership includes comments already emitted by a child.
    pub(in crate::formatter) fn source_comments_in_range(&self, span: Span) -> &'ast [Comment] {
        if !self.comments.has_claimed_after(span.start) {
            return self.comments.in_range(span);
        }
        comments_in_range(self.ast.comments(), span)
    }
}

#[cfg(test)]
mod tests {
    use super::{Comment, Span};
    use crate::formatter::test_support::with_first_statement;

    #[test]
    fn source_comment_ranges() {
        let source = "/*a*/ run(/*b*/ x /*c*/);";
        with_first_statement(source, |formatter, _| {
            let comments = formatter.ast.comments();
            for claimed in 0..=comments.len() {
                let pending = &comments[claimed..];
                for (i, _) in comments.iter().enumerate() {
                    for end in i..=comments.len() {
                        let packet = &comments[i..end];
                        assert_eq!(
                            formatter.comments.pending_suffix(packet),
                            &comments[claimed.clamp(i, end)..end]
                        );
                    }
                }
                for start in 0..=source.len() as u32 {
                    let at_start = comments.partition_point(|c| c.span.start < start);
                    let at_end = comments.partition_point(|c| c.span.end <= start);
                    assert_eq!(
                        formatter.split_source_comments_by_start(start),
                        comments.split_at(at_start)
                    );
                    assert_eq!(
                        formatter.split_source_comments_by_end(start),
                        comments.split_at(at_end)
                    );
                    for end in start..=source.len() as u32 {
                        let span = Span::new(start, end);
                        let within = |c: &&Comment| start <= c.span.start && c.span.end <= end;
                        let expected_source = comments.iter().filter(within);
                        assert_eq!(
                            formatter.source_has_comment_in_range(span),
                            comments.iter().any(|c| within(&c))
                        );
                        let overlapping = comments
                            .iter()
                            .filter(|c| start < end && c.span.start < end && start < c.span.end);
                        assert!(
                            formatter
                                .source_comments_overlapping(span)
                                .iter()
                                .eq(overlapping)
                        );
                        assert!(
                            formatter
                                .source_comments_in_range(span)
                                .iter()
                                .eq(expected_source.clone())
                        );
                        assert!(
                            formatter
                                .comments
                                .in_range(span)
                                .iter()
                                .eq(pending.iter().filter(within))
                        );
                        if pending.first().is_some_and(|c| c.span.start < start) {
                            assert!(formatter.comments.first_between(span).is_err());
                            assert!(formatter.comments.between(span).is_err());
                            assert!(
                                formatter
                                    .source_and_pending_comments_in_range(span)
                                    .is_err()
                            );
                        } else {
                            let (source_range, pending_range) = formatter
                                .source_and_pending_comments_in_range(span)
                                .unwrap();
                            let expected = pending.iter().filter(within);
                            assert!(source_range.iter().eq(expected_source));
                            assert!(pending_range.iter().eq(expected.clone()));
                            assert!(
                                formatter
                                    .comments
                                    .between(span)
                                    .unwrap()
                                    .iter()
                                    .eq(expected.clone())
                            );
                            assert_eq!(
                                formatter.comments.first_between(span).unwrap(),
                                expected.copied().next()
                            );
                        }
                    }
                }
                if claimed < comments.len() {
                    formatter.comments.take(1);
                }
            }
        });
    }
}
