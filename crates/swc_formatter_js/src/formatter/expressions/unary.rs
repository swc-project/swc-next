//! Prefix and postfix operators with explicitly owned operand boundaries.

use swc_next_ecma_ast::{
    Comment, CommentKind, Expr, ExprData, GetSpan, Span, UnaryExpression, UnaryOperator,
    UpdateExpression,
};

use super::binary::BinaryLike;
use super::parentheses::{
    ExpressionContent, PreparedAnnotationParentheses, PreparedExpressionPlan,
};
use super::targets::SourceTarget;
use super::{
    CoveredItemEnd, EmittedHeadBinding, ExpressionContext, ExpressionOutput, ExpressionPosition,
    Formatter, OperandIndent, ParenthesesOwner, ResolvedExpressionHead, SourceTailOwner,
};
use crate::formatter::comments::{
    CommentBinding, CommentRoles, CommentRunLayout, ExpressionTail, NodeHead,
};
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::lint_lines::{CommentDirective, LintLineDirective};
use crate::formatter::source::is_source_whitespace;
use crate::formatter::suppression::ContentMode;
use crate::{FormatError, document::Writer};

struct UnaryOperandTail<'ast> {
    binary: BinaryLike,
    tail: ExpressionTail<'ast>,
}

struct PreparedUnaryOperandHead<'ast> {
    resolved: ResolvedExpressionHead<'ast>,
    released: Option<ResolvedExpressionHead<'ast>>,
}

struct UnaryOperandSource<'ast> {
    content: super::parentheses::ExpressionContent,
    context: ExpressionContext<'ast>,
    argument_span: Span,
    leading: &'ast [Comment],
    trailing: &'ast [Comment],
    leading_end: u32,
    has_boundary_comments: bool,
    preserve_signed_operand_lines: bool,
}

impl UnaryOperandSource<'_> {
    fn content(&self) -> super::parentheses::ExpressionContent {
        // Reuse the prepared view without selecting source parentheses again.
        super::parentheses::ExpressionContent {
            expression: self.content.expression,
            data: self.content.data,
            parentheses: self.content.parentheses,
        }
    }
}

/// One actual unary owner shares its immutable operand plan with its RHS boundary.
pub(super) struct PreparedUnaryOperand<'ast> {
    owner: UnaryExpression,
    mode: ContentMode,
    head_scope: Option<super::parentheses::HeadScopeOwner>,
    source: UnaryOperandSource<'ast>,
    head: Option<PreparedUnaryOperandHead<'ast>>,
    tail: Option<UnaryOperandTail<'ast>>,
    annotation: Option<PreparedAnnotationParentheses>,
}

struct PreparedLintUnaryOperand<'ast> {
    owner: UnaryExpression,
    source: UnaryOperandSource<'ast>,
    line: Span,
}

