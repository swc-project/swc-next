//! Prefix and postfix operators with explicitly owned operand boundaries.

use swc_next_ecma_ast::{
    Comment, CommentKind, ExprData, GetSpan, Span, UnaryExpression, UnaryOperator, UpdateExpression,
};

use super::binary::BinaryLike;
use super::parentheses::{
    ExpressionContent, PreparedAnnotationParentheses, PreparedExpressionPlan,
};
use super::targets::SourceTarget;
use super::{
    EmittedHeadBinding, ExpressionContext, ExpressionOutput, ExpressionPosition, Formatter,
    ResolvedExpressionHead, SourceTailOwner,
};
use crate::formatter::comments::{CommentBinding, CommentRunLayout, ExpressionTail, NodeHead};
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
        if context.content_mode != ContentMode::Formatted {
            return Ok(None);
        }
        let operator_end = span.start + unary.operator(self.ast).as_str().len() as u32;
        let packet = self.source_comments_in_range(Span::new(operator_end, span.end));
        if packet.is_empty() {
            return Ok(None);
        }
        let source = self.prepare_unary_operand_source(unary);
        let head = self.prepare_unary_operand_head(&source)?;
        let prepared = self.prepare_unary_operand_frame(unary, context, source, head);
        Ok(Some(self.allocator.alloc(prepared)))
    }

    /// The comment frame owns both delimiters around the operand. Otherwise
    /// the operand exposes its own formatted or copied right edge.
    pub(super) fn unary_tail_operand_mode(&self, unary: UnaryExpression) -> Option<ContentMode> {
        let source = self.prepare_unary_operand_source(unary);
        if self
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
        // Let the operator own the same outer frame when formatting its output again.
        let operand = if let Some(pair) = source_argument.as_parenthesized_expression(self.ast)
            && !self.has_suppression_in(pair.span(self.ast))
            && !self.has_leading_jsdoc(pair.span(self.ast).start)
            && !(self.has_jsdoc
                && self
                    .source_comments_in_range(Span::new(
                        pair.span(self.ast).start,
                        pair.expression(self.ast).span(self.ast).start,
                    ))
                    .iter()
                    .any(|&comment| self.is_jsdoc(comment)))
        {
            pair.expression(self.ast)
        } else {
            source_argument
        };
        let content = self.expression_content(operand);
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
        let mode = self.content_mode(leading);
        let mut context = ExpressionContext::at(ExpressionPosition::UnaryArgument(operator))
            .with_content_mode(mode);
        if inner.is_some() {
            context.source_tail_owner = SourceTailOwner::Enclosure;
        }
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
        }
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
        if framed {
            self.unary_frame_body_context(
                unary.operator(self.ast),
                source.content.data,
                source.context.content_mode,
            )
            .with_source_tail_owner(source.context.source_tail_owner)
        } else {
            source.context
        }
    }

    pub(super) fn format_unary_output(
        &mut self,
        unary: UnaryExpression,
        context: ExpressionContext<'ast>,
        prepared_cache: Option<&PreparedUnaryOperand<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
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
        let source = self.prepare_unary_operand_source(unary);
        write_operator(writer);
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
                    // Removed closers can span lines. Only the gap after the
                    // last one determines whether the suffix starts a line.
                    let suffix_start = trailing.first().map_or(tail_end, |first| {
                        let gap = self.source(Span::new(tail_end, first.span.start));
                        tail_end + gap.trim_end_matches(is_source_whitespace).len() as u32
                    });
                    let adjacency = self.format_expression_tail_adjacency(tail, writer)?;
                    self.comments.claim(trailing)?;
                    self.format_comment_run_after(
                        trailing,
                        CommentRunLayout::SourceAfter(suffix_start),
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
        comments: &'ast [Comment],
    ) -> Option<UnaryOperandTail<'ast>> {
        let last = comments.last()?;
        let binary = BinaryLike::from_data(argument, self.ast)?;
        let right = binary.right.span(self.ast);
        if self.line_breaks(argument_span.start, right.start) == 0
            || self.line_breaks(right.start, last.span.end) != 0
            || !matches!(
                self.comment_binding(comments, None),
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

            self.format_comment_run(
                comments,
                CommentRunLayout::FlatLeading(target_span.start),
                writer,
            )?;
            let tail = self.format_source_target(
                &target,
                context
                    .with_expression_start(super::ExpressionStart::None)
                    .with_lexical_head(None)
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
