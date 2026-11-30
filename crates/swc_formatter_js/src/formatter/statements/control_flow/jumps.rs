//! Restricted jump labels and the real owner of a labeled statement's header.

use crate::formatter::comments::CommentRoles;
use swc_next_ecma_ast::{
    BreakStatement, Comment, ContinueStatement, DeclData, Expr, ExprData, GetSpan, LabelIdentifier,
    LabeledStatement, Span, Stmt, StmtData,
};

use super::super::{
    Formatter, PrintedStatement, StatementContent, StatementItem, StatementPunctuation,
};
use super::{ControlledBodyEnd, ControlledBodyRole};
use crate::formatter::LabelChainHead;
use crate::formatter::comments::{CommentBinding, CommentRunLayout};
use crate::formatter::diagnostics::FlatSeparator;
use crate::formatter::expressions::{
    ExpressionContext, ExpressionHeadStep, ExpressionPosition, StringStatement,
};
use crate::formatter::lint_lines::{CommentDirective, LintLineDirective};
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

    pub(in crate::formatter::statements) fn format_labeled_statement(
        &mut self,
        node: LabeledStatement,
        punctuation: StatementPunctuation,
        source_candidate: crate::formatter::statements::ContinuationBoundary,
        controlled: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let span = node.span(self.ast);
        let prepared = self
            .label_chain_head
            .is_some_and(|head| head.contains(span.start));
        if prepared
            || !matches!(
                self.ast.stmt_data(node.body(self.ast)),
                StmtData::LabeledStatement(_)
            )
            || !self.source_has_comment_in_range(span)
        {
            return self.format_labeled_contents(
                node,
                punctuation,
                source_candidate,
                controlled,
                writer,
            );
        }
        let (head, prefix) = self.prepare_label_chain_head(node)?;
        let outer = self.label_chain_head.replace(head);
        let result = (|| {
            let prefix = self.comments.claim_pending(prefix)?;
            if !prefix.is_empty() {
                if controlled
                    || prefix.iter().any(|&comment| {
                        matches!(
                            self.comment_directive(comment),
                            Some(CommentDirective::LintLine(LintLineDirective::SameLine))
                        )
                    })
                {
                    self.format_comment_run(
                        prefix,
                        CommentRunLayout::Leading(head.span.end),
                        writer,
                    )?;
                } else {
                    self.format_comment_run(prefix, CommentRunLayout::Source, writer)?;
                    writer.hard_line();
                }
            }
            self.format_labeled_contents(node, punctuation, source_candidate, controlled, writer)
        })();
        self.label_chain_head = outer;
        result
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

    fn prepare_label_chain_head(
        &self,
        node: LabeledStatement,
    ) -> Result<(LabelChainHead, &'ast [Comment]), FormatError> {
        let ast = self.ast;
        let start = node.span(ast).start;
        if let Some(end) = self.ignored_label_chain_end(node)? {
            return Ok((
                LabelChainHead {
                    span: Span::new(start, end),
                    retain_headers: true,
                },
                &[],
            ));
        }
        let mut current = node;
        let mut prefix_end = start;
        let end = loop {
            let statement = current.body(ast);
            let header = self.prepare_label_source_header(current)?;
            let head = header.span;
            let colon = header.colon;
            let (before, after) = header.split_comments();
            let (expression, declaration) = match ast.stmt_data(statement) {
                StmtData::ExpressionStatement(node) => (Some(node.expression(ast)), false),
                StmtData::Declaration(node) => {
                    (None, matches!(ast.decl_data(node), DeclData::Function(_)))
                }
                _ => (None, false),
            };
            if !self
                .control_flow_comment_binding(before, Span::new(head.start, colon), None, false)?
                .allows_relocation(None)
            {
                break head.end;
            }
            let move_before = self.label_comments_lead_statement(before, colon);
            if !before.is_empty() && !move_before {
                break head.end;
            }
            if move_before {
                prefix_end = before.last().map_or(prefix_end, |comment| comment.span.end);
            }
            if !self
                .control_flow_comment_binding(
                    after,
                    Span::new(colon + 1, head.end),
                    expression,
                    declaration,
                )?
                .allows_relocation(None)
            {
                break head.end;
            }
            if (before.is_empty() || move_before)
                && self.label_comments_lead_statement(after, head.end)
            {
                prefix_end = after.last().map_or(prefix_end, |comment| comment.span.end);
            }
            let StmtData::LabeledStatement(next) = ast.stmt_data(statement) else {
                break head.end;
            };
            current = next;
        };
        Ok((
            LabelChainHead {
                span: Span::new(start, end),
                retain_headers: false,
            },
            self.source_comments_in_range(Span::new(start, prefix_end)),
        ))
    }

    /// Determine whether a label header leads to a source-owned suffix before
    /// any ancestor can lift its own header comments ahead of the chain.
    fn ignored_label_chain_end(
        &self,
        mut node: LabeledStatement,
    ) -> Result<Option<u32>, FormatError> {
        if !self.has_suppression {
            return Ok(None);
        }
        let ast = self.ast;
        loop {
            let body = node.body(ast);
            let head = Span::new(node.label(ast).span(ast).end, body.span(ast).start);
            let comments = self.source_comments_in_range(head);
            if self.content_mode(comments) == ContentMode::Verbatim {
                let colon = self
                    .find_token(head, comments, ":")
                    .ok_or_else(|| self.unsupported("label colon boundary", node))?;
                if matches!(
                    self.labeled_content(comments, colon, head.end),
                    LabeledContent::Verbatim
                        | LabeledContent::Children {
                            body: ContentMode::Verbatim,
                            ..
                        }
                ) {
                    return Ok(Some(head.end));
                }
            }
            let StmtData::LabeledStatement(next) = ast.stmt_data(body) else {
                return Ok(None);
            };
            node = next;
        }
    }

    fn format_labeled_contents(
        &mut self,
        node: LabeledStatement,
        punctuation: StatementPunctuation,
        source_candidate: crate::formatter::statements::ContinuationBoundary,
        controlled: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let ast = self.ast;
        let label = node.label(ast);
        let statement = node.body(ast);
        let header = self.prepare_label_source_header(node)?;
        let head = header.span;
        let colon = header.colon;
        let chain = self
            .label_chain_head
            .filter(|chain| chain.contains(node.span(ast).start));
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
        let mut body = self
            .prepare_controlled_body(
                statement,
                Span::new(node.span(ast).start, colon + 1),
                ControlledBodyEnd::Enclosing(node.span(ast).end),
                ControlledBodyRole::Label,
                body_mode.into(),
            )
            .with_enclosing_boundary(punctuation, source_candidate);
        if chain.is_some_and(|chain| chain.retain_headers) {
            self.format_jump_label(label, label_mode, writer)?;
            self.format_source_gap(Span::new(head.start, colon), writer)?;
            writer.text(":");
            return self.format_controlled_body(body, writer);
        }
        let (before, after) = header.split_comments();
        let (expression, declaration) = match ast.stmt_data(statement) {
            StmtData::ExpressionStatement(node) => (Some(node.expression(ast)), false),
            StmtData::Declaration(node) => {
                (None, matches!(ast.decl_data(node), DeclData::Function(_)))
            }
            _ => (None, false),
        };
        let move_before = self.label_comments_lead_statement(before, colon)
            && self
                .control_flow_comment_binding(before, Span::new(head.start, colon), None, false)?
                .allows_relocation(None);
        // A body packet cannot pass an earlier packet retained in the label header.
        let move_after = (before.is_empty() || move_before)
            && self.label_comments_lead_statement(after, head.end)
            && self
                .control_flow_comment_binding(
                    after,
                    Span::new(colon + 1, head.end),
                    expression,
                    declaration,
                )?
                .allows_relocation(None);
        let before_boundary = self.prepare_comment_boundary(before, head.start, colon);
        // Claim the complete movable prefix once; both owners retain their borrowed views.
        let before = self.comments.pending_suffix(before);
        let after = self.comments.pending_suffix(after);
        if move_after {
            self.comments.claim_pending(header.comments)?;
            body.leading = &[];
        } else if move_before {
            self.comments.claim(before)?;
        }
        if move_before {
            self.format_comment_run(before, CommentRunLayout::Leading(colon), writer)?;
        }
        if move_after && !after.is_empty() {
            if controlled
                || after.iter().any(|&comment| {
                    matches!(
                        self.comment_directive(comment),
                        Some(CommentDirective::LintLine(LintLineDirective::SameLine))
                    )
                })
            {
                self.format_comment_run(after, CommentRunLayout::Leading(head.end), writer)?;
            } else {
                self.format_comment_run(after, CommentRunLayout::Source, writer)?;
                if after
                    .last()
                    .is_some_and(|comment| self.comment_run_ends_line(*comment, head.end))
                {
                    writer.hard_line();
                } else {
                    writer.space();
                }
            }
        }
        self.format_jump_label(label, label_mode, writer)?;
        if !move_before {
            if !move_after {
                self.comments.claim(before)?;
            }
            self.format_comment_run(before, CommentRunLayout::SourceAfter(head.start), writer)?;
            before_boundary
                .gap()
                .write(writer, FlatSeparator::Empty, |_| {});
        }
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

    fn label_comments_lead_statement(&self, comments: &[Comment], end: u32) -> bool {
        let Some(first) = comments.first() else {
            return false;
        };
        self.layout_line_starts_line(first.span.start)
            || comments
                .last()
                .is_some_and(|last| self.comment_run_ends_line(*last, end))
            || comments
                .windows(2)
                .any(|pair| self.line_breaks(pair[0].span.end, pair[1].span.start) != 0)
    }

    pub(in crate::formatter::statements::control_flow) fn control_flow_comment_binding(
        &self,
        comments: &[Comment],
        span: Span,
        expression: Option<Expr>,
        declaration: bool,
    ) -> Result<CommentBinding, FormatError> {
        if self.diagnostic_range_is_sensitive(span)
            || comments.iter().any(|&comment| {
                matches!(
                    self.comment_directive(comment),
                    Some(CommentDirective::LintRange | CommentDirective::Coverage)
                )
            })
        {
            return Ok(CommentBinding::SourceBound);
        }
        let cast = expression
            .is_some_and(|node| self.parenthesis_has_type_cast(node.span(self.ast).start));
        let mut invocation = false;
        let mut function = declaration;
        if self.has_target_annotations
            && let Some(mut expression) = expression
        {
            let mut context =
                ExpressionContext::at(ExpressionPosition::Statement(StringStatement::Bare));
            loop {
                if context.is_verbatim() {
                    return Ok(self.comment_binding(comments, span, None));
                }
                let data = self.ast.expr_data(expression);
                match data {
                    ExprData::CallExpression(_) | ExprData::NewExpression(_) => {
                        invocation = true;
                        break;
                    }
                    ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => {
                        function = true;
                        break;
                    }
                    ExprData::ParenthesizedExpression(node) => {
                        expression = node.expression(self.ast);
                    }
                    ExprData::SequenceExpression(node) => {
                        let Some(first) = node.expressions(self.ast).iter().next() else {
                            break;
                        };
                        expression = self.ast.get_node_in_sub_range(first);
                    }
                    _ => match self.expression_head_step(data, context)? {
                        ExpressionHeadStep::Operand(operand, next) => {
                            expression = operand;
                            context = next;
                        }
                        ExpressionHeadStep::Verbatim(_) => {
                            return Ok(self.comment_binding(comments, span, None));
                        }
                        ExpressionHeadStep::Leaf => break,
                    },
                }
            }
        }
        Ok(
            self.comment_run_binding(comments.iter().copied(), |comment| {
                let roles = self.comment_roles(comment);
                let optimizer = roles.contains(CommentRoles::OPTIMIZER)
                    && ((invocation && self.source(comment.span).contains("__PURE__"))
                        || (function && self.source(comment.span).contains("__NO_SIDE_EFFECTS__")));
                if roles.intersects(
                    CommentRoles::SUPPRESSION
                        | CommentRoles::DIAGNOSTIC
                        | CommentRoles::FILE_DIRECTIVE,
                ) || optimizer
                    || roles.contains(CommentRoles::TYPE_CAST) && cast
                {
                    CommentBinding::SourceBound
                } else {
                    // A colon or statement keyword supplies no expression target.
                    CommentBinding::Unbound
                }
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::formatter::assert_output_after_claims;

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
