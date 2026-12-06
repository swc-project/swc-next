//! Runtime expression slots and the distinct tagged-template operand edge.

use swc_next_ecma_ast::{
    Comment, Expr, ExprData, GetSpan, Span, TaggedTemplateExpression, TemplateLiteral,
};

use super::{
    AccessKind, ExpressionContext, ExpressionPosition, ExpressionTypeArguments, OperandIndent,
    TailOwner,
};
use crate::formatter::comments::{
    CommentBoundary, CommentGap, CommentRunLayout, ExpressionTail, NodeHead,
    PreparedCommentAdjacency,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::source::is_source_whitespace;
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::formatter::templates::{TemplateSlot, TemplateSlotLayout};
use crate::formatter::{Formatter, embedded_templates::TemplateLanguage};
use crate::{FormatError, document::Writer};
use swc_next_formatter_core::LabelId;

struct TemplateTagHead<'ast> {
    tag: Expr,
    quasi: TemplateLiteral,
    types: Option<ExpressionTypeArguments<'ast>>,
    tag_mode: ContentMode,
    quasi_mode: ContentMode,
    gap: TemplateTagGap<'ast>,
}

enum TemplateTagGap<'ast> {
    Source {
        span: Span,
        comments: &'ast [Comment],
    },
    QuasiHead {
        span: Span,
        comments: &'ast [Comment],
    },
    Formatted(CommentBoundary<'ast>),
}

