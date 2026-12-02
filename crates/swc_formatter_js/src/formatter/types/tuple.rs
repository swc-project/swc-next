//! Tuple slots reuse the borrowed item/comma protocol and keep label/type owners separate.

use swc_next_ecma_ast::{
    CommentKind, GetSpan, Span, TsNamedTupleMember, TsOptionalType, TsRestType, TsTupleElementData,
    TsTupleType, TsTypeData,
};

use super::context::TypeContext;
use super::{
    Formatter, PreparedType, TupleCheckOpening, TypeBoundaryLayout, TypeLayout, TypeOutput,
};
use crate::formatter::comments::CommentRunLayout;
use crate::formatter::diagnostics::{FlatSeparator, LineConstraint};
use crate::formatter::expressions::arguments::{
    ArgumentLayout, DelimitedClose, FollowingItem, Separator,
};
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::{
    FormatError, TrailingCommas,
    document::{GroupId, GroupRequest, Writer},
};

enum PreparedTupleElement {
    Type(PreparedType),
    Named(TsNamedTupleMember),
}

struct TupleElementCheck {
    head: PreparedType,
    opening: TupleCheckOpening,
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
        let closing = if self.diagnostic_range_is_sensitive(content) {
            DelimitedClose::SourceComma(self.terminal_close_boundary(content, || {
                let mut reversed = elements.iter().rev();
                let last = ast.get_node_in_sub_range(reversed.next()?);
                let head = reversed.next().map_or(content.start, |id| {
                    let element: swc_next_ecma_ast::TsTupleElement = ast.get_node_in_sub_range(id);
                    element.span(ast).end
                });
                Some((last.span(ast), head))
            }))
        } else {
            DelimitedClose::Source
        };
        let layout = if elements.len() > 1 {
            TypeLayout::MultipleTupleElement
        } else {
            TypeLayout::CallerIndented
        };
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
            if empty_dangling.is_some() {
                self.opening_line_constraint(content).write(
                    writer,
                    FlatSeparator::Empty,
                    Writer::soft_line,
                );
            }
            let mut elements = elements
                .iter()
                .map(|id| ast.get_node_in_sub_range(id))
                .peekable();
            let mut end = content.start;
            let mut source_end = content.start;
            let mut transition = None;
            let mut separator = Separator::Line;
            let mut following_mode = None;
            let mut terminal_close = None;
            while let Some(element) = elements.next() {
                let element_span = element.span(ast);
                let leading_gap = Span::new(source_end, element_span.start);
                let leading = if self.has_suppression {
                    self.source_comments_in_range(leading_gap)
                } else {
                    &[]
                };
                let mode = following_mode.unwrap_or_else(|| self.content_mode(leading));
                let mut element_content = self.prepare_tuple_element(element);
                if mode == ContentMode::Verbatim
                    && let PreparedTupleElement::Type(node) = &mut element_content
                {
                    self.select_delimited_type_head(node, leading, element_span.start, following_mode.is_none());
                }
                let selected_child = matches!(&element_content,
                    PreparedTupleElement::Type(node) if node.source_owner.is_some_and(|owner| owner != node.node));
                let ignored_union = selected_child && matches!(&element_content,
                    PreparedTupleElement::Type(node) if node.source_owner.is_some_and(|owner| {
                        matches!(ast.ts_type_data(owner), TsTypeData::TsUnionType(_))
                    }));
                let leading_mode = if selected_child { ContentMode::Formatted } else { mode };
                // The source separator has its own line relationship with
                // the next element, even when the previous item ended above it.
                let keep_placement = leading_mode == ContentMode::Verbatim || ignored_union;
                let head_start = if keep_placement && following_mode.is_some() {
                    self.find_comma(leading_gap, leading)
                        .map_or(source_end, |comma| comma + 1)
                } else {
                    source_end
                };
                let head = &leading[leading.partition_point(|comment| comment.span.end <= head_start)..];
                if ignored_union
                    && matches!(self.suppression_position(head, element_span.start), Some(SuppressionPosition::Inline))
                    && let PreparedTupleElement::Type(node) = &mut element_content
                    && let Some(owner) = node.source_owner
                    && matches!(node.data, TsTypeData::TsParenthesizedType(_))
                    && self.source_comments_in_range(Span::new(element_span.start + 1, owner.span(ast).start))
                        .iter().any(|comment| comment.kind == CommentKind::Line)
                {
                    // Exposing the interior line comment can turn the
                    // inline ignore into a trailing marker of the previous item.
                    node.source_head = Some(node.node);
                }
                let head_position = head.first().map_or(element_span.start, |comment| comment.span.start);
                let mut check = None;
                if following_mode.is_some() {
                    let constraint = if keep_placement {
                        self.source_line_constraint(head_start, head_position)
                    } else {
                        let next_start = self
                            .comments
                            .between(Span::new(end, element_span.start))?
                            .first()
                            .map_or(element_span.start, |comment| comment.span.start);
                        self.source_separator_constraint(end, next_start, transition.as_ref())
                    };
                    ArgumentLayout::Lines.separator(separator, constraint, writer);
                    if !keep_placement
                        && let PreparedTupleElement::Type(node) = &element_content
                        && let Some(head) = self.tuple_union_check_head(*node)
                        && let Some(opening) = self.tuple_check_opening(
                            writer.name_open_group(&group),
                            separator,
                            constraint,
                            Span::new(end, element_span.start),
                        )
                    {
                        check = Some(TupleElementCheck { head, opening });
                    }
                } else {
                    let opening = if keep_placement {
                        self.source_line_constraint(content.start, head_position)
                    } else {
                        self.opening_line_constraint(content)
                    };
                    opening.write(writer, FlatSeparator::Empty, Writer::soft_line);
                }
                let following = elements.peek().map_or(FollowingItem::End, |next| {
                    FollowingItem::Node(next.span(ast))
                });
                let mut item = self.prepare_delimited_item(
                    element_span,
                    following,
                    Span::new(end, content.end),
                    self.options.trailing_commas != TrailingCommas::None,
                    transition,
                    writer,
                )?;
                item.set_leading_mode(leading_mode);
                let output =
                    self.format_tuple_element_body(element_content, item.mode, layout, check, writer)?;
                let boundary = self.finish_delimited_item_with_closing(item, output.pending, closing, writer)?;
                end = boundary.end;
                source_end = element_span.end;
                separator = boundary.separator;
                transition = boundary.transition;
                following_mode = Some(boundary.following_mode);
                terminal_close = boundary.terminal_close;
            }
            let dangling = if let Some(comments) = empty_dangling {
                let comments = self.comments.pending_suffix(comments);
                self.comments.claim(comments)?;
                comments
            } else {
                let comments = self.comments.between(Span::new(end, content.end))?;
                self.comments.take(comments.len())
            };
            if dangling
                .iter()
                .any(|comment| comment.kind == CommentKind::Line)
            {
                writer.break_parent();
            }
            if following_mode.is_some()
                && let Some(first) = dangling.first()
            {
                self.comment_gap(end, first.span.start, writer);
            }
            self.format_comment_run(dangling, CommentRunLayout::Lines, writer)?;
            Ok::<_, FormatError>((dangling.last().map_or(end, |comment| comment.span.end), terminal_close))
        });
        let output = elements_result.map(|(end, terminal_close)| {
            terminal_close
                .unwrap_or_else(|| closing.constraint(self, end, content.end))
                .write(writer, FlatSeparator::Empty, Writer::soft_line);
            writer.text("]");
            TypeOutput::closed()
        });
        writer.end_group(group);
        output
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
        let mut check = conditional.check_type(ast);
        loop {
            match ast.ts_type_data(check) {
                TsTypeData::TsParenthesizedType(pair) => check = pair.type_annotation(ast),
                TsTypeData::TsUnionType(union) => {
                    return (union.types(ast).len() > 1).then_some(head);
                }
                _ => return None,
            }
        }
    }

    fn tuple_check_opening(
        &self,
        group: GroupId,
        separator: Separator,
        constraint: LineConstraint,
        before: Span,
    ) -> Option<TupleCheckOpening> {
        if let Some(&comment) = self.source_comments_in_range(before).last() {
            // A leading packet owns its own final gap to the check.
            return (self.comment_semantics(comment).is_ordinary()
                && matches!(
                    self.comment_gap_after_constraint(comment, before.end),
                    LineConstraint::NewLine(_)
                ))
            .then_some(TupleCheckOpening::Line);
        }
        let constraint = match separator {
            Separator::Source(constraint) => constraint,
            Separator::TrailingLine => LineConstraint::NewLine(1),
            _ => constraint,
        };
        match constraint {
            LineConstraint::NewLine(_) => Some(TupleCheckOpening::Line),
            LineConstraint::Unconstrained => Some(TupleCheckOpening::Group(group)),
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
        check: Option<TupleElementCheck>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        match element {
            PreparedTupleElement::Type(mut node) => {
                if mode == ContentMode::Verbatim {
                    node.source_owner = Some(node.node);
                } else if let Some(TupleElementCheck { head, opening }) = check {
                    return self.format_tuple_element_with_check_opening(head, opening, writer);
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
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let previous = self.tuple_check_opening.replace(opening);
        let output = self.format_prepared_type_body(
            node,
            TypeContext::Root,
            TypeLayout::TupleCheckOpening,
            writer,
        );
        self.tuple_check_opening = previous;
        output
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
    use crate::formatter::with_first_expression;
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
