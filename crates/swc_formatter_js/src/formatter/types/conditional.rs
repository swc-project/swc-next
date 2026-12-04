//! Conditional type children retain their grammar roles and prepared token gaps.

use swc_next_ecma_ast::{
    Comment, CommentKind, GetSpan, Span, TsConditionalType, TsTypeData, TsTypeNameData,
};

use super::compound::{PendingTypeHead, PreparedTypeContent};
use super::context::{TypeContext, type_without_parentheses};
use super::{
    Formatter, PreparedPrecedingTypePacket, PreparedType, RhsLayout, SuppressedTypeHead,
    SuppressedTypeHeadRole, TupleCheckFit, TypeLayout, TypeOperatorSlot, TypeOutput,
};
use crate::formatter::comments::{CommentBinding, CommentBoundary};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::source::SourceKeywordSpacing;
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::formatter::ternary::{TernaryBranch, TernaryLayout, parentheses_on_break};
use crate::{
    FormatError, IndentStyle,
    document::{Writer, record},
};

#[derive(Clone, Copy)]
enum ConditionalTypeSeparator {
    Extends,
    Question,
    Colon,
}

impl ConditionalTypeSeparator {
    fn token(self) -> &'static str {
        match self {
            Self::Extends => "extends",
            Self::Question => "?",
            Self::Colon => ":",
        }
    }
}

struct ConditionalTypeBoundary<'ast> {
    separator: ConditionalTypeSeparator,
    source: Option<&'ast mut ConditionalTypeLayout<'ast>>,
}

struct ConditionalTypeBranch<'ast> {
    boundary: ConditionalTypeBoundary<'ast>,
    node: PreparedType,
    role: ConditionalBranchRole<'ast>,
}

enum ConditionalBranchRole<'ast> {
    Consequent(Option<CommentBoundary<'ast>>),
    Alternate,
}

enum ConditionalTypeLayout<'ast> {
    Source {
        span: Span,
        spacing: SourceKeywordSpacing,
        opening: TypeLayout,
    },
    Preceding {
        packet: PreparedPrecedingTypePacket<'ast>,
        after: CommentBoundary<'ast>,
    },
    Suppressed(SuppressedTypeHead<'ast>),
    Formatted {
        before: CommentBoundary<'ast>,
        after: CommentBoundary<'ast>,
    },
}

pub(super) struct PreparedConditionalType<'ast> {
    check: ConditionalCheck<'ast>,
    body: ConditionalBody<'ast>,
}

impl PreparedConditionalType<'_> {
    pub(super) fn node(&self) -> TsConditionalType {
        self.body.node
    }
}

struct ConditionalBody<'ast> {
    node: TsConditionalType,
    extends: PreparedType,
    consequent: PreparedType,
    alternate: PreparedType,
    head: ConditionalTypeBoundary<'ast>,
    question: ConditionalTypeBoundary<'ast>,
    colon: ConditionalTypeBoundary<'ast>,
}

