//! Type postfix delimiters and prefix operands retain their actual owners.

use swc_next_ecma_ast::{
    Comment, GetSpan, Span, TsArrayType, TsIndexedAccessType, TsJsDocNonNullableType,
    TsJsDocNullableType, TsType, TsTypeData, TsTypeOperator, TsTypeOperatorKind, TsTypeQuery,
    TsTypeQueryExprNameData,
};

use super::compound::{PendingTypeHead, PreparedTypeContent};
use super::context::{TypeContext, TypeEnclosure};
use super::generics::TypeArgumentOwner;
use super::{Formatter, PreparedType, TypeBoundaryLayout, TypeLayout, TypeOutput};
use crate::formatter::comments::{
    CommentBinding, CommentBoundary, CommentRunLayout, HeadGapPlacement,
};
use crate::formatter::diagnostics::FlatSeparator;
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

struct TypeBrackets {
    opening: Span,
    closing: Span,
}

enum ArraySuffix<'ast> {
    Source(Span),
    Formatted {
        before: CommentBoundary<'ast>,
        inside: CommentBoundary<'ast>,
    },
}

struct PreparedIndex<'ast> {
    object: PreparedType,
    index: PreparedType,
    prefix: TypeBoundaryLayout<'ast>,
    suffix: TypePrefix<'ast>,
}

struct PreparedArray<'ast> {
    element: PreparedType,
    suffix: ArraySuffix<'ast>,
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
    Array(ArraySuffix<'ast>),
    Indexed {
        index: PreparedType,
        prefix: TypeBoundaryLayout<'ast>,
        suffix: TypePrefix<'ast>,
    },
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    fn type_brackets(&self, span: Span, left_end: u32) -> Result<TypeBrackets, FormatError> {
        let gap = Span::new(left_end, span.end - 1);
        let comments = self.comments.in_range(gap);
        let Some(opening) = self.find_token(gap, comments, "[") else {
            return Err(FormatError::unsupported("type opening bracket", None, gap));
        };
        Ok(TypeBrackets {
            opening: Span::new(opening, opening + 1),
            closing: Span::new(span.end - 1, span.end),
        })
    }

    fn prepare_array_type(&self, node: TsArrayType) -> Result<PreparedArray<'ast>, FormatError> {
        let ast = self.ast;
        let element = node.element_type(ast);
        let element_span = element.span(ast);
        let span = node.span(ast);
        let gap = Span::new(element_span.end, span.end);
        let comments = self.comments.in_range(gap);
        let (mode, suffix) = if self.content_mode(comments) == ContentMode::Verbatim {
            (ContentMode::Verbatim, ArraySuffix::Source(gap))
        } else {
            let brackets = self.type_brackets(span, element_span.end)?;
            let split =
                comments.partition_point(|comment| comment.span.end <= brackets.opening.start);
            let (before, inside) = comments.split_at(split);
            let suffix = ArraySuffix::Formatted {
                before: self.prepare_comment_boundary(
                    before,
                    element_span.end,
                    brackets.opening.start,
                ),
                inside: self.prepare_comment_boundary(
                    inside,
                    brackets.opening.end,
                    brackets.closing.start,
                ),
            };
            (ContentMode::Formatted, suffix)
        };
        Ok(PreparedArray {
            element: self.prepare_type(element, mode),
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
        suffix: ArraySuffix<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match suffix {
            ArraySuffix::Source(gap) => self.format_verbatim(gap, writer)?,
            ArraySuffix::Formatted { before, inside } => {
                self.format_type_comment_gap(&before, FlatSeparator::Empty, writer)?;
                writer.text("[");
                self.format_type_comment_gap(&inside, FlatSeparator::Empty, writer)?;
                writer.text("]");
            }
        }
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
        let brackets = self.type_brackets(node.span(ast), object_span.end)?;
        let prefix_span = Span::new(object_span.end, index_span.start);
        let comments = self.comments.in_range(prefix_span);
        let split = comments.partition_point(|comment| comment.span.end <= brackets.opening.start);
        let (before, after) = comments.split_at(split);
        let mut object_mode = self.content_mode(before);
        let suffix = self.prepare_type_prefix(Span::new(index_span.end, brackets.closing.start));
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
            self.finalize_type_head(&mut index_type, &attachment, comments);
        }
        let prefix = if object_mode == ContentMode::Verbatim || index_type.source_owner.is_some() {
            TypeBoundaryLayout::Source(prefix_span)
        } else {
            TypeBoundaryLayout::Formatted {
                before: self.prepare_comment_boundary(
                    before,
                    object_span.end,
                    brackets.opening.start,
                ),
                after: self.prepare_comment_boundary(after, brackets.opening.end, index_span.start),
            }
        };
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
        prefix: TypeBoundaryLayout<'ast>,
        suffix: TypePrefix<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match prefix {
            TypeBoundaryLayout::Source(gap) => self.format_verbatim(gap, writer)?,
            TypeBoundaryLayout::Formatted { before, after } => {
                self.format_type_comment_gap(&before, FlatSeparator::Empty, writer)?;
                writer.text("[");
                if !after.is_empty()
                    && self
                        .comment_boundary_binding(&after, index.node.span(self.ast))
                        .allows_relocation(None)
                {
                    self.format_comment_boundary_with_layout(
                        &after,
                        CommentRunLayout::SourceLeading {
                            next: index.node.span(self.ast).start,
                            placement: HeadGapPlacement::Inline,
                        },
                        writer,
                    )?;
                } else {
                    self.format_type_comment_gap(&after, FlatSeparator::Empty, writer)?;
                }
            }
        }
        let tail =
            self.format_prepared_type_body(index, TypeContext::Root, TypeLayout::Root, writer)?;
        self.format_type_tail_before_closer(tail.pending, writer)?;
        self.format_type_prefix(suffix, FlatSeparator::Empty, writer)?;
        writer.text("]");
        Ok(())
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
                            &after,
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
        boundary.gap().write(writer, separator, |writer| {
            if matches!(separator, FlatSeparator::Space) {
                writer.space();
            }
        });
        Ok(())
    }
}
