//! Variable declarations and their real keyword, binding and initializer owners.

use crate::formatter::comments::CommentRoles;
use std::ops::ControlFlow;

use swc_next_ecma_ast::{
    BindingPatternData, Expr, GetSpan, Span, VariableDeclaration, VariableDeclarator, VariableKind,
};

use super::Formatter;
use super::bindings::{
    BindingGroup, BindingInitializerOwner, InitializerLayout, InitializerLeft, PreparedInitializer,
};
use super::comments::{CommentBinding, ExpressionTail};
use super::diagnostics::FlatSeparator;
use super::expressions::arguments::{ArgumentLayout, FollowingItem, PreparedItem, Separator};
use super::expressions::assignment::{DeferredOperatorTail, OperatorTailDestination};
use super::expressions::{
    ExpressionContext, ExpressionOutput, ExpressionPosition, ForInitializerGrammar, TailBoundary,
};
use super::statements::{DeclarationKeyword, StatementSourceTail};
use super::suppression::ContentMode;
use crate::{FormatError, document::Writer};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum VariableContext {
    Statement(TailBoundary),
    ForInitializer,
    ForIn,
    Iteration,
}

pub(super) struct VariableDeclarationOutput<'ast> {
    pub(super) end: u32,
    pub(super) tail: Option<ExpressionTail<'ast>>,
    pub(super) source_tail: Option<(Span, StatementSourceTail)>,
    pub(super) operator_tail: Option<&'ast DeferredOperatorTail<'ast>>,
}

pub(super) struct VariableDeclaratorOutput<'ast> {
    tail: Option<ExpressionTail<'ast>>,
    source_tail: Option<StatementSourceTail>,
    operator_tail: Option<&'ast DeferredOperatorTail<'ast>>,
}

pub(super) struct PreparedVariableDeclarator<'item> {
    pub(super) node: VariableDeclarator,
    kind: VariableKind,
    pub(super) item: &'item PreparedItem,
}

impl<'ast> VariableDeclaratorOutput<'ast> {
    pub(super) fn formatted(tail: Option<ExpressionTail<'ast>>) -> Self {
        Self {
            tail,
            source_tail: None,
            operator_tail: None,
        }
    }

    pub(super) fn initializer(output: ExpressionOutput<'ast>) -> Self {
        Self {
            tail: output.pending,
            source_tail: StatementSourceTail::expression(&output.right_edge),
            operator_tail: output.operator_tail,
        }
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn variable_initializer_context(
        &self,
        expression: Expr,
        context: VariableContext,
    ) -> ExpressionContext<'ast> {
        let context = match context {
            VariableContext::ForInitializer => {
                self.for_initializer_context(expression, ForInitializerGrammar::Assignment)
            }
            VariableContext::ForIn => ExpressionContext::at(ExpressionPosition::ForInInitializer),
            VariableContext::Statement(boundary) => {
                ExpressionContext::variable_initializer().with_tail_boundary(boundary)
            }
            VariableContext::Iteration => ExpressionContext::variable_initializer(),
        };
        context.with_variable_initializer_owner()
    }

