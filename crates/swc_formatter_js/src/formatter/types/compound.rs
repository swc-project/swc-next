//! Source-ordered type members carry a prepared operator gap and actual ignore owner.

use swc_next_ecma_ast::{
    Ast, Comment, CommentKind, GetSpan, Span, SubRange, TsLiteralData, TsType, TsTypeData,
    TsTypeNameData,
};

use super::context::{TypeContext, TypeFrame};
use super::{
    Formatter, PreparedType, PreparedTypeParentheses, SourceTypeOperator, TupleCheckOpening,
    TypeBoundaryLayout, TypeBoundaryTail, TypeLayout, TypeOutput, TypeSuppressionTarget,
};
use crate::formatter::comments::{
    CommentBinding, CommentBoundary, CommentGap, CommentOpening, CommentRoles, CommentRunLayout,
    PreparedCommentAdjacency,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::{
    FormatError, FormatOptions, IndentStyle,
    document::{BodyOpening, ConditionTarget, Fragment, Writer},
};

#[derive(Clone, Copy)]
pub(super) enum CompoundTypeKind {
    Union,
    Intersection,
}

impl CompoundTypeKind {
    fn token(self) -> &'static str {
        match self {
            Self::Union => "|",
            Self::Intersection => "&",
        }
    }
}

struct CompoundHead<'ast> {
    current: PreparedType,
    leading: Span,
    first_start: u32,
    leading_comments: &'ast [Comment],
    single: bool,
}

pub(in crate::formatter) struct PreparedUnion<'ast> {
    data: TsTypeData,
    /// The original target only while its raw content and attachment head allow transfer.
    inline_head_target: Option<Span>,
    leading: UnionLeading<'ast>,
    links: Vec<UnionLink<'ast>>,
    last: PreparedType,
    trailing: Option<CommentBoundary<'ast>>,
    first_start: u32,
    opening: LineConstraint,
    hug: bool,
    preserve_lines: bool,
}

pub(super) struct PreparedIntersection<'ast> {
    data: TsTypeData,
    leading: IntersectionPrefix<'ast>,
    links: Vec<IntersectionLink<'ast>>,
    last: IntersectionMember<'ast>,
}

impl<'ast> PreparedIntersection<'ast> {
    pub(super) fn movable_head_start(&self) -> Option<u32> {
        match &self.leading {
            IntersectionPrefix::Leading { boundary, .. } => boundary.first_comment_start(),
            _ => None,
        }
    }

    fn first_member(&self) -> &IntersectionMember<'ast> {
        self.links.first().map_or(&self.last, |link| &link.left)
    }

    fn first_member_mut(&mut self) -> &mut IntersectionMember<'ast> {
        match self.links.first_mut() {
            Some(link) => &mut link.left,
            None => &mut self.last,
        }
    }
}

enum IntersectionMember<'ast> {
    Type(PreparedType),
    Prepared(Box<PreparedTypeContent<'ast>>),
}

struct IntersectionLink<'ast> {
    left: IntersectionMember<'ast>,
    boundary: IntersectionBoundary<'ast>,
    continuation: IntersectionContinuation,
}

#[derive(Clone, Copy)]
enum IntersectionContinuation {
    Inline { indent: bool },
    Line,
}

enum IntersectionBoundary<'ast> {
    Source {
        operator: SourceTypeOperator,
        leading_own_line: bool,
    },
    Bound {
        before: CommentBoundary<'ast>,
        after: CommentBoundary<'ast>,
        leading_own_line: bool,
    },
    Formatted {
        before: CommentBoundary<'ast>,
        after: CommentBoundary<'ast>,
        member_start: u32,
        leading_own_line: bool,
        defer_line: bool,
    },
}

enum IntersectionPrefix<'ast> {
    Empty,
    Source(Span),
    /// A later member keeps its source packet inside the continuation scope.
    SourceMember {
        after: Span,
        continuation: IntersectionContinuation,
    },
    Leading {
        boundary: CommentBoundary<'ast>,
        member_start: u32,
    },
    BoundMember {
        boundary: CommentBoundary<'ast>,
        continuation: IntersectionContinuation,
    },
    Member {
        boundary: CommentBoundary<'ast>,
        member_start: u32,
        leading_own_line: bool,
        leading_operator: bool,
        continuation: IntersectionContinuation,
        // This inline prefix leaves the formatted left owner's Line queued.
        body_opening: BodyOpening,
    },
}

struct UnionLink<'ast> {
    left: PreparedType,
    boundary: TypeBoundaryLayout<'ast>,
}

enum UnionLeading<'ast> {
    Empty,
    MemberHead(UnionMemberPrefix<'ast>),
    Source(Span),
    Formatted {
        before: CommentBoundary<'ast>,
        after: UnionMemberPrefix<'ast>,
        retain_operator: bool,
    },
}

enum UnionMemberPrefix<'ast> {
    Boundary(CommentBoundary<'ast>),
    Leading {
        boundary: CommentBoundary<'ast>,
        member_start: u32,
    },
}

pub(super) struct PreparedUnionHeadPrefix<'ast> {
    pub(super) boundary: CommentBoundary<'ast>,
    pub(super) next_start: u32,
    pub(super) opening: LineConstraint,
}

impl UnionMemberPrefix<'_> {
    fn boundary(&self) -> &CommentBoundary<'_> {
        match self {
            Self::Boundary(boundary) | Self::Leading { boundary, .. } => boundary,
        }
    }
}

#[derive(Clone, Copy)]
enum UnionHug {
    NoObject,
    Object,
    Unavailable,
}

impl UnionHug {
    fn include(&mut self, member: PreparedType) {
        if member.source_owner.is_some() {
            *self = Self::Unavailable;
            return;
        }
        match member.data {
            TsTypeData::TsNullKeyword(_) | TsTypeData::TsVoidKeyword(_) => {}
            TsTypeData::TsTypeLiteral(_) | TsTypeData::TsTypeReference(_)
                if matches!(self, Self::NoObject) =>
            {
                *self = Self::Object;
            }
            _ => *self = Self::Unavailable,
        }
    }

    fn include_boundary(&mut self, boundary: &TypeBoundaryLayout<'_>) {
        if !matches!(boundary, TypeBoundaryLayout::Formatted { before, after }
            if before.is_empty() && after.is_empty())
        {
            *self = Self::Unavailable;
        }
    }
}

impl<'ast> PreparedUnion<'ast> {
    pub(super) fn hug_head_start(&self) -> Option<u32> {
        self.hug.then_some(self.first_start)
    }

    pub(super) fn accepts_inline_head(&self) -> bool {
        !self.preserve_lines
            && match &self.leading {
                UnionLeading::Empty => true,
                UnionLeading::Formatted {
                    before,
                    after,
                    retain_operator: false,
                } => before.is_empty() && after.boundary().is_empty(),
                _ => false,
            }
    }

    /// Keep the head's source successor even when an enclosing type was removed.
    pub(super) fn set_inline_head(&mut self, boundary: CommentBoundary<'ast>, next_start: u32) {
        self.leading = UnionLeading::MemberHead(UnionMemberPrefix::Leading {
            boundary,
            member_start: next_start,
        });
        self.hug = false;
    }

    pub(super) fn with_trailing_comments(mut self, trailing: CommentBoundary<'ast>) -> Self {
        self.trailing = Some(trailing);
        self.hug = false;
        self
    }

    fn frame(&self, context: TypeContext, ast: &Ast<'_>) -> TypeFrame {
        let frame = context.frame(self.data, ast);
        if self.hug { frame.tight() } else { frame }
    }

    pub(super) fn alias_layout(&self) -> TypeLayout {
        if self.hug {
            TypeLayout::Root
        } else {
            TypeLayout::AliasRhs
        }
    }
}

pub(super) struct SingleCompoundHead<'ast> {
    data: TsTypeData,
    current: PreparedType,
    leading: Span,
    first_start: u32,
    comments: &'ast [Comment],
    kind: CompoundTypeKind,
    movable: bool,
}

impl SingleCompoundHead<'_> {
    pub(super) fn start(&self) -> u32 {
        self.comments
            .first()
            .map_or(self.first_start, |comment| comment.span.start)
    }

    pub(super) fn movable(&self) -> bool {
        self.movable
    }

    pub(super) fn into_headless_type(self) -> Result<PreparedType, Self> {
        if self.movable && self.comments.is_empty() {
            Ok(self.current)
        } else {
            Err(self)
        }
    }
}

/// The first transferable source packet on the actual leading spine.
#[derive(Clone, Copy)]
pub(super) struct MovableTypeHead<'ast> {
    owner: TsTypeData,
    pub(super) comments: &'ast [Comment],
    pub(super) next_start: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TypeHeadGroup {
    Type,
    Caller,
}

/// Pending packets share one resolved frontier and one first-output rendering role.
pub(super) struct PendingTypeHead<'ast> {
    comments: &'ast [Comment],
    next_start: u32,
    leading: Option<MovableTypeHead<'ast>>,
    position: TypeHeadPosition,
    opening: CommentOpening,
    group: TypeHeadGroup,
}

enum TypeHeadPosition {
    Leading,
    SourceLines,
    Inline,
    Riding,
    Emitted,
}

impl<'ast> PendingTypeHead<'ast> {
    pub(super) fn new(
        comments: &'ast [Comment],
        next_start: u32,
        leading: Option<MovableTypeHead<'ast>>,
    ) -> Self {
        Self {
            comments,
            next_start,
            leading,
            position: TypeHeadPosition::Leading,
            opening: CommentOpening::Needed,
            group: TypeHeadGroup::Type,
        }
    }

    pub(super) fn group(&self) -> TypeHeadGroup {
        self.group
    }

    pub(super) fn with_caller_prefix(mut self) -> Self {
        self.position = TypeHeadPosition::Emitted;
        self.group = TypeHeadGroup::Caller;
        self
    }

    pub(super) fn with_opening(mut self, opening: CommentOpening) -> Self {
        self.opening = opening;
        self
    }

    pub(super) fn with_inline_prefix(mut self) -> Self {
        self.position = TypeHeadPosition::Inline;
        self
    }

    /// The caller's emitted prefix supplies the first comment's inline start.
    pub(super) fn with_emitted_prefix(mut self) -> Self {
        self.position = TypeHeadPosition::Emitted;
        self
    }

    pub(super) fn has_riding_prefix(&self) -> bool {
        matches!(self.position, TypeHeadPosition::Riding)
    }
}

