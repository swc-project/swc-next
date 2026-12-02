//! Binding and assignment patterns with source-owned defaults and delimiters.
use super::Formatter;
use super::array_slots::{ArrayListLayout, ArraySlot, array_slots};
use super::comments::{
    CommentBinding, CommentRunLayout, ExpressionTail, NodeHead, SourceSeparatorTransition,
};
use super::diagnostics::{FlatSeparator, LineConstraint};
use super::expressions::arguments::{ArgumentLayout, DelimitedClose, FollowingItem, Separator};
use super::expressions::assignment::{AssignmentBoundary, InitializerSource, RhsLayout};
use super::expressions::objects::{PropertyKeyContext, PropertyKeyQuoting};
use super::expressions::targets::{PreparedTarget, SimpleTarget};
use super::expressions::{ExpressionContext, ExpressionOutput, ExpressionPosition};
use super::suppression::{ContentMode, SuppressionPosition};
use super::types::PreparedBindingAnnotation;
use super::types::generics::TypeArgumentOwner;
use crate::{FormatError, TrailingCommas, document::Writer};
use swc_next_ecma_ast::{
    ArrayPattern, Ast, BindingPattern, BindingPatternData, BindingProperty, Comment, CommentKind,
    Expr, ExprData, FormalParameterPattern, FormalParameterPatternData, GetSpan, ObjectPattern,
    Span, TsEnumMemberName, TsTypeAnnotation,
};

pub(super) struct PreparedAnnotatedBinding<'ast> {
    span: Span,
    layout: AnnotatedBindingLayout<'ast>,
}

pub(super) struct DefiniteMarker {
    pub(super) source: Option<Span>,
    pub(super) movable: bool,
}

enum AnnotatedBindingLayout<'ast> {
    Source,
    Formatted {
        pattern: BindingPattern,
        definite: Option<DefiniteMarker>,
        annotation: Option<PreparedBindingAnnotation<'ast>>,
    },
}

pub(super) enum DefaultOwner<'ast> {
    Whole,
    Bound {
        gap: Span,
        left_mode: ContentMode,
        right_mode: ContentMode,
    },
    Formatted {
        boundary: AssignmentBoundary<'ast>,
        rhs_layout: RhsLayout,
        // The boundary already owns this packet's Leading destination.
        head_comments: Option<&'ast [Comment]>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DefaultCommentPlacement {
    BindingHead,
    Initializer,
}

#[derive(Clone, Copy)]
pub(super) enum BindingInitializerOwner {
    Variable {
        annotation: Option<TsTypeAnnotation>,
    },
    Assignment,
}

#[derive(Clone, Copy)]
pub(super) enum BindingGroup {
    Auto,
    Expanded,
    Parent,
}

impl BindingGroup {
    pub(super) fn write<'ast, T>(
        self,
        writer: &mut Writer<'ast>,
        write: impl FnOnce(&mut Writer<'ast>) -> T,
    ) -> T {
        match self {
            Self::Auto => writer.group(false, write),
            Self::Expanded => writer.group(true, write),
            Self::Parent => write(writer),
        }
    }

    pub(super) fn with_initializer_group<'ast, T>(
        self,
        writer: &mut Writer<'ast>,
        write: impl FnOnce(&mut Writer<'ast>) -> T,
    ) -> T {
        match self {
            Self::Parent => writer.group(false, write),
            Self::Auto | Self::Expanded => write(writer),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum InitializerLeft {
    Binding {
        pattern: BindingPattern,
        group: BindingGroup,
    },
    Enum {
        name: TsEnumMemberName,
        computed: Option<Span>,
        quoting: PropertyKeyQuoting,
    },
}

pub(super) enum InitializerLayout<'ast> {
    Formatted {
        boundary: AssignmentBoundary<'ast>,
        rhs_layout: RhsLayout,
    },
    Bound {
        gap: Span,
        right_mode: ContentMode,
    },
}

pub(super) struct PreparedInitializer<'ast> {
    pub(super) left: InitializerLeft,
    pub(super) right: Expr,
    pub(super) layout: InitializerLayout<'ast>,
    pub(super) left_mode: ContentMode,
    pub(super) context: ExpressionContext<'ast>,
}
pub(super) struct InitializerGap<'ast> {
    pub(super) span: Span,
    pub(super) operator: Span,
    pub(super) comments: &'ast [Comment],
}

pub(super) struct DeclaratorInitializer {
    pub(super) operator: Span,
    pub(super) left_mode: ContentMode,
    pub(super) source: InitializerSource,
}

impl InitializerGap<'_> {
    fn after_target(mut self, target_end: u32) -> Self {
        if self.span.start != target_end {
            self.span.start = target_end;
            let consumed = self
                .comments
                .partition_point(|comment| comment.span.end <= target_end);
            self.comments = &self.comments[consumed..];
        }
        self
    }
}

enum DefaultLeft {
    Binding(BindingPattern),
    Simple(SimpleTarget),
    Target(PreparedTarget),
}
impl DefaultLeft {
    fn span(&self, ast: &Ast<'_>) -> Span {
        match self {
            Self::Binding(pattern) => pattern.span(ast),
            Self::Simple(target) => target.expression().span(ast),
            Self::Target(target) => target.span,
        }
    }
}
pub(super) struct PreparedBindingDefault<'ast> {
    left: DefaultLeft,
    right: Expr,
    span: Span,
    owner: DefaultOwner<'ast>,
}

impl PreparedBindingDefault<'_> {
    pub(super) fn is_verbatim(&self) -> bool {
        matches!(self.owner, DefaultOwner::Whole)
    }
}

struct ObjectBindingShape {
    group: BindingGroup,
    complex: bool,
    nonempty: bool,
}

impl ObjectBindingShape {
    fn left_group(&self) -> BindingGroup {
        match self.group {
            BindingGroup::Expanded => BindingGroup::Expanded,
            BindingGroup::Auto | BindingGroup::Parent => BindingGroup::Parent,
        }
    }
}

enum PreparedBindingValue {
    Pattern { node: BindingPattern, span: Span },
    Target(PreparedTarget),
}

impl PreparedBindingValue {
    fn span(&self) -> Span {
        match self {
            Self::Pattern { span, .. } => *span,
            Self::Target(target) => target.span,
        }
    }

    fn start(&self) -> u32 {
        self.span().start
    }
}