enum ConditionalCheck<'ast> {
    Type(PreparedType),
    Prepared(Box<PreparedTypeContent<'ast>>),
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn conditional_type_rhs_layout(&self, node: TsConditionalType) -> Option<RhsLayout> {
        if self.options.experimental_ternaries {
            return Some(RhsLayout::BreakAfterOperator);
        }
        let ast = self.ast;
        let is_generic = |mut node| loop {
            let types = match ast.ts_type_data(node) {
                TsTypeData::TsParenthesizedType(parentheses) => {
                    node = parentheses.type_annotation(ast);
                    continue;
                }
                TsTypeData::TsUnionType(union) => union.types(ast),
                TsTypeData::TsIntersectionType(intersection) => intersection.types(ast),
                TsTypeData::TsTypeReference(reference) => {
                    return reference.type_arguments(ast).is_some();
                }
                TsTypeData::TsFunctionType(function) => {
                    return function.type_parameters(ast).is_some();
                }
                _ => return false,
            };
            if types.len() != 1 {
                return false;
            }
            let Some(child) = types.first() else {
                return false;
            };
            node = ast.get_node_in_sub_range(child);
        };
        (is_generic(node.check_type(ast)) || is_generic(node.extends_type(ast)))
            .then_some(RhsLayout::BreakAfterOperator)
    }

    fn prepare_conditional_type(
        &self,
        node: TsConditionalType,
    ) -> Result<(PreparedType, ConditionalBody<'ast>), FormatError> {
        let ast = self.ast;
        let mut check = self.prepare_type(node.check_type(ast), ContentMode::Formatted);
        let mut extends = self.prepare_type(node.extends_type(ast), ContentMode::Formatted);
        let mut consequent = self.prepare_type(node.true_type(ast), ContentMode::Formatted);
        let mut alternate = self.prepare_type(node.false_type(ast), ContentMode::Formatted);
        let head = self.prepare_conditional_type_boundary(
            &mut check,
            &mut extends,
            ConditionalTypeSeparator::Extends,
        )?;
        let question = self.prepare_conditional_type_boundary(
            &mut extends,
            &mut consequent,
            ConditionalTypeSeparator::Question,
        )?;
        let colon = self.prepare_conditional_type_boundary(
            &mut consequent,
            &mut alternate,
            ConditionalTypeSeparator::Colon,
        )?;
        Ok((
            check,
            ConditionalBody {
                node,
                extends,
                consequent,
                alternate,
                head,
                question,
                colon,
            },
        ))
    }

    pub(super) fn format_conditional_head(
        &mut self,
        node: TsConditionalType,
        pending: &mut PendingTypeHead<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedConditionalType<'ast>, FormatError> {
        let (check, body) = self.prepare_conditional_type(node)?;
        let content =
            self.format_movable_type_head(check, pending, TypeContext::ConditionalCheck, writer)?;
        let check = match content {
            PreparedTypeContent::Type(node) => ConditionalCheck::Type(node),
            content => ConditionalCheck::Prepared(Box::new(content)),
        };
        Ok(PreparedConditionalType { check, body })
    }

    pub(super) fn format_conditional_type_body(
        &mut self,
        node: TsConditionalType,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.format_conditional_type_body_with_tail(node, layout, None, writer)
    }

    fn format_conditional_type_body_with_tail(
        &mut self,
        node: TsConditionalType,
        layout: TypeLayout,
        trailing: Option<CommentBoundary<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let (check, body) = self.prepare_conditional_type(node)?;
        self.format_conditional_members(
            ConditionalCheck::Type(check),
            body,
            layout,
            trailing,
            writer,
        )
    }

    pub(super) fn format_prepared_conditional_type_body(
        &mut self,
        conditional: PreparedConditionalType<'ast>,
        context: TypeContext,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.format_prepared_conditional_type_body_with_tail(
            conditional,
            context,
            layout,
            None,
            writer,
        )
    }

    fn format_prepared_conditional_type_body_with_tail(
        &mut self,
        conditional: PreparedConditionalType<'ast>,
        context: TypeContext,
        layout: TypeLayout,
        trailing: Option<CommentBoundary<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.format_type_body_in_context(
            TsTypeData::TsConditionalType(conditional.body.node),
            context,
            layout,
            writer,
            |formatter, layout, writer| {
                formatter.format_conditional_members(
                    conditional.check,
                    conditional.body,
                    layout,
                    trailing,
                    writer,
                )
            },
        )
    }

    fn format_conditional_members(
        &mut self,
        check: ConditionalCheck<'ast>,
        body: ConditionalBody<'ast>,
        layout: TypeLayout,
        trailing: Option<CommentBoundary<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let options = self.options;
        let ConditionalBody {
            node,
            extends,
            consequent,
            alternate,
            head,
            mut question,
            mut colon,
            ..
        } = body;
        let content = |writer: &mut Writer<'ast>| {
            let groups = options.experimental_ternaries.then(|| {
                let nested_consequent = matches!(
                    type_without_parentheses(consequent.data, self.ast),
                    TsTypeData::TsConditionalType(_)
                );
                let nested_alternate = matches!(
                    type_without_parentheses(alternate.data, self.ast),
                    TsTypeData::TsConditionalType(_)
                );
                let chain = nested_alternate || layout == TypeLayout::ConditionalAlternate;
                TernaryLayout {
                    chain,
                    nested_alternate,
                    break_consequent: nested_consequent,
                    force_break: nested_consequent || nested_alternate,
                    group_head: chain
                        || !matches!(
                            layout,
                            TypeLayout::ConditionalConsequent | TypeLayout::ConditionalTest
                        ),
                    parenthesize_alternate: false,
                    jsx: false,
                }
                .begin(writer)
            });
            if !options.experimental_ternaries && layout == TypeLayout::ConditionalConsequent {
                writer.if_flat("(");
            }
            let print_check = |formatter: &mut Self, writer: &mut Writer<'ast>| {
                let span = node.check_type(formatter.ast).span(formatter.ast);
                let output = formatter.format_type_body_before_continuation(
                    span,
                    writer,
                    |formatter, writer| match check {
                        ConditionalCheck::Type(check) => {
                            let check_layout =
                                formatter.continuation_type_layout(span, TypeLayout::Root);
                            let check_layout = match (check_layout, layout) {
                                (TypeLayout::Root, TypeLayout::TupleCheckOpening) => layout,
                                _ => check_layout,
                            };
                            formatter.format_prepared_type_body(
                                check,
                                TypeContext::ConditionalCheck,
                                check_layout,
                                writer,
                            )
                        }
                        ConditionalCheck::Prepared(check) => {
                            let layout =
                                formatter.continuation_type_layout(span, check.opening_layout());
                            formatter.format_prepared_type_content_body(
                                *check,
                                TypeContext::ConditionalCheck,
                                layout,
                                writer,
                            )
                        }
                    },
                )?;
                formatter.format_expression_tail(output.pending, writer)
            };
            let print_extends = |formatter: &mut Self, writer: &mut Writer<'ast>| {
                let extends = formatter.format_conditional_type_extends(
                    head,
                    extends,
                    &mut question,
                    writer,
                )?;
                formatter.format_expression_tail(extends.pending, writer)
            };
            if layout == TypeLayout::TupleCheckOpening {
                let (left, ()) =
                    writer.record_at_current_indent(|writer| print_check(self, writer))?;
                let (right, ()) =
                    writer.record_at_current_indent(|writer| print_extends(self, writer))?;
                writer.write_fragment(left);
                writer.write_fragment(right);
                if let Some(check) = &mut self.tuple_check
                    && check.indented
                {
                    // The union tries its flat contents while its continuation
                    // can already break, e.g. at the start of a function type.
                    check.head = Some(if left.preferred_breaks() {
                        TupleCheckFit::Broken
                    } else {
                        TupleCheckFit::Measure(record(writer, |writer| {
                            writer.write_inline_fragment(left);
                            writer.write_fragment(right);
                            writer.soft_line();
                        }))
                    });
                }
            } else {
                let print_head = |writer: &mut Writer<'ast>| {
                    print_check(self, writer)?;
                    print_extends(self, writer)
                };
                if !options.experimental_ternaries && layout == TypeLayout::ConditionalAlternate {
                    writer.align(2, print_head)?;
                } else {
                    print_head(writer)?;
                }
            }
            let branches = |writer: &mut Writer<'ast>| {
                let (question_layout, colon_layout) = groups.unzip();
                let consequent_tail = self.take_conditional_consequent_tail(consequent, &mut colon);
                self.format_conditional_type_branch(
                    ConditionalTypeBranch {
                        boundary: question,
                        node: consequent,
                        role: ConditionalBranchRole::Consequent(consequent_tail),
                    },
                    question_layout,
                    writer,
                    |formatter, output, writer| {
                        formatter.format_expression_tail(output.pending, writer)
                    },
                )?;
                self.format_conditional_type_branch(
                    ConditionalTypeBranch {
                        boundary: colon,
                        node: alternate,
                        role: ConditionalBranchRole::Alternate,
                    },
                    colon_layout,
                    writer,
                    |_, output, _| Ok(output),
                )
            };
            let output = match layout {
                _ if options.experimental_ternaries => branches(writer),
                TypeLayout::ConditionalConsequent => match options.indent_style {
                    IndentStyle::Space => writer.align(
                        usize::from(options.indent_width.value()).saturating_sub(2),
                        branches,
                    ),
                    IndentStyle::Tab => branches(writer),
                },
                TypeLayout::ConditionalAlternate => branches(writer),
                _ => writer.indent(branches),
            }?;
            if layout == TypeLayout::ConditionalConsequent {
                self.format_expression_tail(output.pending, writer)?;
                if let Some(trailing) = trailing {
                    self.format_comment_boundary(&trailing.pending(&self.comments), writer)?;
                }
                if !options.experimental_ternaries {
                    writer.if_flat(")");
                }
                Ok(TypeOutput::closed())
            } else {
                Ok(output)
            }
        };
        if matches!(
            layout,
            TypeLayout::ConditionalConsequent
                | TypeLayout::ConditionalAlternate
                | TypeLayout::ConditionalTest
        ) {
            content(writer)
        } else {
            writer.group(false, content)
        }
    }

    fn take_conditional_consequent_tail(
        &self,
        consequent: PreparedType,
        colon: &mut ConditionalTypeBoundary<'ast>,
    ) -> Option<CommentBoundary<'ast>> {
        // Only the consequent's own optional frame may enclose this packet.
        // Bound comments and source line constraints stay with the separator.
        if consequent.source_owner.is_some()
            || consequent.source_head.is_some()
            || !matches!(consequent.data, TsTypeData::TsConditionalType(_))
        {
            return None;
        }
        let Some(ConditionalTypeLayout::Formatted { before, after }) = colon.source.as_deref_mut()
        else {
            return None;
        };
        let comments = before.comments();
        if comments.is_empty()
            || comments.iter().any(|&comment| {
                comment.kind != CommentKind::Block
                    || !self.comment_roles(comment).is_empty()
                    || self.comment_is_jsdoc_binding(comment)
            })
            || self.source_line_breaks(before.source_end(), after.source_end()) != 0
            || self
                .diagnostic_range_is_sensitive(Span::new(before.source_end(), after.source_end()))
        {
            return None;
        }
        let replacement = self.prepare_comment_boundary(&[], before.end(), after.source_end() - 1);
        Some(std::mem::replace(before, replacement))
    }

    fn prepare_conditional_type_boundary(
        &self,
        left: &mut PreparedType,
        right: &mut PreparedType,
        separator: ConditionalTypeSeparator,
    ) -> Result<ConditionalTypeBoundary<'ast>, FormatError> {
        let gap = Span::new(
            left.node.span(self.ast).end,
            right.node.span(self.ast).start,
        );
        let comments = self.source_comments_in_range(gap);
        let token = separator.token();
        let Some(operator) = self.find_token(gap, comments, token) else {
            return Err(FormatError::unsupported(
                "conditional type separator",
                None,
                gap,
            ));
        };
        let operator_span = Span::new(operator, operator + token.len() as u32);
        let source = if comments.is_empty() && !self.diagnostic_range_is_sensitive(gap) {
            None
        } else {
            let layout = self.conditional_type_source_layout(
                left,
                right,
                separator,
                gap,
                operator_span,
                comments,
            );
            Some(self.allocator.alloc(layout))
        };
        Ok(ConditionalTypeBoundary { separator, source })
    }

    #[cold]
    fn conditional_type_source_layout(
        &self,
        left: &mut PreparedType,
        right: &mut PreparedType,
        separator: ConditionalTypeSeparator,
        gap: Span,
        operator_span: Span,
        comments: &'ast [Comment],
    ) -> ConditionalTypeLayout<'ast> {
        let operator = operator_span.start;
        let split = comments.partition_point(|comment| comment.span.end <= operator);
        let (before, after) = comments.split_at(split);
        let mut source = matches!(separator, ConditionalTypeSeparator::Extends)
            && self.has_source_only_comment_gap(operator_span.end, after);
        let mut suppressed_head = None;
        if self.has_suppression && self.content_mode(comments) == ContentMode::Verbatim {
            let packet_owner = match (separator, left.data) {
                (ConditionalTypeSeparator::Extends, TsTypeData::TsTypeReference(reference))
                    if reference.type_arguments(self.ast).is_none()
                        && matches!(
                            self.ast.ts_type_name_data(reference.type_name(self.ast)),
                            TsTypeNameData::IdentifierReference(_)
                        ) =>
                {
                    Some(left.node.span(self.ast))
                }
                _ => None,
            };
            let attachment = self.type_attachment_head(right.node);
            let before_head = self.prepare_type_suppression_head(&attachment, before);
            for (run, position) in self.suppressed_comment_runs(before, operator) {
                let selection = self.prepare_type_suppression_run(
                    &attachment,
                    before_head,
                    run,
                    position,
                    super::TypeSuppressionContext::TypeBoundary,
                );
                selection.retain_source_head(right, self.ast);
                if !matches!(position, SuppressionPosition::OwnLine)
                    && let Some(owner) = packet_owner
                    && let Some((packet, after)) = self.prepare_type_operator_boundary(
                        comments,
                        run,
                        owner,
                        right,
                        &selection,
                        TypeOperatorSlot::new(operator_span, LineConstraint::SameLine),
                    )
                {
                    left.source_owner = Some(left.node);
                    return ConditionalTypeLayout::Preceding { packet, after };
                }
                source = true;
                if matches!(position, SuppressionPosition::OwnLine) {
                    right.source_owner = Some(right.node);
                } else {
                    left.source_owner = Some(left.node);
                }
            }
            let head = self.prepare_type_suppression_head(&attachment, after);
            for (run, position) in self.suppressed_comment_runs(after, gap.end) {
                let selection = self.prepare_type_suppression_run(
                    &attachment,
                    head,
                    run,
                    position,
                    super::TypeSuppressionContext::TypeBoundary,
                );
                let selected = selection.target();
                selection.retain_source_head(right, self.ast);
                if let Some(owner) = packet_owner
                    && let Some((packet, after)) = self.prepare_type_operator_boundary(
                        comments,
                        run,
                        owner,
                        right,
                        &selection,
                        TypeOperatorSlot::new(operator_span, LineConstraint::SameLine),
                    )
                {
                    left.source_owner = Some(left.node);
                    return ConditionalTypeLayout::Preceding { packet, after };
                }
                source = true;
                if selected.preceding() {
                    left.source_owner = Some(left.node);
                }
                if !selected.following() {
                    continue;
                }
                // Conditional operands keep their whole attachment target,
                // including own-line unions, independently of source frames.
                self.select_type_source_owner(right, attachment.node, &attachment);
            }
            self.finalize_type_head(right, &attachment, comments);
            if matches!(separator, ConditionalTypeSeparator::Extends) && left.source_owner.is_none()
            {
                suppressed_head = self.prepare_suppressed_type_head(
                    *right,
                    &attachment,
                    gap,
                    before,
                    after,
                    SuppressedTypeHeadRole::ConditionalExtends,
                );
            }
        }
        let binding = self.comment_binding(comments, gap, Some(right.node.span(self.ast)));
        if let Some(head) = suppressed_head {
            ConditionalTypeLayout::Suppressed(head)
        } else if source || !matches!(binding, CommentBinding::Unbound) {
            let last_end = after
                .last()
                .map_or(operator_span.end, |comment| comment.span.end);
            // The source boundary owns any line before the operand. Carry that
            // opening forward so a formatted union does not emit a second one.
            let opening = if self.line_breaks(last_end, gap.end) == 0 {
                TypeLayout::Root
            } else {
                TypeLayout::OpeningProvided
            };
            let spacing = match separator {
                ConditionalTypeSeparator::Extends => SourceKeywordSpacing::new(gap, operator_span),
                ConditionalTypeSeparator::Question | ConditionalTypeSeparator::Colon => {
                    SourceKeywordSpacing::default()
                }
            };
            ConditionalTypeLayout::Source {
                span: gap,
                spacing,
                opening,
            }
        } else {
            let (before, after) = match separator {
                ConditionalTypeSeparator::Extends => (before, after),
                ConditionalTypeSeparator::Question | ConditionalTypeSeparator::Colon => {
                    self.split_separator_comments(comments, split, gap.start, Some(gap.end))
                }
            };
            ConditionalTypeLayout::Formatted {
                before: self.prepare_comment_boundary(before, gap.start, operator_span.start),
                after: self.prepare_comment_boundary(after, operator_span.end, gap.end),
            }
        }
    }

    /// The separator owns the complete following packet, including escaped type heads.
    fn format_conditional_type_branch<T>(
        &mut self,
        branch: ConditionalTypeBranch<'ast>,
        experimental: Option<TernaryBranch>,
        writer: &mut Writer<'ast>,
        finish: impl FnOnce(&mut Self, TypeOutput<'ast>, &mut Writer<'ast>) -> Result<T, FormatError>,
    ) -> Result<T, FormatError> {
        let ConditionalTypeBranch {
            boundary,
            node,
            role,
        } = branch;
        let (layout, continuation, trailing) = match role {
            ConditionalBranchRole::Consequent(trailing) => {
                (TypeLayout::ConditionalConsequent, true, trailing)
            }
            ConditionalBranchRole::Alternate => (TypeLayout::ConditionalAlternate, false, None),
        };
        let context = TypeContext::Root;
        let head = self.type_movable_head(node, context);
        let source = boundary.source.as_deref();
        let emitted_prefix = !matches!(source, Some(ConditionalTypeLayout::Source { .. }));
        let (leading, operator_gap) = match source {
            None => (&[][..], Some(LineConstraint::Unconstrained)),
            Some(ConditionalTypeLayout::Suppressed(head)) => {
                writer.space();
                writer.text(boundary.separator.token());
                writer.space();
                self.format_suppressed_type_head(head, writer)?;
                (&[][..], None)
            }
            Some(ConditionalTypeLayout::Preceding { packet, after }) => {
                self.format_preceding_type_packet(packet, writer)?;
                writer.space();
                writer.text(boundary.separator.token());
                writer.space();
                (after.comments(), None)
            }
            Some(ConditionalTypeLayout::Source { span: gap, .. }) => {
                self.format_verbatim_with_comments(
                    *gap,
                    self.source_comments_in_range(*gap),
                    writer,
                )?;
                (&[][..], None)
            }
            Some(ConditionalTypeLayout::Formatted { before, after }) => {
                let before = before.pending(&self.comments);
                self.format_comment_boundary(&before, writer)?;
                (after.comments(), Some(before.line_constraint()))
            }
        };
        if let Some(gap) = operator_gap {
            if let Some(branch) = &experimental {
                branch.operator(gap, writer);
            } else {
                gap.write_breakable(writer, FlatSeparator::Space);
                writer.text(boundary.separator.token());
                writer.space();
            }
        }
        let options = self.options;
        let print = |writer: &mut Writer<'ast>| {
            let mut pending = PendingTypeHead::new(
                self.comments.pending_suffix(leading),
                node.node.span(self.ast).start,
                head,
            );
            if emitted_prefix {
                pending = pending.with_emitted_prefix();
            }
            let content = self.format_movable_type_head(node, &mut pending, context, writer)?;
            let span = node.node.span(self.ast);
            let print = |formatter: &mut Self, layout: TypeLayout, writer: &mut Writer<'ast>| {
                let Some(trailing) = trailing else {
                    return formatter
                        .format_prepared_type_content_body(content, context, layout, writer);
                };
                formatter.with_recursion_scope(|formatter| match content {
                    PreparedTypeContent::Conditional(conditional) => formatter
                        .format_prepared_conditional_type_body_with_tail(
                            conditional,
                            context,
                            layout,
                            Some(trailing),
                            writer,
                        ),
                    PreparedTypeContent::Type(node) => {
                        let TsTypeData::TsConditionalType(conditional) = node.data else {
                            return Err(
                                formatter.unsupported("conditional consequent tail", node.node)
                            );
                        };
                        let _scope = formatter.recursion_scope(conditional)?;
                        formatter.format_conditional_type_body_with_tail(
                            conditional,
                            layout,
                            Some(trailing),
                            writer,
                        )
                    }
                    _ => Err(formatter.unsupported("conditional consequent tail", node.node)),
                })
            };
            let output = if continuation {
                let layout = self.continuation_type_layout(span, layout);
                self.format_type_body_before_continuation(span, writer, |formatter, writer| {
                    print(formatter, layout, writer)
                })?
            } else {
                print(self, layout, writer)?
            };
            finish(self, output, writer)
        };
        if let Some(branch) = experimental {
            return branch.value(
                operator_gap.map(|_| LineConstraint::Unconstrained),
                options,
                writer,
                print,
            );
        }
        match options.indent_style {
            IndentStyle::Space => writer.align(2, print),
            IndentStyle::Tab => writer.indent(print),
        }
    }

    fn format_conditional_type_extends(
        &mut self,
        boundary: ConditionalTypeBoundary<'ast>,
        node: PreparedType,
        question: &mut ConditionalTypeBoundary<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let layout = match boundary.source.as_deref() {
            None => {
                writer.space();
                writer.text(boundary.separator.token());
                writer.space();
                TypeLayout::Root
            }
            Some(ConditionalTypeLayout::Suppressed(head)) => {
                writer.space();
                writer.text(boundary.separator.token());
                writer.space();
                self.format_suppressed_type_head(head, writer)?;
                TypeLayout::Root
            }
            Some(ConditionalTypeLayout::Preceding { packet, after }) => {
                // Later conditional boundaries can select this operand as a raw
                // owner. Resolve its complete head from that final selection.
                let head = self.prepare_binary_type_head(
                    node,
                    TypeContext::ConditionalExtends,
                    after,
                    after.source_end(),
                );
                self.format_preceding_type_packet(packet, writer)?;
                writer.space();
                writer.text(boundary.separator.token());
                writer.space();
                let after = after.pending(&self.comments);
                let span = node.node.span(self.ast);
                return self.format_type_body_before_continuation(
                    span,
                    writer,
                    |formatter, writer| {
                        formatter.format_binary_type_rhs_head(
                            node,
                            TypeContext::ConditionalExtends,
                            &after,
                            head,
                            writer,
                        )
                    },
                );
            }
            Some(ConditionalTypeLayout::Source {
                span,
                spacing,
                opening,
            }) => {
                spacing.write(writer, |writer| self.format_source_gap(*span, writer))?;
                *opening
            }
            Some(ConditionalTypeLayout::Formatted { before, after }) => {
                let before = before.pending(&self.comments);
                self.format_comment_boundary(&before, writer)?;
                before
                    .line_constraint()
                    .write(writer, FlatSeparator::Space, |writer| {
                        match boundary.separator {
                            // A conditional check and `extends` must remain on the same line.
                            ConditionalTypeSeparator::Extends => writer.space(),
                            ConditionalTypeSeparator::Question
                            | ConditionalTypeSeparator::Colon => {
                                writer.line();
                            }
                        }
                    });
                writer.text(boundary.separator.token());
                let after = after.pending(&self.comments);
                self.format_comment_boundary(&after, writer)?;
                after
                    .line_constraint()
                    .write(writer, FlatSeparator::Space, Writer::space);
                TypeLayout::Root
            }
        };
        let span = node.node.span(self.ast);
        let layout = self.continuation_type_layout(span, layout);
        let wrap = self.options.experimental_ternaries
            && !matches!(
                type_without_parentheses(node.data, self.ast),
                TsTypeData::TsConditionalType(_) | TsTypeData::TsMappedType(_)
            );
        let print = |formatter: &mut Self, writer: &mut Writer<'ast>| {
            formatter.format_type_body_before_continuation(span, writer, |formatter, writer| {
                formatter.format_prepared_type_body(
                    node,
                    TypeContext::ConditionalExtends,
                    layout,
                    writer,
                )
            })
        };
        if !wrap {
            return print(self, writer);
        }
        let tail = match question.source.as_deref_mut() {
            Some(ConditionalTypeLayout::Formatted { before, .. })
                if before
                    .comments()
                    .first()
                    .is_some_and(|first| self.line_breaks(span.end, first.span.start) == 0)
                    && before
                        .comments()
                        .iter()
                        .all(|&comment| self.comment_roles(comment).is_empty())
                    && !self.diagnostic_range_is_sensitive(Span::new(span.end, before.end())) =>
            {
                let adjacent = CommentBoundary::adjacent(before.end());
                Some(std::mem::replace(before, adjacent))
            }
            _ => None,
        };
        writer.group(false, |writer| {
            parentheses_on_break(writer, |writer| {
                let output = print(self, writer)?;
                if let Some(tail) = tail {
                    self.format_expression_tail(output.pending, writer)?;
                    self.format_comment_boundary(&tail.pending(&self.comments), writer)?;
                    if tail.comments().iter().any(|comment| {
                        comment.kind == CommentKind::Line
                            || self.line_breaks(comment.span.start, comment.span.end) != 0
                    }) {
                        writer.break_parent();
                    }
                    return Ok(TypeOutput::closed());
                }
                Ok(output)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::with_asserted_type;

    fn check(source: &str, owners: &[&str]) {
        with_asserted_type(source, |formatter, node| {
            let ast = formatter.ast;
            let TsTypeData::TsConditionalType(node) = ast.ts_type_data(node) else {
                panic!("expected a conditional type")
            };
            let decisions = |check, body: &ConditionalBody<'_>| {
                let types = [check, body.extends, body.consequent, body.alternate];
                let tokens = [&body.head, &body.question, &body.colon];
                (
                    types.map(|t| (t.source_owner, t.source_head)),
                    tokens.map(|b| match b.source.as_deref() {
                        None => ("formatted", None),
                        Some(ConditionalTypeLayout::Formatted { after, .. }) => {
                            ("formatted", Some(after.source_end()))
                        }
                        Some(ConditionalTypeLayout::Source { .. }) => ("source", None),
                        Some(ConditionalTypeLayout::Preceding { .. }) => ("preceding", None),
                        Some(ConditionalTypeLayout::Suppressed(_)) => ("suppressed", None),
                    }),
                )
            };
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                let (check, body) = f.prepare_conditional_type(node).unwrap();
                f.comments.claim(&comments[..claimed]).unwrap();
                let (after, after_body) = f.prepare_conditional_type(node).unwrap();
                let (targets, slots) = decisions(after, &after_body);
                assert_eq!((targets, slots), decisions(check, &body));
                let selected: Vec<_> = targets
                    .iter()
                    .filter_map(|(owner, _)| owner.map(|n| f.source(n.span(ast))))
                    .collect();
                assert_eq!(selected, owners);

                let mut writer = Writer::new(f.allocator);
                let output = f
                    .format_conditional_members(
                        ConditionalCheck::Type(check),
                        body,
                        TypeLayout::Root,
                        None,
                        &mut writer,
                    )
                    .unwrap();
                f.format_expression_tail(output.pending, &mut writer)
                    .unwrap();
                assert!(f.comments.first().is_none());
                let printed = writer.finish().print(f.options.into());
                for comment in comments {
                    let text = f.source(comment.span);
                    let remaining = comments[claimed..]
                        .iter()
                        .filter(|c| f.source(c.span) == text)
                        .count();
                    assert_eq!(printed.matches(text).count(), remaining);
                }
            }
        });
    }

    #[test]
    fn conditional_type_comments() {
        check(
            "value as T /* prettier-ignore */ extends U ? A : B;",
            &["T"],
        );

        check(
            "value as T extends /* prettier-ignore */ N . U ? A : B;",
            &["N . U"],
        );

        check(
            "value as T extends /* prettier-ignore */ (U /* inner */) ? A : B;",
            &["U"],
        );

        check(
            "value as T extends\n/* prettier-ignore */\nU | V ? A : B;",
            &["U | V"],
        );

        check(
            "value as T extends\n/* prettier-ignore */\n| U | V ? A : B;",
            &["| U | V"],
        );

        check(
            "value as T extends U /* prettier-ignore */ ? A : B;",
            &["U"],
        );

        check(
            "value as T extends U ? /* prettier-ignore */ N . A : B;",
            &["N . A"],
        );

        check(
            "value as T extends U ? A /* prettier-ignore */ : B;",
            &["A"],
        );

        check(
            "value as T extends U ? A : /* prettier-ignore */ N . B;",
            &["N . B"],
        );

        check(
            "value as T extends U ? A : /* prettier-ignore */ N /* nested */ . B;",
            &["N /* nested */ . B"],
        );

        check(
            "value as T extends U ? V extends W ? A : B /* tail */ : C;",
            &[],
        );

        check(
            "value as T /* prettier-ignore */ extends U ? A : /* prettier-ignore */ B;",
            &["T", "B"],
        );

        check(
            "value as T /* fake extends */ extends U /* fake ? */ ? A /* fake : */ : B;",
            &[],
        );
    }
}
