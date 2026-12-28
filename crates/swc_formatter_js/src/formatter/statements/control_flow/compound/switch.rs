//! Case heads, statement sequences, and source packets between real case owners.

use super::super::ConditionLayout;
use super::{CompoundBlock, CompoundGap, Formatter, GapLayout};
use crate::formatter::comments::{
    CommentRunLayout, InputPlacement, NodeHead, PreparedCommentAdjacency, SourceCommentText,
};
use crate::formatter::expressions::{
    ControlCondition, ExpressionContext, ExpressionPosition, TailOwner,
};
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::statements::{
    CaseIncoming, EmptyBlock, IncomingStatement, StatementBodyLeading, StatementBoundary,
    StatementItem, StatementItems, StatementSequenceKind,
};
use crate::formatter::suppression::{ContentMode, DelimitedFollowing};
use crate::{FormatError, document::Writer};
use swc_next_ecma_ast::{
    Comment, CommentKind, Expr, GetSpan, Span, Stmt, StmtData, SwitchCase, SwitchStatement,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum CaseBodyLayout {
    Inline,
    Aligned,
    Indented,
}

struct PreparedCase<'ast> {
    node: SwitchCase,
    mode: ContentMode,
    test: Option<Expr>,
    test_mode: ContentMode,
    colon: u32,
    leading: CompoundGap<'ast>,
    header_tail: Span,
    header_mode: ContentMode,
    incoming: Option<CaseIncoming>,
    trailing: CompoundGap<'ast>,
    following_mode: ContentMode,
    has_following: bool,
    first: Option<Stmt>,
    body_layout: CaseBodyLayout,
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
                    InputPlacement::Leading if first.is_some() => {
                        first_mode = ContentMode::Verbatim
                    }
                    _ => condition.mode = ContentMode::Verbatim,
                }
            }
        }
        if first_gap.has_suppression() {
            for position in self.suppression_positions(first_gap.comments, first_gap.span.end) {
                match position {
                    InputPlacement::Trailing => condition.mode = ContentMode::Verbatim,
                    InputPlacement::Inline | InputPlacement::Leading => {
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

    /// A verbatim block keeps its interior and closing brace. Use the opening
    /// line's depth, skipping any line breaks inside a prefix comment.
    fn case_block_layout(
        &self,
        case: &PreparedCase<'ast>,
        comments: &[Comment],
        mut opening: u32,
    ) -> CaseBodyLayout {
        for &comment in comments.iter().rev() {
            if self.comment_run_ends_line(comment, opening) {
                break;
            }
            opening = comment.span.start;
        }
        let breaks = ['\n', '\r', '\u{2028}', '\u{2029}'];
        let gap = self.source(Span::new(case.colon + 1, opening));
        let Some((_, indent)) = gap.rsplit_once(breaks) else {
            return CaseBodyLayout::Inline;
        };
        let label = &self.ast.source()[..case.node.span(self.ast).start as usize];
        if label
            .strip_suffix(indent)
            .is_some_and(|s| s.ends_with(breaks))
        {
            CaseBodyLayout::Aligned
        } else {
            CaseBodyLayout::Indented
        }
    }

    /// Resolve the test, clause and body targets before emitting the colon.
    fn prepare_case_suppression(
        &self,
        case: &mut PreparedCase<'ast>,
        comments: &'ast [Comment],
        head_end: u32,
        last_empty: Option<u32>,
    ) {
        // The first run can trail the case even across discarded empty
        // statements. Keep its comments separate from the source colon.
        let after_colon =
            &comments[comments.partition_point(|comment| comment.span.end <= case.colon)..];
        if case.body_layout == CaseBodyLayout::Inline {
            case.body_layout = self.case_block_layout(case, after_colon, head_end);
        }
        let suffix = match after_colon.first() {
            Some(first) if !self.source_position_starts_line(first.span.start) => {
                self.inline_comment_prefix(after_colon, first.span.start)
            }
            _ => &[],
        };
        let suffix_end = suffix.last().map_or(case.colon + 1, |last| last.span.end);
        let mut body_start = head_end;
        let mut nested = None;
        for (run, position) in self.suppressed_comment_runs(comments, head_end) {
            let start = run[0].span.start;
            if case.test.is_some() {
                let targets_test = match position {
                    InputPlacement::Leading => false,
                    InputPlacement::Trailing => start < suffix_end,
                    InputPlacement::Inline => {
                        start < case.colon
                            || start < suffix_end && last_empty.is_some_and(|empty| start < empty)
                    }
                };
                if targets_test || case.first.is_none() {
                    // Keep a trailing directive on the test when an empty
                    // statement between it and the body disappears.
                    if start > case.colon && case.body_layout == CaseBodyLayout::Inline {
                        case.body_layout = CaseBodyLayout::Indented;
                    }
                    case.test_mode = ContentMode::Verbatim;
                    continue;
                }
            } else if last_empty.is_none() && matches!(position, InputPlacement::Trailing) {
                // A default clause has no test. A line directive before a
                // braced body can instead target the first statement inside it.
                if let Some(first) = case.first
                    && let StmtData::BlockStatement(block) = self.ast.stmt_data(first)
                    && run.iter().all(|comment| {
                        comment.kind == CommentKind::Line || !self.has_suppression_in(comment.span)
                    })
                {
                    nested = Some(block);
                } else {
                    case.mode = ContentMode::Verbatim;
                    return;
                }
                continue;
            }
            if let Some(first) = case.first {
                case.incoming = Some(CaseIncoming::Statement(IncomingStatement {
                    span: first.span(self.ast),
                    mode: ContentMode::Verbatim,
                }));
                if start > case.colon {
                    body_start = body_start.min(start);
                }
            }
        }
        if case.incoming.is_none()
            && let Some(block) = nested
        {
            let mut body = CompoundBlock::new(block, EmptyBlock::Expanded);
            self.protect_block_first(&mut body);
            case.incoming = Some(match body.incoming {
                Some(incoming) => CaseIncoming::Block { block, incoming },
                None => CaseIncoming::Statement(IncomingStatement {
                    span: block.span(self.ast),
                    mode: ContentMode::Verbatim,
                }),
            });
        }
        if case.first.is_none() {
            case.header_tail.end = head_end;
            return;
        }
        case.colon_comments =
            &suffix[..suffix.partition_point(|comment| comment.span.start < body_start)];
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
        let mut last_empty = None;
        let first = loop {
            let Some(statement) = statements.next() else {
                break None;
            };
            match ast.stmt_data(statement) {
                StmtData::EmptyStatement(empty) => last_empty = Some(empty.span(ast).start),
                _ => break Some(statement),
            }
        };
        let adjacent_block = first
            .is_some_and(|first| matches!(ast.stmt_data(first), StmtData::BlockStatement(_)))
            && statements.all(|node| !StatementItem::Statement(node).is_nonempty(ast));
        let head_end = first.map_or(span.end, |node| node.span(ast).start);
        let tail_start = test.map_or(keyword_end, |test| test.span(ast).end);
        let colon_gap = Span::new(tail_start, head_end);
        let comments = self.source_comments_in_range(colon_gap);
        let Some(colon) = self.find_token(colon_gap, comments, ":") else {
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
            header_tail: Span::new(tail_start, colon + 1),
            header_mode: self.content_mode(comments),
            incoming: None,
            trailing,
            following_mode: ContentMode::Formatted,
            has_following: following.is_some(),
            first,
            body_layout: if adjacent_block {
                CaseBodyLayout::Inline
            } else {
                CaseBodyLayout::Indented
            },
            colon_comments: &[],
            body_leading: StatementBodyLeading::empty(),
        };
        if prepared.header_mode == ContentMode::Verbatim {
            self.prepare_case_suppression(&mut prepared, comments, head_end, last_empty);
        } else if let Some(first) = first
            && self.comment_binding(comments, None).allows_relocation(None)
        {
            // The header owns a same-line suffix. The body owns its leading lines.
            let split = comments.partition_point(|comment| comment.span.end <= colon);
            let comments = &comments[split..];
            let split = comments
                .partition_point(|comment| self.line_breaks(colon + 1, comment.span.start) == 0);
            prepared.colon_comments = &comments[..split];
            prepared.body_leading = StatementBodyLeading::new(&comments[split..], Some(first));
        }
        if trailing.has_suppression() {
            for position in self.suppression_positions(trailing.comments, trailing.span.end) {
                match position {
                    InputPlacement::Trailing => prepared.mode = ContentMode::Verbatim,
                    _ if following.is_none() => prepared.mode = ContentMode::Verbatim,
                    _ => prepared.following_mode = ContentMode::Verbatim,
                }
            }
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
        if node.header_mode == ContentMode::Verbatim {
            self.format_expression_tail(tail, writer)?;
            self.format_indented_source_gap(
                node.header_tail,
                SourceCommentText::ReindentOwnLine,
                writer,
            )?;
        } else {
            let start = node.header_tail.start;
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
        let body_start = node
            .colon_comments
            .last()
            .map_or(node.header_tail.end, |last| last.span.end);
        let body_span = Span::new(body_start, node.node.span(ast).end);
        let retain_last_terminator = node.trailing.has_suppression()
            && node.following_mode == ContentMode::Verbatim
            && self.line_breaks(node.trailing.span.start, node.trailing.span.end) == 0;
        if !node.colon_comments.is_empty() {
            let pending = self.comments.claim_pending(node.colon_comments)?;
            if node.header_mode == ContentMode::Verbatim {
                self.format_inline_trailing_comments(pending, writer)?;
            } else {
                self.format_comment_run(
                    pending,
                    CommentRunLayout::SourceAfter(node.colon + 1),
                    writer,
                )?;
            }
        }
        let inline_block = node.body_layout == CaseBodyLayout::Inline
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
            if first.is_some() {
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
        let sequence =
            if inline_block || node.body_layout == CaseBodyLayout::Aligned || first.is_none() {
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
