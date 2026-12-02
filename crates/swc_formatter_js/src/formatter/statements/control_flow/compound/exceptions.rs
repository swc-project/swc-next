//! Try blocks, catch bindings, and finally boundaries retain distinct owners.

use super::{CompoundBlock, CompoundGap, Formatter, GapLayout};
use crate::formatter::bindings::{BindingGroup, PreparedAnnotatedBinding};
use crate::formatter::comments::CommentRunLayout;
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::statements::{EmptyBlock, StatementBoundary};
use crate::formatter::suppression::{ContentMode, DelimitedFollowing, SuppressionPosition};
use crate::{FormatError, document::Writer};
use swc_next_ecma_ast::{
    BindingPattern, CatchClause, Comment, CommentKind, GetSpan, Span, TryStatement,
    TsTypeAnnotation,
};

enum CatchBinding<'ast> {
    Plain(PlainCatchBinding<'ast>),
    Annotated(AnnotatedCatchBinding<'ast>),
}

struct PlainCatchBinding<'ast> {
    pattern: BindingPattern,
    mode: ContentMode,
    opening: u32,
    closing: u32,
    head: CompoundGap<'ast>,
    tail: CompoundGap<'ast>,
    before_opening: &'ast [Comment],
    leading: &'ast [Comment],
    expanded: bool,
}

/// Direct parameter comments decide the catch parentheses' layout. Inner type
/// comments remain with the prepared annotation and never expand this owner.
struct AnnotatedCatchBinding<'ast> {
    binding: PreparedAnnotatedBinding<'ast>,
    head: CatchParameterHead<'ast>,
    tail: CatchParameterTail<'ast>,
    body_head: CompoundGap<'ast>,
    expanded: bool,
}

enum CatchParameterHead<'ast> {
    Parameter {
        comments: &'ast [Comment],
        opening: Span,
        end: u32,
    },
    Source(Span),
}

enum CatchParameterTail<'ast> {
    Parameter {
        comments: &'ast [Comment],
        closing: Span,
        start: u32,
    },
    Source(Span),
}

struct PreparedCatch<'ast> {
    node: CatchClause,
    head: Option<CatchHead<'ast>>,
}

struct FinallyBoundary<'ast> {
    keyword: Span,
    before: CompoundGap<'ast>,
    after: CompoundGap<'ast>,
}

