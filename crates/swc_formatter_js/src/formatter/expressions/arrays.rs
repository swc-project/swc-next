//! Array slots, comment boundaries, and grouped delimiter layout.

use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrayExpression, Expr, ExprData, GetSpan, Span, UnaryOperator,
};

use super::parentheses::{NumericArgumentContent, NumericContentView};
use super::{ArgumentValueOwner, ExpressionOutput, Formatter, RecordedCollection};
use crate::formatter::array_slots::{ArrayItem, ArrayListLayout, array_slots};
use crate::formatter::comments::ArrayCommentOwner;
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::lists::{
    ItemBoundary, ItemHead, ItemOpening, ListLayout, PreparedItem, TrailingCommaPolicy,
};
use crate::formatter::suppression::ContentMode;
use crate::{
    FormatError, TrailingCommas,
    document::{ConditionTarget, Fragment, GroupId, Writer},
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

pub(super) enum RecordedArrayArgument<'ast> {
    Ordinary(Fragment<'ast>),
    Selected(RecordedCollection<'ast>),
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
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let source = self.source_array(array, false)?;
        self.format_source_array(source, writer)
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
        Ok(SourceArray::Formatted(PreparedArray {
            array,
            content,
            expand,
            layout,
            numeric_comments,
        }))
    }

    fn format_source_array(
        &mut self,
        source: SourceArray<'ast>,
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
                writer.group_with_id(source.expand.into(), group, |writer| {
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
                let (value, ()) =
                    writer.record_with_value(|writer| self.format_source_array(source, writer))?;
                return Ok(RecordedArrayArgument::Ordinary(value));
            }
        };
        let expand = source.expand;
        let group = self.array_trailing_comma_group(source.layout, writer);
        let (content, concise) =
            writer.record_with_value(|writer| self.format_array_contents(source, group, writer))?;
        if concise {
            return Ok(RecordedArrayArgument::Ordinary(
                writer.group_fragment_with_id(expand.into(), group, content),
            ));
        }
        Ok(RecordedArrayArgument::Selected(
            RecordedCollection::grouped(content, expand, group, writer),
        ))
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
        let mut numeric_comments = source.numeric_comments.take();
        writer.text("[");
        writer.indent(|writer| {
            match elements.get_node(self.ast, 0).flatten() {
                Some(first) => self.write_list_opening(
                    Span::new(source.content.start, first.span(self.ast).start),
                    writer,
                ),
                None => self.opening_comment_constraint(source.content).write(
                    writer,
                    FlatSeparator::Space,
                    Writer::soft_line,
                ),
            }
            match source.layout {
                ListLayout::Lines => {
                    self.format_array_items(&source, group, numeric_comments.as_mut(), writer)
                }
                ListLayout::Fill => writer.fill(|writer| {
                    self.format_array_items(&source, group, numeric_comments.as_mut(), writer)
                }),
            }
        })?;
        writer.soft_line();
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
        trailing_comma: TrailingCommaPolicy,
        mut array_comments: Option<&mut ArrayCommentOwner<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ItemBoundary, FormatError> {
        let mut item = self.prepare_delimited_item_with_comments(
            slot.span,
            slot.following,
            slot.remaining,
            trailing_comma,
            ItemOpening {
                head: if slot.at_opening {
                    ItemHead::First
                } else {
                    ItemHead::Source
                },
                separator_transition: slot.transition,
                layout: slot.layout,
            },
            writer,
        )?;
        item.set_leading_mode(slot.mode);
        let output = self.format_array_item_expression(slot.value, &item, writer)?;
        if let Some(owner) = array_comments.as_deref_mut() {
            owner.finish_claimed(self);
        }
        self.finish_array_item(item, output.pending, array_comments, writer)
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
        mut numeric_comments: Option<&mut ArrayCommentOwner<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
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
        self.format_array_slots(
            span,
            ArrayListLayout::Expression(layout),
            |_, _| Ok(slots.next()),
            |argument: &Argument| argument.span(ast),
            |formatter, item, writer| {
                formatter.format_array_slot_item(
                    item,
                    trailing_comma,
                    numeric_comments.as_deref_mut(),
                    writer,
                )
            },
            writer,
        )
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
