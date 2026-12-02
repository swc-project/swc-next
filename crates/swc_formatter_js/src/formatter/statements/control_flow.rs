//! Parent-owned conditions, controlled bodies, and their following keywords.

mod compound;
mod for_loops;
pub(super) use for_loops::IterationStatement;
mod jumps;
mod while_do;
pub(super) use jumps::JumpStatement;

use swc_next_ecma_ast::{
    Comment, CommentKind, Expr, ExprData, GetSpan, IfStatement, Span, Stmt, StmtData, UnaryOperator,
};

use super::{
    ContinuationBoundary, EmptyBlock, FollowingSyntax, Formatter, PrintedStatement,
    StatementBoundary, StatementContent, StatementItem, StatementLayout, StatementPunctuation,
    StatementTailRelation, VerbatimContent,
};
use crate::formatter::comments::{
    CommentBinding, CommentGap, CommentRunLayout, ExpressionTail, NodeHead,
};
use crate::formatter::expressions::{
    ControlCondition, ExpressionContext, ExpressionPosition, ExpressionStart, StringStatement,
    TailOwner,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::source::is_source_whitespace;
use crate::formatter::suppression::ContentMode;
use crate::{
    FormatError, Semicolons,
    document::{ConditionTarget, Writer},
};

#[derive(Clone, Copy)]
enum ControlledBodyRole {
    Body,
    Alternate,
    Label,
}

#[derive(Clone, Copy)]
enum ControlledBodyShape {
    Empty,
    Block,
    ElseIf,
    Label,
    Single,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ControlledBodyContent {
    Formatted,
    Verbatim,
    SourceNode,
}

impl From<ContentMode> for ControlledBodyContent {
    fn from(mode: ContentMode) -> Self {
        match mode {
            ContentMode::Formatted => Self::Formatted,
            ContentMode::Verbatim => Self::Verbatim,
        }
    }
}

#[derive(Clone, Copy)]
enum ControlledBodyEnd {
    Alternate(Span),
    LoopCondition(Span),
    Enclosing(u32),
    RetainedGap(u32),
}

impl ControlledBodyEnd {
    fn keyword(self) -> Option<Span> {
        match self {
            Self::Alternate(keyword) | Self::LoopCondition(keyword) => Some(keyword),
            Self::Enclosing(_) | Self::RetainedGap(_) => None,
        }
    }

    fn limit(self) -> u32 {
        match self {
            Self::Alternate(keyword) | Self::LoopCondition(keyword) => keyword.start,
            Self::Enclosing(end) | Self::RetainedGap(end) => end,
        }
    }

    fn has_following(self) -> bool {
        self.keyword().is_some()
    }
}

struct ControlledBody<'ast> {
    statement: Stmt,
    span: Span,
    head: Span,
    leading: &'ast [Comment],
    shape: ControlledBodyShape,
    role: ControlledBodyRole,
    empty_block: EmptyBlock,
    mode: ControlledBodyContent,
    punctuation: StatementPunctuation,
    source_candidate: ContinuationBoundary,
    end: ControlledBodyEnd,
    keyword: Option<BodyKeyword>,
    annotation_tail: Option<ControlledBodyTail<'ast>>,
    punctuation_tail: Option<&'ast super::PunctuationTail<'ast>>,
}

/// The statement may consume a prefix while preserving an ignored source terminator.
struct ControlledBodyTail<'ast> {
    tail: ExpressionTail<'ast>,
    binding: CommentBinding,
}

impl<'ast> ControlledBody<'ast> {
    fn with_operator_tail(mut self, tail: Option<&'ast super::PunctuationTail<'ast>>) -> Self {
        self.punctuation_tail = tail;
        self
    }

    fn with_empty_block(mut self, empty: EmptyBlock) -> Self {
        self.empty_block = empty;
        self
    }

    fn with_enclosing_boundary(
        mut self,
        punctuation: StatementPunctuation,
        source: ContinuationBoundary,
    ) -> Self {
        self.source_candidate = source.for_child(self.span);
        if matches!(
            punctuation,
            StatementPunctuation::Canonical(Semicolons::Always)
                | StatementPunctuation::Source(_)
                | StatementPunctuation::SourcePacket
        ) {
            self.punctuation = punctuation;
        }
        self
    }
}

#[derive(Clone, Copy)]
enum ConditionPrefix {
    Canonical,
    Source { source: Span, mode: ContentMode },
}

enum ConditionHeader<'ast> {
    Canonical {
        keyword_end: u32,
        opening: u32,
        before_opening: &'ast [Comment],
    },
    Source(Span),
}

#[derive(Clone, Copy)]
struct ConditionLineSuffix<'ast> {
    comments: &'ast [Comment],
}

