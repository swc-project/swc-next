//! Real generic list owners share the item/comma protocol and retain child bindings.

use swc_next_ecma_ast::{
    Ast, BindingIdentifier, ClassBody, Comment, CommentKind, FunctionBody, GetSpan,
    ObjectExpression, Span, SubRange, TemplateElement, TsLiteralData, TsMappedType, TsType,
    TsTypeData, TsTypeLiteral, TsTypeParameter, TsTypeParameterDeclaration,
    TsTypeParameterInstantiation, TsTypeReference, UnaryOperator, Visit, VisitWith,
};

use super::compound::PendingTypeHead;
use super::{
    Formatter, PreparedType, TypeAttachmentHead, TypeBoundary, TypeBoundaryTail,
    TypeBoundaryTarget, TypeContext, TypeLayout, TypeOutput,
};
use crate::formatter::comments::{
    CommentBinding, CommentBoundary, CommentGap, CommentOpening, CommentRoles, CommentRunLayout,
    ExpressionTail, PreparedBoundaryComments,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lists::{
    DelimitedClose, DelimitedSequence, FollowingItem, ItemBoundary, ListLayout, PreparedItem,
    TrailingCommaPolicy,
};
use crate::formatter::parameters::ParameterFrame;
use crate::formatter::source::{is_source_horizontal_whitespace, is_source_whitespace};
use crate::formatter::suppression::{ContentMode, DelimitedFollowing, SuppressionPosition};
use crate::{
    FormatError, TrailingCommas,
    document::{GroupId, GroupRequest, GroupScope, IndentScope, Writer},
};

pub(in crate::formatter) enum CallTypeArgumentLayout {
    Noncompact,
    Function,
    TypeBody,
}

#[derive(Clone, Copy)]
pub(in crate::formatter) enum TypeListKind {
    Arguments,
    Parameters { has_left_owner: bool },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::formatter) enum TypeArgumentOwner {
    Ordinary,
    TypeQuery,
    Heritage,
    ArrowVariableAnnotation,
}

#[derive(Clone, Copy)]
pub(in crate::formatter) enum TypeParameterContext {
    TypeDeclaration,
    Class,
    Callable,
    Infer,
}

#[derive(Clone, Copy)]
enum TypeList {
    Arguments(TsTypeParameterInstantiation, TypeArgumentOwner),
    Parameters {
        node: TsTypeParameterDeclaration,
        fixed: bool,
    },
    BareParameters(TsTypeParameterDeclaration),
}

impl TypeList {
    fn span(self, ast: &swc_next_ecma_ast::Ast<'_>) -> Span {
        match self {
            Self::Arguments(node, _) => node.span(ast),
            Self::Parameters { node, .. } | Self::BareParameters(node) => node.span(ast),
        }
    }
}

#[derive(Clone, Copy)]
enum GenericMember {
    Type(TsType),
    Parameter(TsTypeParameter, TypeParameterContext),
}

impl GenericMember {
    fn span(self, ast: &swc_next_ecma_ast::Ast<'_>) -> Span {
        match self {
            Self::Type(node) => node.span(ast),
            Self::Parameter(node, _) => node.span(ast),
        }
    }
}

enum PreparedGenericMember {
    Type(PreparedType),
    Parameter(TsTypeParameter, TypeParameterContext),
}

struct TypeReferenceFrame {
    content: Span,
    remaining: SubRange<TsType>,
    group: GroupScope,
    indent: IndentScope,
    boundary: Option<ItemBoundary>,
    pending: Option<PreparedItem>,
}

enum TypeListPrefixLayout<'ast> {
    Source(Span, &'ast [Comment]),
    Formatted(CommentBoundary<'ast>),
    TrailingName(CommentBoundary<'ast>),
}

pub(in crate::formatter) struct TypeListPrefix<'ast> {
    pub(in crate::formatter) left_mode: ContentMode,
    pub(in crate::formatter) right_mode: ContentMode,
    layout: TypeListPrefixLayout<'ast>,
}

impl TypeListPrefix<'_> {
    pub(in crate::formatter) fn has_trailing_name_comment(&self) -> bool {
        matches!(self.layout, TypeListPrefixLayout::TrailingName(_))
    }
}

struct ParameterBound<'ast> {
    node: PreparedType,
    boundary: TypeBoundary<'ast>,
    context: TypeContext,
}

struct ParameterBoundOpening {
    group: GroupId,
    layout: TypeLayout,
}

enum BoundContinuation<'ast> {
    End,
    Syntax,
    SyntaxWithTail(TypeBoundaryTail<'ast>),
}

impl<'ast> BoundContinuation<'ast> {
    fn from_following(continuation: bool) -> Self {
        if continuation {
            Self::Syntax
        } else {
            Self::End
        }
    }

    fn into_parts(self) -> (bool, Option<TypeBoundaryTail<'ast>>) {
        match self {
            Self::End => (false, None),
            Self::Syntax => (true, None),
            Self::SyntaxWithTail(tail) => (true, Some(tail)),
        }
    }
}

enum PreparedBoundContent<'ast> {
    Body {
        body: super::PreparedDelimitedType<'ast>,
        tail: Option<TypeBoundaryTail<'ast>>,
    },
    Head {
        recorded: super::RecordedTypeHead<'ast>,
        tail: Option<TypeBoundaryTail<'ast>>,
    },
}

#[derive(Clone, Copy)]
struct TypeParameterModifiers {
    r#const: bool,
    r#in: bool,
    out: bool,
}

impl TypeParameterModifiers {
    fn is_empty(self) -> bool {
        !self.r#const && !self.r#in && !self.out
    }
}

enum PreparedParameterPrefix<'ast> {
    Canonical {
        modifiers: TypeParameterModifiers,
        name_leading: Option<CommentBoundary<'ast>>,
    },
    Source(Span),
}

pub(super) struct PreparedParameter<'ast> {
    prefix: PreparedParameterPrefix<'ast>,
    name: BindingIdentifier,
    name_mode: ContentMode,
    constraint: Option<ParameterBound<'ast>>,
    default: Option<ParameterBound<'ast>>,
}

/// A complete head whose raw type owner survives both angle layouts.
#[derive(Clone, Copy)]
pub(in crate::formatter) struct TypeAnglePacket<'ast> {
    comments: &'ast [Comment],
    next_start: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TypeArgumentBreakBasis {
    Source,
    WidthSensitiveBody,
}

/// Source-preferred expansion and bodies whose width-driven expansion can
/// become a source preference on the next parse.
struct TypeArgumentBreak<'formatter, 'ast, 'source> {
    formatter: &'formatter Formatter<'ast, 'source>,
    basis: TypeArgumentBreakBasis,
    found: bool,
}

