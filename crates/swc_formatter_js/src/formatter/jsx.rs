//! JSX names, attributes and brace containers retain their actual source owners.

mod children;
mod diagnostics;

use std::borrow::Cow;

use swc_next_ecma_ast::{
    CallExpression, Comment, CommentKind, Expr, ExprData, GetSpan, JsxAttribute,
    JsxAttributeItemData, JsxAttributeName, JsxAttributeNameData, JsxAttributeValueData, JsxChild,
    JsxClosingElement, JsxElement, JsxElementName, JsxElementNameData, JsxExpressionContainer,
    JsxExpressionData, JsxFragment, JsxMemberExpression, JsxMemberExpressionObjectData,
    JsxNamespacedName, JsxOpeningElement, NodeId, NodeKindData, Span, StringLiteral, SubRange,
};

use super::Formatter;
use super::expressions::parentheses::ExpressionContent;
use super::expressions::{ExpressionContext, ExpressionPosition, OperandIndent, TailOwner};
use crate::formatter::comments::{CommentBinding, CommentRunLayout, ExpressionTail, NodeHead};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::suppression::ContentMode;
use crate::formatter::types::generics::TypeListKind;
use crate::{
    FormatError, LineEnding, QuoteStyle,
    document::{Fragment, Writer},
};

#[derive(Clone, Copy)]
enum JsxBraceRole {
    Attribute,
    Child,
}

struct JsxBraceEnd {
    position: u32,
    line_comment: bool,
    parent_tail: bool,
}

