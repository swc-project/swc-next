//! Case heads, statement sequences, and source packets between real case owners.

use super::super::ConditionLayout;
use super::{CompoundBlock, CompoundGap, Formatter, GapLayout};
use crate::formatter::comments::{CommentRunLayout, NodeHead, PreparedCommentAdjacency};
use crate::formatter::expressions::ControlCondition;
use crate::formatter::expressions::{
    ExpressionContext, ExpressionPosition, StringStatement, TailOwner,
};
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::statements::{
    CaseIncoming, EmptyBlock, IncomingStatement, StatementBodyLeading, StatementBoundary,
    StatementItem, StatementItems, StatementSequenceKind,
};
use crate::formatter::suppression::{ContentMode, DelimitedFollowing, SuppressionPosition};
use crate::{FormatError, document::Writer};
use swc_next_ecma_ast::{
    Comment, CommentKind, Expr, GetSpan, Span, Stmt, StmtData, SwitchCase, SwitchStatement,
};

struct PreparedCase<'ast> {
    node: SwitchCase,
    mode: ContentMode,
    test: Option<Expr>,
    test_mode: ContentMode,
    colon: u32,
    leading: CompoundGap<'ast>,
    body_head: CompoundGap<'ast>,
    incoming: Option<CaseIncoming>,
    trailing: CompoundGap<'ast>,
    following_mode: ContentMode,
    has_following: bool,
    first: Option<Stmt>,
    adjacent_block: bool,
    colon_comments: &'ast [Comment],
    body_leading: StatementBodyLeading<'ast>,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter::statements) fn format_switch_statement(
        &mut self,
        node: SwitchStatement,
        writer: &mut Writer<'ast>,
    ) -> Result<StatementBoundary, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let mut cases = node
            .cases(ast)
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .peekable();
        let first = cases.peek().copied();
        let discriminant = node.discriminant(ast);
        let disc_span = discriminant.span(ast);
        let limit = Span::new(
            disc_span.end,
            first.map_or(span.end - 1, |node| node.span(ast).start),
        );
        let Some(opening) = self.find_source_token(limit, "{") else {
            return Err(FormatError::unsupported(
                "switch body opening boundary",
                None,
                limit,
            ));
        };
        let body = Span::new(opening + 1, span.end - 1);
        let first_gap = self.compound_gap(Span::new(
            body.start,
            first.map_or(body.end, |node| node.span(ast).start),
        ));
        if first.is_none() && first_gap.has_suppression() {
            self.format_verbatim(span, writer)?;
            return Ok(StatementBoundary::SourceEnd {
                end: span.end,
                has_terminator: false,
            });
        }

        let keyword_end = span.start + 6;
        let mut condition = self.prepare_condition(discriminant, keyword_end, opening)?;
        condition.position = ExpressionPosition::ControlCondition(ControlCondition::Discriminant);
        if let Some(value) = self.released_condition_suppression(&condition) {
            // An inline marker can become a direct discriminant head without
            // changing its owner. A multiline packet needs its operand frame.
            if self.source_line_breaks(disc_span.start, value.start) == 0
                && self.source_line_breaks(value.end, disc_span.end) == 0
            {
                condition.layout = ConditionLayout::Inline;
            } else {
                condition.position =
                    ExpressionPosition::ControlCondition(ControlCondition::ProtectedOperand);
            }
        }
        let leading = self.compound_gap(Span::new(keyword_end, disc_span.start));
        let condition_tail = self.compound_gap(Span::new(disc_span.end, opening));
        let mut first_mode = ContentMode::Formatted;
        condition.mode = self.content_mode(leading.comments);
        if condition_tail.has_suppression() {
            for position in self.suppression_positions(
                condition_tail.comments,
                first.map_or(opening, |node| node.span(ast).start),
            ) {
                match position {
                    SuppressionPosition::OwnLine if first.is_some() => {
                        first_mode = ContentMode::Verbatim
                    }
                    _ => condition.mode = ContentMode::Verbatim,
                }
            }
        }
        if first_gap.has_suppression() {
            for position in self.suppression_positions(first_gap.comments, first_gap.span.end) {
                match position {
                    SuppressionPosition::EndOfLine => condition.mode = ContentMode::Verbatim,
                    SuppressionPosition::Inline | SuppressionPosition::OwnLine => {
                        first_mode = ContentMode::Verbatim
                    }
                }
            }
        }
        let source_header = leading.has_suppression() || condition_tail.has_suppression();
        let first_gap_relocatable = !first_gap.has_suppression()
            && self
                .comment_binding(first_gap.comments, None)
                .allows_relocation(None);
        let closing = condition.closing;
        let after = CompoundGap {
            span: Span::new(closing + 1, opening),
            comments: &condition_tail.comments[condition_tail
                .comments
                .partition_point(|comment| comment.span.end <= closing)..],
            layout: GapLayout::Formatted,
        };
        let case_leading = first_gap
            .comments
            .last()
            .copied()
            .filter(|_| first_gap_relocatable);
        writer.group(false, |writer| {
            writer.text("switch");
            if source_header {
                let gap = self.format_delimited_source_gap(
                    leading.span,
                    DelimitedFollowing::Node,
                    writer,
                )?;
                let flat = if leading
                    .comments
                    .last()
                    .is_some_and(|comment| comment.span.end == gap.end)
                {
                    FlatSeparator::Space
                } else {
                    FlatSeparator::Empty
                };
                gap.following.write(writer, flat, Writer::soft_line);
                let tail = self.format_expression_with_leading_comments(
                    discriminant,
                    NodeHead {
                        comments: &[],
                        content_start: disc_span.start,
                        layout: CommentRunLayout::Source,
                        gap_end: None,
                    },
                    ExpressionContext::at(condition.position)
                        .with_content_mode(condition.mode)
                        .with_tail_owner(TailOwner::ParentOperation),
                    writer,
                )?;
                self.format_expression_tail(tail, writer)?;
                self.format_compound_gap(
                    CompoundGap {
                        layout: GapLayout::Source,
                        ..condition_tail
                    },
                    FlatSeparator::Space,
                    Writer::space,
                    writer,
                )?;
            } else {
                self.format_condition(condition, writer)?;
                self.format_compound_gap(after, FlatSeparator::Space, Writer::space, writer)?;
            }
            writer.text("{");
            Ok::<_, FormatError>(())
        })?;
        if first.is_none() && !first_gap_relocatable {
            self.format_compound_gap(first_gap, FlatSeparator::Empty, Writer::hard_line, writer)?;
        } else if first.is_none() {
            if !first_gap.comments.is_empty() {
                writer.indent(|writer| {
                    writer.hard_line();
                    let pending = self.comments.claim_pending(first_gap.comments)?;
                    self.format_comment_run(pending, CommentRunLayout::Lines, writer)
                })?;
            }
            writer.hard_line();
        } else {
            writer.indent(|writer| {
                if let Some(last) = case_leading {
                    writer.hard_line();
                    let pending = self.comments.claim_pending(first_gap.comments)?;
                    self.format_comment_run(pending, CommentRunLayout::Source, writer)?;
                    self.comment_gap_after(last, first_gap.span.end, writer);
                } else {
                    self.format_compound_gap(
                        first_gap,
                        FlatSeparator::Space,
                        Writer::hard_line,
                        writer,
                    )?;
                }
                let mut pending = cases
                    .next()
                    .map(|node| self.prepare_case(node, cases.peek().copied(), body.end))
                    .transpose()?;
                if let Some(first) = pending.as_mut()
                    && first_mode == ContentMode::Verbatim
                {
                    first.mode = first_mode;
                }
                while let Some(current) = pending {
                    pending = cases
                        .next()
                        .map(|node| self.prepare_case(node, cases.peek().copied(), body.end))
                        .transpose()?;
                    if let Some(next) = pending.as_mut()
                        && current.following_mode == ContentMode::Verbatim
                    {
                        next.mode = ContentMode::Verbatim;
                    }
                    let trailing = current.trailing;
                    let adjacency = if current.mode == ContentMode::Verbatim {
                        self.format_verbatim(current.node.span(ast), writer)?;
                        PreparedCommentAdjacency::default()
                    } else {
                        self.format_case(current, writer)?
                    };
                    self.format_case_gap(trailing, pending.is_some(), adjacency, writer)?;
                }
                Ok::<_, FormatError>(())
            })?;
            writer.hard_line();
        }
        writer.text("}");
        Ok(StatementBoundary::SourceEnd {
            end: span.end,
            has_terminator: false,
        })
    }

    fn format_case_gap(
        &mut self,
        source: CompoundGap<'ast>,
        following: bool,
        adjacency: PreparedCommentAdjacency,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if source.retains_source() {
            if !following {
                self.format_delimited_source_gap(source.span, DelimitedFollowing::End, writer)?;
                return Ok(());
            }
            return self.format_compound_gap(
                source,
                FlatSeparator::Space,
                Writer::hard_line,
                writer,
            );
        }
        let mut split = source.comments.len();
        let mut next = source.span.end;
        if following {
            while split > 0 {
                let comment = source.comments[split - 1];
                if comment.kind != CommentKind::Block
                    || self.line_breaks(comment.span.end, next) != 0
                {
                    break;
                }
                split -= 1;
                next = comment.span.start;
            }
        }
        let (prefix, packet) = source.comments.split_at(split);
        let next_case_packet =
            !packet.is_empty() && self.comment_binding(packet, None).allows_relocation(None);
        let preceding = if next_case_packet {
            prefix
        } else {
            source.comments
        };
        let pending = self.comments.claim_pending(preceding)?;
        self.format_comment_run_after(
            pending,
            CommentRunLayout::SourceAfter(source.span.start),
            adjacency,
            writer,
        )?;
        if next_case_packet {
            writer.hard_line();
            let previous = prefix
                .last()
                .map_or(source.span.start, |comment| comment.span.end);
            if self.next_line_is_empty(previous, packet[0].span.start) {
                writer.hard_line();
            }
            let pending = self.comments.claim_pending(packet)?;
            self.format_comment_run(
                pending,
                CommentRunLayout::FlatLeading(source.span.end),
                writer,
            )?;
            return Ok(());
        }
        if following {
            writer.hard_line();
            let start = source
                .comments
                .last()
                .map_or(source.span.start, |comment| comment.span.end);
            if self.next_line_is_empty(start, source.span.end) {
                writer.hard_line();
            }
        }
        Ok(())
    }

    fn protect_case_first(
        &self,
        first: Option<Stmt>,
        incoming: &mut Option<CaseIncoming>,
        nested_block: bool,
    ) {
        if matches!(incoming, Some(CaseIncoming::Statement(_))) {
            return;
        }
        if let Some(CaseIncoming::Block { block, .. }) = *incoming {
            if !nested_block {
                *incoming = Some(CaseIncoming::Statement(IncomingStatement {
                    span: block.span(self.ast),
                    mode: ContentMode::Verbatim,
                }));
            }
            return;
        }
        let Some(first) = first else {
            return;
        };
        if nested_block && let StmtData::BlockStatement(block) = self.ast.stmt_data(first) {
            let mut body = CompoundBlock::new(block, EmptyBlock::Expanded);
            self.protect_block_first(&mut body);
            if let Some(inner) = body.incoming {
                if !matches!(incoming, Some(CaseIncoming::Statement(target)) if target.span == first.span(self.ast))
                {
                    *incoming = Some(CaseIncoming::Block {
                        block,
                        incoming: inner,
                    });
                }
                return;
            }
        }
        *incoming = Some(CaseIncoming::Statement(IncomingStatement {
            span: first.span(self.ast),
            mode: ContentMode::Verbatim,
        }));
    }

    fn prepare_case(
        &self,
        node: SwitchCase,
        following: Option<SwitchCase>,
        end: u32,
    ) -> Result<PreparedCase<'ast>, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let test = node.test(ast);
        let keyword_end = span.start + if test.is_some() { 4 } else { 7 };
        let consequent = node.consequent(ast);
        let mut statements = consequent.iter().map(|id| ast.get_node_in_sub_range(id));
        let mut empty_prefix = None;
        let first = loop {
            let Some(statement) = statements.next() else {
                break None;
            };
            match ast.stmt_data(statement) {
                StmtData::EmptyStatement(empty) => empty_prefix = Some(empty),
                _ => break Some(statement),
            }
        };
        let adjacent_block = first
            .is_some_and(|first| matches!(ast.stmt_data(first), StmtData::BlockStatement(_)))
            && statements.all(|node| !StatementItem::Statement(node).is_nonempty(ast));
        let head_end = first.map_or(span.end, |node| node.span(ast).start);
        let tail_start = test.map_or(keyword_end, |test| test.span(ast).end);
        let colon_gap = Span::new(tail_start, head_end);
        let body_head = self.compound_gap(colon_gap);
        let Some(colon) = self.find_token(colon_gap, body_head.comments, ":") else {
            return Err(FormatError::unsupported(
                "case colon boundary",
                None,
                colon_gap,
            ));
        };
        let leading = self.compound_gap(Span::new(
            keyword_end,
            test.map_or(colon, |test| test.span(ast).start),
        ));
        let trailing = self.compound_gap(Span::new(
            span.end,
            following.map_or(end, |node| node.span(ast).start),
        ));
        let mut prepared = PreparedCase {
            node,
            mode: ContentMode::Formatted,
            test,
            test_mode: self.content_mode(leading.comments),
            colon,
            leading,
            body_head,
            incoming: None,
            trailing,
            following_mode: ContentMode::Formatted,
            has_following: following.is_some(),
            first,
            adjacent_block,
            colon_comments: &[],
            body_leading: StatementBodyLeading::empty(),
        };
        if body_head.has_suppression() {
            let split = body_head
                .comments
                .partition_point(|comment| comment.span.end <= colon);
            let (before, after) = body_head.comments.split_at(split);
            if test.is_some() {
                for position in self.suppression_positions(before, head_end) {
                    if matches!(position, SuppressionPosition::OwnLine) && first.is_some() {
                        self.protect_case_first(first, &mut prepared.incoming, false);
                    } else {
                        prepared.test_mode = ContentMode::Verbatim;
                    }
                }
                for (run, position) in self.suppressed_comment_runs(after, head_end) {
                    let before_empty = empty_prefix.is_some_and(|empty| {
                        run.last()
                            .is_some_and(|comment| comment.span.end <= empty.span(ast).start)
                    });
                    let header_line = run.iter().any(|&comment| {
                        comment.kind == CommentKind::Line && self.has_suppression_in(comment.span)
                    });
                    if matches!(position, SuppressionPosition::EndOfLine) && !header_line
                        || first.is_none()
                        || before_empty && matches!(position, SuppressionPosition::Inline)
                    {
                        prepared.test_mode = ContentMode::Verbatim;
                    } else {
                        self.protect_case_first(first, &mut prepared.incoming, false);
                    }
                }
            } else {
                let default_comments = body_head.comments;
                for (run, position) in self.suppressed_comment_runs(default_comments, head_end) {
                    if empty_prefix.is_some() {
                        self.protect_case_first(first, &mut prepared.incoming, false);
                        continue;
                    }
                    match position {
                        SuppressionPosition::EndOfLine => {
                            for &comment in run {
                                if !self.has_suppression_in(comment.span) {
                                    continue;
                                }
                                if comment.kind == CommentKind::Line
                                    && first.is_some_and(|first| {
                                        matches!(ast.stmt_data(first), StmtData::BlockStatement(_))
                                    })
                                {
                                    self.protect_case_first(first, &mut prepared.incoming, true);
                                } else {
                                    prepared.mode = ContentMode::Verbatim;
                                }
                            }
                        }
                        SuppressionPosition::Inline | SuppressionPosition::OwnLine => {
                            self.protect_case_first(first, &mut prepared.incoming, false)
                        }
                    }
                }
            }
        }
        if trailing.has_suppression() {
            for position in self.suppression_positions(trailing.comments, trailing.span.end) {
                match position {
                    SuppressionPosition::EndOfLine => prepared.mode = ContentMode::Verbatim,
                    _ if following.is_none() => prepared.mode = ContentMode::Verbatim,
                    _ => prepared.following_mode = ContentMode::Verbatim,
                }
            }
        }
        // The header owns a same-line suffix. The body owns its leading lines.
        if !body_head.has_suppression()
            && self
                .comment_binding(body_head.comments, None)
                .allows_relocation(None)
            && let Some(first) = first
        {
            let split = body_head
                .comments
                .partition_point(|comment| comment.span.end <= colon);
            let comments = &body_head.comments[split..];
            let split = comments
                .partition_point(|comment| self.line_breaks(colon + 1, comment.span.start) == 0);
            prepared.colon_comments = &comments[..split];
            prepared.body_leading = StatementBodyLeading::new(&comments[split..], Some(first));
        }
        Ok(prepared)
    }

    fn format_case(
        &mut self,
        node: PreparedCase<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedCommentAdjacency, FormatError> {
        let ast = self.ast;
        let tail = if let Some(test) = node.test {
            writer.text("case");
            let leading = if node.leading.has_suppression() {
                self.format_compound_gap(
                    node.leading,
                    FlatSeparator::Space,
                    Writer::space,
                    writer,
                )?;
                &[][..]
            } else {
                writer.space();
                self.comments.claim_pending(node.leading.comments)?
            };
            self.format_expression_with_leading_comments(
                test,
                NodeHead {
                    comments: leading,
                    content_start: test.span(ast).start,
                    layout: CommentRunLayout::FlatLeading(test.span(ast).start),
                    gap_end: None,
                },
                ExpressionContext::at(ExpressionPosition::Nested)
                    .with_content_mode(node.test_mode)
                    .with_tail_owner(TailOwner::ParentOperation),
                writer,
            )?
        } else {
            writer.text("default");
            None
        };
        let mut colon_has_suffix = false;
        if node.body_head.has_suppression() {
            self.format_expression_tail(tail, writer)?;
        } else {
            let start = node.body_head.span.start;
            let tail = self.capture_expression_tail(Span::new(start, node.colon), tail)?;
            let comments = tail.as_ref().map_or(&[][..], |tail| tail.comments);
            let ends_line = comments
                .last()
                .is_some_and(|&comment| self.comment_ends_line(comment));
            // A trailing comment can follow the colon on the header's line.
            // Keep the two packets separate when the colon has its own suffix.
            colon_has_suffix = ends_line
                && node.colon_comments.is_empty()
                && comments.first().is_some_and(|first| {
                    first.span.start >= start && self.line_breaks(start, first.span.start) == 0
                })
                && self.comment_binding(comments, None).allows_relocation(None);
            if colon_has_suffix {
                writer.text(":");
            }
            self.format_expression_tail(tail, writer)?;
            if !colon_has_suffix {
                if ends_line {
                    writer.hard_line();
                }
                writer.text(":");
            }
        }
        let statements = node.node.consequent(ast);
        let first = node.first;
        let guarded_head = if self.options.semicolons == crate::Semicolons::AsNeeded
            && node.body_head.has_suppression()
            && let (Some(first), Some(CaseIncoming::Statement(incoming))) = (first, node.incoming)
            && first.span(ast) == incoming.span
            && let StmtData::ExpressionStatement(statement) = ast.stmt_data(first)
        {
            self.expression_needs_asi_guard(
                statement.expression(ast),
                ExpressionContext::at(ExpressionPosition::Statement(StringStatement::Bare))
                    .with_content_mode(incoming.mode),
            )?
        } else {
            false
        };
        if guarded_head {
            // The case owns the colon; the statement owns its complete leading
            // packet so an ASI guard cannot become an ignore directive's target.
            self.format_verbatim(Span::new(node.body_head.span.start, node.colon + 1), writer)?;
        }
        let source_body_gap =
            (node.body_head.has_suppression() && !guarded_head).then_some(node.body_head);
        let content_start = if source_body_gap.is_some() {
            first.map_or(node.node.span(ast).end, |first| first.span(ast).start)
        } else {
            node.colon + 1
        };
        let body_span = Span::new(content_start, node.node.span(ast).end);
        let block = node.adjacent_block;
        let retain_last_terminator = node.trailing.has_suppression()
            && node.following_mode == ContentMode::Verbatim
            && self.line_breaks(node.trailing.span.start, node.trailing.span.end) == 0;
        if !node.colon_comments.is_empty() {
            let pending = self.comments.claim_pending(node.colon_comments)?;
            self.format_comment_run(
                pending,
                CommentRunLayout::SourceAfter(node.colon + 1),
                writer,
            )?;
        }
        let inline_block = block
            && !colon_has_suffix
            && node.body_leading.comments().is_empty()
            && !node
                .colon_comments
                .last()
                .is_some_and(|&comment| self.comment_ends_line(comment));
        let body_leading = StatementBodyLeading {
            comments: self.comments.claim_pending(node.body_leading.comments())?,
            ..node.body_leading
        };
        let mut write_body = |writer: &mut Writer<'ast>| {
            if guarded_head {
                if block {
                    writer.space();
                } else {
                    writer.hard_line();
                }
            } else if let Some(gap) = source_body_gap {
                self.format_compound_gap(
                    gap,
                    FlatSeparator::Space,
                    |writer| {
                        if first.is_some() {
                            if block {
                                writer.space();
                            } else {
                                writer.hard_line();
                            }
                        }
                    },
                    writer,
                )?;
            } else if first.is_some() {
                if inline_block {
                    writer.space();
                } else {
                    writer.hard_line();
                }
            } else if let Some(comment) = self.comments.in_range(body_span).first() {
                self.comment_gap(body_span.start, comment.span.start, writer);
            }
            self.format_statement_sequence(
                StatementItems::new(None, statements),
                body_span,
                StatementSequenceKind::Case {
                    leading: body_leading,
                    incoming: node.incoming,
                    retain_last_terminator,
                    has_following: node.has_following,
                },
                writer,
            )
        };
        let sequence = if inline_block || first.is_none() {
            write_body(writer)
        } else {
            writer.indent(write_body)
        }?;
        Ok(PreparedCommentAdjacency::after_comments(
            sequence.dangling_line.as_slice(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::{assert_output_after_claims, with_statement_claims};

    #[test]
    fn switch_clause_delimiters() {
        let source = "switch (key) /* { */ { case first /* : */ /* prettier-ignore */ : work(); }";
        with_statement_claims(source, |f, stmt| {
            let StmtData::SwitchStatement(node) = f.ast.stmt_data(stmt) else {
                panic!()
            };
            let first = f
                .ast
                .get_node_in_sub_range(node.cases(f.ast).iter().next().unwrap());
            let case = f
                .prepare_case(first, None, node.span(f.ast).end - 1)
                .unwrap();
            assert_eq!(case.colon, source.rfind(':').unwrap() as u32);
            assert!(case.test_mode == ContentMode::Verbatim);
        });
        assert_output_after_claims(source, "work()");
        assert_output_after_claims(
            "switch (value) { default /* : */ : /* prettier-ignore */ run(  x  ); }",
            "run(  x  )",
        );
    }
}
