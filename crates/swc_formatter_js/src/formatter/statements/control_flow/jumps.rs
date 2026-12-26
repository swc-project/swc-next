//! Restricted jump labels and the real owner of a labeled statement's header.

use swc_next_ecma_ast::{
    BreakStatement, Comment, ContinueStatement, GetSpan, LabelIdentifier, LabeledStatement, Span,
    Stmt,
};

use super::super::{
    Formatter, PrintedStatement, StatementContent, StatementItem, StatementPunctuation,
};
use super::{ControlledBodyEnd, ControlledBodyRole};
use crate::formatter::comments::CommentRunLayout;
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::{FormatError, document::Writer};

#[derive(Clone, Copy)]
pub(in crate::formatter::statements) enum JumpStatement {
    Break(BreakStatement),
    Continue(ContinueStatement),
}

enum LabeledContent {
    Verbatim,
    Children {
        label: ContentMode,
        body: ContentMode,
    },
}

struct LabelSourceHeader<'ast> {
    span: Span,
    colon: u32,
    comments: &'ast [Comment],
}

impl<'ast> LabelSourceHeader<'ast> {
    fn split_comments(&self) -> (&'ast [Comment], &'ast [Comment]) {
        let split = self
            .comments
            .partition_point(|comment| comment.span.end <= self.colon);
        self.comments.split_at(split)
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter::statements) fn format_jump_statement(
        &mut self,
        jump: JumpStatement,
        punctuation: StatementPunctuation,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let ast = self.ast;
        let (keyword, label, span) = match jump {
            JumpStatement::Break(node) => ("break", node.label(ast), node.span(ast)),
            JumpStatement::Continue(node) => ("continue", node.label(ast), node.span(ast)),
        };
        let keyword_end = span.start + keyword.len() as u32;
        let content_end = label.map_or(keyword_end, |label| label.span(ast).end);
        if self.trailing_content_mode(Span::new(content_end, span.end), true)
            == ContentMode::Verbatim
        {
            return self.format_verbatim_statement(
                span,
                StatementContent::Semicolon(content_end).into(),
                punctuation,
                writer,
            );
        }
        let mode = if self.has_suppression {
            label.map_or(ContentMode::Formatted, |label| {
                self.source_content_mode(Span::new(keyword_end, label.span(ast).start))
            })
        } else {
            ContentMode::Formatted
        };
        writer.text(keyword);
        if let Some(label) = label {
            self.format_source_token_gap(keyword_end, label.span(ast).start, true, writer)?;
            self.format_jump_label(label, mode, writer)?;
        }
        self.finish_statement(content_end, None, punctuation, writer)
    }

    fn format_jump_label(
        &mut self,
        label: LabelIdentifier,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if mode == ContentMode::Verbatim {
            self.format_verbatim(label.span(self.ast), writer)
        } else {
            writer.text(self.ast.get_utf8(label.name(self.ast)));
            Ok(())
        }
    }

    fn prepare_label_source_header(
        &self,
        node: LabeledStatement,
    ) -> Result<LabelSourceHeader<'ast>, FormatError> {
        let ast = self.ast;
        let span = Span::new(
            node.label(ast).span(ast).end,
            node.body(ast).span(ast).start,
        );
        let comments = self.source_comments_in_range(span);
        let colon = self
            .find_token(span, comments, ":")
            .ok_or_else(|| self.unsupported("label colon boundary", node))?;
        Ok(LabelSourceHeader {
            span,
            colon,
            comments,
        })
    }

    pub(in crate::formatter::statements) fn format_labeled_statement(
        &mut self,
        node: LabeledStatement,
        punctuation: StatementPunctuation,
        source_candidate: crate::formatter::statements::ContinuationBoundary,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let ast = self.ast;
        let label = node.label(ast);
        let statement = node.body(ast);
        let header = self.prepare_label_source_header(node)?;
        let head = header.span;
        let colon = header.colon;
        let LabeledContent::Children {
            label: label_mode,
            body: body_mode,
        } = self.labeled_content(header.comments, colon, head.end)
        else {
            let span = node.span(ast);
            let content = self.statement_content(StatementItem::Statement(statement));
            let source_fence = Some((
                StatementItem::Statement(Stmt::LabeledStatement(node)),
                source_candidate,
            ));
            return self.format_verbatim_statement_with_source_fence(
                span,
                content.into(),
                punctuation,
                source_fence,
                writer,
            );
        };
        let body = self
            .prepare_controlled_body(
                statement,
                Span::new(node.span(ast).start, colon + 1),
                ControlledBodyEnd::Enclosing(node.span(ast).end),
                ControlledBodyRole::Label,
                body_mode.into(),
            )
            .with_enclosing_boundary(punctuation, source_candidate);
        // The label owns the gap before the colon. Comments after it belong
        // to the controlled body, including another labeled statement.
        self.format_jump_label(label, label_mode, writer)?;
        let (before, _) = header.split_comments();
        let boundary = self.prepare_comment_boundary(before, head.start, colon);
        let pending = self.comments.claim_pending(before)?;
        self.format_comment_run(pending, CommentRunLayout::SourceAfter(head.start), writer)?;
        boundary
            .line_constraint()
            .write(writer, FlatSeparator::Empty, |_| {});
        writer.text(":");
        self.format_controlled_body(body, writer)
    }

    fn labeled_content(&self, comments: &[Comment], colon: u32, end: u32) -> LabeledContent {
        let mut label = ContentMode::Formatted;
        let mut body = ContentMode::Formatted;
        if self.has_suppression {
            for (run, position) in self.suppressed_comment_runs(comments, end) {
                if !matches!(position, SuppressionPosition::Inline) {
                    return LabeledContent::Verbatim;
                }
                if run.last().is_some_and(|comment| comment.span.end <= colon) {
                    label = ContentMode::Verbatim;
                } else {
                    body = ContentMode::Verbatim;
                }
            }
        }
        LabeledContent::Children { label, body }
    }
}

#[cfg(test)]
mod tests {
    use crate::formatter::test_support::assert_output_after_claims;

    #[test]
    fn label_header_comments() {
        assert_output_after_claims(
            "outer /* : */ : inner: /* prettier-ignore */ read(  item  );",
            "read(  item  )",
        );
        assert_output_after_claims(
            "outer: /* first */\n inner /* : */ : break outer;",
            "break outer;",
        );
        assert_output_after_claims(
            r"outer: \u0069nner /* prettier-ignore */ : read(item);",
            r"\u0069nner",
        );
    }
}
