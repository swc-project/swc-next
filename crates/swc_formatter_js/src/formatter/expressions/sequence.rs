//! Typed comma-expression traversal and borrowed separator boundaries.

use swc_next_ecma_ast::{
    Argument, Comment, CommentKind, Expr, ExprData, GetSpan, SequenceExpression, Span,
};

use super::parentheses::{
    ExpressionContent, OperandLayout, ResolvedExpressionHead, SourceParentheses,
};
use super::{
    ExpressionContext, ExpressionOutput, ExpressionPosition, Formatter, HeadComments, TailOwner,
};
use crate::formatter::comments::PunctuationDestination;
use crate::formatter::comments::{CommentBinding, CommentRunLayout, ExpressionTail, NodeHead};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::source::is_source_whitespace;
use crate::formatter::suppression::{ContentMode, DelimitedFollowing, DelimitedSuppression};
use crate::{FormatError, document::Writer};

struct SequenceBoundary<'ast> {
    next: Expr,
    next_content: Option<ExpressionContent>,
    next_position: ExpressionPosition,
    next_start: u32,
    source_end: u32,
    comma: Option<u32>,
    trailing: &'ast [Comment],
    leading: &'ast [Comment],
    suppression: Option<DelimitedSuppression>,
    packet: Option<SequenceTrailingPacket<'ast>>,
    before_comma: LineConstraint,
    separator: LineConstraint,
}

/// A complete source-inline EOL run and its resolved source ownership.
struct SequenceTrailingPacket<'ast> {
    comments: &'ast [Comment],
    binding: SequencePacketBinding,
}

#[derive(Clone, Copy)]
enum SequencePacketBinding {
    /// The outside Line suffix stays on its original comma side.
    InlineLine {
        source: Span,
    },
    IgnoredPrevious(Span),
}

enum SequenceComments {
    Formatted,
    SourceGap,
}

struct SequenceCommentPartition<'ast> {
    comments: &'ast [Comment],
    trailing: &'ast [Comment],
    leading: &'ast [Comment],
    line_comments_surround_comma: bool,
    packet_end: Option<usize>,
}

struct SequenceItem<'ast> {
    expression: Expr,
    prepared: Option<ExpressionContent>,
    head: NodeHead<'ast>,
    mode: ContentMode,
}

/// A sequence's first-value head keeps its producer's inherited placement.
#[derive(Clone, Copy)]
pub(super) struct PreparedSequenceHead {
    owner: SequenceExpression,
    start: u32,
}

impl PreparedSequenceHead {
    pub(super) fn owner(self) -> SequenceExpression {
        self.owner
    }

    pub(super) fn content_start(self) -> u32 {
        self.start
    }

    pub(super) fn layout(self) -> CommentRunLayout {
        Self::inherited_layout(self.start)
    }

    fn inherited_layout(start: u32) -> CommentRunLayout {
        CommentRunLayout::FlatLeading(start)
    }
}