    pub(super) fn format_variable_declaration(
        &mut self,
        declaration: VariableDeclaration,
        keyword: Option<DeclarationKeyword>,
        tail_boundary: TailBoundary,
        operator_tail_destination: OperatorTailDestination,
        writer: &mut Writer<'ast>,
    ) -> Result<VariableDeclarationOutput<'ast>, FormatError> {
        self.format_variable_declaration_parts(
            declaration,
            VariableContext::Statement(tail_boundary),
            keyword,
            operator_tail_destination,
            writer,
        )
    }

    pub(super) fn format_variable_declaration_parts(
        &mut self,
        declaration: VariableDeclaration,
        context: VariableContext,
        keyword: Option<DeclarationKeyword>,
        operator_tail_destination: OperatorTailDestination,
        writer: &mut Writer<'ast>,
    ) -> Result<VariableDeclarationOutput<'ast>, FormatError> {
        let ast = self.ast;
        if declaration.declare(ast) && keyword.is_none() {
            return Err(self.unsupported("ambient variable declaration", declaration));
        }
        let mut nodes = declaration.declarators(ast);
        let Some(first) = nodes.first().map(|id| ast.get_node_in_sub_range(id)) else {
            return Err(self.unsupported("empty variable declaration", declaration));
        };
        let remaining = nodes.split_off(1);
        let (end, has_value) = remaining.iter().fold(
            (first.span(ast).end, first.init(ast).is_some()),
            |(_, has_value), id| {
                let declarator = ast.get_node_in_sub_range(id);
                (
                    declarator.span(ast).end,
                    has_value || declarator.init(ast).is_some(),
                )
            },
        );
        let mut declarators = std::iter::once(first)
            .chain(remaining.iter().map(|id| ast.get_node_in_sub_range(id)))
            .peekable();
        let start = keyword.map_or(declaration.span(ast).start, |keyword| keyword.span.start);
        let kind = declaration.kind(ast);
        // The actual declarator resolves this proof using its prepared RHS.
        let definition_owner =
            (kind == VariableKind::Const && remaining.is_empty()).then_some(first);
        let trivia_start = if kind == VariableKind::AwaitUsing {
            let gap = Span::new(start + 5, first.span(ast).start);
            let comments = self.source_comments_in_range(gap);
            let using = self
                .find_token(gap, comments, "using")
                .ok_or_else(|| self.unsupported("await using keyword boundary", declaration))?;
            let binding = self.comment_run_binding(comments.iter().copied(), |comment| {
                let roles = self.comment_roles(comment);
                if roles.intersects(CommentRoles::DIAGNOSTIC | CommentRoles::FILE_DIRECTIVE) {
                    CommentBinding::SourceBound
                } else if roles.contains(CommentRoles::SUPPRESSION) {
                    CommentBinding::BoundTo(first.span(ast))
                } else {
                    // Neither keyword trivia nor a binding head supplies a cast
                    // or optimizer expression target.
                    CommentBinding::Unbound
                }
            });
            if !self.diagnostic_range_is_sensitive(gap)
                && binding.allows_relocation(Some(first.span(ast)))
            {
                writer.text(kind.as_str());
                // The first declarator owns both keyword-adjacent packets.
                // Keep their actual source start, not the printed prefix width.
                gap.start
            } else {
                writer.text("await");
                self.format_source_token_gap(start + 5, using, true, writer)?;
                writer.text("using");
                using + 5
            }
        } else {
            writer.text(kind.as_str());
            start + kind.as_str().len() as u32
        };
        let trivia_start = keyword.map_or(trivia_start, DeclarationKeyword::name_prefix_start);
        let comments = self
            .comments
            .in_range(Span::new(trivia_start, first.span(ast).start));
        let first_start = comments
            .first()
            .map_or(first.span(ast).start, |comment| comment.span.start);
        let indent_first = !remaining.is_empty() || !comments.is_empty();
        self.line_constraint(trivia_start, first_start).write(
            writer,
            FlatSeparator::Space,
            Writer::space,
        );
        writer.group(false, |writer| {
            let mut previous_end = trivia_start;
            let mut transition = None;
            let mut separator = Separator::Line;
            let mut following_mode = None;
            let mut first_item = true;
            while let Some(declarator) = declarators.next() {
                let span = declarator.span(ast);
                let following = declarators.peek().map_or(FollowingItem::End, |node| {
                    FollowingItem::Node(node.span(ast))
                });
                let context = match (context, following) {
                    (VariableContext::Statement(_), FollowingItem::Node(_)) => {
                        VariableContext::Statement(TailBoundary::Adjacent)
                    }
                    _ => context,
                };
                let mut write = |writer: &mut Writer<'ast>| {
                    if !first_item {
                        let next = self
                            .comments
                            .in_range(Span::new(previous_end, span.start))
                            .first()
                            .map_or(span.start, |comment| comment.span.start);
                        if matches!(context, VariableContext::Statement(_))
                            && has_value
                            && !matches!(separator, Separator::Source(_))
                        {
                            self.source_separator_constraint(
                                previous_end,
                                next,
                                transition.as_ref(),
                            )
                            .write(
                                writer,
                                FlatSeparator::Space,
                                Writer::hard_line,
                            );
                        } else {
                            ArgumentLayout::Lines.separator(
                                separator,
                                self.source_separator_constraint(
                                    previous_end,
                                    next,
                                    transition.as_ref(),
                                ),
                                writer,
                            );
                        }
                    }
                    let mut item = self.prepare_delimited_item(
                        span,
                        following,
                        Span::new(previous_end, end),
                        false,
                        transition,
                        writer,
                    )?;
                    if let Some(mode) = following_mode {
                        item.set_leading_mode(mode);
                    }
                    if keyword.is_some_and(|keyword| keyword.suppresses_variable(declarator)) {
                        item.set_leading_mode(ContentMode::Verbatim);
                    }
                    let output = self.format_variable_declarator(
                        PreparedVariableDeclarator {
                            node: declarator,
                            kind,
                            item: &item,
                        },
                        context,
                        definition_owner,
                        if matches!(following, FollowingItem::End) {
                            operator_tail_destination
                        } else {
                            OperatorTailDestination::Local
                        },
                        writer,
                    )?;
                    if matches!(following, FollowingItem::End) {
                        Ok(ControlFlow::Break(output))
                    } else {
                        self.finish_declarator_item(item, output.tail, writer)
                            .map(ControlFlow::Continue)
                    }
                };
                let boundary = if !first_item || indent_first {
                    writer.indent(write)?
                } else {
                    write(writer)?
                };
                let boundary = match boundary {
                    ControlFlow::Break(output) => {
                        return Ok(VariableDeclarationOutput {
                            end,
                            tail: output.tail,
                            source_tail: output.source_tail.map(|tail| (span, tail)),
                            operator_tail: output.operator_tail,
                        });
                    }
                    ControlFlow::Continue(boundary) => boundary,
                };
                previous_end = boundary.end;
                separator = boundary.separator;
                transition = boundary.transition;
                following_mode = Some(boundary.following_mode);
                first_item = false;
            }
            Ok(VariableDeclarationOutput {
                end,
                tail: None,
                source_tail: None,
                operator_tail: None,
            })
        })
    }

    fn format_variable_declarator(
        &mut self,
        prepared: PreparedVariableDeclarator<'_>,
        context: VariableContext,
        definition_owner: Option<VariableDeclarator>,
        operator_tail_destination: OperatorTailDestination,
        writer: &mut Writer<'ast>,
    ) -> Result<VariableDeclaratorOutput<'ast>, FormatError> {
        let PreparedVariableDeclarator {
            node: declarator,
            kind,
            item,
        } = prepared;
        let ast = self.ast;
        if item.mode == ContentMode::Verbatim {
            let span = declarator.span(ast);
            self.format_remaining_verbatim(span, writer)?;
            return Ok(VariableDeclaratorOutput {
                tail: None,
                source_tail: Some(StatementSourceTail::Declarator(declarator)),
                operator_tail: None,
            });
        }
        let annotation = declarator.type_annotation(ast);
        if annotation.is_some() || declarator.definite(ast) {
            return self.format_typed_variable_declarator(
                prepared,
                annotation,
                context,
                definition_owner,
                operator_tail_destination,
                writer,
            );
        }
        let left = declarator.id(ast);
        let Some(right) = declarator.init(ast) else {
            if kind == VariableKind::Using
                && matches!(context, VariableContext::Iteration)
                && let BindingPatternData::BindingIdentifier(identifier) =
                    ast.binding_pattern_data(left)
                && ast.get_utf8(identifier.name(ast)) == "of"
            {
                // An unescaped `using of` starts an expression-based for-of head.
                writer.text(r"o\u{66}");
                return Ok(VariableDeclaratorOutput::formatted(None));
            }
            return self
                .format_declaration_binding(left, ContentMode::Formatted, writer)
                .map(VariableDeclaratorOutput::formatted);
        };
        let left_end = left.span(ast).end;
        let right_start = right.span(ast).start;
        let gap = Span::new(left_end, right_start);
        let Some(equals) = self.declarator_initializer(gap) else {
            return Err(self.unsupported("variable initializer boundary", declarator));
        };
        let content = self.expression_content(right);
        let decorated_function = if definition_owner == Some(declarator) {
            self.decorated_function_call_content(&content)
        } else {
            None
        };
        let initializer_context = self
            .variable_initializer_context(right, context)
            .with_operator_tail_destination(operator_tail_destination)
            .with_decorated_function_call(decorated_function);
        let rhs = self.assignment_rhs(right, &content).in_list_item(item);
        let left_mode = equals.left_mode;
        let boundary = self.prepare_initializer_boundary(
            left.span(ast),
            &rhs,
            equals.operator,
            equals.source,
            initializer_context,
        )?;
        let mut rhs_layout = self.ordinary_rhs_layout(&rhs, initializer_context, &boundary);
        if left_mode == ContentMode::Formatted
            && let Some(fixed_layout) =
                self.fixed_left_rhs_layout(content.data, &boundary, rhs_layout)
            && matches!(
                ast.binding_pattern_data(left),
                BindingPatternData::BindingIdentifier(_)
            )
        {
            rhs_layout = fixed_layout;
        }
        let (group, rhs_layout) = if left_mode == ContentMode::Formatted {
            self.binding_initializer_layout(
                left,
                BindingInitializerOwner::Variable { annotation: None },
                content.data,
                &boundary,
                rhs_layout,
            )
        } else {
            (BindingGroup::Auto, rhs_layout)
        };
        self.format_initializer_with_raw_end(
            PreparedInitializer {
                left: InitializerLeft::Binding {
                    pattern: left,
                    group,
                },
                right,
                layout: InitializerLayout::Formatted {
                    boundary,
                    rhs_layout,
                },
                left_mode,
                context: initializer_context,
            },
            writer,
        )
        .map(VariableDeclaratorOutput::initializer)
    }

    pub(super) fn untyped_initializer_operand(
        &self,
        declarator: VariableDeclarator,
        value: Expr,
        item_mode: ContentMode,
    ) -> Option<(Expr, ContentMode)> {
        let ast = self.ast;
        if item_mode == ContentMode::Verbatim
            || self.source_content_mode(declarator.span(ast)) == ContentMode::Formatted
        {
            return Some((value, item_mode));
        }
        let left = declarator.id(ast).span(ast);
        let equals = self.declarator_initializer(Span::new(left.end, value.span(ast).start))?;
        let content = self.expression_content(value);
        let rhs = self.assignment_rhs(value, &content);
        let context = self.variable_initializer_context(
            value,
            VariableContext::Statement(TailBoundary::Adjacent),
        );
        let boundary = self
            .prepare_initializer_boundary(left, &rhs, equals.operator, equals.source, context)
            .ok()?;
        let context = boundary.with_head_gap(context.with_content_mode(boundary.mode));
        // A released source pair can expose a copied operand even when the
        // initializer boundary itself uses ordinary formatting.
        let copied_operand = value
            .as_parenthesized_expression(ast)
            .and_then(|pair| self.source_parentheses_head_operand(pair, context))
            .filter(|(_, mode)| *mode == ContentMode::Verbatim);
        Some(copied_operand.unwrap_or((value, boundary.mode)))
    }
}