pub(super) enum PreparedTypeContent<'ast> {
    Type(PreparedType),
    Union(PreparedUnion<'ast>),
    Intersection(PreparedIntersection<'ast>),
    Postfix(super::postfix::PreparedPostfixType<'ast>),
    Conditional(super::conditional::PreparedConditionalType<'ast>),
    Parentheses(PreparedTypeParentheses<'ast>),
    Compound(SingleCompoundHead<'ast>),
}

impl PreparedTypeContent<'_> {
    pub(super) fn is_object_type(&self) -> bool {
        matches!(self, Self::Type(node)
            if node.source_owner.is_none()
                && matches!(node.data, TsTypeData::TsTypeLiteral(_) | TsTypeData::TsMappedType(_)))
    }

    pub(super) fn opening_layout(&self) -> TypeLayout {
        match self {
            Self::Union(PreparedUnion {
                leading: UnionLeading::MemberHead(_),
                ..
            }) => TypeLayout::Root,
            _ => TypeLayout::OpeningProvided,
        }
    }

    pub(super) fn alias_layout(&self) -> TypeLayout {
        match self {
            Self::Union(union) => union.alias_layout(),
            Self::Type(node)
                if node.source_owner.is_none()
                    && matches!(node.data, TsTypeData::TsUnionType(_)) =>
            {
                TypeLayout::AliasRhs
            }
            Self::Compound(single) if matches!(single.kind, CompoundTypeKind::Union) => {
                TypeLayout::AliasRhs
            }
            Self::Type(_)
            | Self::Intersection(_)
            | Self::Postfix(_)
            | Self::Conditional(_)
            | Self::Parentheses(_)
            | Self::Compound(_) => TypeLayout::Root,
        }
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_prepared_union_before_boundary_body(
        &mut self,
        union: PreparedUnion<'ast>,
        context: TypeContext,
        layout: TypeLayout,
        head: Option<Fragment<'ast>>,
        tail: TypeBoundaryTail<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.format_type_body_in_context_with_enclosure(
            union.data,
            context,
            layout,
            union.frame(context, self.ast),
            writer,
            |formatter, layout, enclosure, writer| {
                formatter.format_union_members(union, layout, enclosure, head, Some(tail), writer)
            },
        )
    }

    pub(super) fn prepared_content_head(
        &self,
        content: &PreparedTypeContent<'ast>,
        context: TypeContext,
    ) -> (bool, Option<MovableTypeHead<'ast>>) {
        let frontier = match content {
            PreparedTypeContent::Type(node) => self.type_movable_head(*node, context),
            PreparedTypeContent::Intersection(intersection) => {
                self.intersection_movable_head(intersection)
            }
            PreparedTypeContent::Compound(single)
                if single.movable && single.comments.is_empty() =>
            {
                self.type_movable_head(single.current, context)
            }
            _ => None,
        };
        let prepared_packet = match content {
            PreparedTypeContent::Parentheses(parentheses) => {
                parentheses.movable
                    && !context.preserves_union_head(parentheses.child.node, self.ast)
            }
            PreparedTypeContent::Compound(single) => single.movable && !single.comments.is_empty(),
            _ => false,
        };
        (prepared_packet || frontier.is_some(), frontier)
    }

    /// Check only the transferable leading spine before preparing optional head state.
    pub(super) fn type_movable_head(
        &self,
        node: PreparedType,
        mut context: TypeContext,
    ) -> Option<MovableTypeHead<'ast>> {
        if node.source_owner.is_some() {
            return None;
        }
        let ast = self.ast;
        let mut current = node.node;
        loop {
            let data = ast.ts_type_data(current);
            let types = match data {
                TsTypeData::TsParenthesizedType(parentheses) => {
                    let child = parentheses.type_annotation(ast);
                    let span = parentheses.span(ast);
                    let child_span = child.span(ast);
                    let leading = Span::new(span.start + 1, child_span.start);
                    let before = self.source_comments_in_range(leading);
                    if self.source_has_comment_in_range(Span::new(child_span.end, span.end - 1))
                        || self.diagnostic_range_is_sensitive(span)
                        || !matches!(
                            self.comment_binding(before, span, Some(child_span)),
                            CommentBinding::Unbound
                        )
                    {
                        return None;
                    }
                    if !before.is_empty() {
                        if context.preserves_union_head(child, ast) {
                            return None;
                        }
                        return Some(MovableTypeHead {
                            owner: data,
                            comments: before,
                            next_start: child_span.start,
                        });
                    }
                    current = child;
                    continue;
                }
                TsTypeData::TsConditionalType(conditional) => {
                    current = conditional.check_type(ast);
                    context = TypeContext::ConditionalCheck;
                    continue;
                }
                TsTypeData::TsArrayType(array) => {
                    current = array.element_type(ast);
                    context = TypeContext::PostfixOperand;
                    continue;
                }
                TsTypeData::TsIndexedAccessType(index) => {
                    current = index.object_type(ast);
                    context = TypeContext::PostfixOperand;
                    continue;
                }
                TsTypeData::TsUnionType(union) if union.types(ast).len() == 1 => union.types(ast),
                TsTypeData::TsIntersectionType(intersection) => intersection.types(ast),
                _ => return None,
            };
            let first = types.iter().next()?;
            let first = ast.get_node_in_sub_range(first);
            let first_span = first.span(ast);
            let leading = Span::new(current.span(ast).start, first_span.start);
            let comments = self.source_comments_in_range(leading);
            if !matches!(
                self.comment_binding(comments, leading, Some(first_span)),
                CommentBinding::Unbound
            ) {
                return None;
            }
            if !comments.is_empty() {
                return Some(MovableTypeHead {
                    owner: data,
                    comments,
                    next_start: first_span.start,
                });
            }
            if types.len() > 1 {
                context = TypeContext::CompoundMember;
            }
            current = first;
        }
    }

    pub(super) fn format_compound_type_body(
        &mut self,
        node: PreparedType,
        types: SubRange<TsType>,
        kind: CompoundTypeKind,
        context: TypeContext,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let ast = self.ast;
        let mut members = types.iter().map(|id| ast.get_node_in_sub_range(id));
        let Some(first) = members.next() else {
            return Err(self.unsupported("empty compound type", node.node));
        };
        let first_span = first.span(ast);
        let leading = Span::new(node.node.span(ast).start, first_span.start);
        let mut current = self.prepare_type(first, ContentMode::Formatted);
        current.source_owner = node.source_owner;
        current.source_head = node.source_head.filter(|&owner| owner != node.node);
        if types.len() == 1 {
            let single =
                self.prepare_single_compound_head(node, current, leading, first_span, kind)?;
            return self.format_type_body_after_head(
                context,
                layout,
                writer,
                |formatter, writer| formatter.format_single_compound_head(single, context, writer),
            );
        }
        if matches!(kind, CompoundTypeKind::Union) {
            let union =
                self.prepare_union_members(node, current, leading, first_span.start, members)?;
            return self.format_prepared_union_body(union, context, layout, None, writer);
        }
        let intersection =
            self.prepare_intersection_members(node, current, leading, first_span.start, members)?;
        self.format_prepared_intersection_body(intersection, context, layout, writer)
    }

    pub(super) fn prepare_intersection(
        &self,
        node: PreparedType,
        types: SubRange<TsType>,
    ) -> Result<PreparedIntersection<'ast>, FormatError> {
        let ast = self.ast;
        let mut members = types.iter().map(|id| ast.get_node_in_sub_range(id));
        let Some(first) = members.next() else {
            return Err(self.unsupported("empty intersection type", node.node));
        };
        let first_start = first.span(ast).start;
        let mut first = self.prepare_type(first, ContentMode::Formatted);
        first.source_owner = node.source_owner;
        self.prepare_intersection_members(
            node,
            first,
            Span::new(node.node.span(ast).start, first_start),
            first_start,
            members,
        )
    }

    pub(super) fn intersection_movable_head(
        &self,
        intersection: &PreparedIntersection<'ast>,
    ) -> Option<MovableTypeHead<'ast>> {
        if matches!(intersection.leading, IntersectionPrefix::Source(_)) {
            return None;
        }
        if let IntersectionPrefix::Leading {
            boundary,
            member_start,
        } = &intersection.leading
            && let comments = boundary.comments()
            && !comments.is_empty()
        {
            return Some(MovableTypeHead {
                owner: intersection.data,
                comments,
                next_start: *member_start,
            });
        }
        let IntersectionMember::Type(first) = intersection.first_member() else {
            return None;
        };
        self.type_movable_head(*first, TypeContext::CompoundMember)
    }

    pub(super) fn format_intersection_head(
        &mut self,
        intersection: PreparedIntersection<'ast>,
        head: Option<MovableTypeHead<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedIntersection<'ast>, FormatError> {
        let Some(head) = head else {
            return Ok(intersection);
        };
        let first_start = match intersection.first_member() {
            IntersectionMember::Type(first) => first.node.span(self.ast).start,
            IntersectionMember::Prepared(_) => return Ok(intersection),
        };
        self.format_intersection_head_with_pending(
            intersection,
            &mut PendingTypeHead::new(&[], first_start, Some(head)),
            writer,
        )
    }

    fn format_intersection_head_with_pending(
        &mut self,
        mut intersection: PreparedIntersection<'ast>,
        pending: &mut PendingTypeHead<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedIntersection<'ast>, FormatError> {
        if matches!(intersection.leading, IntersectionPrefix::Source(_)) {
            self.format_type_head_packet(pending, pending.next_start, writer)?;
            return Ok(intersection);
        }
        if let IntersectionPrefix::Leading {
            boundary,
            member_start,
        } = std::mem::replace(&mut intersection.leading, IntersectionPrefix::Empty)
            && let comments = self.comments.pending_suffix(boundary.comments())
            && let Some(first) = comments.first()
        {
            self.format_type_head_packet(pending, first.span.start, writer)?;
            pending.comments = comments;
            pending.next_start = member_start;
        }
        let consumed_head = pending
            .leading
            .is_some_and(|head| head.owner == intersection.data);
        let member = intersection.first_member_mut();
        let IntersectionMember::Type(first) = member else {
            self.format_type_head_packet(pending, pending.next_start, writer)?;
            return Ok(intersection);
        };
        if consumed_head {
            pending.leading = self.type_movable_head(*first, TypeContext::CompoundMember);
        }
        let content =
            self.format_movable_type_head(*first, pending, TypeContext::CompoundMember, writer)?;
        *member = match content {
            PreparedTypeContent::Type(node) => IntersectionMember::Type(node),
            content => IntersectionMember::Prepared(Box::new(content)),
        };
        Ok(intersection)
    }

    pub(super) fn format_prepared_intersection_body(
        &mut self,
        intersection: PreparedIntersection<'ast>,
        context: TypeContext,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let head = self.intersection_movable_head(&intersection);
        self.format_prepared_intersection_with_head_body(
            intersection,
            head,
            context,
            layout,
            writer,
        )
    }

    pub(super) fn format_prepared_intersection_with_head(
        &mut self,
        intersection: PreparedIntersection<'ast>,
        head: Option<MovableTypeHead<'ast>>,
        context: TypeContext,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<crate::formatter::comments::ExpressionTail<'ast>>, FormatError> {
        self.format_prepared_intersection_with_head_body(
            intersection,
            head,
            context,
            layout,
            writer,
        )
        .map(|output| output.pending)
    }

    pub(super) fn format_prepared_intersection_with_head_body(
        &mut self,
        intersection: PreparedIntersection<'ast>,
        head: Option<MovableTypeHead<'ast>>,
        context: TypeContext,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let intersection = self.format_intersection_head(intersection, head, writer)?;
        self.format_type_body_in_context(
            intersection.data,
            context,
            layout,
            writer,
            |formatter, _, writer| formatter.format_intersection_members(intersection, writer),
        )
    }

    fn prepare_intersection_members(
        &self,
        node: PreparedType,
        mut current: PreparedType,
        leading: Span,
        first_start: u32,
        members: impl Iterator<Item = TsType>,
    ) -> Result<PreparedIntersection<'ast>, FormatError> {
        let leading = if leading.start == leading.end {
            IntersectionPrefix::Empty
        } else {
            let comments = self.source_comments_in_range(leading);
            if node.source_head == Some(node.node) {
                IntersectionPrefix::Source(leading)
            } else if matches!(
                self.comment_binding(comments, leading, Some(current.node.span(self.ast))),
                CommentBinding::Unbound
            ) {
                if self.find_token(leading, comments, "&").is_none() {
                    return Err(FormatError::unsupported(
                        "intersection leading operator",
                        None,
                        leading,
                    ));
                }
                IntersectionPrefix::Leading {
                    boundary: self.prepare_comment_boundary(comments, leading.start, first_start),
                    member_start: first_start,
                }
            } else {
                self.select_type_head_comments(&mut current, comments, first_start);
                IntersectionPrefix::Source(leading)
            }
        };
        let mut current_object = self.intersection_member_is_object(current);
        let mut inline_indented = false;
        let mut earlier_line = false;
        let mut links = Vec::with_capacity(members.size_hint().0);
        for (index, next) in members.enumerate() {
            let mut next = self.prepare_type(next, ContentMode::Formatted);
            let next_object = self.intersection_member_is_object(next);
            let gap = Span::new(
                current.node.span(self.ast).end,
                next.node.span(self.ast).start,
            );
            let mut boundary = self.prepare_intersection_boundary(gap, &mut current, &mut next)?;
            if current_object != next_object
                && let IntersectionBoundary::Formatted {
                    after,
                    leading_own_line,
                    ..
                } = &mut boundary
                && after.is_empty()
                && !*leading_own_line
            {
                // A removable type frame can expose the same head that the
                // separator will see directly after reparsing the output.
                *leading_own_line = self
                    .type_movable_head(next, TypeContext::CompoundMember)
                    .is_some_and(|head| {
                        let first = head.comments[0];
                        let last = head.comments.last().unwrap();
                        self.layout_line_starts_line(first.span.start)
                            && self.line_breaks(last.span.end, head.next_start) != 0
                    });
            }
            let own_line = matches!(
                &boundary,
                IntersectionBoundary::Source {
                    leading_own_line: true,
                    ..
                } | IntersectionBoundary::Bound {
                    leading_own_line: true,
                    ..
                } | IntersectionBoundary::Formatted {
                    leading_own_line: true,
                    ..
                }
            );
            let continuation = if current_object && next_object {
                IntersectionContinuation::Inline {
                    indent: inline_indented,
                }
            } else if !current_object && !next_object || own_line {
                IntersectionContinuation::Line
            } else {
                inline_indented = index > 0;
                IntersectionContinuation::Inline {
                    indent: inline_indented,
                }
            };
            if earlier_line
                && matches!(continuation, IntersectionContinuation::Inline { .. })
                && let IntersectionBoundary::Formatted {
                    before,
                    after,
                    defer_line,
                    ..
                } = &mut boundary
                && after.is_empty()
                && let [comment] = before.comments()
                && comment.kind == CommentKind::Line
                && !self.comment_run_has_own_line_tail(before.comments(), before.source_end())
            {
                // The body or enclosing tail owns the suffix. The suffix alone
                // should not expand the intersection's earlier separators.
                *defer_line = true;
            }
            earlier_line |= matches!(continuation, IntersectionContinuation::Line)
                && matches!(&boundary, IntersectionBoundary::Formatted { .. });
            links.push(IntersectionLink {
                left: IntersectionMember::Type(current),
                boundary,
                continuation,
            });
            current = next;
            current_object = next_object;
        }
        Ok(PreparedIntersection {
            data: node.data,
            leading,
            links,
            last: IntersectionMember::Type(current),
        })
    }

    fn prepare_intersection_boundary(
        &self,
        gap: Span,
        left: &mut PreparedType,
        right: &mut PreparedType,
    ) -> Result<IntersectionBoundary<'ast>, FormatError> {
        let comments = self.source_comments_in_range(gap);
        let Some(operator) = self.find_token(gap, comments, "&") else {
            return Err(FormatError::unsupported(
                "intersection type operator",
                None,
                gap,
            ));
        };
        let split = comments.partition_point(|comment| comment.span.end <= operator);
        let (before, after) = comments.split_at(split);
        let source = |leading_own_line| IntersectionBoundary::Source {
            operator: SourceTypeOperator::new(gap, Span::new(operator, operator + 1)),
            leading_own_line,
        };
        if !comments.is_empty() {
            let lint_line = self.has_line_directive_in(gap);
            let suppressed = self.has_suppression
                && self
                    .select_compound_boundary_suppression::<false>(
                        operator, comments, split, left, right,
                    )
                    .is_some();
            if suppressed || lint_line {
                // Lint coverage remains in the operator gap with its continuation.
                return Ok(source(
                    lint_line && self.source_line_breaks(operator + 1, gap.end) != 0,
                ));
            }
        }
        if !matches!(
            self.comment_binding(comments, gap, Some(right.node.span(self.ast))),
            CommentBinding::Unbound
        ) {
            let leading_own_line = after
                .last()
                .is_some_and(|comment| self.line_breaks(comment.span.end, gap.end) != 0);
            return Ok(IntersectionBoundary::Bound {
                before: self.prepare_comment_boundary(before, gap.start, operator),
                after: self.prepare_comment_boundary(after, operator + 1, gap.end),
                leading_own_line,
            });
        }
        let Some((trailing_count, leading_own_line)) =
            self.intersection_comment_attachments(comments, gap.start, operator, gap.end)
        else {
            // Relocating interleaved owners would change comment identity order.
            return Ok(source(false));
        };
        let (trailing, leading) = comments.split_at(trailing_count);
        Ok(IntersectionBoundary::Formatted {
            before: self.prepare_comment_boundary(trailing, gap.start, gap.end),
            after: self.prepare_comment_boundary(leading, operator + 1, gap.end),
            member_start: gap.end,
            leading_own_line,
            defer_line: false,
        })
    }

    /// Classify bounded physical runs once, then carry the two real owners forward.
    fn intersection_comment_attachments(
        &self,
        comments: &[Comment],
        preceding_end: u32,
        operator: u32,
        member_start: u32,
    ) -> Option<(usize, bool)> {
        let mut trailing_count = 0;
        let mut leading = false;
        let mut leading_own_line = false;
        let mut start = 0;
        while let Some(first) = comments.get(start) {
            let before_operator = first.span.end <= operator;
            let mut end = start + 1;
            let mut last = first;
            while let Some(next) = comments.get(end) {
                if (next.span.end <= operator) != before_operator
                    || !self.source_comment_gap_is_run(*last, *next)
                {
                    break;
                }
                last = next;
                end += 1;
            }
            let following = comments
                .get(end)
                .map_or(member_start, |next| next.span.start);
            let following = if before_operator && following > operator {
                operator
            } else {
                following
            };
            let ends_line = self.line_breaks(last.span.end, following) != 0;
            let run_leading = self.layout_line_starts_line(first.span.start)
                || !before_operator
                    && (!ends_line
                        || last.kind == CommentKind::Line
                            && self.line_breaks(preceding_end, first.span.start) != 0);
            if run_leading {
                leading = true;
                leading_own_line |= ends_line;
            } else if leading {
                return None;
            } else {
                trailing_count = end;
            }
            start = end;
        }
        Some((trailing_count, leading_own_line))
    }

    fn intersection_member_is_object(&self, node: PreparedType) -> bool {
        let mut data = node.data;
        loop {
            let child = match data {
                TsTypeData::TsTypeLiteral(_) | TsTypeData::TsMappedType(_) => return true,
                TsTypeData::TsParenthesizedType(parentheses) => {
                    parentheses.type_annotation(self.ast)
                }
                TsTypeData::TsUnionType(union) if union.types(self.ast).len() == 1 => {
                    let Some(first) = union.types(self.ast).first() else {
                        return false;
                    };
                    self.ast.get_node_in_sub_range(first)
                }
                TsTypeData::TsIntersectionType(intersection)
                    if intersection.types(self.ast).len() == 1 =>
                {
                    let Some(first) = intersection.types(self.ast).first() else {
                        return false;
                    };
                    self.ast.get_node_in_sub_range(first)
                }
                _ => return false,
            };
            data = self.ast.ts_type_data(child);
        }
    }

    fn format_intersection_members(
        &mut self,
        intersection: PreparedIntersection<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        writer.group(false, |writer| {
            let mut prefix = intersection.leading;
            for link in intersection.links {
                let tail = self.format_intersection_member(
                    link.left,
                    prefix,
                    writer,
                    |formatter, output, writer| {
                        let tail = output.pending;
                        if let Some(pending) = tail.as_ref()
                            && let Some(cut) = formatter.intersection_tail_inline_prefix(pending)
                        {
                            return Ok(tail.map(|tail| (tail, cut)));
                        }
                        formatter.format_expression_tail(tail, writer)?;
                        Ok(None)
                    },
                )?;
                prefix = self.format_intersection_separator(
                    link.boundary,
                    link.continuation,
                    tail,
                    writer,
                )?;
            }
            self.format_intersection_member(intersection.last, prefix, writer, |_, output, _| {
                Ok(output)
            })
        })
    }

    fn format_intersection_member<T>(
        &mut self,
        node: IntersectionMember<'ast>,
        prefix: IntersectionPrefix<'ast>,
        writer: &mut Writer<'ast>,
        finish: impl FnOnce(&mut Self, TypeOutput<'ast>, &mut Writer<'ast>) -> Result<T, FormatError>,
    ) -> Result<T, FormatError> {
        let body_opening = match &prefix {
            IntersectionPrefix::Member { body_opening, .. } => *body_opening,
            _ => BodyOpening::Plain,
        };
        let receives_head_line = match &prefix {
            IntersectionPrefix::Member {
                continuation,
                leading_own_line,
                ..
            } => *leading_own_line || matches!(continuation, IntersectionContinuation::Line),
            IntersectionPrefix::BoundMember {
                boundary,
                continuation,
            } => match boundary.gap() {
                CommentGap::LineComment | CommentGap::Source(LineConstraint::NewLine(_)) => true,
                CommentGap::Source(LineConstraint::Unconstrained) => {
                    matches!(continuation, IntersectionContinuation::Line)
                }
                CommentGap::Source(LineConstraint::SameLine) => false,
            },
            IntersectionPrefix::Empty
            | IntersectionPrefix::Source(_)
            | IntersectionPrefix::SourceMember { .. }
            | IntersectionPrefix::Leading { .. } => false,
        };
        let indent = matches!(
            &prefix,
            IntersectionPrefix::Member {
                continuation: IntersectionContinuation::Line
                    | IntersectionContinuation::Inline { indent: true },
                ..
            } | IntersectionPrefix::BoundMember {
                continuation: IntersectionContinuation::Line
                    | IntersectionContinuation::Inline { indent: true },
                ..
            } | IntersectionPrefix::SourceMember {
                continuation: IntersectionContinuation::Line
                    | IntersectionContinuation::Inline { indent: true },
                ..
            }
        );
        let content = |writer: &mut Writer<'ast>| {
            let mut receives_head_line = receives_head_line;
            match prefix {
                IntersectionPrefix::Empty => {}
                IntersectionPrefix::Source(span) => self.format_verbatim_with_comments(
                    span,
                    self.source_comments_in_range(span),
                    writer,
                )?,
                IntersectionPrefix::SourceMember { after, .. } => {
                    receives_head_line = matches!(
                        self.format_type_source_head_gap(after, writer)?,
                        LineConstraint::NewLine(_)
                    );
                }
                IntersectionPrefix::Leading {
                    boundary,
                    member_start,
                } => {
                    self.format_comment_boundary_with_layout(
                        &boundary.pending(&self.comments),
                        CommentRunLayout::GroupedLeading(member_start),
                        writer,
                    )?;
                }
                IntersectionPrefix::BoundMember {
                    boundary,
                    continuation,
                } => {
                    self.format_comment_boundary(&boundary, writer)?;
                    boundary
                        .line_constraint()
                        .write(writer, FlatSeparator::Space, |writer| match continuation {
                            IntersectionContinuation::Line => writer.line(),
                            IntersectionContinuation::Inline { .. } => writer.space(),
                        });
                }
                IntersectionPrefix::Member {
                    boundary,
                    member_start,
                    leading_own_line,
                    leading_operator,
                    continuation,
                    ..
                } => {
                    if leading_operator {
                        writer.line();
                        writer.text("& ");
                    } else if leading_own_line {
                        writer.line();
                    } else {
                        match continuation {
                            IntersectionContinuation::Line => writer.line(),
                            IntersectionContinuation::Inline { .. } => writer.space(),
                        }
                    }
                    self.format_comment_boundary_with_layout(
                        &boundary,
                        CommentRunLayout::GroupedLeading(member_start),
                        writer,
                    )?;
                }
            }
            let context = TypeContext::IntersectionMember {
                line_continuation: receives_head_line,
                body_opening,
            };
            let output = match node {
                IntersectionMember::Type(node) => {
                    self.format_prepared_type_body(node, context, TypeLayout::Root, writer)?
                }
                IntersectionMember::Prepared(content) => self.format_prepared_type_content_body(
                    *content,
                    context,
                    TypeLayout::Root,
                    writer,
                )?,
            };
            finish(self, output, writer)
        };
        if indent {
            writer.indent(content)
        } else {
            content(writer)
        }
    }

    fn format_intersection_separator(
        &mut self,
        mut boundary: IntersectionBoundary<'ast>,
        continuation: IntersectionContinuation,
        tail: Option<(crate::formatter::comments::ExpressionTail<'ast>, usize)>,
        writer: &mut Writer<'ast>,
    ) -> Result<IntersectionPrefix<'ast>, FormatError> {
        if let IntersectionBoundary::Formatted { before, after, .. }
        | IntersectionBoundary::Bound { before, after, .. } = &mut boundary
        {
            if !before.is_empty() {
                *before = before.pending(&self.comments);
            }
            if !after.is_empty() {
                *after = after.pending(&self.comments);
            }
        }
        if let (
            Some((pending, cut)),
            IntersectionBoundary::Formatted {
                before,
                after,
                member_start,
                ..
            },
        ) = (tail.as_ref(), &boundary)
            && matches!(
                self.comment_binding(
                    pending.comments,
                    Span::new(
                        pending.source_end,
                        pending
                            .comments
                            .last()
                            .map_or(pending.source_end, |comment| comment.span.end)
                    ),
                    None,
                ),
                CommentBinding::Unbound,
            )
        {
            let cut = *cut;
            let source_end = pending.comments[..cut]
                .last()
                .map_or(pending.source_end, |comment| comment.span.end);
            let remaining = pending.comments.len() - cut;
            if cut != 0 {
                let prefix = crate::formatter::comments::ExpressionTail {
                    source_end: pending.source_end,
                    comments: &pending.comments[..cut],
                };
                self.format_expression_tail(Some(prefix), writer)?;
            }
            let comments = self.comments.in_range(Span::new(source_end, *member_start));
            debug_assert_eq!(
                comments.len(),
                remaining + before.comments().len() + after.comments().len()
            );
            let after = self.prepare_comment_boundary(comments, source_end, *member_start);
            writer.space();
            writer.text("&");
            return Ok(IntersectionPrefix::Member {
                boundary: after,
                member_start: *member_start,
                leading_own_line: true,
                leading_operator: false,
                continuation,
                body_opening: BodyOpening::Plain,
            });
        }
        let tail_has_line = tail.as_ref().is_some_and(|(tail, _)| {
            tail.comments
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Line)
        });
        self.format_expression_tail(tail.map(|(tail, _)| tail), writer)?;
        if tail_has_line {
            writer.hard_line();
        }
        let (before, after, member_start, leading_own_line, defer_line) = match boundary {
            IntersectionBoundary::Source {
                operator: source, ..
            } => {
                self.format_source_gap(source.prefix, writer)?;
                return Ok(IntersectionPrefix::SourceMember {
                    after: source.after,
                    continuation,
                });
            }
            IntersectionBoundary::Bound { before, after, .. } => {
                self.format_intersection_before(&before, tail_has_line, writer)?;
                before
                    .line_constraint()
                    .write(writer, FlatSeparator::Space, Writer::space);
                writer.text("&");
                return Ok(IntersectionPrefix::BoundMember {
                    boundary: after,
                    continuation,
                });
            }
            IntersectionBoundary::Formatted {
                before,
                after,
                member_start,
                leading_own_line,
                defer_line,
            } => (before, after, member_start, leading_own_line, defer_line),
        };
        if defer_line && let [comment] = before.comments() {
            self.format_intersection_line_suffix(before.comments(), *comment, writer)?;
        } else {
            self.format_intersection_before(&before, tail_has_line, writer)?;
        }
        let before_has_line =
            self.comment_run_has_own_line_tail(before.comments(), before.source_end());
        let leading_operator = self.options.experimental_operator_position
            == crate::OperatorPosition::Start
            && matches!(continuation, IntersectionContinuation::Line)
            && !before_has_line;
        if before_has_line {
            before
                .line_constraint()
                .write(writer, FlatSeparator::Space, Writer::space);
        } else if !leading_operator {
            writer.space();
        }
        if !leading_operator {
            writer.text("&");
        }
        // A following leading run or line owns the handoff instead of the body.
        let body_opening = if matches!(continuation, IntersectionContinuation::Inline { .. })
            && !leading_own_line
            && after.is_empty()
            && before
                .comments()
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Line)
        {
            BodyOpening::AfterOperatorLine
        } else {
            BodyOpening::Plain
        };
        Ok(IntersectionPrefix::Member {
            boundary: after,
            member_start,
            leading_own_line,
            leading_operator,
            continuation,
            body_opening,
        })
    }

    #[cold]
    fn format_intersection_line_suffix(
        &mut self,
        comments: &'ast [Comment],
        comment: Comment,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.comments.claim(comments)?;
        writer.line_suffix_boundary();
        writer.line_suffix(|writer| {
            writer.space();
            writer.text(self.source(comment.span).trim_end());
        });
        Ok(())
    }

    fn format_intersection_before(
        &mut self,
        before: &CommentBoundary<'ast>,
        line_finished: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if line_finished && !before.is_empty() {
            if before
                .first_comment_start()
                .is_some_and(|start| self.next_line_is_empty(before.source_end(), start))
            {
                writer.hard_line();
            }
            self.format_comment_boundary_with_layout(before, CommentRunLayout::Source, writer)
        } else {
            self.format_comment_boundary(before, writer)
        }
    }

    /// The inline prefix remains with the left member; a following physical
    /// run is prepared with the next member after the separator.
    fn intersection_tail_inline_prefix(
        &self,
        tail: &crate::formatter::comments::ExpressionTail<'ast>,
    ) -> Option<usize> {
        let mut inline_end = tail.source_end;
        let mut inline_count = 0;
        let mut separated = false;
        for (index, comment) in tail.comments.iter().enumerate() {
            if !separated {
                separated = self.line_breaks(inline_end, comment.span.start) != 0;
                if !separated {
                    inline_count = index + 1;
                    inline_end = comment.span.end;
                }
            }
            if comment.kind == CommentKind::Line {
                return Some(inline_count);
            }
        }
        separated.then_some(inline_count)
    }

    pub(super) fn prepare_union(
        &self,
        node: PreparedType,
        types: SubRange<TsType>,
    ) -> Result<PreparedUnion<'ast>, FormatError> {
        let ast = self.ast;
        let mut members = types.iter().map(|id| ast.get_node_in_sub_range(id));
        let Some(first) = members.next() else {
            return Err(self.unsupported("empty union type", node.node));
        };
        let first_start = first.span(ast).start;
        let mut first = self.prepare_type(first, ContentMode::Formatted);
        first.source_owner = node.source_owner;
        self.prepare_union_members(
            node,
            first,
            Span::new(node.node.span(ast).start, first_start),
            first_start,
            members,
        )
    }

    fn union_layout_member(&self, mut member: PreparedType) -> Result<PreparedType, FormatError> {
        loop {
            member = self.normalize_type_head(member)?;
            if member.source_owner.is_some() || member.source_head.is_some() {
                return Ok(member);
            }
            let TsTypeData::TsParenthesizedType(node) = member.data else {
                return Ok(member);
            };
            let parentheses =
                self.prepare_type_parentheses(node, None, None, TypeContext::UnionMember);
            if parentheses.retained {
                return Ok(member);
            }
            member = parentheses.child;
        }
    }

    fn prepare_union_members(
        &self,
        node: PreparedType,
        mut current: PreparedType,
        leading: Span,
        first_start: u32,
        members: impl Iterator<Item = TsType>,
    ) -> Result<PreparedUnion<'ast>, FormatError> {
        let span = node.node.span(self.ast);
        let selected = node.source_owner.map(|owner| (owner, owner.span(self.ast)));
        current.source_owner = selected.and_then(|(owner, selected)| {
            let member = current.node.span(self.ast);
            (member.start <= selected.start && selected.end <= member.end).then_some(owner)
        });
        let preserve_lines = self.diagnostic_range_is_sensitive(span);
        let leading = if leading.start == leading.end {
            UnionLeading::Empty
        } else {
            let comments = self.source_comments_in_range(leading);
            if self.has_suppression && self.content_mode(comments) == ContentMode::Verbatim {
                self.select_type_head_comments(&mut current, comments, first_start);
                UnionLeading::Source(leading)
            } else {
                let Some(operator) = self.find_token(leading, comments, "|") else {
                    return Err(FormatError::unsupported(
                        "union leading operator",
                        None,
                        leading,
                    ));
                };
                let resolve_head_binding = |comment| {
                    let roles = self.comment_roles(comment);
                    // Optimizer and cast annotations have no expression target in a type head.
                    if roles.intersects(CommentRoles::DIAGNOSTIC | CommentRoles::FILE_DIRECTIVE) {
                        CommentBinding::SourceBound
                    } else {
                        CommentBinding::Unbound
                    }
                };
                let split = comments.partition_point(|comment| comment.span.end <= operator);
                let (before, after) = comments.split_at(split);
                let before_binding =
                    self.comment_run_binding(before.iter().copied(), resolve_head_binding);
                let after_binding =
                    self.comment_run_binding(after.iter().copied(), resolve_head_binding);
                let binding = before_binding.combine(after_binding);
                let after = self.prepare_comment_boundary(after, operator + 1, first_start);
                let after = if !after.is_empty() && matches!(after_binding, CommentBinding::Unbound)
                {
                    UnionMemberPrefix::Leading {
                        boundary: after,
                        member_start: first_start,
                    }
                } else {
                    UnionMemberPrefix::Boundary(after)
                };
                UnionLeading::Formatted {
                    before: self.prepare_comment_boundary(before, leading.start, operator),
                    after,
                    retain_operator: node.source_head.is_some()
                        || preserve_lines
                        || !matches!(binding, CommentBinding::Unbound),
                }
            }
        };
        let mut hug = match &leading {
            _ if preserve_lines => UnionHug::Unavailable,
            UnionLeading::Empty => UnionHug::NoObject,
            UnionLeading::Formatted { before, after, .. }
                if before.is_empty() && after.boundary().is_empty() =>
            {
                UnionHug::NoObject
            }
            UnionLeading::Source(_)
            | UnionLeading::MemberHead(_)
            | UnionLeading::Formatted { .. } => UnionHug::Unavailable,
        };
        let mut links = Vec::with_capacity(members.size_hint().0);
        for next in members {
            let mut next = self.prepare_type(next, ContentMode::Formatted);
            next.source_owner = selected.and_then(|(owner, selected)| {
                let member = next.node.span(self.ast);
                (member.start <= selected.start && selected.end <= member.end).then_some(owner)
            });
            let gap = Span::new(
                current.node.span(self.ast).end,
                next.node.span(self.ast).start,
            );
            let boundary = self.prepare_compound_boundary(
                gap,
                CompoundTypeKind::Union,
                &mut current,
                &mut next,
            )?;
            hug.include_boundary(&boundary);
            if !matches!(hug, UnionHug::Unavailable) {
                hug.include(self.union_layout_member(current)?);
            }
            links.push(UnionLink {
                left: current,
                boundary,
            });
            current = next;
        }
        if !matches!(hug, UnionHug::Unavailable) {
            hug.include(self.union_layout_member(current)?);
        }
        let hug = matches!(hug, UnionHug::Object);
        Ok(PreparedUnion {
            data: node.data,
            inline_head_target: (node.source_owner != Some(node.node)
                && node.source_head.is_none())
            .then_some(span),
            leading,
            links,
            last: current,
            trailing: None,
            first_start,
            opening: self.line_constraint(span.start, span.start),
            hug,
            preserve_lines,
        })
    }

    pub(super) fn format_prepared_union(
        &mut self,
        union: PreparedUnion<'ast>,
        context: TypeContext,
        layout: TypeLayout,
        head: Option<Fragment<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<crate::formatter::comments::ExpressionTail<'ast>>, FormatError> {
        self.format_prepared_union_body(union, context, layout, head, writer)
            .map(|output| output.pending)
    }

    pub(super) fn format_prepared_union_body(
        &mut self,
        union: PreparedUnion<'ast>,
        context: TypeContext,
        layout: TypeLayout,
        head: Option<Fragment<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.format_type_body_in_context_with_enclosure(
            union.data,
            context,
            layout,
            union.frame(context, self.ast),
            writer,
            |formatter, layout, enclosure, writer| {
                formatter.format_union_members(union, layout, enclosure, head, None, writer)
            },
        )
    }

    fn format_union_members(
        &mut self,
        union: PreparedUnion<'ast>,
        layout: TypeLayout,
        enclosure: super::TypeEnclosure,
        head: Option<Fragment<'ast>>,
        tail: Option<TypeBoundaryTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let PreparedUnion {
            leading,
            links,
            last,
            trailing,
            opening,
            hug,
            preserve_lines,
            ..
        } = union;
        let options = self.options;
        let scoped_opening = self.tuple_check_opening;
        // Optional parentheses cannot insert a line between a directive and its target.
        let tuple_element = layout == TypeLayout::MultipleTupleElement && !preserve_lines;
        let content = |writer: &mut Writer<'ast>| {
            if let Some(head) = head {
                writer.write_fragment(head);
            }
            let content = |writer: &mut Writer<'ast>| {
                let leading = self.format_union_leading(leading, hug, preserve_lines, writer)?;
                let mut prefix = leading;
                let mut prepared = None;
                let mut links = links.into_iter().peekable();
                while let Some(link) = links.next() {
                    let output =
                        self.format_union_member(link.left, prefix, prepared, hug, writer)?;
                    let adjacency =
                        self.format_expression_tail_adjacency(output.pending, writer)?;
                    let next = links.peek().map_or(last, |link| link.left);
                    (prefix, prepared) =
                        self.format_union_separator(link.boundary, next, hug, adjacency, writer)?;
                }
                let mut output = self.format_union_member(last, prefix, prepared, hug, writer)?;
                let tail = output.pending.take();
                let own_line = self.type_tail_closing_gap(tail.as_ref()).is_some();
                let enclosed_line_tail = enclosure == super::TypeEnclosure::Parentheses
                    && tail.as_ref().is_some_and(|tail| {
                        tail.comments
                            .last()
                            .is_some_and(|comment| comment.kind == CommentKind::Line)
                    });
                // Physical tails participate in this body group even after their
                // original enclosing pair has been removed.
                let enclosed_packet_tail = enclosure == super::TypeEnclosure::Parentheses
                    && self
                        .type_tail_continuation_gap(tail.as_ref(), false)
                        .is_some();
                if enclosed_line_tail
                    || enclosed_packet_tail
                    || layout == TypeLayout::ContinuationRoot
                        && self
                            .type_tail_continuation_gap(tail.as_ref(), true)
                            .is_some()
                    || layout == TypeLayout::ConditionalConsequent && own_line
                {
                    writer.break_parent();
                }
                let tail = if enclosed_packet_tail {
                    self.format_expression_tail(tail, writer)?;
                    None
                } else {
                    tail
                };
                if let Some(trailing) = trailing {
                    let adjacency = self.format_expression_tail_adjacency(tail, writer)?;
                    self.format_comment_boundary_after(&trailing, adjacency, writer)?;
                    Ok(TypeOutput::closed())
                } else {
                    output.pending = tail;
                    Ok(output)
                }
            };
            let output = if hug || tuple_element {
                content(writer)?
            } else {
                writer.group(false, content)?
            };
            if let Some(tail) = tail {
                self.format_expression_tail(output.pending, writer)?;
                self.format_type_boundary_tail(tail, writer)?;
                Ok(TypeOutput::closed())
            } else {
                Ok(output)
            }
        };
        if hug {
            return content(writer);
        }
        match layout {
            TypeLayout::MultipleTupleElement if tuple_element => writer.group(false, |writer| {
                let tail = writer.indent(|writer| {
                    writer.if_break("(");
                    writer.soft_line();
                    content(writer)
                })?;
                writer.soft_line();
                writer.if_break(")");
                Ok(tail)
            }),
            TypeLayout::MultipleTupleElement
            | TypeLayout::AliasRhs
            | TypeLayout::ContinuationRoot
            | TypeLayout::CallerIndented
            | TypeLayout::ConditionalTest
            | TypeLayout::ConditionalConsequent
            | TypeLayout::ConditionalAlternate => content(writer),
            TypeLayout::Root
            | TypeLayout::SignatureParameter
            | TypeLayout::OpeningProvided
            | TypeLayout::TupleCheckOpening => writer.group(false, |writer| {
                writer.indent(|writer| {
                    match layout {
                        TypeLayout::OpeningProvided => {}
                        TypeLayout::TupleCheckOpening if !preserve_lines => {
                            let opening = scoped_opening
                                .expect("tuple check layout is scoped to its element");
                            Self::write_tuple_check_opening(opening, options, writer)?;
                        }
                        _ => opening.write_breakable(writer, FlatSeparator::Empty),
                    }
                    content(writer)
                })
            }),
        }
    }

    /// Keep the union's fit probe on the tuple element's new line. The existing
    /// line captures the tuple indent, so a broken check supplies its extra
    /// indentation before the first bar. Later lines use the union's indent scope.
    fn write_tuple_check_opening(
        opening: TupleCheckOpening,
        options: FormatOptions,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let write_indent = |writer: &mut Writer<'ast>| match options.indent_style {
            IndentStyle::Tab => writer.tab_indent_if_break(),
            IndentStyle::Space => writer.if_break(
                &"                                                                "
                    [..usize::from(options.indent_width.value())],
            ),
        };
        match opening {
            TupleCheckOpening::Line => write_indent(writer),
            TupleCheckOpening::Group(group) => {
                let (broken, ()) = writer.record_with_value(|writer| {
                    write_indent(writer);
                    Ok::<_, FormatError>(())
                })?;
                let (flat, ()) = writer.record_with_value(|writer| {
                    writer.soft_line();
                    Ok::<_, FormatError>(())
                })?;
                writer.if_break_doc(ConditionTarget::Group(group), broken, flat);
            }
        }
        Ok(())
    }

    fn format_union_leading(
        &mut self,
        leading: UnionLeading<'ast>,
        hug: bool,
        preserve_lines: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<UnionMemberPrefix<'ast>>, FormatError> {
        // A source-sensitive union can inherit a broken group while its own
        // separators remain on their original lines. Its leading operator must
        // therefore come from the source rather than the surrounding group.
        match leading {
            UnionLeading::Source(span) => {
                self.format_verbatim_with_comments(
                    span,
                    self.source_comments_in_range(span),
                    writer,
                )?;
                Ok(None)
            }
            UnionLeading::Empty => {
                if !hug && !preserve_lines {
                    writer.if_break("| ");
                }
                Ok(None)
            }
            UnionLeading::MemberHead(prefix) => {
                if !hug && !preserve_lines {
                    writer.if_break("| ");
                }
                Ok(Some(prefix))
            }
            UnionLeading::Formatted {
                before,
                mut after,
                retain_operator,
            } => {
                self.format_comment_boundary(&before.pending(&self.comments), writer)?;
                before
                    .line_constraint()
                    .write(writer, FlatSeparator::Empty, |_| {});
                // A leading packet starts at the member; its separator belongs to the operator.
                let operator = match &after {
                    UnionMemberPrefix::Leading { .. } => "| ",
                    UnionMemberPrefix::Boundary(boundary)
                        if boundary.is_empty() && !retain_operator =>
                    {
                        "| "
                    }
                    UnionMemberPrefix::Boundary(_) => "|",
                };
                if retain_operator {
                    writer.text(operator);
                } else if !hug && !preserve_lines {
                    writer.if_break(operator);
                }
                if after.boundary().is_empty() {
                    after.boundary().line_constraint().write(
                        writer,
                        if retain_operator {
                            FlatSeparator::Space
                        } else {
                            FlatSeparator::Empty
                        },
                        |writer| {
                            if retain_operator {
                                writer.space();
                            }
                        },
                    );
                    Ok(None)
                } else {
                    let boundary = match &mut after {
                        UnionMemberPrefix::Boundary(boundary)
                        | UnionMemberPrefix::Leading { boundary, .. } => boundary,
                    };
                    *boundary = boundary.pending(&self.comments);
                    Ok(Some(after))
                }
            }
        }
    }

    fn format_union_member(
        &mut self,
        node: PreparedType,
        prefix: Option<UnionMemberPrefix<'ast>>,
        prepared: Option<Box<PreparedTypeContent<'ast>>>,
        hug: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let align = !hug && self.union_member_needs_alignment(node, prefix.as_ref());
        let content = |writer: &mut Writer<'ast>| {
            if let Some(prefix) = prefix {
                match prefix {
                    UnionMemberPrefix::Boundary(boundary) => {
                        self.format_comment_boundary(&boundary, writer)?;
                        boundary.line_constraint().write(
                            writer,
                            FlatSeparator::Space,
                            Writer::space,
                        );
                    }
                    UnionMemberPrefix::Leading {
                        boundary,
                        member_start,
                    } => {
                        self.format_comment_boundary_with_layout(
                            &boundary,
                            CommentRunLayout::GroupedLeading(member_start),
                            writer,
                        )?;
                    }
                }
            }
            let output = match prepared {
                Some(content) => self.format_prepared_type_content_body(
                    *content,
                    TypeContext::UnionMember,
                    TypeLayout::Root,
                    writer,
                )?,
                None => self.format_prepared_type_body(
                    node,
                    TypeContext::UnionMember,
                    TypeLayout::Root,
                    writer,
                )?,
            };
            Ok(output)
        };
        if align {
            writer.align(2, content)
        } else {
            content(writer)
        }
    }

    fn union_member_needs_alignment(
        &self,
        node: PreparedType,
        prefix: Option<&UnionMemberPrefix<'ast>>,
    ) -> bool {
        if node.source_owner.is_some()
            || prefix.is_some_and(|prefix| {
                let boundary = prefix.boundary();
                !boundary.is_empty() || boundary.gap().requires_line()
            })
        {
            return true;
        }
        // Alignment is inert for leaves whose complete content has no continuation line.
        match node.data {
            TsTypeData::TsAnyKeyword(_)
            | TsTypeData::TsUnknownKeyword(_)
            | TsTypeData::TsNeverKeyword(_)
            | TsTypeData::TsVoidKeyword(_)
            | TsTypeData::TsNullKeyword(_)
            | TsTypeData::TsUndefinedKeyword(_)
            | TsTypeData::TsStringKeyword(_)
            | TsTypeData::TsNumberKeyword(_)
            | TsTypeData::TsBigIntKeyword(_)
            | TsTypeData::TsBooleanKeyword(_)
            | TsTypeData::TsSymbolKeyword(_)
            | TsTypeData::TsObjectKeyword(_)
            | TsTypeData::TsIntrinsicKeyword(_)
            | TsTypeData::TsThisType(_) => false,
            TsTypeData::TsTypeReference(reference) => {
                reference.type_arguments(self.ast).is_some()
                    || matches!(
                        self.ast.ts_type_name_data(reference.type_name(self.ast)),
                        TsTypeNameData::TsQualifiedName(_)
                    )
            }
            TsTypeData::TsLiteralType(literal) => !matches!(
                self.ast.ts_literal_data(literal.literal(self.ast)),
                TsLiteralData::NumericLiteral(_)
                    | TsLiteralData::BigIntLiteral(_)
                    | TsLiteralData::BooleanLiteral(_)
            ),
            _ => true,
        }
    }

    fn format_union_separator(
        &mut self,
        boundary: TypeBoundaryLayout<'ast>,
        next: PreparedType,
        hug: bool,
        adjacency: PreparedCommentAdjacency,
        writer: &mut Writer<'ast>,
    ) -> Result<
        (
            Option<UnionMemberPrefix<'ast>>,
            Option<Box<PreparedTypeContent<'ast>>>,
        ),
        FormatError,
    > {
        let (before, after) = match boundary {
            TypeBoundaryLayout::Source(span) => {
                self.format_verbatim_with_comments(
                    span,
                    self.source_comments_in_range(span),
                    writer,
                )?;
                return Ok((None, None));
            }
            TypeBoundaryLayout::Formatted { before, after } => (
                before.pending(&self.comments),
                after.pending(&self.comments),
            ),
        };
        let head = if !hug
            && self
                .comments
                .first()
                .is_some_and(|comment| comment.span.start < next.node.span(self.ast).end)
        {
            self.type_movable_head(next, TypeContext::UnionMember)
        } else {
            None
        };
        self.format_comment_boundary_after(&before, adjacency, writer)?;
        before
            .line_constraint()
            .write(writer, FlatSeparator::Space, |writer| {
                if hug {
                    writer.space();
                } else {
                    writer.line();
                }
            });
        if let Some(head) = head
            && head.comments.iter().any(|comment| {
                comment.kind == CommentKind::Line
                    || self.layout_line_starts_line(comment.span.start)
            })
            && matches!(
                self.comment_boundary_binding(&after, next.node.span(self.ast)),
                CommentBinding::Unbound
            )
        {
            let content = self.format_movable_type_head(
                next,
                &mut PendingTypeHead::new(
                    after.comments(),
                    next.node.span(self.ast).start,
                    Some(head),
                ),
                TypeContext::UnionMember,
                writer,
            )?;
            writer.text("| ");
            return Ok((None, Some(Box::new(content))));
        }
        writer.text("|");
        Ok((Some(UnionMemberPrefix::Boundary(after)), None))
    }

    /// Layout sees the surviving type after empty, removable compound heads disappear.
    pub(in crate::formatter) fn normalize_type_head(
        &self,
        mut node: PreparedType,
    ) -> Result<PreparedType, FormatError> {
        while node.source_owner.is_none() && node.source_head.is_none() {
            let single = match node.data {
                TsTypeData::TsUnionType(union) => union.types(self.ast).len() == 1,
                TsTypeData::TsIntersectionType(intersection) => {
                    intersection.types(self.ast).len() == 1
                }
                _ => false,
            };
            if !single {
                break;
            }
            match self.prepare_single_compound(node)?.into_headless_type() {
                Ok(child) => node = child,
                Err(_) => break,
            }
        }
        Ok(node)
    }

    pub(super) fn prepare_single_compound(
        &self,
        node: PreparedType,
    ) -> Result<SingleCompoundHead<'ast>, FormatError> {
        let (types, kind) = match node.data {
            TsTypeData::TsUnionType(union) => (union.types(self.ast), CompoundTypeKind::Union),
            TsTypeData::TsIntersectionType(intersection) => {
                (intersection.types(self.ast), CompoundTypeKind::Intersection)
            }
            _ => unreachable!("single compound dispatch retains its actual compound owner"),
        };
        let Some(first) = types.iter().next() else {
            return Err(self.unsupported("empty compound type", node.node));
        };
        let first = self.ast.get_node_in_sub_range(first);
        let span = first.span(self.ast);
        let mut current = self.prepare_type(first, ContentMode::Formatted);
        current.source_owner = node.source_owner;
        current.source_head = node.source_head.filter(|&owner| owner != node.node);
        self.prepare_single_compound_head(
            node,
            current,
            Span::new(node.node.span(self.ast).start, span.start),
            span,
            kind,
        )
    }

    fn prepare_single_compound_head(
        &self,
        node: PreparedType,
        mut current: PreparedType,
        leading: Span,
        first_span: Span,
        kind: CompoundTypeKind,
    ) -> Result<SingleCompoundHead<'ast>, FormatError> {
        let comments = self.source_comments_in_range(leading);
        let movable = node.source_owner.is_none()
            && node.source_head.is_none()
            && matches!(
                self.comment_binding(comments, leading, Some(first_span)),
                CommentBinding::Unbound
            );
        if !movable {
            self.select_type_head_comments(&mut current, comments, first_span.start);
        } else if leading.start != leading.end
            && self.find_token(leading, comments, kind.token()).is_none()
        {
            return Err(FormatError::unsupported(
                "single compound leading operator",
                None,
                leading,
            ));
        }
        Ok(SingleCompoundHead {
            data: node.data,
            current,
            leading,
            first_start: first_span.start,
            comments,
            kind,
            movable,
        })
    }

    pub(super) fn format_single_compound_head(
        &mut self,
        single: SingleCompoundHead<'ast>,
        context: TypeContext,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedTypeContent<'ast>, FormatError> {
        if !single.movable {
            return Ok(PreparedTypeContent::Compound(single));
        }
        self.format_movable_type_head(
            single.current,
            &mut PendingTypeHead::new(
                self.comments.pending_suffix(single.comments),
                single.first_start,
                self.type_movable_head(single.current, context),
            ),
            context,
            writer,
        )
    }

    /// Both preparation routes keep the same original owner and packet certificate.
    fn transfer_union_inline_head(
        &self,
        union: &mut PreparedUnion<'ast>,
        pending: &mut PendingTypeHead<'ast>,
    ) {
        if pending.group == TypeHeadGroup::Caller
            && matches!(pending.position, TypeHeadPosition::Emitted)
        {
            pending.position = TypeHeadPosition::Leading;
        }
        let Some(target) = union.inline_head_target else {
            return;
        };
        let Some(first) = pending.comments.first() else {
            return;
        };
        if matches!(pending.position, TypeHeadPosition::SourceLines)
            || !union.accepts_inline_head()
            || !self.union_head_is_inline(pending.comments, pending.next_start)
            || !matches!(
                self.comment_binding(
                    pending.comments,
                    Span::new(first.span.start, target.start),
                    Some(target),
                ),
                CommentBinding::Unbound
            )
        {
            return;
        }
        let comments = std::mem::take(&mut pending.comments);
        let boundary =
            self.prepare_comment_boundary(comments, first.span.start, pending.next_start);
        union.set_inline_head(boundary, pending.next_start);
    }

    pub(super) fn format_prepared_type_content_head(
        &mut self,
        content: PreparedTypeContent<'ast>,
        pending: &mut PendingTypeHead<'ast>,
        context: TypeContext,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedTypeContent<'ast>, FormatError> {
        match content {
            PreparedTypeContent::Type(node) => {
                self.format_movable_type_head(node, pending, context, writer)
            }
            PreparedTypeContent::Union(mut union)
                if matches!(&union.leading, UnionLeading::Empty) =>
            {
                // Only a synthesized bar can receive this eager head. Existing
                // source-operator packets keep their original emission path.
                self.transfer_union_inline_head(&mut union, pending);
                self.format_type_head_packet(pending, pending.next_start, writer)?;
                Ok(PreparedTypeContent::Union(union))
            }
            PreparedTypeContent::Intersection(intersection) => self
                .format_intersection_head_with_pending(intersection, pending, writer)
                .map(PreparedTypeContent::Intersection),
            PreparedTypeContent::Parentheses(parentheses)
                if parentheses.movable
                    && !context.preserves_union_head(parentheses.child.node, self.ast) =>
            {
                let comments = self.comments.pending_suffix(parentheses.leading_comments);
                self.extend_type_head_packet(pending, comments, parentheses.child_span.start);
                pending.leading = self.type_movable_head(parentheses.child, context);
                self.format_movable_type_head(parentheses.child, pending, context, writer)
            }
            PreparedTypeContent::Compound(single) if single.movable => {
                self.extend_type_head_packet(pending, single.comments, single.first_start);
                pending.leading = self.type_movable_head(single.current, context);
                self.format_movable_type_head(single.current, pending, context, writer)
            }
            content => {
                self.format_type_head_packet(pending, pending.next_start, writer)?;
                Ok(content)
            }
        }
    }

    /// Removed leading wrappers leave one contiguous, still unclaimed head.
    fn extend_type_head_packet(
        &self,
        pending: &mut PendingTypeHead<'ast>,
        comments: &'ast [Comment],
        next_start: u32,
    ) {
        if let Some(last) = comments.last() {
            let start = pending
                .comments
                .first()
                .map_or(comments[0].span.start, |comment| {
                    comment.span.start.min(comments[0].span.start)
                });
            let end = pending
                .comments
                .last()
                .map_or(last.span.end, |comment| comment.span.end.max(last.span.end));
            pending.comments = self.comments.in_range(Span::new(start, end));
            pending.next_start = next_start;
        }
    }

    fn format_type_head_packet(
        &mut self,
        pending: &mut PendingTypeHead<'ast>,
        next_start: u32,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let comments = std::mem::take(&mut pending.comments);
        let Some(first) = comments.first() else {
            return Ok(());
        };
        let opening = std::mem::replace(&mut pending.opening, CommentOpening::Needed);
        self.comments.claim(comments)?;
        if matches!(pending.position, TypeHeadPosition::SourceLines) {
            // The caller owns the opening; keep this source frontier own-line.
            writer.break_parent();
            self.format_comment_run(comments, CommentRunLayout::Source, writer)?;
            if let Some(last) = comments.last() {
                self.comment_gap_after_constraint(*last, next_start).write(
                    writer,
                    FlatSeparator::Space,
                    |_| {},
                );
            }
            return Ok(());
        }
        let mut riding = &[][..];
        if matches!(pending.position, TypeHeadPosition::Inline) {
            let mut end = first.span.start;
            for (index, comment) in comments.iter().enumerate() {
                if self.line_breaks(end, comment.span.start) != 0
                    || self.line_breaks(comment.span.start, comment.span.end) != 0
                {
                    pending.position = TypeHeadPosition::Leading;
                    break;
                }
                if comment.kind == CommentKind::Line {
                    riding = &comments[..=index];
                    pending.position = TypeHeadPosition::Riding;
                    break;
                }
                end = comment.span.end;
            }
            if matches!(pending.position, TypeHeadPosition::Inline)
                && self.line_breaks(end, next_start) != 0
            {
                pending.position = TypeHeadPosition::Leading;
            }
        }
        let comments = if let Some(last) = riding.last() {
            let (_, remaining) = comments.split_at(riding.len());
            self.format_inline_trailing_comments_with_opening(riding, opening, writer)?;
            let next = remaining
                .first()
                .map_or(next_start, |comment| comment.span.start);
            writer.hard_line();
            if self.next_line_is_empty(last.span.end, next) {
                writer.hard_line();
            }
            remaining
        } else {
            comments
        };
        if matches!(pending.position, TypeHeadPosition::Emitted) {
            self.format_comment_run(
                comments,
                CommentRunLayout::InlineLeading(next_start),
                writer,
            )
        } else {
            self.format_relocated_type_head(comments, next_start, writer)
        }
    }

    pub(super) fn union_head_is_inline(&self, comments: &[Comment], next_start: u32) -> bool {
        comments.first().is_some_and(|first| {
            comments
                .iter()
                .all(|comment| comment.kind == CommentKind::Block)
                && self.line_breaks(first.span.start, next_start) == 0
        })
    }

    /// Keep the exterior prefix while returning an adjacent run to the member owner.
    pub(super) fn prepare_union_inline_packet(
        &self,
        union: &mut PreparedUnion<'ast>,
        boundary: &CommentBoundary<'ast>,
    ) -> Option<PreparedUnionHeadPrefix<'ast>> {
        let comments = boundary.comments();
        if comments.is_empty() {
            return None;
        }
        if !union.accepts_inline_head() {
            return None;
        }
        let target = union.inline_head_target?;
        let mut split = comments.len();
        let mut next = target.start;
        while split != 0 {
            let comment = comments[split - 1];
            if comment.kind != CommentKind::Block || self.line_breaks(comment.span.end, next) != 0 {
                break;
            }
            if self.line_breaks(comment.span.start, comment.span.end) != 0 {
                return None;
            }
            next = comment.span.start;
            split -= 1;
        }
        let (prefix, member) = comments.split_at(split);
        let first = member.first()?;
        if !matches!(
            self.comment_binding(
                member,
                Span::new(first.span.start, target.start),
                Some(target),
            ),
            CommentBinding::Unbound
        ) {
            return None;
        }
        let prefix = self.prepare_comment_boundary(prefix, boundary.source_end(), first.span.start);
        let opening = self.line_constraint(boundary.source_end(), comments[0].span.start);
        let next_start = first.span.start;
        let member = self.prepare_comment_boundary(member, first.span.start, target.start);
        union.set_inline_head(member, target.start);
        Some(PreparedUnionHeadPrefix {
            boundary: prefix,
            next_start,
            opening,
        })
    }

    /// Delay the complete head until its surviving content owner is known.
    pub(super) fn format_movable_type_head(
        &mut self,
        current: PreparedType,
        pending: &mut PendingTypeHead<'ast>,
        context: TypeContext,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedTypeContent<'ast>, FormatError> {
        self.with_recursion(current.node, |formatter| {
            formatter.format_movable_type_head_inner(current, pending, context, writer)
        })
    }

    fn format_movable_type_head_inner(
        &mut self,
        mut current: PreparedType,
        pending: &mut PendingTypeHead<'ast>,
        context: TypeContext,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedTypeContent<'ast>, FormatError> {
        let content = loop {
            if let Some(projection) = current.suppressed_projection()
                && let Some(head) = self.projected_suppressed_type(projection)
            {
                if !head.comments.is_empty() {
                    self.extend_type_head_packet(
                        pending,
                        head.comments,
                        head.node.node.span(self.ast).start,
                    );
                    pending.position = TypeHeadPosition::SourceLines;
                }
                current = head.node;
            }
            if current.source_owner == Some(current.node) || current.source_head.is_some() {
                break PreparedTypeContent::Type(current);
            }
            let (next, comments, next_start) = match current.data {
                TsTypeData::TsParenthesizedType(parentheses) => {
                    let parentheses = self.prepare_type_parentheses(
                        parentheses,
                        current.source_owner,
                        current.source_head,
                        context,
                    );
                    if parentheses.retained
                        && (!parentheses.movable
                            || (pending
                                .leading
                                .is_none_or(|head| head.owner != current.data)
                                && context.preserves_union_head(parentheses.child.node, self.ast)))
                    {
                        break PreparedTypeContent::Parentheses(parentheses);
                    }
                    (
                        parentheses.child,
                        self.comments.pending_suffix(parentheses.leading_comments),
                        parentheses.child_span.start,
                    )
                }
                TsTypeData::TsUnionType(union) if union.types(self.ast).len() == 1 => {
                    let single = self.prepare_single_compound(current)?;
                    if !single.movable {
                        break PreparedTypeContent::Compound(single);
                    }
                    (single.current, single.comments, single.first_start)
                }
                TsTypeData::TsIntersectionType(intersection)
                    if intersection.types(self.ast).len() == 1 =>
                {
                    let single = self.prepare_single_compound(current)?;
                    if !single.movable {
                        break PreparedTypeContent::Compound(single);
                    }
                    (single.current, single.comments, single.first_start)
                }
                TsTypeData::TsArrayType(node) => {
                    if pending.leading.is_none() {
                        break PreparedTypeContent::Type(current);
                    }
                    let postfix = self.format_postfix_head(
                        super::postfix::PostfixTypeOwner::Array(node),
                        pending,
                        writer,
                    )?;
                    break PreparedTypeContent::Postfix(postfix);
                }
                TsTypeData::TsIndexedAccessType(node) => {
                    if pending.leading.is_none() {
                        break PreparedTypeContent::Type(current);
                    }
                    let postfix = self.format_postfix_head(
                        super::postfix::PostfixTypeOwner::Indexed(node),
                        pending,
                        writer,
                    )?;
                    break PreparedTypeContent::Postfix(postfix);
                }
                TsTypeData::TsConditionalType(node) => {
                    if pending.leading.is_none() && pending.comments.is_empty() {
                        break PreparedTypeContent::Type(current);
                    }
                    let conditional = self.format_conditional_head(node, pending, writer)?;
                    break PreparedTypeContent::Conditional(conditional);
                }
                TsTypeData::TsUnionType(union) => {
                    let mut union = self.prepare_union(current, union.types(self.ast))?;
                    self.transfer_union_inline_head(&mut union, pending);
                    break PreparedTypeContent::Union(union);
                }
                TsTypeData::TsIntersectionType(intersection) => {
                    let intersection =
                        self.prepare_intersection(current, intersection.types(self.ast))?;
                    let intersection =
                        self.format_intersection_head_with_pending(intersection, pending, writer)?;
                    break PreparedTypeContent::Intersection(intersection);
                }
                _ => break PreparedTypeContent::Type(current),
            };
            self.extend_type_head_packet(pending, comments, next_start);
            if pending
                .leading
                .is_some_and(|head| head.owner == current.data)
            {
                pending.leading = self.type_movable_head(next, context);
            }
            current = next;
        };
        self.format_type_head_packet(pending, pending.next_start, writer)?;
        Ok(content)
    }

    pub(super) fn format_prepared_type_content(
        &mut self,
        content: PreparedTypeContent<'ast>,
        context: TypeContext,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<crate::formatter::comments::ExpressionTail<'ast>>, FormatError> {
        self.format_prepared_type_content_body(content, context, layout, writer)
            .map(|output| output.pending)
    }

    pub(super) fn format_prepared_type_content_body(
        &mut self,
        content: PreparedTypeContent<'ast>,
        context: TypeContext,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.with_recursion_scope(|formatter| {
            formatter.format_prepared_type_content_inner(content, context, layout, writer)
        })
    }

    fn format_prepared_type_content_inner(
        &mut self,
        content: PreparedTypeContent<'ast>,
        context: TypeContext,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        match content {
            PreparedTypeContent::Union(union) => {
                self.format_prepared_union_body(union, context, layout, None, writer)
            }
            PreparedTypeContent::Intersection(intersection) => {
                self.format_prepared_intersection_body(intersection, context, layout, writer)
            }
            PreparedTypeContent::Postfix(postfix) => {
                self.format_prepared_postfix_type_body(postfix, context, layout, writer)
            }
            PreparedTypeContent::Conditional(conditional) => {
                self.format_prepared_conditional_type_body(conditional, context, layout, writer)
            }
            PreparedTypeContent::Type(node) => {
                self.format_prepared_type_body(node, context, layout, writer)
            }
            PreparedTypeContent::Parentheses(parentheses) => {
                self.format_prepared_type_parentheses_body(parentheses, context, layout, writer)
            }
            PreparedTypeContent::Compound(single) => self.format_type_body_in_context(
                single.data,
                context,
                layout,
                writer,
                |formatter, layout, writer| {
                    formatter.group_compound_members(
                        CompoundHead {
                            current: single.current,
                            leading: single.leading,
                            first_start: single.first_start,
                            leading_comments: single.comments,
                            single: true,
                        },
                        std::iter::empty(),
                        single.kind,
                        layout,
                        writer,
                    )
                },
            ),
        }
    }

    fn group_compound_members(
        &mut self,
        head: CompoundHead<'ast>,
        members: impl Iterator<Item = TsType>,
        kind: CompoundTypeKind,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let ast = self.ast;
        let CompoundHead {
            mut current,
            leading,
            first_start,
            leading_comments: comments,
            single,
        } = head;
        writer.group(false, |writer| {
            let content = |writer: &mut Writer<'ast>| {
                let mut leading_operator = false;
                if leading.start != leading.end {
                    if self.content_mode(comments) == ContentMode::Verbatim {
                        self.format_source_gap(leading, writer)?;
                        leading_operator = true;
                    } else if let Some(operator) = self.find_token(leading, comments, kind.token())
                    {
                        self.format_source_token_gap(leading.start, operator, false, writer)?;
                        // A retained leading operator keeps its comment slot inside
                        // the compound on both formatting passes.
                        leading_operator = single || !comments.is_empty();
                        if leading_operator {
                            writer.text(kind.token());
                        }
                        self.format_source_token_gap(
                            operator + 1,
                            first_start,
                            leading_operator,
                            writer,
                        )?;
                    }
                }
                if layout == TypeLayout::AliasRhs
                    && matches!(kind, CompoundTypeKind::Union)
                    && !leading_operator
                {
                    writer.if_break("| ");
                }
                for next in members {
                    let mut next = self.prepare_type(next, ContentMode::Formatted);
                    let gap = Span::new(current.node.span(ast).end, next.node.span(ast).start);
                    let boundary =
                        self.prepare_compound_boundary(gap, kind, &mut current, &mut next)?;
                    let output = self.format_compound_member(current, kind, layout, writer)?;
                    self.format_expression_tail(output.pending, writer)?;
                    self.format_compound_boundary(boundary, kind, writer)?;
                    current = next;
                }
                let output = self.format_compound_member(current, kind, layout, writer)?;
                self.format_expression_tail(output.pending, writer)?;
                Ok(TypeOutput::closed())
            };
            if layout == TypeLayout::AliasRhs {
                content(writer)
            } else {
                writer.indent(content)
            }
        })
    }

    fn format_compound_member(
        &mut self,
        node: PreparedType,
        kind: CompoundTypeKind,
        layout: TypeLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let context = match kind {
            CompoundTypeKind::Union => TypeContext::UnionMember,
            CompoundTypeKind::Intersection => TypeContext::CompoundMember,
        };
        if layout == TypeLayout::AliasRhs && matches!(kind, CompoundTypeKind::Union) {
            writer.align(2, |writer| {
                self.format_prepared_type_body(node, context, TypeLayout::Root, writer)
            })
        } else {
            self.format_prepared_type_body(node, context, TypeLayout::Root, writer)
        }
    }

    fn prepare_compound_boundary(
        &self,
        gap: Span,
        kind: CompoundTypeKind,
        left: &mut PreparedType,
        right: &mut PreparedType,
    ) -> Result<TypeBoundaryLayout<'ast>, FormatError> {
        let comments = self.source_comments_in_range(gap);
        let Some(operator) = self.find_token(gap, comments, kind.token()) else {
            return Err(FormatError::unsupported(
                "compound type operator",
                None,
                gap,
            ));
        };
        let split = comments.partition_point(|comment| comment.span.end <= operator);
        let (before, after) = comments.split_at(split);
        if self.has_suppression {
            let source = match kind {
                CompoundTypeKind::Union => self.select_compound_boundary_suppression::<true>(
                    operator, comments, split, left, right,
                ),
                CompoundTypeKind::Intersection => self
                    .select_compound_boundary_suppression::<false>(
                        operator, comments, split, left, right,
                    ),
            };
            if let Some(target) = source {
                let right_span = right.node.span(self.ast);
                if matches!(kind, CompoundTypeKind::Union)
                    && matches!(target, TypeSuppressionTarget::Following)
                    && right.source_owner == Some(right.node)
                    && comments.first().is_some_and(|comment| {
                        let previous_end = if comment.span.start < operator {
                            gap.start
                        } else {
                            operator + 1
                        };
                        self.line_breaks(previous_end, comment.span.start) != 0
                    })
                    && self
                        .comment_binding(comments, gap, Some(right_span))
                        .allows_relocation(Some(right_span))
                {
                    return Ok(TypeBoundaryLayout::Formatted {
                        before: self.prepare_comment_boundary(comments, gap.start, gap.end),
                        after: CommentBoundary::adjacent(gap.end),
                    });
                }
                return Ok(TypeBoundaryLayout::Source(gap));
            }
        }
        if matches!(kind, CompoundTypeKind::Union)
            && !comments.is_empty()
            && matches!(
                self.comment_binding(comments, gap, Some(right.node.span(self.ast))),
                CommentBinding::Unbound
            )
        {
            let Some(trailing_count) = self.union_comment_attachments(comments, operator, gap.end)
            else {
                // Interleaved owners cannot be regrouped without reordering the packet.
                return Ok(TypeBoundaryLayout::Source(gap));
            };
            let (trailing, leading) = comments.split_at(trailing_count);
            return Ok(TypeBoundaryLayout::Formatted {
                before: self.prepare_comment_boundary(trailing, gap.start, gap.end),
                after: self.prepare_comment_boundary(leading, operator + 1, gap.end),
            });
        }
        Ok(TypeBoundaryLayout::Formatted {
            before: self.prepare_comment_boundary(before, gap.start, operator),
            after: self.prepare_comment_boundary(after, operator + 1, gap.end),
        })
    }

    /// Union own-line and end-of-line runs belong to the preceding member;
    /// an inline run after the operator belongs to the following member.
    fn union_comment_attachments(
        &self,
        comments: &[Comment],
        operator: u32,
        member_start: u32,
    ) -> Option<usize> {
        let mut trailing_count = 0;
        let mut leading = false;
        let mut start = 0;
        while let Some(first) = comments.get(start) {
            let before_operator = first.span.end <= operator;
            let mut end = start + 1;
            let mut last = first;
            while let Some(next) = comments.get(end) {
                if (next.span.end <= operator) != before_operator
                    || !self.source_comment_gap_is_run(*last, *next)
                {
                    break;
                }
                last = next;
                end += 1;
            }
            let following = comments
                .get(end)
                .map_or(member_start, |next| next.span.start);
            let ends_line = self.line_breaks(last.span.end, following) != 0;
            if !before_operator && !ends_line {
                leading = true;
            } else if leading {
                return None;
            } else {
                trailing_count = end;
            }
            start = end;
        }
        Some(trailing_count)
    }

    fn select_compound_boundary_suppression<const UNION: bool>(
        &self,
        operator: u32,
        comments: &[Comment],
        split: usize,
        left: &mut PreparedType,
        right: &mut PreparedType,
    ) -> Option<TypeSuppressionTarget> {
        if !self.has_suppression {
            return None;
        }
        let (before, after) = comments.split_at(split);
        let mut target: Option<TypeSuppressionTarget> = None;
        let mut attachment = None;
        for (_, position) in self.suppressed_comment_runs(before, operator) {
            let selected = if matches!(position, SuppressionPosition::OwnLine) {
                TypeSuppressionTarget::Following
            } else {
                TypeSuppressionTarget::Preceding
            };
            target = Some(target.map_or(selected, |target| target.combine(selected)));
            if matches!(position, SuppressionPosition::OwnLine) {
                if UNION {
                    right.source_owner = Some(right.node);
                } else {
                    let attachment =
                        attachment.get_or_insert_with(|| self.type_attachment_head(right.node));
                    self.select_type_head_with_attachment(right, attachment, position);
                }
            } else {
                left.source_owner = Some(left.node);
            }
        }
        for (_, position) in self.suppressed_comment_runs(after, right.node.span(self.ast).start) {
            let selected = if matches!(position, SuppressionPosition::EndOfLine) {
                TypeSuppressionTarget::Preceding
            } else {
                TypeSuppressionTarget::Following
            };
            target = Some(target.map_or(selected, |target| target.combine(selected)));
            if matches!(position, SuppressionPosition::EndOfLine) {
                left.source_owner = Some(left.node);
            } else {
                if UNION {
                    right.source_owner = Some(right.node);
                } else {
                    let attachment =
                        attachment.get_or_insert_with(|| self.type_attachment_head(right.node));
                    self.select_type_head_with_attachment(right, attachment, position);
                }
            }
        }
        if let Some(attachment) = attachment {
            self.finalize_type_head(right, &attachment, comments);
        }
        target
    }

    fn format_compound_boundary(
        &mut self,
        boundary: TypeBoundaryLayout<'ast>,
        kind: CompoundTypeKind,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let (before, after) = match boundary {
            TypeBoundaryLayout::Source(gap) => return self.format_source_gap(gap, writer),
            TypeBoundaryLayout::Formatted { before, after } => (
                before.pending(&self.comments),
                after.pending(&self.comments),
            ),
        };
        self.format_comment_boundary(&before, writer)?;
        before
            .line_constraint()
            .write(writer, FlatSeparator::Space, |writer| match kind {
                CompoundTypeKind::Union => writer.line(),
                CompoundTypeKind::Intersection => writer.space(),
            });
        writer.text(kind.token());
        self.format_comment_boundary(&after, writer)?;
        after
            .line_constraint()
            .write(writer, FlatSeparator::Space, |writer| match kind {
                CompoundTypeKind::Union => writer.space(),
                CompoundTypeKind::Intersection => writer.line(),
            });
        Ok(())
    }

    pub(super) fn prepared_content_accepts_caller_head(
        &self,
        content: &PreparedTypeContent<'ast>,
    ) -> bool {
        match content {
            PreparedTypeContent::Type(node) => {
                node.source_owner.is_none()
                    && matches!(
                        node.data,
                        TsTypeData::TsParenthesizedType(_)
                            | TsTypeData::TsUnionType(_)
                            | TsTypeData::TsIntersectionType(_)
                            | TsTypeData::TsArrayType(_)
                            | TsTypeData::TsIndexedAccessType(_)
                            | TsTypeData::TsConditionalType(_)
                    )
            }
            PreparedTypeContent::Union(_)
            | PreparedTypeContent::Intersection(_)
            | PreparedTypeContent::Postfix(_)
            | PreparedTypeContent::Conditional(_) => true,
            PreparedTypeContent::Parentheses(parentheses) => parentheses.movable,
            PreparedTypeContent::Compound(single) => single.movable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::{check_each_claim, with_asserted_type};

    fn movable_head_comments(source: &str) -> usize {
        with_asserted_type(source, |formatter, node| {
            check_each_claim(formatter, |formatter| {
                let node = formatter.prepare_type(node, ContentMode::Formatted);
                formatter
                    .type_movable_head(node, TypeContext::Root)
                    .map_or(0, |head| head.comments.len())
            })
        })
    }

    #[test]
    fn compound_head_ownership() {
        assert_eq!(movable_head_comments("value as (/* note */ A) & B;"), 1);
        assert_eq!(movable_head_comments("value as (/* note */ A)[];"), 1);
        assert_eq!(
            movable_head_comments("value as (/* note */ A) extends B ? C : D;"),
            1
        );

        with_asserted_type("value as & /* note */ A & B;", |formatter, node| {
            assert!(check_each_claim(formatter, |formatter| {
                let node = formatter.prepare_type(node, ContentMode::Formatted);
                let TsTypeData::TsIntersectionType(intersection) = node.data else {
                    panic!("expected an intersection");
                };
                let plan = formatter
                    .prepare_intersection(node, intersection.types(formatter.ast))
                    .unwrap();
                formatter.intersection_movable_head(&plan).is_some()
            }));
        });
    }

    fn operands<'a>(
        f: &Formatter<'a, '_>,
        node: TsType,
    ) -> (PreparedTypeContent<'a>, [PreparedType; 2], Option<u32>) {
        let root = f.prepare_type(node, ContentMode::Formatted);
        match root.data {
            TsTypeData::TsUnionType(n) => {
                let u = f.prepare_union(root, n.types(f.ast)).unwrap();
                let pair = [u.links[0].left, u.last];
                let end = match &u.links[0].boundary {
                    TypeBoundaryLayout::Formatted { after, .. } => Some(after.source_end()),
                    TypeBoundaryLayout::Source(_) => None,
                };
                (PreparedTypeContent::Union(u), pair, end)
            }
            TsTypeData::TsIntersectionType(n) => {
                let i = f.prepare_intersection(root, n.types(f.ast)).unwrap();
                let (IntersectionMember::Type(left), IntersectionMember::Type(right)) =
                    (&i.links[0].left, &i.last)
                else {
                    unreachable!()
                };
                let pair = [*left, *right];
                let end = match &i.links[0].boundary {
                    IntersectionBoundary::Source { operator, .. } => Some(operator.prefix.end),
                    IntersectionBoundary::Formatted { after, .. }
                    | IntersectionBoundary::Bound { after, .. } => Some(after.source_end()),
                };
                (PreparedTypeContent::Intersection(i), pair, end)
            }
            _ => panic!("expected a compound type"),
        }
    }

    fn check(source: &str, owners: [Option<&str>; 2]) {
        with_asserted_type(source, |formatter, node| {
            let ast = formatter.ast;
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                let (before, _, expected_end) = operands(&f, node);
                f.comments.claim(&comments[..claimed]).unwrap();
                let (_, pair, end) = operands(&f, node);
                assert_eq!(end, expected_end);
                assert_eq!(
                    pair.map(|p| p.source_owner.map(|v| f.source(v.span(ast)))),
                    owners
                );
                let mut writer = Writer::new(f.allocator);
                let output = f
                    .format_prepared_type_content_body(
                        before,
                        TypeContext::Root,
                        TypeLayout::Root,
                        &mut writer,
                    )
                    .unwrap();
                f.format_expression_tail(output.pending, &mut writer)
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

    fn check_leading(source: &str, owner: Option<&str>, expected_type: &str) {
        with_asserted_type(source, |formatter, node| {
            let ast = formatter.ast;
            let root = formatter.prepare_type(node, ContentMode::Formatted);
            let members = match root.data {
                TsTypeData::TsUnionType(union) => union.types(ast),
                TsTypeData::TsIntersectionType(intersection) => intersection.types(ast),
                _ => panic!("expected a compound type"),
            };
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                let prepared = if members.len() == 1 {
                    PreparedTypeContent::Type(root)
                } else {
                    operands(&f, node).0
                };
                f.comments.claim(&comments[..claimed]).unwrap();
                let first = if members.len() == 1 {
                    f.prepare_single_compound(root).unwrap().current
                } else {
                    operands(&f, node).1[0]
                };
                assert_eq!(first.source_owner.map(|n| f.source(n.span(ast))), owner);
                let mut writer = Writer::new(f.allocator);
                let output = f
                    .format_prepared_type_content_body(
                        prepared,
                        TypeContext::Root,
                        TypeLayout::Root,
                        &mut writer,
                    )
                    .unwrap();
                f.format_expression_tail(output.pending, &mut writer)
                    .unwrap();
                assert!(f.comments.first().is_none());
                let mut printed = writer.finish().print(f.options.into());
                for (index, comment) in comments.iter().enumerate() {
                    let text = f.source(comment.span);
                    assert_eq!(printed.matches(text).count(), usize::from(index >= claimed));
                    printed = printed.replace(text, "");
                }
                assert_eq!(
                    printed.split_whitespace().collect::<Vec<_>>().join(" "),
                    expected_type
                );
            }
        });
    }

    #[test]
    fn compound_leading_operators() {
        check_leading(
            "value as | /* prettier-ignore */ N . T | B;",
            Some("N . T"),
            "| N . T | B",
        );

        check_leading(
            "value as & /* prettier-ignore */ N . T & B;",
            Some("N . T"),
            "& N . T & B",
        );

        check_leading(
            "value as | /* note | */ /* next */ N . T | B;",
            None,
            "N.T | B",
        );

        check_leading(
            "value as & /* note & */ /* next */ N . T & B;",
            None,
            "N.T & B",
        );

        check_leading(
            "value as | /* prettier-ignore */ N /* inner */ . T;",
            Some("N /* inner */ . T"),
            "| N . T",
        );

        check_leading("value as & /* note */ N . T;", None, "N.T");
    }

    #[test]
    fn compound_separators() {
        check("value as A /* prettier-ignore */ | B;", [Some("A"), None]);

        check(
            "value as A | /* prettier-ignore */ N /* nested */ . B;",
            [None, Some("N /* nested */ . B")],
        );

        check("value as A /* fake | */ | /* after */ B;", [None, None]);

        check(
            "value as A /* fake & */ /* prettier-ignore */ & B;",
            [Some("A"), None],
        );

        check(
            "value as A & /* prettier-ignore */ N . B;",
            [None, Some("N . B")],
        );

        check("value as A /* fake & */ & /* after */ B;", [None, None]);
    }
}
