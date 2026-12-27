//! Heritage keywords and comma items share one prepared continuation owner.

use swc_next_ecma_ast::{
    Comment, Decorator, Expr, ExprData, GetSpan, Span, TsTypeParameterInstantiation,
};

use super::Formatter;
use super::comments::{CommentBinding, CommentBoundary};
use super::expressions::{ExpressionContext, ExpressionPosition, TailOwner};
use super::line_layout::FlatSeparator;
use super::lists::{FollowingItem, ItemBoundary, ListLayout, TrailingCommaPolicy};
use super::suppression::{ContentMode, SuppressionPosition};
use crate::{FormatError, document::Writer};

#[derive(Clone, Copy)]
pub(super) enum HeritageLayout {
    Inline,
    Single,
    Multiple,
}

impl HeritageLayout {
    pub(super) fn grouped(self) -> bool {
        !matches!(self, Self::Inline)
    }
}

pub(super) struct HeritageItem {
    pub(super) span: Span,
    pub(super) expression: Expr,
    pub(super) arguments: Option<TsTypeParameterInstantiation>,
}

pub(super) struct HeritageOwners {
    pub(super) inline_before: Span,
    pub(super) line_preceding: Span,
    pub(super) line_decorator: Option<Decorator>,
}

pub(super) struct PreparedHeritagePrefix<'ast> {
    pub(super) prefix: HeritagePrefix<'ast>,
    pub(super) preceding: CommentBinding,
    pub(super) first_mode: ContentMode,
}

pub(super) struct HeritagePrefix<'ast> {
    layout: HeritagePrefixLayout<'ast>,
    pub(super) has_comments: bool,
}

enum HeritagePrefixLayout<'ast> {
    Source(Span),
    Formatted {
        before: CommentBoundary<'ast>,
        after: CommentBoundary<'ast>,
    },
}