impl JsxBraceEnd {
    fn write_closing(
        self,
        formatter: &Formatter<'_, '_>,
        gap: Span,
        constraint: LineConstraint,
        hug: bool,
        writer: &mut Writer<'_>,
    ) {
        let constraint = if self.position == gap.start {
            constraint
        } else {
            formatter.jsx_closer_constraint(self.position, gap.end)
        };
        constraint.write(writer, FlatSeparator::Empty, |writer| {
            if self.line_comment {
                writer.hard_line();
            } else if !hug {
                writer.soft_line();
            }
        });
        writer.line_suffix_boundary();
        writer.text("}");
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn write_verbatim_jsx_source(&self, span: Span, writer: &mut Writer<'ast>) {
        let source = self.source(span);
        let ending = self.options.line_ending;
        if jsx_attribute_lines_match(source, ending) {
            writer.literal_text(source);
            return;
        }
        let ast = self.ast;
        let attributes = self.jsx_verbatim_attributes.get_or_init(|| {
            // The flat AST locates attribute values without interpreting quotes in raw source.
            let mut attributes = Vec::new();
            for index in 0..ast.node_count() {
                if let NodeKindData::JsxAttribute(attribute) =
                    ast.kind_data(NodeId::from_usize(index))
                    && let Some(value) = attribute.value(ast)
                    && let JsxAttributeValueData::StringLiteral(literal) =
                        ast.jsx_attribute_value_data(value)
                {
                    let span = literal.span(ast);
                    if !jsx_attribute_lines_match(self.source(span), ending) {
                        attributes.push(span);
                    }
                }
            }
            attributes.sort_unstable_by_key(|span| (span.start, span.end));
            attributes.dedup();
            attributes
        });
        let first = attributes.partition_point(|attribute| attribute.end <= span.start);
        let mut start = span.start;
        for attribute in &attributes[first..] {
            if attribute.start >= span.end {
                break;
            }
            let begin = attribute.start.max(start);
            let end = attribute.end.min(span.end);
            writer.literal_text(self.source(Span::new(start, begin)));
            let text = self.source(Span::new(begin, end));
            let mut offset = 0;
            for (index, byte) in text.bytes().enumerate() {
                if let Some(entity) = jsx_line_entity(char::from(byte)) {
                    writer.text(&text[offset..index]);
                    writer.text(entity);
                    offset = index + 1;
                }
            }
            writer.text(&text[offset..]);
            start = end;
        }
        writer.literal_text(self.source(Span::new(start, span.end)));
    }

    pub(super) fn format_jsx_element(
        &mut self,
        node: JsxElement,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if let Some(templates) = &self.embedded_templates {
            templates.mark_jsx_children(self.ast, node);
        }
        let ast = self.ast;
        let opening = node.opening_element(ast);
        let children = node.children(ast);
        if opening.self_closing(ast) {
            if !children.is_empty() || node.closing_element(ast).is_some() {
                return Err(self.unsupported("self-closing JSX children", node));
            }
            return self.format_jsx_opening(opening, writer);
        }
        let closing = node
            .closing_element(ast)
            .ok_or_else(|| self.unsupported("JSX closing element", node))?;
        if children.is_empty() {
            self.format_jsx_opening(opening, writer)?;
            return self.format_jsx_closing(closing, writer);
        }
        let multiple_opening_attributes = opening.attributes(ast).len() > 1;
        let opening_doc = self.record_jsx_opening(opening, writer)?;
        self.format_jsx_paired_children(
            children,
            (opening.span(ast), closing.span(ast)),
            opening_doc,
            multiple_opening_attributes,
            writer,
            |formatter, writer| formatter.format_jsx_closing(closing, writer),
        )
    }

    fn format_jsx_closing(
        &mut self,
        closing: JsxClosingElement,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let name = closing.name(ast);
        let name_span = name.span(ast);
        let span = closing.span(ast);
        let prefix = Span::new(span.start + 1, name_span.start);
        let (slash, comments) = self
            .source_delimiter(prefix, b'/')
            .ok_or_else(|| FormatError::unsupported("JSX closing slash", None, prefix))?;
        let binding = self.comment_binding(comments, prefix, None);
        if matches!(binding, CommentBinding::Unbound) {
            writer.text("</");
            self.format_jsx_name_head(name, comments, true, writer)?;
        } else {
            writer.text("<");
            self.format_source_token_gap(prefix.start, slash, false, writer)?;
            writer.text("/");
            self.format_source_token_gap(slash + 1, prefix.end, false, writer)?;
            self.format_jsx_name(name, writer)?;
        }
        // A line suffix outside this tag could flush into a subsequent JSX child.
        self.format_source_token_gap(name_span.end, span.end - 1, false, writer)?;
        writer.text(">");
        Ok(())
    }

    /// Print the children of one synthetic MDX root without statement or
    /// expression punctuation. Reject input that closed the wrapper early.
    pub(crate) fn format_mdx_jsx(
        &mut self,
        writer: &mut Writer<'ast>,
        wrapped: bool,
    ) -> Option<()> {
        let ast = self.ast;
        let body = ast.root_program().body(ast);
        let mut statements = body.iter();
        let statement = ast.get_node_in_sub_range(statements.next()?);
        let swc_next_ecma_ast::StmtData::ExpressionStatement(stmt) = ast.stmt_data(statement)
        else {
            return None;
        };
        let expression = stmt.expression(ast);
        if statements.next().is_some() || !ast.root_program().directives(ast).is_empty() {
            return None;
        }
        if !wrapped {
            match ast.expr_data(expression) {
                ExprData::JsxFragment(fragment) => {
                    self.format_jsx_fragment(fragment, writer).ok()?
                }
                ExprData::JsxElement(element) => self.format_jsx_element(element, writer).ok()?,
                _ => return None,
            }
            return self.comments.first().is_none().then_some(());
        }
        let ExprData::JsxFragment(root) = ast.expr_data(expression) else {
            return None;
        };
        if root.span(ast).end as usize != ast.source().len() {
            return None;
        }
        let (doc, layout) = writer
            .record_with_value(|writer| {
                self.format_jsx_children(root.children(ast), false, true, writer)
            })
            .ok()?;
        layout.write(doc, writer);
        self.comments.first().is_none().then_some(())
    }

    pub(super) fn format_jsx_fragment(
        &mut self,
        node: JsxFragment,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let opening = node.opening_fragment(ast).span(ast);
        let closing = node.closing_fragment(ast).span(ast);
        if node.children(ast).is_empty() {
            self.format_jsx_fragment_opening(opening, writer)?;
            return self.format_jsx_fragment_closing(closing, writer);
        }
        let (opening_doc, ()) =
            writer.record_with_value(|writer| self.format_jsx_fragment_opening(opening, writer))?;
        self.format_jsx_paired_children(
            node.children(ast),
            (opening, closing),
            opening_doc,
            false,
            writer,
            |formatter, writer| formatter.format_jsx_fragment_closing(closing, writer),
        )
    }

    fn format_jsx_paired_children(
        &mut self,
        children: SubRange<JsxChild>,
        (opening, closing): (Span, Span),
        opening_doc: Fragment<'ast>,
        multiple_opening_attributes: bool,
        writer: &mut Writer<'ast>,
        write_closing: impl FnOnce(&mut Self, &mut Writer<'ast>) -> Result<(), FormatError>,
    ) -> Result<(), FormatError> {
        let fixed_line =
            self.line_constraint(opening.start, closing.end) == LineConstraint::SameLine;
        let (children_doc, layout) = writer.record_with_value(|writer| {
            self.format_jsx_children(children, fixed_line, false, writer)
        })?;
        let opening_constraint = layout.source.map_or_else(
            || self.line_constraint(opening.end, closing.start),
            |source| self.line_constraint(opening.end, source.start),
        );
        let closing_constraint = layout
            .source
            .map_or(LineConstraint::Unconstrained, |source| {
                self.jsx_closer_constraint(source.end, closing.start)
            });
        if layout.template_only {
            writer.write_fragment(opening_doc);
            opening_constraint.write(writer, FlatSeparator::Empty, |_| {});
            writer.write_fragment(children_doc);
            closing_constraint.write(writer, FlatSeparator::Empty, |_| {});
            return write_closing(self, writer);
        }
        let expand = layout.has_content
            && (multiple_opening_attributes || layout.contains_tag || layout.multiple_expressions);
        // This element already expands around its children when every attribute is flat.
        // This independent break takes precedence over source preferences inside attributes.
        if expand {
            self.note_independent_expansion();
        }
        writer.group_with_id(expand.into(), layout.group, |writer| {
            writer.write_fragment(opening_doc);
            if layout.has_content {
                writer.indent(|writer| {
                    opening_constraint.write(writer, FlatSeparator::Empty, |writer| {
                        layout.leading_line.write(writer);
                    });
                    layout.write(children_doc, writer);
                });
            } else {
                opening_constraint.write(writer, FlatSeparator::Empty, |_| {});
                layout.write(children_doc, writer);
            }
            closing_constraint.write(writer, FlatSeparator::Empty, |writer| {
                if layout.has_content {
                    layout.trailing_line.write(writer);
                }
            });
            write_closing(self, writer)
        })
    }

    fn format_jsx_fragment_opening(
        &mut self,
        opening: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let comments = self.source_comments_in_range(Span::new(opening.start + 1, opening.end - 1));
        writer.text("<");
        self.format_jsx_dangling_comments(comments, true, writer)?;
        writer.text(">");
        Ok(())
    }

    fn format_jsx_fragment_closing(
        &mut self,
        closing: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let prefix = Span::new(closing.start + 1, closing.end - 1);
        let (slash, comments) = self
            .source_delimiter(prefix, b'/')
            .ok_or_else(|| FormatError::unsupported("JSX closing slash", None, prefix))?;
        if !matches!(
            self.comment_binding(comments, prefix, None),
            CommentBinding::Unbound
        ) {
            writer.text("<");
            self.format_source_token_gap(prefix.start, slash, false, writer)?;
            writer.text("/");
            self.format_source_token_gap(slash + 1, prefix.end, false, writer)?;
        } else {
            writer.text("</");
            if !comments.is_empty()
                && !comments
                    .iter()
                    .any(|comment| comment.kind == CommentKind::Line)
            {
                writer.space();
            }
            self.format_jsx_dangling_comments(comments, true, writer)?;
        }
        writer.text(">");
        Ok(())
    }

    /// Dangling JSX packets belong to the real container, not an expression continuation.
    fn format_jsx_dangling_comments(
        &mut self,
        comments: &'ast [Comment],
        indent_blocks: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let has_line = comments
            .iter()
            .any(|comment| comment.kind == CommentKind::Line);
        let comments = self.comments.claim_pending(comments)?;
        let write = |writer: &mut Writer<'ast>| {
            if has_line {
                writer.hard_line();
            }
            self.format_comment_run(comments, CommentRunLayout::Lines, writer)
        };
        if has_line || indent_blocks {
            writer.indent(write)?;
        } else {
            write(writer)?;
        }
        if has_line {
            writer.hard_line();
        }
        Ok(())
    }

    fn format_jsx_opening(
        &mut self,
        node: JsxOpeningElement,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if node.attributes(self.ast).is_empty() {
            if !self.source_has_comment_in_range(node.span(self.ast)) {
                self.format_jsx_opening_content(node, writer)?;
            } else {
                writer.group(false, |writer| {
                    self.format_jsx_opening_content(node, writer)
                })?;
            }
            return Ok(());
        }
        let opening = self.record_jsx_opening(node, writer)?;
        writer.write_fragment(opening);
        Ok(())
    }

    fn record_jsx_opening(
        &mut self,
        node: JsxOpeningElement,
        writer: &mut Writer<'ast>,
    ) -> Result<Fragment<'ast>, FormatError> {
        let (opening, ()) = writer.record_with_value(|writer| {
            writer.group(false, |writer| {
                if self.has_lint_line_directives() {
                    let start = node.span(self.ast).start;
                    self.with_lint_continuation(
                        start + 1,
                        node.name(self.ast).span(self.ast).start,
                        |formatter, _| formatter.format_jsx_opening_content(node, writer),
                    )
                } else {
                    self.format_jsx_opening_content(node, writer)
                }
            })
        })?;
        Ok(opening)
    }

