//! Restricted operand boundaries prepared before their keyword is emitted.

use swc_next_ecma_ast::{
    AssignmentTargetData, Comment, CommentKind, Expr, ExprData, GetSpan, ParenthesizedExpression,
    Span,
};

use super::Formatter;
use super::comments::{CommentRunLayout, NodeHead};
use super::expressions::chains::PreparedChain;
use super::expressions::parentheses::{
    ExpressionContent, ParenthesisInner, ResolvedExpressionHead, SourceParentheses,
};
use super::expressions::{
    ExpressionContext, ExpressionHeadStep, ExpressionOutput, ExpressionPosition, OperandIndent,
    SourceTailOwner, TailOwner,
};
use super::line_layout::{FlatSeparator, LineConstraint};
use super::lint_lines::CommentDirective;
use super::suppression::ContentMode;
use crate::formatter::comments::PunctuationDestination;
use crate::{
    FormatError,
    document::{GroupRequest, Writer},
};

#[derive(Clone, Copy)]
enum ArgumentEnvelope {
    Inline,
    Source,
    Covered(ParenthesizedExpression),
    Breakable(RestrictedTail),
    Required,
}

#[derive(Clone, Copy)]
enum RestrictedTail {
    Released,
    Enclosed,
    InlineBlock,
}

#[derive(Clone, Copy)]
enum RestrictedGrammar {
    ReturnOrThrow,
    Yield,
}

impl RestrictedGrammar {
    fn argument_context<'ast>(
        self,
        envelope: ArgumentEnvelope,
        mode: ContentMode,
    ) -> ExpressionContext<'ast> {
        let position = match self {
            Self::ReturnOrThrow => ExpressionPosition::RestrictedArgument,
            Self::Yield => ExpressionPosition::YieldArgument,
        };
        let indent = match envelope {
            ArgumentEnvelope::Inline => OperandIndent::Expression,
            ArgumentEnvelope::Source
            | ArgumentEnvelope::Covered(_)
            | ArgumentEnvelope::Breakable(_)
            | ArgumentEnvelope::Required => OperandIndent::Parent,
        };
        let context = ExpressionContext::at(position)
            .with_source_tail_owner(SourceTailOwner::Enclosure)
            .with_operand_indent(indent)
            .with_content_mode(mode)
            .with_tail_owner(TailOwner::ParentOperation);
        if matches!(envelope, ArgumentEnvelope::Required) {
            context.inside_parentheses()
        } else {
            context
        }
    }
}

/// The first lexical owner and its removable source-prefix comment run.
struct RestrictedHead<'ast> {
    start: u32,
    comments: &'ast [Comment],
}

/// Source comments shrink with the head walk; every packet is inspected once.
struct RestrictedHeadComments<'ast> {
    remaining: &'ast [Comment],
}

impl<'ast> RestrictedHeadComments<'ast> {
    fn before(&mut self, end: u32) {
        while let Some((last, rest)) = self.remaining.split_last()
            && last.span.end > end
        {
            self.remaining = rest;
        }
    }

    fn leading(&mut self, end: u32) -> &'ast [Comment] {
        let count = self
            .remaining
            .iter()
            .take_while(|comment| comment.span.end <= end)
            .count();
        let (leading, rest) = self.remaining.split_at(count);
        self.remaining = rest;
        leading
    }

    fn lookup(&mut self, span: Span) -> &'ast [Comment] {
        self.before(span.end);
        let count = self
            .remaining
            .iter()
            .rev()
            .take_while(|comment| comment.span.start >= span.start)
            .count();
        let (rest, lookup) = self.remaining.split_at(self.remaining.len() - count);
        self.remaining = rest;
        lookup
    }
}

