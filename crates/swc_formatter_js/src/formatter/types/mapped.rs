//! Mapped types own complete key headers and source-bound punctuation gaps.

use swc_next_ecma_ast::{Comment, GetSpan, Span, TsMappedType, TsMappedTypeModifier, TsTypeData};

use super::{
    Formatter, PreparedPrecedingTypePacket, PreparedType, SuppressedTypeHead,
    SuppressedTypeHeadRole, TypeAttachmentHead, TypeContext, TypeLayout, TypeOperatorSlot,
    TypeOutput,
};
use crate::formatter::comments::{
    CommentBinding, CommentBoundary, CommentGap, CommentRunLayout, ExpressionTail,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::member_separator::{MemberBody, MemberSeparator};
use crate::formatter::source::SourceKeywordSpacing;
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::{
    FormatError,
    document::{BodyOpening, GroupRequest, Writer},
};

struct MappedToken<'ast> {
    span: Span,
    text: &'static str,
    leading: CommentBoundary<'ast>,
}

struct MappedModifier<'ast> {
    sign: Option<MappedToken<'ast>>,
    keyword: MappedToken<'ast>,
}

struct MappedHead<'ast> {
    comments: &'ast [Comment],
    breaks_after_last: bool,
}

#[derive(Clone, Copy)]
enum MappedSeparator {
    In,
    As,
    Colon,
}

impl MappedSeparator {
    fn text(self) -> &'static str {
        match self {
            Self::In => "in",
            Self::As => "as",
            Self::Colon => ":",
        }
    }
}

struct MappedBoundary<'ast> {
    left_mode: ContentMode,
    layout: MappedBoundaryLayout<'ast>,
}

enum MappedBoundaryLayout<'ast> {
    Source {
        span: Span,
        spacing: SourceKeywordSpacing,
    },
    Preceding(MappedPrecedingBoundary<'ast>),
    Suppressed(SuppressedTypeHead<'ast>),
    Formatted {
        before: CommentBoundary<'ast>,
        after: CommentBoundary<'ast>,
    },
}

impl MappedBoundary<'_> {
    fn following_layout(&self) -> TypeLayout {
        match self.layout {
            MappedBoundaryLayout::Source { .. } => TypeLayout::OpeningProvided,
            MappedBoundaryLayout::Preceding(_)
            | MappedBoundaryLayout::Suppressed(_)
            | MappedBoundaryLayout::Formatted { .. } => TypeLayout::Root,
        }
    }
}

struct MappedPrecedingBoundary<'ast> {
    packet: PreparedPrecedingTypePacket<'ast>,
    after: CommentBoundary<'ast>,
}

struct MappedBound<'ast> {
    node: PreparedType,
    boundary: MappedBoundary<'ast>,
}

enum MappedClosing<'ast> {
    Source(Span),
    Formatted(MappedToken<'ast>),
}

struct MappedSuffix<'ast> {
    closing: MappedClosing<'ast>,
    remaining: MappedSuffixLayout<'ast>,
}

enum MappedSuffixLayout<'ast> {
    Source(Span),
    Formatted {
        optional: Option<MappedModifier<'ast>>,
        annotation: Option<(MappedToken<'ast>, CommentBoundary<'ast>)>,
    },
}