impl<'ast> ConditionLineSuffix<'ast> {
    fn new(comments: &'ast [Comment]) -> Option<Self> {
        let (last, prefix) = comments.split_last()?;
        (last.kind == CommentKind::Line
            && prefix
                .iter()
                .all(|comment| comment.kind == CommentKind::Block))
        .then_some(Self { comments })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConditionLayout {
    Breakable,
    Inline,
    SourceLines,
}

struct Condition<'ast> {
    header: ConditionHeader<'ast>,
    expression: Expr,
    position: ExpressionPosition,
    closing: u32,
    covered_close: Option<LineConstraint>,
    covered_continuation: Option<u32>,
    leading: &'ast [Comment],
    mode: ContentMode,
    layout: ConditionLayout,
    lint_line_end: Option<std::num::NonZeroU32>,
}

/// The keyword retains its source separator after its body has consumed a tail prefix.
#[derive(Clone, Copy)]
struct BodyKeyword {
    span: Span,
    preceding_line: Option<Comment>,
    following: CommentGap,
    adjacent: bool,
    line: bool,
    detached: Option<u32>,
    layout: CommentRunLayout,
}

struct ElseBoundary {
    keyword: Span,
    preceding_mode: ControlledBodyContent,
    enclosing_mode: ContentMode,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_if_statement(
        &mut self,
        node: IfStatement,
        punctuation: StatementPunctuation,
        source_candidate: ContinuationBoundary,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let consequent = node.consequent(ast);
        let alternate = node.alternate(ast);
        let boundary = alternate
            .map(|alternate| self.prepare_else_boundary(consequent, alternate))
            .transpose()?;
        if boundary
            .as_ref()
            .is_some_and(|boundary| boundary.enclosing_mode == ContentMode::Verbatim)
        {
            return self.format_verbatim_if_statement(node, punctuation, source_candidate, writer);
        }
        let condition = self.prepare_condition(
            node.test(ast),
            span.start + "if".len() as u32,
            consequent.span(ast).start,
        )?;
        let body = self.prepare_controlled_body(
            consequent,
            Span::new(span.start, condition.closing + 1),
            boundary
                .as_ref()
                .map_or(ControlledBodyEnd::Enclosing(span.end), |boundary| {
                    ControlledBodyEnd::Alternate(boundary.keyword)
                }),
            ControlledBodyRole::Body,
            boundary
                .as_ref()
                .map_or(ControlledBodyContent::Formatted, |boundary| {
                    boundary.preceding_mode
                }),
        );
        let body = if boundary.is_none() {
            body.with_enclosing_boundary(punctuation, source_candidate)
        } else {
            body
        };
        let keyword = body.keyword;
        let printed = writer.group(false, |writer| {
            writer.text("if");
            self.format_condition(condition, writer)?;
            self.format_controlled_body(body, writer)
        })?;
        let (Some(alternate), Some(keyword)) = (alternate, keyword) else {
            return Ok(printed);
        };
        self.format_body_keyword(keyword, "else", printed, writer)?;
        let body = self
            .prepare_controlled_body(
                alternate,
                keyword.span,
                ControlledBodyEnd::Enclosing(span.end),
                ControlledBodyRole::Alternate,
                ControlledBodyContent::Formatted,
            )
            .with_enclosing_boundary(punctuation, source_candidate);
        writer.group(false, |writer| self.format_controlled_body(body, writer))
    }

    fn format_verbatim_if_statement(
        &mut self,
        node: IfStatement,
        punctuation: StatementPunctuation,
        following: ContinuationBoundary,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let span = node.span(self.ast);
        let statement = StatementItem::Statement(Stmt::IfStatement(node));
        let has_terminator = self.statement_source_terminator(span).is_some();
        let unterminated_body = !has_terminator
            && matches!(
                self.statement_content(statement),
                StatementContent::Semicolon(_)
            );
        let punctuation = if unterminated_body {
            following.after_unterminated_body(self, punctuation, statement)?
        } else {
            punctuation
        };
        self.format_verbatim(span, writer)?;
        if unterminated_body {
            self.finish_statement(span.end, None, punctuation, writer)
        } else {
            Ok(StatementBoundary::SourceEnd {
                end: span.end,
                has_terminator,
            }
            .into())
        }
    }

    fn prepare_condition(
        &self,
        expression: Expr,
        keyword_end: u32,
        body_start: u32,
    ) -> Result<Condition<'ast>, FormatError> {
        self.prepare_condition_with_prefix(
            expression,
            keyword_end,
            body_start,
            ConditionPrefix::Canonical,
        )
    }

