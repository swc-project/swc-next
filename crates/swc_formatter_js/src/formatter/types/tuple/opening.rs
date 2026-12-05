//! Source lines before a tuple's conditional check can be shared with the union's opening.

use swc_next_ecma_ast::{Comment, CommentKind, TsTypeData};

use super::{Formatter, PreparedTupleElement, PreparedType, TypeContext};
use crate::FormatError;
use crate::document::{ConditionTarget, Fragment, GroupRequest, GroupScope, Writer, record};
use crate::formatter::comments::{CommentRunLayout, SourceSeparatorPacket};
use crate::formatter::line_layout::LineConstraint;
use crate::formatter::lists::{ItemOpening, PreparedItem};
use crate::formatter::suppression::ContentMode;
use crate::formatter::types::conditional::PreparedConditionalType;

/// The last source line can belong to the union when its opening softline breaks.
#[derive(Clone, Copy)]
pub(super) enum TupleMemberLine {
    BeforeBar(u32),
    InlineBlock,
}

impl TupleMemberLine {
    fn start(self, item_start: u32) -> u32 {
        match self {
            Self::BeforeBar(before_newline) => before_newline,
            Self::InlineBlock => item_start,
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::formatter::types) struct TupleUnionOpening<'ast> {
    inline: Option<Fragment<'ast>>,
    prefix: Fragment<'ast>,
}

impl<'ast> TupleUnionOpening<'ast> {
    pub(in crate::formatter::types) fn write<T, E>(
        self,
        writer: &mut Writer<'ast>,
        members: impl FnOnce(&mut Writer<'ast>) -> Result<T, E>,
    ) -> Result<T, E> {
        let indented = |writer: &mut Writer<'ast>| {
            writer.indent(|writer| {
                writer.soft_line();
                members(writer)
            })
        };
        if let Some(inline) = self.inline {
            // Both printable layouts share the same union members.
            let (body, output) = writer.record_with_value(indented)?;
            let compact = record(writer, |writer| {
                writer.write_fragment(inline);
                writer.write_fragment(body);
            });
            let layout = writer.next_group_id();
            let expanded = record(writer, |writer| {
                writer.group(false, |writer| {
                    writer.if_break_doc(ConditionTarget::Group(layout), self.prefix, inline);
                    writer.write_fragment(body);
                })
            });
            writer.write_group_with_states(
                GroupRequest::Auto,
                Some(layout),
                compact,
                compact,
                &[expanded],
            );
            Ok(output)
        } else {
            writer.group(false, |writer| {
                writer.write_fragment(self.prefix);
                indented(writer)
            })
        }
    }
}

/// The flat tuple can print the compact member directly. In a broken tuple the
/// pending source blank makes the leading suffix boundary select the full
/// member, whose first newline consumes it at the chosen indentation.
pub(super) fn write_after_tuple_blank<'ast, T, E>(
    writer: &mut Writer<'ast>,
    print: impl FnOnce(&mut Writer<'ast>) -> Result<T, E>,
) -> Result<T, E> {
    let (full, output) = writer.record_with_value(print)?;
    if full.preferred_breaks() {
        writer.write_fragment(full);
        return Ok(output);
    }
    let empty = record(writer, |_| {});
    let pending = record(writer, |writer| writer.line_suffix(|_| {}));
    writer.if_break_doc(ConditionTarget::Current, pending, empty);
    let compact = record(writer, |writer| {
        writer.line_suffix_boundary();
        writer.write_inline_fragment(full);
    });
    writer.write_alternatives(&[compact], full);
    Ok(output)
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn tuple_member_opening(
        &self,
        member: &PreparedTupleElement,
        item: &PreparedItem,
    ) -> Result<Option<(TupleMemberLine, Box<PreparedConditionalType<'ast>>)>, FormatError> {
        let PreparedTupleElement::Type(node) = member else {
            return Ok(None);
        };
        if item.mode == ContentMode::Verbatim
            || node.source_owner.is_some()
            || node.source_head.is_some()
            || !matches!(
                node.data,
                TsTypeData::TsConditionalType(_)
                    | TsTypeData::TsParenthesizedType(_)
                    | TsTypeData::TsUnionType(_)
                    | TsTypeData::TsIntersectionType(_)
            )
        {
            return Ok(None);
        }
        let gap = item.leading_gap();
        let source = self.ast.source();
        let before_bar = (source.as_bytes()[gap.end as usize] == b'|')
            .then(|| {
                let prefix = source[..gap.end as usize].trim_end_matches([' ', '\t']);
                prefix
                    .strip_suffix("\r\n")
                    .or_else(|| prefix.strip_suffix(['\r', '\n']))
                    .map(|s| s.len() as u32)
            })
            .flatten();
        let line = if let Some(start) = before_bar {
            TupleMemberLine::BeforeBar(start)
        } else if self
            .comments
            .first()
            .is_some_and(|comment| comment.span.start < gap.end)
            && self.comments.between(gap)?.last().is_some_and(|&last| {
                last.kind == CommentKind::Block
                    && self.comment_roles(last).is_empty()
                    && self.line_breaks(last.span.end, gap.end) == 0
                    && self.line_constraint(last.span.end, gap.end) == LineConstraint::Unconstrained
            })
        {
            TupleMemberLine::InlineBlock
        } else {
            return Ok(None);
        };
        self.prepare_tuple_member_check(*node, line)
    }

    #[cold]
    fn prepare_tuple_member_check(
        &self,
        node: PreparedType,
        line: TupleMemberLine,
    ) -> Result<Option<(TupleMemberLine, Box<PreparedConditionalType<'ast>>)>, FormatError> {
        let node = self.tuple_opening_type(node, TypeContext::Root)?;
        let TsTypeData::TsConditionalType(conditional) = node.data else {
            return Ok(None);
        };
        Ok(Some((
            line,
            Box::new(self.prepare_conditional_union_opening(conditional)?),
        )))
    }

    pub(super) fn prepare_tuple_union_opening(
        &mut self,
        item: &PreparedItem,
        opening: ItemOpening,
        line: TupleMemberLine,
        blank: bool,
        tuple: &GroupScope,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<TupleUnionOpening<'ast>>, FormatError> {
        let mut comments = self.comments.claim_between(item.leading_gap())?;
        if !blank && comments.is_empty() {
            return Ok(None);
        }
        let packet = self.delimited_item_comment_packet(item, comments, &opening);
        let tuple = blank.then(|| writer.name_open_group(tuple));
        let inline = matches!(line, TupleMemberLine::InlineBlock);

        // A previous physical comment line has already ended before the printer
        // decides whether the final block and the check can share a line.
        if inline
            && let Some(index) = comments
                .windows(2)
                .rposition(|pair| self.line_breaks(pair[0].span.end, pair[1].span.start) > 0)
        {
            let (early, rest) = comments.split_at(index + 1);
            self.write_tuple_comment_line(early, packet, writer)?;
            self.comment_gap_after_with_packet(
                early[index],
                rest[0].span.start,
                packet.as_ref(),
                writer,
            );
            comments = rest;
        }
        let (comments_doc, ()) = writer
            .record_with_value(|writer| self.write_tuple_comment_line(comments, packet, writer))?;
        let empty = record(writer, |_| {});
        let newline = record(writer, Writer::hard_line_without_break_parent);
        let source = record(writer, |writer| {
            if blank {
                writer.write_fragment(newline);
            }
            writer.write_fragment(comments_doc);
            if let Some(&last) = comments.last() {
                if inline {
                    writer.write_fragment(newline);
                } else {
                    self.comment_gap_after_with_packet(
                        last,
                        item.leading_gap().end,
                        packet.as_ref(),
                        writer,
                    );
                }
            }
        });
        let broken = record(writer, |writer| {
            writer.write_fragment(comments_doc);
            if let Some(&last) = comments.last() {
                let end = item.leading_gap().end;
                let end = if self.comment_roles(last).is_empty() {
                    line.start(end)
                } else {
                    end
                };
                self.comment_gap_after_with_packet(last, end, packet.as_ref(), writer);
            }
        });
        if source.preferred_breaks() || broken.preferred_breaks() {
            writer.break_parent();
        }
        let prefix = record(writer, |writer| {
            // A required source line would end the fit check before the union.
            // In a flat trial the forced group's fallback is empty. In the
            // selected flat layout its primary emits the original source gap.
            let forced = record(writer, |writer| {
                writer.write_group_with_states(
                    GroupRequest::Expanded,
                    None,
                    source,
                    source,
                    &[empty],
                )
            });
            let flat = record(writer, |writer| {
                writer.write_alternatives(&[forced], source)
            });
            let broken = if broken.preferred_breaks() {
                record(writer, |writer| writer.write_alternatives(&[], broken))
            } else {
                broken
            };
            writer.if_break_doc(ConditionTarget::Current, broken, flat);
        });
        let prefix = match tuple {
            Some(tuple) => record(writer, |writer| {
                writer.if_break_doc(ConditionTarget::Group(tuple), prefix, empty)
            }),
            None => prefix,
        };
        let inline = inline.then(|| {
            record(writer, |writer| {
                writer.write_fragment(comments_doc);
                writer.space();
            })
        });
        Ok(Some(TupleUnionOpening { inline, prefix }))
    }

    fn write_tuple_comment_line(
        &self,
        comments: &'ast [Comment],
        packet: Option<SourceSeparatorPacket<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let packet = packet.map(|mut packet| {
            packet.comments = comments;
            packet
        });
        self.format_comment_run_with_source_packet(
            comments,
            CommentRunLayout::Source,
            packet.as_ref(),
            writer,
        )
    }

    pub(in crate::formatter::types) fn tuple_opening_type(
        &self,
        mut node: PreparedType,
        context: TypeContext,
    ) -> Result<PreparedType, FormatError> {
        loop {
            node = self.normalize_type_head(node)?;
            let TsTypeData::TsParenthesizedType(pair) = node.data else {
                break;
            };
            let parentheses =
                self.prepare_type_parentheses(pair, node.source_owner, node.source_head, context);
            if parentheses.retained
                || parentheses.source
                || !parentheses.leading_comments.is_empty()
                || !parentheses.trailing_comments.is_empty()
            {
                break;
            }
            node = parentheses.child;
        }
        Ok(node)
    }
}