fn sequence_content(sequence: SequenceExpression) -> ExpressionContent {
    ExpressionContent {
        expression: Expr::SequenceExpression(sequence),
        data: ExprData::SequenceExpression(sequence),
        parentheses: None,
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn sequence_grammar_pair_is_enclosed(position: ExpressionPosition) -> bool {
        matches!(
            position,
            ExpressionPosition::ArrowBody
                | ExpressionPosition::RestrictedArgument
                | ExpressionPosition::YieldArgument
                | ExpressionPosition::UnaryArgument(_)
                | ExpressionPosition::ParenthesizedUnaryArgument
        )
    }
    pub(in crate::formatter) fn sequence_member_pair_is_enclosed(
        &self,
        expression: Expr,
        content: &ExpressionContent,
        position: ExpressionPosition,
    ) -> bool {
        if content.parentheses.is_none()
            && !matches!(content.data, ExprData::ParenthesizedExpression(_))
        {
            return false;
        }
        let context = ExpressionContext::at(position);
        self.jsx_source_pair_is_enclosed(expression, content, context)
            || content.parentheses.is_some()
                && (self.expression_is_parenthesized(content.data, context))
    }

    pub(super) fn sequence_member_parentheses(
        &self,
        content: &ExpressionContent,
        context: ExpressionContext<'ast>,
    ) -> Option<SourceParentheses> {
        if context.content_mode != ContentMode::Formatted
            || !matches!(
                context.position,
                ExpressionPosition::SequenceMember | ExpressionPosition::ForSequenceMember
            )
        {
            return None;
        }
        let removed = content.parentheses?;
        if !removed.head.has_comments {
            return None;
        }
        if self.expression_is_parenthesized(content.data, context) {
            return Some(removed.source);
        }
        None
    }

    /// A real enclosing pair can own the ordinary head exposed by removing the
    /// first member's source envelope. Bound packets stay with that member.
    pub(super) fn prepare_enclosed_sequence_head(
        &self,
        sequence: SequenceExpression,
    ) -> Option<PreparedSequenceHead> {
        self.released_sequence_head(sequence)
            .map(|(start, _)| PreparedSequenceHead {
                owner: sequence,
                start,
            })
    }

    fn released_sequence_head(
        &self,
        sequence: SequenceExpression,
    ) -> Option<(u32, &'ast [Comment])> {
        let first = self
            .ast
            .get_node_in_sub_range(sequence.expressions(self.ast).first()?);
        let content = self.expression_content(first);
        let removed = content.parentheses?;
        if !removed.head.has_comments
            || !matches!(removed.head.binding, CommentBinding::Unbound)
            || self.sequence_member_pair_is_enclosed(
                first,
                &content,
                ExpressionPosition::SequenceMember,
            )
        {
            return None;
        }
        let start = content.expression.span(self.ast).start;
        let comments =
            self.source_comments_in_range(Span::new(sequence.span(self.ast).start, start));
        matches!(
            self.expression_head_binding(comments, content.expression),
            CommentBinding::Unbound
        )
        .then_some((start, comments))
    }

    pub(super) fn format_sequence_output(
        &mut self,
        sequence: SequenceExpression,
        inherited: &'ast [Comment],
        context: ExpressionContext<'ast>,
        parenthesize: bool,
        layout: Option<&mut OperandLayout<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let ast = self.ast;
        let items = sequence
            .expressions(ast)
            .iter()
            .map(|id| Some(Argument::Expr(ast.get_node_in_sub_range(id))));
        self.with_comparison_list(items, sequence.span(ast).end, |formatter| {
            formatter.format_sequence_body(
                sequence,
                inherited,
                context,
                parenthesize,
                layout,
                writer,
            )
        })
    }

    fn format_sequence_body(
        &mut self,
        sequence: SequenceExpression,
        inherited: &'ast [Comment],
        mut context: ExpressionContext<'ast>,
        parenthesize: bool,
        layout: Option<&mut OperandLayout<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let ast = self.ast;
        let mut expressions = sequence
            .expressions(ast)
            .iter()
            .map(|id| ast.get_node_in_sub_range(id));
        let Some(first) = expressions.next() else {
            return Err(self.unsupported("empty sequence expression", sequence));
        };
        let item_position = if matches!(
            context.position,
            ExpressionPosition::ForInitializer {
                grammar: super::ForInitializerGrammar::Expression,
                ..
            } | ExpressionPosition::ForUpdate
        ) {
            ExpressionPosition::ForSequenceMember
        } else {
            ExpressionPosition::SequenceMember
        };
        let for_header = matches!(item_position, ExpressionPosition::ForSequenceMember)
            || matches!(context.position, ExpressionPosition::ForTest);
        let first_content = self.expression_content(first);
        let first_start =
            if self.sequence_member_pair_is_enclosed(first, &first_content, item_position) {
                first.span(ast).start
            } else {
                first_content.expression.span(ast).start
            };
        let enclosed_head = matches!(context.head_comments,
            HeadComments::ClaimedSequence(owner) if owner == sequence);
        if enclosed_head {
            context.head_comments = HeadComments::Pending;
        }
        let leading = if enclosed_head || !inherited.is_empty() {
            &[]
        } else {
            self.comments
                .between(Span::new(sequence.span(ast).start, first_start))?
        };
        self.comments.claim(leading)?;
        let head = NodeHead {
            comments: leading,
            content_start: first_start,
            layout: CommentRunLayout::Leading(first_start),
            gap_end: None,
        };
        if parenthesize && !leading.is_empty() {
            let binding = self.expression_head_binding(leading, first);
            let binding = first_content
                .parentheses
                .map_or(binding, |removed| binding.combine(removed.head.binding));
            if !matches!(binding, CommentBinding::Unbound) {
                return self.format_prepared_expression_with_resolved_head_and_raw_end(
                    Expr::SequenceExpression(sequence),
                    sequence_content(sequence),
                    ResolvedExpressionHead { head, binding },
                    context,
                    writer,
                );
            }
        }

        let start = if enclosed_head {
            context.expression_start
        } else {
            self.format_node_head(head, context.expression_start, writer)?
        };
        if parenthesize {
            if start.needs_asi_guard() {
                writer.text(";");
            }
            writer.text("(");
            context.head_placement.scope = None;
            context = context.with_punctuation_destination(PunctuationDestination::Local);
        }
        let breakable = Self::sequence_grammar_pair_is_enclosed(context.position);
        let enclosed = parenthesize && breakable;
        let _frame = if parenthesize {
            Some(self.generated_frame_scope(sequence)?)
        } else {
            None
        };
        let write_body = |writer: &mut Writer<'ast>| {
            let write_items = |writer: &mut Writer<'ast>| {
                if enclosed {
                    writer.soft_line();
                }
                let boundary = expressions
                    .next()
                    .map(|next| self.sequence_boundary(first, next, item_position))
                    .transpose()?;
                let tail = self.format_sequence_item(
                    SequenceItem {
                        expression: first,
                        prepared: Some(first_content),
                        head: NodeHead {
                            comments: inherited,
                            content_start: first_start,
                            layout: PreparedSequenceHead::inherited_layout(first_start),
                            gap_end: None,
                        },
                        mode: ContentMode::Formatted,
                    },
                    boundary.as_ref(),
                    ExpressionContext::at(item_position)
                        .with_parent_head(context)
                        .with_expression_start(if parenthesize {
                            super::ExpressionStart::None
                        } else {
                            start
                        })
                        .with_tail_owner(context.tail_owner),
                    writer,
                )?;
                let Some(mut boundary) = boundary else {
                    return Ok(tail);
                };
                self.format_sequence_trailing(&mut boundary, tail.pending, writer)?;
                let mut write_rest = |writer: &mut Writer<'ast>| loop {
                    let separator =
                        if for_header && boundary.separator == LineConstraint::Unconstrained {
                            LineConstraint::Unconstrained
                        } else {
                            boundary.separator
                        };
                    separator.write_breakable(writer, FlatSeparator::Space);
                    let following = expressions
                        .next()
                        .map(|next| self.sequence_boundary(boundary.next, next, item_position))
                        .transpose()?;
                    self.comments.claim(boundary.leading)?;
                    let tail = self.format_sequence_item(
                        SequenceItem {
                            expression: boundary.next,
                            prepared: boundary.next_content.take(),
                            head: NodeHead {
                                comments: boundary.leading,
                                content_start: boundary.next_start,
                                layout: CommentRunLayout::Leading(boundary.next_start),
                                gap_end: None,
                            },
                            mode: boundary.suppression.as_ref().map_or_else(
                                || self.content_mode(boundary.leading),
                                |source| source.following,
                            ),
                        },
                        following.as_ref(),
                        ExpressionContext::at(item_position)
                            .with_tail_owner(context.tail_owner)
                            .with_punctuation_destination(if following.is_none() {
                                context.punctuation_destination()
                            } else {
                                PunctuationDestination::Local
                            }),
                        writer,
                    )?;
                    let Some(mut following) = following else {
                        break Ok(tail);
                    };
                    self.format_sequence_trailing(&mut following, tail.pending, writer)?;
                    boundary = following;
                };
                if matches!(
                    context.position,
                    ExpressionPosition::Statement(_)
                        | ExpressionPosition::ForTest
                        | ExpressionPosition::ForUpdate
                        | ExpressionPosition::ForInitializer {
                            grammar: super::ForInitializerGrammar::Expression,
                            ..
                        }
                ) {
                    writer.indent(write_rest)
                } else {
                    write_rest(writer)
                }
            };
            let tail = if enclosed {
                writer.indent(write_items)?
            } else {
                write_items(writer)?
            };
            let tail = if parenthesize {
                let (pending, close_on_next_line) = self.format_parentheses_tail(
                    context.source_parentheses_tail,
                    tail.pending,
                    writer,
                )?;
                if close_on_next_line {
                    writer.hard_line();
                } else if enclosed {
                    writer.soft_line();
                }
                ExpressionOutput::closed(pending)
            } else {
                tail
            };
            Ok(tail)
        };
        // Keep the separators and the two delimiter breaks in one group,
        // even when the enclosing boundary will emit the pair later.
        let tail = if breakable && let Some(layout) = layout {
            *layout = OperandLayout::Breakable;
            write_body(writer)?
        } else {
            writer.group(false, write_body)?
        };
        if parenthesize {
            writer.text(")");
        }
        Ok(tail)
    }

    fn format_sequence_item(
        &mut self,
        item: SequenceItem<'ast>,
        following: Option<&SequenceBoundary<'ast>>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let SequenceItem {
            expression,
            prepared,
            head,
            mode,
        } = item;
        let mode = if mode == ContentMode::Verbatim {
            mode
        } else {
            following.map_or(ContentMode::Formatted, |boundary| {
                if boundary
                    .suppression
                    .as_ref()
                    .and_then(|source| source.preceding)
                    .is_some_and(|target| target == expression.span(self.ast))
                {
                    ContentMode::Verbatim
                } else {
                    ContentMode::Formatted
                }
            })
        };
        let tail_owner = if following.is_some() {
            TailOwner::ParentOperation
        } else {
            context.tail_owner
        };
        let binding = self.expression_head_binding(head.comments, expression);
        let binding = prepared
            .as_ref()
            .and_then(|content| content.parentheses)
            .map_or(binding, |removed| binding.combine(removed.head.binding));
        self.format_expression_leading_prepared_with_raw_end(
            expression,
            prepared,
            ResolvedExpressionHead { head, binding },
            context.with_content_mode(mode).with_tail_owner(tail_owner),
            writer,
        )
    }

    fn sequence_boundary(
        &self,
        previous: Expr,
        next: Expr,
        position: ExpressionPosition,
    ) -> Result<SequenceBoundary<'ast>, FormatError> {
        let start = previous.span(self.ast).end;
        let suppression = self.delimited_suppression(
            previous.span(self.ast),
            next.span(self.ast).start,
            DelimitedFollowing::Node,
        );
        let end = next.span(self.ast).start;
        let span = Span::new(start, end);
        // Retain the borrowed run while the previous operand consumes its own
        // comments. Its returned tail determines the remaining suffix.
        let comments = self
            .comments
            .in_range(Span::new(previous.span(self.ast).start, end));
        let outside = comments.partition_point(|comment| comment.span.end <= start);
        let outside_comments = &comments[outside..];
        let comma = if comments.is_empty() {
            None
        } else {
            let Some(comma) = self.find_token(span, outside_comments, ",") else {
                return Err(FormatError::unsupported(
                    "sequence separator boundary",
                    None,
                    span,
                ));
            };
            Some(comma)
        };
        let packet = comma.and_then(|comma| {
            self.sequence_trailing_packet(previous, next, comma, outside_comments, suppression)
        });
        Ok(SequenceBoundary {
            next,
            next_content: None,
            next_position: position,
            next_start: end,
            source_end: start,
            comma,
            trailing: &[],
            leading: &[],
            suppression,
            packet,
            before_comma: LineConstraint::Unconstrained,
            separator: LineConstraint::Unconstrained,
        })
    }

    fn sequence_trailing_packet(
        &self,
        previous: Expr,
        next: Expr,
        comma: u32,
        comments: &'ast [Comment],
        suppression: Option<DelimitedSuppression>,
    ) -> Option<SequenceTrailingPacket<'ast>> {
        let source = Span::new(previous.span(self.ast).end, next.span(self.ast).start);
        if self.source_line_breaks(source.start, comma) != 0 {
            return None;
        }
        // The source boundary excludes the next pair's interior. Within that
        // gap, a Line comment also ends the comma-line packet before later heads.
        let first = comments.partition_point(|comment| comment.span.end <= comma);
        let end = comments.partition_point(|comment| comment.span.end <= source.end);
        let packet = &comments[first..end];
        let first = packet.first()?;
        let last = packet.last()?;
        let opening = Span::new(comma + 1, first.span.start);
        if self.source_line_breaks(opening.start, opening.end) != 0
            || !self.source(opening).chars().all(is_source_whitespace)
        {
            return None;
        }
        // An outside EOL Line run already belongs to the preceding operand.
        // Its source pair boundary, rather than a normalized content start,
        // owns the following gap. Interior head comments are certified later.
        if suppression.is_none()
            && let Some(line) = packet
                .iter()
                .position(|comment| comment.kind == CommentKind::Line)
        {
            let inline = &packet[..=line];
            let last = inline[line];
            if self.line_breaks(first.span.start, last.span.end) == 0
                && inline
                    .windows(2)
                    .all(|pair| self.source_comment_gap_is_run(pair[0], pair[1]))
                && matches!(
                    self.prepare_expression_source_head(inline, next).binding,
                    CommentBinding::Unbound
                )
            {
                return Some(SequenceTrailingPacket {
                    comments: inline,
                    binding: SequencePacketBinding::InlineLine { source },
                });
            }
        }
        if !self.comment_run_ends_line(*last, source.end)
            || packet
                .windows(2)
                .any(|pair| !self.source_comment_gap_is_run(pair[0], pair[1]))
        {
            return None;
        }

        let mut ignored = false;
        for &comment in packet {
            let suppressed = self.has_suppression_in(comment.span);
            if comment.kind != CommentKind::Block {
                return None;
            }
            ignored |= suppressed;
        }
        let binding = if ignored {
            let source = suppression?;
            let target = source.preceding?;
            if target != previous.span(self.ast) || source.following != ContentMode::Formatted {
                return None;
            }
            SequencePacketBinding::IgnoredPrevious(target)
        } else {
            return None;
        };
        Some(SequenceTrailingPacket {
            comments: packet,
            binding,
        })
    }

    fn sequence_comment_partition(
        &self,
        boundary: &SequenceBoundary<'ast>,
        span: Span,
    ) -> Result<SequenceCommentPartition<'ast>, FormatError> {
        let comments = self.comments.in_range(span);
        let start = span.start;
        let end = span.end;

        if comments.is_empty() {
            return Ok(SequenceCommentPartition {
                comments,
                trailing: &[],
                leading: &[],
                line_comments_surround_comma: false,
                packet_end: None,
            });
        }
        let Some(comma) = boundary.comma else {
            return Err(FormatError::unsupported(
                "sequence separator boundary",
                None,
                span,
            ));
        };
        let before_count = comments.partition_point(|comment| comment.span.end <= comma);
        let (before, after) = comments.split_at(before_count);
        let line_comments_surround_comma = before
            .iter()
            .any(|comment| comment.kind == CommentKind::Line)
            && after
                .iter()
                .any(|comment| comment.kind == CommentKind::Line);
        let (trailing, leading) = if line_comments_surround_comma {
            (before, after)
        } else {
            self.split_separator_comments(comments, before_count, start, Some(end))
        };
        let packet_end = boundary
            .packet
            .as_ref()
            .filter(|_| !line_comments_surround_comma)
            .and_then(|packet| {
                let first = packet.comments[0];
                let last = packet.comments[packet.comments.len() - 1];
                let first_index = before_count;
                let end_index = first_index + packet.comments.len();
                // A pending operand tail cannot be moved merely to reach
                // this later packet. Its existing source partition stays intact.
                let owner_retained = match packet.binding {
                    SequencePacketBinding::InlineLine { source } => {
                        source.start == start
                            && last.span.end <= source.end
                            && end_index
                                == comments
                                    .partition_point(|comment| comment.span.end <= last.span.end)
                    }
                    _ => true,
                };
                (owner_retained
                    && trailing.len() >= first_index
                    && comments
                        .get(first_index)
                        .is_some_and(|comment| comment.span == first.span)
                    && comments
                        .get(end_index - 1)
                        .is_some_and(|comment| comment.span == last.span))
                .then_some(end_index)
            });
        Ok(SequenceCommentPartition {
            comments,
            trailing,
            leading,
            line_comments_surround_comma,
            packet_end,
        })
    }

    fn prepare_sequence_comments(
        &self,
        boundary: &mut SequenceBoundary<'ast>,
    ) -> Result<SequenceComments, FormatError> {
        let mut span = Span::new(boundary.source_end, boundary.next_start);
        let mut partition = self.sequence_comment_partition(boundary, span)?;

        // Resolve the complete separator packet before preparing this head.
        // The renderer reuses it instead of restoring the old source prefix.
        let content = self.expression_content(boundary.next);
        let end = if self.sequence_member_pair_is_enclosed(
            boundary.next,
            &content,
            boundary.next_position,
        ) || boundary.suppression.as_ref().is_some_and(|source| {
            source.preceding.is_some() || source.following == ContentMode::Verbatim
        }) {
            boundary.next.span(self.ast).start
        } else {
            content.expression.span(self.ast).start
        };
        boundary.next_content = Some(content);
        boundary.next_start = end;
        if span.end != end {
            span.end = end;
            if boundary.comma.is_none() {
                let comments = self.comments.in_range(span);
                if !comments.is_empty() {
                    boundary.comma = self.find_token(span, comments, ",");
                }
            }
            partition = self.sequence_comment_partition(boundary, span)?;
        }
        let SequenceCommentPartition {
            comments,
            trailing,
            leading,
            line_comments_surround_comma,
            packet_end,
        } = partition;

        let preserves_ignored_target = packet_end.is_some()
            && boundary.packet.as_ref().is_some_and(|packet| {
                matches!(packet.binding, SequencePacketBinding::IgnoredPrevious(target)
                    if boundary.suppression.is_some_and(|source| source.preceding == Some(target)))
            });
        if boundary
            .suppression
            .is_some_and(|source| source.preceding.is_some())
            && !preserves_ignored_target
        {
            return Ok(SequenceComments::SourceGap);
        }
        (boundary.trailing, boundary.leading) =
            packet_end.map_or((trailing, leading), |end| comments.split_at(end));
        if line_comments_surround_comma
            && let (Some(&last), Some(comma)) = (boundary.trailing.last(), boundary.comma)
        {
            boundary.before_comma = self.comment_gap_after_constraint(last, comma);
        }
        Ok(SequenceComments::Formatted)
    }

    fn format_sequence_trailing(
        &mut self,
        boundary: &mut SequenceBoundary<'ast>,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let item_end = boundary.source_end;
        if let Some(tail) = &tail {
            boundary.source_end = tail.source_end;
        }
        if matches!(
            self.prepare_sequence_comments(boundary)?,
            SequenceComments::SourceGap
        ) {
            self.format_expression_tail(tail, writer)?;
            let gap = Span::new(item_end, boundary.next_start);
            boundary.separator = self
                .format_delimited_source_gap(gap, DelimitedFollowing::Node, writer)?
                .following;
            return Ok(());
        }
        self.comments.claim(boundary.trailing)?;
        self.format_comment_run(
            boundary.trailing,
            CommentRunLayout::SourceAfter(boundary.source_end),
            writer,
        )?;
        boundary
            .before_comma
            .write(writer, FlatSeparator::Empty, |_| {});
        writer.text(",");
        Ok(())
    }
}
