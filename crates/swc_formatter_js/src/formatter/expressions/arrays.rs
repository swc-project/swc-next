//! Array slots, comment boundaries, and grouped delimiter layout.

use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrayExpression, CommentKind, Expr, ExprData, GetSpan, Span,
    UnaryOperator,
};

use super::parentheses::{NumericContentView, PreparedExpressionPlan, ResolvedExpressionHead};
use super::{ExpressionContext, ExpressionPosition, ExpressionRightEdge, Formatter};
use crate::formatter::array_slots::{ArrayItem, ArrayListLayout, array_slots};
use crate::formatter::comments::{
    ArrayCommentOwner, CommentBinding, CommentRunLayout, ExpressionTail, NodeHead,
};
use crate::formatter::diagnostics::TerminalCloseBoundary;
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lint_lines::RuntimeListLint;
use crate::formatter::lists::{
    FollowingItem, ItemBoundary, ItemOpening, ListLayout, PreparedItem, TrailingCommaPolicy,
};
use crate::formatter::suppression::ContentMode;
use crate::{
    FormatError, TrailingCommas,
    document::{BodyOpening, ConditionTarget, Fragment, GroupId, Writer},
};

#[derive(Clone, Copy)]
pub(super) enum ArrayLayout {
    Normal,
    InlineTemplateSlot,
}

#[derive(Clone, Copy)]
pub(super) enum ArrayArgumentArity {
    Single,
    Multiple,
}

enum SourceArray<'ast> {
    Verbatim(Span),
    Empty,
    Formatted(PreparedArray<'ast>),
}

struct PreparedArray<'ast> {
    array: ArrayExpression,
    content: Span,
    expand: bool,
    closing: TerminalCloseBoundary,
    layout: ListLayout,
    numeric_comments: Option<ArrayCommentOwner<'ast>>,
}

struct NumericArrayFacts {
    fill_first: Option<Argument>,
    reference: Option<ReferenceNumericBounds>,
}

struct ReferenceNumericBounds {
    first: Expr,
    last: Expr,
}

#[derive(Clone, Copy)]
pub(super) struct RecordedArray<'ast> {
    pub(super) normal: Fragment<'ast>,
    pub(super) forced: Option<Fragment<'ast>>,
}