impl HeritagePrefix<'_> {
    pub(super) fn source_ends_at(&self, position: u32) -> bool {
        matches!(self.layout, HeritagePrefixLayout::Source(span) if span.end == position)
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn heritage_expression_is_member(&self, mut expression: Expr) -> bool {
        loop {
            expression = match self.ast.expr_data(expression) {
                ExprData::MemberExpression(_) => return true,
                ExprData::ParenthesizedExpression(node) => node.expression(self.ast),
                ExprData::ChainExpression(node) => node.expression(self.ast),
                ExprData::TsNonNullExpression(node) => node.expression(self.ast),
                _ => return false,
            };
        }
    }

    pub(super) fn prepare_heritage_prefix(
        &self,
        gap: Span,
        keyword: Span,
        comments: &'ast [Comment],
        owners: impl FnOnce() -> HeritageOwners,
        first: Span,
    ) -> PreparedHeritagePrefix<'ast> {
        let split = comments.partition_point(|comment| comment.span.end <= keyword.start);
        let (before, after) = comments.split_at(split);
        let mut preceding = CommentBinding::Unbound;
        let mut first_mode = ContentMode::Formatted;
        if self.has_suppression && !comments.is_empty() {
            let owners = owners();
            let line_owner = owners.line_decorator.map(|node| node.span(self.ast));
            for (_, position) in self.suppressed_comment_runs(before, keyword.start) {
                let target = if matches!(position, SuppressionPosition::Inline) {
                    owners.inline_before
                } else {
                    line_owner.unwrap_or(owners.line_preceding)
                };
                if target == first {
                    first_mode = ContentMode::Verbatim;
                } else {
                    preceding = preceding.combine(CommentBinding::BoundTo(target));
                }
            }
            for (_, position) in self.suppressed_comment_runs(after, gap.end) {
                let target = if matches!(position, SuppressionPosition::Inline) {
                    first
                } else {
                    line_owner.unwrap_or(owners.line_preceding)
                };
                if target == first {
                    first_mode = ContentMode::Verbatim;
                } else {
                    preceding = preceding.combine(CommentBinding::BoundTo(target));
                }
            }
        }
        let source =
            !matches!(preceding, CommentBinding::Unbound) || first_mode == ContentMode::Verbatim;
        PreparedHeritagePrefix {
            prefix: HeritagePrefix {
                has_comments: !comments.is_empty(),
                layout: if source {
                    HeritagePrefixLayout::Source(gap)
                } else {
                    HeritagePrefixLayout::Formatted {
                        before: self.prepare_comment_boundary(before, gap.start, keyword.start),
                        after: self.prepare_comment_boundary(after, keyword.end, gap.end),
                    }
                },
            },
            preceding,
            first_mode,
        }
    }

    pub(super) fn format_heritage_clause<T>(
        &mut self,
        prefix: HeritagePrefix<'ast>,
        keyword: &'static str,
        layout: HeritageLayout,
        writer: &mut Writer<'ast>,
        body: impl FnOnce(&mut Self, &mut Writer<'ast>) -> Result<T, FormatError>,
    ) -> Result<T, FormatError> {
        let (before, after) = match prefix.layout {
            HeritagePrefixLayout::Source(span) => {
                self.format_remaining_verbatim(span, writer)?;
                return body(self, writer);
            }
            HeritagePrefixLayout::Formatted { before, after } => (before, after),
        };
        let before = before.pending(&self.comments);
        let after = after.pending(&self.comments);
        self.format_comment_boundary(&before, writer)?;
        before
            .line_constraint()
            .write(writer, FlatSeparator::Space, |writer| {
                if layout.grouped() {
                    writer.line();
                } else {
                    writer.space();
                }
            });
        let write = |formatter: &mut Self, writer: &mut Writer<'ast>| {
            writer.text(keyword);
            let write_items = |formatter: &mut Self, writer: &mut Writer<'ast>| {
                // Break before the first item's inline comments, just as for later items.
                if matches!(layout, HeritageLayout::Multiple)
                    && !after.gap().requires_line()
                    && formatter.line_breaks(after.source_end(), after.end()) == 0
                {
                    writer.line();
                    if !after.is_empty() {
                        formatter.format_comment_boundary_after_separator(&after, writer)?;
                        writer.space();
                    }
                } else {
                    formatter.format_comment_boundary(&after, writer)?;
                    after.gap().write_separator(writer);
                }
                body(formatter, writer)
            };
            if matches!(layout, HeritageLayout::Multiple) {
                writer.group(false, |writer| {
                    writer.indent(|writer| write_items(formatter, writer))
                })
            } else {
                write_items(formatter, writer)
            }
        };
        if matches!(layout, HeritageLayout::Single) {
            writer.group(false, |writer| write(self, writer))
        } else {
            write(self, writer)
        }
    }

    pub(super) fn format_heritage_items(
        &mut self,
        items: impl Iterator<Item = HeritageItem>,
        first_mode: ContentMode,
        list_end: u32,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let mut items = items.peekable();
        let mut previous: Option<ItemBoundary> = None;
        while let Some(node) = items.next() {
            let span = node.span;
            let end = previous.map_or(span.start, |previous| previous.end);
            if let Some(previous) = previous {
                ListLayout::Lines.separator(previous.separator, writer);
            }
            let following = items
                .peek()
                .map_or(FollowingItem::End, |next| FollowingItem::Node(next.span));
            let mut item = self.prepare_delimited_item(
                span,
                following,
                Span::new(end, list_end),
                TrailingCommaPolicy::Forbidden,
                previous.and_then(|boundary| boundary.transition),
                writer,
            )?;
            item.set_canonical_separator_spacing();
            item.set_leading_mode(previous.map_or(first_mode, |previous| previous.following_mode));
            let tail = if item.mode == ContentMode::Verbatim {
                self.format_remaining_verbatim(span, writer)?;
                None
            } else if let Some(arguments) = node.arguments {
                let arguments = self.prepare_heritage_type_arguments(node.expression, arguments)?;
                let context = ExpressionContext::at(ExpressionPosition::Nested)
                    .with_content_mode(arguments.callee_mode)
                    .with_tail_owner(TailOwner::ParentOperation);
                let tail = self.format_expression(node.expression, context, writer)?;
                self.format_expression_type_arguments(&arguments, tail, writer)?;
                None
            } else {
                self.format_expression(
                    node.expression,
                    ExpressionContext::at(ExpressionPosition::Nested),
                    writer,
                )?
            };
            previous = Some(self.finish_delimited_item(item, tail, writer)?);
        }
        Ok(())
    }
}
