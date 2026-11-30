//! Real type members share a body while retaining their key, signature, and tail owners.

use swc_next_ecma_ast::{
    Comment, CommentKind, FormalParameters, GetSpan, PropertyKey, Span, SubRange,
    TsCallSignatureDeclaration, TsConstructSignatureDeclaration, TsIndexSignature,
    TsIndexSignatureParameter, TsMethodSignature, TsMethodSignatureKind, TsPropertySignature,
    TsThisParameter, TsType, TsTypeAnnotation, TsTypeData, TsTypeElement, TsTypeElementData,
    TsTypeLiteral, TsTypeParameterDeclaration,
};

use super::callable::{
    AnnotationContent, SignatureGenerics, SignatureIncoming, SignatureResultLayout,
    SignatureReturn, SignatureReturnDelimiter, SignatureReturnEolTarget,
};
use super::{Formatter, PreparedType, TypeContext, TypeGap, TypeLayout, TypeOutput};
use crate::formatter::comments::{
    CommentBoundary, CommentGap, CommentRunLayout, ExpressionTail, PreparedCommentAdjacency,
    SourceCommentText,
};
use crate::formatter::expressions::objects::{PropertyKeyContext, PropertyKeyQuoting};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lists::{FollowingItem, ListLayout, Separator, TrailingCommaPolicy};
use crate::formatter::member_separator::{
    MemberBody, MemberSeparator, ts_member_modifier, ts_member_modifier_needs_separator,
};
use crate::formatter::parameters::list::CallableParameters;
use crate::formatter::suppression::{
    ContentMode, DelimitedFollowing, DelimitedSuppression, SuppressionPosition,
};
use crate::{
    FormatError,
    document::{BodyOpening, GroupRequest, Writer},
};

struct MemberKey<'ast> {
    node: PropertyKey,
    computed: Option<Span>,
    end: u32,
    mode: ContentMode,
    prefix: Option<(&'static str, TypeGap<'ast>)>,
    leading: Option<TypeMemberLeading<'ast>>,
}

enum TypeMemberLeading<'ast> {
    Source(Span),
    Formatted {
        comments: &'ast [Comment],
        gap: CommentGap,
    },
}

struct PropertyMember<'ast> {
    key: MemberKey<'ast>,
    optional: bool,
    optional_before: Option<TypeGap<'ast>>,
    annotation: Option<(PreparedType, PropertyAnnotationPrefix<'ast>)>,
    ending: Option<TypeGap<'ast>>,
    riding: Option<ExpressionTail<'ast>>,
}

enum PropertyAnnotationPrefix<'ast> {
    SourceKey(Span),
    SourceType(super::SourceTypeOperator),
    Formatted {
        before: CommentBoundary<'ast>,
        after: CommentBoundary<'ast>,
    },
}

#[derive(Clone, Copy)]
enum MemberSignatureOwner {
    Method(TsMethodSignature),
    Call(TsCallSignatureDeclaration),
    Construct(TsConstructSignatureDeclaration),
}

struct MemberSignatureParts {
    parameters: FormalParameters,
    receiver: Option<TsThisParameter>,
    generics: Option<TsTypeParameterDeclaration>,
    result: Option<TsTypeAnnotation>,
}

impl MemberSignatureOwner {
    fn parts(self, ast: &swc_next_ecma_ast::Ast<'_>) -> MemberSignatureParts {
        match self {
            Self::Method(node) => MemberSignatureParts {
                parameters: node.params(ast),
                receiver: node.this_param(ast),
                generics: node.type_parameters(ast),
                result: node.return_type(ast),
            },
            Self::Call(node) => MemberSignatureParts {
                parameters: node.params(ast),
                receiver: node.this_param(ast),
                generics: node.type_parameters(ast),
                result: node.return_type(ast),
            },
            Self::Construct(node) => MemberSignatureParts {
                parameters: node.params(ast),
                receiver: None,
                generics: node.type_parameters(ast),
                result: node.return_type(ast),
            },
        }
    }
}

struct SignatureMember<'ast> {
    key: Option<MemberKey<'ast>>,
    construct: bool,
    optional: bool,
    optional_before: Option<TypeGap<'ast>>,
    prefix: TypeGap<'ast>,
    generics: Option<(TsTypeParameterDeclaration, ContentMode, TypeGap<'ast>)>,
    parameters: CallableParameters,
    result: Option<SignatureReturn<'ast>>,
}

pub(in crate::formatter) struct PreparedIndexSignature<'ast> {
    parameters: SubRange<TsIndexSignatureParameter>,
    content_end: u32,
    opening: u32,
    closing: u32,
    prefix: IndexSignaturePrefix<'ast>,
    leading: Option<TypeMemberLeading<'ast>>,
    closing_gap: TypeGap<'ast>,
    source_head: Option<TsIndexSignatureParameter>,
    source_tail: Option<TsIndexSignatureParameter>,
    result: SignatureReturn<'ast>,
}

#[derive(Clone, Copy)]
enum IndexModifier {
    Static,
    Readonly,
}

impl IndexModifier {
    fn keyword(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Readonly => "readonly",
        }
    }
}