    fn format_jsx_opening_content(
        &mut self,
        node: JsxOpeningElement,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let name = node.name(ast);
        let name_span = name.span(ast);
        let arguments = node.type_arguments(ast).map(|arguments| {
            let prefix = self.prepare_type_list_prefix(
                Span::new(name_span.end, arguments.span(ast).start),
                TypeListKind::Arguments,
            );
            (arguments, prefix)
        });
        let head_end = arguments
            .as_ref()
            .map_or(name_span.end, |(arguments, _)| arguments.span(ast).end);
        let attributes = node.attributes(ast);
        let closing_delimiter = self.jsx_opening_delimiter(node)?;
        let greater_than = closing_delimiter.end - 1;
        let closing = closing_delimiter.start;
        let mut attribute_nodes = attributes.iter().map(|id| {
            let attribute = ast.get_node_in_sub_range(id);
            let data = ast.jsx_attribute_item_data(attribute);
            let string_has_lf = if let JsxAttributeItemData::JsxAttribute(attribute) = data
                && let Some(value) = attribute.value(ast)
                && let JsxAttributeValueData::StringLiteral(literal) =
                    ast.jsx_attribute_value_data(value)
            {
                Some(jsx_attribute_has_lf(ast.get_utf8(literal.raw(ast))))
            } else {
                None
            };
            (attribute, data, string_has_lf)
        });
        let first_attribute = attribute_nodes.next();
        let single_string = attributes.len() == 1
            && first_attribute.is_some_and(|(attribute, _, string_has_lf)| {
                let span = attribute.span(ast);
                string_has_lf == Some(false)
                    && !matches!(
                        self.line_constraint(head_end, span.start),
                        LineConstraint::NewLine(_)
                    )
                    && !self
                        .source_has_comment_in_range(Span::new(node.span(ast).start, span.start))
                    && !self.source_has_comment_in_range(Span::new(span.end, node.span(ast).end))
            });
        let single_attribute_per_line =
            self.options.single_attribute_per_line && attributes.len() > 1;
        let name_prefix = Span::new(node.span(ast).start + 1, name_span.start);
        let name_head = self.source_comments_in_range(name_prefix);
        let name_head_is_formatted = !arguments
            .as_ref()
            .is_some_and(|(_, prefix)| prefix.left_mode == ContentMode::Verbatim);
        let name_head_is_unbound = matches!(
            self.comment_binding(name_head, name_prefix, None),
            CommentBinding::Unbound
        );
        writer.text("<");
        if name_head_is_formatted && name_head_is_unbound {
            self.format_jsx_name_head(name, name_head, false, writer)?;
        } else {
            self.format_source_token_gap(name_prefix.start, name_prefix.end, false, writer)?;
            if name_head_is_formatted {
                self.format_jsx_name(name, writer)?;
            } else {
                self.format_verbatim(name_span, writer)?;
            }
        }
        if let Some((arguments, ref prefix)) = arguments {
            let mode = prefix.right_mode;
            self.format_type_list_prefix(prefix, writer)?;
            self.format_type_arguments(arguments, mode, writer)?;
        }
        let mut end = head_end;
        if attributes.is_empty() {
            let comments = self.source_comments_in_range(Span::new(end, closing));
            let boundary = self.prepare_comment_boundary(comments, end, closing);
            self.format_comment_boundary(&boundary.pending(&self.comments), writer)?;
            if node.self_closing(ast) {
                boundary
                    .line_constraint()
                    .write(writer, FlatSeparator::Space, |writer| {
                        let head_blocks = name_head_is_unbound
                            && !name_head.is_empty()
                            && name_head
                                .iter()
                                .all(|comment| comment.kind == CommentKind::Block);
                        if comments.is_empty() && !head_blocks {
                            writer.space();
                        } else {
                            writer.line();
                        }
                    });
                self.format_jsx_opening_end(closing, greater_than, writer)?;
            } else {
                boundary
                    .line_constraint()
                    .write(writer, FlatSeparator::Empty, |writer| {
                        if !comments.is_empty() || name_head_is_unbound && !name_head.is_empty() {
                            writer.soft_line();
                        }
                    });
                writer.text(">");
            }
            return Ok(());
        }
        let format_attributes = |writer: &mut Writer<'ast>| {
            let mut after_attribute = false;
            for (attribute, data, string_has_lf) in
                first_attribute.into_iter().chain(attribute_nodes)
            {
                let span = attribute.span(ast);
                let all_comments = self.source_comments_in_range(Span::new(end, span.start));
                let blocks = if after_attribute && !all_comments.is_empty() {
                    self.jsx_trailing_block_count(all_comments, end, span.start)
                } else {
                    0
                };
                let trailing = if blocks == 0 && !all_comments.is_empty() {
                    self.prepare_delimited_trailing_run(all_comments, end, span.start, true)
                } else {
                    None
                };
                let trailing_count = trailing.as_ref().map_or(blocks, |trailing| trailing.len());
                let (trailing_comments, comments) = all_comments.split_at(trailing_count);
                let trailing_line = trailing_comments
                    .last()
                    .is_some_and(|comment| comment.kind == CommentKind::Line);
                if let Some(trailing) = trailing {
                    self.claim_prepared_trailing_run(trailing, writer)?;
                } else if !trailing_comments.is_empty() {
                    let boundary =
                        self.prepare_comment_boundary(trailing_comments, end, span.start);
                    self.format_comment_boundary(&boundary.pending(&self.comments), writer)?;
                }
                let separator_start = trailing_comments
                    .last()
                    .map_or(end, |comment| comment.span.end);
                let first = comments
                    .first()
                    .map_or(span.start, |comment| comment.span.start);
                if single_string {
                    writer.space();
                } else if trailing_line {
                    writer.hard_line();
                    if after_attribute && self.next_line_is_empty(separator_start, first) {
                        writer.hard_line();
                    }
                } else {
                    self.line_constraint(separator_start, first).write(
                        writer,
                        FlatSeparator::Space,
                        |writer| {
                            if after_attribute && self.next_line_is_empty(separator_start, first) {
                                writer.hard_line();
                                writer.hard_line();
                            } else if single_attribute_per_line {
                                writer.hard_line();
                            } else {
                                writer.line();
                            }
                        },
                    );
                }
                if string_has_lf == Some(true) {
                    writer.break_parent();
                }
                let mode = self.content_mode(comments);
                let comments = self.comments.claim_pending(comments)?;
                self.format_comment_run(
                    comments,
                    CommentRunLayout::GroupedLeading(span.start),
                    writer,
                )?;
                if mode == ContentMode::Verbatim {
                    self.format_remaining_verbatim(span, writer)?;
                } else {
                    match data {
                        JsxAttributeItemData::JsxAttribute(attribute) => {
                            self.format_jsx_attribute(attribute, writer)?
                        }
                        JsxAttributeItemData::JsxSpreadAttribute(spread) => {
                            self.format_jsx_braced_expression(
                                spread.argument(ast),
                                span,
                                true,
                                JsxBraceRole::Attribute,
                                writer,
                            )?;
                        }
                    }
                }
                end = span.end;
                after_attribute = true;
            }
            let comments = self.source_comments_in_range(Span::new(end, closing));
            let boundary = self.prepare_comment_boundary(comments, end, closing);
            self.format_comment_boundary(&boundary.pending(&self.comments), writer)?;
            Ok::<_, FormatError>(
                self.release_jsx_closer(boundary.end(), boundary.line_constraint()),
            )
        };
        let closing_gap = if single_string {
            format_attributes(writer)
        } else {
            writer.indent(format_attributes)
        }?;
        let closing_flat = if node.self_closing(ast) {
            FlatSeparator::Space
        } else {
            FlatSeparator::Empty
        };
        closing_gap.write(writer, closing_flat, |writer| {
            if single_string {
                if node.self_closing(ast) {
                    writer.space();
                }
            } else if node.self_closing(ast) {
                writer.line();
            } else if !self.options.bracket_same_line {
                writer.soft_line();
            }
        });
        self.format_jsx_opening_end(closing, greater_than, writer)
    }

    fn jsx_opening_delimiter(&self, node: JsxOpeningElement) -> Result<Span, FormatError> {
        let ast = self.ast;
        let end = node.span(ast).end;
        let greater_than = end - 1;
        if !node.self_closing(ast) {
            return Ok(Span::new(greater_than, end));
        }
        if ast.source().as_bytes()[greater_than as usize - 1] == b'/' {
            return Ok(Span::new(greater_than - 1, end));
        }
        let start = node.attributes(ast).last().map_or_else(
            || {
                node.type_arguments(ast)
                    .map_or_else(|| node.name(ast).span(ast).end, |args| args.span(ast).end)
            },
            |id| ast.get_node_in_sub_range(id).span(ast).end,
        );
        let gap = Span::new(start, greater_than);
        let slash = self
            .find_source_token(gap, "/")
            .ok_or_else(|| self.unsupported("JSX self-closing slash", node))?;
        Ok(Span::new(slash, end))
    }

    fn format_jsx_opening_end(
        &mut self,
        closing: u32,
        greater_than: u32,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if closing == greater_than {
            writer.text(">");
        } else if !self.source_has_comment_in_range(Span::new(closing + 1, greater_than)) {
            writer.text("/>");
        } else {
            writer.text("/");
            self.format_source_token_gap(closing + 1, greater_than, false, writer)?;
            writer.text(">");
        }
        Ok(())
    }

    /// Blocks followed by a source line break trail the previous attribute.
    fn jsx_trailing_block_count(&self, comments: &[Comment], start: u32, next: u32) -> usize {
        let mut end = start;
        let mut count = 0;
        for &comment in comments {
            if comment.kind != CommentKind::Block
                || self.source_line_breaks(end, comment.span.start) != 0
                || !self.comment_roles(comment).is_empty()
            {
                break;
            }
            count += 1;
            end = comment.span.end;
        }
        let next = comments
            .get(count)
            .map_or(next, |comment| comment.span.start);
        if count != 0 && self.source_line_breaks(end, next) != 0 {
            count
        } else {
            0
        }
    }

    /// The tag name owns its complete leading packet and any line continuation.
    fn format_jsx_name_head(
        &mut self,
        name: JsxElementName,
        comments: &'ast [Comment],
        closing: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let has_line = comments
            .iter()
            .any(|comment| comment.kind == CommentKind::Line);
        let comments = self.comments.claim_pending(comments)?;
        let mut write = |writer: &mut Writer<'ast>| {
            self.format_comment_run(
                comments,
                CommentRunLayout::GroupedLeading(name.span(self.ast).start),
                writer,
            )?;
            self.format_jsx_name(name, writer)
        };
        if has_line {
            writer.indent(|writer| {
                writer.hard_line();
                write(writer)
            })?;
            if closing {
                writer.hard_line();
            }
        } else {
            if closing && !comments.is_empty() {
                writer.space();
            }
            write(writer)?;
        }
        Ok(())
    }

    fn format_jsx_name(
        &mut self,
        name: JsxElementName,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match self.ast.jsx_element_name_data(name) {
            JsxElementNameData::JsxIdentifier(identifier) => {
                writer.text(self.ast.get_utf8(identifier.name(self.ast)))
            }
            JsxElementNameData::JsxNamespacedName(name) => {
                self.format_jsx_namespace(name, writer)?
            }
            JsxElementNameData::JsxMemberExpression(member) => {
                self.format_jsx_member(member, writer)?
            }
        }
        Ok(())
    }

    fn format_jsx_member(
        &mut self,
        member: JsxMemberExpression,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.with_recursion(member, |formatter| {
            formatter.format_jsx_member_inner(member, writer)
        })
    }

    fn format_jsx_member_inner(
        &mut self,
        member: JsxMemberExpression,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let object = member.object(ast);
        let property = member.property(ast);
        let gap = Span::new(object.span(ast).end, property.span(ast).start);
        let (dot, _) = self
            .source_delimiter(gap, b'.')
            .ok_or_else(|| self.unsupported("JSX member dot", member))?;
        match ast.jsx_member_expression_object_data(object) {
            JsxMemberExpressionObjectData::JsxIdentifier(identifier) => {
                writer.text(ast.get_utf8(identifier.name(ast)))
            }
            JsxMemberExpressionObjectData::JsxMemberExpression(member) => {
                self.format_jsx_member(member, writer)?
            }
        }
        self.format_source_token_gap(gap.start, dot, false, writer)?;
        writer.text(".");
        self.format_source_token_gap(dot + 1, gap.end, false, writer)?;
        writer.text(ast.get_utf8(property.name(ast)));
        Ok(())
    }

    fn format_jsx_namespace(
        &mut self,
        name: JsxNamespacedName,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let namespace = name.namespace(ast);
        let local = name.name(ast);
        let gap = Span::new(namespace.span(ast).end, local.span(ast).start);
        let (colon, _) = self
            .source_delimiter(gap, b':')
            .ok_or_else(|| self.unsupported("JSX namespace colon", name))?;
        writer.text(ast.get_utf8(namespace.name(ast)));
        self.format_source_token_gap(gap.start, colon, false, writer)?;
        writer.text(":");
        self.format_source_token_gap(colon + 1, gap.end, false, writer)?;
        writer.text(ast.get_utf8(local.name(ast)));
        Ok(())
    }

    fn format_jsx_attribute_name(
        &mut self,
        name: JsxAttributeName,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match self.ast.jsx_attribute_name_data(name) {
            JsxAttributeNameData::JsxIdentifier(identifier) => {
                writer.text(self.ast.get_utf8(identifier.name(self.ast)))
            }
            JsxAttributeNameData::JsxNamespacedName(name) => {
                self.format_jsx_namespace(name, writer)?
            }
        }
        Ok(())
    }

    fn format_jsx_attribute(
        &mut self,
        attribute: JsxAttribute,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if let Some(templates) = &self.embedded_templates {
            templates.mark_jsx_attribute(self.ast, attribute);
        }
        let ast = self.ast;
        let name = attribute.name(ast);
        let Some(value) = attribute.value(ast) else {
            return self.format_jsx_attribute_name(name, writer);
        };
        let gap = Span::new(name.span(ast).end, value.span(ast).start);
        let (equals, comments) = self
            .source_delimiter(gap, b'=')
            .ok_or_else(|| self.unsupported("JSX attribute equals", attribute))?;
        let leading = &comments[comments.partition_point(|comment| comment.span.end <= equals)..];
        let mode = self.content_mode(leading);
        self.format_jsx_attribute_name(name, writer)?;
        self.format_source_token_gap(gap.start, equals, false, writer)?;
        writer.text("=");
        let leading = self.comments.claim_pending(leading)?;
        self.format_comment_run(leading, CommentRunLayout::FlatLeading(gap.end), writer)?;
        if mode == ContentMode::Verbatim {
            return self.format_remaining_verbatim(value.span(ast), writer);
        }
        match ast.jsx_attribute_value_data(value) {
            JsxAttributeValueData::StringLiteral(literal) => {
                self.format_jsx_string(literal, writer)?
            }
            JsxAttributeValueData::JsxExpressionContainer(container) => {
                self.format_jsx_container(container, JsxBraceRole::Attribute, writer)?
            }
            JsxAttributeValueData::JsxElement(element) => {
                self.format_jsx_element(element, writer)?
            }
            JsxAttributeValueData::JsxFragment(fragment) => {
                self.format_jsx_fragment(fragment, writer)?
            }
        }
        Ok(())
    }

    fn format_jsx_string(
        &self,
        literal: StringLiteral,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let raw = self.ast.get_utf8(literal.raw(self.ast));
        let quote = raw.as_bytes().first().copied();
        if !matches!(quote, Some(b'\'' | b'"'))
            || raw.len() < 2
            || raw.as_bytes().last().copied() != quote
        {
            return Err(self.unsupported("JSX quoted attribute", literal));
        }
        writer.literal_text(jsx_attribute_string(
            raw,
            &raw[1..raw.len() - 1],
            self.options.jsx_quote_style,
            self.options.line_ending,
        ));
        Ok(())
    }

    fn format_jsx_container(
        &mut self,
        container: JsxExpressionContainer,
        role: JsxBraceRole,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match self.ast.jsx_expression_data(container.expression(self.ast)) {
            JsxExpressionData::Expr(expression) => self.format_jsx_braced_expression(
                expression,
                container.span(self.ast),
                false,
                role,
                writer,
            ),
            JsxExpressionData::JsxEmptyExpression(empty) => {
                let comments = self.source_comments_in_range(empty.span(self.ast));
                if comments.is_empty() {
                    writer.text("{}");
                    return Ok(());
                }
                writer.group(false, |writer| {
                    writer.text("{");
                    self.format_jsx_dangling_comments(comments, false, writer)?;
                    writer.text("}");
                    Ok(())
                })
            }
        }
    }

    fn format_jsx_braced_expression(
        &mut self,
        expression: Expr,
        envelope: Span,
        spread: bool,
        role: JsxBraceRole,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_jsx_braced_expression_prepared(expression, envelope, spread, role, None, writer)
    }

    fn format_jsx_braced_expression_prepared(
        &mut self,
        expression: Expr,
        envelope: Span,
        spread: bool,
        role: JsxBraceRole,
        content: Option<ExpressionContent>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if spread {
            return self.format_jsx_spread_expression(expression, envelope, role, content, writer);
        }
        let ast = self.ast;
        let expression_span = expression.span(ast);
        let opening = envelope.start + 1;
        let closing = envelope.end - 1;
        if expression_span.start < opening || expression_span.end > closing {
            return Err(self.unsupported("JSX expression containment", expression));
        }
        let leading = self.source_comments_in_range(Span::new(opening, expression_span.start));
        let mode = self.jsx_braced_operand_mode(leading, Span::new(expression_span.end, closing));
        let closing_constraint = self.jsx_closer_constraint(expression_span.end, closing);
        let mut content = content;
        let (hug, hug_arrow, callback) = if mode == ContentMode::Formatted {
            let data = content
                .as_ref()
                .map_or_else(|| ast.expr_data(expression), |content| content.data);
            let data = if content.is_none() && matches!(data, ExprData::ParenthesizedExpression(_))
            {
                let prepared = self.expression_content(expression);
                let data = prepared.data;
                content = Some(prepared);
                data
            } else {
                data
            };
            let callback = self.jsx_container_call(data);
            let core_span = content
                .as_ref()
                .map_or(expression_span, |content| content.expression.span(ast));
            let hug = self
                .source_comments_in_range(Span::new(opening, core_span.start))
                .is_empty()
                && self
                    .source_comments_in_range(Span::new(core_span.end, closing))
                    .is_empty()
                && self.jsx_expression_hugs(data, role);
            // A source-constrained closing gap belongs to the container alone.
            let hug_arrow = hug
                && matches!(data, ExprData::ArrowFunctionExpression(_))
                && closing_constraint == LineConstraint::Unconstrained;
            if hug_arrow && content.is_none() {
                content = Some(ExpressionContent::bare(expression, data));
            }
            (hug, hug_arrow, callback)
        } else {
            (false, false, None)
        };
        // Attribute braces own the indent only on this actual non-hug path.
        let operand_indent =
            if matches!(role, JsxBraceRole::Attribute) && mode == ContentMode::Formatted && !hug {
                OperandIndent::Parent
            } else {
                OperandIndent::Expression
            };
        writer.group(false, |writer| {
            writer.text("{");
            let first = leading
                .first()
                .map_or(expression_span.start, |comment| comment.span.start);
            let opening_constraint = self.line_constraint(opening, first);
            let inspect_tail = hug && !self.source_comments_in_range(expression_span).is_empty();
            let leading = self.comments.claim_pending(leading)?;
            let format_content = |writer: &mut Writer<'ast>| {
                let head = NodeHead {
                    comments: leading,
                    content_start: expression_span.start,
                    layout: CommentRunLayout::GroupedLeading(expression_span.start),
                    gap_end: None,
                };
                let context =
                    ExpressionContext::jsx_container(mode, operand_indent, hug_arrow, callback);
                let tail = self.format_jsx_operand(expression, content, head, context, writer)?;
                self.format_jsx_operand_tail(tail, Span::new(expression_span.end, closing), writer)
            };
            let (end, hug) = Self::format_jsx_brace_content(
                opening_constraint,
                hug,
                inspect_tail,
                writer,
                format_content,
            )?;
            end.write_closing(
                self,
                Span::new(expression_span.end, closing),
                closing_constraint,
                hug,
                writer,
            );
            Ok(())
        })
    }

    fn jsx_braced_operand_mode(&self, leading: &[Comment], trailing: Span) -> ContentMode {
        if self.content_mode(leading) == ContentMode::Verbatim
            || self.trailing_content_mode(trailing, true) == ContentMode::Verbatim
        {
            ContentMode::Verbatim
        } else {
            ContentMode::Formatted
        }
    }

    fn format_jsx_spread_expression(
        &mut self,
        expression: Expr,
        envelope: Span,
        role: JsxBraceRole,
        content: Option<ExpressionContent>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let span = expression.span(self.ast);
        let opening = envelope.start + 1;
        let closing = envelope.end - 1;
        let gap = Span::new(opening, span.start);
        let leading = self.source_comments_in_range(gap);
        let marker = self
            .find_token(gap, leading, "...")
            .ok_or_else(|| self.unsupported("JSX spread boundary", expression))?;
        if span.start < marker + 3 || span.end > closing {
            return Err(self.unsupported("JSX spread containment", expression));
        }
        let before_count = leading.partition_point(|comment| comment.span.end <= marker);
        let mode = self.jsx_braced_operand_mode(leading, Span::new(span.end, closing));
        let position = match role {
            JsxBraceRole::Attribute => ExpressionPosition::JsxSpreadAttribute,
            JsxBraceRole::Child => ExpressionPosition::JsxSpreadChild,
        };
        let context = ExpressionContext::at(position)
            .with_content_mode(mode)
            .with_tail_owner(TailOwner::ParentOperation);
        let operand = self.prepare_jsx_spread_operand(
            expression,
            content,
            context,
            envelope,
            leading,
            before_count,
        );
        let body_span = operand.span;
        let leading = operand.leading;
        let (before, after) = leading.split_at(before_count);
        // A bound head moves only with the complete source operand it still targets.
        let (prefix, head, prefix_end) = if operand.move_head_before_spread {
            (leading, &[][..], body_span.start)
        } else {
            (before, after, marker)
        };
        let has_comments = !leading.is_empty()
            || operand.has_inner_comments
            || !self
                .source_comments_in_range(Span::new(body_span.end, closing))
                .is_empty();
        let first = prefix.first().map_or(marker, |comment| comment.span.start);
        let opening_constraint = self.line_constraint(opening, first);
        let closing_constraint = self.jsx_closer_constraint(span.end, closing);
        let hug = !has_comments;
        let inspect_tail = hug && !self.source_comments_in_range(body_span).is_empty();
        writer.group(false, |writer| {
            writer.text("{");
            let format_inner = |writer: &mut Writer<'ast>| {
                let prefix = self.comments.claim_pending(prefix)?;
                self.format_comment_run(
                    prefix,
                    CommentRunLayout::GroupedLeading(prefix_end),
                    writer,
                )?;
                writer.text("...");
                let first = head
                    .first()
                    .map_or(body_span.start, |comment| comment.span.start);
                self.line_constraint(marker + 3, first)
                    .write(writer, FlatSeparator::Empty, |_| {});
                let head = self.comments.claim_pending(head)?;
                let head = NodeHead {
                    comments: head,
                    content_start: body_span.start,
                    layout: CommentRunLayout::GroupedLeading(body_span.start),
                    gap_end: None,
                };
                let tail = operand.write(self, head, writer)?;
                self.format_jsx_operand_tail(tail, Span::new(body_span.end, closing), writer)
            };
            let (end, hug) = Self::format_jsx_brace_content(
                opening_constraint,
                hug,
                inspect_tail,
                writer,
                format_inner,
            )?;
            end.write_closing(
                self,
                Span::new(body_span.end, closing),
                closing_constraint,
                hug,
                writer,
            );
            Ok(())
        })
    }

    fn format_jsx_operand_tail(
        &mut self,
        tail: Option<ExpressionTail<'ast>>,
        gap: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<JsxBraceEnd, FormatError> {
        let parent_tail = tail.as_ref().is_some_and(|tail| !tail.comments.is_empty());
        let tail = self.capture_expression_tail(gap, tail)?;
        let last = tail.as_ref().and_then(|tail| tail.comments.last());
        self.format_expression_tail(tail, writer)?;
        Ok(JsxBraceEnd {
            position: last.map_or(gap.start, |comment| comment.span.end),
            line_comment: last.is_some_and(|comment| comment.kind == CommentKind::Line),
            parent_tail,
        })
    }

    /// Brace layout follows the complete emitted operand, including comments
    /// transferred from a removed source pair. Record only when such a tail
    /// can change an otherwise inline container.
    fn format_jsx_brace_content(
        opening: LineConstraint,
        hug: bool,
        inspect_tail: bool,
        writer: &mut Writer<'ast>,
        format: impl FnOnce(&mut Writer<'ast>) -> Result<JsxBraceEnd, FormatError>,
    ) -> Result<(JsxBraceEnd, bool), FormatError> {
        if inspect_tail {
            let (fragment, end) = writer.record_with_value(format)?;
            let hug = hug && !end.parent_tail;
            let write = |writer: &mut Writer<'ast>| {
                opening.write(writer, FlatSeparator::Empty, |writer| {
                    if !hug {
                        writer.soft_line();
                    }
                });
                writer.write_fragment(fragment);
            };
            if hug {
                write(writer);
            } else {
                writer.indent(write);
            }
            return Ok((end, hug));
        }
        let write = |writer: &mut Writer<'ast>| {
            opening.write(writer, FlatSeparator::Empty, |writer| {
                if !hug {
                    writer.soft_line();
                }
            });
            format(writer)
        };
        let end = if hug {
            write(writer)
        } else {
            writer.indent(write)
        }?;
        Ok((end, hug))
    }

    /// Inline braces let the expression own its continuation indentation.
    /// Binary and conditional expressions inline only as element children.
    fn jsx_expression_hugs(&self, mut data: ExprData, role: JsxBraceRole) -> bool {
        let mut child = matches!(role, JsxBraceRole::Child);
        loop {
            match data {
                ExprData::ObjectExpression(object) => {
                    return !object.properties(self.ast).is_empty()
                        || !self.source_has_comment_in_range(object.span(self.ast));
                }
                ExprData::ArrayExpression(array) => {
                    return !array.elements(self.ast).is_empty()
                        || !self.source_has_comment_in_range(array.span(self.ast));
                }
                ExprData::CallExpression(_)
                | ExprData::Function(_)
                | ExprData::ArrowFunctionExpression(_)
                | ExprData::TemplateLiteral(_)
                | ExprData::TaggedTemplateExpression(_) => return true,
                ExprData::BinaryExpression(_)
                | ExprData::LogicalExpression(_)
                | ExprData::ConditionalExpression(_) => return child,
                ExprData::AwaitExpression(awaited) => {
                    let argument = self.expression_content(awaited.argument(self.ast));
                    let argument_span = argument.expression.span(self.ast);
                    let awaited_span = awaited.span(self.ast);
                    if self.source_has_comment_in_range(Span::new(
                        awaited_span.start + 5,
                        argument_span.start,
                    )) || self
                        .source_has_comment_in_range(Span::new(argument_span.end, awaited_span.end))
                    {
                        return false;
                    }
                    data = argument.data;
                    if matches!(data, ExprData::JsxElement(_) | ExprData::JsxFragment(_)) {
                        return true;
                    }
                    child = false;
                }
                _ => return matches!(self.chain_element_data(data), ExprData::CallExpression(_)),
            }
        }
    }

    fn jsx_container_call(&self, mut data: ExprData) -> Option<CallExpression> {
        while let ExprData::ChainExpression(chain) = data {
            data = self.expression_data(chain.expression(self.ast));
        }
        match data {
            ExprData::CallExpression(call) => Some(call),
            _ => None,
        }
    }
}