    fn prepare_condition_with_prefix(
        &self,
        expression: Expr,
        keyword_end: u32,
        body_start: u32,
        prefix: ConditionPrefix,
    ) -> Result<Condition<'ast>, FormatError> {
        let span = expression.span(self.ast);
        let head = Span::new(keyword_end, span.start);
        let Some((opening, leading)) = self.source_delimiter(head, b'(') else {
            return Err(FormatError::unsupported(
                "condition opening boundary",
                None,
                head,
            ));
        };
        let tail = Span::new(span.end, body_start);
        let Some((closing, trailing)) = self.source_delimiter(tail, b')') else {
            return Err(FormatError::unsupported(
                "condition closing boundary",
                None,
                tail,
            ));
        };
        let lint_line_end = self.lint_control_header_line_end(keyword_end, body_start);
        let (header, leading, leading_mode, inline) = match prefix {
            ConditionPrefix::Canonical => {
                let split = leading.partition_point(|comment| comment.span.end <= opening);
                let (before_opening, leading) = leading.split_at(split);
                let mode = if !self.has_suppression {
                    ContentMode::Formatted
                } else if self.content_mode(before_opening) == ContentMode::Verbatim
                    && self
                        .comment_binding(before_opening, head, Some(span))
                        .allows_relocation(Some(span))
                {
                    // The ignore's content owner is independent of the opener's comments.
                    ContentMode::Verbatim
                } else {
                    self.content_mode(leading)
                };
                let inline = before_opening.is_empty()
                    && leading.is_empty()
                    && trailing.is_empty()
                    && self.condition_is_inline(expression)
                    && lint_line_end.is_none();
                let header = ConditionHeader::Canonical {
                    keyword_end,
                    opening,
                    before_opening,
                };
                (header, leading, mode, inline)
            }
            ConditionPrefix::Source { source, mode } => {
                (ConditionHeader::Source(source), &[][..], mode, false)
            }
        };
        let mode = if !self.has_suppression || leading_mode == ContentMode::Verbatim {
            leading_mode
        } else {
            self.trailing_content_mode(Span::new(span.end, closing), true)
        };
        let covered_close = self
            .lint_line_at(closing)
            .filter(|line| line.start < span.end && body_start < line.end);
        let wrapped = covered_close.filter(|line| opening < line.start);
        let covered_continuation = wrapped
            .filter(|_| {
                mode == ContentMode::Formatted
                    && leading.is_empty()
                    && !self.has_suppression_in(span)
            })
            .map(|line| line.start);
        Ok(Condition {
            header,
            expression,
            position: ExpressionPosition::ControlCondition(ControlCondition::Test),
            closing,
            covered_close: covered_close.map(|_| LineConstraint::SameLine),
            covered_continuation,
            leading,
            mode: if wrapped.is_some() {
                // A break inside the wrapped test can move the body off its covered line.
                ContentMode::Verbatim
            } else {
                mode
            },
            layout: if inline {
                ConditionLayout::Inline
            } else {
                ConditionLayout::Breakable
            },
            lint_line_end,
        })
    }

    /// The first value a released pair would expose to the grammar header.
    fn released_condition_suppression(&self, condition: &Condition<'ast>) -> Option<Span> {
        if !self.has_suppression || !matches!(condition.header, ConditionHeader::Canonical { .. }) {
            return None;
        }
        let outer = condition.expression.span(self.ast);
        let mut expression = condition.expression;
        let context = ExpressionContext::at(condition.position).with_content_mode(condition.mode);
        while let ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(expression) {
            let (value, _) = self.source_parentheses_head_operand(pair, context)?;
            let inner = value.span(self.ast);
            if self.has_suppression_in(Span::new(outer.start, inner.start)) {
                return Some(inner);
            }
            expression = value;
        }
        None
    }

    fn condition_is_inline(&self, expression: Expr) -> bool {
        let content = self.expression_content(expression);
        if content.has_parentheses_comments() {
            return false;
        }
        let mut expression = content.expression;
        let mut negations = 0;
        while negations < 2 {
            let ExprData::UnaryExpression(unary) = self.ast.expr_data(expression) else {
                break;
            };
            if unary.operator(self.ast) != UnaryOperator::LogicalNot {
                break;
            }
            expression = self.expression_content(unary.argument(self.ast)).expression;
            negations += 1;
        }
        negations != 0
            && matches!(
                self.ast.expr_data(expression),
                ExprData::LogicalExpression(_)
            )
    }

    fn format_condition(
        &mut self,
        condition: Condition<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_condition_with_suffix(condition, None, writer)
    }

    fn format_condition_line_suffix(
        &mut self,
        suffix: ConditionLineSuffix<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let pending = self.comments.claim_pending(suffix.comments)?;
        let Some((line, prefix)) = pending.split_last() else {
            return Ok(());
        };
        if !prefix.is_empty() {
            self.format_comment_run(prefix, CommentRunLayout::Source, writer)?;
        }
        writer.line_suffix(|writer| {
            writer.space();
            writer.text(self.source(line.span).trim_end());
            Ok(())
        })
    }

    fn format_control_header_gap(
        &mut self,
        comments: &'ast [Comment],
        start: u32,
        next: u32,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if let Some(&last) = comments.last() {
            let pending = self.comments.claim_pending(comments)?;
            self.format_comment_run(pending, CommentRunLayout::SourceAfter(start), writer)?;
            self.comment_gap_after(last, next, writer);
        } else {
            self.line_constraint(start, next)
                .write(writer, FlatSeparator::Space, Writer::space);
        }
        Ok(())
    }

    fn format_lint_header_gap(
        &mut self,
        span: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let gap = self.format_delimited_source_gap(
            span,
            crate::formatter::suppression::DelimitedFollowing::Node,
            writer,
        )?;
        self.source_line_constraint(gap.end, span.end)
            .write(writer, FlatSeparator::Space, |_| {});
        Ok(())
    }

    fn format_covered_condition_test(
        &mut self,
        expression: Expr,
        covered_start: u32,
        writer: &mut Writer<'ast>,
    ) -> Result<bool, FormatError> {
        let continuations = self.covered_binary_continuations(expression, covered_start);
        if continuations.is_empty() {
            return Ok(false);
        }
        let span = expression.span(self.ast);
        let mut start = span.start;
        for continuation in continuations {
            // The condition owns indentation between operands. Retain the
            // spelling of the operands and the lines that carry their diagnostics.
            self.format_remaining_verbatim(Span::new(start, continuation.start), writer)?;
            writer.literal_line_with_indent();
            start = continuation.end;
        }
        self.format_remaining_verbatim(Span::new(start, span.end), writer)?;
        Ok(true)
    }

    fn format_condition_with_suffix(
        &mut self,
        condition: Condition<'ast>,
        suffix: Option<ConditionLineSuffix<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let Condition {
            header,
            expression,
            position,
            closing,
            covered_close,
            covered_continuation,
            leading,
            mode,
            layout,
            lint_line_end,
        } = condition;
        let inline = layout == ConditionLayout::Inline;
        let retain_frame_lines = layout == ConditionLayout::SourceLines;
        let span = expression.span(self.ast);
        let (opening_constraint, covered_contents) = match header {
            ConditionHeader::Source(source) => {
                let opening = self
                    .format_delimited_source_gap(
                        source,
                        crate::formatter::suppression::DelimitedFollowing::Node,
                        writer,
                    )?
                    .following;
                (opening, None)
            }
            ConditionHeader::Canonical {
                keyword_end,
                opening,
                before_opening,
            } => {
                if retain_frame_lines {
                    self.format_lint_header_gap(Span::new(keyword_end, opening), writer)?;
                } else {
                    self.format_control_header_gap(before_opening, keyword_end, opening, writer)?;
                }
                writer.text("(");
                let first = leading
                    .first()
                    .map_or(span.start, |comment| comment.span.start.max(opening + 1));
                let covered_line = self.lint_line_at(opening);
                let constraint = if retain_frame_lines
                    || covered_line.is_some()
                    || lint_line_end.is_some_and(|end| opening < end.get())
                {
                    self.source_line_constraint(opening + 1, first)
                } else {
                    self.line_constraint(opening + 1, first)
                };
                let covered = covered_line
                    .filter(|line| closing < line.end)
                    .map(|_| Span::new(opening + 1, closing));
                (constraint, covered)
            }
        };
        let write_operand = |formatter: &mut Self, writer: &mut Writer<'ast>| {
            let leading = formatter.comments.claim_pending(leading)?;
            let tail = if matches!(
                position,
                ExpressionPosition::ControlCondition(ControlCondition::Test)
            ) && suffix.is_none()
                && let Some(line) = covered_continuation
                && formatter.format_covered_condition_test(expression, line, writer)?
            {
                None
            } else {
                formatter.format_expression_with_leading_comments(
                    expression,
                    NodeHead {
                        comments: leading,
                        content_start: span.start,
                        layout: CommentRunLayout::GroupedLeading(span.start),
                        gap_end: None,
                    },
                    ExpressionContext::at(position)
                        .with_content_mode(mode)
                        .with_tail_owner(TailOwner::ParentOperation),
                    writer,
                )?
            };
            let tail = formatter.capture_expression_tail(Span::new(span.end, closing), tail)?;
            let last = tail.as_ref().and_then(|tail| tail.comments.last());
            let end = last.map_or(span.end, |comment| comment.span.end);
            formatter.format_expression_tail(tail, writer)?;
            Ok::<_, FormatError>((
                end,
                last.is_some_and(|comment| comment.kind == CommentKind::Line),
            ))
        };
        if let Some(contents) = covered_contents.filter(|_| suffix.is_none()) {
            // A line directive covers the complete test. Its optional breaks
            // cannot change which tokens share the source line.
            let (_, written) = self.try_flat_candidate(writer, write_operand, |_| true)?;
            if !written {
                self.format_remaining_verbatim(contents, writer)?;
            }
            writer.text(")");
            return Ok(());
        }
        if let Some(suffix) = suffix {
            self.format_condition_line_suffix(suffix, writer)?;
        }
        writer.group(suffix.is_some(), |writer| {
            let mut write_contents = |writer: &mut Writer<'ast>| {
                if !inline {
                    opening_constraint.write_breakable(writer, FlatSeparator::Empty);
                }
                write_operand(self, writer)
            };
            let (end, line_comment) = if inline {
                write_contents(writer)?
            } else {
                writer.indent(write_contents)?
            };
            if !inline {
                let closing_gap = covered_close.unwrap_or_else(|| {
                    if retain_frame_lines
                        || lint_line_end.is_some_and(|line_end| end <= line_end.get())
                    {
                        self.source_line_constraint(end, closing)
                    } else {
                        self.line_constraint(end, closing)
                    }
                });
                closing_gap.write(writer, FlatSeparator::Empty, |writer| {
                    if line_comment {
                        writer.hard_line();
                    } else {
                        writer.soft_line();
                    }
                });
            }
            writer.text(")");
            Ok(())
        })
    }

    fn prepare_controlled_body(
        &self,
        statement: Stmt,
        head: Span,
        end: ControlledBodyEnd,
        role: ControlledBodyRole,
        trailing_mode: ControlledBodyContent,
    ) -> ControlledBody<'ast> {
        let span = statement.span(self.ast);
        let leading = self.source_comments_in_range(Span::new(head.end, span.start));
        let data = self.ast.stmt_data(statement);
        let shape = match data {
            StmtData::EmptyStatement(_) => ControlledBodyShape::Empty,
            StmtData::BlockStatement(_) => ControlledBodyShape::Block,
            StmtData::IfStatement(_) if matches!(role, ControlledBodyRole::Alternate) => {
                ControlledBodyShape::ElseIf
            }
            _ if matches!(role, ControlledBodyRole::Label) => ControlledBodyShape::Label,
            _ => ControlledBodyShape::Single,
        };
        let needs_source_tail = self.has_suppression
            || self.has_target_annotations
            || !self.diagnostic_lines.is_empty();
        let needs_comment_tail = (!matches!(shape, ControlledBodyShape::Block)
            || end.has_following())
            && !self.ast.comments().is_empty();
        let content_end = if needs_source_tail || needs_comment_tail {
            self.statement_content_end(StatementItem::Statement(statement))
        } else {
            span.end
        };
        let leading_mode = self.content_mode(leading);
        let mode = match (trailing_mode, leading_mode) {
            (ControlledBodyContent::SourceNode, _) => ControlledBodyContent::SourceNode,
            (_, ContentMode::Verbatim) => ControlledBodyContent::Verbatim,
            _ => trailing_mode,
        };
        let annotation_tail = if needs_comment_tail || self.has_suppression {
            self.prepare_controlled_body_tail(span, content_end, end, shape)
        } else {
            None
        };
        let mut body = ControlledBody {
            statement,
            span,
            head,
            leading,
            shape,
            role,
            empty_block: EmptyBlock::Expanded,
            mode,
            punctuation: StatementPunctuation::Canonical(self.options.semicolons),
            source_candidate: ContinuationBoundary::End,
            end,
            keyword: None,
            annotation_tail,
            punctuation_tail: None,
        };
        if let Some(span) = end.keyword() {
            let detached = self.detach_alternate_comment_run(&mut body);
            let keyword = self.prepare_body_keyword(&body, span, detached);
            if self.options.semicolons == Semicolons::AsNeeded
                && keyword.detached.is_none()
                && keyword.preceding_line.is_none()
                && matches!(
                    keyword.following,
                    CommentGap::Source(LineConstraint::SameLine)
                )
                && self.line_breaks(content_end, span.start) == 0
            {
                // Neither the line comment tail nor the constrained gap supplies ASI.
                body.punctuation = StatementPunctuation::Canonical(Semicolons::Always);
            }
            body.keyword = Some(keyword);
            body = self.with_controlled_body_keyword_fence(body, span);
            if self
                .diagnostic_lines
                .owns_statement_terminator(body.span.end)
                && let Some(terminator) = self.statement_source_terminator(body.span)
            {
                body.punctuation = StatementPunctuation::Source(terminator);
            }
        }
        body
    }

    fn detach_alternate_comment_run(&self, body: &mut ControlledBody<'ast>) -> Option<u32> {
        if !matches!(body.end, ControlledBodyEnd::Alternate(_))
            || !matches!(body.shape, ControlledBodyShape::Single)
            || body.mode != ControlledBodyContent::Formatted
        {
            return None;
        }
        let tail = body.annotation_tail.as_mut()?;
        if !tail.binding.allows_relocation(None) {
            return None;
        }
        let index = tail.tail.comments.iter().position(|comment| {
            comment.kind == CommentKind::Block
                && self.line_breaks(comment.span.start, comment.span.end) != 0
        })?;
        let start = tail.tail.comments[index].span.start;
        if self.lint_line_at(start).is_some() {
            return None;
        }
        // The multiline suffix belongs to the keyword join outside the body group.
        tail.tail.comments = &tail.tail.comments[..index];
        if index == 0 {
            body.annotation_tail = None;
        }
        Some(start)
    }

    fn with_controlled_body_keyword_fence(
        &self,
        mut body: ControlledBody<'ast>,
        keyword: Span,
    ) -> ControlledBody<'ast> {
        if body.span.end <= keyword.start {
            body.source_candidate = ContinuationBoundary::Following {
                kind: FollowingSyntax::Keyword,
                source: self.statement_source_terminator(body.span),
            };
        }
        body
    }

    /// A trailing source run keeps the same owner across a moved semicolon.
    /// Ordinary runs can follow the compound group; bound runs keep their
    /// original source boundary and the keyword consumes its own pending tail.
    fn prepare_controlled_body_tail(
        &self,
        statement: Span,
        content_end: u32,
        end: ControlledBodyEnd,
        shape: ControlledBodyShape,
    ) -> Option<ControlledBodyTail<'ast>> {
        let limit = match end {
            ControlledBodyEnd::Enclosing(_) => self.ast.source().len() as u32,
            _ => end.limit(),
        };
        let comments = self.source_comments_in_range(Span::new(content_end, limit));
        let mut previous = content_end;
        let mut count = 0;
        for &comment in comments {
            let gap = self.source(Span::new(previous, comment.span.start));
            if !gap.chars().all(|character| {
                character == ';'
                    || is_source_whitespace(character)
                        && !matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}')
            }) {
                break;
            }
            previous = comment.span.end;
            count += 1;
            if comment.kind == CommentKind::Line {
                break;
            }
        }
        let comments = &comments[..count];
        let last = comments.last()?;
        let binding = self.comment_binding(comments, Span::new(content_end, last.span.end), None);
        let comments = if binding.allows_relocation(None) {
            self.ordinary_controlled_body_tail(comments, statement, end)
        } else {
            let count = comments.partition_point(|comment| comment.span.start < end.limit());
            &comments[..count]
        };
        if comments.is_empty()
            || matches!(shape, ControlledBodyShape::Block)
                && !end.has_following()
                && self.content_mode(comments) != ContentMode::Verbatim
        {
            return None;
        }
        Some(ControlledBodyTail {
            tail: ExpressionTail {
                source_end: content_end,
                comments,
            },
            binding,
        })
    }

    fn ordinary_controlled_body_tail(
        &self,
        comments: &'ast [Comment],
        statement: Span,
        end: ControlledBodyEnd,
    ) -> &'ast [Comment] {
        if end.has_following() {
            return comments;
        }
        let Some(terminator) = self.statement_source_terminator(statement) else {
            return comments;
        };
        let split = comments.partition_point(|comment| comment.span.end <= terminator.start);
        let after = &comments[split..];
        let Some(last) = after.last() else {
            return comments;
        };
        if last.kind != CommentKind::Block
            || !after.iter().any(|comment| {
                comment.kind == CommentKind::Block
                    && self.line_breaks(comment.span.start, comment.span.end) != 0
            })
        {
            return comments;
        }
        // An exterior multiline block leads the next statement when its
        // closing line continues into that statement. An internal packet
        // stays with this body across the canonical semicolon.
        let following = self.ast.source()[last.span.end as usize..]
            .char_indices()
            .find(|(_, character)| !is_source_whitespace(*character))
            .map_or(self.ast.source().len() as u32, |(offset, _)| {
                last.span.end + offset as u32
            });
        if self.line_breaks(last.span.end, following) != 0 {
            return comments;
        }
        &comments[..split]
    }

    fn format_controlled_body(
        &mut self,
        body: ControlledBody<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let ControlledBody {
            statement,
            span,
            head,
            leading,
            shape,
            role,
            empty_block,
            mode,
            punctuation,
            source_candidate,
            end,
            ref annotation_tail,
            punctuation_tail,
            ..
        } = body;
        let head_end = head.end;
        let trailing_limit = body
            .keyword
            .and_then(|keyword| keyword.detached)
            .unwrap_or(end.limit());
        let first = leading
            .first()
            .map_or(span.start, |comment| comment.span.start);
        let constraint = self.token_gap_constraint(head_end, first);
        let leading_line = leading.first().is_some_and(|comment| {
            self.line_breaks(head_end, comment.span.start) != 0
                || !matches!(role, ControlledBodyRole::Label)
                    && self.line_breaks(comment.span.start, comment.span.end) != 0
        });
        let adjacent = matches!(
            shape,
            ControlledBodyShape::Block | ControlledBodyShape::ElseIf | ControlledBodyShape::Label
        );
        let empty = matches!(shape, ControlledBodyShape::Empty);
        let formatted = mode == ControlledBodyContent::Formatted;
        let compact_head = punctuation_tail.is_none()
            && matches!(
                (shape, empty_block),
                (ControlledBodyShape::Block, EmptyBlock::Compact)
            )
            && formatted
            && leading.first().is_some_and(|comment| {
                comment.kind == CommentKind::Block
                    && self.line_breaks(head_end, comment.span.start) == 0
                    && self.line_breaks(comment.span.start, comment.span.end) == 0
            })
            && leading
                .iter()
                .all(|comment| self.line_breaks(comment.span.start, comment.span.end) == 0)
            && leading
                .windows(2)
                .all(|pair| self.line_breaks(pair[0].span.end, pair[1].span.start) == 0)
            && self
                .comment_binding(leading, Span::new(head_end, span.start), None)
                .allows_relocation(None)
            && matches!(self.ast.stmt_data(statement), StmtData::BlockStatement(block)
                if !super::statement_body_has_items(self.ast, None, block.body(self.ast)));
        let inline_head = empty && formatted && !matches!(constraint, LineConstraint::NewLine(_));
        let write_gap = |constraint: LineConstraint,
                         leading_line: bool,
                         has_operator_head: bool,
                         writer: &mut Writer<'ast>| {
            let flat = if empty && leading.is_empty() && !has_operator_head {
                FlatSeparator::Empty
            } else {
                FlatSeparator::Space
            };
            constraint.write(writer, flat, |writer| {
                if empty && formatted {
                    if !leading.is_empty() || has_operator_head {
                        writer.space();
                    }
                } else if leading_line {
                    writer.hard_line();
                } else if empty && leading.is_empty() {
                } else if adjacent {
                    writer.space();
                } else {
                    writer.line();
                }
            });
        };
        let mut write_body = |writer: &mut Writer<'ast>| {
            if let Some(tail) = punctuation_tail {
                debug_assert!(tail.destination() == super::PunctuationDestination::ControlledBody);
                let (headed, ()) = writer.record_with_value(|writer| {
                    write_gap(LineConstraint::Unconstrained, false, true, writer);
                    self.format_deferred_operator_head(tail, first, writer);
                    Ok::<_, FormatError>(())
                })?;
                if let Some(group) = tail.flat_group() {
                    let (ordinary, ()) = writer.record_with_value(|writer| {
                        write_gap(constraint, leading_line, false, writer);
                        Ok::<_, FormatError>(())
                    })?;
                    writer.if_break_doc(ConditionTarget::Group(group), ordinary, headed);
                } else {
                    writer.write_fragment(headed);
                }
            } else {
                write_gap(constraint, leading_line, false, writer);
            }
            let leading = self.comments.claim_pending(leading)?;
            let layout = StatementLayout {
                punctuation_destination: super::PunctuationDestination::Local,
                start: ExpressionStart::StatementBody,
                string_statement: StringStatement::Bare,
                empty_block,
                control_header: Some(match end {
                    ControlledBodyEnd::LoopCondition(keyword) => Span::new(head.start, keyword.end),
                    _ => head,
                }),
                source_candidate: if matches!(
                    punctuation,
                    StatementPunctuation::Canonical(Semicolons::AsNeeded)
                ) {
                    source_candidate
                } else {
                    ContinuationBoundary::End
                },
            };
            let head = NodeHead {
                comments: leading,
                content_start: span.start,
                layout: if compact_head {
                    CommentRunLayout::InlineLeading(span.start)
                } else if matches!(shape, ControlledBodyShape::Block) {
                    CommentRunLayout::Source
                } else if inline_head {
                    CommentRunLayout::InlineLeading(span.start)
                } else {
                    CommentRunLayout::GroupedLeading(span.start)
                },
                gap_end: if matches!(shape, ControlledBodyShape::Block) && !compact_head {
                    leading.last().map(|_| span.start)
                } else {
                    None
                },
            };
            let mut printed = if mode == ControlledBodyContent::SourceNode {
                self.format_node_head(head, layout.start, writer)?;
                self.format_verbatim_statement(
                    span,
                    VerbatimContent::SourceNode,
                    punctuation,
                    writer,
                )?
            } else {
                let mode = if formatted {
                    ContentMode::Formatted
                } else {
                    ContentMode::Verbatim
                };
                self.format_statement(statement, layout, mode, head, punctuation, writer)?
            };
            if let Some(tail) = annotation_tail
                && let Some(last) = tail.tail.comments.last()
                && last.span.end > printed.boundary.end()
            {
                printed.pending = self.capture_expression_tail(
                    Span::new(
                        tail.tail.source_end.max(printed.boundary.end()),
                        last.span.end,
                    ),
                    printed.pending,
                )?;
                if !tail.binding.allows_relocation(None) && !end.has_following() {
                    printed = self.flush_statement_tail(printed, writer)?.into();
                }
            }
            if end.has_following() {
                let line_tail = printed.pending.as_ref().is_some_and(|tail| {
                    tail.comments
                        .iter()
                        .any(|comment| comment.kind == CommentKind::Line)
                });
                if line_tail {
                    writer.break_parent();
                } else {
                    printed = self.flush_statement_tail(printed, writer)?.into();
                }
            }
            if printed.pending.is_some() {
                return Ok(printed);
            }
            let limit = trailing_limit.max(printed.boundary.end());
            self.format_statement_tail(
                &mut printed,
                span.end,
                limit,
                end.has_following(),
                None,
                writer,
            )?;
            Ok(printed)
        };
        if matches!(shape, ControlledBodyShape::Block) || adjacent && !leading_line || empty {
            write_body(writer)
        } else {
            writer.indent(write_body)
        }
    }

    fn prepare_else_boundary(
        &self,
        consequent: Stmt,
        alternate: Stmt,
    ) -> Result<ElseBoundary, FormatError> {
        let gap = Span::new(
            consequent.span(self.ast).end,
            alternate.span(self.ast).start,
        );
        let Some(start) = self.find_source_token(gap, "else") else {
            return Err(FormatError::unsupported("else boundary", None, gap));
        };
        let mut boundary = ElseBoundary {
            keyword: Span::new(start, start + "else".len() as u32),
            preceding_mode: ControlledBodyContent::Formatted,
            enclosing_mode: ContentMode::Formatted,
        };
        let Some(tail) = self.prepare_statement_suppression_tail(
            StatementItem::Statement(consequent),
            start,
            StatementTailRelation::Keyword,
        ) else {
            return Ok(boundary);
        };
        boundary.enclosing_mode = tail.modes.enclosing;
        if tail.modes.current == ContentMode::Verbatim {
            boundary.preceding_mode = ControlledBodyContent::SourceNode;
            let comments = self.source_comments_in_range(Span::new(gap.start, start));
            let block = matches!(self.ast.stmt_data(consequent), StmtData::BlockStatement(_));
            if self
                .suppressed_comment_runs(comments, start)
                .any(|(run, _)| {
                    block
                        || run.last().is_some_and(|last| {
                            self.source_line_breaks(run[0].span.start, last.span.end) != 0
                        })
                })
            {
                boundary.enclosing_mode = ContentMode::Verbatim;
            }
        }
        Ok(boundary)
    }

    fn prepare_body_keyword(
        &self,
        body: &ControlledBody<'ast>,
        span: Span,
        detached: Option<u32>,
    ) -> BodyKeyword {
        let tail = body.annotation_tail.as_ref();
        let last = tail.and_then(|tail| tail.tail.comments.last());
        let source_end = last.map_or(body.span.end, |comment| comment.span.end);
        let gap = Span::new(
            detached.unwrap_or(body.span.end.max(source_end)),
            span.start,
        );
        let comments = self.source_comments_in_range(gap);
        let lint_lines = self.has_lint_line_directives()
            && (self.has_line_directive_in(gap)
                || self.lint_line_intersects(Span::new(source_end, span.end)));
        let preceding_line = last.copied().filter(|comment| {
            comment.kind == CommentKind::Line
                && (comment.span.end > body.span.end
                    || tail.is_some_and(|tail| tail.binding.allows_relocation(None)))
        });
        let following = if lint_lines {
            let end = comments
                .last()
                .map_or(source_end, |comment| comment.span.end);
            CommentGap::Source(self.source_line_constraint(end, span.start))
        } else if comments.is_empty() && preceding_line.is_some() {
            CommentGap::LineComment
        } else {
            // Canonical punctuation is emitted before this tail, so the last
            // comment supplies the keyword's line constraint.
            self.prepare_comment_boundary(comments, source_end, span.start)
                .gap()
        };
        let adjacent = matches!(body.shape, ControlledBodyShape::Block);
        let line = if let Some(last) = comments.last() {
            self.line_breaks(last.span.end, span.start) != 0
                || detached.is_some() && last.span.end < body.span.end
        } else {
            !adjacent || last.is_some_and(|last| self.line_breaks(last.span.end, span.start) != 0)
        };
        BodyKeyword {
            span,
            preceding_line,
            following,
            adjacent,
            line,
            detached,
            layout: if detached.is_some()
                && !lint_lines
                && self
                    .comment_binding(comments, gap, None)
                    .allows_relocation(None)
            {
                CommentRunLayout::Lines
            } else {
                CommentRunLayout::Source
            },
        }
    }

    fn format_body_keyword(
        &mut self,
        keyword: BodyKeyword,
        text: &'static str,
        printed: PrintedStatement<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let printed = self.flush_statement_tail(printed, writer)?;
        let start = keyword
            .detached
            .map_or(printed.end(), |start| printed.end().min(start));
        let span = Span::new(start, keyword.span.start);
        let comments = self.comments.between(span)?;
        if let Some(first) = comments.first() {
            let first = first.span.start;
            let source_end = span.start;
            let binding = self.comment_binding(comments, span, None);
            if keyword.detached.is_some() {
                writer.hard_line();
            } else if let Some(comment) = keyword
                .preceding_line
                .filter(|comment| comment.span.end == source_end)
            {
                self.comment_gap_after(comment, first, writer);
            } else {
                self.line_constraint(source_end, first).write(
                    writer,
                    FlatSeparator::Space,
                    |writer| {
                        if !binding.allows_relocation(None) {
                            self.comment_gap(source_end, first, writer);
                        } else {
                            let breaks = self.line_breaks(source_end, first);
                            if keyword.adjacent && breaks == 0 {
                                writer.space();
                            } else {
                                writer.hard_line();
                                if breaks == 2 {
                                    writer.hard_line();
                                }
                            }
                        }
                    },
                );
            }
            self.comments.claim(comments)?;
            self.format_comment_run(comments, keyword.layout, writer)?;
        }
        let following = if !keyword.following.requires_line()
            && comments
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Line)
        {
            CommentGap::LineComment
        } else {
            keyword.following
        };
        following
            .constraint()
            .write(writer, FlatSeparator::Space, |writer| {
                if keyword.line {
                    writer.hard_line();
                } else {
                    writer.space();
                }
            });
        writer.text(text);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::{assert_output_after_claims, with_statement_claims};

    #[test]
    fn source_loop_statements() {
        let source = "for (; // eslint-disable-next-line\ncheck(  key  );) { /* body */ work(); }";
        assert_output_after_claims(source, "check(  key  )");

        let source = "for (; /* c8 ignore next */ check(  key  );) step(/* reason */ value);";
        assert_output_after_claims(source, "check(  key  )");
    }

    #[test]
    fn protected_loop_bodies() {
        let source =
            "for (const key in object) /* prettier-ignore */ { /* inside */ work(  key  ); }";
        assert_output_after_claims(source, "work(  key  )");

        let source =
            "for (const entry of list) /* prettier-ignore */ { save(  entry  ); /* tail */ }";
        assert_output_after_claims(source, "save(  entry  )");
    }

    #[test]
    fn dangling_loop_body_comments() {
        let source = "for (;;) {   /* prettier-ignore */   /* end */ }";
        assert_output_after_claims(source, "{   ");
    }

    #[test]
    fn condition_comment_owners() {
        let source = "if /* ( */ (/* prettier-ignore */ check(  value  ) /* ) */) work();";
        with_statement_claims(source, |f, stmt| {
            let StmtData::IfStatement(node) = f.ast.stmt_data(stmt) else {
                panic!()
            };
            let condition = f
                .prepare_condition(
                    node.test(f.ast),
                    2,
                    node.consequent(f.ast).span(f.ast).start,
                )
                .unwrap();
            let ConditionHeader::Canonical { opening, .. } = condition.header else {
                panic!()
            };
            assert_eq!(opening, source.find("(/* prettier-ignore").unwrap() as u32);
            assert_eq!(condition.closing, source.find(") work").unwrap() as u32);
            assert!(condition.mode == ContentMode::Verbatim);
        });
        assert_output_after_claims(source, "check(  value  )");
    }

    #[test]
    fn controlled_body_head() {
        let source = "if (ready) /* first */ /* prettier-ignore */ work(  value  );";
        with_statement_claims(source, |f, stmt| {
            let StmtData::IfStatement(node) = f.ast.stmt_data(stmt) else {
                panic!()
            };
            let body = f.prepare_controlled_body(
                node.consequent(f.ast),
                Span::new(0, source.find(')').unwrap() as u32 + 1),
                ControlledBodyEnd::Enclosing(node.span(f.ast).end),
                ControlledBodyRole::Body,
                ControlledBodyContent::Formatted,
            );
            assert!(body.mode == ControlledBodyContent::Verbatim);
            assert_eq!(body.leading.len(), 2);
        });
        assert_output_after_claims(source, "work(  value  )");
    }

    #[test]
    fn else_keyword_ownership() {
        let source =
            "if (ready) { work(  x  ); } /* else */ /* prettier-ignore */ else fallback();";
        with_statement_claims(source, |f, stmt| {
            let StmtData::IfStatement(node) = f.ast.stmt_data(stmt) else {
                panic!()
            };
            let boundary = f
                .prepare_else_boundary(node.consequent(f.ast), node.alternate(f.ast).unwrap())
                .unwrap();
            assert_eq!(boundary.keyword.start, source.rfind("else").unwrap() as u32);
            assert!(boundary.enclosing_mode == ContentMode::Verbatim);
        });
    }

    #[test]
    fn controlled_body_keyword_tail() {
        let source = "if (ready) work(); /* before */ // note\nelse fallback();";
        with_statement_claims(source, |f, stmt| {
            let StmtData::IfStatement(node) = f.ast.stmt_data(stmt) else {
                panic!()
            };
            let keyword = f
                .prepare_else_boundary(node.consequent(f.ast), node.alternate(f.ast).unwrap())
                .unwrap()
                .keyword;
            let body = f.prepare_controlled_body(
                node.consequent(f.ast),
                Span::new(0, source.find(')').unwrap() as u32 + 1),
                ControlledBodyEnd::Alternate(keyword),
                ControlledBodyRole::Body,
                ControlledBodyContent::Formatted,
            );
            let tail = body.annotation_tail.unwrap();
            assert_eq!(tail.tail.comments.len(), 2);
            assert!(body.keyword.unwrap().preceding_line.is_some());
        });
        assert_output_after_claims(source, "fallback()");
    }
}