fn binding_separator(separator: Separator, constraint: LineConstraint, writer: &mut Writer<'_>) {
    if matches!(separator, Separator::EmptyLine) {
        writer.break_parent();
    }
    ArgumentLayout::Lines.separator(separator, constraint, writer);
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    /// Untyped declarators and enum members share the same two ignore targets before '='.
    pub(super) fn declarator_initializer(&self, span: Span) -> Option<DeclaratorInitializer> {
        let gap = self.initializer_gap(span)?;
        let mut left = ContentMode::Formatted;
        let mut source = InitializerSource::DECLARATOR;
        if self.has_suppression {
            let comments = gap.comments;
            let operator = gap.operator.start;
            let before =
                &comments[..comments.partition_point(|comment| comment.span.end <= operator)];
            for position in self.suppression_positions(before, operator) {
                match position {
                    SuppressionPosition::Inline => left = ContentMode::Verbatim,
                    SuppressionPosition::OwnLine | SuppressionPosition::EndOfLine => {
                        source.suppressed_before_equals = true;
                    }
                }
            }
        }
        Some(DeclaratorInitializer {
            operator: gap.operator,
            left_mode: left,
            source,
        })
    }

    pub(super) fn prepare_annotated_binding(
        &self,
        pattern: BindingPattern,
        span: Span,
        definite: Option<DefiniteMarker>,
        annotation: Option<TsTypeAnnotation>,
        type_argument_owner: TypeArgumentOwner,
        mode: ContentMode,
    ) -> Result<PreparedAnnotatedBinding<'ast>, FormatError> {
        if mode == ContentMode::Verbatim {
            return Ok(PreparedAnnotatedBinding {
                span,
                layout: AnnotatedBindingLayout::Source,
            });
        }
        let annotation = annotation
            .map(|annotation| {
                self.prepare_binding_annotation_content(
                    pattern.span(self.ast).end,
                    annotation,
                    type_argument_owner,
                )
            })
            .transpose()?;
        Ok(PreparedAnnotatedBinding {
            span,
            layout: AnnotatedBindingLayout::Formatted {
                pattern,
                definite,
                annotation,
            },
        })
    }

    pub(super) fn format_annotated_binding(
        &mut self,
        binding: PreparedAnnotatedBinding<'ast>,
        group: BindingGroup,
        continuation: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let (pattern, definite, annotation) = match binding.layout {
            AnnotatedBindingLayout::Source => {
                self.format_verbatim(binding.span, writer)?;
                return Ok(None);
            }
            AnnotatedBindingLayout::Formatted {
                pattern,
                definite,
                annotation,
            } => (pattern, definite, annotation),
        };
        let shared_annotation =
            annotation.is_some() && pattern.as_object_pattern(self.ast).is_some();
        let pattern_group = if shared_annotation {
            BindingGroup::Parent
        } else {
            group
        };
        let write = |writer: &mut Writer<'ast>| {
            let tail = self.format_binding_with_group(
                pattern,
                pattern_group,
                ContentMode::Formatted,
                writer,
            )?;
            self.format_expression_tail(tail, writer)?;
            if let Some(marker) = definite {
                if annotation.is_none() {
                    let pattern_end = pattern.span(self.ast).end;
                    let marker_start = marker.source.map_or(pattern_end, |span| span.start);
                    if marker.movable {
                        writer.text("!");
                        return Ok(Some(ExpressionTail {
                            source_end: pattern_end,
                            comments: self.comments.in_range(Span::new(pattern_end, marker_start)),
                        }));
                    }
                    self.format_source_token_gap(pattern_end, marker_start, false, writer)?;
                }
                writer.text("!");
            }
            match annotation {
                Some(annotation) => {
                    self.format_binding_annotation_content(annotation, continuation, writer)
                }
                None => Ok(None),
            }
        };
        if shared_annotation {
            group.write(writer, write)
        } else {
            write(writer)
        }
    }

    pub(super) fn format_parameter_binding(
        &mut self,
        pattern: FormalParameterPattern,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let pattern = self.parameter_binding(pattern);
        self.format_parameter_pattern(pattern, mode, writer)
    }

    pub(super) fn format_parameter_pattern(
        &mut self,
        pattern: BindingPattern,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_binding_with_group(pattern, BindingGroup::Auto, mode, writer)
    }

    pub(super) fn format_catch_binding(
        &mut self,
        pattern: BindingPattern,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_binding_with_group(pattern, BindingGroup::Auto, mode, writer)
    }

    pub(super) fn parameter_binding(&self, pattern: FormalParameterPattern) -> BindingPattern {
        match self.ast.formal_parameter_pattern_data(pattern) {
            FormalParameterPatternData::BindingIdentifier(node) => {
                BindingPattern::BindingIdentifier(node)
            }
            FormalParameterPatternData::ArrayPattern(node) => BindingPattern::ArrayPattern(node),
            FormalParameterPatternData::ObjectPattern(node) => BindingPattern::ObjectPattern(node),
        }
    }

    pub(super) fn empty_binding_has_line_comment(&self, pattern: BindingPattern) -> bool {
        let ast = self.ast;
        let empty = match ast.binding_pattern_data(pattern) {
            BindingPatternData::ObjectPattern(object) => {
                object.properties(ast).is_empty() && object.rest(ast).is_none()
            }
            BindingPatternData::ArrayPattern(array) => {
                array.elements(ast).is_empty() && array.rest(ast).is_none()
            }
            _ => false,
        };
        if !empty {
            return false;
        }
        let span = pattern.span(ast);
        let comments = ast.comments();
        let start = comments.partition_point(|comment| comment.span.start < span.start);
        comments[start..]
            .iter()
            .take_while(|comment| comment.span.end <= span.end)
            .any(|comment| comment.kind == CommentKind::Line)
    }

    pub(super) fn format_declaration_binding(
        &mut self,
        pattern: BindingPattern,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let group = if mode == ContentMode::Formatted {
            self.declaration_binding_group(pattern)
        } else {
            BindingGroup::Auto
        };
        self.format_binding_with_group(pattern, group, mode, writer)
    }

    pub(super) fn declaration_binding_group(&self, pattern: BindingPattern) -> BindingGroup {
        let Some(object) = pattern.as_object_pattern(self.ast) else {
            return BindingGroup::Auto;
        };
        let nested = object.properties(self.ast).iter().any(|id| {
            let property = self.ast.get_node_in_sub_range(id);
            matches!(
                self.ast.binding_pattern_data(property.value(self.ast)),
                BindingPatternData::ObjectPattern(_) | BindingPatternData::ArrayPattern(_)
            )
        });
        if nested {
            BindingGroup::Expanded
        } else {
            BindingGroup::Auto
        }
    }

    /// The initializer owns an unnested object's group when destructuring or an
    /// arrow initializer should break the left side before the operator gap.
    pub(super) fn binding_initializer_layout(
        &self,
        pattern: BindingPattern,
        owner: BindingInitializerOwner,
        data: ExprData,
        boundary: &AssignmentBoundary<'ast>,
        rhs_layout: RhsLayout,
    ) -> (BindingGroup, RhsLayout) {
        if let BindingInitializerOwner::Variable {
            annotation: Some(annotation),
        } = owner
            && self.binding_annotation_breaks_left(annotation)
            && boundary.mode == ContentMode::Formatted
            && !boundary.own_line
            && boundary.operator_line.is_empty()
            && boundary.trailing.is_empty()
            && !boundary
                .before
                .iter()
                .any(|comment| comment.kind == CommentKind::Line)
        {
            return (BindingGroup::Parent, RhsLayout::NeverBreakAfterOperator);
        }
        let ast = self.ast;
        let Some(object) = pattern.as_object_pattern(ast) else {
            return (BindingGroup::Auto, rhs_layout);
        };
        let shape = self.object_binding_shape(object);
        let group = shape.group;
        if boundary.own_line
            || !boundary.operator_line.is_empty()
            || !boundary.trailing.is_empty()
            || boundary
                .before
                .iter()
                .any(|comment| comment.kind == CommentKind::Line)
        {
            return (group, rhs_layout);
        }
        if boundary.mode == ContentMode::Verbatim {
            return if shape.complex {
                (shape.left_group(), RhsLayout::NeverBreakAfterOperator)
            } else {
                (group, rhs_layout)
            };
        }
        if let ExprData::AssignmentExpression(assignment) = data
            && matches!(
                self.expression_data(assignment.right(ast)),
                ExprData::AssignmentExpression(_)
            )
        {
            return (group, rhs_layout);
        }
        if let ExprData::CallExpression(call) = data
            && self.is_require_callee(call.callee(ast))
        {
            return (group, RhsLayout::NeverBreakAfterOperator);
        }
        let arrow_variable = matches!(owner, BindingInitializerOwner::Variable { .. })
            && shape.nonempty
            && matches!(data, ExprData::ArrowFunctionExpression(_));
        if shape.complex || arrow_variable {
            return (shape.left_group(), RhsLayout::NeverBreakAfterOperator);
        }
        (group, rhs_layout)
    }

    pub(super) fn bound_initializer_binding_group(&self, pattern: BindingPattern) -> BindingGroup {
        let Some(object) = pattern.as_object_pattern(self.ast) else {
            return BindingGroup::Auto;
        };
        let shape = self.object_binding_shape(object);
        if shape.complex {
            shape.left_group()
        } else {
            shape.group
        }
    }

    fn object_binding_shape(&self, object: ObjectPattern) -> ObjectBindingShape {
        let ast = self.ast;
        let properties = object.properties(ast);
        let entries = properties.len() + usize::from(object.rest(ast).is_some());
        let mut nested = false;
        let mut complex = false;
        for id in properties.iter() {
            let property = ast.get_node_in_sub_range(id);
            let value = ast.binding_pattern_data(property.value(ast));
            nested |= matches!(
                value,
                BindingPatternData::ObjectPattern(_) | BindingPatternData::ArrayPattern(_)
            );
            // Prettier treats an object with more than two entries and a renamed
            // or default property as complex; a rest entry counts in that total.
            complex |= entries > 2
                && (!property.shorthand(ast)
                    || matches!(value, BindingPatternData::AssignmentPattern(_)));
            if nested && complex {
                break;
            }
        }
        let group = if nested {
            BindingGroup::Expanded
        } else {
            BindingGroup::Auto
        };
        ObjectBindingShape {
            group,
            complex,
            nonempty: entries != 0,
        }
    }

    pub(super) fn format_binding_with_group(
        &mut self,
        pattern: BindingPattern,
        group: BindingGroup,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        if mode == ContentMode::Verbatim {
            self.format_remaining_verbatim(pattern.span(self.ast), writer)?;
            return Ok(None);
        }
        match self.ast.binding_pattern_data(pattern) {
            BindingPatternData::BindingIdentifier(identifier) => {
                writer.text(self.ast.get_utf8(identifier.name(self.ast)));
                Ok(None)
            }
            BindingPatternData::ArrayPattern(array) => {
                let _scope = self.recursion_scope(array)?;
                self.format_array_binding(array, writer).map(|()| None)
            }
            BindingPatternData::ObjectPattern(object) => {
                let _scope = self.recursion_scope(object)?;
                self.format_object_binding_with_group(object, group, writer)
                    .map(|()| None)
            }
            BindingPatternData::AssignmentPattern(default) => {
                let _scope = self.recursion_scope(default)?;
                let default = self.prepare_binding_default(
                    default.left(self.ast),
                    default.right(self.ast),
                    default.span(self.ast),
                )?;
                self.format_binding_default(default, writer)
            }
            BindingPatternData::BindingRestElement(rest) => {
                let _scope = self.recursion_scope(rest)?;
                writer.text("...");
                let argument = rest.argument(self.ast);
                let owner = rest.span(self.ast);
                let start = owner.start + 3;
                let value =
                    self.prepare_binding_value(argument, argument.span(self.ast), start, owner)?;
                let end = value.start();
                let leading = self.comments.between(Span::new(start, end))?;
                let mode = self.content_mode(leading);
                self.comments.claim(leading)?;
                self.format_comment_run(leading, CommentRunLayout::FlatLeading(end), writer)?;
                self.format_binding_value(value, mode, writer)
            }
            BindingPatternData::SimpleAssignmentTarget(target) => self
                .format_simple_assignment_target(
                    target,
                    ExpressionContext::at(ExpressionPosition::Nested),
                    writer,
                ),
        }
    }

    fn prepare_binding_value(
        &self,
        node: BindingPattern,
        span: Span,
        start: u32,
        owner: Span,
    ) -> Result<PreparedBindingValue, FormatError> {
        // The property or rest span still covers pairs stripped by cover
        // grammar conversion. The simple target span only covers the child.
        if span.end < owner.end
            && let BindingPatternData::SimpleAssignmentTarget(target) =
                self.ast.binding_pattern_data(node)
        {
            return self
                .prepare_delimited_pattern_target(
                    SimpleTarget::new(self.ast, target),
                    Span::new(start, span.start),
                    Span::new(span.end, owner.end),
                    owner,
                )
                .map(PreparedBindingValue::Target);
        }
        Ok(PreparedBindingValue::Pattern { node, span })
    }

    fn format_binding_value(
        &mut self,
        value: PreparedBindingValue,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        match value {
            PreparedBindingValue::Pattern { node, .. } => {
                self.format_declaration_binding(node, mode, writer)
            }
            PreparedBindingValue::Target(target) => self.format_prepared_target(
                &target,
                ExpressionContext::at(ExpressionPosition::Nested).with_content_mode(mode),
                writer,
            ),
        }
    }

    pub(super) fn prepare_binding_default(
        &self,
        left: BindingPattern,
        right: Expr,
        span: Span,
    ) -> Result<PreparedBindingDefault<'ast>, FormatError> {
        let prepared = match self.ast.binding_pattern_data(left) {
            BindingPatternData::SimpleAssignmentTarget(target) => {
                DefaultLeft::Simple(SimpleTarget::new(self.ast, target))
            }
            _ => DefaultLeft::Binding(left),
        };
        let simple = match prepared {
            DefaultLeft::Simple(simple)
                if simple.is_typescript()
                    || span.start < simple.expression().span(self.ast).start
                        && self.target_pair_preserves_anonymous_name(simple, right) =>
            {
                simple
            }
            left => {
                let owner = self.prepare_default_boundary(
                    left.span(self.ast),
                    right,
                    DefaultCommentPlacement::BindingHead,
                )?;
                return Ok(PreparedBindingDefault {
                    left,
                    right,
                    span,
                    owner,
                });
            }
        };
        let target_span = simple.expression().span(self.ast);
        let gap = self.default_gap(target_span.end, right)?;
        let (target, whole) = self.prepare_default_target(
            simple,
            Span::new(span.start, target_span.start),
            Span::new(target_span.end, gap.operator.start),
            span,
        )?;
        let owner = if whole {
            DefaultOwner::Whole
        } else {
            self.prepare_default_owner(
                target.span,
                right,
                gap.after_target(target.span.end),
                DefaultCommentPlacement::BindingHead,
            )?
        };
        Ok(PreparedBindingDefault {
            left: DefaultLeft::Target(target),
            right,
            span,
            owner,
        })
    }

    pub(super) fn prepare_default_boundary(
        &self,
        left: Span,
        right: Expr,
        placement: DefaultCommentPlacement,
    ) -> Result<DefaultOwner<'ast>, FormatError> {
        self.prepare_default_owner(left, right, self.default_gap(left.end, right)?, placement)
    }

    fn default_gap(&self, left_end: u32, right: Expr) -> Result<InitializerGap<'ast>, FormatError> {
        let span = Span::new(left_end, right.span(self.ast).start);
        self.initializer_gap(span)
            .ok_or_else(|| self.unsupported("binding default boundary", right))
    }

    pub(super) fn initializer_gap(&self, span: Span) -> Option<InitializerGap<'ast>> {
        let comments = self.source_comments_in_range(span);
        let operator = self.find_token(span, comments, "=")?;
        Some(InitializerGap {
            span,
            operator: Span::new(operator, operator + 1),
            comments,
        })
    }

    fn prepare_default_owner(
        &self,
        left: Span,
        right: Expr,
        gap: InitializerGap<'ast>,
        placement: DefaultCommentPlacement,
    ) -> Result<DefaultOwner<'ast>, FormatError> {
        let InitializerGap {
            span: gap,
            operator,
            comments,
        } = gap;
        let right_start = gap.end;
        let mut left_mode = ContentMode::Formatted;
        let mut right_mode = ContentMode::Formatted;
        let mut whole = false;
        if self.has_suppression {
            let split = comments.partition_point(|comment| comment.span.end <= operator.start);
            let (before, after) = comments.split_at(split);
            for position in self.suppression_positions(before, operator.start) {
                match position {
                    SuppressionPosition::OwnLine => whole = true,
                    SuppressionPosition::Inline | SuppressionPosition::EndOfLine => {
                        left_mode = ContentMode::Verbatim;
                    }
                }
            }
            for position in self.suppression_positions(after, right_start) {
                match position {
                    SuppressionPosition::OwnLine => whole = true,
                    SuppressionPosition::EndOfLine => left_mode = ContentMode::Verbatim,
                    SuppressionPosition::Inline => right_mode = ContentMode::Verbatim,
                }
            }
        }
        let owner = if whole {
            DefaultOwner::Whole
        } else if left_mode == ContentMode::Verbatim || right_mode == ContentMode::Verbatim {
            DefaultOwner::Bound {
                gap,
                left_mode,
                right_mode,
            }
        } else {
            let content = self.expression_content(right);
            let source_comments = self.ast.comments();
            let right_end = right.span(self.ast).end;
            let following =
                source_comments.partition_point(|comment| comment.span.start < right_end);
            let source_end = source_comments
                .get(following)
                .filter(|comment| {
                    // A list separator does not change the RHS's same-line tail owner.
                    let gap = self
                        .source(Span::new(right_end, comment.span.start))
                        .trim_matches(super::source::is_source_whitespace);
                    self.line_breaks(right_end, comment.span.start) == 0 && matches!(gap, "" | ",")
                })
                .map(|comment| comment.span.end);
            let rhs = self.assignment_rhs(right, &content);
            let initializer_context = ExpressionContext::binding_initializer();
            let mut boundary = self.prepare_initializer_boundary(
                left,
                &rhs,
                operator,
                InitializerSource::with_following_comment(source_end),
                initializer_context,
            )?;
            let first = source_comments.partition_point(|comment| comment.span.start < left.start);
            let source_clear_left = source_comments
                .get(first)
                .is_none_or(|comment| comment.span.start >= left.end);
            let head_comments = if placement == DefaultCommentPlacement::BindingHead
                && source_clear_left
                && boundary.before.is_empty()
                && boundary.operator_line.is_empty()
                && boundary.trailing.is_empty()
                && let comments @ [first, ..] =
                    self.source_comments_in_range(Span::new(left.end, boundary.binding_head_end()))
                && matches!(
                    self.expression_head_binding(comments, right),
                    CommentBinding::Unbound
                )
                && matches!(
                    self.comment_binding(comments, gap, None),
                    CommentBinding::Unbound
                )
                && boundary
                    .take_binding_head(comments, self.layout_position_starts_line(first.span.start))
            {
                Some(comments)
            } else {
                None
            };
            let rhs_layout = if boundary.rhs_requires_line() {
                RhsLayout::BreakAfterOperator
            } else {
                RhsLayout::NeverBreakAfterOperator
            };
            DefaultOwner::Formatted {
                boundary,
                rhs_layout,
                head_comments,
            }
        };
        Ok(owner)
    }

    pub(super) fn format_binding_default_head(
        &mut self,
        head: &NodeHead<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        writer.break_parent();
        let pending = self.comments.claim_pending(head.comments)?;
        self.format_comment_run(pending, head.layout, writer)
    }

    pub(super) fn format_binding_default(
        &mut self,
        default: PreparedBindingDefault<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let PreparedBindingDefault {
            left,
            right,
            span,
            owner,
        } = default;
        let (layout, left_mode, head) = match owner {
            DefaultOwner::Whole => {
                self.format_remaining_verbatim(span, writer)?;
                return Ok(None);
            }
            DefaultOwner::Bound {
                gap,
                left_mode,
                right_mode,
            } => (
                InitializerLayout::Bound { gap, right_mode },
                left_mode,
                None,
            ),
            DefaultOwner::Formatted {
                boundary,
                rhs_layout,
                head_comments,
            } => {
                let head = head_comments.map(|comments| NodeHead {
                    comments,
                    content_start: boundary.binding_head_end(),
                    layout: CommentRunLayout::Leading(boundary.binding_head_end()),
                    gap_end: None,
                });
                (
                    InitializerLayout::Formatted {
                        boundary,
                        rhs_layout,
                    },
                    ContentMode::Formatted,
                    head,
                )
            }
        };
        if let Some(head) = head {
            self.format_binding_default_head(&head, writer)?;
        }
        let context = ExpressionContext::binding_initializer();
        let context = match &layout {
            InitializerLayout::Formatted { rhs_layout, .. } => {
                context.with_operand_indent(rhs_layout.operand_indent())
            }
            InitializerLayout::Bound { .. } => context,
        };
        match left {
            DefaultLeft::Binding(left) => self.format_initializer(
                PreparedInitializer {
                    left: InitializerLeft::Binding {
                        pattern: left,
                        group: BindingGroup::Auto,
                    },
                    right,
                    layout,
                    left_mode,
                    context,
                },
                writer,
            ),
            DefaultLeft::Simple(left) => {
                let tail =
                    self.format_pattern_target(left, context.with_content_mode(left_mode), writer)?;
                self.format_expression_tail(tail, writer)?;
                self.format_initializer_right(
                    left.expression().span(self.ast).end,
                    right,
                    layout,
                    context,
                    writer,
                )
            }
            DefaultLeft::Target(left) => {
                let tail = self.format_prepared_target(
                    &left,
                    context.with_content_mode(left_mode),
                    writer,
                )?;
                self.format_expression_tail(tail, writer)?;
                self.format_initializer_right(left.span.end, right, layout, context, writer)
            }
        }
    }

    pub(super) fn format_initializer(
        &mut self,
        initializer: PreparedInitializer<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_initializer_with_raw_end(initializer, writer)
            .map(|output| output.pending)
    }

    pub(super) fn format_initializer_with_raw_end(
        &mut self,
        initializer: PreparedInitializer<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let PreparedInitializer {
            left,
            right,
            layout,
            left_mode,
            context,
        } = initializer;
        let group = match left {
            InitializerLeft::Binding { group, .. } => group,
            InitializerLeft::Enum { .. } => BindingGroup::Auto,
        };
        group.with_initializer_group(writer, |writer| {
            let left_end = match left {
                InitializerLeft::Enum {
                    name,
                    computed,
                    quoting,
                } => {
                    self.format_enum_member_key(name, computed, left_mode, quoting, writer)?;
                    computed.map_or(name.span(self.ast).end, |span| span.end)
                }
                InitializerLeft::Binding { pattern, group } => {
                    let tail = self.format_binding_with_group(pattern, group, left_mode, writer)?;
                    self.format_expression_tail(tail, writer)?;
                    pattern.span(self.ast).end
                }
            };
            self.format_initializer_right_with_raw_end(left_end, right, layout, context, writer)
        })
    }

    pub(super) fn format_initializer_right(
        &mut self,
        left_end: u32,
        right: Expr,
        layout: InitializerLayout<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_initializer_right_with_raw_end(left_end, right, layout, context, writer)
            .map(|output| output.pending)
    }

    pub(super) fn format_initializer_right_with_raw_end(
        &mut self,
        left_end: u32,
        right: Expr,
        layout: InitializerLayout<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        self.format_operator_right_with_raw_end(
            left_end,
            right,
            layout,
            context,
            FlatSeparator::Space,
            writer,
        )
    }

    pub(super) fn format_operator_right(
        &mut self,
        left_end: u32,
        right: Expr,
        layout: InitializerLayout<'ast>,
        context: ExpressionContext<'ast>,
        before_operator: FlatSeparator,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_operator_right_with_raw_end(
            left_end,
            right,
            layout,
            context,
            before_operator,
            writer,
        )
        .map(|output| output.pending)
    }

    fn format_operator_right_with_raw_end(
        &mut self,
        left_end: u32,
        right: Expr,
        layout: InitializerLayout<'ast>,
        context: ExpressionContext<'ast>,
        before_operator: FlatSeparator,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let (boundary, rhs_layout) = match layout {
            InitializerLayout::Bound { gap, right_mode } => {
                self.format_remaining_verbatim(gap, writer)?;
                let span = right.span(self.ast);
                return self.format_expression_with_leading_comments_and_raw_end(
                    right,
                    NodeHead {
                        comments: &[],
                        content_start: span.start,
                        layout: CommentRunLayout::Leading(span.start),
                        gap_end: None,
                    },
                    context.with_content_mode(right_mode),
                    None,
                    writer,
                );
            }
            InitializerLayout::Formatted {
                boundary,
                rhs_layout,
            } => (boundary, rhs_layout),
        };
        let mut boundary =
            boundary.with_operator_tail_destination(context.operator_tail_destination());
        boundary.retain_pending_comments(&self.comments);
        self.comments.claim(boundary.before)?;
        self.format_comment_run(
            boundary.before,
            CommentRunLayout::SourceAfter(left_end),
            writer,
        )?;
        boundary
            .before_operator
            .write(writer, before_operator, |writer| {
                if matches!(before_operator, FlatSeparator::Space) {
                    writer.space();
                }
            });
        writer.text(self.source(boundary.operator_span));
        self.comments.claim(boundary.operator_line)?;
        self.format_comment_run(
            boundary.operator_line,
            CommentRunLayout::SourceAfter(boundary.operator_span.end),
            writer,
        )?;
        let separator = |writer: &mut Writer<'ast>| {
            boundary
                .after_operator
                .write(writer, FlatSeparator::Space, |writer| {
                    if boundary.rhs_requires_line() {
                        writer.hard_line();
                    } else {
                        rhs_layout.write_separator(writer);
                    }
                });
        };
        let content = if boundary.mode == ContentMode::Formatted {
            Some(self.expression_content(right))
        } else {
            None
        };
        let mut context = boundary.with_head_gap(context.with_content_mode(boundary.mode));
        if let Some(content) = &content
            && context.is_formatted_conditional_rhs(content.data)
        {
            context = context.with_operand_indent(rhs_layout.operand_indent());
        }
        let write_right = |writer: &mut Writer<'ast>| {
            self.format_assignment_right_output(right, content, &boundary, context, writer)
        };
        if !boundary.trailing.is_empty() {
            let (right, mut tail) = writer.record_with_value(write_right)?;
            tail.operator_tail =
                self.format_operator_comment_tail(&boundary, rhs_layout, right, writer)?;
            return Ok(tail);
        }
        let tail = if matches!(rhs_layout, RhsLayout::NeverBreakAfterOperator) {
            writer.group(false, |writer| {
                rhs_layout.write_with_operator_constraint(
                    writer,
                    boundary.after_operator,
                    separator,
                    write_right,
                )
            })
        } else {
            rhs_layout.write_with_operator_constraint(
                writer,
                boundary.after_operator,
                separator,
                write_right,
            )
        }?;
        Ok(tail)
    }

    fn prepare_array_binding_slot(
        &self,
        slots: &mut std::iter::Peekable<impl Iterator<Item = ArraySlot<BindingPattern>>>,
        preceding_end: u32,
        closing: u32,
    ) -> Result<Option<ArraySlot<PreparedBindingValue>>, FormatError> {
        let Some(slot) = slots.next() else {
            return Ok(None);
        };
        let value = if let Some(node) = slot.value {
            let span = node.span(self.ast);
            let target = if let BindingPatternData::SimpleAssignmentTarget(target) =
                self.ast.binding_pattern_data(node)
            {
                let next_start = slots
                    .peek()
                    .and_then(|slot| slot.value)
                    .map_or(closing, |node| node.span(self.ast).start);
                self.prepare_array_pattern_target(
                    SimpleTarget::new(self.ast, target),
                    preceding_end,
                    next_start,
                )?
            } else {
                None
            };
            Some(target.map_or(
                PreparedBindingValue::Pattern { node, span },
                PreparedBindingValue::Target,
            ))
        } else {
            None
        };
        Ok(Some(ArraySlot {
            holes: slot.holes,
            value,
        }))
    }

    fn format_array_binding(
        &mut self,
        array: ArrayPattern,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let span = array.span(ast);
        let content = Span::new(span.start + 1, span.end - 1);
        let elements = array
            .elements(ast)
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .chain(
                array
                    .rest(ast)
                    .map(|rest| Some(BindingPattern::BindingRestElement(rest))),
            );
        let mut slots = array_slots(elements).peekable();
        if slots.peek().is_none() && self.source_content_mode(content) == ContentMode::Verbatim {
            return self.format_remaining_verbatim(span, writer);
        }
        let has_content = slots.peek().is_some() || !self.comments.in_range(content).is_empty();
        writer.group(false, |writer| {
            writer.text("[");
            let end = writer.indent(|writer| {
                if has_content {
                    self.opening_line_constraint(content).write(
                        writer,
                        FlatSeparator::Empty,
                        Writer::soft_line,
                    );
                }
                let ending = self.format_array_slots(
                    content,
                    ArrayListLayout::Binding,
                    |formatter, previous_end| {
                        formatter.prepare_array_binding_slot(&mut slots, previous_end, content.end)
                    },
                    PreparedBindingValue::span,
                    |formatter, slot, writer| {
                        let rest = matches!(
                            slot.value,
                            PreparedBindingValue::Pattern { node, .. }
                                if matches!(ast.binding_pattern_data(node), BindingPatternData::BindingRestElement(_))
                        );
                        let mut item = formatter.prepare_delimited_item(
                            slot.span,
                            slot.following,
                            slot.remaining,
                            !rest && formatter.options.trailing_commas != TrailingCommas::None,
                            slot.transition,
                            writer,
                        )?;
                        item.set_leading_mode(slot.mode);
                        let tail = formatter.format_binding_value(slot.value, item.mode, writer)?;
                        formatter.finish_delimited_item_with_closing(
                            item,
                            tail,
                            DelimitedClose::Source,
                            writer,
                        )
                    },
                    writer,
                )?;
                let end = ending.end;
                let dangling = self.comments.between(Span::new(end, content.end))?;
                self.comments.claim(dangling)?;
                if dangling
                    .iter()
                    .any(|comment| comment.kind == CommentKind::Line)
                {
                    writer.break_parent();
                }
                self.format_comment_run(dangling, CommentRunLayout::Lines, writer)?;
                Ok::<_, FormatError>(dangling.last().map_or(end, |comment| comment.span.end))
            })?;
            if has_content {
                self.line_constraint(end, content.end).write(
                    writer,
                    FlatSeparator::Empty,
                    Writer::soft_line,
                );
            }
            writer.text("]");
            Ok(())
        })
    }

    pub(super) fn format_object_binding_contents(
        &mut self,
        object: ObjectPattern,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_object_binding_with_group(object, BindingGroup::Parent, writer)
    }

    fn format_object_binding_with_group(
        &mut self,
        object: ObjectPattern,
        group: BindingGroup,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let span = object.span(ast);
        let content = Span::new(span.start + 1, span.end - 1);
        let quoting = self.property_key_quoting(|| {
            object.properties(ast).iter().any(|id| {
                let property = ast.get_node_in_sub_range(id);
                self.property_key_requires_quotes(
                    property.key(ast),
                    property.computed(ast),
                    PropertyKeyContext::Ordinary,
                )
            })
        });
        let mut properties = object
            .properties(ast)
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .peekable();
        let rest = object.rest(ast);
        if properties.peek().is_none()
            && rest.is_none()
            && self.source_content_mode(content) == ContentMode::Verbatim
        {
            return self.format_remaining_verbatim(span, writer);
        }
        let comments = self.comments.in_range(content);
        let write = |writer: &mut Writer<'ast>| {
            writer.text("{");
            let has_items = properties.peek().is_some() || rest.is_some();
            let has_comments = !comments.is_empty();
            let spaced = self.options.bracket_spacing
                && (has_items
                    || comments.iter().any(|&comment| {
                        !self.comment_semantics(comment).is_ordinary()
                            || self.comment_directive(comment).is_some()
                    }));
            let end = writer.indent(|writer| {
                if has_items || has_comments {
                    self.binding_brace_line(content, spaced, writer);
                }
                let mut end = content.start;
                let mut transition = None;
                let mut separator = Separator::Line;
                let mut has_previous = false;
                let mut following_mode = None;
                while let Some(property) = properties.next() {
                    if has_previous {
                        self.object_binding_separator(
                            separator,
                            end,
                            property.span(ast).start,
                            transition.as_ref(),
                            writer,
                        );
                    }
                    let following = properties
                        .peek()
                        .map(|next| next.span(ast))
                        .or_else(|| rest.map(|rest| rest.span(ast)))
                        .map_or(FollowingItem::End, FollowingItem::Node);
                    let mut item = self.prepare_delimited_item(
                        property.span(ast),
                        following,
                        Span::new(end, content.end),
                        self.options.trailing_commas != TrailingCommas::None,
                        transition,
                        writer,
                    )?;
                    if let Some(mode) = following_mode {
                        item.set_leading_mode(mode);
                    }
                    let tail = if item.mode == ContentMode::Verbatim {
                        self.format_verbatim(property.span(ast), writer)?;
                        None
                    } else {
                        self.format_binding_property(property, quoting, writer)?
                    };
                    let boundary = self.finish_delimited_item_with_closing(
                        item,
                        tail,
                        DelimitedClose::Source,
                        writer,
                    )?;
                    end = boundary.end;
                    separator = boundary.separator;
                    transition = boundary.transition;
                    following_mode = Some(boundary.following_mode);
                    has_previous = true;
                }
                if let Some(rest) = rest {
                    if has_previous {
                        self.object_binding_separator(
                            separator,
                            end,
                            rest.span(ast).start,
                            transition.as_ref(),
                            writer,
                        );
                    }
                    let mut item = self.prepare_delimited_item(
                        rest.span(ast),
                        FollowingItem::End,
                        Span::new(end, content.end),
                        false,
                        transition,
                        writer,
                    )?;
                    if let Some(mode) = following_mode {
                        item.set_leading_mode(mode);
                    }
                    let tail = self.format_declaration_binding(
                        BindingPattern::BindingRestElement(rest),
                        item.mode,
                        writer,
                    )?;
                    end = self.finish_delimited_item(item, tail, writer)?.end;
                }
                let dangling = self.comments.between(Span::new(end, content.end))?;
                self.comments.claim(dangling)?;
                if dangling
                    .iter()
                    .any(|comment| comment.kind == CommentKind::Line)
                {
                    writer.break_parent();
                }
                self.format_comment_run(dangling, CommentRunLayout::Lines, writer)?;
                Ok::<_, FormatError>(dangling.last().map_or(end, |comment| comment.span.end))
            })?;
            if has_items || has_comments {
                self.line_constraint(end, content.end).write(
                    writer,
                    if spaced {
                        FlatSeparator::Space
                    } else {
                        FlatSeparator::Empty
                    },
                    |writer| {
                        if spaced {
                            writer.line();
                        } else {
                            writer.soft_line();
                        }
                    },
                );
            }
            writer.text("}");
            Ok(())
        };
        group.write(writer, write)
    }

    fn object_binding_separator(
        &self,
        separator: Separator,
        start: u32,
        next_start: u32,
        transition: Option<&SourceSeparatorTransition>,
        writer: &mut Writer<'ast>,
    ) {
        // The following head prints its internal gaps; this separator stops at
        // its first unclaimed comment instead of measuring through the head.
        let head_start = self
            .comments
            .first()
            .filter(|comment| comment.span.end <= next_start)
            .map_or(next_start, |comment| comment.span.start);
        binding_separator(
            separator,
            self.source_separator_constraint(start, head_start, transition),
            writer,
        );
    }

    fn binding_brace_line(&self, content: Span, spaced: bool, writer: &mut Writer<'ast>) {
        self.opening_line_constraint(content).write(
            writer,
            if spaced {
                FlatSeparator::Space
            } else {
                FlatSeparator::Empty
            },
            |writer| {
                if spaced {
                    writer.line();
                } else {
                    writer.soft_line();
                }
            },
        );
    }

    fn format_binding_property(
        &mut self,
        property: BindingProperty,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let ast = self.ast;
        let value = property.value(ast);
        if property.shorthand(ast) {
            return self.format_declaration_binding(value, ContentMode::Formatted, writer);
        }
        let key = property.key(ast);
        let property_span = property.span(ast);
        let value_span = value.span(ast);
        let key_end = if property.computed(ast) {
            let gap = Span::new(key.span(ast).end, value_span.start);
            self.find_source_token(gap, "]")
                .map(|end| end + 1)
                .ok_or_else(|| self.unsupported("binding computed key boundary", property))?
        } else {
            key.span(ast).end
        };
        let gap = Span::new(key_end, value_span.start);
        let comments = self.source_comments_in_range(gap);
        let Some(colon) = self.find_token(gap, comments, ":") else {
            return Err(self.unsupported("binding property colon", property));
        };
        let (before, after) =
            comments.split_at(comments.partition_point(|comment| comment.span.end <= colon));
        let value = self.prepare_binding_value(value, value_span, colon + 1, property_span)?;
        let value_start = value.start();
        let after = if value_start < value_span.start {
            &after[..after.partition_point(|comment| comment.span.end <= value_start)]
        } else {
            after
        };
        let key_trailing = if self.has_suppression && property.computed(ast) {
            self.source_comments_in_range(Span::new(key.span(ast).end, colon))
        } else {
            before
        };
        let key_leading = (self.has_suppression && property.computed(ast))
            .then(|| Span::new(property_span.start + 1, key.span(ast).start));
        let suppression = self.property_suppression(
            key_leading,
            key_trailing,
            after,
            Span::new(colon, colon + 1),
            value_start,
        );
        if suppression.enclosing == ContentMode::Verbatim {
            self.format_remaining_verbatim(property_span, writer)?;
            return Ok(None);
        }
        let mode = suppression.value;
        let next = after
            .first()
            .map_or(value_start, |comment| comment.span.start);
        let value_prefix = if mode == ContentMode::Verbatim {
            self.source_line_constraint(colon + 1, next)
        } else {
            self.line_constraint(colon + 1, next)
        };
        let computed = property
            .computed(ast)
            .then_some(Span::new(property_span.start, key_end));
        writer.group(false, |writer| {
            let clean_width = writer.write_with_clean_text_width(|writer| {
                self.format_property_key(key, computed, suppression.key, quoting, writer)?;
                let pending = self.comments.pending_suffix(before);
                self.comments.claim(pending)?;
                self.format_comment_run(pending, CommentRunLayout::SourceAfter(key_end), writer)?;
                let end = before.last().map_or(key_end, |comment| comment.span.end);
                if before
                    .last()
                    .is_some_and(|comment| comment.kind == CommentKind::Line)
                {
                    writer.hard_line();
                } else {
                    self.line_constraint(end, colon)
                        .write(writer, FlatSeparator::Empty, |_| {});
                }
                Ok::<_, FormatError>(())
            })?;
            let overlap = usize::from(self.options.indent_width.value()) + 3;
            let layout = if clean_width.is_some_and(|width| width >= overlap)
                && after.is_empty()
                && suppression.key == ContentMode::Formatted
                && mode == ContentMode::Formatted
            {
                RhsLayout::Fluid
            } else {
                RhsLayout::NeverBreakAfterOperator
            };
            writer.text(":");
            layout.write(
                writer,
                |writer| {
                    value_prefix.write(writer, FlatSeparator::Space, |writer| {
                        if matches!(layout, RhsLayout::NeverBreakAfterOperator) {
                            writer.space();
                        } else {
                            writer.line();
                        }
                    });
                },
                |writer| {
                    let after = self.comments.pending_suffix(after);
                    self.comments.claim(after)?;
                    self.format_comment_run(
                        after,
                        CommentRunLayout::FlatLeading(value_start),
                        writer,
                    )?;
                    self.format_binding_value(value, mode, writer)
                },
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{DefaultCommentPlacement, DefaultOwner, Span};
    use crate::formatter::{
        assert_output_after_claims, with_first_expression, with_first_statement,
    };
    use swc_next_ecma_ast::{ExprData, FormalParameterItemData, GetSpan};

    #[test]
    fn binding_defaults() {
        assert_output_after_claims(
            "const [item = /* prettier-ignore */ N  .  value] = list;",
            "N  .  value",
        );
        assert_output_after_claims(
            "const [item\n/* prettier-ignore */\n= N  .  value] = list;",
            "N  .  value",
        );
    }

    #[test]
    fn binding_default_head() {
        with_first_expression(
            "(item =\n/* owner */\nvalue) => item;",
            |formatter, expression| {
                let ast = formatter.ast;
                let ExprData::ArrowFunctionExpression(arrow) = ast.expr_data(expression) else {
                    panic!("expected an arrow function");
                };
                let item = ast.get_node_in_sub_range(arrow.params(ast).items(ast).first().unwrap());
                let FormalParameterItemData::FormalParameter(parameter) =
                    ast.formal_parameter_item_data(item)
                else {
                    panic!("expected a formal parameter");
                };
                let check = |formatter: &super::Formatter<'_, '_>| {
                    let owner = formatter
                        .prepare_default_boundary(
                            parameter.pattern(ast).span(ast),
                            parameter.initializer(ast).unwrap(),
                            DefaultCommentPlacement::BindingHead,
                        )
                        .unwrap();
                    let DefaultOwner::Formatted { head_comments, .. } = owner else {
                        panic!("expected a formatted default");
                    };
                    assert_eq!(head_comments, Some(ast.comments()));
                };
                check(formatter);
                formatter.comments.claim(ast.comments()).unwrap();
                check(formatter);
            },
        );
    }

    #[test]
    fn binding_property_owners() {
        assert_output_after_claims(
            r"const { key /* : */ : /* prettier-ignore */ \u0061lias } = source;",
            r"\u0061lias",
        );
        assert_output_after_claims(
            "const { key: /* prettier-ignore */ { /* member */ a   : b } } = source;",
            "a   : b",
        );
        assert_output_after_claims(
            "const { [ Id  .  key /* inner */ ] /* prettier-ignore */ : text } = source;",
            "Id  .  key",
        );
    }

    #[test]
    fn empty_binding_patterns() {
        assert_output_after_claims(
            "const { /* note */ /* prettier-ignore */   } = source;",
            "   }",
        );
        assert_output_after_claims(
            "const [ /* note */ /* prettier-ignore */   ] = source;",
            "   ]",
        );
    }

    #[test]
    fn initializer_operators() {
        let source = "const item /* = */ = value;";
        with_first_statement(source, |formatter, _| {
            let gap = Span::new(
                "const item".len() as u32,
                source.find("value").unwrap() as u32,
            );
            let operator = source.rfind('=').unwrap() as u32;
            assert_eq!(
                formatter.initializer_gap(gap).unwrap().operator.start,
                operator
            );
            formatter.comments.claim(formatter.ast.comments()).unwrap();
            let equals = formatter.initializer_gap(gap).unwrap();
            assert_eq!(equals.operator.start, operator);
            assert_eq!(equals.comments.len(), 1);
        });

        let source = "enum E { Name /* = */ /* prettier-ignore */ = 1 }";
        with_first_statement(source, |formatter, _| {
            let gap = Span::new(
                source.find(" /*").unwrap() as u32,
                source.find('1').unwrap() as u32,
            );
            let operator = source.rfind('=').unwrap() as u32;
            for claimed in 0..=formatter.ast.comments().len() {
                if claimed > 0 {
                    formatter
                        .comments
                        .claim(&formatter.ast.comments()[claimed - 1..claimed])
                        .unwrap();
                }
                let initializer = formatter.declarator_initializer(gap).unwrap();
                assert_eq!(initializer.operator.start, operator);
                assert!(initializer.left_mode == super::ContentMode::Verbatim);
            }
        });
    }
}
