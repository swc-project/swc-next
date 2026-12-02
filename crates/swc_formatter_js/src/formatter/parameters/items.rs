//! Formal, receiver, rest, and constructor parameter items.

mod property;

use swc_next_ecma_ast::{
    Ast, BindingPattern, Comment, Expr, ExprData, FormalParameter, FormalParameterPatternData,
    FormalParameterRest, GetSpan, Span, TsThisParameter, TsTypeAnnotation,
};

use super::{
    CallableParameter, Formatter, RuntimeParameter, RuntimeParameterEntry, SignatureParameterHug,
};
use crate::formatter::bindings::{
    BindingGroup, DefaultCommentPlacement, DefaultOwner, InitializerLayout,
};
use crate::formatter::comments::{CommentRunLayout, ExpressionTail, NodeHead};
use crate::formatter::decorators::{DecoratorLayout, DecoratorPrefix};
use crate::formatter::expressions::ExpressionContext;
use crate::formatter::suppression::ContentMode;
use crate::formatter::types::PreparedAnnotation;
use crate::{FormatError, document::Writer};

enum ParameterBinding<'ast> {
    Pattern {
        node: BindingPattern,
        group: BindingGroup,
    },
    Rest(RestParameterHead<'ast>),
    This(TsThisParameter),
    SignatureObject(BindingPattern),
}

struct PreparedParameterDefault<'ast> {
    left: Span,
    pattern: BindingPattern,
    right: Expr,
    left_mode: ContentMode,
    layout: InitializerLayout<'ast>,
    head: Option<NodeHead<'ast>>,
}

struct ParameterLeft<'ast> {
    binding: ParameterBinding<'ast>,
    optional: bool,
    annotation: Option<PreparedAnnotation<'ast>>,
    annotation_in_parameter_group: bool,
    end: u32,
}

// Defaults have formal patterns; rest and `this` bindings belong to other items.
enum PreparedDefaultParameterLeft<'ast> {
    Source(Span),
    Formatted {
        pattern: BindingPattern,
        optional: bool,
        annotation: Option<PreparedAnnotation<'ast>>,
        end: u32,
    },
}

impl PreparedDefaultParameterLeft<'_> {
    fn end(&self) -> u32 {
        match self {
            Self::Source(span) => span.end,
            Self::Formatted { end, .. } => *end,
        }
    }
}

#[derive(Clone, Copy)]
enum ParameterItemSource {
    Callable(CallableParameter),
    Property(swc_next_ecma_ast::TsParameterProperty),
}

impl ParameterItemSource {
    fn span(self, ast: &Ast<'_>) -> Span {
        match self {
            Self::Callable(node) => node.span(ast),
            Self::Property(node) => node.span(ast),
        }
    }
}

enum ParameterItemState<'ast> {
    Source(ParameterItemSource),
    Formatted(ParameterLeft<'ast>),
    Default {
        left: PreparedDefaultParameterLeft<'ast>,
        right: Expr,
        layout: InitializerLayout<'ast>,
        head: Option<&'ast NodeHead<'ast>>,
    },
}

pub(super) struct PreparedParameterItem<'ast>(ParameterItemState<'ast>);

impl PreparedParameterItem<'_> {
    fn is_source(&self) -> bool {
        matches!(self.0, ParameterItemState::Source(_))
    }

    pub(super) fn has_binding_head(&self) -> bool {
        matches!(self.0, ParameterItemState::Default { head: Some(_), .. })
    }

    pub(super) fn share_signature_group(mut self, hug: SignatureParameterHug) -> Self {
        if let ParameterItemState::Formatted(left) = &mut self.0 {
            if matches!(hug, SignatureParameterHug::Object)
                && let ParameterBinding::Pattern { node, .. } = left.binding
            {
                left.binding = ParameterBinding::SignatureObject(node);
            }
            left.annotation_in_parameter_group = true;
        }
        self
    }
}

#[derive(Clone, Copy)]
enum ParameterConsumer {
    CallableSignature,
    Runtime,
    ConstructorProperty(swc_next_ecma_ast::TsParameterProperty),
}

impl ParameterConsumer {
    fn source(self, node: CallableParameter) -> ParameterItemSource {
        match self {
            Self::ConstructorProperty(property) => ParameterItemSource::Property(property),
            Self::CallableSignature | Self::Runtime => ParameterItemSource::Callable(node),
        }
    }
}

