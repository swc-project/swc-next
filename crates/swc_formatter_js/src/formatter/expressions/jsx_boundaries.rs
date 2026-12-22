//! Expression frames around JSX and the JavaScript operand inside a JSX container.

use super::arrows::ArrowLayout;
use super::binary::{BinaryOperatorKind, OperandSide};
use super::parentheses::ExpressionContent;
use super::{
    ExpressionContext, ExpressionPosition, Formatter, JsxCallbackContext, OperandIndent,
    ParenthesesOwner, TailOwner,
};
use crate::formatter::comments::{CommentBinding, CommentRoles, ExpressionTail, NodeHead};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::suppression::ContentMode;
use crate::{FormatError, document::Writer};
use swc_next_ecma_ast::{CallExpression, Comment, Expr, ExprData, GetSpan, Span};

pub(in crate::formatter) struct JsxSpreadOperand<'ast> {
    expression: Expr,
    content: Option<ExpressionContent>,
    context: ExpressionContext<'ast>,
    pub(in crate::formatter) span: Span,
    pub(in crate::formatter) leading: &'ast [Comment],
    pub(in crate::formatter) move_head_before_spread: bool,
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
    pub(super) fn jsx_expression_needs_parentheses(position: ExpressionPosition) -> bool {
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
                | ExpressionPosition::TypeBinaryOperand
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

    pub(super) fn jsx_grammar_pair_is_enclosed(position: ExpressionPosition) -> bool {
        Self::jsx_expression_needs_parentheses(position)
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

    /// A complete diagnostic packet can move inside the JSX frame while
    /// keeping its role, its source gaps, and the first covered JSX token.
    pub(super) fn prepare_diagnostic_jsx_initializer_head(
        &self,
        content: &ExpressionContent,
        leading: &[Comment],
        context: ExpressionContext<'ast>,
    ) -> Option<&'ast [Comment]> {
        if self.diagnostic_lines.is_empty()
            || context.content_mode != ContentMode::Formatted
            || context.parentheses_owner != ParenthesesOwner::Expression
            || !matches!(
                context.position,
                ExpressionPosition::Initializer(_)
                    | ExpressionPosition::AssignmentRight(_)
                    | ExpressionPosition::ArrowBody
                    | ExpressionPosition::ExportDefault
            )
        {
            return None;
        }
        let has_children = match content.data {
            ExprData::JsxElement(element) => !element.children(self.ast).is_empty(),
            ExprData::JsxFragment(fragment) => !fragment.children(self.ast).is_empty(),
            _ => false,
        };
        if !has_children {
            return None;
        }
        let span = content.expression.span(self.ast);
        if self.source_line_breaks(span.start, span.end) == 0 {
            return None;
        }
        let (opening, closing) = if let Some(removed) = content.parentheses {
            if removed.tail.is_some()
                || self.diagnostic_line_is_sensitive(removed.source.outer.start)
                || !matches!(removed.head.lexical_binding, CommentBinding::Unbound)
            {
                return None;
            }
            (removed.source.outer.start, removed.source.outer.end - 1)
        } else {
            (span.start, span.end)
        };
        let start = leading
            .first()
            .map_or(opening, |comment| opening.min(comment.span.start));
        let comments = self.source_comments_in_range(Span::new(start, span.start));
        let first = comments.first()?;
        if self.diagnostic_line_is_sensitive(first.span.start)
            || !self.source_position_starts_line(first.span.start)
            || self
                .diagnostic_head_coverage(comments, span.start)
                .is_none()
            || self.lint_gap_is_covered(start, span.start)
            || self.coverage_lines.intersects(Span::new(start, span.end))
            || self.jsx_closer_constraint(span.end, closing) == LineConstraint::SameLine
            || comments.iter().any(|&comment| {
                !self
                    .comment_roles(comment)
                    .difference(CommentRoles::DIAGNOSTIC)
                    .is_empty()
                    || self.comment_directive(comment).is_some()
            })
        {
            return None;
        }
        Some(comments)
    }

    pub(super) fn format_jsx_expression<T>(
        &mut self,
        span: Span,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
        content: impl FnOnce(&mut Self, &mut Writer<'ast>) -> Result<T, FormatError>,
    ) -> Result<T, FormatError> {
        let required = context.jsx_field_initializer;
        if !Self::jsx_expression_has_optional_frame(context)
            || !required && self.line_constraint(span.start, span.end) == LineConstraint::SameLine
        {
            return content(self, writer);
        }
        let callback_body = matches!(context.jsx_callback, JsxCallbackContext::Body);
        let opening = self.line_constraint(span.start, span.start);
        let closing = self.jsx_closer_constraint(span.end, span.end);
        writer.group(callback_body, |writer| {
            if required {
                writer.text("(");
            } else {
                writer.if_break("(");
            }
            let result = writer.indent(|writer| {
                opening.write_breakable(writer, FlatSeparator::Empty);
                content(self, writer)
            })?;
            closing.write_breakable(writer, FlatSeparator::Empty);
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
            .filter(|_| {
                matches!(source_binding, CommentBinding::Unbound)
                    && !self.diagnostic_range_is_sensitive(envelope)
            });
        let mut body = ignored.map_or(expression, |ignored| ignored.expression);
        let mut body_span = body.span(self.ast);
        if ignored.is_some() {
            leading = self.source_comments_in_range(Span::new(opening, body_span.start));
            context = context.with_content_mode(ContentMode::Verbatim);
            content = None;
        }
        // Resolve the emitted ignored operand before relocating its complete head.
        // A retained source pair remains opaque; an exposed child keeps its raw body.
        let retained_target = context.is_verbatim().then_some(body_span);
        let exterior_head = &leading[before_count..];
        let mut binding = if retained_target.is_some() {
            let binding = self.comment_binding(leading, envelope, retained_target);
            let ordinary = CommentBinding::combine_all(
                exterior_head
                    .iter()
                    .filter(|&&comment| self.comment_roles(comment).is_empty())
                    .map(|comment| {
                        self.expression_head_binding(std::slice::from_ref(comment), body)
                    }),
            );
            if matches!(ordinary, CommentBinding::Unbound) {
                binding
            } else {
                CommentBinding::SourceBound
            }
        } else {
            exterior_binding
        };
        if let Some(parenthesized) = expression.as_parenthesized_expression(self.ast)
            && let Some(prepared) = content.as_ref()
            && self.source_parentheses_head_is_removable(parenthesized, prepared, context)
            && let Some(removed) = prepared.parentheses
        {
            binding = binding.combine(removed.head.binding);
            if matches!(binding, CommentBinding::Unbound) {
                // Select the complete emitted operand before relocating its head.
                // Tail comments stay fenced by the spread's actual closing brace.
                body = prepared.expression;
                body_span = body.span(self.ast);
                leading = self.source_comments_in_range(Span::new(opening, body_span.start));
                content = Some(ExpressionContent::bare(body, prepared.data));
            }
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
            move_head_before_spread: leading.len() > before_count
                && binding.allows_relocation(retained_target),
            has_inner_comments: removed_comments,
        }
    }
}