struct RestrictedArgument<'ast> {
    argument: Expr,
    head: RestrictedHead<'ast>,
    keyword_end: u32,
    mode: ContentMode,
    envelope: ArgumentEnvelope,
    grammar: RestrictedGrammar,
    destination: PunctuationDestination,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_restricted_argument(
        &mut self,
        keyword_end: u32,
        argument: Expr,
        destination: PunctuationDestination,
        write_keyword: impl FnOnce(&mut Writer<'ast>),
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.format_restricted_operand(
            keyword_end,
            argument,
            RestrictedGrammar::ReturnOrThrow,
            destination,
            write_keyword,
            writer,
        )
    }
    pub(super) fn format_yield_argument(
        &mut self,
        keyword_end: u32,
        argument: Expr,
        destination: PunctuationDestination,
        write_keyword: impl FnOnce(&mut Writer<'ast>),
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.format_restricted_operand(
            keyword_end,
            argument,
            RestrictedGrammar::Yield,
            destination,
            write_keyword,
            writer,
        )
    }
    fn format_restricted_operand(
        &mut self,
        keyword_end: u32,
        argument: Expr,
        grammar: RestrictedGrammar,
        destination: PunctuationDestination,
        write_keyword: impl FnOnce(&mut Writer<'ast>),
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let span = argument.span(self.ast);
        let leading = self.comments.between(Span::new(keyword_end, span.start))?;
        let mode = self.content_mode(leading);
        let content = self.expression_content(argument);
        let protected_opening = self.diagnostic_line_is_sensitive(span.start)
            || matches!(
                content.data,
                ExprData::BinaryExpression(_) | ExprData::LogicalExpression(_)
            ) && self
                .coverage_lines
                .retains_gap(Span::new(span.start, span.start));
        let mut head = RestrictedHead {
            start: span.start,
            comments: leading,
        };
        let envelope = if mode == ContentMode::Verbatim
            && matches!(
                self.ast.expr_data(argument),
                ExprData::ParenthesizedExpression(_)
            )
            && self
                .restricted_enclosed_head(argument, span, content.expression, grammar)?
                .is_some()
        {
            ArgumentEnvelope::Source
        } else if protected_opening || mode == ContentMode::Verbatim {
            if matches!(content.data, ExprData::ParenthesizedExpression(_)) {
                ArgumentEnvelope::Source
            } else {
                ArgumentEnvelope::Inline
            }
        } else {
            let enclosed_head =
                self.restricted_enclosed_head(argument, span, content.expression, grammar)?;
            if let Some(start) = enclosed_head {
                head = RestrictedHead {
                    start,
                    comments: self.comments.between(Span::new(keyword_end, start))?,
                };
            }
            if enclosed_head.is_some()
                || self.restricted_head_requires_envelope(leading, span.start)
            {
                ArgumentEnvelope::Required
            } else {
                match content.data {
                    ExprData::BinaryExpression(_) | ExprData::LogicalExpression(_)
                        if self.lint_header_line_end(keyword_end).is_none_or(|end| {
                            content.expression.span(self.ast).start >= end.get()
                        }) =>
                    {
                        self.restricted_binary_envelope(argument, span, content.expression)
                    }
                    ExprData::ConditionalExpression(node)
                        if self.options.experimental_ternaries
                            && matches!(grammar, RestrictedGrammar::ReturnOrThrow)
                            && self.has_conditional_branch(node) =>
                    {
                        ArgumentEnvelope::Breakable(RestrictedTail::Released)
                    }
                    ExprData::ParenthesizedExpression(_) => ArgumentEnvelope::Source,
                    _ => ArgumentEnvelope::Inline,
                }
            }
        };
        let prepared = RestrictedArgument {
            argument,
            head,
            keyword_end,
            mode,
            envelope,
            grammar,
            destination,
        };
        if !protected_opening
            && mode == ContentMode::Formatted
            && matches!(
                content.data,
                ExprData::CallExpression(_) | ExprData::MemberExpression(_)
            )
        {
            self.format_restricted_chain(prepared, &content, write_keyword, writer)
        } else {
            write_keyword(writer);
            self.format_restricted_expression(prepared, writer)
        }
    }

    fn restricted_binary_envelope(
        &self,
        argument: Expr,
        span: Span,
        operand: Expr,
    ) -> ArgumentEnvelope {
        if argument == operand {
            return ArgumentEnvelope::Breakable(RestrictedTail::Released);
        }
        let tail_start = operand.span(self.ast).end;
        let tail = self.source_comments_in_range(Span::new(tail_start, span.end));
        if !self.coverage_lines.is_empty()
            && tail
                .iter()
                .find(|&&comment| {
                    matches!(
                        self.comment_directive(comment),
                        Some(CommentDirective::Coverage(_))
                    )
                })
                .is_some_and(|comment| {
                    self.coverage_lines.covers_single_line(
                        self.ast.source(),
                        Span::new(tail_start, comment.span.start + 1),
                    )
                })
            && let Some(pair) = argument.as_parenthesized_expression(self.ast)
        {
            // The marker covers the operand's final source line. A real pair
            // keeps that line with its operand even when the expression fits.
            return ArgumentEnvelope::Covered(pair);
        }
        let enclose_tail = tail
            .last()
            .is_some_and(|last| self.source_line_breaks(tail_start, last.span.end) != 0)
            || tail.iter().any(|comment| comment.kind == CommentKind::Line);
        let tail = if enclose_tail {
            RestrictedTail::Enclosed
        } else if !tail.is_empty()
            && self
                .comment_binding(tail, Span::new(tail_start, span.end), None)
                .allows_relocation(None)
        {
            RestrictedTail::InlineBlock
        } else {
            RestrictedTail::Released
        };
        ArgumentEnvelope::Breakable(tail)
    }

    /// A chain plan belongs only to this branch, including plans whose head
    /// keeps its existing owner. Ordinary operands never carry that payload.
    fn format_restricted_chain(
        &mut self,
        mut prepared: RestrictedArgument<'ast>,
        content: &ExpressionContent,
        write_keyword: impl FnOnce(&mut Writer<'ast>),
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let start = prepared.head.start;
        let chain: Option<PreparedChain<'ast>> = self.prepare_restricted_fluent_chain(
            prepared.argument,
            content,
            prepared
                .grammar
                .argument_context(prepared.envelope, prepared.mode),
            &ResolvedExpressionHead {
                head: NodeHead {
                    comments: prepared.head.comments,
                    content_start: start,
                    layout: CommentRunLayout::FlatLeading(start),
                    gap_end: None,
                },
                binding: self.expression_head_binding(prepared.head.comments, prepared.argument),
            },
        )?;
        let Some(mut chain) = chain else {
            write_keyword(writer);
            return self.format_restricted_expression(prepared, writer);
        };
        if chain.has_call_operation_head() {
            // This is an optional readability frame for the actual call
            // operation head, not a restricted-grammar requirement.
            prepared.envelope = ArgumentEnvelope::Breakable(RestrictedTail::Released);
            chain.set_enclosing_context(
                prepared
                    .grammar
                    .argument_context(prepared.envelope, prepared.mode),
            );
        }
        chain.set_leading_comment_layout(
            if matches!(prepared.envelope, ArgumentEnvelope::Required) {
                CommentRunLayout::GroupedLeading(start)
            } else {
                CommentRunLayout::FlatLeading(start)
            },
        );
        write_keyword(writer);
        self.format_restricted_envelope(
            &prepared,
            |formatter, _, writer| formatter.format_prepared_chain(chain, writer),
            writer,
        )
    }

    fn format_restricted_expression(
        &mut self,
        prepared: RestrictedArgument<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.format_restricted_envelope(
            &prepared,
            |formatter, content_start, writer| {
                formatter.comments.claim(prepared.head.comments)?;
                if matches!(prepared.envelope, ArgumentEnvelope::Source)
                    && prepared.mode == ContentMode::Verbatim
                {
                    formatter.format_comment_run(
                        prepared.head.comments,
                        CommentRunLayout::FlatLeading(content_start),
                        writer,
                    )?;
                    formatter.format_verbatim(prepared.argument.span(formatter.ast), writer)?;
                    return Ok(ExpressionOutput::closed(None));
                }
                let context = prepared
                    .grammar
                    .argument_context(prepared.envelope, prepared.mode);
                if let ArgumentEnvelope::Covered(pair) = prepared.envelope {
                    formatter.format_comment_run(
                        prepared.head.comments,
                        CommentRunLayout::FlatLeading(content_start),
                        writer,
                    )?;
                    return formatter.format_covered_source_parentheses(pair, context, writer);
                }
                formatter.format_expression_with_leading_comments_and_raw_end(
                    prepared.argument,
                    NodeHead {
                        comments: prepared.head.comments,
                        content_start,
                        layout: if matches!(prepared.envelope, ArgumentEnvelope::Required) {
                            CommentRunLayout::GroupedLeading(content_start)
                        } else {
                            CommentRunLayout::FlatLeading(content_start)
                        },
                        gap_end: None,
                    },
                    context,
                    writer,
                )
            },
            writer,
        )
    }

    fn format_restricted_envelope(
        &mut self,
        prepared: &RestrictedArgument<'ast>,
        write_argument: impl FnOnce(
            &mut Self,
            u32,
            &mut Writer<'ast>,
        ) -> Result<ExpressionOutput<'ast>, FormatError>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let RestrictedArgument {
            argument,
            head,
            keyword_end,
            envelope,
            ..
        } = prepared;
        let content_start = head.start;
        let (first, closing) = match envelope {
            ArgumentEnvelope::Inline | ArgumentEnvelope::Source | ArgumentEnvelope::Covered(_) => (
                head.comments
                    .first()
                    .map_or(content_start, |comment| comment.span.start),
                LineConstraint::Unconstrained,
            ),
            ArgumentEnvelope::Breakable(_) | ArgumentEnvelope::Required => {
                let span = argument.span(self.ast);
                (span.start, self.line_constraint(span.end, span.end))
            }
        };
        self.line_constraint(*keyword_end, first).write(
            writer,
            FlatSeparator::Space,
            Writer::space,
        );
        match envelope {
            ArgumentEnvelope::Inline | ArgumentEnvelope::Source | ArgumentEnvelope::Covered(_) => {
                write_argument(self, content_start, writer)
            }
            ArgumentEnvelope::Breakable(_) | ArgumentEnvelope::Required => {
                let required = matches!(envelope, ArgumentEnvelope::Required);
                let flat_tail = (matches!(
                    envelope,
                    ArgumentEnvelope::Breakable(RestrictedTail::InlineBlock)
                ) && prepared.destination == PunctuationDestination::Terminator)
                    .then(|| writer.next_group_id());
                writer.group_with_id(GroupRequest::from(required), flat_tail, |writer| {
                    if required {
                        writer.text("(");
                    } else {
                        writer.if_break("(");
                    }
                    let tail = writer.indent(|writer| {
                        if required {
                            writer.hard_line();
                        } else {
                            writer.soft_line();
                        }
                        let mut output = write_argument(self, content_start, writer)?;
                        if let Some(group) = flat_tail {
                            if let Some(pending) = output.pending.take() {
                                output.punctuation_tail = Some(
                                    self.format_optional_operand_tail(pending, group, writer)?,
                                );
                            }
                        } else if matches!(
                            envelope,
                            ArgumentEnvelope::Breakable(RestrictedTail::Enclosed)
                                | ArgumentEnvelope::Required
                        ) {
                            self.format_expression_tail(output.pending, writer)?;
                            return Ok(ExpressionOutput::closed(None));
                        }
                        Ok(output)
                    })?;
                    closing.write(writer, FlatSeparator::Empty, |writer| {
                        if required {
                            writer.hard_line();
                        } else {
                            writer.soft_line();
                        }
                    });
                    if required {
                        writer.text(")");
                    } else {
                        writer.if_break(")");
                    }
                    Ok(tail)
                })
            }
        }
    }

    fn restricted_enclosed_head(
        &self,
        mut expression: Expr,
        span: Span,
        scope: Expr,
        grammar: RestrictedGrammar,
    ) -> Result<Option<u32>, FormatError> {
        let mut comments = RestrictedHeadComments {
            remaining: self.source_comments_in_range(span),
        };
        if comments.remaining.is_empty() {
            return Ok(None);
        }
        let scope = scope.span(self.ast);
        let mut context = ExpressionContext::at(match grammar {
            RestrictedGrammar::ReturnOrThrow => ExpressionPosition::RestrictedArgument,
            RestrictedGrammar::Yield => ExpressionPosition::YieldArgument,
        });
        let mut requires_envelope = false;
        let mut released_comment_end = None;
        loop {
            comments.before(expression.span(self.ast).end);
            let data = self.ast.expr_data(expression);
            if context.is_verbatim() && !matches!(data, ExprData::ParenthesizedExpression(_)) {
                break;
            }
            // A sequence emits its first member's leading comments before
            // its generated pair, so that pair does not shield the keyword.
            if let ExprData::SequenceExpression(sequence) = data {
                let Some(first) = sequence.expressions(self.ast).first() else {
                    break;
                };
                let first = self.ast.get_node_in_sub_range(first);
                let position = ExpressionPosition::SequenceMember;
                if matches!(
                    self.ast.expr_data(first),
                    ExprData::ParenthesizedExpression(_)
                ) && self.sequence_member_pair_is_enclosed(
                    first,
                    &self.expression_content(first),
                    position,
                ) {
                    break;
                }
                expression = first;
                context = ExpressionContext::at(position);
                continue;
            }
            // A binary operator can release its operand's head before printing
            // a generated grouping pair around that operand.
            if !matches!(
                data,
                ExprData::BinaryExpression(_) | ExprData::LogicalExpression(_)
            ) && self.expression_is_parenthesized(data, context)
            {
                break;
            }
            expression = match data {
                ExprData::ParenthesizedExpression(pair) => {
                    if context.is_verbatim() {
                        let Some((child, mode)) =
                            self.source_parentheses_head_operand(pair, context)
                        else {
                            break;
                        };
                        context = context.with_content_mode(mode);
                        child
                    } else {
                        let child = pair.expression(self.ast);
                        let boundary = SourceParentheses {
                            outer: pair.span(self.ast),
                            inner: child.span(self.ast),
                            inner_target: ParenthesisInner::Expression(child),
                        };
                        if !self.parentheses_are_removable_for_owner(
                            boundary,
                            None,
                            Some(scope),
                            None,
                        ) {
                            break;
                        }
                        child
                    }
                }
                ExprData::MemberExpression(member) => {
                    let Some((child, child_context)) =
                        self.expression_head_operand(data, context)?
                    else {
                        break;
                    };
                    if matches!(grammar, RestrictedGrammar::ReturnOrThrow)
                        && !member.computed(self.ast)
                    {
                        let receiver_end = child.span(self.ast).end;
                        let tail_start = if let ExprData::ParenthesizedExpression(pair) =
                            self.ast.expr_data(child)
                            && let Some((inner, _)) =
                                self.source_parentheses_head_operand(pair, child_context)
                        {
                            inner.span(self.ast).end
                        } else {
                            receiver_end
                        };
                        let property_start = member.property(self.ast).span(self.ast).start;
                        let comments = comments.lookup(Span::new(tail_start, property_start));
                        // Only a comment inside the released pair extends the lookup packet.
                        let source_end = if comments
                            .first()
                            .is_some_and(|c| c.span.start < receiver_end)
                        {
                            tail_start
                        } else {
                            receiver_end
                        };
                        let gap = Span::new(source_end, property_start);
                        let token = if member.optional(self.ast) { "?." } else { "." };
                        let Some(operator) = self.find_token(gap, comments, token) else {
                            return Err(self.unsupported("member operator boundary", member));
                        };
                        let lookup = self.member_lookup_comments(comments, gap, operator, false);
                        requires_envelope |= self.member_lookup_starts_line(source_end, lookup)
                            || lookup.iter().any(|comment| {
                                self.source_line_breaks(comment.span.start, comment.span.end) != 0
                            });
                    }
                    context = child_context;
                    child
                }
                ExprData::AssignmentExpression(assignment) => {
                    let AssignmentTargetData::SimpleAssignmentTarget(target) =
                        self.ast.assignment_target_data(assignment.left(self.ast))
                    else {
                        break;
                    };
                    context = ExpressionContext::at(ExpressionPosition::AssignmentTarget);
                    super::expressions::targets::SimpleTarget::new(self.ast, target).expression()
                }
                ExprData::UpdateExpression(update) if !update.prefix(self.ast) => {
                    let target = self.update_source_target(update)?;
                    let start = target.lexical_start(self.ast);
                    if self.restricted_head_requires_envelope(comments.leading(start), start) {
                        // The update owns these comments even when it removes its source pair.
                        requires_envelope = true;
                        break;
                    }
                    if target.has_retained_parentheses() {
                        break;
                    }
                    context = ExpressionContext::at(ExpressionPosition::UpdateArgument);
                    super::expressions::targets::SimpleTarget::new(
                        self.ast,
                        update.argument(self.ast),
                    )
                    .expression()
                }
                _ => {
                    let ExpressionHeadStep::Operand(child, child_context) =
                        self.printed_operand_head_step(data, context)?
                    else {
                        break;
                    };
                    context = child_context;
                    child
                }
            };
            // Flattening a chain can expose comments from several released source pairs at once.
            let start = expression.span(self.ast).start;
            let leading = comments.leading(start);
            requires_envelope |= self.restricted_head_requires_envelope(leading, start);
            if let Some(comment) = leading.last() {
                released_comment_end = Some(comment.span.end);
            }
        }
        let start = expression.span(self.ast).start;
        requires_envelope |=
            released_comment_end.is_some_and(|end| self.source_line_breaks(end, start) != 0);
        Ok(requires_envelope.then_some(start))
    }

    /// A removable pair's opening whitespace does not constrain the exposed head.
    pub(super) fn restricted_head_requires_envelope(&self, comments: &[Comment], end: u32) -> bool {
        comments.iter().enumerate().any(|(index, comment)| {
            let next = comments.get(index + 1).map_or(end, |next| next.span.start);
            comment.kind == CommentKind::Line
                || self.source_line_breaks(comment.span.start, comment.span.end) != 0
                || self.source_line_breaks(comment.span.end, next) != 0
        })
    }
}
