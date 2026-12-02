//! A declarator's binding, definite-assignment marker, and type annotation share the left side of `=`.

use swc_next_ecma_ast::{
    BindingPatternData, CommentKind, ExprData, GetSpan, Span, TsTypeAnnotation, VariableDeclarator,
};

use super::{PreparedVariableDeclarator, VariableContext, VariableDeclaratorOutput};
use crate::formatter::Formatter;
use crate::formatter::bindings::{
    BindingGroup, BindingInitializerOwner, DefiniteMarker, InitializerGap, InitializerLayout,
};
use crate::formatter::comments::PunctuationDestination;
use crate::formatter::expressions::assignment::{InitializerSource, RhsByLeft, RhsLayout};
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::formatter::types::generics::TypeArgumentOwner;
use crate::{FormatError, document::Writer};

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_typed_variable_declarator(
        &mut self,
        prepared: PreparedVariableDeclarator<'_>,
        annotation: Option<TsTypeAnnotation>,
        context: VariableContext,
        definition_owner: Option<VariableDeclarator>,
        punctuation_destination: PunctuationDestination,
        writer: &mut Writer<'ast>,
    ) -> Result<VariableDeclaratorOutput<'ast>, FormatError> {
        let ast = self.ast;
        let declarator = prepared.node;
        let pattern = declarator.id(ast);
        let pattern_span = pattern.span(ast);
        let definite = declarator
            .definite(ast)
            .then(|| self.variable_definite_marker(declarator, annotation));
        let marker_end = definite
            .as_ref()
            .and_then(|marker| marker.source)
            .map_or(pattern_span.end, |span| span.end);
        let left_end = annotation.map_or(marker_end, |annotation| annotation.span(ast).end);
        let owner = Span::new(pattern_span.start, left_end);
        let Some(right) = declarator.init(ast) else {
            let binding = self.prepare_annotated_binding(
                pattern,
                owner,
                definite,
                annotation,
                TypeArgumentOwner::Ordinary,
                ContentMode::Formatted,
            )?;
            let group = self.nested_binding_group(pattern);
            return self
                .format_annotated_binding(binding, group, false, writer)
                .map(VariableDeclaratorOutput::formatted);
        };
        let gap = Span::new(left_end, right.span(ast).start);
        let Some(equals) = self.initializer_gap(gap) else {
            return Err(self.unsupported("typed variable initializer boundary", declarator));
        };
        let (left_mode, right_mode) = self.typed_initializer_modes(&equals);
        let mut context = self
            .variable_initializer_context(right, context)
            .with_punctuation_destination(punctuation_destination);
        let is_identifier_annotation = annotation.is_some()
            && matches!(
                ast.binding_pattern_data(pattern),
                BindingPatternData::BindingIdentifier(_)
            );
        let annotation_owner = |data| {
            if is_identifier_annotation && matches!(data, ExprData::ArrowFunctionExpression(_)) {
                TypeArgumentOwner::ArrowVariableAnnotation
            } else {
                TypeArgumentOwner::Ordinary
            }
        };
        let mut rhs_by_left = None;
        let (group, mut layout, type_argument_owner) = if left_mode == ContentMode::Verbatim
            || right_mode == ContentMode::Verbatim
        {
            let group = if left_mode == ContentMode::Formatted {
                self.bound_initializer_binding_group(pattern)
            } else {
                BindingGroup::Auto
            };
            let content = (left_mode == ContentMode::Formatted && is_identifier_annotation
                || right_mode == ContentMode::Formatted && definition_owner == Some(declarator))
            .then(|| self.expression_content(right));
            if right_mode == ContentMode::Formatted && definition_owner == Some(declarator) {
                context = context.with_decorated_function_call(
                    content
                        .as_ref()
                        .and_then(|content| self.decorated_function_call_content(content)),
                );
            }
            let type_argument_owner = match content.as_ref() {
                Some(content)
                    if left_mode == ContentMode::Formatted && is_identifier_annotation =>
                {
                    let data = self.source_parentheses_rhs_content(
                        content,
                        context.with_content_mode(right_mode),
                    );
                    annotation_owner(data)
                }
                _ => TypeArgumentOwner::Ordinary,
            };
            (
                group,
                InitializerLayout::Bound { gap, right_mode },
                type_argument_owner,
            )
        } else {
            let content = self.expression_content(right);
            if definition_owner == Some(declarator) {
                context = context
                    .with_decorated_function_call(self.decorated_function_call_content(&content));
            }
            let rhs = self
                .assignment_rhs(right, &content)
                .in_list_item(prepared.item);
            let boundary = self.prepare_initializer_boundary(
                owner,
                &rhs,
                equals.operator,
                InitializerSource::VALUE,
                context,
            )?;
            let data = if is_identifier_annotation {
                self.source_parentheses_rhs_content(
                    &content,
                    context.with_content_mode(boundary.mode),
                )
            } else {
                content.data
            };
            let type_argument_owner = annotation_owner(data);
            let mut rhs_layout = self.ordinary_rhs_layout(&rhs, context, &boundary);
            let (group, keep_inline) = self.binding_initializer_layout(
                pattern,
                BindingInitializerOwner::Variable { annotation },
                content.data,
                &boundary,
            );
            if keep_inline {
                rhs_layout = RhsLayout::NeverBreakAfterOperator;
            } else if type_argument_owner == TypeArgumentOwner::ArrowVariableAnnotation
                && matches!(rhs_layout, RhsLayout::Fluid)
                && boundary.permits_left_layout()
            {
                rhs_by_left = Some(RhsByLeft::InlineWhenBreakable);
            } else if self
                .fixed_left_rhs_layout(data, &boundary, rhs_layout)
                .is_some()
            {
                rhs_by_left = Some(RhsByLeft::InlineWhenFixed);
            }
            (
                group,
                InitializerLayout::Formatted {
                    boundary,
                    rhs_layout,
                },
                type_argument_owner,
            )
        };
        group.with_initializer_group(writer, |writer| {
            layout.write_left(rhs_by_left, writer, |writer| {
                if left_mode == ContentMode::Verbatim {
                    return self.format_remaining_verbatim(owner, writer);
                }
                let binding = self.prepare_annotated_binding(
                    pattern,
                    owner,
                    definite,
                    annotation,
                    type_argument_owner,
                    ContentMode::Formatted,
                )?;
                let tail = self.format_annotated_binding(binding, group, true, writer)?;
                self.format_expression_tail(tail, writer)
            })?;
            self.format_initializer_right_with_raw_end(left_end, right, layout, context, writer)
                .map(VariableDeclaratorOutput::initializer)
        })
    }

    fn typed_initializer_modes(&self, equals: &InitializerGap<'_>) -> (ContentMode, ContentMode) {
        let mut left = ContentMode::Formatted;
        let mut right = ContentMode::Formatted;
        if self.has_suppression && !equals.comments.is_empty() {
            let split = equals
                .comments
                .partition_point(|comment| comment.span.end <= equals.operator.start);
            let (before, after) = equals.comments.split_at(split);
            for (packet, end) in [(before, equals.operator.start), (after, equals.span.end)] {
                for (run, position) in self.suppressed_comment_runs(packet, end) {
                    for &comment in run {
                        if !self.has_suppression_in(comment.span) {
                            continue;
                        }
                        let binds_to_left = match position {
                            SuppressionPosition::Inline => {
                                comment.span.end <= equals.operator.start
                            }
                            SuppressionPosition::EndOfLine => comment.kind == CommentKind::Line,
                            SuppressionPosition::OwnLine => false,
                        };
                        if binds_to_left {
                            left = ContentMode::Verbatim;
                        } else {
                            right = ContentMode::Verbatim;
                        }
                    }
                }
            }
        }
        (left, right)
    }

    fn variable_definite_marker(
        &self,
        declarator: VariableDeclarator,
        annotation: Option<TsTypeAnnotation>,
    ) -> DefiniteMarker {
        if annotation.is_some() {
            return DefiniteMarker {
                source: None,
                movable: false,
            };
        }
        let ast = self.ast;
        let end = declarator
            .init(ast)
            .map_or(declarator.span(ast).end, |right| right.span(ast).start);
        let gap = Span::new(declarator.id(ast).span(ast).end, end);
        let source = self
            .find_source_token(gap, "!")
            .map(|marker| Span::new(marker, marker + 1));
        let prefix = Span::new(gap.start, source.map_or(gap.start, |span| span.start));
        let comments = self.source_comments_in_range(prefix);
        let movable = !comments.is_empty()
            && self
                .comment_binding(comments, prefix, None)
                .allows_relocation(None);
        DefiniteMarker { source, movable }
    }
}