#[cfg(test)]
mod tests {
    use crate::formatter::assert_output_after_claims;

    #[test]
    fn released_initializer_directives() {
        let source = "const value = (\n/* prettier-ignore */\nread( /* inner */  key  )\n);";
        assert_output_after_claims(source, "  key  )");

        let inline = "const value = (/* prettier-ignore */ read(  key  ));";
        assert_output_after_claims(inline, "read(  key  )");

        let retained = "const value = (\n/* prettier-ignore */\nleft,  right\n);";
        assert_output_after_claims(retained, "left,  right");
    }

    #[test]
    fn initializer_head_placement() {
        use super::{ContentMode, Span, TailBoundary, VariableContext};
        use crate::formatter::with_statement_claims;
        use swc_next_ecma_ast::{DeclData, GetSpan, StmtData};

        let source = "const value = /* prettier-ignore */ (// note\nread(  key  ));";
        with_statement_claims(source, |formatter, stmt| {
            let ast = formatter.ast;
            let StmtData::Declaration(declaration) = ast.stmt_data(stmt) else {
                panic!()
            };
            let DeclData::VariableDeclaration(declaration) = ast.decl_data(declaration) else {
                panic!()
            };
            let node = ast.get_node_in_sub_range(declaration.declarators(ast).first().unwrap());
            let left = node.id(ast).span(ast);
            let right = node.init(ast).unwrap();
            let content = formatter.expression_content(right);
            let rhs = formatter.assignment_rhs(right, &content);
            let equals = formatter
                .declarator_initializer(Span::new(left.end, right.span(ast).start))
                .unwrap();
            let context = formatter.variable_initializer_context(
                right,
                VariableContext::Statement(TailBoundary::Adjacent),
            );
            let boundary = formatter
                .prepare_initializer_boundary(left, &rhs, equals.operator, equals.source, context)
                .unwrap();
            assert!(boundary.mode == ContentMode::Verbatim);
            assert!(boundary.rhs_requires_line());
        });
        assert_output_after_claims(source, "read(  key  )");
    }

    #[test]
    fn protected_declarators() {
        assert_output_after_claims(
            "declare /* prettier-ignore */ const name: N /* inner */ .  Type;",
            ".  Type",
        );
        assert_output_after_claims(
            "const /* prettier-ignore */ name = N /* inner */ .  value;",
            ".  value",
        );
        assert_output_after_claims(
            "await /* using */ /* prettier-ignore */ using resource = N /* inner */ .  open();",
            ".  open",
        );
    }
}