struct CatchHead<'ast> {
    binding: Option<CatchBinding<'ast>>,
    body_head: CompoundGap<'ast>,
    body: CompoundBlock<'ast>,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter::statements) fn format_try_statement(
        &mut self,
        node: TryStatement,
        writer: &mut Writer<'ast>,
    ) -> Result<StatementBoundary, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        if let Some(handler) = node.handler(ast)
            && let Some(parameter) = handler.param(ast)
        {
            let head = Span::new(handler.span(ast).start + 5, parameter.span(ast).start);
            if self.has_comment_directive_in(head) {
                self.format_verbatim(span, writer)?;
                return Ok(StatementBoundary::SourceEnd {
                    end: span.end,
                    has_terminator: false,
                });
            }
        }
        let mut body = CompoundBlock::new(node.block(ast), EmptyBlock::Expanded);
        let head = self.exception_gap(Span::new(span.start + 3, body.node.span(ast).start));
        self.prepare_block_head(head, &mut body);
        let handler = node.handler(ast);
        let mut finalizer = node
            .finalizer(ast)
            .map(|body| CompoundBlock::new(body, EmptyBlock::Expanded));
        let catch_gap = handler.map(|handler| {
            self.exception_gap(Span::new(body.node.span(ast).end, handler.span(ast).start))
        });
        let mut handler_mode = ContentMode::Formatted;
        let mut handler_first = ContentMode::Formatted;
        if let Some(gap) = catch_gap
            && gap.has_suppression()
        {
            for position in self.suppression_positions(gap.comments, gap.span.end) {
                match position {
                    SuppressionPosition::Inline => handler_mode = ContentMode::Verbatim,
                    SuppressionPosition::EndOfLine | SuppressionPosition::OwnLine => {
                        handler_first = ContentMode::Verbatim
                    }
                }
            }
        }
        let finally_head = finalizer
            .as_ref()
            .map(|finalizer| {
                let start =
                    handler.map_or(body.node.span(ast).end, |handler| handler.span(ast).end);
                self.prepare_finally(Span::new(start, finalizer.node.span(ast).start))
            })
            .transpose()?;
        // The next clause can share a directive line with the last statement
        // of this block, even when the directive belongs to a nested statement.
        if let Some(following) = handler
            .map(|handler| handler.span(ast).start + 5)
            .or_else(|| finally_head.as_ref().map(|head| head.keyword.end))
        {
            body.control_header = Some(Span::new(span.start, following));
        }
        if let (Some(boundary), Some(finalizer)) = (finally_head.as_ref(), finalizer.as_mut()) {
            finalizer.control_header =
                Some(Span::new(boundary.keyword.start, boundary.keyword.end));
            if boundary.before.has_suppression() {
                for position in
                    self.suppression_positions(boundary.before.comments, boundary.before.span.end)
                {
                    match position {
                        SuppressionPosition::Inline => {
                            if handler.is_some() {
                                handler_mode = ContentMode::Verbatim;
                            } else {
                                body.mode = ContentMode::Verbatim;
                            }
                        }
                        SuppressionPosition::EndOfLine | SuppressionPosition::OwnLine => {
                            self.protect_block_first(finalizer)
                        }
                    }
                }
            }
            self.prepare_block_head(boundary.after, finalizer);
        }
        let handler = handler
            .map(|handler| {
                self.prepare_catch(
                    handler,
                    handler_mode,
                    handler_first,
                    finally_head.as_ref().map(|head| head.keyword.end),
                )
            })
            .transpose()?;
        writer.text("try");
        self.format_compound_gap(head, FlatSeparator::Space, Writer::space, writer)?;
        self.format_compound_block_part(body, writer)?;
        if let (Some(gap), Some(handler)) = (catch_gap, handler) {
            self.format_compound_gap(gap, FlatSeparator::Space, Writer::space, writer)?;
            self.format_catch(handler, writer)?;
        }
        if let (Some(boundary), Some(finalizer)) = (finally_head, finalizer) {
            self.format_compound_gap(boundary.before, FlatSeparator::Space, Writer::space, writer)?;
            writer.text(self.source(boundary.keyword));
            self.format_compound_gap(boundary.after, FlatSeparator::Space, Writer::space, writer)?;
            self.format_compound_block_part(finalizer, writer)?;
        }
        Ok(StatementBoundary::SourceEnd {
            end: span.end,
            has_terminator: false,
        })
    }

    fn prepare_finally(&self, gap: Span) -> Result<FinallyBoundary<'ast>, FormatError> {
        let Some(start) = self.find_source_token(gap, "finally") else {
            return Err(FormatError::unsupported(
                "finally keyword boundary",
                None,
                gap,
            ));
        };
        let keyword = Span::new(start, start + 7);
        Ok(FinallyBoundary {
            keyword,
            before: self.exception_gap(Span::new(gap.start, keyword.start)),
            after: self.exception_gap(Span::new(keyword.end, gap.end)),
        })
    }

    fn exception_gap(&self, span: Span) -> CompoundGap<'ast> {
        let mut gap = self.compound_gap(span);
        if !gap.retains_source()
            && !gap.comments.is_empty()
            && (self.has_line_directive_in(span) || self.lint_line_intersects(span))
        {
            gap.layout = GapLayout::LintLines;
        }
        gap
    }

    fn prepare_catch(
        &self,
        node: CatchClause,
        mode: ContentMode,
        incoming_first: ContentMode,
        following_keyword_end: Option<u32>,
    ) -> Result<PreparedCatch<'ast>, FormatError> {
        if mode == ContentMode::Verbatim {
            return Ok(PreparedCatch { node, head: None });
        }
        let ast = self.ast;
        let keyword_end = node.span(ast).start + 5;
        let mut body = CompoundBlock::new(
            node.body(ast),
            if following_keyword_end.is_some() {
                EmptyBlock::Expanded
            } else {
                EmptyBlock::Compact
            },
        );
        let body_start = body.node.span(ast).start;
        body.control_header = Some(Span::new(
            node.span(ast).start,
            following_keyword_end.unwrap_or(keyword_end),
        ));
        let binding = if let Some(pattern) = node.param(ast) {
            if let Some(annotation) = node.type_annotation(ast) {
                Some(CatchBinding::Annotated(
                    self.prepare_annotated_catch_binding(
                        pattern,
                        annotation,
                        keyword_end,
                        &mut body,
                    )?,
                ))
            } else {
                let span = pattern.span(ast);
                let head = self.compound_gap(Span::new(keyword_end, span.start));
                let tail = self.compound_gap(Span::new(span.end, body_start));
                let Some(opening) = self.find_token(head.span, head.comments, "(") else {
                    return Err(FormatError::unsupported(
                        "catch opening boundary",
                        None,
                        head.span,
                    ));
                };
                let Some(closing) = self.find_token(tail.span, tail.comments, ")") else {
                    return Err(FormatError::unsupported(
                        "catch closing boundary",
                        None,
                        tail.span,
                    ));
                };
                let split = tail
                    .comments
                    .partition_point(|comment| comment.span.end <= closing);
                let (parameter_tail, after_close) = tail.comments.split_at(split);
                let mut mode = self.catch_binding_mode(span);
                if self.has_suppression {
                    if head.has_suppression()
                        || self.content_mode(parameter_tail) == ContentMode::Verbatim
                    {
                        mode = ContentMode::Verbatim;
                    }
                    for position in self.suppression_positions(after_close, body_start) {
                        match position {
                            SuppressionPosition::Inline => body.mode = ContentMode::Verbatim,
                            SuppressionPosition::EndOfLine | SuppressionPosition::OwnLine => {
                                mode = ContentMode::Verbatim
                            }
                        }
                    }
                }
                let head_split = head
                    .comments
                    .partition_point(|comment| comment.span.end <= opening);
                let before_opening = &head.comments[..head_split];
                let relocate = self
                    .comment_binding(before_opening, head.span, Some(span))
                    .allows_relocation(Some(span));
                let leading = if relocate {
                    head.comments
                } else {
                    &head.comments[head_split..]
                };
                let before_opening = if relocate { &[] } else { before_opening };
                let expanded = !head.has_suppression()
                    && !tail.has_suppression()
                    && (leading.iter().any(|comment| {
                        comment.kind == CommentKind::Line
                            || self.line_breaks(comment.span.end, span.start) != 0
                    }) || parameter_tail.iter().any(|comment| {
                        comment.kind == CommentKind::Line
                            || self.line_breaks(span.end, comment.span.start) != 0
                    }));
                Some(CatchBinding::Plain(PlainCatchBinding {
                    pattern,
                    mode,
                    opening,
                    closing,
                    head,
                    tail,
                    before_opening,
                    leading,
                    expanded,
                }))
            }
        } else {
            None
        };
        let body_head = self.exception_gap(Span::new(
            binding
                .as_ref()
                .map_or(keyword_end, |binding| match binding {
                    CatchBinding::Plain(binding) => binding.closing + 1,
                    CatchBinding::Annotated(_) => body_start,
                }),
            body_start,
        ));
        if binding.is_none() {
            self.prepare_block_head(body_head, &mut body);
        }
        if incoming_first == ContentMode::Verbatim {
            self.protect_block_first(&mut body);
        }
        Ok(PreparedCatch {
            node,
            head: Some(CatchHead {
                binding,
                body_head,
                body,
            }),
        })
    }

    fn prepare_annotated_catch_binding(
        &self,
        pattern: BindingPattern,
        annotation: TsTypeAnnotation,
        keyword_end: u32,
        body: &mut CompoundBlock<'ast>,
    ) -> Result<AnnotatedCatchBinding<'ast>, FormatError> {
        let span = Span::new(pattern.span(self.ast).start, annotation.span(self.ast).end);
        let body_start = body.node.span(self.ast).start;
        let head_span = Span::new(keyword_end, span.start);
        let tail_span = Span::new(span.end, body_start);
        let head_comments = self.source_comments_in_range(head_span);
        let tail_comments = self.source_comments_in_range(tail_span);
        let Some(opening) = self.find_token(head_span, head_comments, "(") else {
            return Err(FormatError::unsupported(
                "catch opening boundary",
                None,
                head_span,
            ));
        };
        let Some(closing) = self.find_token(tail_span, tail_comments, ")") else {
            return Err(FormatError::unsupported(
                "catch closing boundary",
                None,
                tail_span,
            ));
        };
        let before_close = tail_comments.partition_point(|comment| comment.span.end <= closing);
        let (parameter_tail, body_comments) = tail_comments.split_at(before_close);
        let mut mode = self.catch_binding_mode(span);
        if self.has_suppression {
            // Preserve the binding and block targets independently of the closing delimiter.
            let body_line = body_comments.partition_point(|comment| {
                self.source_line_breaks(comment.span.end, body_start) != 0
            });
            let (before_body_line, on_body_line) = body_comments.split_at(body_line);
            if self.content_mode(head_comments) == ContentMode::Verbatim
                || self.content_mode(parameter_tail) == ContentMode::Verbatim
                || self.content_mode(before_body_line) == ContentMode::Verbatim
            {
                mode = ContentMode::Verbatim;
            }
            if self.content_mode(on_body_line) == ContentMode::Verbatim {
                body.mode = ContentMode::Verbatim;
            }
        }
        let head = if self
            .comment_binding(head_comments, head_span, Some(span))
            .allows_relocation(Some(span))
        {
            CatchParameterHead::Parameter {
                comments: head_comments,
                opening: Span::new(opening, opening + 1),
                end: span.start,
            }
        } else {
            CatchParameterHead::Source(head_span)
        };
        let tail = if self
            .comment_binding(tail_comments, tail_span, Some(span))
            .allows_relocation(Some(span))
        {
            CatchParameterTail::Parameter {
                comments: parameter_tail,
                closing: Span::new(closing, closing + 1),
                start: span.end,
            }
        } else {
            CatchParameterTail::Source(tail_span)
        };
        let expanded = matches!(head, CatchParameterHead::Parameter { .. })
            && matches!(tail, CatchParameterTail::Parameter { .. })
            && (head_comments.iter().any(|comment| {
                comment.kind == CommentKind::Line
                    || self.source_line_breaks(comment.span.end, span.start) != 0
            }) || parameter_tail.iter().any(|comment| {
                comment.kind == CommentKind::Line
                    || self.source_line_breaks(span.end, comment.span.start) != 0
            }));
        let body_head = self.exception_gap(Span::new(
            if matches!(tail, CatchParameterTail::Source(_)) {
                body_start
            } else {
                closing + 1
            },
            body_start,
        ));
        // Whole binding Source includes its annotation and does not prepare a type.
        let binding = self.prepare_annotated_binding(
            pattern,
            span,
            None,
            Some(annotation),
            crate::formatter::types::generics::TypeArgumentOwner::Ordinary,
            mode,
        )?;
        Ok(AnnotatedCatchBinding {
            binding,
            head,
            tail,
            body_head,
            expanded,
        })
    }

    fn catch_binding_mode(&self, span: Span) -> ContentMode {
        // The binding and its body can share the covered catch line. The
        // pattern cannot expand out of it while the brace stays on that line.
        if self.lint_line_intersects(span) {
            ContentMode::Verbatim
        } else {
            ContentMode::Formatted
        }
    }

    fn format_annotated_catch_binding(
        &mut self,
        binding: AnnotatedCatchBinding<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let formatted_head = match binding.head {
            CatchParameterHead::Parameter {
                comments,
                opening,
                end,
            } => {
                writer.space();
                writer.text(self.source(opening));
                Some((comments, end))
            }
            CatchParameterHead::Source(span) => {
                let gap =
                    self.format_delimited_source_gap(span, DelimitedFollowing::Node, writer)?;
                gap.following.write(writer, FlatSeparator::Empty, |_| {});
                None
            }
        };
        let format_parameter = |writer: &mut Writer<'ast>| {
            if binding.expanded {
                writer.soft_line();
            }
            if let Some((comments, end)) = formatted_head {
                let comments = self.comments.claim_pending(comments)?;
                self.format_comment_run(comments, CommentRunLayout::Leading(end), writer)?;
            }
            let tail =
                self.format_annotated_binding(binding.binding, BindingGroup::Auto, true, writer)?;
            self.format_expression_tail(tail, writer)?;
            if let CatchParameterTail::Parameter {
                comments, start, ..
            } = binding.tail
            {
                let comments = self.comments.claim_pending(comments)?;
                self.format_comment_run(comments, CommentRunLayout::SourceAfter(start), writer)?;
            }
            Ok::<_, FormatError>(())
        };
        if binding.expanded {
            writer.indent(format_parameter)?;
        } else {
            format_parameter(writer)?;
        }
        match binding.tail {
            CatchParameterTail::Parameter { closing, .. } => {
                if binding.expanded {
                    writer.soft_line();
                }
                writer.text(self.source(closing));
                self.format_compound_gap(
                    binding.body_head,
                    FlatSeparator::Space,
                    Writer::space,
                    writer,
                )?;
            }
            CatchParameterTail::Source(span) => {
                let gap =
                    self.format_delimited_source_gap(span, DelimitedFollowing::Node, writer)?;
                gap.following
                    .write(writer, FlatSeparator::Space, Writer::space);
            }
        }
        Ok(())
    }

    fn format_catch(
        &mut self,
        handler: PreparedCatch<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let Some(handler) = handler.head else {
            return self.format_verbatim(handler.node.span(self.ast), writer);
        };
        writer.text("catch");
        if let Some(binding) = handler.binding {
            let binding = match binding {
                CatchBinding::Annotated(binding) => {
                    self.format_annotated_catch_binding(binding, writer)?;
                    return self.format_compound_block_part(handler.body, writer);
                }
                CatchBinding::Plain(binding) => binding,
            };
            writer.group(false, |writer| {
                if binding.head.has_suppression() {
                    self.format_compound_gap(
                        binding.head,
                        FlatSeparator::Empty,
                        Writer::soft_line,
                        writer,
                    )?;
                } else {
                    self.line_constraint(
                        binding.head.span.start,
                        binding
                            .before_opening
                            .first()
                            .map_or(binding.opening, |comment| comment.span.start),
                    )
                    .write(writer, FlatSeparator::Space, Writer::space);
                    let pending = self.comments.claim_pending(binding.before_opening)?;
                    self.format_comment_run(
                        pending,
                        CommentRunLayout::FlatLeading(binding.opening),
                        writer,
                    )?;
                    writer.text("(");
                }
                let span = binding.pattern.span(self.ast);
                let mut parameter = |writer: &mut Writer<'ast>| {
                    if !binding.head.has_suppression() {
                        if binding.expanded {
                            writer.soft_line();
                        }
                        let pending = self.comments.claim_pending(binding.leading)?;
                        self.format_comment_run(
                            pending,
                            CommentRunLayout::GroupedLeading(binding.head.span.end),
                            writer,
                        )?;
                    }
                    let tail = self.format_binding_pattern(
                        binding.pattern,
                        BindingGroup::Auto,
                        binding.mode,
                        writer,
                    )?;
                    if binding.tail.has_suppression() {
                        self.format_expression_tail(tail, writer)?;
                        Ok((span.end, false))
                    } else {
                        let tail = self
                            .capture_expression_tail(Span::new(span.end, binding.closing), tail)?;
                        let last = tail.as_ref().and_then(|tail| tail.comments.last());
                        let end = last.map_or(span.end, |comment| comment.span.end);
                        let line = last.is_some_and(|comment| comment.kind == CommentKind::Line);
                        self.format_expression_tail(tail, writer)?;
                        Ok::<_, FormatError>((end, line))
                    }
                };
                let (end, line) = if binding.expanded {
                    writer.indent(parameter)?
                } else {
                    parameter(writer)?
                };
                if binding.tail.has_suppression() {
                    self.format_compound_gap(
                        binding.tail,
                        FlatSeparator::Space,
                        Writer::space,
                        writer,
                    )?;
                } else {
                    self.line_constraint(end, binding.closing).write(
                        writer,
                        FlatSeparator::Empty,
                        |writer| {
                            if line {
                                writer.hard_line();
                            } else if binding.expanded {
                                writer.soft_line();
                            }
                        },
                    );
                    writer.text(")");
                    self.format_compound_gap(
                        handler.body_head,
                        FlatSeparator::Space,
                        Writer::space,
                        writer,
                    )?;
                }
                Ok::<_, FormatError>(())
            })?;
        } else {
            self.format_compound_gap(
                handler.body_head,
                FlatSeparator::Space,
                Writer::space,
                writer,
            )?;
        }
        self.format_compound_block_part(handler.body, writer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::{assert_output_after_claims, with_statement_claims};

    fn assert_binding_owner(source: &str, annotated: bool) {
        with_statement_claims(source, |f, stmt| {
            let swc_next_ecma_ast::StmtData::TryStatement(node) = f.ast.stmt_data(stmt) else {
                panic!()
            };
            let handler = f
                .prepare_catch(
                    node.handler(f.ast).unwrap(),
                    ContentMode::Formatted,
                    ContentMode::Formatted,
                    None,
                )
                .unwrap()
                .head
                .unwrap();
            assert!(handler.body.mode == ContentMode::Verbatim);
            match handler.binding.unwrap() {
                CatchBinding::Plain(binding) => {
                    assert!(!annotated);
                    assert_eq!(
                        binding.closing,
                        source.rfind(") /* prettier-ignore").unwrap() as u32
                    );
                }
                CatchBinding::Annotated(_) => assert!(annotated),
            }
        });
        assert_output_after_claims(source, "handle(  error  )");
    }

    #[test]
    fn catch_parameter_owners() {
        assert_binding_owner(
            "try {} catch /* ( */ (error /* ) */) /* prettier-ignore */ { handle(  error  ); }",
            false,
        );

        assert_binding_owner(
            "try {} catch /* ( */ (error: unknown /* ) */) /* prettier-ignore */ { handle(  error  ); }",
            true,
        );
    }

    #[test]
    fn finally_clause_owners() {
        let source = "try {} /* finally */ finally /* prettier-ignore */ { end(  x  ); }";
        with_statement_claims(source, |f, stmt| {
            let swc_next_ecma_ast::StmtData::TryStatement(node) = f.ast.stmt_data(stmt) else {
                panic!()
            };
            let before = node.block(f.ast).span(f.ast).end;
            let after = node.finalizer(f.ast).unwrap().span(f.ast).start;
            let boundary = f.prepare_finally(Span::new(before, after)).unwrap();
            assert_eq!(
                boundary.keyword.start,
                source.rfind("finally").unwrap() as u32
            );
            assert!(boundary.after.has_suppression());
        });
        assert_output_after_claims(source, "end(  x  )");
    }
}
