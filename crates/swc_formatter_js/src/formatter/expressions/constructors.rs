//! Constructor keyword ownership and member-expression callee grammar.
use super::AccessKind;

use swc_next_ecma_ast::{Expr, ExprData, GetSpan, NewExpression, Span};

use super::arguments::SourceArguments;
use super::typescript::ExpressionTypeArguments;
use super::{ExpressionContext, ExpressionPosition, Formatter, MemberLayout, TailOwner};
use crate::formatter::comments::{CommentRunLayout, ExpressionTail, NodeHead};
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::suppression::ContentMode;
use crate::{FormatError, document::Writer};

pub(super) struct SourceConstructor<'ast> {
    arguments: Option<SourceArguments<'ast>>,
    bare_types: Option<ExpressionTypeArguments<'ast>>,
    pub(super) callee_mode: ContentMode,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn new_has_source_arguments(&self, constructor: NewExpression) -> bool {
        let ast = self.ast;
        let suffix_end = constructor.type_arguments(ast).map_or_else(
            || constructor.callee(ast).span(ast).end,
            |arguments| arguments.span(ast).end,
        );
        constructor.span(ast).end != suffix_end
    }

    pub(super) fn source_constructor(
        &self,
        constructor: NewExpression,
    ) -> Result<SourceConstructor<'ast>, FormatError> {
        let callee = constructor.callee(self.ast);
        let span = constructor.span(self.ast);
        let mut types = constructor
            .type_arguments(self.ast)
            .map(|node| self.prepare_expression_type_arguments(callee, node, AccessKind::Ordinary))
            .transpose()?;
        let arguments = if !self.new_has_source_arguments(constructor) {
            None
        } else {
            let source = if let Some(types) = types.take() {
                self.source_arguments_after_types(
                    constructor.arguments(self.ast),
                    callee,
                    span.end,
                    types,
                )
            } else {
                self.source_arguments(
                    constructor.arguments(self.ast),
                    callee,
                    span.end,
                    AccessKind::Ordinary,
                )
            };
            let mut source = source
                .ok_or_else(|| self.unsupported("constructor opening boundary", constructor))?;
            source.constructor = true;
            Some(source)
        };
        let keyword_gap = Span::new(span.start + 3, callee.span(self.ast).start);
        let callee_mode = if self.has_suppression_in(keyword_gap) {
            ContentMode::Verbatim
        } else if let Some(arguments) = &arguments {
            arguments.callee_head().mode
        } else if let Some(types) = &types {
            types.callee_mode
        } else {
            ContentMode::Formatted
        };
        Ok(SourceConstructor {
            arguments,
            bare_types: types,
            callee_mode,
        })
    }

    pub(super) fn format_new(
        &mut self,
        constructor: NewExpression,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let SourceConstructor {
            arguments,
            bare_types,
            callee_mode,
        } = self.source_constructor(constructor)?;
        if arguments
            .as_ref()
            .is_some_and(|arguments| arguments.call_mode == ContentMode::Verbatim)
        {
            self.format_verbatim_expression(Expr::NewExpression(constructor), context, writer)?;
            return Ok(None);
        }
        let callee = constructor.callee(self.ast);
        let callee_span = callee.span(self.ast);
        let keyword_end = constructor.span(self.ast).start + 3;
        let leading = self
            .comments
            .between(Span::new(keyword_end, callee_span.start))?;
        writer.text("new");
        let next = leading
            .first()
            .map_or(callee_span.start, |comment| comment.span.start);
        self.line_constraint(keyword_end, next)
            .write(writer, FlatSeparator::Space, Writer::space);
        self.comments.claim(leading)?;
        let tail = self.format_expression_with_leading_comments(
            callee,
            NodeHead {
                comments: leading,
                content_start: callee_span.start,
                layout: CommentRunLayout::FlatLeading(callee_span.start),
                gap_end: None,
            },
            ExpressionContext::at(ExpressionPosition::NewCallee)
                .with_tail_owner(TailOwner::ParentOperation)
                .with_member_layout(MemberLayout::Tight)
                .with_content_mode(callee_mode)
                .with_conditional_envelope(context.conditional_envelope.terminal_head()),
            writer,
        )?;
        if let Some(arguments) = arguments {
            self.format_source_arguments(&arguments, tail, writer)
        } else {
            if let Some(types) = bare_types {
                self.format_expression_type_arguments(&types, tail, writer)?;
            } else if let Some(tail) = &tail
                && tail
                    .comments
                    .iter()
                    .any(|comment| self.source_position_starts_line(comment.span.start))
            {
                // The synthesized list has the same opening boundary as a real empty list.
                self.comments.claim(tail.comments)?;
                self.format_empty_argument_prefix(tail.comments, None, tail.source_end, writer)?;
            } else {
                self.format_expression_tail(tail, writer)?;
            }
            writer.text("()");
            Ok(None)
        }
    }

    /// The constructor callee must stay a MemberExpression, including its receiver spine.
    pub(super) fn new_callee_spine_needs_parentheses(
        &self,
        mut data: ExprData,
        mut mode: ContentMode,
    ) -> bool {
        loop {
            let receiver = match data {
                ExprData::CallExpression(_) | ExprData::ImportExpression(_) => return true,
                ExprData::TaggedTemplateExpression(template) => {
                    let Ok((tag, context)) = self.template_tag_head_operand(
                        template,
                        ExpressionContext::at(ExpressionPosition::Nested).with_content_mode(mode),
                    ) else {
                        return true;
                    };
                    mode = context.content_mode;
                    tag
                }
                ExprData::TsNonNullExpression(node) => node.expression(self.ast),
                ExprData::MemberExpression(member) => member.object(self.ast),
                _ => return false,
            };
            data = if mode == ContentMode::Formatted {
                self.expression_data(receiver)
            } else {
                self.ast.expr_data(receiver)
            };
        }
    }
}
