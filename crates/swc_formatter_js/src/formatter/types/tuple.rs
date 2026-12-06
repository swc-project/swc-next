//! Tuple slots reuse the borrowed item/comma protocol and keep label/type owners separate.

mod opening;

use opening::TupleMemberLine;
use swc_next_ecma_ast::{
    CommentKind, GetSpan, Span, TsNamedTupleMember, TsOptionalType, TsRestType, TsTupleElementData,
    TsTupleType, TsTypeData,
};

use super::context::TypeContext;
use super::{Formatter, PreparedType, TypeBoundaryLayout, TypeLayout, TypeOutput};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lists::{DelimitedSequence, SequenceHead, TrailingCommaPolicy};
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::{
    FormatError, TrailingCommas,
    document::{GroupRequest, Writer},
};
pub(super) use opening::TupleUnionOpening;

enum PreparedTupleElement {
    Type(PreparedType),
    Named(TsNamedTupleMember),
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_tuple_type_body(
        &mut self,
        node: TsTupleType,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let content = Span::new(span.start + 1, span.end - 1);
        let elements = node.element_types(ast);
        let layout = if elements.len() > 1 {
            TypeLayout::MultipleTupleElement
        } else {
            TypeLayout::CallerIndented
        };
        let trailing_comma =
            TrailingCommaPolicy::optional(self.options.trailing_commas != TrailingCommas::None);
        let empty_dangling = if elements.is_empty() {
            let comments = self.source_comments_in_range(content);
            if comments.is_empty() {
                writer.text("[]");
                return Ok(TypeOutput::closed());
            }
            if self.content_mode(comments) == ContentMode::Verbatim {
                self.format_verbatim_with_comments(span, comments, writer)?;
                return Ok(TypeOutput::closed());
            }
            Some(comments)
        } else {
            None
        };
        let tuple = writer.begin_group(GroupRequest::Auto, None);
        let result = (|| {
            writer.text("[");
            let closing = writer.indent(|writer| {
                if empty_dangling.is_some() {
                    self.opening_line_constraint(content)
                        .write_breakable(writer, FlatSeparator::Empty);
                }
                let mut sequence = DelimitedSequence::new(self, content, || {
                    let mut elements = elements.iter().rev();
                    let last = ast.get_node_in_sub_range(elements.next()?).span(ast);
                    let head = elements.next().map_or(content.start, |id| {
                        ast.get_node_in_sub_range(id).span(ast).end
                    });
                    Some((last, head))
                });
                let mut elements = elements
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id))
                    .peekable();
                while let Some(element) = elements.next() {
                    let span = element.span(ast);
                    let mut member = self.prepare_tuple_element(element);
                    let (mode, source_line) = sequence
                        .verbatim_head(self, span.start)
                        .as_ref()
                        .map_or((ContentMode::Formatted, None), |head| {
                            self.tuple_member_leading(span, head, &mut member)
                        });
                    let next = elements.peek().map(|element| element.span(ast));
                    let (item, comments) =
                        sequence.prepare_item(self, span, next, trailing_comma, mode);
                    let mut opening = self.tuple_member_opening(&member, &item)?;
                    let shared = opening.as_mut().and_then(|(line, check)| {
                        check.tuple_check_union().map(|union| (*line, union))
                    });
                    let blank = match (sequence.separator(), shared.as_ref()) {
                        (Some(separator), Some((TupleMemberLine::BeforeLine(start), _))) => {
                            separator.write_before_member_line(
                                self,
                                span.start,
                                *start,
                                source_line,
                                writer,
                            )?
                        }
                        (Some(separator), _) => {
                            separator.write(self, span.start, source_line, writer)?;
                            false
                        }
                        (None, _) => {
                            source_line
                                .unwrap_or_else(|| self.opening_line_constraint(content))
                                .write_breakable(writer, FlatSeparator::Empty);
                            false
                        }
                    };
                    if let Some((line, union)) = shared {
                        if let Some(prefix) = self.prepare_tuple_union_opening(
                            &item, comments, line, blank, &tuple, writer,
                        )? {
                            union.set_tuple_opening(self.allocator.alloc(prefix));
                        }
                    } else {
                        self.write_delimited_item_comments(&item, comments, writer)?;
                    }
                    let output = if let Some((_, conditional)) = opening {
                        let _scope = self.recursion_scope(conditional.node())?;
                        let print = |writer: &mut Writer<'ast>| {
                            self.format_prepared_conditional_type_body(
                                *conditional,
                                TypeContext::Root,
                                layout,
                                writer,
                            )
                        };
                        if blank {
                            opening::write_after_tuple_blank(writer, &tuple, print)?
                        } else {
                            print(writer)?
                        }
                    } else {
                        self.format_tuple_element_body(member, item.mode, layout, writer)?
                    };
                    sequence.finish_item(self, item, output.pending, writer)?;
                }
                sequence.finish(self, empty_dangling, writer)
            })?;
            closing.write_breakable(writer, FlatSeparator::Empty);
            writer.text("]");
            Ok(TypeOutput::closed())
        })();
        writer.end_group(tuple);
        result
    }

    #[cold]
    fn tuple_member_leading(
        &self,
        element_span: Span,
        leading: &SequenceHead<'ast>,
        element: &mut PreparedTupleElement,
    ) -> (ContentMode, Option<LineConstraint>) {
        let ast = self.ast;
        let selected_child = match element {
            PreparedTupleElement::Type(node) => {
                self.select_delimited_type_head(node, leading);
                node.source_owner.filter(|&owner| owner != node.node)
            }
            PreparedTupleElement::Named(_) => None,
        };
        let mode = if selected_child.is_none() {
            ContentMode::Verbatim
        } else {
            ContentMode::Formatted
        };
        let ignored_union = selected_child
            .filter(|&owner| matches!(ast.ts_type_data(owner), TsTypeData::TsUnionType(_)));
        if mode == ContentMode::Formatted && ignored_union.is_none() {
            return (mode, None);
        }
        let (head_start, head) = leading.after_separator();
        if let Some(owner) = ignored_union
            && matches!(
                self.suppression_position(head, element_span.start),
                Some(SuppressionPosition::Inline)
            )
            && let PreparedTupleElement::Type(node) = element
            && matches!(node.data, TsTypeData::TsParenthesizedType(_))
            && self
                .source_comments_in_range(Span::new(element_span.start + 1, owner.span(ast).start))
                .iter()
                .any(|comment| comment.kind == CommentKind::Line)
        {
            // Exposing the interior line comment can turn the inline ignore
            // into a trailing marker of the previous item.
            node.source_head = Some(node.node);
        }
        let head_position = head
            .first()
            .map_or(element_span.start, |comment| comment.span.start);
        (
            mode,
            Some(self.source_line_constraint(head_start, head_position)),
        )
    }

    pub(super) fn format_optional_type_body(
        &mut self,
        node: TsOptionalType,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let ast = self.ast;
        let child = node.type_annotation(ast);
        let gap = Span::new(child.span(ast).end, node.span(ast).end - 1);
        let mode = self.source_content_mode(gap);
        let child = self.prepare_type(child, mode);
        let output = self.format_prepared_type_body(
            child,
            TypeContext::JsDocPostfixOperand,
            TypeLayout::Root,
            writer,
        )?;
        self.format_expression_tail(output.pending, writer)?;
        if mode == ContentMode::Verbatim {
            self.format_verbatim(gap, writer)?;
        } else {
            self.format_source_token_gap(gap.start, gap.end, false, writer)?;
        }
        writer.text("?");
        Ok(TypeOutput::closed())
    }

    pub(super) fn format_rest_type_body(
        &mut self,
        node: TsRestType,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let ast = self.ast;
        let child = node.type_annotation(ast);
        let gap = Span::new(node.span(ast).start + 3, child.span(ast).start);
        let prefix = self.prepare_type_prefix(gap);
        let mut child = self.prepare_tuple_element(child);
        if let PreparedTupleElement::Type(node) = &mut child {
            prefix.select_operand(self, node);
        }
        writer.text("...");
        match child {
            PreparedTupleElement::Type(node) => self.format_prepared_type_after_prefix_body(
                node,
                prefix,
                TypeContext::RestOperand,
                TypeLayout::CallerIndented,
                writer,
            ),
            PreparedTupleElement::Named(node) => {
                let mode = prefix.mode();
                self.format_type_prefix(prefix, FlatSeparator::Empty, writer)?;
                self.format_named_tuple_member_body(node, mode, writer)
            }
        }
    }

    fn prepare_tuple_element(
        &self,
        element: swc_next_ecma_ast::TsTupleElement,
    ) -> PreparedTupleElement {
        match self.ast.ts_tuple_element_data(element) {
            TsTupleElementData::TsType(node) => {
                PreparedTupleElement::Type(self.prepare_type(node, ContentMode::Formatted))
            }
            TsTupleElementData::TsNamedTupleMember(node) => PreparedTupleElement::Named(node),
        }
    }

    fn format_tuple_element_body(
        &mut self,
        element: PreparedTupleElement,
        mode: ContentMode,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        match element {
            PreparedTupleElement::Type(mut node) => {
                if mode == ContentMode::Verbatim {
                    node.source_owner = Some(node.node);
                }
                self.format_prepared_type_body(node, TypeContext::Root, layout, writer)
            }
            PreparedTupleElement::Named(node) => {
                self.format_named_tuple_member_body(node, mode, writer)
            }
        }
    }

    fn format_named_tuple_member_body(
        &mut self,
        node: TsNamedTupleMember,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let ast = self.ast;
        if mode == ContentMode::Verbatim {
            let span = node.span(ast);
            self.format_verbatim_with_comments(span, self.source_comments_in_range(span), writer)?;
            return Ok(TypeOutput::closed());
        }
        let label = node.label(ast);
        let annotation = node.element_type(ast);
        let mut type_node = self.prepare_type(annotation, ContentMode::Formatted);
        let gap = Span::new(label.span(ast).end, annotation.span(ast).start);
        let comments = self.source_comments_in_range(gap);
        let Some(colon) = self.find_token(gap, comments, ":") else {
            return Err(self.unsupported("named tuple colon", node));
        };
        let split = comments.partition_point(|comment| comment.span.end <= colon);
        let (before, after) = comments.split_at(split);
        let mut label_mode = ContentMode::Formatted;
        if self.has_suppression && self.content_mode(comments) == ContentMode::Verbatim {
            let attachment = self.type_attachment_head(type_node.node);
            for (_, position) in self.suppressed_comment_runs(before, colon) {
                if matches!(position, SuppressionPosition::OwnLine) {
                    self.select_type_head_with_attachment(&mut type_node, &attachment, position);
                } else {
                    label_mode = ContentMode::Verbatim;
                }
            }
            for (_, position) in self.suppressed_comment_runs(after, gap.end) {
                if matches!(position, SuppressionPosition::EndOfLine) {
                    label_mode = ContentMode::Verbatim;
                } else {
                    self.select_type_head_with_attachment(&mut type_node, &attachment, position);
                }
            }
            self.finalize_type_head(&mut type_node, &attachment, comments);
        }
        let source = label_mode == ContentMode::Verbatim
            || type_node.source_owner.is_some()
            || node.optional(ast)
                && (!comments.is_empty() || self.diagnostic_range_is_sensitive(gap));
        let layout = if source {
            TypeBoundaryLayout::Source(gap)
        } else {
            TypeBoundaryLayout::Formatted {
                before: self.prepare_comment_boundary(before, gap.start, colon),
                after: self.prepare_comment_boundary(after, colon + 1, gap.end),
            }
        };
        if label_mode == ContentMode::Verbatim {
            self.format_verbatim(label.span(ast), writer)?;
        } else {
            writer.text(ast.get_utf8(label.name(ast)));
        }
        match layout {
            TypeBoundaryLayout::Source(gap) => {
                self.format_verbatim_with_comments(gap, comments, writer)?;
                self.format_prepared_type_body(
                    type_node,
                    TypeContext::Root,
                    TypeLayout::CallerIndented,
                    writer,
                )
            }
            TypeBoundaryLayout::Formatted { before, after } => {
                if node.optional(ast) {
                    writer.text("?");
                }
                self.format_type_comment_gap(
                    &before.pending(&self.comments),
                    FlatSeparator::Empty,
                    writer,
                )?;
                writer.text(":");
                self.format_prepared_type_after_comments_body(
                    type_node,
                    TypeContext::Root,
                    &after.pending(&self.comments),
                    TypeLayout::Root,
                    writer,
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::with_first_expression;
    use swc_next_ecma_ast::{ExprData, TsTypeData};

    fn check_tuple(source: &str, protected: &str) {
        with_first_expression(source, |formatter, expression| {
            let ast = formatter.ast;
            let ExprData::TsAsExpression(cast) = ast.expr_data(expression) else {
                panic!("expected an as expression");
            };
            let TsTypeData::TsTupleType(tuple) = ast.ts_type_data(cast.type_annotation(ast)) else {
                panic!("expected a tuple");
            };
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                let mut writer = Writer::new(f.allocator);
                f.format_tuple_type_body(tuple, &mut writer).unwrap();
                let printed = writer.finish().print(f.options.into());
                assert!(printed.contains(protected), "{printed}");
                assert!(f.comments.first().is_none());
                for (index, comment) in comments.iter().enumerate() {
                    assert_eq!(
                        printed.matches(f.source(comment.span)).count(),
                        usize::from(index >= claimed)
                    );
                }
            }
        });
    }

    #[test]
    fn tuple_slot_comments() {
        check_tuple("value as [/* prettier-ignore */ N . T, U];", "N . T");

        check_tuple("value as [A, /* prettier-ignore */ N . T];", "N . T");

        check_tuple("value as [  /* prettier-ignore */    ];", "    ]");
    }

    #[test]
    fn named_tuple_comments() {
        check_tuple("value as [arg?: /* prettier-ignore */ N . T];", "N . T");

        check_tuple(
            "value as [\\u0061rg /* prettier-ignore */ : Value];",
            "\\u0061rg",
        );

        check_tuple("value as [arg /* fake : */ : /* next */ Value];", "Value");
    }
}