impl PreparedUnaryOperand<'_> {
    pub(super) fn matches_owner(
        &self,
        unary: UnaryExpression,
        context: ExpressionContext<'_>,
    ) -> bool {
        self.owner == unary
            && self.mode == context.content_mode
            && self.head_scope == context.head_placement.scope
    }

    pub(super) fn formatted_layout_body(&self) -> Option<&ExpressionContent> {
        if self.source.context.content_mode != ContentMode::Formatted {
            return None;
        }
        if let Some(frame) = &self.annotation {
            return Some(frame.layout_body());
        }
        (self.head.is_some()
            && !matches!(
                self.source.content.data,
                ExprData::ParenthesizedExpression(_)
            ))
        .then_some(&self.source.content)
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn prepare_unary_operand(
        &self,
        unary: UnaryExpression,
        context: ExpressionContext<'ast>,
    ) -> Result<Option<&'ast PreparedUnaryOperand<'ast>>, FormatError> {
        let span = unary.span(self.ast);
        // Sensitive diagnostics keep source enclosure preparation with the renderer.
        if context.content_mode != ContentMode::Formatted
            || self.diagnostic_range_is_sensitive(span)
        {
            return Ok(None);
        }
        let operator_end = span.start + unary.operator(self.ast).as_str().len() as u32;
        let packet = self.source_comments_in_range(Span::new(operator_end, span.end));
        if packet.is_empty() {
            return Ok(None);
        }
        let source = self.prepare_unary_operand_source(unary);
        if source.preserve_signed_operand_lines {
            return Ok(None);
        }
        let head = self.prepare_unary_operand_head(&source)?;
        let prepared = self.prepare_unary_operand_frame(unary, context, source, head);
        Ok(Some(self.allocator.alloc(prepared)))
    }

    /// The comment frame owns both delimiters around the operand. Otherwise
    /// the operand exposes its own formatted or copied right edge.
    pub(super) fn unary_tail_operand_mode(&self, unary: UnaryExpression) -> Option<ContentMode> {
        let source = self.prepare_unary_operand_source(unary);
        if !self.diagnostic_range_is_sensitive(unary.span(self.ast))
            && self
                .prepare_unary_operand_head(&source)
                .is_ok_and(|head| head.is_some())
        {
            return None;
        }
        Some(source.context.content_mode)
    }

    /// In a type parameter default, `typeof ns.read<T>` consumes its own closing angle.
    pub(in crate::formatter) fn prints_instantiated_type_query(
        &self,
        unary: UnaryExpression,
        mode: ContentMode,
    ) -> bool {
        let argument = unary.argument(self.ast);
        let operand_mode = if mode == ContentMode::Formatted
            && !self
                .source_comments_in_range(unary.span(self.ast))
                .is_empty()
        {
            let Some(mode) = self.unary_tail_operand_mode(unary) else {
                return false;
            };
            mode
        } else {
            mode
        };
        let Some((ExprData::TsInstantiationExpression(instantiation), _)) = self
            .exposed_right_operand(
                argument,
                ExpressionPosition::UnaryArgument(UnaryOperator::Typeof),
                mode,
                operand_mode,
            )
        else {
            return false;
        };
        let mut name = instantiation.expression(self.ast);
        loop {
            match self.ast.expr_data(name) {
                ExprData::IdentifierReference(_) | ExprData::ThisExpression(_) => return true,
                ExprData::MemberExpression(member)
                    if !member.computed(self.ast) && !member.optional(self.ast) =>
                {
                    name = member.object(self.ast)
                }
                _ => return false,
            }
        }
    }

    fn prepare_unary_operand_source(&self, unary: UnaryExpression) -> UnaryOperandSource<'ast> {
        let operator = unary.operator(self.ast);
        let source_argument = unary.argument(self.ast);
        let content = self.expression_content(source_argument);
        let span = unary.span(self.ast);
        let body = content.expression.span(self.ast);
        let operator_end = span.start + operator.as_str().len() as u32;
        let leading = self.source_comments_in_range(Span::new(operator_end, body.start));
        let trailing = self.source_comments_in_range(Span::new(body.end, span.end));
        let has_boundary_comments = !leading.is_empty() || !trailing.is_empty();
        // An existing grammar pair limits the unary frame to its exterior
        // gaps. An ordinary comment within the body belongs to neither gap.
        let inner = self.unary_grammar_pair(unary, &content);
        let argument_span = inner.map_or(body, |pair| pair.span(self.ast));
        let (content, leading, trailing) = if let Some(pair) = inner {
            let before = leading.partition_point(|comment| comment.span.end <= argument_span.start);
            let after = trailing.partition_point(|comment| comment.span.start < argument_span.end);
            let content = if before != leading.len() || after != 0 {
                ExpressionContent::bare(pair, self.ast.expr_data(pair))
            } else {
                content
            };
            (content, &leading[..before], &trailing[after..])
        } else {
            (content, leading, trailing)
        };
        let preserve_signed_operand_lines =
            matches!(operator, UnaryOperator::Positive | UnaryOperator::Negate)
                && self.has_line_directive_in(span)
                && self.signed_operand_has_lint_boundary(
                    &content,
                    operator_end,
                    source_argument.span(self.ast),
                );
        let mode = self.content_mode(leading);
        let mut context = ExpressionContext::at(ExpressionPosition::UnaryArgument(operator))
            .with_content_mode(mode);
        if inner.is_some() {
            context.source_tail_owner = SourceTailOwner::Enclosure;
        }
        let context = self.with_head_scope(context, &content);
        let leading_end = match content.parentheses.map(|removed| removed.source) {
            Some(boundary)
                if mode == ContentMode::Verbatim
                    && leading
                        .last()
                        .is_some_and(|comment| comment.span.end <= boundary.outer.start) =>
            {
                boundary.outer.start
            }
            _ => argument_span.start,
        };
        UnaryOperandSource {
            content,
            context,
            argument_span,
            leading,
            trailing,
            leading_end,
            has_boundary_comments,
            preserve_signed_operand_lines,
        }
    }

    /// A list can request the operand's real terminal line. Only a marker
    /// owned by this unary expression can choose its source enclosure.
    fn prepare_lint_unary_operand(
        &self,
        owner: UnaryExpression,
        end: CoveredItemEnd,
    ) -> Option<PreparedLintUnaryOperand<'ast>> {
        let CoveredItemEnd {
            line, endpoints, ..
        } = end;
        let span = owner.span(self.ast);
        if !(endpoints.start <= span.end && span.end <= endpoints.end)
            || self.diagnostic_range_is_sensitive(span)
        {
            return None;
        }
        let owns_line = self.source_comments_in_range(span).iter().any(|&comment| {
            match self.comment_directive(comment) {
                Some(CommentDirective::LintLine(LintLineDirective::NextLine)) => {
                    comment.span.end < line.start
                        && self.source_line_breaks(comment.span.end, line.start) == 1
                }
                Some(CommentDirective::LintLine(LintLineDirective::SameLine)) => {
                    line.start <= comment.span.start
                        && comment.span.end <= line.end
                        && self.has_line_directive_in(comment.span)
                }
                _ => false,
            }
        });
        if !owns_line {
            return None;
        }
        let source = self.prepare_unary_operand_source(owner);
        (!source.preserve_signed_operand_lines).then_some(PreparedLintUnaryOperand {
            owner,
            source,
            line,
        })
    }

    /// Resolve the magnitude before checking the source frame. A non-null
    /// assertion can hide both comment packets inside its own operand pair.
    fn signed_operand_has_lint_boundary(
        &self,
        content: &ExpressionContent,
        operator_end: u32,
        operand: Span,
    ) -> bool {
        let expression = self.signed_operand_inside_terminal_parentheses(content.expression);
        let value = match self.ast.expr_data(expression) {
            ExprData::NumericLiteral(_) => expression,
            ExprData::TsAsExpression(value) => value.expression(self.ast),
            ExprData::TsSatisfiesExpression(value) => value.expression(self.ast),
            ExprData::TsNonNullExpression(value) => value.expression(self.ast),
            _ => return false,
        };
        let magnitude = self
            .signed_operand_inside_terminal_parentheses(self.expression_content(value).expression);
        if !matches!(self.ast.expr_data(magnitude), ExprData::NumericLiteral(_)) {
            return false;
        }
        let body = magnitude.span(self.ast);
        let leading = self.source_comments_in_range(Span::new(operator_end, body.start));
        let trailing = self.source_comments_in_range(Span::new(body.end, operand.end));
        leading.iter().any(|&comment| {
            let start = comment.span.end;
            let target = if start <= operand.start {
                operand.start
            } else {
                body.start
            };
            match self.comment_directive(comment) {
                Some(CommentDirective::LintLine(LintLineDirective::NextLine)) => {
                    self.source_line_breaks(start, target) == 1
                }
                Some(CommentDirective::LintLine(LintLineDirective::SameLine)) => {
                    self.has_line_directive_in(comment.span)
                        && self.source_line_breaks(start, target) == 0
                }
                _ => false,
            }
        }) || trailing.iter().any(|comment| {
            comment.span.end < operand.end
                && self.is_next_line_directive(comment.span)
                && self.source_line_breaks(comment.span.end, operand.end - 1) == 1
        })
    }

    fn signed_operand_inside_terminal_parentheses(&self, mut expression: Expr) -> Expr {
        while let ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(expression)
            && let Some(child) = self.covered_terminal_parentheses_child(pair)
        {
            expression = self.expression_content(child).expression;
        }
        expression
    }

    fn prepare_unary_operand_frame(
        &self,
        unary: UnaryExpression,
        context: ExpressionContext<'ast>,
        source: UnaryOperandSource<'ast>,
        head: Option<PreparedUnaryOperandHead<'ast>>,
    ) -> PreparedUnaryOperand<'ast> {
        let annotation =
            if let ExprData::ParenthesizedExpression(parenthesized) = source.content.data {
                let body_context = self.unary_operand_body_context(unary, &source, head.is_some());
                self.prepare_annotation_parentheses(parenthesized, &source.content, body_context)
            } else {
                None
            };
        let tail = if head.is_some()
            && source.leading.is_empty()
            && source.context.content_mode == ContentMode::Formatted
        {
            self.prepare_unary_operand_tail(
                source.content.data,
                source.argument_span,
                unary.span(self.ast).end,
                source.trailing,
            )
        } else {
            None
        };
        PreparedUnaryOperand {
            owner: unary,
            mode: context.content_mode,
            head_scope: context.head_placement.scope,
            source,
            head,
            tail,
            annotation,
        }
    }

    fn unary_operand_body_context(
        &self,
        unary: UnaryExpression,
        source: &UnaryOperandSource<'ast>,
        framed: bool,
    ) -> ExpressionContext<'ast> {
        let context = if framed {
            let mut context = self
                .unary_frame_body_context(
                    unary.operator(self.ast),
                    source.content.data,
                    source.context.content_mode,
                )
                .with_source_tail_owner(source.context.source_tail_owner);
            if self.optimizer_operand_uses_unary_frame(unary, source) {
                context.parentheses_owner = ParenthesesOwner::Parent;
            }
            context
        } else {
            source.context
        };
        self.with_head_scope(context, &source.content)
    }

    /// The generated delimiter gives an exterior optimizer marker the same
    /// operand frame as the retained annotation pair on the next pass.
    fn optimizer_operand_uses_unary_frame(
        &self,
        unary: UnaryExpression,
        source: &UnaryOperandSource<'ast>,
    ) -> bool {
        if !self.has_target_annotations {
            return false;
        }
        let [comment] = source.leading else {
            return false;
        };
        let Some(removed) = source.content.parentheses else {
            return false;
        };
        if source.context.content_mode != ContentMode::Formatted
            || !matches!(
                source.content.data,
                ExprData::TsAsExpression(_) | ExprData::TsSatisfiesExpression(_)
            )
            || comment.kind != CommentKind::Block
            || comment.span.end > removed.source.outer.start
            || source.content.has_parentheses_comments()
            || !source.trailing.is_empty()
        {
            return false;
        }
        let span = unary.span(self.ast);
        let roles = self.comment_roles(*comment);
        roles.contains(CommentRoles::OPTIMIZER)
            && !roles.contains(CommentRoles::TYPE_CAST)
            && !roles.contains(CommentRoles::DIAGNOSTIC)
            && !roles.contains(CommentRoles::FILE_DIRECTIVE)
            && !self.diagnostic_range_is_sensitive(span)
            && !self.lint_line_intersects(span)
            && !self.has_line_directive_in(span)
    }

    pub(super) fn format_unary_output(
        &mut self,
        unary: UnaryExpression,
        context: ExpressionContext<'ast>,
        prepared_cache: Option<&PreparedUnaryOperand<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        if let Some(end) = self.expression_line_context.covered_item()
            && let Some(plan) = self.prepare_lint_unary_operand(unary, end)
        {
            return self.format_lint_unary_operand(&plan, writer);
        }
        let operator = unary.operator(self.ast);
        let word_operator = matches!(
            operator,
            UnaryOperator::Typeof | UnaryOperator::Void | UnaryOperator::Delete
        );
        let write_operator = |writer: &mut Writer<'ast>| {
            writer.text(operator.as_str());
            if word_operator {
                writer.space();
            }
        };
        if let Some(prepared) =
            prepared_cache.filter(|prepared| prepared.matches_owner(unary, context))
        {
            write_operator(writer);
            return self.format_prepared_unary_operand(prepared, writer);
        }
        let mut source = self.prepare_unary_operand_source(unary);
        let span = unary.span(self.ast);
        if source.preserve_signed_operand_lines {
            self.format_lint_signed_operand(unary, &source, writer)?;
            return Ok(ExpressionOutput::closed(None));
        }
        write_operator(writer);
        let diagnostic_sensitive = self.diagnostic_range_is_sensitive(span);
        if diagnostic_sensitive
            && let Some(enclosure) =
                self.prepare_unary_enclosure(unary, &source.content, source.leading, source.context)
        {
            return self
                .format_prepared_unary_enclosure(source.content, enclosure, writer)
                .map(ExpressionOutput::closed);
        }
        let source_pair = if diagnostic_sensitive {
            self.protected_grammar_parentheses(&source.content, source.context)
        } else {
            None
        };
        if let Some(boundary) = source_pair {
            source.argument_span = boundary.outer;
            let count = source
                .leading
                .partition_point(|comment| comment.span.end <= boundary.outer.start);
            source.leading = &source.leading[..count];
            source.trailing = self
                .comments
                .in_range(Span::new(source.argument_span.end, span.end));
        }
        // Required frames keep their prepared packet. Otherwise an interior
        // reset belongs to the operator's ordinary optional comment frame.
        let diagnostic_sensitive = diagnostic_sensitive
            && (source_pair.is_some()
                || !self.expression_head_resets_diagnostic_boundary(
                    &source.content,
                    source.leading,
                    span.start,
                ));
        if diagnostic_sensitive {
            let operator_end = span.start + operator.as_str().len() as u32;
            self.comments.claim(source.leading)?;
            let layout = CommentRunLayout::SourceAfter(operator_end);
            if word_operator {
                self.format_comment_run_after_separator(source.leading, layout, writer)?;
            } else {
                self.format_comment_run(source.leading, layout, writer)?;
            }
            let flat = if source.leading.is_empty() {
                FlatSeparator::Empty
            } else {
                FlatSeparator::Space
            };
            self.line_constraint_after_comments(
                source.leading,
                operator_end,
                source.argument_span.start,
            )
            .write(writer, flat, |_| {});
            let operand_indent = match source.content.data {
                ExprData::BinaryExpression(_)
                | ExprData::LogicalExpression(_)
                | ExprData::ParenthesizedExpression(_) => OperandIndent::Parent,
                _ => OperandIndent::Expression,
            };
            let context = source.context.with_operand_indent(operand_indent);
            let mut output = match source_pair {
                Some(boundary) => self
                    .format_protected_grammar_parentheses(boundary, source.content, context, writer)
                    .map(ExpressionOutput::closed)?,
                None => self.format_expression_prepared_output(
                    source.content.expression,
                    Some(source.content),
                    context,
                    writer,
                )?,
            };
            output.pending = self.capture_expression_tail(
                Span::new(source.argument_span.end, span.end),
                output.pending,
            )?;
            return Ok(output);
        }
        let Some(head) = self.prepare_unary_operand_head(&source)? else {
            // The operand's own renderer keeps any retained source frame.
            return self.format_expression_prepared_output(
                source.content.expression,
                Some(source.content),
                source.context,
                writer,
            );
        };
        let prepared = self.prepare_unary_operand_frame(unary, context, source, Some(head));
        self.format_prepared_unary_operand(&prepared, writer)
    }

    fn format_lint_signed_operand(
        &mut self,
        unary: UnaryExpression,
        source: &UnaryOperandSource<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let span = unary.span(self.ast);
        if self.diagnostic_range_is_sensitive(span) {
            return self.format_remaining_verbatim(span, writer);
        }
        let operator = unary.operator(self.ast).as_str();
        let operator_end = span.start + operator.len() as u32;
        let argument = unary.argument(self.ast);
        let argument_span = argument.span(self.ast);
        match self.ast.expr_data(argument) {
            ExprData::NumericLiteral(_)
                if !source.context.is_verbatim()
                    && self.source_line_breaks(span.start, span.end) == 0 =>
            {
                // Keep the signed token sequence and its numeric spelling on the covered line.
                self.format_lint_unary_prefix(unary, argument_span.start, writer)?;
                writer.text(self.source(argument_span));
                Ok(())
            }
            ExprData::ParenthesizedExpression(pair)
                if !self
                    .source_has_comment_in_range(Span::new(operator_end, argument_span.start))
                    && self.source_line_breaks(operator_end, argument_span.start) == 0
                    && let ExprData::NumericLiteral(magnitude) =
                        self.ast.expr_data(pair.expression(self.ast))
                    && let Some(head) = source.leading.first()
                    && self.line_breaks(argument_span.start + 1, head.span.start) != 0
                    && let Some(line) = self.lint_line_at(magnitude.span(self.ast).start) =>
            {
                // The pair supplies indentation while the covered literal keeps its spelling.
                writer.text(operator);
                self.format_lint_operand_parentheses(pair, source.context, line, writer)
            }
            // The directive can also target the operand's original delimiters.
            _ => self.format_remaining_verbatim(span, writer),
        }
    }

    fn format_lint_unary_prefix(
        &mut self,
        unary: UnaryExpression,
        operand_start: u32,
        writer: &mut Writer<'ast>,
    ) -> Result<ContentMode, FormatError> {
        let operator = unary.operator(self.ast);
        let operator_end = unary.span(self.ast).start + operator.as_str().len() as u32;
        let exterior = Span::new(operator_end, operand_start);
        let leading = self.source_comments_in_range(exterior);
        let mode = self.content_mode(leading);
        let comments = self.comments.between(exterior)?;
        writer.text(operator.as_str());
        self.format_operand_tail_on_source_lines(
            Some(ExpressionTail {
                source_end: operator_end,
                comments,
            }),
            writer,
        )?;
        if let Some(last) = leading.last() {
            self.comment_gap_after(*last, operand_start, writer);
        } else {
            let separator = if matches!(
                operator,
                UnaryOperator::Typeof | UnaryOperator::Void | UnaryOperator::Delete
            ) {
                FlatSeparator::Space
            } else {
                FlatSeparator::Empty
            };
            self.source_line_constraint(operator_end, operand_start)
                .write(writer, separator, |_| {});
        }
        Ok(mode)
    }

    fn format_lint_unary_operand(
        &mut self,
        plan: &PreparedLintUnaryOperand<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let argument = plan.owner.argument(self.ast);
        let line = plan.line;
        let span = argument.span(self.ast);
        let mode = self.format_lint_unary_prefix(plan.owner, span.start, writer)?;
        let context = plan.source.context.with_content_mode(mode);
        let output = match self.ast.expr_data(argument) {
            ExprData::ParenthesizedExpression(pair) => {
                self.format_lint_operand_parentheses(pair, context, line, writer)?;
                ExpressionOutput::closed(None)
            }
            ExprData::TsNonNullExpression(assertion)
                if let ExprData::ParenthesizedExpression(pair) =
                    self.ast.expr_data(assertion.expression(self.ast)) =>
            {
                if mode == ContentMode::Verbatim {
                    self.format_remaining_verbatim(span, writer)?;
                } else {
                    let source = self.source_non_null(assertion)?;
                    let operand = source.operand_context(context);
                    self.format_lint_operand_parentheses(pair, operand, line, writer)?;
                    self.format_source_non_null(source, None, writer)?;
                }
                ExpressionOutput::closed(None)
            }
            _ => {
                let mut format = |writer: &mut Writer<'ast>| {
                    self.format_expression_prepared_output(
                        plan.source.content.expression,
                        Some(plan.source.content()),
                        context,
                        writer,
                    )
                };
                if line.start <= span.start && span.end <= line.end {
                    writer.flat(format)?
                } else {
                    format(writer)?
                }
            }
        };
        Ok(output)
    }

    fn format_prepared_unary_operand(
        &mut self,
        prepared: &PreparedUnaryOperand<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let source = &prepared.source;
        let content = source.content();
        let argument = content.expression;
        let mut body_context =
            self.unary_operand_body_context(prepared.owner, source, prepared.head.is_some());
        let Some(head) = &prepared.head else {
            if let Some(frame) = &prepared.annotation {
                let plan = PreparedExpressionPlan::Annotation(frame);
                return self.format_expression_prepared_with_plan_output(
                    argument,
                    Some(content),
                    body_context,
                    &plan,
                    writer,
                );
            }
            return self.format_expression_prepared_output(
                argument,
                Some(content),
                body_context,
                writer,
            );
        };
        // The operator owns one group around boundary comments and its operand.
        writer.group(false, |writer| {
            writer.text("(");
            writer.indent(|writer| {
                writer.soft_line();
                self.comments.claim(head.resolved.head.comments)?;
                if let Some(owner) = &prepared.tail {
                    // A last operand's tail stays in the binary continuation group,
                    // even after its source parentheses have been removed.
                    let tail = self.format_binary_enclosed(owner.binary, writer)?;
                    let adjacency = self.format_expression_tail_adjacency(tail, writer)?;
                    self.format_expression_tail_after(
                        Some(ExpressionTail {
                            source_end: owner.tail.source_end,
                            comments: owner.tail.comments,
                        }),
                        adjacency,
                        writer,
                    )
                } else {
                    if let Some(released) = &head.released
                        && let Some(first) = released.head.comments.first()
                        && let Some(last) = released.head.comments.last()
                    {
                        body_context.emitted_head_binding = EmittedHeadBinding::Resolved {
                            packet: Span::new(first.span.start, last.span.end),
                            binding: released.binding,
                        };
                    }
                    let resolved = ResolvedExpressionHead {
                        head: NodeHead {
                            ..head.resolved.head
                        },
                        binding: head.resolved.binding,
                    };
                    let tail = if let Some(frame) = &prepared.annotation {
                        let plan = PreparedExpressionPlan::Annotation(frame);
                        self.format_expression_leading_with_plan(
                            argument,
                            Some(content),
                            resolved,
                            body_context,
                            &plan,
                            writer,
                        )?
                        .pending
                    } else {
                        self.format_expression_leading_prepared(
                            argument,
                            Some(content),
                            resolved,
                            body_context,
                            writer,
                        )?
                    };
                    // A released operand can already lease part of this frame's suffix.
                    let tail_end = tail
                        .as_ref()
                        .and_then(|tail| tail.comments.last())
                        .map_or(source.argument_span.end, |comment| {
                            source.argument_span.end.max(comment.span.end)
                        });
                    let already_leased = source
                        .trailing
                        .partition_point(|comment| comment.span.end <= tail_end);
                    let trailing = &source.trailing[already_leased..];
                    // A suffix can follow a released closer on a later line.
                    // Only the whitespace after that closer separates it from its owner.
                    let tail_end = match trailing.first() {
                        Some(first) if self.comment_roles(*first).is_empty() => {
                            let gap = self.source(Span::new(tail_end, first.span.start));
                            tail_end + gap.trim_end_matches(is_source_whitespace).len() as u32
                        }
                        _ => tail_end,
                    };
                    let adjacency = self.format_expression_tail_adjacency(tail, writer)?;
                    self.comments.claim(trailing)?;
                    self.format_comment_run_after(
                        trailing,
                        CommentRunLayout::SourceAfter(tail_end),
                        adjacency,
                        writer,
                    )
                }
            })?;
            if source
                .trailing
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Line)
            {
                writer.hard_line();
            } else {
                writer.soft_line();
            }
            writer.text(")");
            Ok(ExpressionOutput::closed(None))
        })
    }

    fn prepare_unary_operand_head(
        &self,
        source: &UnaryOperandSource<'ast>,
    ) -> Result<Option<PreparedUnaryOperandHead<'ast>>, FormatError> {
        let argument = source.content.expression;
        let exposed = if source.trailing.is_empty()
            && !matches!(source.content.data, ExprData::ParenthesizedExpression(_))
        {
            self.exposed_expression_head(argument, &source.context)?
        } else {
            None
        };
        if !source.has_boundary_comments && exposed.is_none() {
            return Ok(None);
        }
        Ok(Some(PreparedUnaryOperandHead {
            resolved: ResolvedExpressionHead {
                head: NodeHead {
                    comments: source.leading,
                    content_start: argument.span(self.ast).start,
                    layout: CommentRunLayout::GroupedLeading(source.leading_end),
                    gap_end: None,
                },
                binding: self.expression_head_binding(source.leading, argument),
            },
            released: exposed,
        }))
    }

    fn prepare_unary_operand_tail(
        &self,
        argument: ExprData,
        argument_span: Span,
        unary_end: u32,
        comments: &'ast [Comment],
    ) -> Option<UnaryOperandTail<'ast>> {
        let last = comments.last()?;
        let binary = BinaryLike::from_data(argument, self.ast)?;
        let right = binary.right.span(self.ast);
        if self.line_breaks(argument_span.start, right.start) == 0
            || self.line_breaks(right.start, last.span.end) != 0
            || !matches!(
                self.comment_binding(comments, Span::new(argument_span.end, unary_end), None),
                CommentBinding::Unbound
            )
        {
            return None;
        }
        Some(UnaryOperandTail {
            binary,
            tail: ExpressionTail {
                source_end: right.end,
                comments,
            },
        })
    }

    pub(super) fn postfix_target_mode(
        &self,
        update: UpdateExpression,
        target: &SourceTarget,
    ) -> ContentMode {
        if self.has_suppression {
            let span = target.span();
            if self.source_content_mode(Span::new(update.span(self.ast).start, span.start))
                == ContentMode::Verbatim
            {
                return ContentMode::Verbatim;
            }
            return self.source_content_mode(Span::new(span.end, target.operator_span.start));
        }
        ContentMode::Formatted
    }

    pub(in crate::formatter) fn format_update(
        &mut self,
        update: UpdateExpression,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let target = self.update_source_target(update)?;
        let span = update.span(self.ast);
        let target_span = target.span();
        let operator = target.operator();
        if update.prefix(self.ast) {
            writer.text(operator);
            let comments = self
                .comments
                .between(Span::new(target.operator_span.end, target_span.start))?;
            let mode = self.content_mode(comments);
            self.comments.claim(comments)?;
            let next = comments
                .first()
                .map_or(target_span.start, |comment| comment.span.start);
            self.line_constraint(target.operator_span.end, next).write(
                writer,
                FlatSeparator::Empty,
                |_| {},
            );
            self.format_comment_run(
                comments,
                CommentRunLayout::FlatLeading(target_span.start),
                writer,
            )?;
            let tail = self.format_source_target(
                &target,
                context
                    .with_expression_start(super::ExpressionStart::None)
                    .with_content_mode(mode),
                writer,
            )?;
            self.capture_expression_tail(Span::new(target_span.end, span.end), tail)
        } else {
            let leading = self
                .comments
                .between(Span::new(span.start, target_span.start))?;
            let leading = self.comments.take(leading.len());
            self.format_comment_run(
                leading,
                CommentRunLayout::Leading(target_span.start),
                writer,
            )?;
            let mode = self.postfix_target_mode(update, &target);
            let tail =
                self.format_source_target(&target, context.with_content_mode(mode), writer)?;
            let source_end = tail
                .as_ref()
                .map_or(target_span.end, |tail| tail.source_end);
            let boundary = Span::new(source_end, target.operator_span.start);
            let comments = self.comments.between(boundary)?;
            let count = comments
                .iter()
                .take_while(|comment| {
                    comment.kind == CommentKind::Block
                        && self.line_breaks(source_end, comment.span.start) == 0
                        && self.source_line_breaks(comment.span.start, comment.span.end) == 0
                })
                .count();
            let inline = self.comments.take(count);
            self.format_inline_trailing_comments(inline, writer)?;
            let source_end = inline.last().map_or(source_end, |comment| comment.span.end);
            writer.text(operator);
            self.capture_expression_tail(Span::new(source_end, boundary.end), None)
        }
    }
}