/// The lexer keeps JSX attribute entities in its raw value. The emitted LF
/// entity must keep the same opening layout on the next formatting pass.
fn jsx_attribute_has_lf(raw: &str) -> bool {
    raw.contains('\n')
        || raw.split("&#").skip(1).any(|entity| {
            let Some((digits, _)) = entity.split_once(';') else {
                return false;
            };
            let (digits, radix) = digits
                .strip_prefix(['x', 'X'])
                .map_or((digits, 10), |digits| (digits, 16));
            let valid = digits.bytes().all(|byte| {
                if radix == 10 {
                    byte.is_ascii_digit()
                } else {
                    byte.is_ascii_hexdigit()
                }
            });
            valid && u32::from_str_radix(digits, radix) == Ok(10)
        })
}

fn jsx_attribute_string<'text>(
    raw: &'text str,
    interior: &'text str,
    preferred: QuoteStyle,
    line_ending: LineEnding,
) -> Cow<'text, str> {
    let decoded = if interior.contains("&apos;") || interior.contains("&quot;") {
        Cow::Owned(interior.replace("&apos;", "'").replace("&quot;", "\""))
    } else {
        Cow::Borrowed(interior)
    };
    let single = decoded.bytes().filter(|&byte| byte == b'\'').count();
    let double = decoded.bytes().filter(|&byte| byte == b'"').count();
    let quote = match preferred {
        QuoteStyle::Double if double <= single => '"',
        QuoteStyle::Single if single <= double => '\'',
        QuoteStyle::Double => '\'',
        QuoteStyle::Single => '"',
    };
    let encode_lines = !jsx_attribute_lines_match(&decoded, line_ending);
    if !encode_lines
        && matches!(decoded, Cow::Borrowed(_))
        && raw.starts_with(quote)
        && !decoded.contains(quote)
    {
        return Cow::Borrowed(raw);
    }
    let entity = if quote == '"' { "&quot;" } else { "&apos;" };
    let mut output = String::with_capacity(raw.len());
    output.push(quote);
    for character in decoded.chars() {
        match character {
            character if character == quote => output.push_str(entity),
            character if encode_lines && let Some(entity) = jsx_line_entity(character) => {
                output.push_str(entity);
            }
            character => output.push(character),
        }
    }
    output.push(quote);
    Cow::Owned(output)
}