/// The argument owns comments after the ellipsis, separately from its annotation.
struct RestParameterHead<'ast> {
    argument: BindingPattern,
    comments: &'ast [Comment],
    mode: ContentMode,
}

impl RestParameterHead<'_> {
    fn argument_end(&self, ast: &Ast<'_>) -> u32 {
        self.argument.span(ast).end
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn prepare_callable_parameter(
        &self,
        node: CallableParameter,
        mode: ContentMode,
        hug: Option<SignatureParameterHug>,
    ) -> Result<PreparedParameterItem<'ast>, FormatError> {
        if mode == ContentMode::Verbatim {
            return Ok(PreparedParameterItem(ParameterItemState::Source(
                ParameterItemSource::Callable(node),
            )));
        }
        let ast = self.ast;
        let (annotation, optional) = match node {
            CallableParameter::This(this) => (this.type_annotation(ast), false),
            CallableParameter::Formal(parameter) => {
                (parameter.type_annotation(ast), parameter.optional(ast))
            }
            CallableParameter::Rest(rest) => (rest.type_annotation(ast), false),
        };
        let mut prepared = self.prepare_parameter_item(
            node,
            annotation,
            optional,
            ParameterConsumer::CallableSignature,
        )?;
        if let Some(hug) = hug {
            return Ok(prepared.share_signature_group(hug));
        }
        if let ParameterItemState::Formatted(left) = &mut prepared.0
            && let ParameterBinding::Pattern { node, group } = &mut left.binding
        {
            *group = self.nested_binding_group(*node);
        }
        Ok(prepared)
    }

    fn prepare_parameter_item(
        &self,
        node: CallableParameter,
        annotation: Option<TsTypeAnnotation>,
        optional: bool,
        consumer: ParameterConsumer,
    ) -> Result<PreparedParameterItem<'ast>, FormatError> {
        let ast = self.ast;
        let (binding, annotation, end, initializer) = match node {
            CallableParameter::This(this) => (
                ParameterBinding::This(this),
                annotation,
                this.span(ast).start + 4,
                None,
            ),
            CallableParameter::Formal(parameter) => {
                let pattern = BindingPattern::from(parameter.pattern(ast));
                let initializer = if let Some(right) = parameter.initializer(ast) {
                    let left_end = if let Some(annotation) = annotation {
                        annotation.span(ast).end
                    } else if optional {
                        let gap = Span::new(pattern.span(ast).end, right.span(ast).start);
                        self.find_source_token(gap, "?").ok_or_else(|| {
                            self.unsupported("optional callable default", parameter)
                        })? + 1
                    } else {
                        pattern.span(ast).end
                    };
                    let left = Span::new(pattern.span(ast).start, left_end);
                    let placement = if matches!(consumer, ParameterConsumer::ConstructorProperty(_))
                    {
                        DefaultCommentPlacement::Initializer
                    } else {
                        DefaultCommentPlacement::BindingHead
                    };
                    let owner = self.prepare_default_boundary(left, right, placement)?;
                    let (left_mode, layout, head) = match owner {
                        DefaultOwner::Whole => {
                            return Ok(PreparedParameterItem(ParameterItemState::Source(
                                consumer.source(node),
                            )));
                        }
                        DefaultOwner::Bound {
                            gap,
                            left_mode,
                            right_mode,
                        } => (
                            left_mode,
                            InitializerLayout::Bound { gap, right_mode },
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
                                ContentMode::Formatted,
                                InitializerLayout::Formatted {
                                    boundary,
                                    rhs_layout,
                                },
                                head,
                            )
                        }
                    };
                    Some(PreparedParameterDefault {
                        left,
                        pattern,
                        right,
                        left_mode,
                        layout,
                        head,
                    })
                } else {
                    None
                };
                if !parameter.decorators(ast).is_empty() {
                    match consumer {
                        ParameterConsumer::CallableSignature => {
                            return Err(self.unsupported("callable parameter decorator", parameter));
                        }
                        ParameterConsumer::ConstructorProperty(_) => {
                            return Err(self
                                .unsupported("nested constructor parameter decorator", parameter));
                        }
                        ParameterConsumer::Runtime => {}
                    }
                }
                (
                    ParameterBinding::Pattern {
                        node: pattern,
                        group: BindingGroup::Auto,
                    },
                    annotation,
                    pattern.span(ast).end,
                    initializer,
                )
            }
            CallableParameter::Rest(rest) => {
                if !rest.decorators(ast).is_empty()
                    && matches!(consumer, ParameterConsumer::CallableSignature)
                {
                    return Err(self.unsupported("callable type rest decorator", rest));
                }
                let head = self.prepare_rest_parameter_head(rest);
                let end = head.argument_end(ast);
                (ParameterBinding::Rest(head), annotation, end, None)
            }
        };
        if initializer.is_none()
            && annotation.is_none()
            && self.has_suppression
            && self.source_content_mode(Span::new(end, node.span(ast).end)) == ContentMode::Verbatim
        {
            return Ok(PreparedParameterItem(ParameterItemState::Source(
                consumer.source(node),
            )));
        }
        let annotation = if initializer
            .as_ref()
            .is_some_and(|initializer| initializer.left_mode == ContentMode::Verbatim)
        {
            None
        } else {
            annotation
                .map(|annotation| {
                    self.prepare_annotation_content_mode(end, annotation, ContentMode::Formatted)
                })
                .transpose()?
        };
        let end = initializer
            .as_ref()
            .map_or(node.span(ast).end, |initializer| initializer.left.end);
        let parameter = match initializer {
            Some(initializer) => ParameterItemState::Default {
                left: if initializer.left_mode == ContentMode::Verbatim {
                    PreparedDefaultParameterLeft::Source(initializer.left)
                } else {
                    PreparedDefaultParameterLeft::Formatted {
                        pattern: initializer.pattern,
                        optional,
                        annotation,
                        end,
                    }
                },
                right: initializer.right,
                layout: initializer.layout,
                head: initializer.head.map(|head| &*self.allocator.alloc(head)),
            },
            None => ParameterItemState::Formatted(ParameterLeft {
                binding,
                optional,
                annotation,
                annotation_in_parameter_group: false,
                end,
            }),
        };
        Ok(PreparedParameterItem(parameter))
    }

    pub(super) fn format_prepared_parameter_item(
        &mut self,
        parameter: PreparedParameterItem<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        match parameter.0 {
            ParameterItemState::Source(node) => {
                let span = node.span(self.ast);
                self.format_verbatim_with_comments(
                    span,
                    self.source_comments_in_range(span),
                    writer,
                )?;
                Ok(None)
            }
            ParameterItemState::Formatted(left) => self.format_parameter_left(left, writer),
            ParameterItemState::Default {
                left,
                right,
                layout,
                head,
            } => {
                if let Some(head) = head {
                    self.format_binding_default_head(head, writer)?;
                }
                let end = left.end();
                let tail = match left {
                    PreparedDefaultParameterLeft::Source(span) => {
                        self.format_verbatim(span, writer)?;
                        None
                    }
                    PreparedDefaultParameterLeft::Formatted {
                        pattern,
                        optional,
                        annotation,
                        end,
                    } => self.format_parameter_left(
                        ParameterLeft {
                            binding: ParameterBinding::Pattern {
                                node: pattern,
                                group: BindingGroup::Auto,
                            },
                            optional,
                            annotation,
                            annotation_in_parameter_group: false,
                            end,
                        },
                        writer,
                    )?,
                };
                self.format_expression_tail(tail, writer)?;
                self.format_initializer_right(
                    end,
                    right,
                    layout,
                    ExpressionContext::binding_initializer(),
                    writer,
                )
            }
        }
    }

    fn format_parameter_left(
        &mut self,
        left: ParameterLeft<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let annotation_group = match left.binding {
            ParameterBinding::Pattern { node, group }
                if left.annotation.is_some() && node.as_object_pattern(self.ast).is_some() =>
            {
                Some(group)
            }
            _ => None,
        };
        let write = |writer: &mut Writer<'ast>| {
            let end = match left.binding {
                ParameterBinding::This(this) => {
                    writer.text("this");
                    this.span(self.ast).start + 4
                }
                ParameterBinding::SignatureObject(pattern) => {
                    if let Some(object) = pattern.as_object_pattern(self.ast) {
                        self.format_object_binding_contents(object, writer)?;
                    } else {
                        let tail = self.format_binding_pattern(
                            pattern,
                            BindingGroup::Auto,
                            ContentMode::Formatted,
                            writer,
                        )?;
                        self.format_expression_tail(tail, writer)?;
                    }
                    pattern.span(self.ast).end
                }
                ParameterBinding::Rest(head) => {
                    let end = head.argument_end(self.ast);
                    let tail = self.format_rest_parameter_head(head, writer)?;
                    self.format_expression_tail(tail, writer)?;
                    end
                }
                ParameterBinding::Pattern { node, group } => {
                    let group = annotation_group.map_or(group, |_| BindingGroup::Parent);
                    let tail =
                        self.format_binding_pattern(node, group, ContentMode::Formatted, writer)?;
                    self.format_expression_tail(tail, writer)?;
                    node.span(self.ast).end
                }
            };
            let optional = left.optional;
            if let Some(annotation) = left.annotation {
                self.format_parameter_annotation(
                    annotation,
                    optional,
                    left.annotation_in_parameter_group,
                    writer,
                )
            } else {
                if optional {
                    writer.text("?");
                }
                self.format_source_token_gap(end, left.end, false, writer)?;
                Ok(None)
            }
        };
        annotation_group
            .unwrap_or(BindingGroup::Parent)
            .write(writer, write)
    }

    pub(super) fn prepare_typed_formal_parameter(
        &self,
        parameter: FormalParameter,
        mode: ContentMode,
        annotation: Option<TsTypeAnnotation>,
        optional: bool,
    ) -> Result<PreparedParameterItem<'ast>, FormatError> {
        let node = CallableParameter::Formal(parameter);
        if mode == ContentMode::Verbatim {
            return Ok(PreparedParameterItem(ParameterItemState::Source(
                ParameterItemSource::Callable(node),
            )));
        }
        self.prepare_parameter_item(node, annotation, optional, ParameterConsumer::Runtime)
    }

    fn prepare_typed_rest_parameter(
        &self,
        rest: FormalParameterRest,
        mode: ContentMode,
        annotation: TsTypeAnnotation,
    ) -> Result<PreparedParameterItem<'ast>, FormatError> {
        let node = CallableParameter::Rest(rest);
        if mode == ContentMode::Verbatim {
            return Ok(PreparedParameterItem(ParameterItemState::Source(
                ParameterItemSource::Callable(node),
            )));
        }
        self.prepare_parameter_item(node, Some(annotation), false, ParameterConsumer::Runtime)
    }

    fn prepare_runtime_this_parameter(
        &self,
        receiver: TsThisParameter,
        mode: ContentMode,
    ) -> Result<PreparedParameterItem<'ast>, FormatError> {
        let node = CallableParameter::This(receiver);
        if mode == ContentMode::Verbatim {
            return Ok(PreparedParameterItem(ParameterItemState::Source(
                ParameterItemSource::Callable(node),
            )));
        }
        let annotation = receiver.type_annotation(self.ast);
        self.prepare_parameter_item(node, annotation, false, ParameterConsumer::Runtime)
    }

    fn prepare_decorated_rest_parameter(
        &self,
        rest: FormalParameterRest,
    ) -> Result<PreparedParameterItem<'ast>, FormatError> {
        self.prepare_parameter_item(
            CallableParameter::Rest(rest),
            rest.type_annotation(self.ast),
            false,
            ParameterConsumer::Runtime,
        )
    }
    #[cold]
    pub(super) fn format_covered_parameter(
        &mut self,
        entry: RuntimeParameterEntry,
        line_start: u32,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let span = entry.span;
        if mode == ContentMode::Formatted
            && let Some(gap) = self.covered_parameter_opening(entry, line_start)
        {
            self.format_remaining_verbatim(Span::new(span.start, gap.start), writer)?;
            return writer.indent(|writer| {
                writer.hard_line();
                self.format_remaining_verbatim(Span::new(gap.end, span.end), writer)
            });
        }
        self.format_remaining_verbatim(span, writer)
    }

    fn covered_parameter_opening(
        &self,
        entry: RuntimeParameterEntry,
        line_start: u32,
    ) -> Option<Span> {
        let ast = self.ast;
        let RuntimeParameter::Callable(CallableParameter::Formal(parameter)) = entry.node else {
            return None;
        };
        let ExprData::ObjectExpression(object) = ast.expr_data(parameter.initializer(ast)?) else {
            return None;
        };
        if self.has_suppression_in(entry.span) {
            return None;
        }
        self.covered_first_property_gap(object, line_start)
    }

    pub(super) fn format_runtime_parameter(
        &mut self,
        entry: RuntimeParameterEntry,
        mode: ContentMode,
        signature_hug: Option<SignatureParameterHug>,
        prepared: Option<PreparedParameterItem<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        if mode == ContentMode::Verbatim {
            self.format_remaining_verbatim(entry.span, writer)?;
            return Ok(None);
        }
        if let Some(prepared) = prepared {
            let prepared = match signature_hug {
                Some(hug) => prepared.share_signature_group(hug),
                None => prepared,
            };
            return writer.group(false, |writer| {
                self.format_prepared_parameter_item(prepared, writer)
            });
        }
        let displaced = entry.decorators.is_none() && self.source_starts_decorator(entry.span);
        if entry.decorators.is_none() && !displaced {
            return match entry.node {
                RuntimeParameter::Callable(CallableParameter::Formal(node)) => {
                    self.format_formal_parameter(node, mode, signature_hug, writer)
                }
                RuntimeParameter::Callable(CallableParameter::Rest(node)) => {
                    self.format_rest_parameter(node, mode, writer)
                }
                RuntimeParameter::Property(node) => {
                    self.format_constructor_parameter_property(node, mode, writer)
                }
                RuntimeParameter::Callable(CallableParameter::This(node)) => {
                    let prepared = self.prepare_runtime_this_parameter(node, mode)?;
                    let prepared = if let Some(hug) = signature_hug {
                        prepared.share_signature_group(hug)
                    } else {
                        prepared
                    };
                    self.format_prepared_parameter_item(prepared, writer)
                }
            };
        }
        let ast = self.ast;
        let native = entry.node.span(ast);
        let (prepared, limit) = match entry.node {
            RuntimeParameter::Callable(CallableParameter::Formal(node)) => (
                self.prepare_typed_formal_parameter(
                    node,
                    mode,
                    node.type_annotation(ast),
                    node.optional(ast),
                )?,
                node.pattern(ast).span(ast).start,
            ),
            RuntimeParameter::Callable(CallableParameter::Rest(node)) => (
                self.prepare_decorated_rest_parameter(node)?,
                node.argument(ast).span(ast).start,
            ),
            RuntimeParameter::Property(node) => (
                self.prepare_constructor_parameter_item(node)?,
                node.parameter(ast).span(ast).start,
            ),
            RuntimeParameter::Callable(CallableParameter::This(_)) => {
                return Err(FormatError::unsupported(
                    "receiver decorator boundary",
                    None,
                    native,
                ));
            }
        };
        let prepared = if let Some(hug) = signature_hug {
            prepared.share_signature_group(hug)
        } else {
            prepared
        };
        // Whole-item Source wins before optional decorator/core geometry.
        if prepared.is_source() {
            self.format_verbatim(entry.span, writer)?;
            return Ok(None);
        }
        let plain_property = matches!(entry.node, RuntimeParameter::Property(node)
            if node.accessibility(ast) == swc_next_ecma_ast::Accessibility::None && !node.r#override(ast) && !node.readonly(ast));
        let core_start = if plain_property {
            limit
        } else if let Some(prefix) = entry.decorators {
            self.decorator_core_start(prefix, native, limit)?
        } else {
            match entry.node {
                RuntimeParameter::Property(_) => self.removed_member_core_start(native, limit),
                _ => limit,
            }
        };
        let removed = if displaced {
            self.removed_decorator_head(native, core_start)?
        } else {
            None
        };
        let fixed_decorator_group = entry.decorators.is_some_and(|prefix| {
            self.diagnostic_range_is_sensitive(entry.span)
                || self.lint_line_intersects(entry.span)
                || self.has_suppression
                    && (prefix.physical.start > core_start
                        || self.has_suppression_in(Span::new(prefix.physical.start, core_start)))
        });
        writer.group(false, |writer| {
            if let Some(head) = removed {
                self.format_removed_decorator_head(head, writer)?;
            }
            if let Some(prefix) = entry.decorators {
                let layout = match (
                    matches!(entry.node, RuntimeParameter::Property(_)),
                    fixed_decorator_group,
                ) {
                    (true, true) => DecoratorLayout::ParameterProperty,
                    (true, false) => DecoratorLayout::ParameterPropertyShared,
                    (false, true) => DecoratorLayout::Parameter,
                    (false, false) => DecoratorLayout::ParameterShared,
                };
                self.format_decorators(prefix, layout, core_start, writer)?;
            }
            match entry.node {
                RuntimeParameter::Property(property) => {
                    self.format_parameter_property_core(property, core_start, prepared, writer)
                }
                RuntimeParameter::Callable(_) => {
                    self.format_prepared_parameter_item(prepared, writer)
                }
            }
        })
    }

    fn format_formal_parameter(
        &mut self,
        parameter: FormalParameter,
        mode: ContentMode,
        signature_hug: Option<SignatureParameterHug>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        if mode == ContentMode::Verbatim {
            self.format_verbatim(parameter.span(self.ast), writer)?;
            return Ok(None);
        }
        if self.ast.is_ts() {
            let annotation = parameter.type_annotation(self.ast);
            let optional = parameter.optional(self.ast);
            if annotation.is_some() || optional {
                let prepared =
                    self.prepare_typed_formal_parameter(parameter, mode, annotation, optional)?;
                if let Some(hug) = signature_hug
                    && !prepared.is_source()
                {
                    return self.format_prepared_parameter_item(
                        prepared.share_signature_group(hug),
                        writer,
                    );
                }
                return self.format_prepared_parameter_item(prepared, writer);
            }
        }
        let pattern = parameter.pattern(self.ast);
        if matches!(signature_hug, Some(SignatureParameterHug::Object))
            && let FormalParameterPatternData::ObjectPattern(object) =
                self.ast.formal_parameter_pattern_data(pattern)
        {
            return self
                .format_object_binding_contents(object, writer)
                .map(|()| None);
        }
        let pattern = BindingPattern::from(pattern);
        let default = parameter
            .initializer(self.ast)
            .map(|initializer| {
                self.prepare_binding_default(pattern, initializer, parameter.span(self.ast))
            })
            .transpose()?;
        let default = match default {
            Some(default) if default.is_verbatim() => {
                return self.format_binding_default(default, writer);
            }
            default => default,
        };
        writer.group(false, |writer| match default {
            Some(default) => self.format_binding_default(default, writer),
            None => self.format_binding_pattern(pattern, BindingGroup::Auto, mode, writer),
        })
    }

    fn format_rest_parameter(
        &mut self,
        rest: FormalParameterRest,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        if mode == ContentMode::Verbatim {
            self.format_verbatim(rest.span(self.ast), writer)?;
            return Ok(None);
        }
        if self.ast.is_ts()
            && let Some(annotation) = rest.type_annotation(self.ast)
        {
            let prepared = self.prepare_typed_rest_parameter(rest, mode, annotation)?;
            return self.format_prepared_parameter_item(prepared, writer);
        }
        let head = self.prepare_rest_parameter_head(rest);
        self.format_rest_parameter_head(head, writer)
    }

    fn prepare_rest_parameter_head(&self, rest: FormalParameterRest) -> RestParameterHead<'ast> {
        let argument = BindingPattern::from(rest.argument(self.ast));
        let native = rest.span(self.ast);
        let argument_start = argument.span(self.ast).start;
        let dots_start = DecoratorPrefix::new(self.ast, rest.decorators(self.ast), native)
            .and_then(|prefix| {
                self.decorator_core_start(prefix, native, argument_start)
                    .ok()
            })
            .unwrap_or(native.start);
        let comments = self.source_comments_in_range(Span::new(dots_start + 3, argument_start));
        RestParameterHead {
            argument,
            comments,
            mode: self.content_mode(comments),
        }
    }

    fn format_rest_parameter_head(
        &mut self,
        head: RestParameterHead<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        writer.text("...");
        if !head.comments.is_empty() {
            let comments = self.comments.claim_pending(head.comments)?;
            self.format_comment_run(
                comments,
                CommentRunLayout::FlatLeading(head.argument.span(self.ast).start),
                writer,
            )?;
        }
        self.format_binding_pattern(head.argument, BindingGroup::Auto, head.mode, writer)
    }
}
