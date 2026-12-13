//! Array slots, comment boundaries, and grouped delimiter layout.

use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrayExpression, CommentKind, Expr, ExprData, GetSpan, Span,
    UnaryOperator,
};

use super::parentheses::{NumericArgumentContent, NumericContentView};
use super::{ArgumentValueOwner, ExpressionOutput, Formatter};
use crate::formatter::array_slots::{ArrayItem, ArrayListLayout, array_slots};
use crate::formatter::comments::{ArrayCommentOwner, CommentRunLayout};
use crate::formatter::diagnostics::TerminalCloseBoundary;
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lint_lines::RuntimeListLint;
use crate::formatter::lists::{
    FollowingItem, ItemBoundary, ItemOpening, ListLayout, PreparedItem, RuntimeItemProtection,
    TrailingCommaPolicy,
};
use crate::formatter::suppression::ContentMode;
use crate::{
    FormatError, TrailingCommas,
    document::{BodyOpening, ConditionTarget, Fragment, GroupId, Writer},
};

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

#[derive(Default)]
struct NumericArrayFacts {
    fill_first: Option<Argument>,
    reference: Option<ReferenceNumericBounds>,
}

/// Both projections can reach the same child. A retained pair can hide that child
/// from the source projection while the reference projection still sees it.
struct ArrayElementContent {
    data: ExprData,
    view: NumericContentView,
    reference_root: Option<Expr>,
}

impl ArrayElementContent {
    fn source(data: ExprData) -> Self {
        Self {
            data,
            view: NumericContentView::Source,
            reference_root: None,
        }
    }

