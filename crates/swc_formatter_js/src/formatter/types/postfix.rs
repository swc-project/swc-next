//! Type postfix delimiters and prefix operands retain their actual owners.

use swc_next_ecma_ast::{
    Comment, GetSpan, Span, TsArrayType, TsIndexedAccessType, TsJsDocNonNullableType,
    TsJsDocNullableType, TsType, TsTypeData, TsTypeOperator, TsTypeOperatorKind, TsTypeQuery,
    TsTypeQueryExprNameData,
};

use super::compound::{PendingTypeHead, PreparedTypeContent};
use super::context::{TypeContext, TypeEnclosure};
use super::generics::TypeArgumentOwner;
use super::{Formatter, PreparedType, TypeLayout, TypeOutput};
use crate::formatter::comments::{
    CommentBinding, CommentBoundary, CommentRunLayout, HeadGapPlacement,
};
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::{FormatError, document::Writer};

pub(super) enum TypePrefix<'ast> {
    Source {
        gap: Span,
        comments: &'ast [Comment],
    },
    Formatted(Span),
}

impl TypePrefix<'_> {
    pub(super) fn mode(&self) -> ContentMode {
        match self {
            Self::Source { .. } => ContentMode::Verbatim,
            Self::Formatted(_) => ContentMode::Formatted,
        }
    }

    pub(super) fn select_operand(&self, formatter: &Formatter<'_, '_>, operand: &mut PreparedType) {
        if let Self::Source { gap, comments } = self {
            formatter.select_type_head_comments(operand, comments, gap.end);
        }
    }
}

/// The opening bracket and its surrounding trivia belong to the postfix type.
struct TypeBracket<'ast> {
    span: Span,
    opening: u32,
    comments: &'ast [Comment],
    before_count: usize,
    mode: ContentMode,
}

impl<'ast> TypeBracket<'ast> {
    fn split(&self) -> (&'ast [Comment], &'ast [Comment]) {
        self.comments.split_at(self.before_count)
    }
}

struct PreparedIndex<'ast> {
    object: PreparedType,
    index: PreparedType,
    prefix: TypeBracket<'ast>,
    suffix: TypePrefix<'ast>,
}

struct PreparedArray<'ast> {
    element: PreparedType,
    suffix: TypeBracket<'ast>,
}

pub(super) enum JsDocTypeOwner {
    Nullable(TsJsDocNullableType),
    NonNullable(TsJsDocNonNullableType),
}

pub(super) enum PostfixTypeOwner {
    Array(TsArrayType),
    Indexed(TsIndexedAccessType),
}

pub(super) struct PreparedPostfixType<'ast> {
    data: TsTypeData,
    operand: PostfixOperand<'ast>,
    suffix: PostfixSuffix<'ast>,
}

enum PostfixOperand<'ast> {
    Type(PreparedType),
    Prepared(Box<PreparedTypeContent<'ast>>),
}

