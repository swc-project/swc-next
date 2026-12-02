//! Case heads, statement sequences, and source packets between real case owners.

use super::super::ConditionLayout;
use super::{CompoundBlock, CompoundGap, Formatter, GapLayout};
use crate::formatter::comments::{CommentRunLayout, NodeHead, PreparedCommentAdjacency};
use crate::formatter::expressions::ControlCondition;
use crate::formatter::expressions::{
    ExpressionContext, ExpressionPosition, StringStatement, TailOwner,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lint_lines::{CommentDirective, LintLineDirective};
use crate::formatter::statements::{
    CaseIncoming, EmptyBlock, IncomingStatement, StatementBodyLeading, StatementBoundary,
    StatementItem, StatementSequenceKind,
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
    source_head: Option<Span>,
    source_body_gap: Option<CompoundGap<'ast>>,
    covered_opening: Option<Span>,
    incoming: Option<CaseIncoming>,
    trailing: CompoundGap<'ast>,
    following_mode: ContentMode,
    has_following: bool,
    first: Option<Stmt>,
    adjacent_block: bool,
    test_tail_comments: &'ast [Comment],
    colon_comments: &'ast [Comment],
    colon_layout: CommentRunLayout,
    body_leading: StatementBodyLeading<'ast>,
}

struct CaseGap<'ast> {
    source: CompoundGap<'ast>,
    following_line: Option<LineConstraint>,
    blank_after: bool,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter::statements) fn format_switch_statement(
        &mut self,
        node: SwitchStatement,
        writer: &mut Writer<'ast>,
    ) -> Result<StatementBoundary, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let coverage = self.coverage_lines;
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
        let header = Span::new(span.start, body.start);
        let covered_header = coverage.intersects(header) || self.has_comment_directive_in(header);
        let lint_frame = !covered_header
            && self.lint_line_intersects(header)
            && self
                .lint_line_at(header.start)
                .is_none_or(|line| line.end < header.end);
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
        // A marker outside the header may cover just one end of the
        // discriminant. Keep the affected tokens on that physical line.
        if lint_frame {
            condition.layout = ConditionLayout::SourceLines;
        }
        condition.mode = if lint_frame && self.lint_line_intersects(disc_span) {
            ContentMode::Verbatim
        } else {
            self.content_mode(leading.comments)
        };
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
                .comment_binding(first_gap.comments, first_gap.span, None)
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
        let covered_opening = coverage.intersects(first_gap.span);
        let lint_opening = self.lint_opening_constraint(first_gap.span.start, first_gap.span.end);
        writer.group(false, |writer| {
            if covered_header {
                return self.format_remaining_verbatim(header, writer);
            }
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
                if lint_frame {
                    self.format_lint_header_gap(after.span, writer)?;
                } else {
                    self.format_compound_gap(after, FlatSeparator::Space, Writer::space, writer)?;
                }
            }
            writer.text("{");
            Ok::<_, FormatError>(())
        })?;
        if first.is_none()
            && (covered_opening || lint_opening.is_some() && !first_gap.comments.is_empty())
        {
            self.format_covered_statement_gap(first_gap.span, writer)?;
        } else if first.is_none() && !first_gap_relocatable {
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
            let (trailing, covered_break) = writer.indent(|writer| {
                if covered_opening {
                    self.format_covered_statement_gap(first_gap.span, writer)?;
                } else if let Some(last) = case_leading {
                    lint_opening.unwrap_or(LineConstraint::Unconstrained).write(
                        writer,
                        FlatSeparator::Space,
                        Writer::hard_line,
                    );
                    let pending = self.comments.claim_pending(first_gap.comments)?;
                    self.format_comment_run(pending, CommentRunLayout::Source, writer)?;
                    self.comment_gap_after(last, first_gap.span.end, writer);
                } else if let Some(opening) = lint_opening.filter(|_| first_gap.comments.is_empty())
                {
                    opening.write(writer, FlatSeparator::Space, Writer::hard_line);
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
                while let Some(mut current) = pending {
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
                    let following = pending.is_some();
                    let gap = self.prepare_case_gap(trailing, following);
                    let clause = current.node.span(ast);
                    let head = Span::new(clause.start, current.colon + 1);
                    if coverage.intersects(head) {
                        current.source_head = Some(head);
                    }
                    let adjacency = if current.mode == ContentMode::Verbatim {
                        self.format_verbatim(clause, writer)?;
                        PreparedCommentAdjacency::default()
                    } else {
                        self.format_case(current, &gap, writer)?
                    };
                    if coverage.retains_gap(trailing.span) {
                        if !following {
                            let newline =
                                self.format_covered_statement_gap_prefix(trailing.span, writer)?;
                            return Ok((trailing, Some(newline)));
                        }
                        self.format_covered_statement_gap(trailing.span, writer)?;
                    } else {
                        self.format_case_gap(gap, adjacency, writer)?;
                    }
                    if !following {
                        return Ok::<_, FormatError>((trailing, None));
                    }
                }
                Ok((self.compound_gap(Span::new(body.end, body.end)), None))
            })?;
            let end = trailing
                .comments
                .last()
                .map_or(trailing.span.start, |comment| comment.span.end);
            if let Some(newline) = covered_break {
                if newline {
                    writer.hard_line();
                }
            } else {
                self.lint_closing_constraint(end, body.end)
                    .unwrap_or_else(|| self.line_constraint(end, body.end))
                    .write(writer, FlatSeparator::Space, Writer::hard_line);
            }
        }
        writer.text("}");
        Ok(StatementBoundary::SourceEnd {
            end: span.end,
            has_terminator: false,
        })
    }

    fn prepare_case_gap(&self, mut source: CompoundGap<'ast>, following: bool) -> CaseGap<'ast> {
        let start = source
            .comments
            .last()
            .map_or(source.span.start, |comment| comment.span.end);
        let directive = !source.comments.is_empty() && self.has_comment_directive_in(source.span);
        if directive && !source.retains_source() {
            source.layout = GapLayout::LintLines;
        }
        let following_line = following.then(|| {
            if directive {
                self.source_line_constraint(start, source.span.end)
            } else {
                self.lint_gap_constraint(start, source.span.end)
                    .unwrap_or_else(|| self.line_constraint(start, source.span.end))
            }
        });
        CaseGap {
            source,
            following_line,
            blank_after: following && self.next_line_is_empty(start, source.span.end),
        }
    }

    fn format_case_gap(
        &mut self,
        gap: CaseGap<'ast>,
        adjacency: PreparedCommentAdjacency,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let source = gap.source;
        let following = gap.following_line.is_some();
        if source.retains_source() {
            if !following {
                self.format_delimited_source_gap(source.span, DelimitedFollowing::End, writer)?;
                return Ok(());
            }
            return self.format_compound_gap(
                source,
                FlatSeparator::Space,
                |writer| {
                    if following {
                        writer.hard_line();
                    }
                },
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
        let next_case_packet = !packet.is_empty()
            && self
                .comment_binding(packet, source.span, None)
                .allows_relocation(None);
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
        if let Some(line) = gap.following_line {
            line.write(writer, FlatSeparator::Space, |writer| {
                writer.hard_line();
                if gap.blank_after {
                    writer.hard_line();
                }
            });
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
        let head = Span::new(span.start, colon + 1);
        let after_colon = Span::new(colon + 1, head_end);
        let body_has_directive =
            !body_head.comments.is_empty() && self.has_comment_directive_in(after_colon);
        let source_head = (self.lint_line_intersects(head)
            || self.has_comment_directive_in(head)
            || body_has_directive && body_head.has_suppression())
        .then_some(head);
        let covered_opening = consequent
            .first()
            .map(|id| Span::new(colon + 1, ast.get_node_in_sub_range(id).span(ast).start))
            .filter(|&gap| self.coverage_lines.retains_gap(gap));
        let source_body_gap = (body_has_directive
            || source_head.is_some() && body_head.has_suppression())
        .then(|| {
            let gap = self.compound_gap(after_colon);
            CompoundGap {
                layout: if gap.has_suppression() {
                    GapLayout::Source
                } else {
                    GapLayout::LintLines
                },
                ..gap
            }
        });
        let mut prepared = PreparedCase {
            node,
            mode: ContentMode::Formatted,
            test,
            test_mode: self.content_mode(leading.comments),
            colon,
            leading,
            body_head,
            source_head,
            source_body_gap,
            covered_opening,
            incoming: None,
            trailing,
            following_mode: ContentMode::Formatted,
            has_following: following.is_some(),
            first,
            adjacent_block,
            test_tail_comments: &[],
            colon_comments: &[],
            colon_layout: CommentRunLayout::SourceAfter(colon + 1),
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
        // The covered source gap owns its comments through the first statement,
        // including a leading empty statement.
        if covered_opening.is_none()
            && source_head.is_none()
            && source_body_gap.is_none()
            && !body_head.has_suppression()
            && self
                .comment_binding(body_head.comments, body_head.span, None)
                .allows_relocation(None)
            && let Some(first) = first
        {
            let split = body_head
                .comments
                .partition_point(|comment| comment.span.end <= colon);
            let comments = &body_head.comments[split..];
            let next = comments
                .get(1)
                .map_or(head_end, |comment| comment.span.start);
            let line = comments
                .first()
                .is_some_and(|comment| comment.kind == CommentKind::Line);
            let starts_at_colon = comments
                .first()
                .is_some_and(|comment| self.line_breaks(colon + 1, comment.span.start) == 0);
            let block_ends_line = comments.first().is_some_and(|comment| {
                comment.kind == CommentKind::Block && self.line_breaks(comment.span.end, next) != 0
            });
            if adjacent_block {
                if test.is_some() && !line {
                    if block_ends_line
                        && comments
                            .iter()
                            .all(|comment| comment.kind == CommentKind::Block)
                    {
                        prepared.test_tail_comments = comments;
                    } else {
                        prepared.colon_comments = comments;
                        prepared.colon_layout = CommentRunLayout::FlatLeading(head_end);
                    }
                } else if let StmtData::BlockStatement(block) = ast.stmt_data(first) {
                    let split = comments
                        .iter()
                        .position(|comment| comment.kind == CommentKind::Line)
                        .unwrap_or(comments.len());
                    prepared.colon_comments = &comments[..split];
                    prepared.colon_layout = CommentRunLayout::FlatLeading(head_end);
                    let mut body = CompoundBlock::new(block, EmptyBlock::Expanded);
                    let mut gap = CompoundGap {
                        span: Span::new(colon + 1, head_end),
                        comments: &comments[split..],
                        layout: GapLayout::Formatted,
                    };
                    let block_span = block.span(ast);
                    // The statement sequence can keep the child block in source
                    // form when its line or trailing packet protects it.
                    if !gap.comments.is_empty()
                        && !self.lint_line_intersects(block_span)
                        && !self.has_suppression_in(Span::new(block_span.end, span.end))
                        && self.transfer_block_leading(
                            &mut gap,
                            &mut body,
                            self.coverage_lines.ranges(block_span),
                        )
                    {
                        prepared.body_leading = body.leading;
                    }
                }
            } else if test.is_some() && starts_at_colon {
                let split = comments.partition_point(|comment| {
                    self.line_breaks(colon + 1, comment.span.start) == 0
                });
                let (header, body) = comments.split_at(split);
                let next = body.first().map_or(head_end, |comment| comment.span.start);
                if !header.is_empty()
                    && header
                        .iter()
                        .all(|comment| comment.kind == CommentKind::Block)
                    && header
                        .last()
                        .is_some_and(|comment| self.line_breaks(comment.span.end, next) != 0)
                {
                    prepared.test_tail_comments = header;
                    prepared.body_leading = StatementBodyLeading::new(body, Some(first));
                } else if line {
                    prepared.colon_comments = header;
                    prepared.body_leading = StatementBodyLeading::new(body, Some(first));
                } else {
                    prepared.body_leading = StatementBodyLeading::new(comments, Some(first));
                }
            } else if line && starts_at_colon || test.is_none() && block_ends_line {
                let split = comments.partition_point(|comment| {
                    self.line_breaks(colon + 1, comment.span.start) == 0
                });
                prepared.colon_comments = &comments[..split];
                prepared.body_leading = StatementBodyLeading::new(&comments[split..], Some(first));
            } else {
                prepared.body_leading = StatementBodyLeading::new(comments, Some(first));
            }
        }
        Ok(prepared)
    }

    fn format_case(
        &mut self,
        node: PreparedCase<'ast>,
        following_gap: &CaseGap<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedCommentAdjacency, FormatError> {
        let ast = self.ast;
        if let Some(head) = node.source_head {
            self.format_remaining_verbatim(head, writer)?;
        } else if let Some(test) = node.test {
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
            let tail = self.format_expression_with_leading_comments(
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
            )?;
            if node.body_head.has_suppression() {
                self.format_expression_tail(tail, writer)?;
            } else {
                let tail =
                    self.capture_expression_tail(Span::new(test.span(ast).end, node.colon), tail)?;
                let last = tail.as_ref().and_then(|tail| tail.comments.last());
                let mut end = last.map_or(test.span(ast).end, |comment| comment.span.end);
                self.format_expression_tail(tail, writer)?;
                if !node.test_tail_comments.is_empty() {
                    let pending = self.comments.claim_pending(node.test_tail_comments)?;
                    writer.space();
                    self.format_comment_run(pending, CommentRunLayout::Source, writer)?;
                    end = node
                        .test_tail_comments
                        .last()
                        .map_or(end, |comment| comment.span.end);
                }
                self.line_constraint(end, node.colon).write(
                    writer,
                    FlatSeparator::Empty,
                    |writer| {
                        if last.is_some_and(|comment| comment.kind == CommentKind::Line) {
                            writer.hard_line();
                        }
                    },
                );
                writer.text(":");
            }
        } else {
            writer.text("default");
            if !node.body_head.has_suppression() {
                let pending = self.comments.claim_pending(node.leading.comments)?;
                self.format_comment_run(
                    pending,
                    CommentRunLayout::SourceAfter(node.leading.span.start),
                    writer,
                )?;
                let last = node.leading.comments.last();
                let end = last.map_or(node.leading.span.start, |comment| comment.span.end);
                self.line_constraint(end, node.colon).write(
                    writer,
                    FlatSeparator::Empty,
                    |writer| {
                        if last.is_some_and(|comment| comment.kind == CommentKind::Line) {
                            writer.hard_line();
                        }
                    },
                );
                writer.text(":");
            }
        }
        let statements = node.node.consequent(ast);
        let first = node.first;
        let guarded_head = if node.covered_opening.is_none()
            && self.options.semicolons == crate::Semicolons::AsNeeded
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
        if guarded_head && node.source_head.is_none() {
            // The case owns the colon; the statement owns its complete leading
            // packet so an ASI guard cannot become an ignore directive's target.
            self.format_verbatim(Span::new(node.body_head.span.start, node.colon + 1), writer)?;
        }
        let source_body_gap = node
            .source_body_gap
            .or_else(|| node.body_head.has_suppression().then_some(node.body_head))
            .filter(|_| !guarded_head);
        let covered_opening = node.covered_opening;
        let source_body_gap = source_body_gap.map(|mut gap| {
            if gap.span.start == node.colon + 1
                && matches!(gap.layout, GapLayout::LintLines)
                && let Some(first) = statements.first().map(|id| ast.get_node_in_sub_range(id))
            {
                // The statement sequence owns even a leading empty statement.
                gap.span.end = gap.span.end.min(first.span(ast).start);
                let end = gap
                    .comments
                    .partition_point(|comment| comment.span.end <= gap.span.end);
                gap.comments = &gap.comments[..end];
            }
            gap
        });
        let content_start = if let Some(gap) = covered_opening {
            gap.end
        } else if let Some(gap) =
            source_body_gap.filter(|gap| matches!(gap.layout, GapLayout::LintLines))
        {
            gap.span.end
        } else if source_body_gap.is_some() {
            first.map_or(node.node.span(ast).end, |first| first.span(ast).start)
        } else {
            node.colon + 1
        };
        let body_span = Span::new(content_start, node.node.span(ast).end);
        let marker_line = source_body_gap.and_then(|gap| self.case_next_line_marker_prefix(gap));
        let mut merged = Vec::new();
        let covered = self.coverage_lines.ranges(body_span);
        let covered = match (marker_line.as_ref(), covered) {
            (None, _) => covered,
            (Some(marker), []) => std::slice::from_ref(marker),
            (Some(marker), [first, ..]) => {
                let overlap = covered.partition_point(|line| line.start <= marker.end);
                let prefix = if overlap == 0 {
                    *marker
                } else {
                    Span::new(
                        marker.start.min(first.start),
                        marker.end.max(covered[overlap - 1].end),
                    )
                };
                merged.push(prefix);
                merged.extend_from_slice(&covered[overlap..]);
                &merged
            }
        };
        let block = node.adjacent_block;
        let retain_last_terminator = (node.trailing.has_suppression()
            && node.following_mode == ContentMode::Verbatim
            && self.line_breaks(node.trailing.span.start, node.trailing.span.end) == 0)
            || following_gap.following_line == Some(LineConstraint::SameLine);
        let body_gap_written = !node.colon_comments.is_empty()
            && matches!(
                node.colon_layout,
                CommentRunLayout::FlatLeading(_) | CommentRunLayout::InlineLeading(_)
            );
        if !node.colon_comments.is_empty() {
            let pending = self.comments.claim_pending(node.colon_comments)?;
            if !matches!(node.colon_layout, CommentRunLayout::SourceAfter(_)) {
                writer.space();
            }
            self.format_comment_run(pending, node.colon_layout, writer)?;
        }
        let body_leading = StatementBodyLeading {
            comments: self.comments.claim_pending(node.body_leading.comments())?,
            ..node.body_leading
        };
        let block_on_statement_line = block
            && covered_opening.is_none()
            && source_body_gap.is_some_and(|gap| {
                matches!(gap.layout, GapLayout::LintLines)
                    && self.source_line_breaks(gap.span.start, gap.span.end) != 0
            });
        let mut write_body = |writer: &mut Writer<'ast>| {
            if guarded_head {
                let first_start = first.map_or(body_span.end, |first| first.span(ast).start);
                let next = self
                    .comments
                    .in_range(Span::new(body_span.start, first_start))
                    .first()
                    .map_or(first_start, |comment| comment.span.start);
                self.line_constraint(body_span.start, next).write(
                    writer,
                    FlatSeparator::Space,
                    if block {
                        Writer::space
                    } else {
                        Writer::hard_line
                    },
                );
            } else if let Some(gap) = covered_opening {
                self.format_covered_statement_gap(gap, writer)?;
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
            } else if let Some(first) = first {
                if !body_gap_written {
                    let opening = self
                        .lint_opening_constraint(body_span.start, first.span(ast).start)
                        .unwrap_or_else(|| self.opening_line_constraint(body_span));
                    opening.write(
                        writer,
                        FlatSeparator::Space,
                        if block {
                            Writer::space
                        } else {
                            Writer::hard_line
                        },
                    );
                }
            } else if let Some(comment) = self.comments.in_range(body_span).first() {
                self.comment_gap(body_span.start, comment.span.start, writer);
            }
            let has_lint_lines = !statements.is_empty() && self.lint_line_intersects(body_span);
            let items = statements
                .iter()
                .map(|id| StatementItem::Statement(ast.get_node_in_sub_range(id)))
                .peekable();
            self.format_statement_sequence_with_lines(
                items,
                body_span,
                StatementSequenceKind::Case {
                    leading: body_leading,
                    incoming: node.incoming,
                    retain_last_terminator,
                    has_following: node.has_following,
                },
                has_lint_lines,
                covered,
                writer,
            )
        };
        let sequence = if block && !block_on_statement_line
            || (first.is_none() && covered_opening.is_none())
        {
            write_body(writer)
        } else {
            writer.indent(write_body)
        }?;
        Ok(PreparedCommentAdjacency::after_comments(
            sequence.dangling_line.as_slice(),
        ))
    }

    /// Statements after an inline next-line marker share its physical line.
    /// A break between them would give the marker a different target.
    fn case_next_line_marker_prefix(&self, gap: CompoundGap<'_>) -> Option<Span> {
        let marker = gap.comments.iter().rev().find(|&&comment| {
            matches!(
                self.comment_directive(comment),
                Some(CommentDirective::LintLine(LintLineDirective::NextLine))
            )
        })?;
        let source = self.ast.source();
        let end = source[marker.span.end as usize..]
            .find(['\r', '\n', '\u{2028}', '\u{2029}'])
            .map_or(source.len() as u32, |end| marker.span.end + end as u32);
        (gap.span.end < end).then_some(Span::new(gap.span.end, end))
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