enum IndexSignaturePrefix<'ast> {
    Bare,
    One(IndexModifier, TypeGap<'ast>),
    Two {
        first: (IndexModifier, TypeGap<'ast>),
        second: (IndexModifier, TypeGap<'ast>),
    },
}

impl PreparedIndexSignature<'_> {
    pub(in crate::formatter) fn content_end(&self) -> u32 {
        self.content_end
    }

    pub(in crate::formatter) fn starts_with_bracket(&self) -> bool {
        matches!(self.prefix, IndexSignaturePrefix::Bare)
    }

    pub(in crate::formatter) fn protect_result_type(&mut self) {
        if let AnnotationContent::Type(node) = &mut self.result.content {
            node.source_owner = Some(node.node);
        }
    }
}

enum MemberContent<'ast> {
    Source(Span),
    Property(PropertyMember<'ast>),
    Signature(SignatureMember<'ast>),
    Index(PreparedIndexSignature<'ast>),
}

#[derive(Clone, Copy)]
struct MemberHandle {
    node: TsTypeElement,
    data: TsTypeElementData,
}

impl MemberHandle {
    fn span(self, ast: &swc_next_ecma_ast::Ast<'_>) -> Span {
        self.node.span(ast)
    }

    fn result_type(self, ast: &swc_next_ecma_ast::Ast<'_>) -> Option<TsType> {
        let annotation = match self.data {
            TsTypeElementData::TsPropertySignature(node) => node.type_annotation(ast),
            TsTypeElementData::TsMethodSignature(node) => node.return_type(ast),
            TsTypeElementData::TsCallSignatureDeclaration(node) => node.return_type(ast),
            TsTypeElementData::TsConstructSignatureDeclaration(node) => node.return_type(ast),
            TsTypeElementData::TsIndexSignature(node) => Some(node.type_annotation(ast)),
        };
        annotation.map(|annotation| annotation.type_annotation(ast))
    }
}

#[derive(Clone, Copy)]
pub(super) enum TypeMemberBodyKind {
    Literal,
    Interface,
}

impl TypeMemberBodyKind {
    fn separator_body(self) -> MemberBody {
        match self {
            Self::Literal => MemberBody::TypeLiteral,
            Self::Interface => MemberBody::Interface,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct IncomingTypeMember {
    pub(super) node: TsTypeElement,
    pub(super) mode: ContentMode,
}

#[derive(Default)]
pub(super) struct TypeMemberBodyIncoming {
    pub(super) member: Option<IncomingTypeMember>,
    pub(super) opening: BodyOpening,
}

#[derive(Clone, Copy)]
enum MemberGapRole {
    Between(Option<Span>),
    Closing(Option<Span>),
}

impl MemberGapRole {
    fn separator(self) -> Option<Span> {
        match self {
            Self::Between(separator) | Self::Closing(separator) => separator,
        }
    }
}

struct PreparedMember<'ast> {
    content_end: u32,
    next_start: u32,
    following_mode: ContentMode,
    separator: Option<Span>,
    // The delimiter keeps an own-line directive attached to this member across formatting passes.
    anchors_directive: bool,
    content: MemberContent<'ast>,
    before_separator: Option<TypeGap<'ast>>,
}

enum SeparatorRequirement {
    Optional,
    Required,
    BeforeAccessor(TsMethodSignature),
}

struct SourceMemberGap<'ast> {
    before_separator: Option<TypeGap<'ast>>,
    following: Span,
}

enum MemberGap<'ast> {
    Source(SourceMemberGap<'ast>),
    Formatted {
        trailing: CommentBoundary<'ast>,
        leading: &'ast [Comment],
        next_start: u32,
    },
}

enum MemberClosing {
    Source(Span),
    Formatted(CommentGap),
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn type_member_separator_at_close(
        separator: MemberSeparator,
        closing: CommentGap,
    ) -> MemberSeparator {
        if matches!(
            (separator, closing),
            (
                MemberSeparator::IfBreak,
                CommentGap::Source(LineConstraint::SameLine)
            )
        ) {
            MemberSeparator::Omit
        } else {
            separator
        }
    }

    pub(super) fn type_body_expands(&self, opening_end: u32, first_start: u32) -> bool {
        self.line_breaks(opening_end, first_start) != 0
    }

    pub(super) fn format_type_literal_body(
        &mut self,
        node: TsTypeLiteral,
        layout: TypeLayout,
        opening: BodyOpening,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.format_type_member_body_with_layout(
            node.span(self.ast),
            node.members(self.ast),
            TypeMemberBodyKind::Literal,
            TypeMemberBodyIncoming {
                opening,
                ..TypeMemberBodyIncoming::default()
            },
            layout,
            writer,
        )?;
        Ok(TypeOutput::closed())
    }

    pub(super) fn format_type_member_body(
        &mut self,
        span: Span,
        members: SubRange<TsTypeElement>,
        kind: TypeMemberBodyKind,
        incoming: TypeMemberBodyIncoming,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_type_member_body_with_layout(
            span,
            members,
            kind,
            incoming,
            TypeLayout::Root,
            writer,
        )
    }

    fn format_type_member_body_with_layout(
        &mut self,
        span: Span,
        members: SubRange<TsTypeElement>,
        kind: TypeMemberBodyKind,
        incoming: TypeMemberBodyIncoming,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let TypeMemberBodyIncoming {
            member: incoming,
            opening,
        } = incoming;
        let content = Span::new(span.start + 1, span.end - 1);
        let quoting = self.property_key_quoting(|| {
            members.iter().any(|id| {
                let member = ast.get_node_in_sub_range(id);
                let (key, computed, context) = match ast.ts_type_element_data(member) {
                    TsTypeElementData::TsPropertySignature(property) => (
                        property.key(ast),
                        property.computed(ast),
                        PropertyKeyContext::TypeProperty,
                    ),
                    TsTypeElementData::TsMethodSignature(method) => (
                        method.key(ast),
                        method.computed(ast),
                        PropertyKeyContext::TypeMethod,
                    ),
                    _ => return false,
                };
                self.property_key_requires_quotes(key, computed, context)
            })
        });
        let mut members = members
            .iter()
            .map(|id| {
                let node = ast.get_node_in_sub_range(id);
                MemberHandle {
                    node,
                    data: ast.ts_type_element_data(node),
                }
            })
            .peekable();
        let Some(first) = members.next() else {
            let source_comments = self.source_comments_in_range(content);
            if self.content_mode(source_comments) == ContentMode::Verbatim {
                return self.format_verbatim_with_comments(span, source_comments, writer);
            }
            let boundary =
                self.prepare_comment_boundary(source_comments, content.start, content.end);
            let boundary = boundary.pending(&self.comments);
            let Some(first_comment) = boundary.first_comment_start() else {
                writer.text("{}");
                return Ok(());
            };
            let can_relocate = self
                .comment_binding(source_comments, content, None)
                .allows_relocation(None);
            let comment_layout = if can_relocate {
                CommentRunLayout::Lines
            } else {
                CommentRunLayout::Source
            };
            let expanded = matches!(kind, TypeMemberBodyKind::Interface)
                || source_comments
                    .iter()
                    .any(|comment| comment.kind == CommentKind::Line);
            let mut write = |writer: &mut Writer<'ast>| {
                writer.text("{");
                writer.indent(|writer| {
                    self.line_constraint(boundary.source_end(), first_comment)
                        .write(writer, FlatSeparator::Empty, |writer| {
                            if expanded {
                                writer.hard_line();
                            } else {
                                writer.soft_line();
                            }
                        });
                    self.format_comment_boundary_with_layout(&boundary, comment_layout, writer)
                })?;
                boundary
                    .line_constraint()
                    .write(writer, FlatSeparator::Empty, |writer| {
                        if expanded {
                            writer.hard_line();
                        } else {
                            writer.soft_line();
                        }
                    });
                writer.text("}");
                Ok(())
            };
            return if layout == TypeLayout::SignatureParameter {
                write(writer)
            } else {
                opening.group(writer, GroupRequest::from(expanded), None, write)
            };
        };
        let first_start = first.span(ast).start;
        let leading_span = Span::new(content.start, first_start);
        let leading_comments = self.source_comments_in_range(leading_span);
        let mut mode = incoming
            .filter(|member| member.node == first.node)
            .map_or_else(|| self.content_mode(leading_comments), |member| member.mode);
        let body_always_breaks = matches!(kind, TypeMemberBodyKind::Interface);
        let expanded = body_always_breaks || self.type_body_expands(content.start, first_start);
        let mut write = |writer: &mut Writer<'ast>| {
            writer.text("{");
            let closing = writer.indent(|writer| {
                self.format_member_opening(
                    self.comments.pending_suffix(leading_comments),
                    content.start,
                    first_start,
                    kind,
                    writer,
                )?;
                let mut node = first;
                let mut next = members.next();
                let mut prepared_next = None;
                loop {
                    let prepared = match prepared_next.take() {
                        Some(prepared) => prepared,
                        None => self.prepare_type_member(node, next, content.end, mode)?,
                    };
                    mode = prepared.following_mode;
                    let source = matches!(prepared.content, MemberContent::Source(_));
                    let gap_span = Span::new(prepared.content_end, prepared.next_start);
                    let role = if next.is_some() {
                        MemberGapRole::Between(prepared.separator)
                    } else {
                        MemberGapRole::Closing(prepared.separator)
                    };
                    // An ignored member without a source separator relies on the
                    // original newline. Adding a separator would change its raw owner.
                    let mut gap = if source && prepared.separator.is_none() && next.is_some() {
                        MemberGap::Source(SourceMemberGap {
                            before_separator: None,
                            following: gap_span,
                        })
                    } else {
                        self.prepare_member_gap(gap_span, role)
                    };
                    // The prepared key can remain verbatim even when its member is
                    // formatted. Its actual printed kind determines contextual tokens;
                    // diagnostic-covered members can also require a same-line separator.
                    let required_separator = if !source
                        && MemberSeparator::needs_requirement(self.options.semicolons)
                    {
                        let required = match self.type_member_separator_requirement(
                            node,
                            &prepared.content,
                            next,
                            kind,
                            quoting,
                        ) {
                            SeparatorRequirement::Optional => false,
                            SeparatorRequirement::Required => true,
                            SeparatorRequirement::BeforeAccessor(accessor) => {
                                let following = self.prepare_type_member(
                                    next.expect("accessor follows a property"),
                                    members.peek().copied(),
                                    content.end,
                                    mode,
                                )?;
                                let required = !self
                                    .type_accessor_head_breaks_line(accessor, &following.content);
                                prepared_next = Some(following);
                                required
                            }
                        };
                        // A source-owned gap can keep two members on the same
                        // line even when their enclosing body has expanded.
                        required
                            || next.is_some()
                                && (self.line_constraint(gap_span.start, gap_span.end)
                                    == LineConstraint::SameLine
                                    || matches!(&gap, MemberGap::Source(gap)
                                        if self.source_line_breaks(gap.following.start, gap.following.end) == 0)
                                    || matches!(
                                        &gap,
                                        MemberGap::Formatted { trailing, .. }
                                            if matches!(trailing.gap(), CommentGap::Source(LineConstraint::SameLine))
                                    ))
                    } else {
                        false
                    };
                    let separator = if source {
                        MemberSeparator::Omit
                    } else {
                        MemberSeparator::select(
                            kind.separator_body(),
                            self.options.semicolons,
                            next.is_some(),
                            required_separator || prepared.anchors_directive,
                        )
                    };
                    let separator = if let MemberGap::Formatted { trailing, .. } = &gap {
                        Self::type_member_separator_at_close(separator, trailing.gap())
                    } else {
                        separator
                    };
                    let continuation_width = if prepared.before_separator.is_none()
                        && matches!(&gap, MemberGap::Formatted { trailing, .. } if trailing.is_empty())
                    {
                        separator.minimum_width(body_always_breaks)
                    } else {
                        0
                    };
                    let after_separator = match &prepared.content {
                        MemberContent::Property(property) => property
                            .riding
                            .as_ref()
                            .map(|packet| (self.comments.pending_suffix(packet.comments), packet.source_end)),
                        _ => None,
                    };
                    let mut tail = self.format_type_member(prepared, quoting, continuation_width, writer)?;
                    let adjacency = after_separator.map_or_else(
                        || PreparedCommentAdjacency::after_tail(tail.as_ref()),
                        |(comments, _)| PreparedCommentAdjacency::after_comments(comments),
                    );
                    if let MemberGap::Source(source_gap) = &mut gap
                        && let Some(before) = source_gap.before_separator.take()
                    {
                        let adjacency =
                            self.format_expression_tail_adjacency(tail.take(), writer)?;
                        match before {
                            TypeGap::Source(span) => self.format_verbatim_with_comments(
                                span, self.source_comments_in_range(span), writer
                            )?,
                            TypeGap::Formatted(boundary) => {
                                self.format_comment_boundary_after(&boundary.pending(&self.comments), adjacency, writer)?;
                                boundary.line_constraint().write(writer, FlatSeparator::Empty, |_| {});
                            }
                        }
                    }
                    let emit_tail_after_separator = !source
                        && self
                            .type_tail_continuation_gap(tail.as_ref(), false)
                            .is_some();
                    if !emit_tail_after_separator {
                        self.format_expression_tail(tail.take(), writer)?;
                    }
                    separator.write(writer);
                    self.format_expression_tail(tail, writer)?;
                    if let Some((comments, end)) = after_separator {
                        self.format_comment_run(
                            comments,
                            CommentRunLayout::SourceAfter(end),
                            writer,
                        )?;
                    }
                    let Some(following) = next else {
                        return match gap {
                            MemberGap::Source(source) => {
                                Ok(MemberClosing::Source(source.following))
                            }
                            MemberGap::Formatted { trailing, .. } => {
                                self.format_comment_boundary_after(&trailing.pending(&self.comments), adjacency, writer)?;
                                Ok(MemberClosing::Formatted(trailing.gap()))
                            }
                        };
                    };
                    self.format_member_gap(gap, role, kind, adjacency, writer)?;
                    node = following;
                    next = members.next();
                }
            })?;
            match closing {
                MemberClosing::Source(span) => self.format_verbatim_with_comments(
                    span,
                    self.source_comments_in_range(span),
                    writer,
                )?,
                MemberClosing::Formatted(gap) => gap.constraint().write(
                    writer,
                    FlatSeparator::space_if(self.options.bracket_spacing),
                    |writer| {
                        if matches!(kind, TypeMemberBodyKind::Interface) {
                            writer.hard_line();
                        } else {
                            FlatSeparator::space_if(self.options.bracket_spacing)
                                .write_breakable(writer);
                        }
                    },
                ),
            }
            writer.text("}");
            Ok(())
        };
        if layout == TypeLayout::SignatureParameter {
            write(writer)
        } else {
            opening.group(writer, GroupRequest::from(expanded), None, write)
        }
    }

    fn format_member_opening(
        &mut self,
        comments: &'ast [Comment],
        start: u32,
        next_start: u32,
        kind: TypeMemberBodyKind,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let spaced = self.options.bracket_spacing;
        let leading_start = comments
            .first()
            .map_or(next_start, |comment| comment.span.start);
        let flat = FlatSeparator::space_if(spaced);
        self.line_constraint(start, leading_start)
            .write(writer, flat, |writer| {
                if matches!(kind, TypeMemberBodyKind::Interface) {
                    writer.hard_line();
                } else {
                    flat.write_breakable(writer);
                }
            });
        if let Some(last) = comments.last() {
            self.comments.claim(comments)?;
            self.format_comment_run(comments, CommentRunLayout::Source, writer)?;
            self.line_constraint(last.span.end, next_start).write(
                writer,
                FlatSeparator::Space,
                |writer| self.comment_gap_after(*last, next_start, writer),
            );
        }
        Ok(())
    }

    fn prepare_member_gap(&self, gap: Span, role: MemberGapRole) -> MemberGap<'ast> {
        let comments = self.source_comments_in_range(gap);
        let separator = role
            .separator()
            .filter(|separator| gap.start <= separator.start && separator.end <= gap.end);
        let same_line_directive = matches!(role, MemberGapRole::Between(_))
            && separator.is_some_and(|separator| {
                comments.iter().any(|&comment| {
                    comment.span.end <= separator.start
                        && self.comment_is_diagnostic_directive(comment)
                        && self.line_constraint(comment.span.end, gap.end)
                            == LineConstraint::SameLine
                })
            });
        if same_line_directive || self.content_mode(comments) == ContentMode::Verbatim {
            let (before_separator, following) = match separator {
                Some(separator) => {
                    let count =
                        comments.partition_point(|comment| comment.span.end <= separator.start);
                    let before = &comments[..count];
                    let before_separator = (!before.is_empty()).then(|| {
                        let prefix = Span::new(gap.start, separator.start);
                        if !self
                            .comment_binding(before, prefix, None)
                            .allows_relocation(None)
                        {
                            TypeGap::Source(prefix)
                        } else {
                            TypeGap::Formatted(self.prepare_comment_boundary(
                                before,
                                prefix.start,
                                prefix.end,
                            ))
                        }
                    });
                    (before_separator, Span::new(separator.end, gap.end))
                }
                None => (None, gap),
            };
            return MemberGap::Source(SourceMemberGap {
                before_separator,
                following,
            });
        }
        let (trailing, leading) = match role {
            MemberGapRole::Between(separator) => {
                let before_separator = separator.map_or(0, |separator| {
                    comments.partition_point(|comment| comment.span.end <= separator.start)
                });
                self.split_separator_comments(comments, before_separator, gap.start, Some(gap.end))
            }
            MemberGapRole::Closing(_) => (comments, &[][..]),
        };
        let leading_start = leading
            .first()
            .map_or(gap.end, |comment| comment.span.start);
        MemberGap::Formatted {
            trailing: self.prepare_comment_boundary(trailing, gap.start, leading_start),
            leading,
            next_start: gap.end,
        }
    }

    fn format_member_gap(
        &mut self,
        gap: MemberGap<'ast>,
        role: MemberGapRole,
        kind: TypeMemberBodyKind,
        adjacency: PreparedCommentAdjacency,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let spaced = self.options.bracket_spacing || matches!(role, MemberGapRole::Between(_));
        let flat = FlatSeparator::space_if(spaced);
        match gap {
            MemberGap::Source(gap) => {
                let span = gap.following;
                let source =
                    self.format_delimited_source_gap(span, DelimitedFollowing::Node, writer)?;
                self.source_line_constraint(source.end, span.end).write(
                    writer,
                    flat,
                    Writer::hard_line,
                );
                Ok(())
            }
            MemberGap::Formatted {
                trailing,
                leading,
                next_start,
            } => {
                self.format_comment_boundary_after(
                    &trailing.pending(&self.comments),
                    adjacency,
                    writer,
                )?;
                let leading = self.comments.pending_suffix(leading);
                let leading_start = leading
                    .first()
                    .map_or(next_start, |comment| comment.span.start);
                if matches!(role, MemberGapRole::Between(_))
                    && self.next_line_is_empty(trailing.end(), leading_start)
                {
                    self.line_constraint(trailing.end(), leading_start).write(
                        writer,
                        flat,
                        |writer| {
                            writer.hard_line();
                            writer.hard_line();
                        },
                    );
                } else {
                    trailing.line_constraint().write(writer, flat, |writer| {
                        if matches!(kind, TypeMemberBodyKind::Interface) {
                            writer.hard_line();
                        } else {
                            flat.write_breakable(writer);
                        }
                    });
                }
                if let Some(last) = leading.last() {
                    self.comments.claim(leading)?;
                    self.format_comment_run(leading, CommentRunLayout::Source, writer)?;
                    self.line_constraint(last.span.end, next_start).write(
                        writer,
                        FlatSeparator::Space,
                        |writer| self.comment_gap_after(*last, next_start, writer),
                    );
                }
                Ok(())
            }
        }
    }

    fn type_member_separator_requirement(
        &self,
        member: MemberHandle,
        content: &MemberContent<'ast>,
        next: Option<MemberHandle>,
        kind: TypeMemberBodyKind,
        quoting: PropertyKeyQuoting,
    ) -> SeparatorRequirement {
        if next.is_some()
            && member
                .result_type(self.ast)
                .is_some_and(|node| super::type_requires_terminator(node, self.ast))
        {
            return SeparatorRequirement::Required;
        }
        let MemberContent::Property(property) = content else {
            return SeparatorRequirement::Optional;
        };
        if property.annotation.is_some() {
            return SeparatorRequirement::Optional;
        }
        // A call signature can extend an unannotated property into a method signature.
        if next.is_some_and(|next| {
            matches!(next.data, TsTypeElementData::TsCallSignatureDeclaration(_))
        }) {
            return SeparatorRequirement::Required;
        }
        if property.key.computed.is_some() {
            return SeparatorRequirement::Optional;
        }
        let name = self.property_key_identifier(
            property.key.node,
            PropertyKeyContext::TypeProperty,
            property.key.mode,
            quoting,
        );
        if kind.separator_body().bare_name_requires_separator(
            name,
            next.is_some(),
            !property.optional,
        ) {
            return SeparatorRequirement::Required;
        }
        if property.optional || !name.is_some_and(ts_member_modifier) {
            return SeparatorRequirement::Optional;
        }
        let ast = self.ast;
        let (key, computed, context) = match next.map(|next| next.data) {
            Some(TsTypeElementData::TsMethodSignature(method)) => {
                if matches!(
                    method.kind(ast),
                    TsMethodSignatureKind::Get | TsMethodSignatureKind::Set
                ) {
                    // Type-member lookahead skips modifier tokens before checking an accessor head.
                    return SeparatorRequirement::BeforeAccessor(method);
                }
                (
                    method.key(ast),
                    method.computed(ast),
                    PropertyKeyContext::TypeMethod,
                )
            }
            Some(TsTypeElementData::TsPropertySignature(property)) => (
                property.key(ast),
                property.computed(ast),
                PropertyKeyContext::TypeProperty,
            ),
            _ => return SeparatorRequirement::Optional,
        };
        let next_name = (!computed)
            .then(|| self.property_key_identifier(key, context, ContentMode::Formatted, quoting))
            .flatten();
        if ts_member_modifier_needs_separator(name, next_name, false) {
            SeparatorRequirement::Required
        } else {
            SeparatorRequirement::Optional
        }
    }

    fn type_accessor_head_breaks_line(
        &self,
        accessor: TsMethodSignature,
        content: &MemberContent<'ast>,
    ) -> bool {
        match content {
            MemberContent::Source(span) => {
                let head = Span::new(span.start, accessor.key(self.ast).span(self.ast).start);
                let key_start = if accessor.computed(self.ast) {
                    let Some(opening) = self.find_source_token(head, "[") else {
                        return false;
                    };
                    opening
                } else {
                    head.end
                };
                self.source_line_breaks(head.start, key_start) != 0
            }
            MemberContent::Signature(signature) => {
                let (_, gap) = signature
                    .key
                    .as_ref()
                    .and_then(|key| key.prefix.as_ref())
                    .expect("prepared accessor retains its prefix");
                match gap {
                    TypeGap::Source(span) => self.source_line_breaks(span.start, span.end) != 0,
                    TypeGap::Formatted(boundary) => {
                        if boundary.gap().requires_line() {
                            return true;
                        }
                        let mut previous = None;
                        for &comment in boundary.comments() {
                            let before = previous.map_or_else(
                                || {
                                    self.comment_gap_constraint(
                                        boundary.source_end(),
                                        comment.span.start,
                                    )
                                },
                                |previous| {
                                    self.comment_gap_after_constraint(previous, comment.span.start)
                                },
                            );
                            if matches!(before, LineConstraint::NewLine(_))
                                || comment.kind == CommentKind::Line
                                || self.source_line_breaks(comment.span.start, comment.span.end)
                                    != 0
                            {
                                return true;
                            }
                            previous = Some(comment);
                        }
                        false
                    }
                }
            }
            _ => unreachable!("an accessor is a signature or verbatim member"),
        }
    }

    fn prepare_type_member(
        &self,
        handle: MemberHandle,
        next: Option<MemberHandle>,
        body_end: u32,
        mode: ContentMode,
    ) -> Result<PreparedMember<'ast>, FormatError> {
        let ast = self.ast;
        let node = handle.node;
        let span = node.span(ast);
        let next_start = next.map_or(body_end, |node| node.span(ast).start);
        let suppression = self.delimited_suppression(
            span,
            next_start,
            if next.is_some() {
                DelimitedFollowing::Node
            } else {
                DelimitedFollowing::End
            },
        );
        let following_mode = suppression.map_or(ContentMode::Formatted, |source| source.following);
        let separator = self
            .source(span)
            .as_bytes()
            .last()
            .filter(|&&byte| matches!(byte, b';' | b','))
            .map(|_| Span::new(span.end - 1, span.end));
        if mode == ContentMode::Verbatim
            || suppression.is_some_and(|source| source.preceding.is_some())
        {
            return Ok(PreparedMember {
                content_end: span.end,
                next_start,
                following_mode,
                separator,
                anchors_directive: false,
                content: MemberContent::Source(span),
                before_separator: None,
            });
        }
        let data = handle.data;
        let (content, content_end) = match data {
            TsTypeElementData::TsPropertySignature(property) => {
                let key = self.prepare_member_key(
                    property.key(ast),
                    property.computed(ast),
                    span,
                    property
                        .type_annotation(ast)
                        .map_or(span.end, |annotation| annotation.span(ast).start),
                    property.readonly(ast).then_some("readonly"),
                )?;
                let end = if let Some(annotation) = property.type_annotation(ast) {
                    annotation.span(ast).end
                } else if property.optional(ast) {
                    let gap = Span::new(key.end, span.end);
                    let Some(optional) = self.find_source_token(gap, "?") else {
                        return Err(self.unsupported("type property optional marker", property));
                    };
                    optional + 1
                } else {
                    key.end
                };
                let member = self.prepare_property_member(property, key, end)?;
                (MemberContent::Property(member), end)
            }
            TsTypeElementData::TsMethodSignature(method) => {
                self.prepare_signature_member(node, MemberSignatureOwner::Method(method))?
            }
            TsTypeElementData::TsCallSignatureDeclaration(call) => {
                self.prepare_signature_member(node, MemberSignatureOwner::Call(call))?
            }
            TsTypeElementData::TsConstructSignatureDeclaration(construct) => {
                self.prepare_signature_member(node, MemberSignatureOwner::Construct(construct))?
            }
            TsTypeElementData::TsIndexSignature(index) => {
                if index.r#static(ast) {
                    return Err(self.unsupported("static index signature", index));
                }
                let index = self.prepare_index_signature(index)?;
                let end = index.content_end();
                (MemberContent::Index(index), end)
            }
        };
        let before_separator = separator.and_then(|separator| {
            let gap = Span::new(content_end, separator.start);
            let comments = self.source_comments_in_range(gap);
            if comments.is_empty() {
                return None;
            }
            let bound = !self
                .comment_binding(comments, gap, None)
                .allows_relocation(None);
            let retained = match &content {
                MemberContent::Signature(signature) if signature.result.is_some() => {
                    bound
                        || comments
                            .iter()
                            .all(|comment| comment.kind == CommentKind::Block)
                }
                MemberContent::Property(_) | MemberContent::Index(_) => {
                    !bound
                        && comments
                            .last()
                            .is_some_and(|last| self.line_breaks(content_end, last.span.start) == 0)
                        && comments
                            .iter()
                            .all(|comment| comment.kind == CommentKind::Block)
                }
                _ => false,
            };
            retained.then(|| self.prepare_type_gap(gap, bound))
        });
        let mut prepared = PreparedMember {
            content_end: if before_separator.is_some() {
                separator.map_or(content_end, |separator| separator.start)
            } else {
                content_end
            },
            next_start,
            following_mode,
            separator,
            anchors_directive: false,
            content,
            before_separator,
        };
        if !self.has_suppression {
            return Ok(prepared);
        }
        let trailing = self.source_comments_in_range(Span::new(content_end, span.end));
        if self.content_mode(trailing) == ContentMode::Verbatim {
            prepared.anchors_directive = next.is_some()
                && separator.is_some_and(|token| {
                    self.suppressed_comment_runs(trailing, token.start)
                        .any(|(_, position)| matches!(position, SuppressionPosition::OwnLine))
                });
            match &mut prepared.content {
                MemberContent::Property(property) => match &mut property.annotation {
                    Some((node, _)) => node.source_owner = Some(node.node),
                    None => prepared.content = MemberContent::Source(span),
                },
                MemberContent::Signature(signature) => {
                    match signature.result.as_mut().map(|result| &mut result.content) {
                        Some(AnnotationContent::Type(node)) => node.source_owner = Some(node.node),
                        Some(AnnotationContent::Wrapper(_)) => {}
                        None => prepared.content = MemberContent::Source(span),
                    }
                }
                MemberContent::Index(index) => index.protect_result_type(),
                MemberContent::Source(_) => {}
            }
            if matches!(prepared.content, MemberContent::Source(_)) {
                prepared.content_end = span.end;
            }
        }
        Ok(prepared)
    }

    fn prepare_member_key(
        &self,
        node: PropertyKey,
        computed: bool,
        span: Span,
        following_start: u32,
        keyword: Option<&'static str>,
    ) -> Result<MemberKey<'ast>, FormatError> {
        let key = node.span(self.ast);
        let computed = if computed {
            let before = Span::new(span.start, key.start);
            let after = Span::new(key.end, following_start);
            let Some(opening) = self.find_source_token(before, "[") else {
                return Err(self.unsupported("type member computed opening", node));
            };
            let Some(closing) = self.find_source_token(after, "]") else {
                return Err(self.unsupported("type member computed closing", node));
            };
            Some(Span::new(opening, closing + 1))
        } else {
            None
        };
        let start = computed.map_or(key.start, |span| span.start);
        let keyword = keyword
            .map(|keyword| {
                let search = Span::new(span.start, start);
                let position = self
                    .find_source_token(search, keyword)
                    .ok_or_else(|| self.unsupported("type member keyword boundary", node))?;
                Ok::<_, FormatError>((
                    keyword,
                    Span::new(position, position + keyword.len() as u32),
                ))
            })
            .transpose()?;
        let leading_end = keyword.map_or(start, |(_, span)| span.start);
        let leading = self.prepare_type_member_leading(Span::new(span.start, leading_end));
        let prefix = keyword.map(|(keyword, token)| {
            let gap = Span::new(token.end, start);
            (
                keyword,
                self.prepare_type_gap(
                    gap,
                    self.has_suppression && self.source_content_mode(gap) == ContentMode::Verbatim,
                ),
            )
        });
        let source_prefix = matches!(leading, Some(TypeMemberLeading::Source(_)))
            || matches!(prefix, Some((_, TypeGap::Source(_))));
        let mode = if source_prefix {
            ContentMode::Verbatim
        } else {
            ContentMode::Formatted
        };
        Ok(MemberKey {
            node,
            computed,
            end: computed.map_or(key.end, |span| span.end),
            mode,
            prefix,
            leading,
        })
    }

    fn prepare_property_member(
        &self,
        node: TsPropertySignature,
        mut key: MemberKey<'ast>,
        content_end: u32,
    ) -> Result<PropertyMember<'ast>, FormatError> {
        let ast = self.ast;
        let mut riding = None;
        let mut optional_before = None;
        let annotation = node
            .type_annotation(ast)
            .map(|annotation| {
                let mut type_node =
                    self.prepare_type(annotation.type_annotation(ast), ContentMode::Formatted);
                let gap = Span::new(key.end, type_node.node.span(ast).start);
                let comments = self.source_comments_in_range(gap);
                let Some(colon) = self.find_token(gap, comments, ":") else {
                    return Err(self.unsupported("type property colon", node));
                };
                let (before, after) = comments
                    .split_at(comments.partition_point(|comment| comment.span.end <= colon));
                if self.has_suppression {
                    let mut attachment = None;
                    let before = if key.computed.is_some() {
                        self.source_comments_in_range(Span::new(key.node.span(ast).end, colon))
                    } else {
                        before
                    };
                    for (_, position) in self.suppressed_comment_runs(before, colon) {
                        if matches!(position, SuppressionPosition::OwnLine) {
                            let attachment = attachment
                                .get_or_insert_with(|| self.type_attachment_head(type_node.node));
                            self.select_type_head_with_attachment(
                                &mut type_node,
                                attachment,
                                position,
                            );
                        } else {
                            key.mode = ContentMode::Verbatim;
                        }
                    }
                    if self.content_mode(after) == ContentMode::Verbatim {
                        let attachment = attachment
                            .get_or_insert_with(|| self.type_attachment_head(type_node.node));
                        self.resolve_type_head_comments(&mut type_node, attachment, after, gap.end);
                    }
                    if let Some(attachment) = attachment {
                        self.finalize_type_head(&mut type_node, &attachment, comments);
                    }
                }
                let type_node = self.normalize_type_head(type_node)?;
                let can_relocate = key.mode == ContentMode::Formatted
                    && type_node.source_owner.is_none()
                    && after.last().is_some_and(|comment| {
                        comment.kind == CommentKind::Line
                            && self.line_breaks(colon + 1, comment.span.start) == 0
                    })
                    && self
                        .source_comments_in_range(type_node.node.span(ast))
                        .is_empty()
                    && self
                        .comment_binding(after, Span::new(colon + 1, gap.end), None)
                        .allows_relocation(None);
                let type_node = if can_relocate {
                    self.normalize_property_type_head(type_node)?
                } else {
                    type_node
                };
                let after = if can_relocate
                    && !matches!(
                        type_node.data,
                        TsTypeData::TsUnionType(_)
                            | TsTypeData::TsIntersectionType(_)
                            | TsTypeData::TsParenthesizedType(_)
                    ) {
                    riding = Some(ExpressionTail {
                        source_end: colon + 1,
                        comments: after,
                    });
                    &[][..]
                } else {
                    after
                };
                let prefix = if key.mode == ContentMode::Verbatim {
                    PropertyAnnotationPrefix::SourceKey(gap)
                } else if type_node.source_owner.is_some() {
                    PropertyAnnotationPrefix::SourceType(super::SourceTypeOperator::new(
                        gap,
                        Span::new(colon, colon + 1),
                    ))
                } else {
                    let (before, start) = if node.optional(ast) && !before.is_empty() {
                        let marker_gap = Span::new(gap.start, colon);
                        let marker = self.find_token(marker_gap, before, "?").ok_or_else(|| {
                            self.unsupported("type property optional marker", node)
                        })?;
                        optional_before =
                            Some(self.prepare_type_gap(Span::new(gap.start, marker), false));
                        let split = before.partition_point(|comment| comment.span.end <= marker);
                        (&before[split..], marker + 1)
                    } else {
                        (before, gap.start)
                    };
                    PropertyAnnotationPrefix::Formatted {
                        before: self.prepare_comment_boundary(before, start, colon),
                        after: self.prepare_comment_boundary(after, colon + 1, gap.end),
                    }
                };
                Ok((type_node, prefix))
            })
            .transpose()?;
        let ending = if annotation.is_none() {
            let gap = Span::new(key.end, content_end - u32::from(node.optional(ast)));
            let source =
                self.has_suppression && self.source_content_mode(gap) == ContentMode::Verbatim;
            if source {
                key.mode = ContentMode::Verbatim;
            }
            if self.has_suppression
                && let Some(computed) = key.computed
            {
                let comments = self
                    .source_comments_in_range(Span::new(key.node.span(ast).end, computed.end - 1));
                if self.content_mode(comments) == ContentMode::Verbatim {
                    key.mode = ContentMode::Verbatim;
                }
            }
            Some(self.prepare_type_gap(gap, source))
        } else {
            None
        };
        Ok(PropertyMember {
            key,
            optional: node.optional(ast),
            optional_before,
            annotation,
            ending,
            riding,
        })
    }

    fn normalize_property_type_head(
        &self,
        mut node: PreparedType,
    ) -> Result<PreparedType, FormatError> {
        while let TsTypeData::TsParenthesizedType(parentheses) = node.data {
            let pair = self.prepare_type_parentheses(
                parentheses,
                node.source_owner,
                node.source_head,
                TypeContext::Root,
            );
            if pair.retained {
                break;
            }
            node = self.normalize_type_head(pair.child)?;
        }
        Ok(node)
    }

    fn prepare_signature_member(
        &self,
        node: TsTypeElement,
        owner: MemberSignatureOwner,
    ) -> Result<(MemberContent<'ast>, u32), FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let parts = owner.parts(ast);
        let parameter_span = parts.parameters.span(ast);
        if self.has_suppression
            && parts.receiver.is_none()
            && parts.parameters.items(ast).is_empty()
            && parts.parameters.rest(ast).is_none()
            && self.source_content_mode(Span::new(parameter_span.start + 1, parameter_span.end - 1))
                == ContentMode::Verbatim
        {
            return Ok((MemberContent::Source(span), span.end));
        }
        let head_end = parts
            .generics
            .map_or(parameter_span.start, |node| node.span(ast).start);
        let mut key = match owner {
            MemberSignatureOwner::Method(method) => {
                let keyword = match method.kind(ast) {
                    TsMethodSignatureKind::Method => None,
                    TsMethodSignatureKind::Get => Some("get"),
                    TsMethodSignatureKind::Set => Some("set"),
                };
                Some(self.prepare_member_key(
                    method.key(ast),
                    method.computed(ast),
                    span,
                    head_end,
                    keyword,
                )?)
            }
            _ => None,
        };
        let optional =
            matches!(owner, MemberSignatureOwner::Method(method) if method.optional(ast));
        let construct = matches!(owner, MemberSignatureOwner::Construct(_));
        let prefix_end = key
            .as_ref()
            .map_or(span.start + if construct { 3 } else { 0 }, |key| key.end);
        let head_gap = Span::new(prefix_end, head_end);
        let mut generic_mode = ContentMode::Formatted;
        let mut parameters = self.callable_parameters(parts.parameters, parts.receiver);
        let mut source_return = None;
        let mut incoming = None;
        let head_comments = self.source_comments_in_range(head_gap);
        let head_source = self.content_mode(head_comments) == ContentMode::Verbatim
            || !self
                .comment_binding(head_comments, head_gap, None)
                .allows_relocation(None);
        if head_source {
            for (_, position) in self.suppressed_comment_runs(head_comments, head_end) {
                if key.is_some() && matches!(position, SuppressionPosition::EndOfLine) {
                    if let Some(key) = &mut key {
                        key.mode = ContentMode::Verbatim;
                    }
                } else if parts.generics.is_some() {
                    generic_mode = ContentMode::Verbatim;
                } else {
                    match self.signature_incoming(&parameters, parts.result, &mut incoming)? {
                        SignatureIncoming::Parameter(first) => parameters.suppress_head(first),
                        SignatureIncoming::Return(annotation) => source_return = Some(annotation),
                        SignatureIncoming::Empty => {
                            if let Some(key) = &mut key {
                                key.mode = ContentMode::Verbatim;
                            } else {
                                return Ok((MemberContent::Source(span), span.end));
                            }
                        }
                    }
                }
            }
        }
        let mut optional_before = None;
        let mut prefix_gap = head_gap;
        if optional && !head_source {
            let marker = self
                .find_token(head_gap, head_comments, "?")
                .ok_or_else(|| self.unsupported("type method optional marker", node))?;
            let after = Span::new(marker + 1, head_gap.end);
            let relocate = head_end == parameter_span.start
                && self.prepare_incoming_parameter_head(&mut parameters, after)?;
            if !parameters.has_parameters() && head_end == parameter_span.start {
                optional_before = Some(self.prepare_type_gap(head_gap, false));
                prefix_gap = Span::new(head_gap.end, head_gap.end);
            } else {
                optional_before =
                    Some(self.prepare_type_gap(Span::new(head_gap.start, marker), false));
                prefix_gap = if relocate {
                    Span::new(after.end, after.end)
                } else {
                    after
                };
            }
        } else if construct
            && !head_source
            && head_end == parameter_span.start
            && self.prepare_incoming_parameter_head(&mut parameters, head_gap)?
        {
            prefix_gap = Span::new(head_gap.end, head_gap.end);
        }
        let prefix = if !construct && head_end == parameter_span.start {
            self.prepare_bodyless_parameter_gap(&mut parameters, prefix_gap, head_source)?
        } else {
            self.prepare_type_gap(prefix_gap, head_source)
        };
        let mut generics = parts
            .generics
            .map(|generic| {
                let gap = Span::new(generic.span(ast).end, parameter_span.start);
                let comments = self.source_comments_in_range(gap);
                let source =
                    self.has_suppression && self.content_mode(comments) == ContentMode::Verbatim;
                if source {
                    for (_, position) in self.suppressed_comment_runs(comments, gap.end) {
                        if matches!(position, SuppressionPosition::EndOfLine) {
                            generic_mode = ContentMode::Verbatim;
                        } else {
                            match self.signature_incoming(
                                &parameters,
                                parts.result,
                                &mut incoming,
                            )? {
                                SignatureIncoming::Parameter(first) => {
                                    parameters.suppress_head(first)
                                }
                                SignatureIncoming::Return(annotation) => {
                                    source_return = Some(annotation)
                                }
                                SignatureIncoming::Empty => generic_mode = ContentMode::Verbatim,
                            }
                        }
                    }
                }
                let following = if construct {
                    self.prepare_type_gap(gap, source)
                } else {
                    self.prepare_bodyless_parameter_gap(&mut parameters, gap, source)?
                };
                Ok((generic, generic_mode, following))
            })
            .transpose()?;
        let result = parts.result.map(|annotation| {
            let eol_target = if parameters.has_parameters() {
                SignatureReturnEolTarget::Parameter
            } else if let Some((_, mode, _)) = &mut generics {
                SignatureReturnEolTarget::Header(mode)
            } else if let Some(key) = &mut key {
                SignatureReturnEolTarget::Header(&mut key.mode)
            } else {
                SignatureReturnEolTarget::Annotation
            };
            self.prepare_signature_return(
                parameter_span.end,
                eol_target,
                annotation,
                source_return,
                SignatureReturnDelimiter::Colon,
            )
        });
        self.prepare_callable_parameter_tail(
            &mut parameters,
            result
                .as_ref()
                .map_or(ContentMode::Formatted, |result| result.preceding_mode),
        )?;
        let content_end = parts
            .result
            .map_or(parameter_span.end, |annotation| annotation.span(ast).end);
        Ok((
            MemberContent::Signature(SignatureMember {
                key,
                construct,
                optional,
                optional_before,
                prefix,
                generics,
                parameters,
                result,
            }),
            content_end,
        ))
    }

    pub(in crate::formatter) fn prepare_index_signature(
        &self,
        node: TsIndexSignature,
    ) -> Result<PreparedIndexSignature<'ast>, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let annotation = node.type_annotation(ast);
        let annotation_span = annotation.span(ast);
        let parameters = node.parameters(ast);
        let (Some(first_id), Some(last_id)) = (parameters.first(), parameters.last()) else {
            return Err(self.unsupported("empty index signature", node));
        };
        let first = ast.get_node_in_sub_range(first_id);
        let last = ast.get_node_in_sub_range(last_id);
        let first_start = first.span(ast).start;
        let last_end = last.span(ast).end;
        let before = Span::new(span.start, first_start);
        let (opening, leading, prefix, head_start) =
            self.prepare_index_signature_prefix(node, before)?;
        let after = Span::new(last_end, annotation_span.start);
        let Some(closing) = self.find_source_token(after, "]") else {
            return Err(self.unsupported("index signature closing", node));
        };
        let source_head = if self.has_suppression {
            (self.source_content_mode(Span::new(head_start, first_start)) == ContentMode::Verbatim)
                .then_some(first)
        } else {
            None
        };
        let closing_span = Span::new(last_end, closing);
        let closing_comments = self.source_comments_in_range(closing_span);
        let mut source_return = None;
        let mut source_tail = None;
        if self.has_suppression {
            for (_, position) in self.suppressed_comment_runs(closing_comments, closing) {
                if matches!(position, SuppressionPosition::OwnLine) {
                    source_return = Some(annotation);
                } else {
                    source_tail = Some(last);
                }
            }
        }
        let closing_gap = if self.content_mode(closing_comments) == ContentMode::Verbatim {
            TypeGap::Source(closing_span)
        } else {
            TypeGap::Formatted(self.prepare_comment_boundary(closing_comments, last_end, closing))
        };
        let result = self.prepare_signature_return(
            closing + 1,
            SignatureReturnEolTarget::Parameter,
            annotation,
            source_return,
            SignatureReturnDelimiter::Colon,
        );
        if result.preceding_mode == ContentMode::Verbatim {
            source_tail = Some(last);
        }
        Ok(PreparedIndexSignature {
            parameters,
            content_end: annotation_span.end,
            opening,
            closing,
            prefix,
            leading,
            closing_gap,
            source_head,
            source_tail,
            result,
        })
    }

    fn prepare_index_signature_prefix(
        &self,
        node: TsIndexSignature,
        span: Span,
    ) -> Result<
        (
            u32,
            Option<TypeMemberLeading<'ast>>,
            IndexSignaturePrefix<'ast>,
            u32,
        ),
        FormatError,
    > {
        let ast = self.ast;
        let (opening, comments) = self
            .source_delimiter(span, b'[')
            .ok_or_else(|| self.unsupported("index signature opening", node))?;
        let prefix_span = Span::new(span.start, opening);
        let token = |modifier: IndexModifier| -> Result<Span, FormatError> {
            let keyword = modifier.keyword();
            let start = self
                .find_token(prefix_span, comments, keyword)
                .ok_or_else(|| self.unsupported("index signature modifier boundary", node))?;
            Ok(Span::new(start, start + keyword.len() as u32))
        };
        let static_token = node
            .r#static(ast)
            .then(|| token(IndexModifier::Static))
            .transpose()?;
        let readonly_token = node
            .readonly(ast)
            .then(|| token(IndexModifier::Readonly))
            .transpose()?;
        let gap = |span: Span| {
            self.prepare_type_gap(
                span,
                self.has_suppression && self.source_content_mode(span) == ContentMode::Verbatim,
            )
        };
        let (prefix, head_start, leading_end) = match (static_token, readonly_token) {
            (None, None) => (IndexSignaturePrefix::Bare, opening + 1, opening),
            (Some(token), None) => (
                IndexSignaturePrefix::One(
                    IndexModifier::Static,
                    gap(Span::new(token.end, opening)),
                ),
                token.end,
                token.start,
            ),
            (None, Some(token)) => (
                IndexSignaturePrefix::One(
                    IndexModifier::Readonly,
                    gap(Span::new(token.end, opening)),
                ),
                token.end,
                token.start,
            ),
            (Some(static_token), Some(readonly_token)) => {
                let (first, first_token, second, second_token) =
                    if static_token.start < readonly_token.start {
                        (
                            IndexModifier::Static,
                            static_token,
                            IndexModifier::Readonly,
                            readonly_token,
                        )
                    } else {
                        (
                            IndexModifier::Readonly,
                            readonly_token,
                            IndexModifier::Static,
                            static_token,
                        )
                    };
                (
                    IndexSignaturePrefix::Two {
                        first: (first, gap(Span::new(first_token.end, second_token.start))),
                        second: (second, gap(Span::new(second_token.end, opening))),
                    },
                    second_token.end,
                    first_token.start,
                )
            }
        };
        let leading = self.prepare_type_member_leading(Span::new(span.start, leading_end));
        Ok((opening, leading, prefix, head_start))
    }

    fn prepare_type_member_leading(&self, span: Span) -> Option<TypeMemberLeading<'ast>> {
        let comments = self.source_comments_in_range(span);
        if comments.is_empty() {
            return None;
        }
        if self.has_suppression && self.content_mode(comments) == ContentMode::Verbatim {
            return Some(TypeMemberLeading::Source(span));
        }
        let gap = self
            .prepare_comment_boundary(comments, span.start, span.end)
            .gap();
        Some(TypeMemberLeading::Formatted { comments, gap })
    }

    fn format_type_member_leading(
        &mut self,
        leading: Option<TypeMemberLeading<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match leading {
            None => Ok(()),
            Some(TypeMemberLeading::Source(span)) => self.format_verbatim_with_comments(
                span,
                self.source_comments_in_range(span),
                writer,
            ),
            Some(TypeMemberLeading::Formatted { comments, gap }) => {
                let comments = self.comments.claim_pending(comments)?;
                self.format_comment_run(comments, CommentRunLayout::Source, writer)?;
                gap.constraint()
                    .write_breakable(writer, FlatSeparator::Space);
                Ok(())
            }
        }
    }

    fn format_type_member_key(
        &mut self,
        key: MemberKey<'ast>,
        context: PropertyKeyContext,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if let Some((keyword, gap)) = key.prefix {
            writer.text(keyword);
            self.format_type_gap(gap, FlatSeparator::Space, writer)?;
        }
        self.format_property_key_context(key.node, key.computed, key.mode, context, quoting, writer)
    }

    fn format_type_member(
        &mut self,
        mut member: PreparedMember<'ast>,
        quoting: PropertyKeyQuoting,
        continuation_width: usize,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let before_separator = member.before_separator.take();
        let tail =
            self.format_type_member_content(member.content, quoting, continuation_width, writer)?;
        if let Some(before) = before_separator {
            match (tail, before) {
                (Some(tail), TypeGap::Formatted(boundary)) => {
                    let comments = self
                        .comments
                        .in_range(Span::new(tail.source_end, boundary.end()));
                    debug_assert!(comments.starts_with(tail.comments));
                    debug_assert!(
                        comments.ends_with(self.comments.pending_suffix(boundary.comments()))
                    );
                    Ok(Some(ExpressionTail {
                        source_end: tail.source_end,
                        comments,
                    }))
                }
                (tail, before) => {
                    self.format_expression_tail(tail, writer)?;
                    self.format_type_gap(before, FlatSeparator::Empty, writer)?;
                    Ok(None)
                }
            }
        } else {
            Ok(tail)
        }
    }

    fn format_type_member_content(
        &mut self,
        content: MemberContent<'ast>,
        quoting: PropertyKeyQuoting,
        continuation_width: usize,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        match content {
            MemberContent::Source(span) => {
                self.format_verbatim_with_comments(
                    span,
                    self.source_comments_in_range(span),
                    writer,
                )?;
                Ok(None)
            }
            MemberContent::Property(property) => {
                self.format_property_member(property, quoting, continuation_width, writer)
            }
            MemberContent::Signature(mut signature) => {
                let group_return = signature.key.is_some();
                if let Some(key) = &mut signature.key {
                    self.format_type_member_leading(key.leading.take(), writer)?;
                }
                writer.group(false, |writer| {
                    if let Some(key) = signature.key {
                        self.format_type_member_key(
                            key,
                            PropertyKeyContext::TypeMethod,
                            quoting,
                            writer,
                        )?;
                    } else if signature.construct {
                        writer.text("new");
                    }
                    if let Some(before) = signature.optional_before {
                        self.format_type_gap(before, FlatSeparator::Empty, writer)?;
                    }
                    if signature.optional && matches!(signature.prefix, TypeGap::Formatted(_)) {
                        writer.text("?");
                    }
                    self.format_type_gap(
                        signature.prefix,
                        if signature.construct {
                            FlatSeparator::Space
                        } else {
                            FlatSeparator::Empty
                        },
                        writer,
                    )?;
                    self.format_callable_signature_contents(
                        signature.parameters,
                        signature.result,
                        signature.generics.map(|(node, mode, following)| {
                            SignatureGenerics::WithParameters {
                                node,
                                mode,
                                following,
                            }
                        }),
                        SignatureResultLayout {
                            grouped: group_return,
                            continuation_width,
                        },
                        writer,
                    )
                    .map(|output| output.pending)
                })
            }
            MemberContent::Index(index) => self.format_index_signature(index, writer),
        }
    }

    fn format_property_member(
        &mut self,
        mut property: PropertyMember<'ast>,
        quoting: PropertyKeyQuoting,
        continuation_width: usize,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_type_member_leading(property.key.leading.take(), writer)?;
        let source_prefix = property.annotation.as_ref().is_some_and(|(_, prefix)| {
            matches!(
                prefix,
                PropertyAnnotationPrefix::SourceKey(_) | PropertyAnnotationPrefix::SourceType(_)
            )
        });
        self.format_type_member_key(
            property.key,
            PropertyKeyContext::TypeProperty,
            quoting,
            writer,
        )?;
        if let Some((node, prefix)) = property.annotation {
            if let Some(before) = property.optional_before {
                self.format_type_gap(before, FlatSeparator::Empty, writer)?;
            }
            if property.optional && !source_prefix {
                writer.text("?");
            }
            match prefix {
                PropertyAnnotationPrefix::SourceKey(span) => {
                    self.format_verbatim_with_comments(
                        span,
                        self.source_comments_in_range(span),
                        writer,
                    )?;
                    self.format_prepared_type_with_layout(
                        node,
                        TypeContext::Root,
                        TypeLayout::OpeningProvided,
                        writer,
                    )
                }
                PropertyAnnotationPrefix::SourceType(source) => {
                    self.format_verbatim_with_comments(
                        source.prefix,
                        self.source_comments_in_range(source.prefix),
                        writer,
                    )?;
                    let head = self.prepare_type_source_head_gap(source.after);
                    let own_line = head.leading_line;
                    let mut write = |writer: &mut Writer<'ast>| {
                        self.format_prepared_type_source_head_gap(
                            head,
                            SourceCommentText::Literal,
                            writer,
                        )?;
                        self.format_prepared_type_with_layout(
                            node,
                            TypeContext::Root,
                            if own_line {
                                TypeLayout::CallerIndented
                            } else {
                                TypeLayout::OpeningProvided
                            },
                            writer,
                        )
                    };
                    if own_line {
                        writer.indent(write)
                    } else {
                        write(writer)
                    }
                }
                PropertyAnnotationPrefix::Formatted { before, after } => {
                    self.format_type_comment_gap(
                        &before.pending(&self.comments),
                        FlatSeparator::Empty,
                        writer,
                    )?;
                    writer.text(":");
                    if let Some(packet) = property.riding {
                        self.comments
                            .claim(self.comments.pending_suffix(packet.comments))?;
                    }
                    if let Some(opening) =
                        self.union_opening_line(node, after.gap(), after.comments())
                    {
                        return self
                            .format_union_on_opening_line(
                                node,
                                TypeContext::Root,
                                None,
                                opening,
                                writer,
                            )
                            .map(|output| output.pending);
                    }
                    let previous = self.callable_type_continuation;
                    if continuation_width != 0
                        && matches!(
                            node.data,
                            TsTypeData::TsFunctionType(_) | TsTypeData::TsConstructorType(_)
                        )
                    {
                        self.callable_type_continuation =
                            Some((node.node.span(self.ast), continuation_width));
                    }
                    let output = self.format_prepared_type_after_comments(
                        node,
                        TypeContext::Root,
                        &after.pending(&self.comments),
                        TypeLayout::Root,
                        writer,
                    );
                    self.callable_type_continuation = previous;
                    output
                }
            }
        } else {
            if let Some(ending) = property.ending {
                self.format_type_gap(ending, FlatSeparator::Empty, writer)?;
            }
            if property.optional {
                writer.text("?");
            }
            Ok(None)
        }
    }

    pub(in crate::formatter) fn format_index_signature(
        &mut self,
        index: PreparedIndexSignature<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let ast = self.ast;
        self.format_type_member_leading(index.leading, writer)?;
        match index.prefix {
            IndexSignaturePrefix::Bare => {}
            IndexSignaturePrefix::One(keyword, gap) => {
                writer.text(keyword.keyword());
                self.format_type_gap(gap, FlatSeparator::Space, writer)?;
            }
            IndexSignaturePrefix::Two { first, second } => {
                writer.text(first.0.keyword());
                self.format_type_gap(first.1, FlatSeparator::Space, writer)?;
                writer.text(second.0.keyword());
                self.format_type_gap(second.1, FlatSeparator::Space, writer)?;
            }
        }
        writer.group(false, |writer| {
            writer.text("[");
            let closing = writer.indent(|writer| {
                let mut members = index
                    .parameters
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id))
                    .peekable();
                let mut end = index.opening + 1;
                let mut following_mode = None;
                let mut transition = None;
                let mut separator = Separator::Line;
                while let Some(node) = members.next() {
                    let span = node.span(ast);
                    if following_mode.is_some() {
                        ListLayout::Lines.separator(
                            separator,
                            self.source_separator_constraint(end, span.start, transition.as_ref()),
                            writer,
                        );
                    } else {
                        let content = Span::new(index.opening + 1, index.closing);
                        let opening = if index.source_head.is_some() {
                            let next = self
                                .comments
                                .in_range(content)
                                .first()
                                .map_or(span.start, |comment| comment.span.start);
                            self.source_line_constraint(content.start, next)
                        } else {
                            self.opening_line_constraint(content)
                        };
                        opening.write_breakable(writer, FlatSeparator::Empty);
                    }
                    let following = members.peek().map_or(
                        FollowingItem::ResolvedTerminal(DelimitedSuppression {
                            preceding: index.source_tail.map(|node| node.span(ast)),
                            following: ContentMode::Formatted,
                        }),
                        |next| FollowingItem::Node(next.span(ast)),
                    );
                    let mut item = self.prepare_delimited_item(
                        span,
                        following,
                        Span::new(end, index.closing),
                        TrailingCommaPolicy::Forbidden,
                        transition,
                        writer,
                    )?;
                    if let Some(mode) = following_mode {
                        item.set_leading_mode(mode);
                    }
                    if index.source_head == Some(node) || index.source_tail == Some(node) {
                        item.set_leading_mode(ContentMode::Verbatim);
                    }
                    let tail = if item.mode == ContentMode::Verbatim {
                        self.format_verbatim_with_comments(
                            span,
                            self.source_comments_in_range(span),
                            writer,
                        )?;
                        None
                    } else {
                        let name = node.name(ast);
                        let annotation = self.prepare_annotation_content(
                            name.span(ast).end,
                            node.type_annotation(ast),
                        )?;
                        writer.text(ast.get_utf8(name.name(ast)));
                        self.format_annotation_content(annotation, writer)?
                    };
                    let boundary = if members.peek().is_some() {
                        Some(self.finish_delimited_item(item, tail, writer)?)
                    } else {
                        self.format_expression_tail(tail, writer)?;
                        None
                    };
                    if let Some(boundary) = boundary {
                        end = boundary.end;
                        following_mode = Some(boundary.following_mode);
                        separator = boundary.separator;
                        transition = boundary.transition;
                    }
                }
                match index.closing_gap {
                    TypeGap::Source(span) => {
                        self.format_verbatim_with_comments(
                            span,
                            self.source_comments_in_range(span),
                            writer,
                        )?;
                        Ok::<_, FormatError>(None)
                    }
                    TypeGap::Formatted(boundary) => {
                        let boundary = boundary.pending(&self.comments);
                        self.format_comment_boundary(&boundary, writer)?;
                        Ok(Some(boundary.gap()))
                    }
                }
            })?;
            if let Some(closing) = closing {
                closing
                    .constraint()
                    .write_breakable(writer, FlatSeparator::Empty);
            }
            writer.text("]");
            Ok(())
        })?;
        self.format_signature_return(index.result, writer)
            .map(|output| output.pending)
    }

    pub(super) fn type_literal_requires_break(&self, node: TsTypeLiteral) -> bool {
        let ast = self.ast;
        node.members(ast).first().is_some_and(|id| {
            let member: TsTypeElement = ast.get_node_in_sub_range(id);
            self.type_body_expands(node.span(ast).start + 1, member.span(ast).start)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::assert_output_after_claims;
    use crate::formatter::types::tests::with_asserted_type;

    fn check_member(
        source: &str,
        mode: ContentMode,
        expected_output: Option<&str>,
        check: impl Fn(&Formatter<'_, '_>, &MemberContent<'_>),
    ) {
        with_asserted_type(source, |formatter, node| {
            let ast = formatter.ast;
            let TsTypeData::TsTypeLiteral(literal) = ast.ts_type_data(node) else {
                panic!("expected type literal")
            };
            let node = ast.get_node_in_sub_range(literal.members(ast).first().unwrap());
            let member = MemberHandle {
                node,
                data: ast.ts_type_element_data(node),
            };
            let body_end = literal.span(ast).end - 1;
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                let prepared = f.prepare_type_member(member, None, body_end, mode).unwrap();
                f.comments.claim(&comments[..claimed]).unwrap();
                let after = f.prepare_type_member(member, None, body_end, mode).unwrap();
                check(&f, &after.content);
                let printed = print_member(&mut f, prepared, claimed);
                if let Some(expected) = expected_output {
                    assert!(printed.contains(expected), "{printed}");

                    let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                    f.comments.claim(&comments[..claimed]).unwrap();
                    let printed = print_member(&mut f, after, claimed);
                    assert!(printed.contains(expected), "{printed}");
                }
            }
        });
    }

    fn print_member<'ast>(
        formatter: &mut Formatter<'ast, '_>,
        member: PreparedMember<'ast>,
        claimed: usize,
    ) -> String {
        let mut writer = Writer::new(formatter.allocator);
        let tail = formatter
            .format_type_member(member, PropertyKeyQuoting::AsNeeded, 0, &mut writer)
            .unwrap();
        formatter.format_expression_tail(tail, &mut writer).unwrap();
        assert!(formatter.comments.first().is_none());
        let output = writer.finish().print(formatter.options.into());
        for (index, comment) in formatter.ast.comments().iter().enumerate() {
            assert_eq!(
                output.matches(formatter.source(comment.span)).count(),
                usize::from(index >= claimed),
            );
        }
        output
    }

    fn check_property(source: &str, source_key: bool, value: Option<&str>) {
        check_member(source, ContentMode::Formatted, None, |f, content| {
            let MemberContent::Property(property) = content else {
                panic!("expected property")
            };
            assert_eq!(property.key.mode == ContentMode::Verbatim, source_key);
            let owner = property
                .annotation
                .as_ref()
                .and_then(|(node, _)| node.source_owner);
            assert_eq!(owner.map(|node| f.source(node.span(f.ast))), value);
        });
    }

    #[test]
    fn property_signatures() {
        check_property(
            "value as { name?: /* prettier-ignore */ N . T };",
            false,
            Some("N . T"),
        );

        check_property(
            "value as { name /* prettier-ignore */ ?: N . T };",
            true,
            None,
        );

        check_property(
            "value as { [name /* prettier-ignore */]?: N . T };",
            true,
            None,
        );

        check_property("value as { [name /* prettier-ignore */]? };", true, None);

        check_property(
            "value as { name /* fake ?: */ ? /* before */ : /* after */ N.T };",
            false,
            None,
        );

        check_member(
            "value as { name /* inside */ ?: N . T };",
            ContentMode::Verbatim,
            None,
            |_, content| assert!(matches!(content, MemberContent::Source(_))),
        );
    }

    fn check_signature(source: &str, target: Option<&str>, parameter_output: Option<&str>) {
        check_member(
            source,
            ContentMode::Formatted,
            parameter_output,
            |f, content| {
                let ast = f.ast;
                let mut selected = Vec::new();
                match content {
                    MemberContent::Source(span) => selected.push(f.source(*span)),
                    MemberContent::Signature(signature) => {
                        if let Some(key) = &signature.key
                            && key.mode == ContentMode::Verbatim
                        {
                            selected
                                .push(f.source(key.computed.unwrap_or_else(|| key.node.span(ast))));
                        }
                        if let Some((generic, ContentMode::Verbatim, _)) = &signature.generics {
                            selected.push(f.source(generic.span(ast)));
                        }
                        if let Some(result) = &signature.result {
                            match result.content {
                                AnnotationContent::Wrapper(node) => {
                                    selected.push(f.source(node.span(ast)))
                                }
                                AnnotationContent::Type(node) => {
                                    if let Some(owner) = node.source_owner {
                                        selected.push(f.source(owner.span(ast)));
                                    }
                                }
                            }
                        }
                    }
                    _ => panic!("expected a signature"),
                }
                assert_eq!(selected, target.as_slice());
            },
        );
    }

    #[test]
    fn member_signatures() {
        check_signature(
            "value as { run? /* prettier-ignore */ (v /* nested */:  T): R };",
            None,
            Some(":  T"),
        );

        check_signature(
            "value as { [run] /* prettier-ignore */\n?(v:  T): R };",
            Some("[run]"),
            Some(": T"),
        );

        check_signature(
            "value as { new /* prettier-ignore */ <X>(v:  T): R };",
            Some("<X>"),
            Some(": T"),
        );

        check_signature(
            "value as { <X>\n/* prettier-ignore */\n(): R };",
            Some(": R"),
            None,
        );

        check_signature(
            "value as { new /* prettier-ignore */ () };",
            Some("new /* prettier-ignore */ ()"),
            None,
        );

        check_signature(
            "value as { run /* fake ? */ ? /* note */ (v:  T): R };",
            None,
            Some(": T"),
        );
    }

    #[test]
    fn index_signature_opening() {
        check_member(
            "value as { readonly /* [ */ [key: string]: number };",
            ContentMode::Formatted,
            None,
            |formatter, member| {
                let MemberContent::Index(index) = member else {
                    panic!("expected an index signature");
                };
                assert_eq!(
                    formatter.source(Span::new(index.opening, index.opening + 4)),
                    "[key"
                );
            },
        );
    }

    #[test]
    fn empty_member_body() {
        assert_output_after_claims("type Shape = { /* prettier-ignore */     };", "     }");
    }

    fn check_ending(source: &str, expected: &str) {
        with_asserted_type(source, |formatter, node| {
            let ast = formatter.ast;
            let TsTypeData::TsTypeLiteral(literal) = ast.ts_type_data(node) else {
                panic!("expected type literal")
            };
            let node = ast.get_node_in_sub_range(literal.members(ast).first().unwrap());
            let member = MemberHandle {
                node,
                data: ast.ts_type_element_data(node),
            };
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                let prepared = f
                    .prepare_type_member(
                        member,
                        None,
                        literal.span(ast).end - 1,
                        ContentMode::Formatted,
                    )
                    .unwrap();
                let owner = match prepared.content {
                    MemberContent::Source(span) => span,
                    MemberContent::Property(property) => property
                        .annotation
                        .unwrap()
                        .0
                        .source_owner
                        .unwrap()
                        .span(ast),
                    MemberContent::Signature(signature) => {
                        match signature.result.unwrap().content {
                            AnnotationContent::Type(node) => node.source_owner.unwrap().span(ast),
                            AnnotationContent::Wrapper(node) => node.span(ast),
                        }
                    }
                    MemberContent::Index(index) => match index.result.content {
                        AnnotationContent::Type(node) => node.source_owner.unwrap().span(ast),
                        AnnotationContent::Wrapper(node) => node.span(ast),
                    },
                };
                assert_eq!(f.source(owner), expected);
                let mut writer = Writer::new(f.allocator);
                f.format_type_literal_body(
                    literal,
                    TypeLayout::Root,
                    BodyOpening::Plain,
                    &mut writer,
                )
                .unwrap();
                assert!(f.comments.first().is_none());
                let printed = writer.finish().print(f.options.into());
                for (index, comment) in comments.iter().enumerate() {
                    assert_eq!(
                        printed.matches(f.source(comment.span)).count(),
                        usize::from(index >= claimed)
                    );
                }
            }
        });
    }

    #[test]
    fn member_endings() {
        check_ending("value as { name?: N . T /* prettier-ignore */; };", "N . T");

        check_ending(
            "value as { name? /* prettier-ignore */; };",
            "name? /* prettier-ignore */;",
        );

        check_ending(
            "value as { read(): N . T /* prettier-ignore */; };",
            "N . T",
        );

        check_ending(
            "value as { [k: string]: N . T /* prettier-ignore */; };",
            "N . T",
        );

        let source = "declare class S { [key: string]: N . T\n/* prettier-ignore */\n; }";
        crate::formatter::with_first_statement(source, |formatter, _| {
            let ast = formatter.ast;
            for claimed in 0..=ast.comments().len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                f.comments.claim(&ast.comments()[..claimed]).unwrap();
                let mut writer = Writer::new(f.allocator);
                f.format_program(&mut writer).unwrap();
                let printed = writer.finish().print(formatter.options.into());
                assert!(printed.contains("N . T"));
                assert_eq!(
                    printed.matches("/* prettier-ignore */").count(),
                    ast.comments().len() - claimed
                );
            }
        });
    }

    fn check(source: &str, copy_parameter: bool, copy_return: bool) {
        with_asserted_type(source, |formatter, node| {
            let ast = formatter.ast;
            let TsTypeData::TsTypeLiteral(literal) = ast.ts_type_data(node) else {
                panic!("expected type literal")
            };
            let member = ast.get_node_in_sub_range(literal.members(ast).first().unwrap());
            let TsTypeElementData::TsIndexSignature(index) = ast.ts_type_element_data(member)
            else {
                panic!("expected index signature")
            };
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                let prepared = f.prepare_index_signature(index).unwrap();
                f.comments.claim(&comments[..claimed]).unwrap();
                let after = f.prepare_index_signature(index).unwrap();
                assert_eq!(after.closing, prepared.closing);
                assert_eq!(after.source_tail.is_some(), copy_parameter);
                assert_eq!(
                    matches!(after.result.content, AnnotationContent::Wrapper(_)),
                    copy_return
                );
                let mut writer = Writer::new(f.allocator);
                let tail = f.format_index_signature(prepared, &mut writer).unwrap();
                f.format_expression_tail(tail, &mut writer).unwrap();
                assert!(f.comments.first().is_none());
                let printed = writer.finish().print(f.options.into());
                for (i, c) in comments.iter().enumerate() {
                    assert_eq!(
                        printed.matches(f.source(c.span)).count(),
                        usize::from(i >= claimed)
                    );
                }
            }
        });
    }

    #[test]
    fn index_signature_closing() {
        check(
            "value as { [key /* nested */: string /* prettier-ignore */]: User };",
            true,
            false,
        );

        check(
            "value as { [key: string\n/* prettier-ignore */\n]: N /* nested */ . User };",
            false,
            true,
        );

        check(
            "value as { [key: string /* fake ] */ /* tail */]: User };",
            false,
            false,
        );
    }
}
