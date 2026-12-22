//! Root expression layout and comment ownership for delimited fragments.
use super::*;
use expressions::{ExpressionContext, ExpressionPosition, OperandIndent, StringStatement};
use swc_next_ecma_ast::{Expr, ExprData, ObjectExpression};

#[derive(Clone, Copy)]
pub(super) enum Boundary {
    Ordinary,
    Attribute {
        leading_pipe: bool,
    },
    /// The object at the end of the active property, if any, would
    /// abut the following closing brace in a compact interpolation.
    Interpolation(Option<ObjectExpression>),
}

impl Boundary {
    pub(super) fn requires_parentheses(self, object: ObjectExpression) -> bool {
        matches!(self, Self::Interpolation(Some(last)) if last == object)
    }
}

impl<'ast> Formatter<'ast, '_> {
    pub(crate) fn format_handler(
        &mut self,
        writer: &mut Writer<'ast>,
        expression_quotes: crate::QuoteStyle,
    ) -> Result<(), FormatError> {
        let program = self.ast.root_program();
        let body = program.body(self.ast);
        if body.len() == 1
            && program.directives(self.ast).is_empty()
            && program.hashbang(self.ast).is_none()
            && let Some(node) = body.get_node(self.ast, 0)
            && let StmtData::ExpressionStatement(stmt) = self.ast.stmt_data(node)
        {
            // The attribute supplies both boundaries. The expression still
            // starts a statement, even when we omit its terminator.
            self.options.quote_style = expression_quotes;
            return self
                .write_fragment(
                    writer,
                    stmt.expression(self.ast),
                    crate::ExpressionLayout::Attribute,
                    ExpressionPosition::Statement(StringStatement::Parenthesized),
                )
                .ok_or_else(|| self.unsupported("handler expression", stmt));
        }
        self.format_program(writer)
    }

    pub(super) fn trailing_object(&self, mut expr: Expr) -> Option<ObjectExpression> {
        loop {
            expr = match self.ast.expr_data(expr) {
                ExprData::ObjectExpression(object) => return Some(object),
                ExprData::ParenthesizedExpression(node) => node.expression(self.ast),
                ExprData::BinaryExpression(node) => node.right(self.ast),
                ExprData::LogicalExpression(node) => node.right(self.ast),
                ExprData::UnaryExpression(node) => node.argument(self.ast),
                ExprData::ConditionalExpression(node) => node.alternate(self.ast),
                _ => return None,
            }
        }
    }

    pub(crate) fn format_expression_fragment(
        &mut self,
        writer: &mut Writer<'ast>,
        layout: crate::ExpressionLayout,
    ) -> Option<()> {
        self.write_fragment(
            writer,
            self.ast.root_expression(),
            layout,
            ExpressionPosition::Embedded,
        )
    }

    fn write_fragment(
        &mut self,
        writer: &mut Writer<'ast>,
        expr: Expr,
        layout: crate::ExpressionLayout,
        position: ExpressionPosition,
    ) -> Option<()> {
        use crate::ExpressionLayout;
        use comments::CommentRunLayout;
        use swc_next_ecma_ast::NodeKind;
        let terminated = layout == ExpressionLayout::TerminatedHandler
            && matches!(
                self.ast.expr_data(expr),
                ExprData::IdentifierReference(_) | ExprData::MemberExpression(_)
            );
        let layout = if layout == ExpressionLayout::TerminatedHandler {
            ExpressionLayout::Attribute
        } else {
            layout
        };
        let leading_pipe = layout == ExpressionLayout::PipeAttribute;
        let layout = if leading_pipe {
            ExpressionLayout::Attribute
        } else {
            layout
        };
        self.fragment_boundary = match layout {
            ExpressionLayout::Attribute
            | ExpressionLayout::AttributePart
            | ExpressionLayout::Action => Boundary::Attribute { leading_pipe },
            ExpressionLayout::Interpolation { followed_by_brace }
                if !self.options.bracket_spacing =>
            {
                Boundary::Interpolation(if followed_by_brace {
                    self.trailing_object(expr)
                } else {
                    None
                })
            }
            _ => Boundary::Ordinary,
        };
        if matches!(
            layout,
            ExpressionLayout::Inline
                | ExpressionLayout::AttributePart
                | ExpressionLayout::Interpolation { .. }
        ) {
            let context = ExpressionContext::at(ExpressionPosition::Nested);
            return self
                .format_expression(expr, context, writer)
                .ok()?
                .is_none()
                .then_some(());
        }
        let delimited = layout == ExpressionLayout::Delimited;
        let (mut context, hug) = if delimited {
            self.jsx_child_context(self.ast.expr_data(expr))
        } else {
            (ExpressionContext::at(position), false)
        };
        if layout == ExpressionLayout::Condition
            || layout == ExpressionLayout::Attribute
                && !matches!(self.ast.expr_data(expr),
            ExprData::BinaryExpression(binary) if binary.operator(self.ast) == swc_next_ecma_ast::BinaryOperator::BitwiseOr)
        {
            context = context.with_operand_indent(OperandIndent::Parent);
        }
        // A host may require parentheses around non-effectful actions.
        // This parser result contains just the embedded expression.
        let parens = layout == ExpressionLayout::Action
            && !self.ast.node_kinds().raw.iter().any(|kind| {
                matches!(
                    kind,
                    NodeKind::CallExpression | NodeKind::AssignmentExpression
                )
            });
        let expand = !matches!(position, ExpressionPosition::Statement(_))
            && layout == ExpressionLayout::Attribute
            && !matches!(
                self.ast.expr_data(expr),
                ExprData::ArrayExpression(_)
                    | ExprData::ObjectExpression(_)
                    | ExprData::StringLiteral(_)
                    | ExprData::TemplateLiteral(_)
            );
        let span = expr.span(self.ast);
        let leading = self.comments.claim_between(Span::new(0, span.start)).ok()?;
        let expand = expand || delimited && (!hug || !leading.is_empty());
        writer.group(false, |writer| {
            let mut write = |writer: &mut Writer<'ast>| {
                self.format_comment_run(leading, CommentRunLayout::Leading(span.start), writer)
                    .ok()?;
                if parens {
                    writer.text("(");
                }
                self.format_expression(expr, context, writer)
                    .ok()?
                    .is_none()
                    .then_some(())?;
                if parens {
                    writer.text(")");
                }
                if terminated {
                    writer.text(";");
                }
                let trailing = self
                    .comments
                    .claim_between(Span::new(span.end, self.ast.source().len() as u32))
                    .ok()?;
                if let Some(first) = trailing.first() {
                    if self.ast.source()[span.end as usize..first.span.start as usize]
                        .contains(['\r', '\n'])
                    {
                        writer.hard_line();
                        self.format_comment_run(
                            trailing,
                            CommentRunLayout::OwnLineTrailing,
                            writer,
                        )
                        .ok()?;
                    } else {
                        self.format_inline_trailing_comments(trailing, writer)
                            .ok()?;
                    }
                    if trailing
                        .last()
                        .is_some_and(|c| c.kind == swc_next_ecma_ast::CommentKind::Line)
                    {
                        if delimited && !expand {
                            writer.hard_line();
                        } else {
                            writer.break_parent();
                        }
                    }
                }
                self.comments.first().is_none().then_some(())
            };
            if expand {
                writer.indent(|w| {
                    w.soft_line();
                    write(w)
                })?;
                writer.soft_line();
                Some(())
            } else {
                write(writer)
            }
        })
    }
}