    fn selected(content: NumericArgumentContent) -> Option<Self> {
        let Some(root) = content.reference else {
            return content.source.map(Self::source);
        };
        let view = match content.source {
            None | Some(ExprData::ParenthesizedExpression(_)) => NumericContentView::Reference,
            Some(_) => NumericContentView::Both,
        };
        Some(Self {
            data: root.data,
            view,
            reference_root: Some(root.expression),
        })
    }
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
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let source = self.source_array(array, false)?;
        self.format_source_array(source, opening, writer)
    }

    fn source_array(
        &mut self,
        array: ArrayExpression,
        include_reference: bool,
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
        let numeric = self.numeric_array_facts(array, include_reference);
        let (layout, numeric_comments) = match numeric.fill_first {
            Some(first) => {
                // Source fill expects the cursor to have reached the array.
                let comments = self.comments.between(content)?;
                let first_end = first.span(self.ast).end;
                let fill_line = self.array_has_inline_line_comments(comments, first_end);
                let layout = if fill_line {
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
                // Reference packing may inspect this range before earlier comments are emitted.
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
        let include_reference = matches!(arity, ArrayArgumentArity::Multiple);
        let source = self.source_array(array, include_reference)?;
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
        let elements = source.array.elements(self.ast);
        if elements.is_empty() {
            let comments = self.comments.claim_between(source.content)?;
            writer.text("[");
            self.format_empty_list_comments(source.content, comments, writer)?;
            writer.text("]");
            return Ok(false);
        }
        let mut elements = elements.iter().map(|id| self.ast.get_node_in_sub_range(id));
        let head: Option<Argument> = elements.next().flatten();
        let first = head.or_else(|| elements.flatten().next());
        let lint = first.map_or_else(Default::default, |_| {
            self.runtime_list_lint(source.array.span(self.ast), source.content)
        });
        let opening = first.filter(|_| lint.owns_marker).and_then(|argument| {
            self.lint_list_opening_constraint(Span::new(
                source.content.start,
                argument.span(self.ast).start,
            ))
        });
        let mut numeric_comments = source.numeric_comments.take();
        writer.text("[");
        let closing = writer.indent(|writer| {
            if head.is_none()
                && let Some(opening) = opening
            {
                // The first hole owns its comma and the comments before it.
                opening.write_breakable(writer, FlatSeparator::Empty);
            } else {
                self.write_list_opening(source.content, opening, writer);
            }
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
        Ok(numeric_comments.is_some_and(|comments| comments.finish(self)))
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

    fn numeric_array_facts(
        &self,
        array: ArrayExpression,
        include_reference: bool,
    ) -> NumericArrayFacts {
        let facts = if include_reference {
            self.qualify_numeric_array(array, NumericContentView::Both, |expression, view| {
                ArrayElementContent::selected(self.numeric_argument_content(expression, view))
            })
        } else {
            self.qualify_numeric_array(array, NumericContentView::Source, |expression, _| {
                let data = self.expression_data(expression);
                Some(ArrayElementContent::source(data))
            })
        };
        facts.unwrap_or_default()
    }

    fn qualify_numeric_array(
        &self,
        array: ArrayExpression,
        mut view: NumericContentView,
        content: impl Fn(Expr, NumericContentView) -> Option<ArrayElementContent>,
    ) -> Option<NumericArrayFacts> {
        let mut elements = array
            .elements(self.ast)
            .iter()
            .map(|id| self.ast.get_node_in_sub_range(id));
        let first = elements.next().flatten()?;
        let mut reference: Option<ReferenceNumericBounds> = None;
        for argument in std::iter::once(Some(first)).chain(elements) {
            let ArgumentData::Expr(expression) = self.ast.argument_data(argument?) else {
                return None;
            };
            let root = content(expression, view)?;
            view = match root.data {
                ExprData::NumericLiteral(_) => root.view,
                ExprData::UnaryExpression(unary)
                    if matches!(
                        unary.operator(self.ast),
                        UnaryOperator::Positive | UnaryOperator::Negate
                    ) =>
                {
                    let operand = content(unary.argument(self.ast), root.view)?;
                    if !matches!(operand.data, ExprData::NumericLiteral(_))
                        || self.source_has_comment_in_range(unary.span(self.ast))
                    {
                        return None;
                    }
                    operand.view
                }
                _ => return None,
            };
            reference = root
                .reference_root
                .filter(|_| !matches!(view, NumericContentView::Source))
                .map(|last| ReferenceNumericBounds {
                    first: reference.map_or(last, |bounds| bounds.first),
                    last,
                });
        }
        Some(NumericArrayFacts {
            fill_first: matches!(view, NumericContentView::Source | NumericContentView::Both)
                .then_some(first),
            reference,
        })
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
                separator_transition: slot.transition,
                protect_lint_lines: lint.protect_items,
                layout: slot.layout,
            },
            writer,
        )?;
        item.set_leading_mode(slot.mode);
        let output = if lint.protect_items {
            let line =
                self.protect_runtime_item(&mut item, RuntimeItemProtection::AdjacentOperands);
            self.with_covered_item_end(item.item_end(), line, |formatter| {
                formatter.format_array_item_expression(slot.value, &item, writer)
            })?
        } else {
            self.format_array_item_expression(slot.value, &item, writer)?
        };
        if let Some(owner) = array_comments.as_deref_mut() {
            owner.finish_claimed(self);
        }
        self.finish_array_item(item, output.pending, array_comments, closing, writer)
    }

    #[inline]
    fn format_array_item_expression(
        &mut self,
        argument: Argument,
        item: &PreparedItem,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        item.write_array_element(writer, |writer| {
            self.format_argument_value(argument, ArgumentValueOwner::Array, item.mode, writer)
        })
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
        let trailing_comma = if self.options.trailing_commas == TrailingCommas::None
            || self.diagnostic_keeps_list_inline(span)
        {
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
        self.format_comment_run(dangling, CommentRunLayout::Lines, writer)?;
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
    use crate::formatter::test_support::with_first_statement_in;
    use swc_next_ecma_ast::{Lang, StmtData};

    #[test]
    fn numeric_array_qualification() {
        let check = |source, fill, reference| {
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
                    let ordinary = formatter.numeric_array_facts(array, false);
                    assert_eq!(ordinary.fill_first.is_some(), fill);
                    assert!(ordinary.reference.is_none());

                    let selected = formatter.numeric_array_facts(array, true);
                    assert_eq!(selected.fill_first.is_some(), fill);
                    assert_eq!(selected.reference.is_some(), reference);
                };
                assert_qualification(formatter);
                formatter.comments.claim(ast.comments()).unwrap();
                assert_qualification(formatter);
            });
        };
        check("[- /* operand */ 1, 2];", false, false);

        check("[/* before the sign */ -1, 2];", true, true);

        check("[/** @type {*} */ /*x*/ (1), 2];", false, true);
    }
}
