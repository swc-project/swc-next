//! Expression frames around JSX and the JavaScript operand inside a JSX container.

use super::arrows::ArrowLayout;
use super::binary::{BinaryOperatorKind, OperandSide};
use super::parentheses::{ExpressionContent, Grouping};
use super::{
    ExpressionContext, ExpressionPosition, Formatter, JsxCallbackContext, OperandIndent,
    ParenthesesOwner, TailOwner,
};
use crate::formatter::comments::{CommentBinding, ExpressionTail, NodeHead};
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::suppression::ContentMode;
use crate::{FormatError, document::Writer};
use swc_next_ecma_ast::{CallExpression, Comment, Expr, ExprData, GetSpan, Span};

pub(in crate::formatter) struct JsxSpreadOperand<'ast> {
    expression: Expr,
    content: Option<ExpressionContent>,
    context: ExpressionContext<'ast>,
    pub(in crate::formatter) span: Span,
    pub(in crate::formatter) leading: &'ast [Comment],
    pub(in crate::formatter) has_inner_comments: bool,
}

impl<'ast> JsxSpreadOperand<'ast> {
    pub(in crate::formatter) fn write(
        self,
        formatter: &mut Formatter<'ast, '_>,
        head: NodeHead<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        if self.context.is_verbatim() {
            formatter.format_comment_run(head.comments, head.layout, writer)?;
            formatter.format_verbatim_expression(self.expression, self.context, writer)?;
            return Ok(None);
        }
        formatter.format_jsx_operand(self.expression, self.content, head, self.context, writer)
    }
}

