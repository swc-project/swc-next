//! Actual await/yield operands and lexical meta-property expressions.

use swc_next_ecma_ast::{
    AwaitExpression, Expr, ExprData, GetSpan, MetaProperty, Span, YieldExpression,
};

use super::{
    ExpressionContext, ExpressionOutput, ExpressionPosition, Formatter, ParenthesesOwner, TailOwner,
};
use crate::formatter::comments::PunctuationDestination;
use crate::formatter::comments::{CommentRunLayout, NodeHead};
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::suppression::ContentMode;
use crate::{FormatError, document::Writer};

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_suspension_output(
        &mut self,
        data: ExprData,
        position: ExpressionPosition,
        writer: &mut Writer<'ast>,
        write: impl FnOnce(&mut Self, &mut Writer<'ast>) -> Result<ExpressionOutput<'ast>, FormatError>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        if !self.shift_suspension_needs_grammar_barrier(data, position) {
            return write(self, writer);
        }
        writer.text("(");
        let output = write(self, writer)?;
        writer.text(")");
        Ok(ExpressionOutput::closed(output.pending))
    }

    pub(super) fn format_await_output(
        &mut self,
        expression: AwaitExpression,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let receiver = context.is_call_or_member_receiver()
            && context.parentheses_owner == ParenthesesOwner::Expression;
        let shares_group = receiver
            && self.enclosing_await.is_some_and(|outer| {
                self.await_argument_starts_with(outer.argument(self.ast), expression)
            });
        let span = expression.span(self.ast);
        let lines = receiver.then(|| self.receiver_parentheses_constraints(span));
        let outer = self.enclosing_await.replace(expression);
        let mut write = |writer: &mut Writer<'ast>| {
            writer.text("await");
            self.format_unrestricted_keyword_argument(
                span.start + 5,
                expression.argument(self.ast),
                ExpressionPosition::AwaitArgument,
                writer,
            )
        };
        let result = if let Some((opening, closing)) = lines {
            let mut write = |writer: &mut Writer<'ast>| {
                let tail = writer.indent(|writer| {
                    opening.write_breakable(writer, FlatSeparator::Empty);
                    write(writer)
                })?;
                closing.write_breakable(writer, FlatSeparator::Empty);
                Ok(tail)
            };
            if shares_group {
                write(writer)
            } else {
                writer.group(false, write)
            }
        } else {
            write(writer)
        };
        self.enclosing_await = outer;
        result
    }

    /// Only the nearest await's actual leftmost expression can share its group.
    /// Prefix tokens and function bodies end the walk before unrelated awaits.
    fn await_argument_starts_with(&self, mut argument: Expr, awaited: AwaitExpression) -> bool {
        loop {
            if argument == Expr::AwaitExpression(awaited) {
                return true;
            }
            let data = self.ast.expr_data(argument);
            argument = match data {
                ExprData::ParenthesizedExpression(node) => node.expression(self.ast),
                ExprData::MemberExpression(node) => node.object(self.ast),
                ExprData::CallExpression(node) => node.callee(self.ast),
                ExprData::TaggedTemplateExpression(node) => node.tag(self.ast),
                ExprData::ChainExpression(node) => node.expression(self.ast),
                ExprData::TsNonNullExpression(node) => node.expression(self.ast),
                ExprData::TsAsExpression(node) => node.expression(self.ast),
                ExprData::TsSatisfiesExpression(node) => node.expression(self.ast),
                ExprData::ConditionalExpression(node) => node.test(self.ast),
                ExprData::AssignmentExpression(node) => {
                    match self.ast.assignment_target_data(node.left(self.ast)) {
                        swc_next_ecma_ast::AssignmentTargetData::SimpleAssignmentTarget(target) => {
                            super::targets::SimpleTarget::new(self.ast, target).expression()
                        }
                        _ => return false,
                    }
                }
                ExprData::SequenceExpression(node) => {
                    let Some(first) = node.expressions(self.ast).iter().next() else {
                        return false;
                    };
                    self.ast.get_node_in_sub_range(first)
                }
                ExprData::UpdateExpression(node) if !node.prefix(self.ast) => {
                    super::targets::SimpleTarget::new(self.ast, node.argument(self.ast))
                        .expression()
                }
                _ => {
                    let Some(binary) = super::binary::BinaryLike::from_data(data, self.ast) else {
                        return false;
                    };
                    binary.left
                }
            };
        }
    }

    pub(super) fn format_yield_output(
        &mut self,
        expression: YieldExpression,
        destination: PunctuationDestination,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let keyword_end = expression.span(self.ast).start + 5;
        let Some(argument) = expression.argument(self.ast) else {
            writer.text("yield");
            return Ok(ExpressionOutput::closed(None));
        };
        let (end, keyword) = if expression.delegate(self.ast) {
            let gap = Span::new(keyword_end, argument.span(self.ast).start);
            let comments = self.comments.in_range(gap);
            let Some(star) = self.find_token(gap, comments, "*") else {
                return Err(self.unsupported("delegated yield star boundary", expression));
            };
            writer.text("yield");
            self.format_source_token_gap(keyword_end, star, false, writer)?;
            let content = self.expression_content(argument);
            let start = content.expression.span(self.ast).start;
            let leading = self.source_comments_in_range(Span::new(star + 1, start));
            if !matches!(
                content.data,
                ExprData::BinaryExpression(_)
                    | ExprData::LogicalExpression(_)
                    | ExprData::SequenceExpression(_)
            ) && !self.restricted_head_requires_envelope(leading, start)
            {
                // The star permits a line terminator before an ordinary operand.
                writer.text("*");
                return self.format_unrestricted_keyword_argument(
                    star + 1,
                    argument,
                    ExpressionPosition::YieldArgument,
                    writer,
                );
            }
            (star + 1, "*")
        } else {
            (keyword_end, "yield")
        };
        self.format_yield_argument(
            end,
            argument,
            destination,
            |writer| writer.text(keyword),
            writer,
        )
    }

    fn format_unrestricted_keyword_argument(
        &mut self,
        keyword_end: u32,
        argument: Expr,
        position: ExpressionPosition,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let span = argument.span(self.ast);
        let leading = self.comments.between(Span::new(keyword_end, span.start))?;
        let mode = self.content_mode(leading);
        let first = leading
            .first()
            .map_or(span.start, |comment| comment.span.start);
        self.line_constraint(keyword_end, first)
            .write(writer, FlatSeparator::Space, Writer::space);
        self.comments.claim(leading)?;
        self.format_expression_with_leading_comments_and_raw_end(
            argument,
            NodeHead {
                comments: leading,
                content_start: span.start,
                layout: CommentRunLayout::FlatLeading(span.start),
                gap_end: None,
            },
            ExpressionContext::at(position)
                .with_content_mode(mode)
                .with_tail_owner(TailOwner::ParentOperation),
            writer,
        )
    }

    pub(super) fn format_meta_property(
        &mut self,
        expression: MetaProperty,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let meta = expression.meta(ast);
        let property = expression.property(ast);
        let gap = Span::new(meta.span(ast).end, property.span(ast).start);
        let comments = self.comments.in_range(gap);
        let Some(dot) = self.find_token(gap, comments, ".") else {
            return Err(self.unsupported("meta property dot boundary", expression));
        };
        let meta_name = ast.get_utf8(meta.name(ast));
        let keyword_packet = if meta_name == "import" && self.has_suppression {
            let before_dot = self.comments.in_range(Span::new(gap.start, dot));
            (self.content_mode(before_dot) == ContentMode::Verbatim)
                .then_some(Span::new(meta.span(ast).start, dot))
        } else {
            None
        };
        if let Some(packet) = keyword_packet {
            // An ignored import keyword includes its trivia before the dot.
            self.format_verbatim(packet, writer)?;
        } else {
            writer.text(meta_name);
            self.format_source_token_gap(gap.start, dot, false, writer)?;
        }
        writer.text(".");
        self.format_source_token_gap(dot + 1, gap.end, false, writer)?;
        writer.text(ast.get_utf8(property.name(ast)));
        Ok(())
    }
}