pub(super) enum RecordedArrayArgument<'ast> {
    Ordinary(Fragment<'ast>),
    Selected(RecordedArray<'ast>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArrayChildKind {
    Array,
    Object,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_array(
        &mut self,
        array: ArrayExpression,
        opening: BodyOpening,
        layout: ArrayLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let source = self.source_array(array, false, layout)?;
        self.format_source_array(source, opening, writer)
    }

    fn source_array(
        &mut self,
        array: ArrayExpression,
        qualify: bool,
        parent: ArrayLayout,
    ) -> Result<SourceArray<'ast>, FormatError> {
        let elements = array.elements(self.ast);
        let span = array.span(self.ast);
        let content = Span::new(span.start + 1, span.end - 1);
        if self.has_suppression
            && elements
                .iter()
                .all(|id| self.ast.get_node_in_sub_range(id).is_none())
            && self.source_content_mode(content) == ContentMode::Verbatim
        {
            return Ok(SourceArray::Verbatim(span));
        }
        if elements.is_empty() && self.comments.between(content)?.is_empty() {
            return Ok(SourceArray::Empty);
        }
        let expand = self.array_should_expand(array);
        let numeric = if qualify {
            self.numeric_array_facts(array)
        } else {
            NumericArrayFacts {
                fill_first: self.numeric_array_first(array),
                reference: None,
            }
        };
        let (layout, numeric_comments) = match numeric.fill_first {
            Some(first) => {
                // Keep this old fallible query even if qualification demotes later.
                let comments = self.comments.between(content)?;
                let first_end = first.span(self.ast).end;
                let fill_line = self.array_has_inline_line_comments(comments, first_end);
                let layout = if fill_line || matches!(parent, ArrayLayout::InlineTemplateSlot) {
                    ListLayout::Lines
                } else {
                    ListLayout::Fill
                };
                (
                    layout,
                    numeric.reference.map(|bounds| {
                        ArrayCommentOwner::new(
                            comments,
                            bounds.first.span(self.ast).end,
                            bounds.last.span(self.ast).start,
                        )
                    }),
                )
            }
            None => {
                // A reference-only number behind source protection must not add between.
                let comments = numeric.reference.map(|bounds| {
                    ArrayCommentOwner::new(
                        self.comments.in_range(content),
                        bounds.first.span(self.ast).end,
                        bounds.last.span(self.ast).start,
                    )
                });
                (ListLayout::Lines, comments)
            }
        };
        let closing = self.terminal_close_boundary(content, || {
            let mut elements = elements.iter().rev();
            let last: Option<Argument> = self.ast.get_node_in_sub_range(elements.next()?);
            let last = last?;
            let head_start = elements
                .find_map(|id| {
                    let argument: Option<Argument> = self.ast.get_node_in_sub_range(id);
                    argument.map(|argument| argument.span(self.ast).end)
                })
                .unwrap_or(content.start);
            Some((self.terminal_argument_content_span(last), head_start))
        });
        Ok(SourceArray::Formatted(PreparedArray {
            array,
            content,
            expand,
            closing,
            layout,
            numeric_comments,
        }))
    }

    fn format_source_array(
        &mut self,
        source: SourceArray<'ast>,
        opening: BodyOpening,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match source {
            SourceArray::Verbatim(span) => self.format_verbatim(span, writer),
            SourceArray::Empty => {
                writer.text("[]");
                Ok(())
            }
            SourceArray::Formatted(source) => {
                let group = self.array_trailing_comma_group(source.layout, writer);
                opening.group(writer, source.expand.into(), group, |writer| {
                    self.format_array_contents(source, group, writer)
                        .map(|_| ())
                })
            }
        }
    }

    pub(super) fn record_array(
        &mut self,
        array: ArrayExpression,
        arity: ArrayArgumentArity,
        writer: &mut Writer<'ast>,
    ) -> Result<RecordedArrayArgument<'ast>, FormatError> {
        let qualify = matches!(arity, ArrayArgumentArity::Multiple);
        let source = self.source_array(array, qualify, ArrayLayout::Normal)?;
        let source = match source {
            SourceArray::Formatted(source) => source,
            source => {
                let (value, ()) = writer.record_with_value(|writer| {
                    self.format_source_array(source, BodyOpening::Plain, writer)
                })?;
                return Ok(RecordedArrayArgument::Ordinary(value));
            }
        };
        let expand = source.expand;
        let group = self.array_trailing_comma_group(source.layout, writer);
        let (content, concise) =
            writer.record_with_value(|writer| self.format_array_contents(source, group, writer))?;
        let (normal, ()) = writer.record_with_value(|writer| {
            writer.group_with_id(expand.into(), group, |writer| {
                writer.write_fragment(content)
            });
            Ok::<_, FormatError>(())
        })?;
        if concise {
            return Ok(RecordedArrayArgument::Ordinary(normal));
        }
        let forced = if normal.preferred_breaks() {
            None
        } else {
            let (forced, ()) = writer.record_with_value(|writer| {
                writer.group_with_id(true.into(), group, |writer| writer.write_fragment(content));
                Ok::<_, FormatError>(())
            })?;
            Some(forced)
        };
        Ok(RecordedArrayArgument::Selected(RecordedArray {
            normal,
            forced,
        }))
    }

    fn format_array_contents(
        &mut self,
        source: PreparedArray<'ast>,
        group: Option<GroupId>,
        writer: &mut Writer<'ast>,
    ) -> Result<bool, FormatError> {
        let ast = self.ast;
        let items = source
            .array
            .elements(ast)
            .iter()
            .map(|id| ast.get_node_in_sub_range(id));
        self.with_comparison_list(items, source.content.end, |formatter| {
            formatter.format_array_contents_body(source, group, writer)
        })
    }

    fn format_array_contents_body(
        &mut self,
        mut source: PreparedArray<'ast>,
        group: Option<GroupId>,
        writer: &mut Writer<'ast>,
    ) -> Result<bool, FormatError> {
        let first = source.array.elements(self.ast).iter().find_map(|id| {
            let argument: Option<Argument> = self.ast.get_node_in_sub_range(id);
            argument
        });
        let lint = first.map_or_else(Default::default, |_| {
            self.runtime_list_lint(source.array.span(self.ast), source.content)
        });
        let opening = first
            .filter(|_| lint.owns_marker)
            .and_then(|argument| {
                self.lint_list_opening_constraint(Span::new(
                    source.content.start,
                    argument.span(self.ast).start,
                ))
            })
            .unwrap_or_else(|| self.opening_line_constraint(source.content));
        let mut numeric_comments = source.numeric_comments.take();
        writer.text("[");
        let closing = writer.indent(|writer| {
            opening.write_breakable(writer, FlatSeparator::Empty);
            match source.layout {
                ListLayout::Lines => {
                    self.format_array_items(&source, group, lint, numeric_comments.as_mut(), writer)
                }
                ListLayout::Fill => writer.fill(|writer| {
                    self.format_array_items(&source, group, lint, numeric_comments.as_mut(), writer)
                }),
            }
        })?;
        closing.write_breakable(writer, FlatSeparator::Empty);
        writer.text("]");
        if let Some(owner) = numeric_comments.as_mut() {
            owner.finish_source(self, source.content.end);
        }
        Ok(numeric_comments
            .as_ref()
            .is_some_and(ArrayCommentOwner::is_concise))
    }

    fn array_trailing_comma_group(
        &self,
        layout: ListLayout,
        writer: &mut Writer<'ast>,
    ) -> Option<GroupId> {
        // Fill entries choose their own modes; the comma still belongs to the array.
        (matches!(layout, ListLayout::Fill) && self.options.trailing_commas != TrailingCommas::None)
            .then(|| writer.next_group_id())
    }

    /// Selected Multiple qualification reduces two decisions in one element pass.
    fn numeric_array_facts(&self, array: ArrayExpression) -> NumericArrayFacts {
        let mut elements = array
            .elements(self.ast)
            .iter()
            .map(|id| self.ast.get_node_in_sub_range(id));
        let Some(Some(first)) = elements.next() else {
            return NumericArrayFacts {
                fill_first: None,
                reference: None,
            };
        };
        let mut fill = true;
        let mut reference = true;
        let mut reference_bounds = None;
        for argument in std::iter::once(Some(first)).chain(elements) {
            let Some(argument) = argument else {
                return NumericArrayFacts {
                    fill_first: None,
                    reference: None,
                };
            };
            let ArgumentData::Expr(expression) = self.ast.argument_data(argument) else {
                return NumericArrayFacts {
                    fill_first: None,
                    reference: None,
                };
            };
            let view = match (fill, reference) {
                (true, true) => NumericContentView::Both,
                (true, false) => NumericContentView::Source,
                (false, true) => NumericContentView::Reference,
                (false, false) => {
                    return NumericArrayFacts {
                        fill_first: None,
                        reference: None,
                    };
                }
            };
            let content = self.numeric_argument_content(expression, view);
            let source_numeric = matches!(content.source, Some(ExprData::NumericLiteral(_)));
            let reference_root = content.reference;
            let reference_numeric = reference_root
                .as_ref()
                .is_some_and(|root| matches!(root.data, ExprData::NumericLiteral(_)));
            let source_unary = match content.source {
                Some(ExprData::UnaryExpression(unary)) => Some(unary),
                _ => None,
            };
            let reference_unary = reference_root.as_ref().and_then(|root| match root.data {
                ExprData::UnaryExpression(unary) => Some(unary),
                _ => None,
            });
            let mut signed_source = false;
            let mut signed_reference = false;
            let signed = match (source_unary, reference_unary) {
                (Some(unary), Some(_)) => Some((unary, NumericContentView::Both)),
                (Some(unary), None) => Some((unary, NumericContentView::Source)),
                (None, Some(unary)) => Some((unary, NumericContentView::Reference)),
                (None, None) => None,
            };
            if let Some((unary, view)) = signed
                && matches!(
                    unary.operator(self.ast),
                    UnaryOperator::Positive | UnaryOperator::Negate
                )
            {
                let actual_operand = unary.argument(self.ast);
                let operand = self.numeric_argument_content(actual_operand, view);
                let source_operand = matches!(operand.source, Some(ExprData::NumericLiteral(_)));
                let reference_operand = operand
                    .reference
                    .as_ref()
                    .is_some_and(|root| matches!(root.data, ExprData::NumericLiteral(_)));
                if source_operand || reference_operand {
                    // Under the numeric reference proof, actual_operand's source
                    // envelope has exactly one normalized Numeric child. Both the
                    // operator-to-child gap and its trailing envelope attach to
                    // that child; comments outside this unary span do not.
                    let no_comments = !self.source_has_comment_in_range(unary.span(self.ast));
                    signed_source = source_unary.is_some() && source_operand && no_comments;
                    signed_reference =
                        reference_unary.is_some() && reference_operand && no_comments;
                }
            }
            fill &= source_numeric || signed_source;
            reference &= reference_numeric || signed_reference;
            if reference && let Some(root) = reference_root {
                reference_bounds = Some(match reference_bounds {
                    Some(ReferenceNumericBounds { first, .. }) => ReferenceNumericBounds {
                        first,
                        last: root.expression,
                    },
                    None => ReferenceNumericBounds {
                        first: root.expression,
                        last: root.expression,
                    },
                });
            }
            if !fill && !reference {
                return NumericArrayFacts {
                    fill_first: None,
                    reference: None,
                };
            }
        }
        NumericArrayFacts {
            fill_first: fill.then_some(first),
            reference: if reference { reference_bounds } else { None },
        }
    }

    fn array_should_expand(&self, array: ArrayExpression) -> bool {
        let elements = array.elements(self.ast);
        if elements.len() < 2 {
            return false;
        }
        let mut kinds = elements.iter().map(|id| {
            let argument = self.ast.get_node_in_sub_range(id)?;
            let ArgumentData::Expr(expression) = self.ast.argument_data(argument) else {
                return None;
            };
            match self.expression_data(expression) {
                ExprData::ArrayExpression(child) if child.elements(self.ast).len() > 1 => {
                    Some(ArrayChildKind::Array)
                }
                ExprData::ObjectExpression(child) if child.properties(self.ast).len() > 1 => {
                    Some(ArrayChildKind::Object)
                }
                _ => None,
            }
        });
        let Some(Some(kind)) = kinds.next() else {
            return false;
        };
        kinds.all(|next| next == Some(kind))
    }

    fn numeric_array_first(&self, array: ArrayExpression) -> Option<Argument> {
        let mut elements = array
            .elements(self.ast)
            .iter()
            .map(|id| self.ast.get_node_in_sub_range(id));
        let first = elements.next().flatten()?;
        for argument in std::iter::once(Some(first)).chain(elements) {
            let argument = argument?;
            let ArgumentData::Expr(expression) = self.ast.argument_data(argument) else {
                return None;
            };
            let data = self.expression_data(expression);
            let numeric = match data {
                ExprData::NumericLiteral(_) => true,
                ExprData::UnaryExpression(unary)
                    if matches!(
                        unary.operator(self.ast),
                        UnaryOperator::Positive | UnaryOperator::Negate
                    ) =>
                {
                    let argument = self.expression_data(unary.argument(self.ast));
                    matches!(argument, ExprData::NumericLiteral(_))
                        && !self.source_has_comment_in_range(unary.span(self.ast))
                }
                _ => false,
            };
            if !numeric {
                return None;
            }
        }
        Some(first)
    }

    fn format_array_slot_item(
        &mut self,
        slot: ArrayItem<Argument>,
        closing: TerminalCloseBoundary,
        trailing_comma: TrailingCommaPolicy,
        lint: RuntimeListLint,
        mut array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        let closing = matches!(slot.following, FollowingItem::End).then_some(closing);
        let mut item = self.prepare_delimited_item_with_comments(
            slot.span,
            slot.following,
            slot.remaining,
            trailing_comma,
            ItemOpening {
                head: CommentRunLayout::Source,
                array_comments: array_comments.as_deref_mut(),
                separator_transition: slot.transition,
                protect_lint_lines: lint.protect_items,
                layout: slot.layout,
            },
            writer,
        )?;
        item.set_leading_mode(slot.mode);
        if lint.protect_items {
            self.protect_runtime_item(&mut item);
        }
        if lint.protect_items {
            return self.format_runtime_array_item(
                slot.value,
                item,
                closing,
                array_comments,
                writer,
            );
        }
        let tail = self.format_array_item_expression(
            slot.value,
            &item,
            array_comments.as_deref_mut(),
            writer,
        )?;
        self.finish_delimited_item_with_boundary(item, tail, array_comments, None, closing, writer)
    }

    #[inline]
    fn format_array_item_expression(
        &mut self,
        argument: Argument,
        item: &PreparedItem,
        array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let write = |writer: &mut Writer<'ast>| {
            self.format_argument_with_array_comments(argument, item.mode, array_comments, writer)
        };
        item.write_array_element(writer, write)
    }

    #[cold]
    fn format_runtime_array_item(
        &mut self,
        argument: Argument,
        item: PreparedItem,
        closing: Option<TerminalCloseBoundary>,
        mut array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        let (tail, planned) = if let Some(line) = self.runtime_terminal_line(&item)
            && let ArgumentData::Expr(expression) = self.ast.argument_data(argument)
            && let Some(unary) = self.prepare_lint_unary_operand(expression, line)
        {
            let plan = PreparedExpressionPlan::LintUnary(&unary);
            let span = expression.span(self.ast);
            let write = |writer: &mut Writer<'ast>| {
                self.format_expression_leading_with_plan(
                    expression,
                    None,
                    ResolvedExpressionHead {
                        head: NodeHead {
                            comments: &[],
                            content_start: span.start,
                            layout: CommentRunLayout::Leading(span.start),
                            gap_end: None,
                        },
                        binding: CommentBinding::Unbound,
                    },
                    ExpressionContext::at(ExpressionPosition::Nested)
                        .with_arrow_layout(super::arrows::ArrowLayout::Argument),
                    array_comments.as_deref_mut(),
                    &plan,
                    writer,
                )
            };
            let output = item.write_array_element(writer, write)?;
            if let Some(owner) = array_comments.as_deref_mut() {
                let end = output
                    .pending
                    .as_ref()
                    .map_or(span.end, |tail| tail.source_end);
                owner.finish_source(self, end);
            }
            let placement = match output.right_edge {
                ExpressionRightEdge::CoveredClosing(end) => {
                    self.runtime_terminal_packet(&item, end, line)
                }
                _ => None,
            };
            (output.pending, placement)
        } else {
            (
                self.format_array_item_expression(
                    argument,
                    &item,
                    array_comments.as_deref_mut(),
                    writer,
                )?,
                None,
            )
        };
        self.finish_covered_array_item(item, tail, array_comments, planned, closing, writer)
    }

    fn format_array_items(
        &mut self,
        source: &PreparedArray<'ast>,
        group: Option<GroupId>,
        lint: RuntimeListLint,
        mut numeric_comments: Option<&mut ArrayCommentOwner<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<LineConstraint, FormatError> {
        let ast = self.ast;
        let span = source.content;
        let layout = source.layout;
        let elements = source
            .array
            .elements(ast)
            .iter()
            .map(|id| ast.get_node_in_sub_range(id));
        let mut slots = array_slots(elements);
        let trailing_comma = if self.options.trailing_commas == TrailingCommas::None {
            TrailingCommaPolicy::Forbidden
        } else {
            TrailingCommaPolicy::IfBreak(
                group.map_or(ConditionTarget::Current, ConditionTarget::Group),
            )
        };
        let ending = self.format_array_slots(
            span,
            ArrayListLayout::Expression(layout),
            |_, _| Ok(slots.next()),
            |argument: &Argument| argument.span(ast),
            |formatter, item, writer| {
                formatter.format_array_slot_item(
                    item,
                    source.closing,
                    trailing_comma,
                    lint,
                    numeric_comments.as_deref_mut(),
                    writer,
                )
            },
            writer,
        )?;
        let dangling = self.comments.between(Span::new(ending.end, span.end))?;
        let dangling = self.comments.take(dangling.len());
        if dangling
            .iter()
            .any(|comment| comment.kind == CommentKind::Line)
        {
            writer.break_parent();
        }
        if ending.has_slot
            && let Some(first) = dangling.first()
        {
            self.comment_gap(ending.end, first.span.start, writer);
        }
        self.format_comment_run_with_array_comments(
            dangling,
            CommentRunLayout::Lines,
            numeric_comments,
            writer,
        )?;
        let end = dangling
            .last()
            .map_or(ending.end, |comment| comment.span.end);
        Ok(ending
            .terminal_close
            .filter(|_| dangling.is_empty())
            .unwrap_or_else(|| self.terminal_close_constraint(source.closing, end)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::with_first_statement_in;
    use swc_next_ecma_ast::{Lang, StmtData};

    #[test]
    fn numeric_array_qualification() {
        let check = |source, numeric| {
            with_first_statement_in(source, Lang::Js, |formatter, statement| {
                let ast = formatter.ast;
                let StmtData::ExpressionStatement(statement) = ast.stmt_data(statement) else {
                    panic!("expected an expression statement");
                };
                let ExprData::ArrayExpression(array) = ast.expr_data(statement.expression(ast))
                else {
                    panic!("expected an array expression");
                };
                let assert_qualification = |formatter: &Formatter<'_, '_>| {
                    let facts = formatter.numeric_array_facts(array);
                    assert_eq!(facts.fill_first.is_some(), numeric);
                    assert_eq!(facts.reference.is_some(), numeric);
                    assert_eq!(formatter.numeric_array_first(array).is_some(), numeric);
                };
                assert_qualification(formatter);
                formatter.comments.claim(ast.comments()).unwrap();
                assert_qualification(formatter);
            });
        };
        check("[- /* operand */ 1, 2];", false);

        check("[/* before the sign */ -1, 2];", true);
    }
}