impl ExpressionContext<'_> {
    pub(in crate::formatter) fn jsx_container(
        mode: ContentMode,
        indent: OperandIndent,
        hug_arrow: bool,
        callback: Option<CallExpression>,
    ) -> Self {
        Self::at(ExpressionPosition::JsxExpression)
            .with_content_mode(mode)
            .with_arrow_layout(if hug_arrow {
                ArrowLayout::JsxExpression
            } else {
                ArrowLayout::Ordinary
            })
            .with_jsx_callback(callback.map_or(
                JsxCallbackContext::Ordinary,
                JsxCallbackContext::ContainerCall,
            ))
            .with_operand_indent(indent)
            .with_tail_owner(TailOwner::ParentOperation)
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    fn jsx_prefers_parentheses(position: ExpressionPosition) -> bool {
        matches!(
            position,
            ExpressionPosition::UnaryArgument(_)
                | ExpressionPosition::AwaitArgument
                | ExpressionPosition::SpreadArgument
                | ExpressionPosition::JsxSpreadAttribute
                | ExpressionPosition::JsxSpreadChild
                | ExpressionPosition::SequenceMember
                | ExpressionPosition::ForSequenceMember
                | ExpressionPosition::TemplateInterpolation
        )
    }

    fn jsx_requires_parentheses(position: ExpressionPosition) -> bool {
        matches!(
            position,
            ExpressionPosition::TypeBinaryOperand
                | ExpressionPosition::TypeAssertionOperand
                | ExpressionPosition::NonNullOperand
                | ExpressionPosition::InstantiationOperand { .. }
                | ExpressionPosition::MemberObject(_)
                | ExpressionPosition::MemberAssignmentObject
                | ExpressionPosition::CallCallee { .. }
                | ExpressionPosition::TemplateTag
                | ExpressionPosition::NewCallee
                | ExpressionPosition::Superclass
                | ExpressionPosition::UpdateArgument
                | ExpressionPosition::AssignmentTarget
                | ExpressionPosition::ForInitializer {
                    parentheses: true,
                    ..
                }
                | ExpressionPosition::BinaryOperand {
                    operator: BinaryOperatorKind::Binary(
                        swc_next_ecma_ast::BinaryOperator::LessThan
                    ),
                    side: OperandSide::Left,
                }
        )
    }

    pub(super) fn jsx_expression_grouping(position: ExpressionPosition, start: u32) -> Grouping {
        if Self::jsx_prefers_parentheses(position) {
            Grouping::Preferred(start)
        } else {
            Grouping::required_if(Self::jsx_requires_parentheses(position))
        }
    }

    pub(super) fn jsx_grammar_pair_is_enclosed(position: ExpressionPosition) -> bool {
        (Self::jsx_prefers_parentheses(position) || Self::jsx_requires_parentheses(position))
            && !matches!(
                position,
                ExpressionPosition::CallCallee { .. } | ExpressionPosition::NewCallee
            )
    }

    pub(super) fn jsx_expression_has_optional_frame(context: ExpressionContext<'ast>) -> bool {
        context.parentheses_owner == ParenthesesOwner::Expression
            && matches!(
                context.position,
                ExpressionPosition::AssignmentRight(_)
                    | ExpressionPosition::Initializer(_)
                    | ExpressionPosition::ArrowBody
                    | ExpressionPosition::RestrictedArgument
                    | ExpressionPosition::YieldArgument
                    | ExpressionPosition::PropertyValue
                    | ExpressionPosition::BinaryOperand {
                        operator: BinaryOperatorKind::Binary(_),
                        ..
                    }
                    | ExpressionPosition::ExportDefault
            )
    }

    pub(super) fn format_jsx_expression<T>(
        &mut self,
        context: ExpressionContext<'ast>,
        exposed: Option<Expr>,
        writer: &mut Writer<'ast>,
        content: impl FnOnce(&mut Self, &mut Writer<'ast>) -> Result<T, FormatError>,
    ) -> Result<T, FormatError> {
        let required = context.jsx_field_initializer;
        // When the head is part of the group, the new pair comes before
        // its comments. Otherwise even the broken layout must leave the
        // exposed JSX adjacent to any annotation already emitted.
        if !Self::jsx_expression_has_optional_frame(context)
            || exposed.is_some_and(|expr| !self.can_change_grouping(expr.span(self.ast).start))
        {
            return content(self, writer);
        }
        let callback_body = matches!(context.jsx_callback, JsxCallbackContext::Body);

        writer.group(callback_body, |writer| {
            if required {
                writer.text("(");
            } else {
                writer.if_break("(");
            }
            let result = writer.indent(|writer| {
                FlatSeparator::Empty.write_breakable(writer);
                content(self, writer)
            })?;
            FlatSeparator::Empty.write_breakable(writer);
            if required {
                writer.text(")");
            } else {
                writer.if_break(")");
            }
            Ok(result)
        })
    }

    pub(in crate::formatter) fn format_jsx_operand(
        &mut self,
        expression: Expr,
        content: Option<ExpressionContent>,
        head: NodeHead<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        match content {
            Some(content) => self.format_prepared_expression_with_leading_comments(
                expression, content, head, context, writer,
            ),
            None => self.format_expression_with_leading_comments(expression, head, context, writer),
        }
    }

    pub(in crate::formatter) fn prepare_jsx_spread_operand(
        &self,
        expression: Expr,
        content: Option<ExpressionContent>,
        mut context: ExpressionContext<'ast>,
        envelope: Span,
        mut leading: &'ast [Comment],
        before_count: usize,
    ) -> JsxSpreadOperand<'ast> {
        let opening = envelope.start + 1;
        let mut content = if context.is_verbatim() {
            None
        } else {
            content.or_else(|| {
                expression
                    .as_parenthesized_expression(self.ast)
                    .is_some()
                    .then(|| self.expression_content(expression))
            })
        };
        let source_head = content.as_ref().and_then(|content| {
            (self.has_suppression && matches!(content.data, ExprData::ParenthesizedExpression(_)))
                .then(|| self.source_parentheses_head_content(content.data, context))
        });
        let exterior_binding = self.expression_head_binding(&leading[before_count..], expression);
        let source_binding = content
            .as_ref()
            .and_then(|content| content.parentheses)
            .map_or(exterior_binding, |removed| {
                exterior_binding.combine(removed.head.binding)
            });
        let ignored = source_head
            .as_ref()
            .and_then(|head| head.ignored.as_ref())
            .filter(|_| matches!(source_binding, CommentBinding::Unbound));
        let mut body = ignored.map_or(expression, |ignored| ignored.expression);
        let mut body_span = body.span(self.ast);
        if ignored.is_some() {
            leading = self.source_comments_in_range(Span::new(opening, body_span.start));
            context = context.with_content_mode(ContentMode::Verbatim);
            content = None;
        }
        if let Some(parenthesized) = expression.as_parenthesized_expression(self.ast)
            && let Some(prepared) = content.as_ref()
            && self.source_parentheses_head_is_removable(parenthesized, prepared, context)
            && let Some(removed) = prepared.parentheses
            && matches!(
                exterior_binding.combine(removed.head.binding),
                CommentBinding::Unbound
            )
        {
            // Select the complete emitted operand before relocating its head.
            // Tail comments stay fenced by the spread's actual closing brace.
            body = prepared.expression;
            body_span = body.span(self.ast);
            leading = self.source_comments_in_range(Span::new(opening, body_span.start));
            content = Some(ExpressionContent::bare(body, prepared.data));
        }
        let removed_comments = content.as_ref().is_some_and(|content| {
            if self.jsx_source_pair_is_enclosed(body, content, context) {
                return false;
            }
            if content.parentheses.is_some_and(|removed| {
                removed.head.has_comments
                    || !self
                        .source_comments_in_range(Span::new(
                            removed.source.inner.end,
                            removed.source.outer.end,
                        ))
                        .is_empty()
            }) {
                return true;
            }
            // An ignored child can emerge from a source pair that the pure
            // removable-content view correctly keeps opaque.
            if self.has_suppression && matches!(content.data, ExprData::ParenthesizedExpression(_))
            {
                return source_head
                    .as_ref()
                    .and_then(|head| head.leading())
                    .is_some_and(|span| !self.source_comments_in_range(span).is_empty());
            }
            false
        });
        JsxSpreadOperand {
            expression: body,
            content,
            context,
            span: body_span,
            leading,
            has_inner_comments: removed_comments,
        }
    }
}