enum MappedTail<'ast> {
    Source(Span),
    Formatted {
        before: CommentBoundary<'ast>,
        after: Option<CommentBoundary<'ast>>,
    },
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_mapped_type_body(
        &mut self,
        node: TsMappedType,
        body_opening: BodyOpening,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let content = Span::new(span.start + 1, span.end - 1);
        let key = node.key(ast);
        let key_span = key.span(ast);
        let prefix_span = Span::new(content.start, key_span.start);
        if self.has_suppression && self.source_content_mode(prefix_span) == ContentMode::Verbatim {
            // These leading runs select this real mapped node, including its body.
            self.format_remaining_verbatim(span, writer)?;
            return Ok(TypeOutput::closed());
        }
        let readonly = self.prepare_mapped_modifier(prefix_span, node.readonly(ast), "readonly")?;
        let opening_start = readonly
            .as_ref()
            .map_or(content.start, |modifier| modifier.keyword.span.end);
        let opening = self.prepare_mapped_token(Span::new(opening_start, key_span.start), "[")?;
        let after_open = self.prepare_comment_boundary(
            self.source_comments_in_range(Span::new(opening.span.end, key_span.start)),
            opening.span.end,
            key_span.start,
        );
        let first_token = readonly.as_ref().map_or(opening.span.start, |modifier| {
            modifier
                .sign
                .as_ref()
                .map_or(modifier.keyword.span.start, |sign| sign.span.start)
        });
        let head = self.prepare_mapped_head(prefix_span, readonly.as_ref(), opening.span);
        let key_head_binding = self.comment_boundary_binding(&after_open, key_span);
        let expand = self.preserve_object_break(content.start, first_token);
        let mut constraint = self.prepare_type(node.constraint(ast), ContentMode::Formatted);
        let mut remap = node
            .name_type(ast)
            .map(|node| self.prepare_type(node, ContentMode::Formatted));
        let mut value = node
            .type_annotation(ast)
            .map(|node| self.prepare_type(node, ContentMode::Formatted));
        // Suffix and following-boundary packets can select a whole header.
        // Resolve those owners before preparing any earlier header layout.
        let last_header = remap.as_mut().unwrap_or(&mut constraint);
        let suffix = self.prepare_mapped_suffix(node, last_header, &mut value, content.end);
        let remap = remap.map(|mut type_node| {
            let boundary = self.prepare_mapped_boundary(
                Span::new(
                    constraint.node.span(ast).end,
                    type_node.node.span(ast).start,
                ),
                MappedSeparator::As,
                None,
                &mut type_node,
            );
            if boundary
                .as_ref()
                .is_ok_and(|boundary| boundary.left_mode == ContentMode::Verbatim)
            {
                constraint.source_owner = Some(constraint.node);
            }
            (type_node, boundary)
        });
        let in_boundary = self.prepare_mapped_boundary(
            Span::new(key_span.end, constraint.node.span(ast).start),
            MappedSeparator::In,
            Some(key_span),
            &mut constraint,
        )?;
        let key_mode = in_boundary.left_mode;
        // Keep the original In, As, suffix error priority after owner resolution.
        let remap = remap
            .map(|(node, boundary)| boundary.map(|boundary| MappedBound { node, boundary }))
            .transpose()?;
        let (suffix, tail) = suffix?;
        let request = GroupRequest::from(expand);
        body_opening.group(writer, request, None, |writer| {
            writer.text("{");
            let closing_gap = writer.indent(|writer| {
                if let Some(head) = head {
                    FlatSeparator::space_if(self.options.bracket_spacing).write_breakable(writer);
                    self.format_mapped_head(head, writer)?;
                    if let Some(readonly) = readonly {
                        if let Some(sign) = readonly.sign {
                            writer.text(sign.text);
                        }
                        writer.text(readonly.keyword.text);
                        writer.space();
                    }
                } else {
                    if let Some(readonly) = readonly {
                        self.format_mapped_modifier(readonly, true, writer)?;
                    }
                    self.format_comment_boundary(&opening.leading.pending(&self.comments), writer)?;
                    opening.leading.line_constraint().write(
                        writer,
                        FlatSeparator::Space,
                        |writer| {
                            if node.readonly(ast) == TsMappedTypeModifier::None {
                                FlatSeparator::space_if(self.options.bracket_spacing)
                                    .write_breakable(writer);
                            } else {
                                writer.space();
                            }
                        },
                    );
                }
                writer.group(false, |writer| {
                    writer.text("[");
                    writer.indent(|writer| {
                        if matches!(key_head_binding, CommentBinding::Unbound) {
                            writer.soft_line();
                            self.format_comment_boundary_with_layout(
                                &after_open.pending(&self.comments),
                                CommentRunLayout::FlatLeading(key_span.start),
                                writer,
                            )?;
                        } else {
                            self.format_comment_boundary(
                                &after_open.pending(&self.comments),
                                writer,
                            )?;
                            after_open
                                .line_constraint()
                                .write_breakable(writer, FlatSeparator::Empty);
                        }
                        if key_mode == ContentMode::Verbatim {
                            self.format_verbatim(key_span, writer)?;
                        } else {
                            writer.text(ast.get_utf8(key.name(ast)));
                        }
                        let tail = self.format_mapped_boundary(
                            &in_boundary,
                            MappedSeparator::In,
                            constraint,
                            if remap.is_some() {
                                TypeContext::BeforeKeyword
                            } else {
                                TypeContext::Root
                            },
                            writer,
                        )?;
                        self.format_expression_tail(tail, writer)?;
                        if let Some(remap) = remap {
                            let tail = self.format_mapped_boundary(
                                &remap.boundary,
                                MappedSeparator::As,
                                remap.node,
                                TypeContext::Root,
                                writer,
                            )?;
                            self.format_expression_tail(tail, writer)?;
                        }
                        if let MappedClosing::Formatted(closing) = &suffix.closing {
                            self.format_comment_boundary(
                                &closing.leading.pending(&self.comments),
                                writer,
                            )?;
                        }
                        Ok::<_, FormatError>(())
                    })?;
                    match &suffix.closing {
                        MappedClosing::Source(span) => {
                            self.format_remaining_verbatim(*span, writer)
                        }
                        MappedClosing::Formatted(closing) => {
                            closing
                                .leading
                                .line_constraint()
                                .write_breakable(writer, FlatSeparator::Empty);
                            writer.text("]");
                            Ok(())
                        }
                    }
                })?;
                let (value_layout, annotation_after) = match suffix.remaining {
                    MappedSuffixLayout::Source(remaining) => {
                        self.format_remaining_verbatim(remaining, writer)?;
                        (TypeLayout::OpeningProvided, None)
                    }
                    MappedSuffixLayout::Formatted {
                        optional,
                        annotation,
                    } => {
                        if let Some(optional) = optional {
                            self.format_mapped_modifier(optional, false, writer)?;
                        }
                        if let Some((colon, after)) = annotation {
                            self.format_mapped_token(colon, FlatSeparator::Empty, writer)?;
                            (TypeLayout::Root, Some(after))
                        } else {
                            (TypeLayout::Root, None)
                        }
                    }
                };
                if let Some(value) = value {
                    let span = value.node.span(self.ast);
                    let layout = self.continuation_type_layout(span, value_layout);
                    let tail = if layout == TypeLayout::ContinuationRoot {
                        if let Some(after) = &annotation_after {
                            self.format_type_comment_gap(
                                &after.pending(&self.comments),
                                FlatSeparator::Space,
                                writer,
                            )?;
                        }
                        self.format_type_body_before_continuation(
                            span,
                            writer,
                            |formatter, writer| {
                                formatter.format_prepared_type_body(
                                    value,
                                    TypeContext::Root,
                                    layout,
                                    writer,
                                )
                            },
                        )?
                        .pending
                    } else {
                        match annotation_after {
                            Some(after) => self.format_prepared_type_after_comments(
                                value,
                                TypeContext::Root,
                                &after,
                                layout,
                                writer,
                            )?,
                            None => self.format_prepared_type_with_layout(
                                value,
                                TypeContext::Root,
                                layout,
                                writer,
                            )?,
                        }
                    };
                    self.format_expression_tail(tail, writer)?;
                }
                if let Some(tail) = tail {
                    self.format_mapped_tail(tail, writer)
                } else {
                    Ok(None)
                }
            })?;
            if let Some(gap) = closing_gap {
                gap.constraint()
                    .write(writer, FlatSeparator::Space, |writer| {
                        FlatSeparator::space_if(self.options.bracket_spacing)
                            .write_breakable(writer)
                    });
            }
            writer.text("}");
            Ok(TypeOutput::closed())
        })
    }

    fn prepare_mapped_token(
        &self,
        gap: Span,
        text: &'static str,
    ) -> Result<MappedToken<'ast>, FormatError> {
        let Some(start) = self.find_source_token(gap, text) else {
            return Err(FormatError::unsupported(
                "mapped type punctuation",
                None,
                gap,
            ));
        };
        let span = Span::new(start, start + text.len() as u32);
        let leading = self.prepare_comment_boundary(
            self.source_comments_in_range(Span::new(gap.start, start)),
            gap.start,
            start,
        );
        Ok(MappedToken {
            span,
            text,
            leading,
        })
    }

    fn prepare_mapped_head(
        &self,
        span: Span,
        readonly: Option<&MappedModifier<'ast>>,
        opening: Span,
    ) -> Option<MappedHead<'ast>> {
        let span = Span::new(span.start, opening.start);
        let comments = self.source_comments_in_range(span);
        if !matches!(
            self.comment_binding(comments, span, None),
            CommentBinding::Unbound
        ) {
            return None;
        }
        let breaks_after_last = comments.last().is_some_and(|comment| {
            let next = readonly.map_or(opening.start, |modifier| {
                modifier
                    .sign
                    .as_ref()
                    .map(|sign| sign.span.start)
                    .into_iter()
                    .chain([modifier.keyword.span.start, opening.start])
                    .find(|&start| start >= comment.span.end)
                    .unwrap_or(opening.start)
            });
            comment.kind == swc_next_ecma_ast::CommentKind::Line
                || self.line_breaks(comment.span.end, next) != 0
        });
        Some(MappedHead {
            comments,
            breaks_after_last,
        })
    }

    fn format_mapped_head(
        &mut self,
        head: MappedHead<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let comments = self.comments.claim_pending(head.comments)?;
        let Some((last, rest)) = comments.split_last() else {
            return Ok(());
        };
        self.format_comment_run(rest, CommentRunLayout::Lines, writer)?;
        if !rest.is_empty() {
            writer.hard_line();
        }
        let last = std::slice::from_ref(last);
        if head.breaks_after_last {
            self.format_comment_run(last, CommentRunLayout::Source, writer)?;
            writer.hard_line();
            Ok(())
        } else {
            writer.group(false, |writer| {
                self.format_comment_run(last, CommentRunLayout::Source, writer)?;
                writer.line();
                Ok(())
            })
        }
    }

    fn prepare_mapped_modifier(
        &self,
        gap: Span,
        modifier: TsMappedTypeModifier,
        keyword: &'static str,
    ) -> Result<Option<MappedModifier<'ast>>, FormatError> {
        let sign = match modifier {
            TsMappedTypeModifier::None => return Ok(None),
            TsMappedTypeModifier::True => None,
            TsMappedTypeModifier::Plus => Some(self.prepare_mapped_token(gap, "+")?),
            TsMappedTypeModifier::Minus => Some(self.prepare_mapped_token(gap, "-")?),
        };
        let start = sign.as_ref().map_or(gap.start, |sign| sign.span.end);
        let keyword = self.prepare_mapped_token(Span::new(start, gap.end), keyword)?;
        Ok(Some(MappedModifier { sign, keyword }))
    }

    fn prepare_mapped_boundary(
        &self,
        gap: Span,
        separator: MappedSeparator,
        key: Option<Span>,
        right: &mut PreparedType,
    ) -> Result<MappedBoundary<'ast>, FormatError> {
        let comments = self.source_comments_in_range(gap);
        let text = separator.text();
        let Some(start) = self.find_token(gap, comments, text) else {
            return Err(FormatError::unsupported("mapped type boundary", None, gap));
        };
        let operator = Span::new(start, start + text.len() as u32);
        let split = comments.partition_point(|comment| comment.span.end <= start);
        let (before, after) = comments.split_at(split);
        let mut suppressed_head = None;
        let (left_mode, preceding_packet) =
            if self.has_suppression && self.content_mode(comments) == ContentMode::Verbatim {
                let attachment = self.type_attachment_head(right.node);
                let (left_mode, preceding_packet) =
                    self.mapped_suppression(comments, operator, key, right, &attachment);
                self.finalize_type_head(right, &attachment, comments);
                if left_mode == ContentMode::Formatted {
                    suppressed_head = self.prepare_suppressed_type_head(
                        *right,
                        &attachment,
                        gap,
                        before,
                        after,
                        SuppressedTypeHeadRole::MappedBoundary,
                    );
                }
                (left_mode, preceding_packet)
            } else {
                (ContentMode::Formatted, None)
            };
        let layout = if let Some(packet) = preceding_packet {
            MappedBoundaryLayout::Preceding(packet)
        } else if let Some(head) = suppressed_head {
            MappedBoundaryLayout::Suppressed(head)
        } else if left_mode == ContentMode::Verbatim || right.source_owner.is_some() {
            MappedBoundaryLayout::Source {
                span: gap,
                spacing: SourceKeywordSpacing::new(gap, operator)
                    .with_copied_left(left_mode == ContentMode::Verbatim),
            }
        } else {
            MappedBoundaryLayout::Formatted {
                before: self.prepare_comment_boundary(before, gap.start, operator.start),
                after: self.prepare_comment_boundary(after, operator.end, gap.end),
            }
        };
        Ok(MappedBoundary { left_mode, layout })
    }

    fn mapped_suppression(
        &self,
        comments: &'ast [Comment],
        operator: Span,
        key: Option<Span>,
        right: &mut PreparedType,
        attachment: &TypeAttachmentHead,
    ) -> (ContentMode, Option<MappedPrecedingBoundary<'ast>>) {
        let split = comments.partition_point(|comment| comment.span.end <= operator.start);
        let (before, after) = comments.split_at(split);
        let mut left_mode = ContentMode::Formatted;
        let before_head = self.prepare_type_suppression_head(attachment, before);
        for (run, position) in self.suppressed_comment_runs(before, operator.start) {
            let selection = self.prepare_type_suppression_run(
                attachment,
                before_head,
                run,
                position,
                super::TypeSuppressionContext::TypeBoundary,
            );
            selection.retain_source_head(right, self.ast);
            if !matches!(position, SuppressionPosition::OwnLine)
                && let Some(owner) = key
                && let Some((packet, after)) = self.prepare_type_operator_boundary(
                    comments,
                    run,
                    owner,
                    right,
                    &selection,
                    TypeOperatorSlot::new(operator, LineConstraint::Unconstrained),
                )
            {
                return (
                    ContentMode::Verbatim,
                    Some(MappedPrecedingBoundary { packet, after }),
                );
            }
            if matches!(position, SuppressionPosition::OwnLine) {
                self.select_type_head_with_attachment(right, attachment, position);
            } else {
                left_mode = ContentMode::Verbatim;
            }
        }
        let after_head = self.prepare_type_suppression_head(attachment, after);
        for (run, position) in self.suppressed_comment_runs(after, right.node.span(self.ast).start)
        {
            let selection = self.prepare_type_suppression_run(
                attachment,
                after_head,
                run,
                position,
                super::TypeSuppressionContext::TypeBoundary,
            );
            let end_of_line = matches!(position, SuppressionPosition::EndOfLine);
            let selected = selection.target();
            selection.retain_source_head(right, self.ast);
            // Prettier's mapped EOL ownership differs for real compound types.
            // A leading singleton token alone does not make this a compound.
            let compound_conflict = end_of_line
                && match self.ast.ts_type_data(attachment.node) {
                    TsTypeData::TsUnionType(node) => node.types(self.ast).len() > 1,
                    TsTypeData::TsIntersectionType(node) => node.types(self.ast).len() > 1,
                    _ => false,
                };
            if !compound_conflict
                && let Some(owner) = key
                && let Some((packet, after)) = self.prepare_type_operator_boundary(
                    comments,
                    run,
                    owner,
                    right,
                    &selection,
                    TypeOperatorSlot::new(operator, LineConstraint::Unconstrained),
                )
            {
                return (
                    ContentMode::Verbatim,
                    Some(MappedPrecedingBoundary { packet, after }),
                );
            }
            if selected.preceding() {
                left_mode = ContentMode::Verbatim;
            }
            if !selected.following() {
                continue;
            }
            self.select_type_head_with_attachment(right, attachment, position);
        }
        (left_mode, None)
    }

    fn prepare_mapped_suffix(
        &self,
        node: TsMappedType,
        header: &mut PreparedType,
        value: &mut Option<PreparedType>,
        content_end: u32,
    ) -> Result<(MappedSuffix<'ast>, Option<MappedTail<'ast>>), FormatError> {
        let ast = self.ast;
        let header_end = header.node.span(ast).end;
        let end = value
            .as_ref()
            .map_or(content_end, |value| value.node.span(ast).start);
        let span = Span::new(header_end, end);
        let comments = self.source_comments_in_range(span);
        let Some(closing_start) = self.find_token(span, comments, "]") else {
            return Err(FormatError::unsupported(
                "mapped type closing bracket",
                None,
                span,
            ));
        };
        let closing_span = Span::new(closing_start, closing_start + 1);
        let source = self.has_suppression && self.content_mode(comments) == ContentMode::Verbatim;
        let colon = if let Some(value) = value {
            let colon_gap = Span::new(closing_span.end, end);
            let Some(colon_start) =
                self.find_token(colon_gap, comments, MappedSeparator::Colon.text())
            else {
                return Err(FormatError::unsupported(
                    "mapped type annotation colon",
                    None,
                    colon_gap,
                ));
            };
            let colon = Span::new(colon_start, colon_start + 1);
            if source {
                let attachment = self.type_attachment_head(value.node);
                if self
                    .mapped_suppression(comments, colon, None, value, &attachment)
                    .0
                    == ContentMode::Verbatim
                {
                    header.source_owner = Some(header.node);
                }
                let tail = self
                    .prepare_mapped_tail(Span::new(value.node.span(ast).end, content_end), value);
                self.finalize_type_head(value, &attachment, comments);
                return Ok((
                    MappedSuffix {
                        closing: self.prepare_mapped_source_closing(header_end, closing_span, span),
                        remaining: MappedSuffixLayout::Source(Span::new(closing_span.end, end)),
                    },
                    Some(tail),
                ));
            }
            Some(colon)
        } else {
            if source {
                header.source_owner = Some(header.node);
                return Ok((
                    MappedSuffix {
                        closing: self.prepare_mapped_source_closing(header_end, closing_span, span),
                        remaining: MappedSuffixLayout::Source(Span::new(closing_span.end, end)),
                    },
                    None,
                ));
            }
            None
        };
        let mut closing = MappedToken {
            span: closing_span,
            text: "]",
            leading: self.prepare_comment_boundary(
                self.source_comments_in_range(Span::new(header_end, closing_span.start)),
                header_end,
                closing_span.start,
            ),
        };
        let modifier_end = colon.as_ref().map_or(end, |colon| colon.start);
        let mut optional = self.prepare_mapped_modifier(
            Span::new(closing_span.end, modifier_end),
            node.optional(ast),
            "?",
        )?;
        let suffix_end = optional
            .as_ref()
            .map_or(closing_span.end, |optional| optional.keyword.span.end);
        let key_tail_span = Span::new(header_end, modifier_end);
        let key_tail_comments = self.source_comments_in_range(key_tail_span);
        let relocate_key_tail = matches!(
            self.comment_binding(key_tail_comments, key_tail_span, None),
            CommentBinding::Unbound
        );
        if relocate_key_tail {
            let next = key_tail_comments
                .last()
                .map_or(closing_span.start, |comment| {
                    if comment.span.end <= closing_span.start {
                        closing_span.start
                    } else {
                        modifier_end
                    }
                });
            closing.leading = self.prepare_comment_boundary(key_tail_comments, header_end, next);
            if let Some(optional) = &mut optional {
                if let Some(sign) = &mut optional.sign {
                    sign.leading =
                        self.prepare_comment_boundary(&[], sign.span.start, sign.span.start);
                }
                optional.keyword.leading = self.prepare_comment_boundary(
                    &[],
                    optional.keyword.span.start,
                    optional.keyword.span.start,
                );
            }
        }
        let annotation = colon.map(|colon| {
            let leading_start = if relocate_key_tail {
                colon.start
            } else {
                suffix_end
            };
            let leading = self.prepare_comment_boundary(
                self.source_comments_in_range(Span::new(leading_start, colon.start)),
                leading_start,
                colon.start,
            );
            let after = self.prepare_comment_boundary(
                self.source_comments_in_range(Span::new(colon.end, end)),
                colon.end,
                end,
            );
            (
                MappedToken {
                    span: colon,
                    text: ":",
                    leading,
                },
                after,
            )
        });
        let tail = if let Some(value) = value {
            self.prepare_mapped_tail(Span::new(value.node.span(ast).end, content_end), value)
        } else {
            let owned_end = if relocate_key_tail {
                key_tail_comments
                    .last()
                    .map_or(suffix_end, |comment| suffix_end.max(comment.span.end))
            } else {
                suffix_end
            };
            self.prepare_mapped_tail(Span::new(owned_end, content_end), header)
        };
        Ok((
            MappedSuffix {
                closing: MappedClosing::Formatted(closing),
                remaining: MappedSuffixLayout::Formatted {
                    optional,
                    annotation,
                },
            },
            Some(tail),
        ))
    }

    fn prepare_mapped_source_closing(
        &self,
        header_end: u32,
        closing: Span,
        suffix: Span,
    ) -> MappedClosing<'ast> {
        let gap = Span::new(header_end, closing.start);
        let comments = self.source_comments_in_range(gap);
        if !comments.is_empty()
            || self.diagnostic_range_is_sensitive(suffix)
            || self.line_breaks(header_end, closing.start) >= 2
        {
            return MappedClosing::Source(Span::new(header_end, closing.end));
        }
        // A later source packet does not own an unoccupied closing boundary.
        MappedClosing::Formatted(MappedToken {
            span: closing,
            text: "]",
            leading: self.prepare_comment_boundary(comments, header_end, closing.start),
        })
    }

    fn prepare_mapped_tail(&self, span: Span, owner: &mut PreparedType) -> MappedTail<'ast> {
        let comments = self.source_comments_in_range(span);
        if self.has_suppression && self.content_mode(comments) == ContentMode::Verbatim {
            owner.source_owner = Some(owner.node);
            return MappedTail::Source(span);
        }
        let terminator = self
            .find_token(span, comments, ";")
            .or_else(|| self.find_token(span, comments, ","));
        let Some(start) = terminator else {
            return MappedTail::Formatted {
                before: self.prepare_comment_boundary(comments, span.start, span.end),
                after: None,
            };
        };
        let split = comments.partition_point(|comment| comment.span.end <= start);
        let (before, after) = comments.split_at(split);
        MappedTail::Formatted {
            before: self.prepare_comment_boundary(before, span.start, start),
            after: Some(self.prepare_comment_boundary(after, start + 1, span.end)),
        }
    }

    fn format_mapped_boundary(
        &mut self,
        boundary: &MappedBoundary<'ast>,
        separator: MappedSeparator,
        node: PreparedType,
        context: TypeContext,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        match &boundary.layout {
            MappedBoundaryLayout::Suppressed(head) => {
                writer.space();
                writer.text(separator.text());
                writer.space();
                return self
                    .format_suppressed_type_content(
                        node,
                        head,
                        context,
                        boundary.following_layout(),
                        writer,
                    )
                    .map(|output| output.pending);
            }
            MappedBoundaryLayout::Preceding(preceding) => {
                self.format_preceding_type_packet(&preceding.packet, writer)?;
                writer.space();
                writer.text(separator.text());
                let span = node.node.span(self.ast);
                let layout = self.continuation_type_layout(span, boundary.following_layout());
                return self
                    .format_type_body_before_continuation(span, writer, |formatter, writer| {
                        formatter
                            .format_prepared_type_after_comments(
                                node,
                                context,
                                &preceding.after,
                                layout,
                                writer,
                            )
                            .map(TypeOutput::from_pending)
                    })
                    .map(|output| output.pending);
            }
            MappedBoundaryLayout::Source { span, spacing } => {
                spacing.write(writer, |writer| self.format_source_gap(*span, writer))
            }
            MappedBoundaryLayout::Formatted { before, after } => {
                self.format_type_comment_gap(
                    &before.pending(&self.comments),
                    FlatSeparator::Space,
                    writer,
                )?;
                writer.text(separator.text());
                self.format_type_comment_gap(
                    &after.pending(&self.comments),
                    FlatSeparator::Space,
                    writer,
                )
            }
        }?;
        let span = node.node.span(self.ast);
        let layout = self.continuation_type_layout(span, boundary.following_layout());
        self.format_type_body_before_continuation(span, writer, |formatter, writer| {
            formatter.format_prepared_type_body(node, context, layout, writer)
        })
        .map(|output| output.pending)
    }

    fn format_mapped_token(
        &mut self,
        token: MappedToken<'ast>,
        separator: FlatSeparator,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_type_comment_gap(&token.leading.pending(&self.comments), separator, writer)?;
        writer.text(token.text);
        Ok(())
    }

    fn format_mapped_modifier(
        &mut self,
        modifier: MappedModifier<'ast>,
        body_start: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let first = modifier
            .sign
            .as_ref()
            .map_or(&modifier.keyword, |sign| sign);
        self.format_comment_boundary(&first.leading.pending(&self.comments), writer)?;
        first
            .leading
            .line_constraint()
            .write(writer, FlatSeparator::Empty, |writer| {
                if body_start {
                    FlatSeparator::space_if(self.options.bracket_spacing).write_breakable(writer);
                }
            });
        if let Some(sign) = modifier.sign {
            writer.text(sign.text);
            self.format_mapped_token(modifier.keyword, FlatSeparator::Empty, writer)
        } else {
            writer.text(modifier.keyword.text);
            Ok(())
        }
    }

    fn format_mapped_tail(
        &mut self,
        tail: MappedTail<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<CommentGap>, FormatError> {
        let (before, after) = match tail {
            MappedTail::Source(span) => {
                self.format_remaining_verbatim(span, writer)?;
                return Ok(None);
            }
            MappedTail::Formatted { before, after } => (before, after),
        };
        let closing = after.as_ref().unwrap_or(&before).gap();
        let separator = Self::type_member_separator_at_close(
            MemberSeparator::select(
                MemberBody::TypeLiteral,
                self.options.semicolons,
                false,
                false,
            ),
            closing,
        );
        if after.is_none() {
            separator.write(writer);
        }
        self.format_comment_boundary(&before.pending(&self.comments), writer)?;
        if let Some(after) = after {
            before
                .line_constraint()
                .write(writer, FlatSeparator::Empty, |_| {});
            separator.write(writer);
            self.format_comment_boundary(&after.pending(&self.comments), writer)?;
        }
        Ok(Some(closing))
    }

    pub(super) fn mapped_type_requires_break(&self, node: TsMappedType) -> bool {
        let ast = self.ast;
        let start = node.span(ast).start + 1;
        let prefix = Span::new(start, node.key(ast).span(ast).start);
        // Select the same first token as the real prefix; absent modifiers do
        // not become syntax merely because their text occurs in the source.
        let token = match node.readonly(ast) {
            TsMappedTypeModifier::None => "[",
            TsMappedTypeModifier::True => "readonly",
            TsMappedTypeModifier::Plus => "+",
            TsMappedTypeModifier::Minus => "-",
        };
        self.find_source_token(prefix, token)
            .is_none_or(|first| self.preserve_object_break(start, first))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ContentMode, GetSpan, MappedBoundaryLayout, MappedClosing, MappedSeparator, Span,
        TsTypeData,
    };
    use crate::formatter::test_support::{
        assert_output_after_claims, check_each_claim, with_asserted_type, with_first_statement,
    };

    #[test]
    fn mapped_key_ownership() {
        assert_output_after_claims(
            "value as { [K in /* prettier-ignore */ N . Keys]: V };",
            "N . Keys",
        );
        assert_output_after_claims(
            "value as { [K in Keys as /* prettier-ignore */ N . Alias]: V };",
            "N . Alias",
        );
        assert_output_after_claims(
            "value as { [K /* in */ in N . Keys as N . Alias]: V };",
            "N.Keys as N.Alias",
        );
    }

    #[test]
    fn mapped_value_ownership() {
        assert_output_after_claims(
            "value as { [K in Keys]: /* prettier-ignore */ N . Value };",
            "N . Value",
        );
        assert_output_after_claims(
            "value as { [K in Keys /* ] */]: /* prettier-ignore */ N . Value };",
            "N . Value",
        );
        assert_output_after_claims(
            "value as { [K in Keys]: N . Value /* prettier-ignore */; };",
            "N . Value",
        );
        assert_output_after_claims(
            "value as { /* prettier-ignore */ [ K in Keys ]:  Value };",
            "[ K in Keys ]:  Value",
        );
    }

    #[test]
    fn mapped_annotation_layout() {
        assert_output_after_claims("type Map = { [K in Keys]: // note\n Value };", "\n  Value");

        assert_output_after_claims(
            "type Map = { [K in Keys] /* @__PURE__ */ // note\n: Value };",
            "\n  : Value",
        );

        assert_output_after_claims("type Map = { [K in Keys]: // note\n A | B };", "]:\n");
    }

    #[test]
    fn mapped_delimiters() {
        let source = "value as { /* [ */ [K in Keys]: Value };";
        with_first_statement(source, |formatter, _| {
            let gap = Span::new(
                source.find('{').unwrap() as u32 + 1,
                source.find('K').unwrap() as u32,
            );
            let opening = source.rfind('[').unwrap() as u32;
            assert_eq!(
                formatter.prepare_mapped_token(gap, "[").unwrap().span.start,
                opening
            );
            formatter.comments.claim(formatter.ast.comments()).unwrap();
            let token = formatter.prepare_mapped_token(gap, "[").unwrap();
            assert_eq!(token.span.start, opening);
            assert_eq!(token.leading.comments(), formatter.ast.comments());
            assert!(token.leading.pending(&formatter.comments).is_empty());
        });
    }

    fn mapped_prefix_after_claims(source: &str) -> Option<bool> {
        with_first_statement(source, |formatter, _| {
            let start = source.find('{').unwrap() as u32 + 1;
            let opening = source.find('[').unwrap() as u32;
            let prefix = Span::new(start, opening + 1);
            check_each_claim(formatter, |formatter| {
                formatter
                    .prepare_mapped_head(prefix, None, Span::new(opening, opening + 1))
                    .map(|head| head.breaks_after_last)
            })
        })
    }

    #[test]
    fn mapped_prefix_layout() {
        assert_eq!(
            mapped_prefix_after_claims("value as { /* note */\n[K in Keys]: Value };"),
            Some(true)
        );
        assert_eq!(
            mapped_prefix_after_claims("value as { /* @__PURE__ */ [K in Keys]: Value };"),
            None
        );
    }

    #[test]
    fn mapped_key_suffix_layout() {
        with_asserted_type(
            "value as { [K in Keys] // note\n?: Value };",
            |formatter, node| {
                let ast = formatter.ast;
                let TsTypeData::TsMappedType(mapped) = ast.ts_type_data(node) else {
                    panic!("expected a mapped type");
                };
                let content_end = mapped.span(ast).end - 1;
                assert!(check_each_claim(formatter, |formatter| {
                    let mut constraint =
                        formatter.prepare_type(mapped.constraint(ast), ContentMode::Formatted);
                    let mut value = mapped
                        .type_annotation(ast)
                        .map(|node| formatter.prepare_type(node, ContentMode::Formatted));
                    let (plan, _) = formatter
                        .prepare_mapped_suffix(mapped, &mut constraint, &mut value, content_end)
                        .unwrap();
                    let MappedClosing::Formatted(closing) = plan.closing else {
                        panic!("expected a formatted bracket");
                    };
                    closing.leading.gap().requires_line()
                }));
            },
        );
    }

    #[test]
    fn mapped_operator_layout() {
        with_asserted_type(
            "value as { [K in // note\nKeys]: Value };",
            |formatter, node| {
                let ast = formatter.ast;
                let TsTypeData::TsMappedType(mapped) = ast.ts_type_data(node) else {
                    panic!("expected a mapped type");
                };
                let key = mapped.key(ast).span(ast);
                let constraint = mapped.constraint(ast);
                let gap = Span::new(key.end, constraint.span(ast).start);
                assert!(check_each_claim(formatter, |formatter| {
                    let mut right = formatter.prepare_type(constraint, ContentMode::Formatted);
                    let plan = formatter
                        .prepare_mapped_boundary(gap, MappedSeparator::In, Some(key), &mut right)
                        .unwrap();
                    let MappedBoundaryLayout::Formatted { after, .. } = plan.layout else {
                        panic!("expected a formatted operator");
                    };
                    after.gap().requires_line()
                }));
            },
        );
    }

    #[test]
    fn mapped_terminator_layout() {
        with_asserted_type(
            "value as { [K in Keys]: Value; // tail\n };",
            |formatter, node| {
                let ast = formatter.ast;
                let TsTypeData::TsMappedType(mapped) = ast.ts_type_data(node) else {
                    panic!("expected a mapped type");
                };
                let value = mapped.type_annotation(ast).unwrap();
                let gap = Span::new(value.span(ast).end, mapped.span(ast).end - 1);
                assert!(check_each_claim(formatter, |formatter| {
                    let mut value = formatter.prepare_type(value, ContentMode::Formatted);
                    let super::MappedTail::Formatted {
                        after: Some(after), ..
                    } = formatter.prepare_mapped_tail(gap, &mut value)
                    else {
                        panic!("expected a formatted terminator");
                    };
                    after.gap().requires_line()
                }));
            },
        );
    }
}