enum PostfixSuffix<'ast> {
    Array(TypeBracket<'ast>),
    Indexed {
        index: PreparedType,
        prefix: TypeBracket<'ast>,
        suffix: TypePrefix<'ast>,
    },
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    fn type_bracket(&self, span: Span) -> Result<TypeBracket<'ast>, FormatError> {
        let (comments, opening, before_count) = if self.source(span) == "[" {
            (&[][..], span.start, 0)
        } else {
            let comments = self.source_comments_in_range(span);
            let Some(opening) = self.find_token(span, comments, "[") else {
                return Err(FormatError::unsupported("type opening bracket", None, span));
            };
            let before_count = comments.partition_point(|comment| comment.span.end <= opening);
            (comments, opening, before_count)
        };
        Ok(TypeBracket {
            span,
            opening,
            comments,
            before_count,
            mode: ContentMode::Formatted,
        })
    }

    fn prepare_array_type(&self, node: TsArrayType) -> Result<PreparedArray<'ast>, FormatError> {
        let element = node.element_type(self.ast);
        let span = Span::new(element.span(self.ast).end, node.span(self.ast).end - 1);
        let mut suffix = self.type_bracket(span)?;
        suffix.mode = self.content_mode(suffix.comments);
        Ok(PreparedArray {
            element: self.prepare_type(element, suffix.mode),
            suffix,
        })
    }

    pub(super) fn format_array_type_body(
        &mut self,
        node: TsArrayType,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let array = self.prepare_array_type(node)?;
        let tail = self.format_prepared_type_body(
            array.element,
            TypeContext::PostfixOperand,
            TypeLayout::Root,
            writer,
        )?;
        self.format_type_tail_before_closer(tail.pending, writer)?;
        self.format_array_suffix(array.suffix, writer)?;
        Ok(TypeOutput::closed())
    }

    fn format_array_suffix(
        &mut self,
        suffix: TypeBracket<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_type_bracket(suffix, None, writer)?;
        writer.text("]");
        Ok(())
    }

    fn prepare_indexed_type(
        &self,
        node: TsIndexedAccessType,
    ) -> Result<PreparedIndex<'ast>, FormatError> {
        let ast = self.ast;
        let object = node.object_type(ast);
        let index = node.index_type(ast);
        let mut index_type = self.prepare_type(index, ContentMode::Formatted);
        let object_span = object.span(ast);
        let index_span = index.span(ast);
        let mut prefix = self.type_bracket(Span::new(object_span.end, index_span.start))?;
        let (before, after) = prefix.split();
        let mut object_mode = self.content_mode(before);
        let suffix = self.prepare_type_prefix(Span::new(index_span.end, node.span(ast).end - 1));
        if suffix.mode() == ContentMode::Verbatim {
            index_type.source_owner = Some(index);
        }
        if self.has_suppression && self.content_mode(after) == ContentMode::Verbatim {
            let attachment = self.type_attachment_head(index_type.node);
            for (_, position) in self.suppressed_comment_runs(after, index_span.start) {
                if matches!(position, SuppressionPosition::EndOfLine) {
                    object_mode = ContentMode::Verbatim;
                } else {
                    self.select_type_head_with_attachment(&mut index_type, &attachment, position);
                }
            }
            self.finalize_type_head(&mut index_type, &attachment, prefix.comments);
        }
        if object_mode == ContentMode::Verbatim || index_type.source_owner.is_some() {
            prefix.mode = ContentMode::Verbatim;
        }
        Ok(PreparedIndex {
            object: self.prepare_type(object, object_mode),
            index: index_type,
            prefix,
            suffix,
        })
    }

    pub(super) fn format_indexed_type_body(
        &mut self,
        node: TsIndexedAccessType,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let index = self.prepare_indexed_type(node)?;
        let tail = self.format_prepared_type_body(
            index.object,
            TypeContext::PostfixOperand,
            TypeLayout::Root,
            writer,
        )?;
        self.format_type_tail_before_closer(tail.pending, writer)?;
        self.format_indexed_suffix_body(index.index, index.prefix, index.suffix, writer)?;
        Ok(TypeOutput::closed())
    }

    fn format_indexed_suffix_body(
        &mut self,
        index: PreparedType,
        prefix: TypeBracket<'ast>,
        suffix: TypePrefix<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_type_bracket(prefix, Some(index.node), writer)?;
        let tail =
            self.format_prepared_type_body(index, TypeContext::Root, TypeLayout::Root, writer)?;
        self.format_type_tail_before_closer(tail.pending, writer)?;
        self.format_type_prefix(suffix, FlatSeparator::Empty, writer)?;
        writer.text("]");
        Ok(())
    }

    fn format_type_bracket(
        &mut self,
        bracket: TypeBracket<'ast>,
        index: Option<TsType>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if bracket.span.end - bracket.span.start == 1 {
            writer.text("[");
            return Ok(());
        }
        if bracket.mode == ContentMode::Verbatim {
            return self.format_verbatim_with_comments(bracket.span, bracket.comments, writer);
        }
        let (before, after) = bracket.split();
        let before = self.prepare_comment_boundary(before, bracket.span.start, bracket.opening);
        let before = before.pending(&self.comments);
        self.format_type_comment_gap(&before, FlatSeparator::Empty, writer)?;
        writer.text("[");
        let after = self.prepare_comment_boundary(after, bracket.opening + 1, bracket.span.end);
        if let Some(index) = index
            && !after.is_empty()
            && self
                .comment_boundary_binding(&after, index.span(self.ast))
                .allows_relocation(None)
        {
            let after = after.pending(&self.comments);
            self.format_comment_boundary_with_layout(
                &after,
                CommentRunLayout::SourceLeading {
                    next: index.span(self.ast).start,
                    placement: HeadGapPlacement::Inline,
                },
                writer,
            )
        } else {
            let after = after.pending(&self.comments);
            self.format_type_comment_gap(&after, FlatSeparator::Empty, writer)
        }
    }

    pub(super) fn format_postfix_head(
        &mut self,
        owner: PostfixTypeOwner,
        pending: &mut PendingTypeHead<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedPostfixType<'ast>, FormatError> {
        let (data, operand, suffix) = match owner {
            PostfixTypeOwner::Array(node) => {
                let array = self.prepare_array_type(node)?;
                (
                    TsTypeData::TsArrayType(node),
                    array.element,
                    PostfixSuffix::Array(array.suffix),
                )
            }
            PostfixTypeOwner::Indexed(node) => {
                let index = self.prepare_indexed_type(node)?;
                (
                    TsTypeData::TsIndexedAccessType(node),
                    index.object,
                    PostfixSuffix::Indexed {
                        index: index.index,
                        prefix: index.prefix,
                        suffix: index.suffix,
                    },
                )
            }
        };
        let operand =
            self.format_movable_type_head(operand, pending, TypeContext::PostfixOperand, writer)?;
        let operand = match operand {
            PreparedTypeContent::Type(node) => PostfixOperand::Type(node),
            content => PostfixOperand::Prepared(Box::new(content)),
        };
        Ok(PreparedPostfixType {
            data,
            operand,
            suffix,
        })
    }

    pub(super) fn format_prepared_postfix_type_body(
        &mut self,
        postfix: PreparedPostfixType<'ast>,
        context: TypeContext,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.format_type_body_in_context(
            postfix.data,
            context,
            layout,
            writer,
            |formatter, _, writer| {
                let tail = match postfix.operand {
                    PostfixOperand::Type(node) => formatter.format_prepared_type_body(
                        node,
                        TypeContext::PostfixOperand,
                        TypeLayout::Root,
                        writer,
                    )?,
                    PostfixOperand::Prepared(content) => formatter
                        .format_prepared_type_content_body(
                            *content,
                            TypeContext::PostfixOperand,
                            TypeLayout::Root,
                            writer,
                        )?,
                };
                formatter.format_type_tail_before_closer(tail.pending, writer)?;
                match postfix.suffix {
                    PostfixSuffix::Array(suffix) => {
                        formatter.format_array_suffix(suffix, writer)?
                    }
                    PostfixSuffix::Indexed {
                        index,
                        prefix,
                        suffix,
                    } => {
                        formatter.format_indexed_suffix_body(index, prefix, suffix, writer)?;
                    }
                }
                Ok(TypeOutput::closed())
            },
        )
    }

    pub(super) fn format_jsdoc_type_body(
        &mut self,
        owner: JsDocTypeOwner,
        source_owner: Option<TsType>,
        enclosure: TypeEnclosure,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let ast = self.ast;
        let (span, operand, postfix, marker, prefix_context, nullable) = match owner {
            JsDocTypeOwner::Nullable(node) => (
                node.span(ast),
                node.type_annotation(ast),
                node.postfix(ast),
                "?",
                TypeContext::JsDocNullableOperand,
                true,
            ),
            JsDocTypeOwner::NonNullable(node) => (
                node.span(ast),
                node.type_annotation(ast),
                node.postfix(ast),
                "!",
                TypeContext::JsDocPrimaryOperand,
                false,
            ),
        };
        let context = if postfix {
            if nullable && enclosure == TypeEnclosure::Parentheses {
                TypeContext::JsDocEnclosedPostfixOperand
            } else {
                TypeContext::JsDocPostfixOperand
            }
        } else {
            prefix_context
        };
        let mut child = self.prepare_type(operand, ContentMode::Formatted);
        child.source_owner = source_owner;
        let child_span = operand.span(ast);
        let gap = if postfix {
            Span::new(child_span.end, span.end - 1)
        } else {
            Span::new(span.start + 1, child_span.start)
        };
        let boundary = self.prepare_type_prefix(gap);
        if postfix {
            if boundary.mode() == ContentMode::Verbatim {
                child.source_owner = Some(operand);
            }
            let tail = self.format_prepared_type_body(child, context, TypeLayout::Root, writer)?;
            self.format_expression_tail(tail.pending, writer)?;
            self.format_type_prefix(boundary, FlatSeparator::Empty, writer)?;
            writer.text(marker);
            return Ok(TypeOutput::closed());
        }
        boundary.select_operand(self, &mut child);
        writer.text(marker);
        self.format_type_prefix(boundary, FlatSeparator::Empty, writer)?;
        self.format_prepared_type_body(child, context, TypeLayout::Root, writer)
    }

    pub(super) fn format_type_operator_body(
        &mut self,
        node: TsTypeOperator,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let ast = self.ast;
        let keyword = match node.operator(ast) {
            TsTypeOperatorKind::Keyof => "keyof",
            TsTypeOperatorKind::Unique => "unique",
            TsTypeOperatorKind::Readonly => "readonly",
        };
        let operand = node.type_annotation(ast);
        let mut operand_type = self.prepare_type(operand, ContentMode::Formatted);
        let gap = Span::new(
            node.span(ast).start + keyword.len() as u32,
            operand.span(ast).start,
        );
        let prefix = self.prepare_type_prefix(gap);
        prefix.select_operand(self, &mut operand_type);
        writer.text(keyword);
        self.format_type_prefix(prefix, FlatSeparator::Space, writer)?;
        self.format_prepared_type_body(
            operand_type,
            TypeContext::ModifierClosedOperand,
            TypeLayout::Root,
            writer,
        )
    }

    pub(super) fn format_type_query_body(
        &mut self,
        node: TsTypeQuery,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let ast = self.ast;
        let name = node.expr_name(ast);
        let name_data = ast.ts_type_query_expr_name_data(name);
        let gap = Span::new(
            node.span(ast).start + "typeof".len() as u32,
            name.span(ast).start,
        );
        let prefix = self.prepare_type_prefix(gap);
        let arguments = node.type_arguments(ast).map(|node| {
            let prefix = self.prepare_type_list_prefix(
                Span::new(name.span(ast).end, node.span(ast).start),
                super::generics::TypeListKind::Arguments,
            );
            (node, prefix)
        });
        let mode = if arguments
            .as_ref()
            .is_some_and(|(_, prefix)| prefix.left_mode == ContentMode::Verbatim)
        {
            ContentMode::Verbatim
        } else {
            prefix.mode()
        };
        writer.text("typeof");
        self.format_type_prefix(prefix, FlatSeparator::Space, writer)?;
        if mode == ContentMode::Verbatim {
            self.format_verbatim(name.span(ast), writer)?;
        } else {
            match name_data {
                TsTypeQueryExprNameData::TsTypeName(name) => {
                    self.format_type_name(name, mode, writer)?
                }
                TsTypeQueryExprNameData::ThisExpression(_) => writer.text("this"),
                TsTypeQueryExprNameData::TsImportType(import) => {
                    self.format_import_type_body(import, writer)?;
                }
            }
        }
        if let Some((arguments, ref prefix)) = arguments {
            let mode = prefix.right_mode;
            self.format_type_list_prefix(prefix, writer)?;
            self.format_type_arguments_with_owner_body(
                arguments,
                mode,
                TypeArgumentOwner::TypeQuery,
                writer,
            )?;
        }
        Ok(TypeOutput::closed())
    }

    pub(super) fn prepare_type_prefix(&self, gap: Span) -> TypePrefix<'ast> {
        if self.has_suppression {
            let comments = self.source_comments_in_range(gap);
            if self.content_mode(comments) == ContentMode::Verbatim {
                return TypePrefix::Source { gap, comments };
            }
        }
        TypePrefix::Formatted(gap)
    }

    // Resolve both leading runs before either claims comments from a removed pair.
    pub(super) fn format_prepared_type_after_prefix_body(
        &mut self,
        node: PreparedType,
        prefix: TypePrefix<'ast>,
        context: TypeContext,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        match prefix {
            TypePrefix::Source { gap, comments } => {
                self.format_verbatim_with_comments(gap, comments, writer)?
            }
            TypePrefix::Formatted(gap) => {
                let span = node.node.span(self.ast);
                let after = self.pending_type_prefix(gap)?;
                if node.source_owner.is_none()
                    && self
                        .comments
                        .first()
                        .is_some_and(|comment| comment.span.start < span.end)
                    && matches!(
                        self.comment_boundary_binding(&after, span),
                        CommentBinding::Unbound
                    )
                {
                    let leading_head = self.type_movable_head(node, context);
                    if !after.is_empty() || leading_head.is_some() {
                        return self.format_prepared_type_with_caller_head_body(
                            node,
                            leading_head,
                            context,
                            after.comments(),
                            layout,
                            writer,
                        );
                    }
                }
                self.format_type_comment_gap(&after, FlatSeparator::Empty, writer)?;
            }
        }
        self.format_prepared_type_body(node, context, layout, writer)
    }

    fn pending_type_prefix(&self, gap: Span) -> Result<CommentBoundary<'ast>, FormatError> {
        let pending = self.comments.between(gap)?;
        Ok(self.prepare_comment_boundary(pending, gap.start, gap.end))
    }

    pub(super) fn format_type_prefix(
        &mut self,
        prefix: TypePrefix<'ast>,
        separator: FlatSeparator,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match prefix {
            TypePrefix::Source { gap, comments } => {
                self.format_verbatim_with_comments(gap, comments, writer)
            }
            TypePrefix::Formatted(gap) => {
                let boundary = self.pending_type_prefix(gap)?;
                self.format_type_comment_gap(&boundary, separator, writer)
            }
        }
    }

    pub(super) fn format_type_comment_gap(
        &mut self,
        boundary: &CommentBoundary<'ast>,
        separator: FlatSeparator,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_comment_boundary(boundary, writer)?;
        boundary
            .line_constraint()
            .write(writer, separator, |writer| {
                if matches!(separator, FlatSeparator::Space) {
                    writer.space();
                }
            });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::{check_each_claim, with_asserted_type};

    fn check_owners(source: &str, left: Option<&str>, key: Option<&str>) {
        with_asserted_type(source, |formatter, node| {
            let (operand, index, ..) =
                check_each_claim(formatter, |f| match f.ast.ts_type_data(node) {
                    TsTypeData::TsArrayType(n) => {
                        let a = f.prepare_array_type(n).unwrap();
                        (a.element.source_owner, None, a.element.source_head, None)
                    }
                    TsTypeData::TsIndexedAccessType(n) => {
                        let a = f.prepare_indexed_type(n).unwrap();
                        (
                            a.object.source_owner,
                            a.index.source_owner,
                            a.object.source_head,
                            a.index.source_head,
                        )
                    }
                    _ => panic!("expected a postfix type"),
                });
            let text = |node: TsType| formatter.source(node.span(formatter.ast));
            assert_eq!(operand.map(text), left);
            assert_eq!(index.map(text), key);
        });
    }

    #[test]
    fn postfix_owners() {
        check_owners(
            "value as User /* prettier-ignore */ [];",
            Some("User"),
            None,
        );

        check_owners(
            "value as User /* bracket [ */ /* prettier-ignore */ [Key];",
            Some("User"),
            None,
        );

        check_owners(
            "value as User[/* prettier-ignore */ Key];",
            None,
            Some("Key"),
        );

        check_owners(
            "value as User[/* prettier-ignore */\nKey];",
            Some("User"),
            None,
        );

        check_owners(
            "value as User[\n/* prettier-ignore */\nA | B];",
            None,
            Some("A"),
        );

        check_owners(
            "value as User[Key /* prettier-ignore */];",
            None,
            Some("Key"),
        );
    }

    fn check_emission(source: &str, syntax: &str) {
        with_asserted_type(source, |formatter, node| {
            let ast = formatter.ast;
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                let owner = match ast.ts_type_data(node) {
                    TsTypeData::TsArrayType(n) => PostfixTypeOwner::Array(n),
                    TsTypeData::TsIndexedAccessType(n) => PostfixTypeOwner::Indexed(n),
                    _ => panic!("expected a postfix type"),
                };
                let mut heading = PendingTypeHead::new(&[], node.span(ast).start, None);
                let mut writer = Writer::new(formatter.allocator);
                let prepared = f
                    .format_postfix_head(owner, &mut heading, &mut writer)
                    .unwrap();
                f.comments.claim(&comments[..claimed]).unwrap();
                f.format_prepared_postfix_type_body(
                    prepared,
                    TypeContext::Root,
                    TypeLayout::Root,
                    &mut writer,
                )
                .unwrap();
                assert!(f.comments.first().is_none());

                let mut printed = writer.finish().print(formatter.options.into());
                for (i, comment) in comments.iter().enumerate() {
                    let marker = f.source(comment.span);
                    assert_eq!(printed.matches(marker).count(), usize::from(i >= claimed));
                    printed = printed.replace(marker, "");
                }
                printed.retain(|c| !c.is_whitespace());
                assert_eq!(printed, syntax);
            }
        });
    }

    #[test]
    fn postfix_comment_emission() {
        check_emission("value as User /* before [ */ [/* inside */];", "User[]");

        check_emission(
            "value as Pair</* argument */ A> /* prettier-ignore */ [/* inside */];",
            "Pair<A>[]",
        );

        check_emission(
            "value as User /* before [ */ [/* after ] */ Key /* tail */];",
            "User[Key]",
        );

        check_emission(
            "value as User /* before [ */ [/* prettier-ignore */ Pair</* argument */ A> /* tail */];",
            "User[Pair<A>]",
        );
    }
}