impl<'ast> Visit<'ast> for TypeArgumentBreak<'_, 'ast, '_> {
    fn ast(&self) -> &Ast<'ast> {
        self.formatter.ast
    }

    fn visit_ts_type(&mut self, node: TsType) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    fn visit_ts_type_literal(&mut self, node: TsTypeLiteral) {
        self.found |= match self.basis {
            TypeArgumentBreakBasis::Source => self.formatter.type_literal_requires_break(node),
            TypeArgumentBreakBasis::WidthSensitiveBody => !node.members(self.ast()).is_empty(),
        };
        if !self.found {
            node.visit_children_with(self);
        }
    }

    fn visit_ts_mapped_type(&mut self, node: TsMappedType) {
        self.found |= self.basis == TypeArgumentBreakBasis::WidthSensitiveBody
            || self.formatter.mapped_type_requires_break(node);
        if !self.found {
            node.visit_children_with(self);
        }
    }

    fn visit_object_expression(&mut self, node: ObjectExpression) {
        self.found |= match self.basis {
            TypeArgumentBreakBasis::Source => self.formatter.object_body_expands(node),
            TypeArgumentBreakBasis::WidthSensitiveBody => !node.properties(self.ast()).is_empty(),
        };
        if !self.found {
            node.visit_children_with(self);
        }
    }

    fn visit_function_body(&mut self, node: FunctionBody) {
        self.found |= self.basis == TypeArgumentBreakBasis::Source
            && self.formatter.function_body_requires_break(node);
    }

    fn visit_class_body(&mut self, node: ClassBody) {
        self.found |= self.basis == TypeArgumentBreakBasis::Source
            && self.formatter.class_body_first_member(node).is_some();
    }

    fn visit_template_element(&mut self, node: TemplateElement) {
        self.found |= self.basis == TypeArgumentBreakBasis::Source
            && self
                .formatter
                .template_element_raw(node)
                .contains(['\r', '\n']);
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter) fn prepare_type_list_prefix(
        &self,
        gap: Span,
        kind: TypeListKind,
    ) -> TypeListPrefix<'ast> {
        if gap.start == gap.end {
            return TypeListPrefix {
                left_mode: ContentMode::Formatted,
                right_mode: ContentMode::Formatted,
                layout: TypeListPrefixLayout::Formatted(CommentBoundary::adjacent(gap.start)),
            };
        }
        let comments = self.source_comments_in_range(gap);
        let mut left_mode = ContentMode::Formatted;
        let mut right_mode = ContentMode::Formatted;
        if self.has_suppression && self.content_mode(comments) == ContentMode::Verbatim {
            for (run, position) in self.suppressed_comment_runs(comments, gap.end) {
                for &comment in run {
                    if !self.has_suppression_in(comment.span) {
                        continue;
                    }
                    if matches!(
                        kind,
                        TypeListKind::Parameters {
                            has_left_owner: true
                        }
                    ) && matches!(position, SuppressionPosition::EndOfLine)
                        && comment.kind == CommentKind::Line
                    {
                        left_mode = ContentMode::Verbatim;
                    } else {
                        right_mode = ContentMode::Verbatim;
                    }
                }
            }
        }
        let layout = if left_mode == ContentMode::Verbatim || right_mode == ContentMode::Verbatim {
            TypeListPrefixLayout::Source(gap, comments)
        } else {
            TypeListPrefixLayout::Formatted(
                self.prepare_comment_boundary(comments, gap.start, gap.end),
            )
        };
        TypeListPrefix {
            left_mode,
            right_mode,
            layout,
        }
    }

    pub(in crate::formatter) fn prepare_declaration_type_list_prefix(
        &self,
        gap: Span,
        node: TsTypeParameterDeclaration,
        following_start: u32,
    ) -> TypeListPrefix<'ast> {
        let mut prefix = self.prepare_type_list_prefix(
            gap,
            TypeListKind::Parameters {
                has_left_owner: true,
            },
        );
        let TypeListPrefixLayout::Formatted(boundary) = &prefix.layout else {
            return prefix;
        };
        // A name's trailing Line can cross the angle suffix only while no
        // intervening comment can be overtaken before the heritage break.
        let [comment] = boundary.comments() else {
            return prefix;
        };
        if comment.kind != CommentKind::Line
            || self.line_breaks(gap.start, comment.span.start) != 0
            || self.diagnostic_range_is_sensitive(gap)
        {
            return prefix;
        }
        if self.comment_is_diagnostic_directive(*comment)
            || !self
                .source_comments_in_range(Span::new(node.span(self.ast).start, following_start))
                .is_empty()
        {
            return prefix;
        }
        if let TypeListPrefixLayout::Formatted(boundary) = prefix.layout {
            prefix.layout = TypeListPrefixLayout::TrailingName(boundary);
        }
        prefix
    }

    pub(in crate::formatter) fn format_declaration_type_parameters(
        &mut self,
        node: TsTypeParameterDeclaration,
        prefix: TypeListPrefix<'ast>,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let tail = match &prefix.layout {
            TypeListPrefixLayout::TrailingName(boundary) => {
                // Claim in source order, then attach the suffix to the completed
                // angle group so its internal breaks cannot flush this Line.
                let (tail, ()) = writer.record_with_value(|writer| {
                    self.format_comment_boundary(&boundary.pending(&self.comments), writer)
                })?;
                Some(tail)
            }
            _ => {
                self.format_type_list_prefix(&prefix, writer)?;
                None
            }
        };
        self.format_type_parameters(node, TypeParameterContext::Class, mode, writer)?;
        if let Some(tail) = tail {
            writer.write_fragment(tail);
        }
        Ok(())
    }

    pub(in crate::formatter) fn format_type_list_prefix(
        &mut self,
        prefix: &TypeListPrefix<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match &prefix.layout {
            TypeListPrefixLayout::Source(gap, comments) => {
                self.format_verbatim_with_comments(*gap, comments, writer)
            }
            TypeListPrefixLayout::Formatted(boundary) => self.format_type_comment_gap(
                &boundary.pending(&self.comments),
                FlatSeparator::Empty,
                writer,
            ),
            TypeListPrefixLayout::TrailingName(boundary) => {
                self.format_comment_boundary(&boundary.pending(&self.comments), writer)
            }
        }
    }

    pub(super) fn format_type_reference_body(
        &mut self,
        node: TsTypeReference,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.format_type_reference_with_owner_body(node, TypeArgumentOwner::Ordinary, writer)
    }

    pub(super) fn format_type_reference_with_owner(
        &mut self,
        node: TsTypeReference,
        owner: TypeArgumentOwner,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_type_reference_with_owner_completed(node, owner, writer, || None)
    }

    pub(super) fn format_type_reference_with_owner_body(
        &mut self,
        node: TsTypeReference,
        owner: TypeArgumentOwner,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.format_type_reference_with_owner_completed(node, owner, writer, TypeOutput::closed)
    }

    pub(super) fn format_type_reference_with_owner_completed<R>(
        &mut self,
        node: TsTypeReference,
        owner: TypeArgumentOwner,
        writer: &mut Writer<'ast>,
        finish: impl FnOnce() -> R,
    ) -> Result<R, FormatError> {
        let ast = self.ast;
        let name = node.type_name(ast);
        let arguments = node.type_arguments(ast);
        let _scope = if arguments.is_some() {
            self.recursion_scope(node)?
        } else {
            None
        };
        if owner == TypeArgumentOwner::Ordinary
            && let Some(arguments) = arguments
            && self.has_nested_type_arguments(arguments)
            && self.source_comments_overlapping(node.span(ast)).is_empty()
            && !self.diagnostic_range_is_sensitive(node.span(ast))
        {
            self.format_type_reference_tree(node, arguments, writer)?;
            return Ok(finish());
        }
        let arguments = arguments.map(|node| {
            let prefix = self.prepare_type_list_prefix(
                Span::new(name.span(ast).end, node.span(ast).start),
                TypeListKind::Arguments,
            );
            (node, prefix)
        });
        let mode = arguments
            .as_ref()
            .map_or(ContentMode::Formatted, |(_, prefix)| prefix.left_mode);
        self.format_type_name(name, mode, writer)?;
        if let Some((arguments, ref prefix)) = arguments {
            let mode = prefix.right_mode;
            self.format_type_list_prefix(prefix, writer)?;
            self.format_type_arguments_with_owner_body(arguments, mode, owner, writer)?;
        }
        Ok(finish())
    }

    fn has_nested_type_arguments(&self, arguments: TsTypeParameterInstantiation) -> bool {
        arguments.params(self.ast).iter().any(|argument| {
            let argument = self.ast.get_node_in_sub_range(argument);
            matches!(self.ast.ts_type_data(argument), TsTypeData::TsTypeReference(reference)
                if reference.type_arguments(self.ast).is_some())
        })
    }

    fn begin_type_reference_frame(
        &mut self,
        reference: TsTypeReference,
        arguments: TsTypeParameterInstantiation,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeReferenceFrame, FormatError> {
        let ast = self.ast;
        let name = reference.type_name(ast);
        let prefix = self.prepare_type_list_prefix(
            Span::new(name.span(ast).end, arguments.span(ast).start),
            TypeListKind::Arguments,
        );
        self.format_type_name(name, ContentMode::Formatted, writer)?;
        self.format_type_list_prefix(&prefix, writer)?;
        let group = writer.begin_group(GroupRequest::Auto, None);
        writer.text("<");
        let indent = writer.begin_indent();
        writer.soft_line();
        let span = arguments.span(ast);
        Ok(TypeReferenceFrame {
            content: Span::new(span.start + 1, span.end - 1),
            remaining: arguments.params(ast),
            group,
            indent,
            boundary: None,
            pending: None,
        })
    }

    /// Source-clear lists containing another generic reference cannot hug their
    /// only member. Resume their ordinary item/comma protocol on an explicit
    /// stack while writing group and indent scopes directly into the same Doc.
    fn format_type_reference_tree(
        &mut self,
        reference: TsTypeReference,
        arguments: TsTypeParameterInstantiation,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let mut frames = vec![self.begin_type_reference_frame(reference, arguments, writer)?];
        while let Some(frame) = frames.last_mut() {
            if let Some(item) = frame.pending.take() {
                frame.boundary = Some(self.finish_delimited_item_with_closing(
                    item,
                    None,
                    DelimitedClose::Source,
                    writer,
                )?);
            }
            if frame.remaining.is_empty() {
                let Some(frame) = frames.pop() else {
                    unreachable!("the current reference retains its continuation frame");
                };
                writer.end_indent(frame.indent);
                let (end, closing) = frame
                    .boundary
                    .map_or((frame.content.start, None), |boundary| {
                        (boundary.end, boundary.terminal_close)
                    });
                closing
                    .unwrap_or_else(|| {
                        DelimitedClose::Source.constraint(self, end, frame.content.end)
                    })
                    .write_breakable(writer, FlatSeparator::Empty);
                writer.text(">");
                writer.end_group(frame.group);
                continue;
            }
            let argument = ast.get_node_in_sub_range(frame.remaining.remove_first());
            let member_span = argument.span(ast);
            let (end, transition) = if let Some(boundary) = frame.boundary.take() {
                ListLayout::Lines.separator(
                    boundary.separator,
                    self.source_separator_constraint(
                        boundary.end,
                        member_span.start,
                        boundary.transition.as_ref(),
                    ),
                    writer,
                );
                (boundary.end, boundary.transition)
            } else {
                (frame.content.start, None)
            };
            let following = frame.remaining.first().map_or(FollowingItem::End, |next| {
                let next: TsType = ast.get_node_in_sub_range(next);
                FollowingItem::Node(next.span(ast))
            });
            let mut item = self.prepare_delimited_item(
                member_span,
                following,
                Span::new(end, frame.content.end),
                TrailingCommaPolicy::Forbidden,
                transition,
                writer,
            )?;
            item.set_canonical_separator_spacing();
            item.set_leading_mode(ContentMode::Formatted);
            let mut node = self.prepare_type(argument, ContentMode::Formatted);
            if item.mode == ContentMode::Verbatim {
                node.source_owner = Some(node.node);
            }
            if node.source_owner.is_none()
                && node.source_head.is_none()
                && let TsTypeData::TsTypeReference(reference) = node.data
                && let Some(arguments) = reference.type_arguments(ast)
                && self.has_nested_type_arguments(arguments)
            {
                frame.pending = Some(item);
                frames.push(self.begin_type_reference_frame(reference, arguments, writer)?);
                continue;
            }
            let pending = self.format_prepared_type_with_layout(
                node,
                TypeContext::Root,
                TypeLayout::CallerIndented,
                writer,
            )?;
            frame.boundary = Some(self.finish_delimited_item_with_closing(
                item,
                pending,
                DelimitedClose::Source,
                writer,
            )?);
        }
        Ok(())
    }

    pub(in crate::formatter) fn format_type_arguments(
        &mut self,
        node: TsTypeParameterInstantiation,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_type_arguments_with_owner(node, mode, TypeArgumentOwner::Ordinary, writer)
    }

    pub(in crate::formatter) fn format_type_arguments_with_owner(
        &mut self,
        node: TsTypeParameterInstantiation,
        mode: ContentMode,
        owner: TypeArgumentOwner,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_type_arguments_with_owner_body(node, mode, owner, writer)
    }

    pub(super) fn format_type_arguments_with_owner_body(
        &mut self,
        node: TsTypeParameterInstantiation,
        mode: ContentMode,
        owner: TypeArgumentOwner,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if mode == ContentMode::Verbatim {
            let span = node.span(self.ast);
            self.format_verbatim_with_comments(span, self.source_comments_in_range(span), writer)?;
            return Ok(());
        }
        let ast = self.ast;
        let members = node
            .params(ast)
            .iter()
            .map(|id| GenericMember::Type(ast.get_node_in_sub_range(id)));
        self.format_generic_list(
            TypeList::Arguments(node, owner),
            members,
            TrailingCommaPolicy::Forbidden,
            writer,
        )
    }

    pub(in crate::formatter) fn format_type_parameters(
        &mut self,
        node: TsTypeParameterDeclaration,
        context: TypeParameterContext,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_type_parameters_with_frame(
            node,
            context,
            mode,
            ParameterFrame::Ordinary,
            false,
            writer,
        )
    }

    pub(crate) fn format_type_parameter_fragment(
        &mut self,
        writer: &mut Writer<'ast>,
    ) -> Option<()> {
        let ast = self.ast;
        let node = ast.root_type_parameters();
        let members = node.params(ast).iter().map(|id| {
            GenericMember::Parameter(
                ast.get_node_in_sub_range(id),
                TypeParameterContext::Callable,
            )
        });
        self.format_generic_list(
            TypeList::BareParameters(node),
            members,
            TrailingCommaPolicy::Forbidden,
            writer,
        )
        .ok()?;
        self.comments.first().is_none().then_some(())
    }

    pub(in crate::formatter) fn format_type_parameters_with_frame(
        &mut self,
        node: TsTypeParameterDeclaration,
        context: TypeParameterContext,
        mode: ContentMode,
        frame: ParameterFrame,
        requires_comma: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if mode == ContentMode::Verbatim {
            let span = node.span(self.ast);
            return self.format_verbatim_with_comments(
                span,
                self.source_comments_in_range(span),
                writer,
            );
        }
        let ast = self.ast;
        let members = node
            .params(ast)
            .iter()
            .map(|id| GenericMember::Parameter(ast.get_node_in_sub_range(id), context));
        // A fixed signature keeps the angles and separators together. Each
        // constraint and default still owns its internal line breaks.
        let fixed = frame == ParameterFrame::Fixed && {
            let span = node.span(ast);
            !self.source_has_comment_in_range(span)
                && !self.diagnostic_range_is_sensitive(span)
                && !self.lint_line_intersects(span)
                && !self.coverage_lines.intersects(span)
        };
        let tail = if requires_comma {
            TrailingCommaPolicy::Required
        } else {
            TrailingCommaPolicy::optional(
                !fixed && self.options.trailing_commas != TrailingCommas::None,
            )
        };
        self.format_generic_list(TypeList::Parameters { node, fixed }, members, tail, writer)
    }

    fn simple_type_argument(&self, data: TsTypeData) -> bool {
        match data {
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
            | TsTypeData::TsThisType(_)
            | TsTypeData::TsTemplateLiteralType(_) => true,
            TsTypeData::TsTypeReference(reference) => reference.type_arguments(self.ast).is_none(),
            TsTypeData::TsLiteralType(literal) => {
                match self.ast.ts_literal_data(literal.literal(self.ast)) {
                    TsLiteralData::StringLiteral(_)
                    | TsLiteralData::NumericLiteral(_)
                    | TsLiteralData::BigIntLiteral(_)
                    | TsLiteralData::BooleanLiteral(_) => true,
                    TsLiteralData::TemplateLiteral(template) => {
                        template.expressions(self.ast).is_empty()
                    }
                    TsLiteralData::UnaryExpression(unary) => {
                        unary.operator(self.ast) == UnaryOperator::Negate
                            && matches!(
                                self.ast.expr_data(unary.argument(self.ast)),
                                swc_next_ecma_ast::ExprData::NumericLiteral(_)
                                    | swc_next_ecma_ast::ExprData::BigIntLiteral(_)
                            )
                    }
                }
            }
            _ => false,
        }
    }

    /// The type selector, rather than comment spelling, proves that changing
    /// this complete packet's physical runs cannot change the protected child.
    pub(in crate::formatter) fn prepare_type_angle_packet(
        &self,
        node: PreparedType,
        attachment: &TypeAttachmentHead,
        gap: Span,
        comments: &'ast [Comment],
    ) -> Option<TypeAnglePacket<'ast>> {
        let owner = node.source_owner?;
        if comments.is_empty()
            || self
                .diagnostic_range_is_sensitive(Span::new(gap.start, node.node.span(self.ast).end))
            || !self
                .comment_binding(comments, gap, Some(owner.span(self.ast)))
                .allows_relocation(Some(owner.span(self.ast)))
        {
            return None;
        }
        let retention = self.prepare_type_suppression_head(attachment, comments);
        let candidate = self.prepare_type(node.node, ContentMode::Formatted);
        for position in [
            SuppressionPosition::Inline,
            SuppressionPosition::EndOfLine,
            SuppressionPosition::OwnLine,
        ] {
            let mut moved = candidate;
            self.select_type_head_with_retention(&mut moved, attachment, retention, position);
            if moved.source_owner != node.source_owner || moved.source_head != node.source_head {
                return None;
            }
        }
        Some(TypeAnglePacket {
            comments,
            next_start: gap.end,
        })
    }

    pub(in crate::formatter) fn format_type_angle_packet(
        &mut self,
        packet: TypeAnglePacket<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let comments = self.comments.claim_pending(packet.comments)?;
        self.format_comment_run(
            comments,
            CommentRunLayout::GroupedLeading(packet.next_start),
            writer,
        )
    }

    /// The angle token owns its horizontal opening; the source packet keeps
    /// every gap that can select a different ignored type or physical line.
    pub(in crate::formatter) fn type_angle_source_head(
        &self,
        span: Span,
        comments: &[Comment],
    ) -> Span {
        let Some(first) = comments.first() else {
            return span;
        };
        if self
            .source(Span::new(span.start, first.span.start))
            .chars()
            .all(is_source_horizontal_whitespace)
        {
            Span::new(first.span.start, span.end)
        } else {
            span
        }
    }

    fn format_generic_list(
        &mut self,
        node: TypeList,
        members: impl DoubleEndedIterator<Item = GenericMember> + Clone,
        tail: TrailingCommaPolicy,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let delimited = !matches!(node, TypeList::BareParameters(_));
        let content = if delimited {
            Span::new(span.start + 1, span.end - 1)
        } else {
            span
        };
        let mut sequence = DelimitedSequence::new(self, content, || {
            let mut members = members.clone().rev();
            let last = members.next()?.span(ast);
            let head = members
                .next()
                .map_or(content.start, |member| member.span(ast).end);
            Some((last, head))
        });
        let type_query = matches!(node, TypeList::Arguments(_, TypeArgumentOwner::TypeQuery));
        let separate_angles =
            type_query || matches!(node, TypeList::Arguments(_, TypeArgumentOwner::Heritage));
        // Body preparation can claim and record the first comment before the
        // angle gap is written. It still separates the two tokens in the output.
        let opening_comments = if separate_angles {
            self.comments.in_range(content)
        } else {
            &[]
        };
        let mut members = members.peekable();
        let mut first_type = None;
        let mut first_angle_packet = None;
        let leading_source = if self.has_suppression {
            members.peek().and_then(|member| {
                let GenericMember::Type(first) = *member else {
                    return None;
                };
                let gap = Span::new(content.start, first.span(ast).start);
                let comments = self.source_comments_in_range(gap);
                if self.content_mode(comments) != ContentMode::Verbatim {
                    return None;
                }
                let mut node = self.prepare_type(first, ContentMode::Formatted);
                let attachment = self.type_attachment_head(node.node);
                self.resolve_type_head_comments(&mut node, &attachment, comments, gap.end);
                self.finalize_type_head(&mut node, &attachment, comments);
                first_type = Some(node);
                first_angle_packet =
                    self.prepare_type_angle_packet(node, &attachment, gap, comments);
                if first_angle_packet.is_some() {
                    return None;
                }
                // Compact and expanded openings must select the same ignored type.
                let opening = self.opening_line_constraint(content);
                let mut moved = node;
                let changes_own_line = if opening == LineConstraint::SameLine {
                    false
                } else {
                    moved.source_owner = None;
                    self.select_type_head_with_attachment(
                        &mut moved,
                        &attachment,
                        SuppressionPosition::OwnLine,
                    );
                    moved.source_owner != node.source_owner
                };
                // Source comment gaps containing a line force the list to expand.
                let can_inline = !matches!(opening, LineConstraint::NewLine(_))
                    && comments.iter().enumerate().all(|(index, comment)| {
                        let next = comments
                            .get(index + 1)
                            .map_or(gap.end, |comment| comment.span.start);
                        comment.kind != CommentKind::Line
                            && self.source_line_constraint(comment.span.start, next)
                                == LineConstraint::SameLine
                    });
                let changes_inline = if can_inline {
                    moved.source_owner = None;
                    self.select_type_head_with_attachment(
                        &mut moved,
                        &attachment,
                        SuppressionPosition::Inline,
                    );
                    moved.source_owner != node.source_owner
                } else {
                    false
                };
                (changes_own_line || changes_inline)
                    .then(|| (self.type_angle_source_head(gap, comments), comments))
            })
        } else {
            None
        };
        let first_source = if self.has_suppression
            && separate_angles
            && let TypeList::Arguments(arguments, _) = node
            && let Some(GenericMember::Type(first)) = members.peek().copied()
        {
            let span = first.span(ast);
            let (following, end) = arguments.params(ast).iter().nth(1).map_or(
                (DelimitedFollowing::End, content.end),
                |index| {
                    let next: TsType = ast.get_node_in_sub_range(index);
                    (DelimitedFollowing::Node, next.span(ast).start)
                },
            );
            self.delimited_suppression(span, end, following)
                .and_then(|suppression| suppression.preceding)
        } else {
            None
        };
        let mut first_body = None;
        let mut first_packet = None;
        let fixed = matches!(node, TypeList::Parameters { fixed: true, .. });
        let hug = if first_source.is_none()
            && matches!(node, TypeList::Arguments(arguments, _) if arguments.params(ast).len() == 1)
            && let Some(GenericMember::Type(first)) = members.peek().copied()
        {
            let prepared =
                first_type.get_or_insert_with(|| self.prepare_type(first, ContentMode::Formatted));
            let simple_owner = matches!(
                node,
                TypeList::Arguments(
                    _,
                    TypeArgumentOwner::Ordinary
                        | TypeArgumentOwner::TypeQuery
                        | TypeArgumentOwner::Heritage
                )
            );
            let simple = prepared.source_owner.is_none()
                && simple_owner
                && self.simple_type_argument(prepared.data);
            let candidate = prepared.source_owner.is_none()
                && match prepared.data {
                    TsTypeData::TsTypeLiteral(_)
                    | TsTypeData::TsMappedType(_)
                    | TsTypeData::TsParenthesizedType(_) => true,
                    TsTypeData::TsUnionType(_) => true,
                    TsTypeData::TsIntersectionType(intersection) => {
                        intersection.types(ast).len() == 1
                    }
                    _ => simple,
                };
            if candidate {
                let first_span = first.span(ast);
                let before = Span::new(content.start, first_span.start);
                let after = Span::new(first_span.end, content.end);
                let before_comments = self.source_comments_in_range(before);
                let after_comments = self.source_comments_in_range(after);
                let unbound_edges = [(before, before_comments), (after, after_comments)]
                    .into_iter()
                    .all(|(gap, comments)| {
                        matches!(
                            self.comment_binding(comments, gap, Some(first_span)),
                            CommentBinding::Unbound
                        ) && !comments
                            .iter()
                            .any(|comment| comment.kind == CommentKind::Line)
                    });
                // A bare object can share the angle lines that the source already
                // uses. The list's opening and closing constraints still apply.
                let inline_edges = unbound_edges
                    || matches!(prepared.data, TsTypeData::TsTypeLiteral(_))
                        && before_comments.is_empty()
                        && after_comments.is_empty()
                        && self.source_line_constraint(before.start, before.end)
                            == LineConstraint::SameLine
                        && self.source_line_constraint(after.start, after.end)
                            == LineConstraint::SameLine;
                if inline_edges
                    && after_comments
                        .last()
                        .is_none_or(|comment| !self.comment_run_ends_line(*comment, after.end))
                {
                    let leading_inline = before_comments
                        .last()
                        .is_none_or(|comment| !self.comment_run_ends_line(*comment, before.end));
                    if !type_query
                        && (simple
                            || matches!(
                                prepared.data,
                                TsTypeData::TsTypeLiteral(_) | TsTypeData::TsMappedType(_)
                            ))
                    {
                        leading_inline
                    } else {
                        let mut body = self.prepare_delimited_type(*prepared)?;
                        let comments = self
                            .comments
                            .in_range(Span::new(content.start, first_span.end));
                        let movable = match &body.content {
                            super::compound::PreparedTypeContent::Parentheses(parentheses) => {
                                parentheses.movable
                            }
                            super::compound::PreparedTypeContent::Compound(single) => {
                                single.movable()
                            }
                            _ => false,
                        };
                        let mut head_inline = leading_inline;
                        if movable {
                            // Claim the complete exterior and moved head in source order.
                            // The original member span still owns its delimiter protocol.
                            let (head, (item, normalized)) =
                                writer.record_with_value(|writer| {
                                    let item = self.prepare_delimited_item(
                                        first_span,
                                        FollowingItem::End,
                                        content,
                                        TrailingCommaPolicy::Forbidden,
                                        None,
                                        writer,
                                    )?;
                                    let normalized = match body.content {
                                        super::compound::PreparedTypeContent::Compound(single) => {
                                            self.format_single_compound_head(
                                                single,
                                                TypeContext::Root,
                                                writer,
                                            )?
                                        }
                                        content => self.format_prepared_type_content_head(
                                            content,
                                            &mut PendingTypeHead::new(&[], first_span.start, None),
                                            TypeContext::Root,
                                            writer,
                                        )?,
                                    };
                                    Ok::<_, FormatError>((item, normalized))
                                })?;
                            if let super::compound::PreparedTypeContent::Type(node) = &normalized {
                                let next_start = node.node.span(ast).start;
                                let count = comments
                                    .partition_point(|comment| comment.span.end <= next_start);
                                let leading = &comments[..count];
                                head_inline = !leading
                                    .iter()
                                    .any(|comment| comment.kind == CommentKind::Line)
                                    && leading.last().is_none_or(|comment| {
                                        !self.comment_run_ends_line(*comment, next_start)
                                    });
                            }
                            body.content = normalized;
                            first_packet = Some((item, head));
                        }
                        let simple = matches!(&body.content, super::compound::PreparedTypeContent::Type(node)
                        if node.source_owner.is_none()
                            && if node.node == prepared.node {
                                simple
                            } else {
                                simple_owner && self.simple_type_argument(node.data)
                            });
                        let hug = (body.is_object_type()
                            || simple
                            || simple_owner
                                && matches!(&body.content, super::compound::PreparedTypeContent::Union(union)
                                if union.hug_head_start().is_some_and(|start| {
                                    comments.first().is_none_or(|comment| comment.span.start >= start)
                                })))
                            && head_inline;
                        first_body = Some(body);
                        hug
                    }
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            fixed
        };
        if separate_angles
            && first_source.is_none()
            && first_body.is_none()
            && let Some(GenericMember::Type(first)) = members.peek().copied()
        {
            let prepared =
                first_type.get_or_insert_with(|| self.prepare_type(first, ContentMode::Formatted));
            first_body = Some(self.prepare_delimited_type(*prepared)?);
        }
        // These grammar positions require a standalone `<` token. Check the
        // source spelling for an ignored type and the emitted shape otherwise.
        let separate_opening = separate_angles
            && if let Some(span) = first_source {
                self.source(span).starts_with('<')
                    && opening_comments
                        .first()
                        .is_none_or(|comment| comment.span.start >= span.start)
            } else {
                first_body.as_ref().is_some_and(|body| {
                    matches!(&body.content, super::compound::PreparedTypeContent::Type(first)
                        if matches!(first.data, TsTypeData::TsFunctionType(function)
                            if function.type_parameters(ast).is_some())
                            && opening_comments.first().is_none_or(|comment| comment.span.start >= first.node.span(ast).start))
                })
            };
        let opening_separator = if separate_opening {
            FlatSeparator::Space
        } else {
            FlatSeparator::Empty
        };
        let layout = if hug {
            TypeLayout::Root
        } else {
            TypeLayout::CallerIndented
        };
        let mut format = |writer: &mut Writer<'ast>| {
            if delimited {
                writer.text("<");
            }
            let mut format_members = |writer: &mut Writer<'ast>| {
                if let Some((gap, comments)) = leading_source {
                    self.format_verbatim_with_comments(gap, comments, writer)?;
                    sequence.finish_opening(gap.end);
                } else {
                    self.opening_line_constraint(content).write(
                        writer,
                        opening_separator,
                        |writer| {
                            if separate_opening {
                                writer.line();
                            } else if !hug {
                                writer.soft_line();
                            }
                        },
                    );
                    if let Some(packet) = first_angle_packet {
                        self.format_type_angle_packet(packet, writer)?;
                        sequence.finish_opening(packet.next_start);
                    }
                }
                while let Some(member) = members.next() {
                    let member_span = member.span(ast);
                    let leading = sequence.verbatim_head(self, member_span.start);
                    let mut prepared = match member {
                        GenericMember::Type(node) => PreparedGenericMember::Type(
                            first_type
                                .take()
                                .unwrap_or_else(|| self.prepare_type(node, ContentMode::Formatted)),
                        ),
                        GenericMember::Parameter(node, context) => {
                            PreparedGenericMember::Parameter(node, context)
                        }
                    };
                    let preserve_source_line = if let Some(head) = &leading
                        && let PreparedGenericMember::Type(node) = &mut prepared
                        && node.source_owner.is_none()
                        && self.select_delimited_type_head(node, head)
                    {
                        Some(head)
                    } else {
                        None
                    };
                    if let Some(separator) = sequence.separator() {
                        if fixed {
                            writer.space();
                        } else {
                            let source_line = if let Some(head) = preserve_source_line {
                                separator.source_line_before_head(self, head)?
                            } else {
                                None
                            };
                            separator.write(self, member_span.start, source_line, writer)?;
                        }
                    }
                    let next = members.peek().map(|member| member.span(ast));
                    let selected_child = matches!(&prepared, PreparedGenericMember::Type(node) if node.source_owner.is_some_and(|owner| owner != node.node));
                    let mode = if leading.is_some() && !selected_child {
                        ContentMode::Verbatim
                    } else {
                        ContentMode::Formatted
                    };
                    let mut item = match first_packet.take() {
                        Some((mut item, head)) => {
                            writer.write_fragment(head);
                            item.set_trailing_comma(tail);
                            item.set_leading_mode(mode);
                            item
                        }
                        None => {
                            let (item, comments) =
                                sequence.prepare_item(self, member_span, next, tail, mode);
                            self.write_delimited_item_comments(&item, comments, writer)?;
                            item
                        }
                    };
                    item.set_canonical_separator_spacing();
                    let pending = match prepared {
                        PreparedGenericMember::Type(mut node) => {
                            if item.mode == ContentMode::Verbatim {
                                node.source_owner = Some(node.node);
                            }
                            let body = first_body.take();
                            if let Some(body) = body
                                && item.mode != ContentMode::Verbatim
                            {
                                self.format_prepared_delimited_type(
                                    body,
                                    TypeContext::Root,
                                    layout,
                                    writer,
                                )?
                            } else {
                                self.format_prepared_type_with_layout(
                                    node,
                                    TypeContext::Root,
                                    layout,
                                    writer,
                                )?
                            }
                        }
                        PreparedGenericMember::Parameter(node, context) => {
                            self.format_type_parameter(node, context, item.mode, writer)?
                        }
                    };
                    sequence.finish_item(self, item, pending, writer)?;
                }
                sequence.finish(self, None, writer)
            };
            let closing = if hug {
                format_members(writer)?
            } else {
                writer.indent(format_members)?
            };
            closing.write(writer, FlatSeparator::Empty, |writer| {
                if !hug {
                    writer.soft_line();
                }
            });
            if delimited {
                writer.text(">");
            }
            Ok(())
        };
        if hug {
            format(writer)?;
        } else {
            writer.group(false, format)?;
        }
        Ok(())
    }

    pub(super) fn prepare_type_parameter(
        &self,
        node: TsTypeParameter,
        context: TypeParameterContext,
    ) -> Result<PreparedParameter<'ast>, FormatError> {
        let ast = self.ast;
        let modifiers = TypeParameterModifiers {
            r#const: node.r#const(ast),
            r#in: node.r#in(ast),
            out: node.out(ast),
        };
        if matches!(context, TypeParameterContext::Infer)
            && (!modifiers.is_empty() || node.default(ast).is_some())
        {
            return Err(self.unsupported("infer type parameter modifiers or default", node));
        }
        let name = node.name(ast);
        let name_end = name.span(ast).end;
        let mut name_mode = ContentMode::Formatted;
        let mut constraint = node
            .constraint(ast)
            .map(|node| self.prepare_type(node, ContentMode::Formatted));
        // A default's preceding packet can select the complete constraint.
        // Resolve it before materializing the constraint's leading head.
        let default = node.default(ast).map(|type_node| {
            let mut type_node = self.prepare_type(type_node, ContentMode::Formatted);
            let left_end = constraint
                .as_ref()
                .map_or(name_end, |node| node.node.span(ast).end);
            let boundary = self.prepare_type_boundary(
                Span::new(left_end, type_node.node.span(ast).start),
                TypeBoundaryTarget::Default {
                    name: constraint.is_none().then_some(name),
                    node: &mut type_node,
                },
            );
            if boundary
                .as_ref()
                .is_ok_and(|boundary| boundary.left_mode == ContentMode::Verbatim)
            {
                if let Some(node) = &mut constraint {
                    node.source_owner = Some(node.node);
                } else {
                    name_mode = ContentMode::Verbatim;
                }
            }
            (type_node, boundary)
        });
        let constraint = constraint
            .map(|mut type_node| {
                let boundary = self.prepare_type_boundary(
                    Span::new(name_end, type_node.node.span(ast).start),
                    if matches!(context, TypeParameterContext::Infer) {
                        TypeBoundaryTarget::InferConstraint {
                            name,
                            node: &mut type_node,
                        }
                    } else {
                        TypeBoundaryTarget::Constraint {
                            name,
                            node: &mut type_node,
                        }
                    },
                )?;
                name_mode = boundary.left_mode;
                Ok::<_, FormatError>(ParameterBound {
                    node: type_node,
                    boundary,
                    context: if matches!(context, TypeParameterContext::Infer) {
                        TypeContext::InferConstraint
                    } else {
                        TypeContext::TypeConstraint
                    },
                })
            })
            .transpose()?;
        // Preserve the original constraint-before-default error priority.
        let default = default
            .map(|(node, boundary)| {
                boundary.map(|boundary| ParameterBound {
                    node,
                    boundary,
                    context: TypeContext::Root,
                })
            })
            .transpose()?;
        let prefix = self.prepare_parameter_prefix(node, name, modifiers, &mut name_mode);
        Ok(PreparedParameter {
            prefix,
            name,
            name_mode,
            constraint,
            default,
        })
    }

    fn prepare_parameter_prefix(
        &self,
        node: TsTypeParameter,
        name: BindingIdentifier,
        modifiers: TypeParameterModifiers,
        name_mode: &mut ContentMode,
    ) -> PreparedParameterPrefix<'ast> {
        if modifiers.is_empty() || self.ast.comments().is_empty() {
            return PreparedParameterPrefix::Canonical {
                modifiers,
                name_leading: None,
            };
        }
        let name_span = name.span(self.ast);
        let span = Span::new(node.span(self.ast).start, name_span.start);
        let comments = self.comments.in_range(span);
        if self.has_suppression && self.content_mode(comments) == ContentMode::Verbatim {
            *name_mode = ContentMode::Verbatim;
        }
        let binding = self.comment_binding(comments, span, Some(name_span));
        if !binding.allows_relocation(Some(name_span)) {
            return PreparedParameterPrefix::Source(span);
        }
        let name_leading = (!comments.is_empty())
            .then(|| self.prepare_comment_boundary(comments, span.start, span.end));
        PreparedParameterPrefix::Canonical {
            modifiers,
            name_leading,
        }
    }

    fn format_type_parameter(
        &mut self,
        node: TsTypeParameter,
        context: TypeParameterContext,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        if mode == ContentMode::Verbatim {
            self.format_remaining_verbatim(node.span(self.ast), writer)?;
            return Ok(None);
        }
        let parameter = self.prepare_type_parameter(node, context)?;
        self.format_prepared_type_parameter(parameter, false, writer)
    }

    pub(super) fn format_prepared_type_parameter(
        &mut self,
        parameter: PreparedParameter<'ast>,
        continuation: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_prepared_type_parameter_with(parameter, continuation, writer, |output| {
            output.pending
        })
    }

    pub(super) fn format_prepared_type_parameter_body(
        &mut self,
        parameter: PreparedParameter<'ast>,
        continuation: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.format_prepared_type_parameter_with(parameter, continuation, writer, |output| output)
    }

    fn format_prepared_type_parameter_with<R>(
        &mut self,
        parameter: PreparedParameter<'ast>,
        continuation: bool,
        writer: &mut Writer<'ast>,
        finish: impl FnOnce(TypeOutput<'ast>) -> R,
    ) -> Result<R, FormatError> {
        let ast = self.ast;
        writer.group(false, |writer| {
            self.format_parameter_prefix(parameter.prefix, writer)?;
            if parameter.name_mode == ContentMode::Verbatim {
                self.format_verbatim(parameter.name.span(ast), writer)?;
            } else {
                writer.text(ast.get_utf8(parameter.name.name(ast)));
            }
            let output = match (parameter.constraint, parameter.default) {
                (Some(constraint), Some(default)) => {
                    self.format_parameter_bounds(constraint, default, writer)
                }
                (Some(constraint), None) => self.format_parameter_bound(
                    constraint,
                    BoundContinuation::from_following(continuation),
                    writer,
                ),
                (None, Some(default)) => self.format_parameter_bound(
                    default,
                    BoundContinuation::from_following(continuation),
                    writer,
                ),
                (None, None) => Ok(TypeOutput::closed()),
            }?;
            Ok(finish(output))
        })
    }

    fn format_parameter_bounds(
        &mut self,
        constraint: ParameterBound<'ast>,
        default: ParameterBound<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let movable = constraint.node.source_owner.is_none()
            && matches!(
                &constraint.boundary.layout,
                super::TypeOperatorLayout::Formatted { .. }
            );
        match default {
            ParameterBound {
                node,
                boundary:
                    TypeBoundary {
                        role,
                        layout: super::TypeOperatorLayout::Formatted { before, after },
                        ..
                    },
                ..
            } if movable && !after.is_empty() => {
                let comments = self.prepare_bound_comments(&after, node.node.span(self.ast));
                let (following, before, after, comments) = match comments {
                    PreparedBoundaryComments::Trailing { run, after, .. } => {
                        // The trailing prefix and its remaining head have disjoint
                        // source windows. Finish the head's preparation here.
                        let comments =
                            self.prepare_bound_comments(&after, node.node.span(self.ast));
                        (
                            Some(TypeBoundaryTail {
                                role,
                                before,
                                trailing: run,
                            }),
                            None,
                            after,
                            comments,
                        )
                    }
                    comments => (None, Some(before), after, comments),
                };
                let constraint = self.format_parameter_bound(
                    constraint,
                    match following {
                        Some(tail) => BoundContinuation::SyntaxWithTail(tail),
                        None => BoundContinuation::Syntax,
                    },
                    writer,
                )?;
                self.format_expression_tail(constraint.pending, writer)?;
                if let Some(before) = before {
                    self.format_formatted_type_boundary_operator(role, &before, writer)?;
                }
                self.format_parameter_bound_after_operator(
                    node,
                    TypeContext::Root,
                    &after,
                    comments,
                    BoundContinuation::End,
                    writer,
                )
            }
            default => {
                let constraint =
                    self.format_parameter_bound(constraint, BoundContinuation::Syntax, writer)?;
                self.format_expression_tail(constraint.pending, writer)?;
                self.format_parameter_bound(default, BoundContinuation::End, writer)
            }
        }
    }

    fn format_parameter_bound(
        &mut self,
        bound: ParameterBound<'ast>,
        continuation: BoundContinuation<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let context = bound.context;
        let (role, before, after) = match bound.boundary {
            TypeBoundary {
                role,
                layout: super::TypeOperatorLayout::Preceding { packet, after },
                ..
            } => {
                self.format_preceding_type_packet(&packet, writer)?;
                (
                    role,
                    CommentBoundary::adjacent(packet.comments[0].span.end),
                    after,
                )
            }
            TypeBoundary {
                layout: super::TypeOperatorLayout::Source(source),
                ..
            } => {
                let after = self.prepare_type_rhs_boundary(source, bound.node);
                self.format_source_gap(source.prefix, writer)?;
                if let Some(after) = after {
                    let comments =
                        self.prepare_bound_comments(&after, bound.node.node.span(self.ast));
                    return self.format_parameter_bound_after_operator(
                        bound.node,
                        context,
                        &after,
                        comments,
                        continuation,
                        writer,
                    );
                }
                let output =
                    self.format_source_type_rhs(source.after, bound.node, context, writer)?;
                if let BoundContinuation::SyntaxWithTail(tail) = continuation {
                    self.format_expression_tail(output.pending, writer)?;
                    self.format_type_boundary_tail(tail, writer)?;
                    return Ok(TypeOutput::closed());
                }
                return Ok(output);
            }
            TypeBoundary {
                role,
                layout: super::TypeOperatorLayout::Suppressed { before, head },
                ..
            } => {
                self.format_formatted_type_boundary_operator(role, &before, writer)?;
                let gap = if head.own_line {
                    LineConstraint::NewLine(1)
                } else {
                    LineConstraint::Unconstrained
                };
                let opening =
                    self.format_parameter_bound_separator(None, CommentGap::Source(gap), writer)?;
                let output = writer.indent_if_break(opening.group, |writer| {
                    self.format_suppressed_type_content(
                        bound.node,
                        &head,
                        context,
                        opening.layout,
                        writer,
                    )
                })?;
                if let BoundContinuation::SyntaxWithTail(tail) = continuation {
                    self.format_expression_tail(output.pending, writer)?;
                    self.format_type_boundary_tail(tail, writer)?;
                    return Ok(TypeOutput::closed());
                }
                return Ok(output);
            }
            TypeBoundary {
                role,
                layout: super::TypeOperatorLayout::Formatted { before, after },
                ..
            } => (role, before, after),
        };
        let comments = if after.is_empty() {
            PreparedBoundaryComments::Preserved(after.gap())
        } else {
            self.prepare_bound_comments(&after, bound.node.node.span(self.ast))
        };
        self.format_formatted_type_boundary_operator(role, &before, writer)?;
        self.format_parameter_bound_after_operator(
            bound.node,
            context,
            &after,
            comments,
            continuation,
            writer,
        )
    }

    /// Resolve and emit the final bound head without transporting an ordinary RHS.
    fn format_parameter_bound_after_operator(
        &mut self,
        node: PreparedType,
        context: TypeContext,
        after: &CommentBoundary<'ast>,
        comments: PreparedBoundaryComments<'ast>,
        continuation: BoundContinuation<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let (continuation, tail) = continuation.into_parts();
        // A retained own-line block head can become separated from its bound
        // when the enclosing union breaks. Prepare that same flexible gap on
        // both passes before selecting the bound's indentation group.
        let comments = match comments {
            PreparedBoundaryComments::Preserved(_)
                if node.source_owner.is_none()
                    && node.source_head.is_none()
                    && after.comments().last().is_some_and(|last| {
                        last.kind == CommentKind::Block
                            && self.layout_line_starts_line(last.span.start)
                            && after.comments().iter().all(|&comment| {
                                let roles = self.comment_roles(comment);
                                CommentRoles::TYPE_CAST.contains(roles)
                                    && !self.comment_needs_jsdoc_enclosure(comment)
                            })
                            && self.line_constraint(last.span.end, node.node.span(self.ast).start)
                                == LineConstraint::Unconstrained
                    }) =>
            {
                PreparedBoundaryComments::Preserved(CommentGap::Source(
                    LineConstraint::Unconstrained,
                ))
            }
            comments => comments,
        };
        let (gap, content) = 'prepared: {
            if let Some(projection) = node.suppressed_projection()
                && let Some(head) = self.projected_suppressed_type(projection)
                && !head.comments.is_empty()
            {
                // Record the live source frontier before the separator can claim it.
                let recorded = self.record_type_head(
                    super::compound::PreparedTypeContent::Type(node),
                    PendingTypeHead::new(after.comments(), node.node.span(self.ast).start, None)
                        .with_opening(CommentOpening::Provided),
                    context,
                    writer,
                )?;
                break 'prepared (
                    CommentGap::Source(LineConstraint::NewLine(1)),
                    PreparedBoundContent::Head { recorded, tail },
                );
            }
            let (mut gap, record_head) = match comments {
                PreparedBoundaryComments::Head { .. }
                    if node.source_owner.is_none()
                        && !self.diagnostic_range_is_sensitive(Span::new(
                            after.source_end(),
                            node.node.span(self.ast).end,
                        )) =>
                {
                    // This complete, unbound head enters the actual RHS syntax.
                    // Its opening is paid by that prepared head, not by its old slot.
                    (CommentGap::Source(LineConstraint::Unconstrained), true)
                }
                PreparedBoundaryComments::Head { gap }
                | PreparedBoundaryComments::Preserved(gap)
                | PreparedBoundaryComments::Trailing { gap, .. } => (gap, false),
            };
            // An empty external packet can still expose a head through removable
            // frames. Discover that frontier before choosing the ordinary direct path.
            let leading = if !record_head && tail.is_none() {
                // A transferable head needs an unclaimed comment inside this type.
                let span = node.node.span(self.ast);
                let has_type_comments = !self.comments.in_range(span).is_empty();
                let leading = if has_type_comments {
                    self.type_movable_head(node, context)
                } else {
                    None
                };
                if leading.is_none() {
                    let opening =
                        self.format_parameter_bound_separator(Some(after), gap, writer)?;
                    return writer.indent_if_break(opening.group, |writer| {
                        // Writing the prefix can only consume comments.
                        if continuation && has_type_comments {
                            let layout = self.continuation_type_layout(span, opening.layout);
                            self.format_type_body_before_continuation(
                                span,
                                writer,
                                |formatter, writer| {
                                    formatter
                                        .format_prepared_type_body(node, context, layout, writer)
                                },
                            )
                        } else {
                            self.format_prepared_type_body(node, context, opening.layout, writer)
                        }
                    });
                }
                leading
            } else {
                None
            };
            if after.is_empty()
                && matches!(node.data, TsTypeData::TsParenthesizedType(_))
                && leading.is_some_and(|head| {
                    head.comments.first().is_some_and(|first| {
                        !self.layout_line_starts_line(first.span.start)
                            && self
                                .source(Span::new(node.node.span(self.ast).start, first.span.start))
                                .chars()
                                .all(|character| {
                                    character == '(' || is_source_whitespace(character)
                                })
                    }) && head
                        .comments
                        .iter()
                        .any(|comment| comment.kind == CommentKind::Line)
                })
            {
                gap = CommentGap::Source(LineConstraint::NewLine(1));
            }
            let body = self.prepare_operator_rhs_type(node, context)?;
            let (movable, leading) = match (&body.content, leading) {
                (super::compound::PreparedTypeContent::Type(_), Some(leading)) => {
                    (true, Some(leading))
                }
                _ => self.prepared_content_head(&body.content, context),
            };
            let content = if record_head || movable && after.is_empty() {
                let mut pending = PendingTypeHead::new(after.comments(), body.span.start, leading);
                if record_head {
                    // The operator and separator supply the relocated packet's opening.
                    // Its first comment therefore uses the emitted, not source, position.
                    pending = pending.with_emitted_prefix();
                }
                PreparedBoundContent::Head {
                    recorded: self.record_type_head(body.content, pending, context, writer)?,
                    tail,
                }
            } else {
                PreparedBoundContent::Body { body, tail }
            };
            (gap, content)
        };
        let after = match &content {
            PreparedBoundContent::Head { .. } => None,
            PreparedBoundContent::Body { .. } => Some(after),
        };
        let opening = self.format_parameter_bound_separator(after, gap, writer)?;
        let span = node.node.span(self.ast);
        let layout = self.continuation_type_layout(span, opening.layout);
        if continuation && layout == TypeLayout::ContinuationRoot {
            let (content, boundary_tail) = match content {
                PreparedBoundContent::Head { recorded, tail } => (
                    PreparedBoundContent::Head {
                        recorded,
                        tail: None,
                    },
                    tail,
                ),
                PreparedBoundContent::Body { body, tail } => {
                    (PreparedBoundContent::Body { body, tail: None }, tail)
                }
            };
            let output = writer.indent_if_break(opening.group, |writer| {
                self.format_type_body_before_continuation(span, writer, |formatter, writer| {
                    match content {
                        PreparedBoundContent::Head { recorded, .. } => formatter
                            .format_recorded_type_head_with_boundary_tail_body(
                                recorded, context, layout, None, writer,
                            ),
                        PreparedBoundContent::Body { body, .. } => formatter
                            .format_prepared_delimited_type_body(body, context, layout, writer),
                    }
                })
            })?;
            if let Some(tail) = boundary_tail {
                self.format_expression_tail(output.pending, writer)?;
                self.format_type_boundary_tail(tail, writer)?;
                return Ok(TypeOutput::closed());
            }
            return Ok(output);
        }
        writer.indent_if_break(opening.group, |writer| match content {
            PreparedBoundContent::Head { recorded, tail } => self
                .format_recorded_type_head_with_boundary_tail_body(
                    recorded,
                    context,
                    opening.layout,
                    tail,
                    writer,
                ),
            PreparedBoundContent::Body {
                body,
                tail: Some(tail),
            } => self.format_prepared_delimited_type_before_boundary_body(
                body,
                context,
                opening.layout,
                tail,
                writer,
            ),
            PreparedBoundContent::Body { body, tail: None } => {
                self.format_prepared_delimited_type_body(body, context, opening.layout, writer)
            }
        })
    }

    fn format_parameter_bound_separator(
        &mut self,
        after: Option<&CommentBoundary<'ast>>,
        gap: CommentGap,
        writer: &mut Writer<'ast>,
    ) -> Result<ParameterBoundOpening, FormatError> {
        if let Some(after) = after
            && !after.is_empty()
        {
            writer.indent(|writer| self.format_comment_boundary(after, writer))?;
        }
        let group = writer.named_group(false, |writer| {
            writer.indent(|writer| {
                gap.constraint()
                    .write_breakable(writer, FlatSeparator::Space)
            });
        });
        // A preceding boundary tail cannot remain queued across this RHS head.
        writer.line_suffix_boundary();
        Ok(ParameterBoundOpening {
            group,
            layout: if gap.requires_line() {
                TypeLayout::CallerIndented
            } else {
                TypeLayout::Root
            },
        })
    }

    fn format_parameter_prefix(
        &mut self,
        prefix: PreparedParameterPrefix<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let (modifiers, name_leading) = match prefix {
            PreparedParameterPrefix::Source(span) => return self.format_verbatim(span, writer),
            PreparedParameterPrefix::Canonical {
                modifiers,
                name_leading,
            } => (modifiers, name_leading),
        };
        if modifiers.r#const {
            writer.text("const");
            if modifiers.r#in || modifiers.out {
                writer.space();
            }
        }
        if modifiers.r#in {
            writer.text("in");
            if modifiers.out {
                writer.space();
            }
        }
        if modifiers.out {
            writer.text("out");
        }
        if let Some(boundary) = name_leading {
            self.format_type_comment_gap(&boundary, FlatSeparator::Space, writer)?;
        } else if !modifiers.is_empty() {
            writer.space();
        }
        Ok(())
    }

    pub(in crate::formatter) fn call_type_arguments_are_compact(
        &self,
        node: TsTypeParameterInstantiation,
    ) -> bool {
        self.single_call_type_argument(node).is_some_and(|first| {
            let data = self.ast.ts_type_data(first);
            // A function type owns its parameter and return type breaks.
            // Expanding either body does not change the surrounding call frame.
            matches!(data, TsTypeData::TsFunctionType(_))
                || !call_type_is_noncompact(data)
                    && !self.call_type_arguments_have_break(first, TypeArgumentBreakBasis::Source)
        })
    }

    pub(in crate::formatter) fn call_type_argument_layout(
        &self,
        node: TsTypeParameterInstantiation,
    ) -> Option<CallTypeArgumentLayout> {
        let first = self.single_call_type_argument(node)?;
        let data = self.ast.ts_type_data(first);
        if call_type_is_noncompact(data) {
            return None;
        }
        let projected = super::context::type_without_parentheses(data, self.ast);
        // Releasing a pair around a noncompact type keeps the type's own layout.
        if call_type_is_noncompact(projected) {
            return Some(CallTypeArgumentLayout::Noncompact);
        }
        let layout = if matches!(projected, TsTypeData::TsFunctionType(_)) {
            CallTypeArgumentLayout::Function
        } else {
            CallTypeArgumentLayout::TypeBody
        };
        self.call_type_arguments_have_break(first, TypeArgumentBreakBasis::WidthSensitiveBody)
            .then_some(layout)
    }

    fn single_call_type_argument(&self, node: TsTypeParameterInstantiation) -> Option<TsType> {
        let parameters = node.params(self.ast);
        if parameters.len() != 1 {
            return None;
        }
        Some(self.ast.get_node_in_sub_range(parameters.first()?))
    }

    fn call_type_arguments_have_break(&self, first: TsType, basis: TypeArgumentBreakBasis) -> bool {
        let mut breaks = TypeArgumentBreak {
            formatter: self,
            basis,
            found: false,
        };
        first.visit_with(&mut breaks);
        breaks.found
    }
}