fn jsx_line_entity(character: char) -> Option<&'static str> {
    match character {
        '\r' => Some("&#13;"),
        '\n' => Some("&#10;"),
        _ => None,
    }
}

/// A literal document line uses the selected output EOL. Attribute values are
/// literal JSX data, so incompatible physical newlines need JSX entity spelling.
fn jsx_attribute_lines_match(raw: &str, ending: LineEnding) -> bool {
    let mut bytes = raw.bytes().peekable();
    while let Some(byte) = bytes.next() {
        match byte {
            b'\r' if bytes.peek() == Some(&b'\n') => {
                bytes.next();
                if ending != LineEnding::CrLf {
                    return false;
                }
            }
            b'\r' if ending != LineEnding::Cr => return false,
            b'\n' if ending != LineEnding::Lf => return false,
            _ => {}
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::with_first_statement_in;
    use swc_next_ecma_ast::{Lang, StmtData};

    #[test]
    fn await_brace_layout() {
        let check = |source, hug| {
            with_first_statement_in(source, Lang::Tsx, |formatter, statement| {
                let ast = formatter.ast;
                let StmtData::ExpressionStatement(statement) = ast.stmt_data(statement) else {
                    panic!("expected an expression statement");
                };
                let data = ast.expr_data(statement.expression(ast));
                assert_eq!(
                    formatter.jsx_expression_hugs(data, JsxBraceRole::Attribute),
                    hug
                );
                formatter.comments.claim(ast.comments()).unwrap();
                assert_eq!(
                    formatter.jsx_expression_hugs(data, JsxBraceRole::Attribute),
                    hug
                );
            });
        };
        check("await /* boundary */ read(value);", false);

        check("await read(/* operand */ value);", true);
    }

    fn check_braced_operand(source: &str, operand: &str) {
        check_comment_claims(source, |_, out| assert!(out.contains(operand)));
    }

    fn check_comment_claims(source: &str, check: impl Fn(usize, &str)) {
        with_first_statement_in(source, Lang::Tsx, |formatter, _| {
            let comments = formatter.ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(formatter.ast, formatter.options, formatter.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                let mut writer = Writer::new(formatter.allocator);
                f.format_program(&mut writer).unwrap();
                let out = writer.finish().print(formatter.options.into());
                check(claimed, &out);
                for (i, comment) in comments.iter().enumerate() {
                    assert_eq!(
                        out.matches(formatter.source(comment.span)).count(),
                        usize::from(i >= claimed)
                    );
                }
            }
        });
    }

    #[test]
    fn attribute_comments() {
        check_comment_claims(
            "<Item value /* = */ = /* prettier-ignore */ {make(  a /* argument */ , b  )}/>;",
            |_, out| {
                assert!(out.contains("{make(  a "));
                assert!(out.contains(" , b  )}"));
            },
        );

        check_comment_claims(
            "<Item /* prettier-ignore */ value={make(  a /* argument */ , b  )}/>;",
            |_, out| {
                assert!(out.contains("value={make(  a "));
                assert!(out.contains(" , b  )}"));
            },
        );
    }

    #[test]
    fn tag_delimiters() {
        check_comment_claims("<Item /* . */ /* boundary */ .Child />;", |claimed, out| {
            if claimed < 2 {
                assert!(out.contains("/* boundary */.Child"));
            }
        });

        check_comment_claims("<ns /* : */ /* boundary */ :child />;", |claimed, out| {
            if claimed < 2 {
                assert!(out.contains("/* boundary */:child"));
            }
        });

        check_comment_claims(
            "<Item>< /* / */ /* prettier-ignore */ / Item>;",
            |claimed, out| {
                if claimed == 1 {
                    assert!(out.contains("< /* prettier-ignore *//Item>"));
                }
            },
        );
    }

    #[test]
    fn quoted_attribute_layout() {
        check_comment_claims(
            "<Item /* marker */ value=\"A quoted attribute with a long description that extends well beyond the available width in this tag.\" />;",
            |_, out| assert!(out.contains("\n/>;")),
        );
    }

    #[test]
    fn expression_comments() {
        check_braced_operand(
            "<Item>{/* first */ /* prettier-ignore */ make(  a , b  ) /* last */}</Item>;",
            "make(  a , b  )",
        );

        check_braced_operand(
            "<Item x={/* first */ make(  a , b  ) /* prettier-ignore */}/>;",
            "make(  a , b  )",
        );

        check_braced_operand(
            "<Item>{/* first */ make(  a , b  ) /* last */}</Item>;",
            "make(a, b)",
        );
    }

    #[test]
    fn spread_comments() {
        check_braced_operand(
            "<Item {/* first ... */ ... /* prettier-ignore */ make(  a , b  )}/>;",
            "make(  a , b  )",
        );

        check_braced_operand(
            "<Item>{/* prettier-ignore */ ... make(  a , b  ) /* last */}</Item>;",
            "make(  a , b  )",
        );

        check_braced_operand(
            "<Item {... /* first */ make(  a , b  ) /* last */}/>;",
            "make(a, b)",
        );
    }
}
