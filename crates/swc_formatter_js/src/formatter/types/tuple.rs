//! Tuple slots reuse the borrowed item/comma protocol and keep label/type owners separate.

use swc_next_ecma_ast::{
    CommentKind, GetSpan, Span, TsNamedTupleMember, TsOptionalType, TsRestType, TsTupleElementData,
    TsTupleType, TsTypeData,
};

use super::context::{TypeContext, type_without_parentheses};
use super::{
    Formatter, PreparedType, TupleCheck, TupleCheckFit, TupleCheckOpening, TypeBoundaryLayout,
    TypeLayout, TypeOutput,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lists::{DelimitedSequence, SequenceHead, TrailingCommaPolicy};
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::{
    FormatError, TrailingCommas,
    document::{ConditionTarget, GroupId, GroupRequest, Writer, record},
};

enum PreparedTupleElement {
    Type(PreparedType),
    Named(TsNamedTupleMember),
}

/// Measure from the start of a tuple line before its separators need the
/// result. When fitting this empty named group, the printer visits the next
/// group's fallback in break mode. During output that group either prints
/// its empty primary or binds its own ID to break and skips the measurement.
fn write_tuple_check_group<'a>(writer: &mut Writer<'a>, check: GroupId, fit: TupleCheckFit<'a>) {
    let TupleCheckFit::Measure(head) = fit else {
        writer.group_with_id(GroupRequest::Expanded, Some(check), |_| {});
        return;
    };
    writer.group_with_id(GroupRequest::Auto, Some(check), |_| {});
    let empty = record(writer, |_| {});
    let id = writer.next_group_id();
    let fallback = record(writer, |writer| {
        writer.if_break_doc(ConditionTarget::Group(id), empty, head);
    });
    writer.write_group_with_states(GroupRequest::Auto, Some(id), empty, empty, &[fallback]);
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
        let group = writer.begin_group(GroupRequest::Auto, None);
        writer.text("[");
        let elements_result = writer.indent(|writer| {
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
            let Some(first) = elements.next() else {
                self.opening_line_constraint(content)
                    .write_breakable(writer, FlatSeparator::Empty);
                return sequence.finish(self, empty_dangling, writer);
            };
            let first_span = first.span(ast);
            let mut first_content = self.prepare_tuple_element(first);
            let (first_mode, first_line) = sequence
                .verbatim_head(self, first_span.start)
                .as_ref()
                .map_or((ContentMode::Formatted, None), |head| {
                    self.tuple_member_leading(first_span, head, &mut first_content)
                });
            first_line
                .unwrap_or_else(|| self.opening_line_constraint(content))
                .write_breakable(writer, FlatSeparator::Empty);
            writer.write_with_optional_prefix(
                |writer| {
                    let next = elements.peek().map(|element| element.span(ast));
                    let mut item =
                        sequence.prepare_item(self, first_span, next, trailing_comma, writer)?;
                    item.set_leading_mode(first_mode);
                    let first =
                        self.format_tuple_element_body(first_content, item.mode, layout, writer)?;
                    sequence.finish_item(self, item, first.pending, writer)?;
                    let mut checks = Vec::new();
                    while let Some(element) = elements.next() {
                        let element_span = element.span(ast);
                        let mut element_content = self.prepare_tuple_element(element);
                        let (leading_mode, source_line) = sequence
                            .verbatim_head(self, element_span.start)
                            .as_ref()
                            .map_or((ContentMode::Formatted, None), |head| {
                                self.tuple_member_leading(element_span, head, &mut element_content)
                            });
                        let (gap, constraint) = sequence
                            .separator()
                            .expect("a member precedes this separator")
                            .write(self, element_span.start, source_line, writer)?;
                        let next = elements.peek().map(|element| element.span(ast));
                        let mut item = sequence.prepare_item(
                            self,
                            element_span,
                            next,
                            trailing_comma,
                            writer,
                        )?;
                        item.set_leading_mode(leading_mode);
                        let output = if let PreparedTupleElement::Type(node) = &element_content
                            && matches!(
                                node.data,
                                TsTypeData::TsConditionalType(_)
                                    | TsTypeData::TsParenthesizedType(_)
                            )
                            && item.mode == ContentMode::Formatted
                            && source_line.is_none()
                            && let Some(head) = self.tuple_union_check_head(*node)
                            && let Some(opening) = self.tuple_check_opening(constraint, gap, || {
                                writer.name_open_group(&group)
                            }) {
                            self.format_tuple_element_with_check_opening(
                                head,
                                opening,
                                &mut checks,
                                writer,
                            )?
                        } else {
                            self.format_tuple_element_body(
                                element_content,
                                item.mode,
                                layout,
                                writer,
                            )?
                        };
                        sequence.finish_item(self, item, output.pending, writer)?;
                    }
                    let closing = sequence.finish(self, empty_dangling, writer)?;
                    Ok((closing, (!checks.is_empty()).then_some(checks)))
                },
                |writer, checks| {
                    for (id, head) in checks {
                        write_tuple_check_group(writer, id, head);
                    }
                },
            )
        });
        let output = elements_result.map(|closing| {
            closing.write_breakable(writer, FlatSeparator::Empty);
            writer.text("]");
            TypeOutput::closed()
        });
        writer.end_group(group);
        output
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

    /// A released pair contributes its child to both the separator and the
    /// printer. Source-owned frames keep ownership of their own opening.
    fn tuple_union_check_head(&self, mut head: PreparedType) -> Option<PreparedType> {
        while let TsTypeData::TsParenthesizedType(pair) = head.data {
            if head.source_owner == Some(head.node) {
                return None;
            }
            let pair = self.prepare_type_parentheses(
                pair,
                head.source_owner,
                head.source_head,
                TypeContext::Root,
            );
            if pair.retained {
                return None;
            }
            head = pair.child;
        }
        let TsTypeData::TsConditionalType(conditional) = head.data else {
            return None;
        };
        let ast = self.ast;
        matches!(type_without_parentheses(ast.ts_type_data(conditional.check_type(ast)), ast),
            TsTypeData::TsUnionType(union) if union.types(ast).len() > 1)
        .then_some(head)
    }

    fn tuple_check_opening(
        &self,
        constraint: LineConstraint,
        before: Span,
        tuple_group: impl FnOnce() -> GroupId,
    ) -> Option<TupleCheckOpening> {
        if let Some(&comment) = self.source_comments_in_range(before).last() {
            // A leading packet owns its own final gap to the check.
            return (self.comment_roles(comment).is_empty()
                && matches!(
                    self.comment_gap_after_constraint(comment, before.end),
                    LineConstraint::NewLine(_)
                ))
            .then_some(TupleCheckOpening::Line);
        }
        match constraint {
            LineConstraint::NewLine(_) => Some(TupleCheckOpening::Line),
            LineConstraint::Unconstrained => Some(TupleCheckOpening::Group(tuple_group())),
            LineConstraint::SameLine => None,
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

    #[cold]
    fn format_tuple_element_with_check_opening(
        &mut self,
        node: PreparedType,
        opening: TupleCheckOpening,
        checks: &mut Vec<(GroupId, TupleCheckFit<'ast>)>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let previous = self.tuple_check.replace(TupleCheck {
            opening,
            indented: false,
            head: None,
        });
        let element = writer.record_at_current_indent(|writer| {
            self.format_prepared_type_body(
                node,
                TypeContext::Root,
                TypeLayout::TupleCheckOpening,
                writer,
            )
        });
        let check = std::mem::replace(&mut self.tuple_check, previous).expect("scoped tuple check");
        let (element, output) = element?;
        if let Some(head) = check.head
            && let Some(id) = writer.indent_trailing_line_if_break()
        {
            checks.push((id, head));
        }
        writer.write_fragment(element);
        Ok(output)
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