#[cfg(test)]
mod tests {
    use crate::formatter::test_support::{assert_output_after_claims, with_first_statement};

    #[test]
    fn definite_markers() {
        use swc_next_ecma_ast::{DeclData, StmtData};

        with_first_statement("let name /* ! */ /* note */ !;", |formatter, stmt| {
            let ast = formatter.ast;
            let StmtData::Declaration(decl) = ast.stmt_data(stmt) else {
                panic!()
            };
            let DeclData::VariableDeclaration(var) = ast.decl_data(decl) else {
                panic!()
            };
            let binding = ast.get_node_in_sub_range(var.declarators(ast).first().unwrap());
            let original = formatter.variable_definite_marker(binding, None);
            assert!(original.movable);
            formatter.comments.claim(ast.comments()).unwrap();
            let claimed = formatter.variable_definite_marker(binding, None);
            assert_eq!(original.source, claimed.source);
            assert!(claimed.movable);
        });
        assert_output_after_claims("let name /* ! */ /* note */ !;", "name!");
    }

    #[test]
    fn typed_initializer_owners() {
        assert_output_after_claims(
            "const value: N /* inner */ .  Type /* prettier-ignore */ = make();",
            ".  Type",
        );
        assert_output_after_claims(
            "const value: T = /* prettier-ignore */ N  .  make();",
            "N  .  make()",
        );

        let line = "const value: N  .  Type = // prettier-ignore\n(read(  wrong  ));";
        assert_output_after_claims(line, "N  .  Type");
        assert_output_after_claims(line, "read(wrong)");

        let block = "const value: N  .  Type = /* prettier-ignore */\n(read(  wrong  ));";
        assert_output_after_claims(block, "value: N.Type");
        assert_output_after_claims(block, "read(  wrong  )");
    }
}