fn call_type_is_noncompact(data: TsTypeData) -> bool {
    matches!(
        data,
        TsTypeData::TsUnionType(_)
            | TsTypeData::TsIntersectionType(_)
            | TsTypeData::TsTypeLiteral(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::{assert_output_after_claims, with_first_statement};

    fn check(source: &str, (kind, left, right): (TypeListKind, bool, bool)) {
        with_first_statement(source, |formatter, _| {
            let ast = formatter.ast;
            let gap = Span::new(
                (source.find("Box").unwrap() + 3) as u32,
                source.find('<').unwrap() as u32,
            );
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                let prefix = f.prepare_type_list_prefix(gap, kind);
                f.comments.claim(&comments[..claimed]).unwrap();
                let after = f.prepare_type_list_prefix(gap, kind);
                assert_eq!(after.left_mode == ContentMode::Verbatim, left);
                assert_eq!(after.right_mode == ContentMode::Verbatim, right);
                let mut writer = Writer::new(f.allocator);
                f.format_type_list_prefix(&prefix, &mut writer).unwrap();
                let output = writer.finish().print(f.options.into());
                for (i, comment) in comments.iter().enumerate() {
                    assert_eq!(
                        output.matches(f.source(comment.span)).count(),
                        usize::from(i >= claimed)
                    );
                }
            }
        });
    }

    #[test]
    fn type_list_prefixes() {
        let parameters = (
            TypeListKind::Parameters {
                has_left_owner: true,
            },
            true,
            false,
        );
        let arguments = TypeListKind::Arguments;
        let ignored = (arguments, false, true);
        let ordinary = (arguments, false, false);

        check("class Box // prettier-ignore\n<T>{}", parameters);

        check("type R=Box/**//* prettier-ignore */<T>;", ignored);

        check("type R=Box/* a *//* b */<T>;", ordinary);
    }

    #[test]
    fn generic_member_heads() {
        let inline = "type T = Box</* prettier-ignore */ NS  .  Value|Other  .  Type>;";
        assert_output_after_claims(inline, "NS  .  Value|Other  .  Type");

        let own_line = "type T = Box<\n/* prettier-ignore */\nNS  .  Value|Other  .  Type>;";
        assert_output_after_claims(own_line, "NS  .  Value | Other.Type");

        let parameter = "type Box</* n */ /* prettier-ignore */ T  extends  /* n */ A> = T;";
        assert_output_after_claims(parameter, "T  extends  ");

        let ordinary = "type Box</* prettier-ignore reason */ T  extends  NS.Value> = T;";
        assert_output_after_claims(ordinary, "T extends NS.Value");
    }
}
