//! Heritage keywords and comma items share one prepared continuation owner.

use swc_next_ecma_ast::{
    Comment, CommentKind, Decorator, Expr, ExprData, GetSpan, Span, TsTypeParameterInstantiation,
};

use super::Formatter;
use super::comments::{
    CommentBinding, CommentBoundary, CommentGap, CommentRoles, CommentRunLayout,
};
use super::expressions::{ExpressionContext, ExpressionPosition, TailOwner};
use super::line_layout::{FlatSeparator, LineConstraint};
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
        leading: HeritageLeading,
        inline_target: bool,
        first_start: u32,
        keyword_gap: CommentGap,
    },
}

#[derive(Clone, Copy)]
enum HeritageLeading {
    None,
    Keyword(CommentBinding),
    AfterKeyword,
    FirstItem,
    Preceding,
}

impl HeritagePrefix<'_> {
    pub(super) fn source_ends_at(&self, position: u32) -> bool {
        matches!(self.layout, HeritagePrefixLayout::Source(span) if span.end == position)
    }

    pub(super) fn with_class_preceding_line(mut self) -> Self {
        if let HeritagePrefixLayout::Formatted {
            leading: leading @ HeritageLeading::None,
            after,
            inline_target: false,
            ..
        } = &mut self.layout
            && !after.is_empty()
            && after
                .comments()
                .iter()
                .all(|comment| comment.kind == CommentKind::Line)
        {
            *leading = HeritageLeading::Preceding;
        }
        self
    }

    pub(super) fn with_preceding_owner(mut self) -> Self {
        if !self.has_comments {
            return self;
        }
        if let HeritagePrefixLayout::Formatted {
            leading: leading @ HeritageLeading::Keyword(CommentBinding::Unbound),
            after,
            ..
        } = &mut self.layout
        {
            *leading = if after
                .comments()
                .iter()
                .all(|comment| comment.kind == CommentKind::Line)
            {
                HeritageLeading::Preceding
            } else {
                HeritageLeading::FirstItem
            };
        }
        self
    }

    pub(super) fn with_comments_after_keyword(mut self) -> Self {
        if let HeritagePrefixLayout::Formatted {
            leading: leading @ HeritageLeading::Keyword(CommentBinding::Unbound),
            ..
        } = &mut self.layout
        {
            *leading = HeritageLeading::AfterKeyword;
        }
        self
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn heritage_has_directive(&self, comments: &[Comment]) -> bool {
        comments
            .iter()
            .any(|&comment| self.comment_directive(comment).is_some())
    }

    /// Source parentheses and chain wrappers do not change the header's operand shape.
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
        let mut before_suppression = CommentBinding::Unbound;
        let mut after_suppression = CommentBinding::Unbound;
        let mut preceding_bridge = false;
        if self.has_suppression && !comments.is_empty() {
            let owners = owners();
            let line_owner = owners.line_decorator.map(|node| node.span(self.ast));
            for (_, position) in self.suppressed_comment_runs(before, keyword.start) {
                let target = if matches!(position, SuppressionPosition::Inline) {
                    owners.inline_before
                } else {
                    line_owner.unwrap_or(owners.line_preceding)
                };
                before_suppression = before_suppression.combine(CommentBinding::BoundTo(target));
                if target == first {
                    first_mode = ContentMode::Verbatim;
                } else {
                    preceding = preceding.combine(CommentBinding::BoundTo(target));
                    // This physical run selects the preceding owner through the
                    // keyword on the same line. Its complete prefix owns that
                    // bridge, including any comments after the keyword.
                    preceding_bridge |= matches!(position, SuppressionPosition::Inline);
                }
            }
            for (_, position) in self.suppressed_comment_runs(after, gap.end) {
                let target = if matches!(position, SuppressionPosition::Inline) {
                    first
                } else {
                    line_owner.unwrap_or(owners.line_preceding)
                };
                after_suppression = after_suppression.combine(CommentBinding::BoundTo(target));
                if target == first {
                    first_mode = ContentMode::Verbatim;
                } else {
                    preceding = preceding.combine(CommentBinding::BoundTo(target));
                }
            }
        }
        let before_binding = self.heritage_comment_binding(
            before,
            Span::new(gap.start, keyword.start),
            before_suppression,
        );
        // An inline marker occupies the sole physical run in this trivia-only
        // prefix; separated runs select the preceding owner instead.
        let after_binding = self.heritage_comment_binding(
            after,
            Span::new(keyword.end, gap.end),
            after_suppression,
        );
        let source = preceding_bridge
            || matches!(before_binding, CommentBinding::SourceBound)
            || matches!(after_binding, CommentBinding::SourceBound);
        let leading = !source
            && first_mode == ContentMode::Formatted
            && (matches!(after_binding, CommentBinding::BoundTo(_))
                || after
                    .first()
                    .is_some_and(|comment| self.layout_position_starts_line(comment.span.start)));
        PreparedHeritagePrefix {
            prefix: HeritagePrefix {
                has_comments: !comments.is_empty(),
                layout: if source {
                    HeritagePrefixLayout::Source(gap)
                } else {
                    let before_selects_first = matches!(before_binding, CommentBinding::BoundTo(target) if target == first);
                    let (before, after) = if before_selects_first {
                        (
                            self.prepare_comment_boundary(&[], gap.start, keyword.start),
                            self.prepare_comment_boundary(comments, gap.start, gap.end),
                        )
                    } else {
                        (
                            self.prepare_comment_boundary(before, gap.start, keyword.start),
                            self.prepare_comment_boundary(after, keyword.end, gap.end),
                        )
                    };
                    let keyword_gap = after.comments().last().map_or(
                        CommentGap::Source(LineConstraint::Unconstrained),
                        |comment| match self
                            .prepare_leading_comment_gap(
                                comment.span,
                                comment.kind,
                                first.start,
                                false,
                            )
                            .gap
                        {
                            CommentGap::Source(LineConstraint::NewLine(_)) => {
                                CommentGap::Source(LineConstraint::NewLine(1))
                            }
                            gap => gap,
                        },
                    );
                    HeritagePrefixLayout::Formatted {
                        before,
                        after,
                        leading: if leading {
                            HeritageLeading::Keyword(after_binding)
                        } else {
                            HeritageLeading::None
                        },
                        inline_target: first_mode == ContentMode::Verbatim,
                        first_start: first.start,
                        keyword_gap,
                    }
                },
            },
            preceding,
            first_mode,
        }
    }

    fn heritage_comment_binding(
        &self,
        comments: &[Comment],
        boundary: Span,
        suppression: CommentBinding,
    ) -> CommentBinding {
        let binding = self.comment_run_binding(comments.iter().copied(), |comment| {
            let roles = self.comment_roles(comment);
            if roles.is_empty() {
                CommentBinding::Unbound
            } else if roles.contains(CommentRoles::SUPPRESSION) {
                match suppression {
                    CommentBinding::Unbound => CommentBinding::SourceBound,
                    binding => binding,
                }
            } else {
                CommentBinding::SourceBound
            }
        });
        if self.diagnostic_range_is_sensitive(boundary) {
            CommentBinding::SourceBound
        } else {
            binding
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
        let (before, after, leading, inline_target, first_start, keyword_gap) = match prefix.layout
        {
            HeritagePrefixLayout::Source(span) => {
                self.format_remaining_verbatim(span, writer)?;
                return body(self, writer);
            }
            HeritagePrefixLayout::Formatted {
                before,
                after,
                leading,
                inline_target,
                first_start,
                keyword_gap,
            } => (
                before,
                after,
                leading,
                inline_target,
                first_start,
                keyword_gap,
            ),
        };
        let before = before.pending(&self.comments);
        let after = after.pending(&self.comments);
        self.format_comment_boundary(&before, writer)?;
        if matches!(leading, HeritageLeading::Preceding) {
            if matches!(before.gap(), CommentGap::LineComment) {
                // The relocated packet starts its own line once the previous
                // comment ends. Its original keyword no longer opens a suffix.
                writer.hard_line();
                self.format_comment_boundary_with_layout(&after, CommentRunLayout::Source, writer)?;
            } else {
                self.format_comment_boundary(&after, writer)?;
            }
            after
                .line_constraint()
                .write(writer, FlatSeparator::Space, Writer::hard_line);
        } else {
            before
                .line_constraint()
                .write(writer, FlatSeparator::Space, |writer| {
                    if layout.grouped() {
                        writer.line();
                    } else {
                        writer.space();
                    }
                });
        }
        if matches!(leading, HeritageLeading::Keyword(_)) {
            if matches!(layout, HeritageLayout::Multiple)
                && matches!(leading, HeritageLeading::Keyword(CommentBinding::Unbound))
            {
                self.format_comment_boundary_with_layout(&after, CommentRunLayout::Lines, writer)?;
                writer.hard_line();
            } else {
                self.format_comment_boundary_with_layout(&after, CommentRunLayout::Source, writer)?;
                keyword_gap
                    .constraint()
                    .write_breakable(writer, FlatSeparator::Space);
            }
        }
        let write = |formatter: &mut Self, writer: &mut Writer<'ast>| {
            writer.text(keyword);
            let write_items = |formatter: &mut Self, writer: &mut Writer<'ast>| {
                match leading {
                    HeritageLeading::Keyword(_)
                    | HeritageLeading::FirstItem
                    | HeritageLeading::Preceding => {
                        if matches!(layout, HeritageLayout::Multiple) {
                            writer.line();
                        } else {
                            writer.space();
                        }
                        if matches!(leading, HeritageLeading::FirstItem) {
                            let comment_layout = if matches!(layout, HeritageLayout::Multiple) {
                                CommentRunLayout::GroupedLeading(first_start)
                            } else {
                                CommentRunLayout::FlatLeading(first_start)
                            };
                            formatter.format_comment_boundary_with_layout(
                                &after,
                                comment_layout,
                                writer,
                            )?;
                        }
                    }
                    HeritageLeading::AfterKeyword => {
                        formatter.format_comment_boundary(&after, writer)?;
                        keyword_gap
                            .constraint()
                            .write_breakable(writer, FlatSeparator::Space);
                    }
                    HeritageLeading::None => {
                        formatter.format_comment_boundary(&after, writer)?;
                        after
                            .line_constraint()
                            .write(writer, FlatSeparator::Space, |writer| {
                                if matches!(layout, HeritageLayout::Multiple) && !inline_target {
                                    writer.line();
                                } else {
                                    writer.space();
                                }
                            });
                    }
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
                let next = self
                    .comments
                    .between(Span::new(end, span.start))?
                    .first()
                    .map_or(span.start, |comment| comment.span.start);
                ListLayout::Lines.separator(
                    previous.separator,
                    self.source_separator_constraint(end, next, previous.transition.as_ref()),
                    writer,
                );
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