impl ExpressionContext<'_> {
    fn template_tag(self, mode: ContentMode) -> Self {
        self.type_operand(
            ExpressionPosition::TemplateTag,
            mode,
            TailOwner::ParentOperation,
        )
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_template_literal(
        &mut self,
        template: TemplateLiteral,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if self.embedded_templates.is_some()
            && let Some(language) = self.plain_template_language(template, None)
            && self.can_embed_template(template, language)
        {
            let (value, id) =
                writer.record_with_value(|w| self.write_embedded_literal(template, language, w))?;
            self.template_records().finish_template(template, id, value);
            writer.write_fragment(value);
            return Ok(());
        }
        self.write_ordinary_literal(template, writer)
    }

    fn write_embedded_literal(
        &mut self,
        template: TemplateLiteral,
        language: TemplateLanguage,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<LabelId>, FormatError> {
        let ast = self.ast;
        let mut holes = Vec::with_capacity(template.expressions(ast).len());
        let (fallback, ()) = writer.record_with_value(|w| {
            w.text("`");
            self.format_template_body(
                template.span(ast),
                template.quasis(ast),
                template.expressions(ast),
                Some(&mut holes),
                Self::format_template_expression_slot,
                w,
            )?;
            w.text("`");
            Ok::<_, FormatError>(())
        })?;
        let id = self.register_template(template, language, holes)?;
        if let Some(id) = id {
            writer.label(id, |w| w.write_fragment(fallback));
        } else {
            writer.write_fragment(fallback);
        }
        Ok(id)
    }

    fn write_ordinary_literal(
        &mut self,
        template: TemplateLiteral,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        writer.text("`");
        self.format_template_body(
            template.span(ast),
            template.quasis(ast),
            template.expressions(ast),
            None,
            Self::format_template_expression_slot,
            writer,
        )?;
        writer.text("`");
        Ok(())
    }

    fn format_template_expression_slot(
        &mut self,
        expression: Expr,
        slot: TemplateSlot,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let span = slot.content;
        let (leading, trailing) = self.template_slot_comments(slot);
        let leading_mode = self.content_mode(leading);
        let trailing_mode = self.content_mode(trailing);
        let mode =
            if leading_mode == ContentMode::Verbatim || trailing_mode == ContentMode::Verbatim {
                ContentMode::Verbatim
            } else {
                ContentMode::Formatted
            };
        let after = self.prepare_comment_boundary(trailing, span.end, slot.interior.end);
        let content = (mode == ContentMode::Formatted && leading.is_empty() && trailing.is_empty())
            .then(|| self.expression_content(expression));
        let mut layout = match &content {
            Some(content) => self.template_expression_slot_layout(content.data),
            None => TemplateSlotLayout::Boundaries(mode),
        };
        let context = ExpressionContext::at(ExpressionPosition::TemplateInterpolation)
            .with_content_mode(mode)
            .with_tail_owner(TailOwner::ParentOperation);
        if matches!(layout, TemplateSlotLayout::Child)
            && let Some(content) = &content
            && self.released_diagnostic_head_requires_line(content, context)
        {
            layout = TemplateSlotLayout::Boundaries(mode);
        }
        let released = if matches!(layout, TemplateSlotLayout::Child)
            && let Some(content) = &content
            && content
                .parentheses
                .is_some_and(|removed| removed.head.has_comments)
        {
            let (_, comments) = self.split_source_comments_by_start(span.start);
            self.relocatable_released_expression_head(expression, content, context, comments)?
        } else {
            None
        };
        // The interpolation owns the prefix of the surviving head, including
        // comments exposed by a removed opener. Its layout is decided before
        // either the comment packet or the expression can be emitted.
        let (leading, head_start, layout) = if let Some(head) = released {
            (
                head.comments,
                head.content_start,
                TemplateSlotLayout::Boundaries(mode),
            )
        } else {
            let layout = if matches!(layout, TemplateSlotLayout::Child)
                && let Some(content) = &content
                && content
                    .parentheses
                    .is_some_and(|removed| removed.tail.is_some())
                && let Some(pair) = expression.as_parenthesized_expression(self.ast)
                && self.source_parentheses_head_operand(pair, context)
                    == Some((content.expression, mode))
            {
                // The released tail will belong to the interpolation gap on
                // the next pass. Let the same frame own it on the first pass.
                TemplateSlotLayout::Boundaries(mode)
            } else {
                layout
            };
            (leading, span.start, layout)
        };
        let opening_start = leading
            .first()
            .map_or(head_start, |comment| comment.span.start);
        let opening = if leading_mode == ContentMode::Verbatim {
            self.source_line_constraint(slot.interior.start, opening_start)
        } else {
            self.line_constraint(slot.interior.start, opening_start)
        };
        let head_layout = self.template_slot_head_layout(leading, head_start);
        self.format_template_slot(
            slot,
            opening,
            after.gap(),
            layout,
            writer,
            |formatter, layout, writer| {
                let leading = formatter.comments.pending_suffix(leading);
                formatter.comments.claim(leading)?;
                let head = NodeHead {
                    comments: leading,
                    content_start: head_start,
                    layout: head_layout,
                    gap_end: None,
                };
                let operand_indent = match layout {
                    TemplateSlotLayout::Child => OperandIndent::Expression,
                    TemplateSlotLayout::Boundaries(_) => OperandIndent::Parent,
                };
                let context = context.with_operand_indent(operand_indent);
                let tail = match content {
                    Some(content) => formatter.format_prepared_expression_with_leading_comments(
                        expression, content, head, context, writer,
                    ),
                    None => formatter
                        .format_expression_with_leading_comments(expression, head, context, writer),
                }?;
                let mut closing = after.gap();
                if after.is_empty()
                    && let Some(tail) = &tail
                    && let Some(last) = tail.comments.last()
                {
                    closing = formatter
                        .prepare_comment_boundary(tail.comments, tail.source_end, slot.interior.end)
                        .gap();
                    if matches!(closing, CommentGap::Source(LineConstraint::Unconstrained))
                        && formatter.line_breaks(tail.source_end, last.span.end) != 0
                    {
                        closing = CommentGap::Source(LineConstraint::NewLine(1));
                    }
                }
                let adjacency = formatter.format_expression_tail_adjacency(tail, writer)?;
                formatter.format_comment_boundary_after(
                    &after.pending(&formatter.comments),
                    adjacency,
                    writer,
                )?;
                Ok(closing)
            },
        )
    }

    fn template_expression_slot_layout(&self, data: ExprData) -> TemplateSlotLayout {
        if matches!(
            data,
            ExprData::IdentifierReference(_)
                | ExprData::ConditionalExpression(_)
                | ExprData::SequenceExpression(_)
                | ExprData::TsAsExpression(_)
                | ExprData::TsSatisfiesExpression(_)
                | ExprData::BinaryExpression(_)
                | ExprData::LogicalExpression(_)
                // Retained source pairs keep their existing boundary owner.
                | ExprData::ParenthesizedExpression(_)
        ) || self.template_slot_is_member(data)
        {
            TemplateSlotLayout::Boundaries(ContentMode::Formatted)
        } else {
            TemplateSlotLayout::Child
        }
    }

    fn template_slot_is_member(&self, mut data: ExprData) -> bool {
        loop {
            data = match data {
                ExprData::ChainExpression(chain) => self.ast.expr_data(chain.expression(self.ast)),
                ExprData::TsNonNullExpression(non_null) => {
                    self.ast.expr_data(non_null.expression(self.ast))
                }
                // The prepared expression still owns and emits the source pair.
                ExprData::ParenthesizedExpression(parenthesized) => {
                    self.ast.expr_data(parenthesized.expression(self.ast))
                }
                _ => return matches!(data, ExprData::MemberExpression(_)),
            };
        }
    }

    fn prepare_template_tag(
        &self,
        node: TaggedTemplateExpression,
    ) -> Result<TemplateTagHead<'ast>, FormatError> {
        let tag = node.tag(self.ast);
        let mut types = node
            .type_arguments(self.ast)
            .map(|types| self.prepare_expression_type_arguments(tag, types, AccessKind::Ordinary))
            .transpose()?;
        let end = types.as_ref().map_or_else(
            || tag.span(self.ast).end,
            |types| types.node.span(self.ast).end,
        );
        let quasi = node.quasi(self.ast);
        let start = quasi.span(self.ast).start;
        if end > start {
            return Err(self.unsupported("template tag boundary", node));
        }
        let gap = Span::new(end, start);
        let comments = if end == start {
            &[][..]
        } else {
            self.source_comments_in_range(gap)
        };
        let mut tag_mode = types
            .as_ref()
            .map_or(ContentMode::Formatted, |types| types.callee_mode);
        let mut quasi_mode = ContentMode::Formatted;
        if self.content_mode(comments) == ContentMode::Verbatim {
            for (_, position) in self.suppressed_comment_runs(comments, start) {
                if matches!(position, SuppressionPosition::EndOfLine) {
                    tag_mode = ContentMode::Verbatim;
                    if let Some(types) = &mut types {
                        types.mode = ContentMode::Verbatim;
                    }
                } else {
                    quasi_mode = ContentMode::Verbatim;
                }
            }
        }
        let gap = if tag_mode == ContentMode::Verbatim || quasi_mode == ContentMode::Verbatim {
            if !self.template_tag_gap_is_trivia(gap, comments) {
                return Err(self.unsupported("template tag source boundary", node));
            }
            TemplateTagGap::Source {
                span: gap,
                comments,
            }
        } else if self.template_comments_lead_quasi(comments) {
            // Ordinary tag-edge comments lead the quasi, including end-of-line runs.
            // https://github.com/prettier/prettier/commit/b35943fa92110ec69dafb08fb98bbe37545a35d9
            TemplateTagGap::QuasiHead {
                span: gap,
                comments,
            }
        } else {
            TemplateTagGap::Formatted(self.prepare_comment_boundary(comments, end, start))
        };
        Ok(TemplateTagHead {
            tag,
            quasi,
            types,
            tag_mode,
            quasi_mode,
            gap,
        })
    }

    fn template_comments_lead_quasi(&self, comments: &[Comment]) -> bool {
        !comments.is_empty()
            && comments
                .iter()
                .all(|&comment| self.comment_roles(comment).is_empty())
    }

    fn template_tag_gap_is_trivia(&self, gap: Span, comments: &[Comment]) -> bool {
        let mut start = gap.start;
        for comment in comments {
            if !self
                .source(Span::new(start, comment.span.start))
                .chars()
                .all(is_source_whitespace)
            {
                return false;
            }
            start = comment.span.end;
        }
        self.source(Span::new(start, gap.end))
            .chars()
            .all(is_source_whitespace)
    }

    pub(super) fn template_tag_head_operand(
        &self,
        node: TaggedTemplateExpression,
        context: ExpressionContext<'ast>,
    ) -> Result<(Expr, ExpressionContext<'ast>), FormatError> {
        // Only suppression can change the real tag edge's content mode.
        if !self.has_suppression || context.content_mode == ContentMode::Verbatim {
            return Ok((
                node.tag(self.ast),
                context.template_tag(context.content_mode),
            ));
        }
        let head = self.prepare_template_tag(node)?;
        Ok((head.tag, context.template_tag(head.tag_mode)))
    }

    pub(super) fn format_tagged_template(
        &mut self,
        node: TaggedTemplateExpression,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let head = self.prepare_template_tag(node)?;
        let ast = self.ast;
        let quasi = head.quasi;
        let quasi_mode = head.quasi_mode;
        if self.embedded_templates.is_some()
            && quasi_mode == ContentMode::Formatted
            && let Some(language) = self.tagged_template_language(head.tag, quasi)
            && self.can_embed_template(quasi, language)
        {
            let (value, id) = writer.record_with_value(|w| {
                self.format_tag_head(head, context, w)?;
                self.write_embedded_literal(quasi, language, w)
            })?;
            self.template_records().finish_template(quasi, id, value);
            writer.write_fragment(value);
        } else {
            self.format_tag_head(head, context, writer)?;
            if quasi_mode == ContentMode::Verbatim {
                let span = quasi.span(ast);
                self.format_verbatim_with_comments(
                    span,
                    self.source_comments_in_range(span),
                    writer,
                )?;
            } else {
                self.write_ordinary_literal(quasi, writer)?;
            }
        }
        Ok(None)
    }

    fn format_tag_head(
        &mut self,
        head: TemplateTagHead<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let tail = self.format_expression(head.tag, context.template_tag(head.tag_mode), writer)?;
        let mut gap = head.gap;
        let mut starts_line = false;
        if let Some(types) = head.types {
            self.format_expression_type_arguments(&types, tail, writer)?;
        } else if let Some(tail) = tail {
            let span = Span::new(tail.source_end, head.quasi.span(self.ast).start);
            let comments = self.source_comments_in_range(span);
            starts_line =
                PreparedCommentAdjacency::after_comments(tail.comments).ends_in_line_comment();
            if !starts_line && self.template_comments_lead_quasi(comments) {
                // Removing the tag's closing parenthesis joins ordinary comments
                // on both sides of it into the quasi's leading run.
                gap = TemplateTagGap::QuasiHead { span, comments };
            } else {
                self.format_expression_tail(Some(tail), writer)?;
                if starts_line {
                    writer.hard_line();
                }
            }
        }
        match gap {
            TemplateTagGap::Source { span, comments } => {
                self.format_verbatim_with_comments(span, comments, writer)?;
            }
            TemplateTagGap::QuasiHead { span, comments } => {
                let pending = self.comments.pending_suffix(comments);
                if let Some(first) = pending.first() {
                    let claimed = &comments[..comments.len() - pending.len()];
                    let start = claimed.last().map_or(span.start, |last| last.span.end);
                    // An emitted tag-tail line already separates a comment that
                    // followed the removed closer on the same source line.
                    let flat = if starts_line {
                        FlatSeparator::Empty
                    } else {
                        FlatSeparator::Space
                    };
                    self.line_constraint(start, first.span.start)
                        .write(writer, flat, |writer| {
                            if self.line_breaks(start, first.span.start) != 0 {
                                writer.line();
                            } else if !starts_line {
                                writer.space();
                            }
                        });
                }
                self.comments.claim(pending)?;
                self.format_comment_run(
                    pending,
                    CommentRunLayout::GroupedLeading(span.end),
                    writer,
                )?;
            }
            TemplateTagGap::Formatted(gap) => {
                self.format_comment_boundary(&gap.pending(&self.comments), writer)?;
                gap.line_constraint()
                    .write(writer, FlatSeparator::Empty, |_| {});
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::with_first_expression;

    fn check_tag(source: &str, copy_tag: bool, copy_quasi: bool) {
        with_first_expression(source, |formatter, expression| {
            let ast = formatter.ast;
            let ExprData::TaggedTemplateExpression(node) = ast.expr_data(expression) else {
                panic!("expected a tagged template");
            };
            let comments = ast.comments();
            let gap = std::mem::discriminant(&formatter.prepare_template_tag(node).unwrap().gap);
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                let head = f.prepare_template_tag(node).unwrap();
                assert_eq!(std::mem::discriminant(&head.gap), gap);
                assert_eq!(head.tag_mode == ContentMode::Verbatim, copy_tag);
                assert_eq!(head.quasi_mode == ContentMode::Verbatim, copy_quasi);
                let mut writer = Writer::new(f.allocator);
                f.format_tagged_template(
                    node,
                    ExpressionContext::at(ExpressionPosition::Nested),
                    &mut writer,
                )
                .unwrap();
                assert!(f.comments.first().is_none());
                let output = writer.finish().print(f.options.into());
                for (i, comment) in comments.iter().enumerate() {
                    assert_eq!(
                        output.matches(f.source(comment.span)).count(),
                        usize::from(i >= claimed)
                    );
                }
            }
        });
    }

    #[test]
    fn tag_comments() {
        check_tag(
            "(make(  value  )) /* note */ /* prettier-ignore */\n`raw`;",
            true,
            false,
        );

        check_tag(
            "tag<T> /* prettier-ignore */ `raw ${ /* value */ x }`;",
            false,
            true,
        );

        check_tag("tag /* first */ /* second */ `raw`;", false, false);

        check_tag("tag /* @__PURE__ */ `raw`;", false, false);
    }
}
