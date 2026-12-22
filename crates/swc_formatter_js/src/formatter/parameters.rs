//! Actual runtime parameter boundaries and receiver/formal/rest ownership.

use swc_next_ecma_ast::{
    Ast, Decorator, FormalParameter, FormalParameterItemData, FormalParameterPatternData,
    FormalParameterRest, FormalParameters, FunctionBody, GetSpan, MethodDefinition, Span, SubRange,
    TsParameterProperty, TsThisParameter,
};

use super::Formatter;
use super::comments::CommentRunLayout;
use super::decorators::DecoratorPrefix;
use super::line_layout::{FlatSeparator, LineConstraint};
use super::lists::{
    DelimitedClose, FollowingItem, ListLayout, ListPosition, RuntimeItemProtection, Separator,
    TrailingCommaPolicy,
};
use super::suppression::{ContentMode, DelimitedSuppression, SuppressionPosition};
mod items;
pub(super) mod list;

use self::items::PreparedParameterItem;
use crate::{ArrowParentheses, FormatError, TrailingCommas, document::Writer};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CallableParameter {
    This(TsThisParameter),
    Formal(FormalParameter),
    Rest(FormalParameterRest),
}

impl CallableParameter {
    pub(super) fn span(self, ast: &Ast<'_>) -> Span {
        match self {
            Self::This(node) => node.span(ast),
            Self::Formal(node) => node.span(ast),
            Self::Rest(node) => node.span(ast),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum SignatureParameterLayout {
    Shared,
    Independent,
    Forced,
    /// An exterior lint suffix covers the end of a multiline signature.
    CoveredLine(u32),
}

#[derive(Clone, Copy)]
enum SignatureParameterHug {
    Pattern,
    Object,
    Type,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ArrowParameterParentheses {
    Optional,
    Required,
}

enum ParameterRole {
    Arrow(ArrowParameterParentheses),
    Function,
    Constructor(MethodDefinition),
    PrivateMethod(FunctionBody),
}

enum ParameterSource {
    Parenthesized,
    Constructor { owner: MethodDefinition },
    Bare(FormalParameter),
    PrivateEmpty,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RuntimeParameter {
    Callable(CallableParameter),
    Property(TsParameterProperty),
}

impl RuntimeParameter {
    fn span(self, ast: &Ast<'_>) -> Span {
        match self {
            Self::Callable(parameter) => parameter.span(ast),
            Self::Property(property) => property.span(ast),
        }
    }

    fn from_formal(
        item: swc_next_ecma_ast::FormalParameterItem,
        ast: &Ast<'_>,
        constructor: Option<MethodDefinition>,
    ) -> Result<Self, FormatError> {
        match ast.formal_parameter_item_data(item) {
            FormalParameterItemData::FormalParameter(parameter) => {
                Ok(Self::Callable(CallableParameter::Formal(parameter)))
            }
            FormalParameterItemData::TsParameterProperty(property)
                if constructor.is_some() && ast.is_ts() =>
            {
                Ok(Self::Property(property))
            }
            FormalParameterItemData::TsParameterProperty(_) => Err(FormatError::unsupported(
                "arrow parameter property",
                Some(ast.node_kind(item.node_id())),
                item.span(ast),
            )),
        }
    }
}

#[derive(Clone, Copy)]
struct RuntimeParameterHead {
    node: RuntimeParameter,
    decorators: SubRange<Decorator>,
}

impl RuntimeParameterHead {
    fn new(ast: &Ast<'_>, node: RuntimeParameter) -> Self {
        let decorators = match node {
            RuntimeParameter::Callable(CallableParameter::Formal(node)) => node.decorators(ast),
            RuntimeParameter::Callable(CallableParameter::Rest(node)) => node.decorators(ast),
            RuntimeParameter::Property(node) => node.decorators(ast),
            RuntimeParameter::Callable(CallableParameter::This(_)) => SubRange::empty(),
        };
        Self { node, decorators }
    }
}

#[derive(Clone, Copy)]
struct RuntimeParameterEntry {
    node: RuntimeParameter,
    span: Span,
    decorators: Option<DecoratorPrefix>,
}

impl RuntimeParameterEntry {
    fn new(ast: &Ast<'_>, node: RuntimeParameter) -> Self {
        Self::from_head(ast, RuntimeParameterHead::new(ast, node))
    }

    fn from_head(ast: &Ast<'_>, head: RuntimeParameterHead) -> Self {
        let native = head.node.span(ast);
        let decorators = DecoratorPrefix::new(ast, head.decorators, native);
        Self {
            node: head.node,
            span: decorators.map_or(native, |prefix| prefix.envelope),
            decorators,
        }
    }
}

struct PrivateParameterBoundary {
    parameter: CallableParameter,
    relation: DelimitedSuppression,
    closing: LineConstraint,
}

/// Shape requested only while recording a sole last Function callback.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CallbackParameterShape {
    Identifiers,
    Other,
}

impl CallbackParameterShape {
    fn include(&mut self, parameter: RuntimeParameter, ast: &Ast<'_>) {
        if *self == Self::Other {
            return;
        }
        let identifier = matches!(parameter,
            RuntimeParameter::Callable(CallableParameter::Formal(node))
                if node.type_annotation(ast).is_none()
                    && node.initializer(ast).is_none()
                    && matches!(ast.formal_parameter_pattern_data(node.pattern(ast)),
                        FormalParameterPatternData::BindingIdentifier(_)));
        if !identifier {
            *self = Self::Other;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ParameterFrame {
    Ordinary,
    Fixed,
}

pub(super) struct SourceParameters {
    frame: ParameterFrame,
    node: FormalParameters,
    source: ParameterSource,
    first: Option<RuntimeParameterHead>,
    rest: Option<FormalParameterRest>,
    omit_parentheses: bool,
    hug: Option<SignatureParameterHug>,
    leading_mode: ContentMode,
    enclosing_mode: ContentMode,
    suppressed_tail: Option<RuntimeParameter>,
    private_boundary: Option<PrivateParameterBoundary>,
    key_mode: ContentMode,
    body_target: Option<(FunctionBody, ContentMode)>,
}

pub(super) struct FunctionParameters {
    pub(super) source: SourceParameters,
    pub(super) has_single_parameter: bool,
    pub(super) force_break: bool,
}

impl SourceParameters {
    pub(super) fn frame(&self) -> ParameterFrame {
        self.frame
    }

    pub(super) fn set_frame(&mut self, frame: ParameterFrame) {
        self.frame = frame;
    }

    pub(super) fn span(&self, ast: &Ast<'_>) -> Span {
        self.node.span(ast)
    }

    pub(super) fn key_mode(&self) -> ContentMode {
        self.key_mode
    }
    pub(super) fn body_mode(&self, body: FunctionBody) -> ContentMode {
        self.body_target
            .filter(|(target, _)| *target == body)
            .map_or(ContentMode::Formatted, |(_, mode)| mode)
    }

    pub(super) fn enclosing_mode(&self) -> ContentMode {
        self.enclosing_mode
    }

    pub(super) fn has_parameters(&self) -> bool {
        self.first.is_some() || self.rest.is_some()
    }

    pub(super) fn suppress_last(&mut self, ast: &Ast<'_>) -> Result<(), FormatError> {
        self.hug = None;
        let constructor = match self.source {
            ParameterSource::Constructor { owner, .. } => Some(owner),
            _ => None,
        };
        self.suppressed_tail = if let Some(rest) = self.rest {
            Some(RuntimeParameter::Callable(CallableParameter::Rest(rest)))
        } else if let Some(id) = self.node.items(ast).iter().next_back() {
            let item = ast.get_node_in_sub_range(id);
            Some(
                RuntimeParameter::from_formal(item, ast, constructor).map_err(|_| {
                    FormatError::unsupported("typed parameter property", None, item.span(ast))
                })?,
            )
        } else {
            self.first.map(|entry| entry.node).filter(|parameter| {
                matches!(
                    parameter,
                    RuntimeParameter::Callable(CallableParameter::This(_))
                )
            })
        };
        Ok(())
    }

    pub(super) fn set_leading_mode(&mut self, mode: ContentMode) {
        self.leading_mode = mode;
        if mode == ContentMode::Verbatim {
            self.hug = None;
        }
    }

    pub(super) fn starts_with_parenthesis(&self) -> bool {
        !self.omit_parentheses
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn terminal_parameter_lint_owner(
        &self,
        parameters: &SourceParameters,
    ) -> Option<Span> {
        if !self.has_lint_line_directives() {
            return None;
        }
        let ast = self.ast;
        let span = parameters.span(ast);
        self.parameter_lint_owner(span, || {
            if let Some(rest) = parameters.rest {
                return Some(rest.span(ast));
            }
            parameters
                .node
                .items(ast)
                .last()
                .map(|last| ast.get_node_in_sub_range(last).span(ast))
                .or_else(|| parameters.first.is_none().then_some(span))
        })
    }

    /// A host binding is one bare parameter or a parenthesized tuple.
    /// The inner group may fit even if the parentheses have to expand.
    pub(crate) fn format_parameter_fragment(
        &mut self,
        params: FormalParameters,
        w: &mut Writer<'ast>,
    ) -> Option<()> {
        let ast = self.ast;
        let items = params.items(ast);
        let rest = params.rest(ast);
        let count = items.len() + usize::from(rest.is_some());
        if count == 0 {
            return None;
        }
        self.fragment_boundary = super::fragments::Boundary::Attribute {
            leading_pipe: false,
        };
        let tuple = count > 1;
        let group = tuple.then(|| w.begin_group(false.into(), None));
        if tuple {
            w.text("(");
        }
        let indent = tuple.then(|| w.begin_indent());
        if tuple {
            w.soft_line();
        }
        w.group(false, |w| {
            for (index, parameter) in items.iter().map(|id| {
                let item = ast.get_node_in_sub_range(id);
                match ast.formal_parameter_item_data(item) {
                    FormalParameterItemData::FormalParameter(node) if node.decorators(ast).is_empty() => Some(CallableParameter::Formal(node)),
                    _ => None,
                }
            }).chain(rest.map(|node|Some(CallableParameter::Rest(node)))).enumerate() {
                if index > 0 { w.text(","); w.line(); }
                let parameter = parameter?;
                let typed = matches!(parameter, CallableParameter::Formal(node) if node.type_annotation(ast).is_some());
                let hug = (typed && !tuple).then_some(SignatureParameterHug::Type);
                let prepared = self.prepare_callable_parameter(parameter, ContentMode::Formatted, hug).ok()?;
                if self.format_prepared_parameter_item(prepared,w).ok()?.is_some() { return None; }
            }
            Some(())
        })?;
        if let (Some(group), Some(indent)) = (group, indent) {
            w.end_indent(indent);
            w.soft_line();
            w.text(")");
            w.end_group(group);
        }
        Some(())
    }

    pub(super) fn source_arrow_parameters(
        &self,
        node: FormalParameters,
        parentheses: ArrowParameterParentheses,
    ) -> Result<SourceParameters, FormatError> {
        self.source_parameters(node, None, ParameterRole::Arrow(parentheses))
            .map(|parameters| parameters.source)
    }

    pub(super) fn source_function_parameters(
        &self,
        node: FormalParameters,
        receiver: Option<TsThisParameter>,
    ) -> Result<FunctionParameters, FormatError> {
        self.source_parameters(node, receiver, ParameterRole::Function)
    }

    pub(super) fn source_constructor_parameters(
        &self,
        node: FormalParameters,
        owner: MethodDefinition,
    ) -> Result<FunctionParameters, FormatError> {
        self.source_parameters(node, None, ParameterRole::Constructor(owner))
    }

    pub(super) fn source_private_method_parameters(
        &self,
        node: FormalParameters,
        body: FunctionBody,
    ) -> Result<FunctionParameters, FormatError> {
        self.source_parameters(node, None, ParameterRole::PrivateMethod(body))
    }

    fn source_parameters(
        &self,
        node: FormalParameters,
        receiver: Option<TsThisParameter>,
        role: ParameterRole,
    ) -> Result<FunctionParameters, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let items = node.items(ast);
        let rest = node.rest(ast);
        let count = items.len() + usize::from(receiver.is_some()) + usize::from(rest.is_some());
        let has_single_parameter = count == 1;
        let constructor = match role {
            ParameterRole::Constructor(owner) => Some(owner),
            _ => None,
        };
        let force_break = constructor.is_some()
            && count > 1
            && items.iter().any(|id| {
                matches!(
                    ast.formal_parameter_item_data(ast.get_node_in_sub_range(id)),
                    FormalParameterItemData::TsParameterProperty(_)
                )
            });
        let first = if let Some(receiver) = receiver {
            Some(RuntimeParameter::Callable(CallableParameter::This(
                receiver,
            )))
        } else {
            items
                .iter()
                .next()
                .map(|id| {
                    RuntimeParameter::from_formal(ast.get_node_in_sub_range(id), ast, constructor)
                })
                .transpose()
                .map_err(|_| self.unsupported("arrow parameter property", node))?
        };
        let first_head = first.map(|node| RuntimeParameterHead::new(ast, node));
        let mut source = if self.source(span).starts_with('(') && self.source(span).ends_with(')') {
            match constructor {
                Some(owner) => ParameterSource::Constructor { owner },
                None => ParameterSource::Parenthesized,
            }
        } else if matches!(role, ParameterRole::Arrow(_))
            && let Some(RuntimeParameter::Callable(CallableParameter::Formal(parameter))) = first
            && items.len() == 1
            && rest.is_none()
            && parameter.span(ast) == span
            && matches!(
                ast.formal_parameter_pattern_data(parameter.pattern(ast)),
                FormalParameterPatternData::BindingIdentifier(_)
            )
            && parameter.initializer(ast).is_none()
        {
            ParameterSource::Bare(parameter)
        } else {
            return Err(self.unsupported("arrow parameter source boundary", node));
        };
        let enclosing_mode = if self.has_suppression
            && !matches!(role, ParameterRole::PrivateMethod(_))
            && first.is_none()
            && rest.is_none()
        {
            self.source_content_mode(span)
        } else {
            ContentMode::Formatted
        };
        let single = match first {
            Some(RuntimeParameter::Callable(CallableParameter::Formal(parameter)))
                if items.len() == 1 && rest.is_none() =>
            {
                Some(parameter)
            }
            _ => None,
        };
        let omit_parentheses = matches!(
            role,
            ParameterRole::Arrow(ArrowParameterParentheses::Optional)
        ) && self.options.arrow_parentheses == ArrowParentheses::AsNeeded
            && single.is_some_and(|parameter| {
                matches!(
                    ast.formal_parameter_pattern_data(parameter.pattern(ast)),
                    FormalParameterPatternData::BindingIdentifier(_)
                ) && parameter.initializer(ast).is_none()
                    && parameter.type_annotation(ast).is_none()
                    && !parameter.optional(ast)
                    && first_head.is_none_or(|head| head.decorators.is_empty())
            })
            && self.source_comments_in_range(span).is_empty()
            && (!self.diagnostic_range_is_sensitive(span)
                || self.source_line_breaks(span.start, span.end) == 0);
        let hug = if has_single_parameter {
            match first {
                Some(RuntimeParameter::Callable(parameter)) => {
                    self.callable_parameter_hug(parameter, span)
                }
                Some(RuntimeParameter::Property(_)) | None => None,
            }
        } else {
            None
        };
        let mut key_mode = ContentMode::Formatted;
        let mut body_mode = ContentMode::Formatted;
        let mut private_boundary = None;
        if self.has_suppression
            && let ParameterRole::PrivateMethod(_) = role
        {
            let content = Span::new(span.start + 1, span.end - 1);
            let tail = if let Some(rest) = rest {
                Some(CallableParameter::Rest(rest))
            } else {
                items.iter().next_back().and_then(|id| {
                    match ast.formal_parameter_item_data(ast.get_node_in_sub_range(id)) {
                        FormalParameterItemData::FormalParameter(parameter) => {
                            Some(CallableParameter::Formal(parameter))
                        }
                        FormalParameterItemData::TsParameterProperty(_) => None,
                    }
                })
            };
            let end = tail.map_or(content.start, |tail| tail.span(ast).end);
            let gap = Span::new(end, content.end);
            let comments = self.source_comments_in_range(gap);
            if self.content_mode(comments) == ContentMode::Verbatim {
                let mut preceding = None;
                for position in self.suppression_positions(comments, content.end) {
                    match position {
                        SuppressionPosition::OwnLine => body_mode = ContentMode::Verbatim,
                        SuppressionPosition::Inline | SuppressionPosition::EndOfLine => {
                            if let Some(tail) = tail {
                                preceding = Some(
                                    RuntimeParameterEntry::new(
                                        ast,
                                        RuntimeParameter::Callable(tail),
                                    )
                                    .span,
                                );
                            } else {
                                key_mode = ContentMode::Verbatim;
                            }
                        }
                    }
                }
                if let Some(parameter) = tail {
                    let last = comments.last().map_or(end, |comment| comment.span.end);
                    private_boundary = Some(PrivateParameterBoundary {
                        parameter,
                        relation: DelimitedSuppression {
                            preceding,
                            following: body_mode,
                        },
                        closing: self.source_line_constraint(last, content.end),
                    });
                } else {
                    source = ParameterSource::PrivateEmpty;
                }
            }
            // The function signature consumes this actual body target below.
        }
        Ok(FunctionParameters {
            has_single_parameter,
            force_break,
            source: SourceParameters {
                frame: ParameterFrame::Ordinary,
                node,
                source,
                first: first_head,
                rest,
                omit_parentheses,
                hug,
                leading_mode: ContentMode::Formatted,
                enclosing_mode,
                suppressed_tail: None,
                private_boundary,
                key_mode,
                body_target: match role {
                    ParameterRole::PrivateMethod(body) if body_mode == ContentMode::Verbatim => {
                        Some((body, body_mode))
                    }
                    _ => None,
                },
            },
        })
    }

    pub(super) fn format_source_parameters_with_layout(
        &mut self,
        parameters: SourceParameters,
        mut callback_shape: Option<&mut CallbackParameterShape>,
        layout: SignatureParameterLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let terminal_lint_owner = self.terminal_parameter_lint_owner(&parameters);
        let SourceParameters {
            frame,
            node,
            source,
            first,
            rest,
            omit_parentheses,
            hug,
            leading_mode,
            enclosing_mode: _,
            suppressed_tail,
            private_boundary,
            key_mode: _,
            body_target: _,
        } = parameters;
        let covered_line_start = match layout {
            SignatureParameterLayout::CoveredLine(start) => Some(start),
            _ => None,
        };
        if let ParameterSource::PrivateEmpty = source {
            return self.format_remaining_verbatim(node.span(ast), writer);
        }
        let first = first.map(|head| RuntimeParameterEntry::from_head(ast, head));
        let mut first_parameter = if hug.is_some()
            && let Some(RuntimeParameterEntry {
                node: RuntimeParameter::Callable(CallableParameter::Formal(parameter)),
                ..
            }) = first
            && parameter.initializer(ast).is_some()
        {
            Some(self.prepare_typed_formal_parameter(
                parameter,
                ContentMode::Formatted,
                parameter.type_annotation(ast),
                parameter.optional(ast),
            )?)
        } else {
            None
        };
        let hugged_parameter = hug.filter(|_| {
            !first_parameter
                .as_ref()
                .is_some_and(PreparedParameterItem::has_binding_head)
        });
        let hug = hugged_parameter.is_some();
        let has_parameters = first.is_some() || rest.is_some();
        let constructor = match source {
            ParameterSource::Constructor { owner, .. } => Some(owner),
            _ => None,
        };
        let content = match source {
            ParameterSource::Bare(parameter) => parameter.span(ast),
            ParameterSource::Parenthesized
            | ParameterSource::Constructor { .. }
            | ParameterSource::PrivateEmpty => {
                let span = node.span(ast);
                Span::new(span.start + 1, span.end - 1)
            }
        };
        if omit_parentheses
            && let Some(entry) = first
            && matches!(
                entry.node,
                RuntimeParameter::Callable(CallableParameter::Formal(_))
            )
        {
            let tail =
                self.format_runtime_parameter(entry, ContentMode::Formatted, None, None, writer)?;
            self.format_expression_tail(tail, writer)?;
            return Ok(());
        }
        let lint = if has_parameters {
            self.runtime_list_lint(node.span(ast), content)
        } else {
            Default::default()
        };
        let protect_runtime_items = covered_line_start.is_some() || lint.protect_items;
        let opening = first
            .map(|entry| entry.span.start)
            .or_else(|| {
                rest.map(|rest| {
                    RuntimeParameterEntry::new(
                        ast,
                        RuntimeParameter::Callable(CallableParameter::Rest(rest)),
                    )
                    .span
                    .start
                })
            })
            .filter(|_| protect_runtime_items)
            .and_then(|first| {
                if covered_line_start.is_some() {
                    let first = self
                        .source_comments_in_range(Span::new(content.start, first))
                        .first()
                        .map_or(first, |comment| comment.span.start);
                    self.lint_gap_constraint(content.start, first)
                } else if lint.owns_marker {
                    self.lint_list_opening_constraint(Span::new(content.start, first))
                } else {
                    self.lint_opening_constraint(content.start, first)
                }
            })
            .unwrap_or_else(|| self.opening_line_constraint(content));
        let mut closing = private_boundary
            .as_ref()
            .map_or(DelimitedClose::Source, |source| {
                DelimitedClose::Fixed(source.closing)
            });
        let mut write = |writer: &mut Writer<'ast>| {
            writer.text("(");
            let mut write_items = |writer: &mut Writer<'ast>| {
                if !hug && (has_parameters || !self.comments.in_range(content).is_empty()) {
                    opening.write(writer, FlatSeparator::Empty, |writer| {
                        if frame == ParameterFrame::Ordinary {
                            writer.soft_line();
                        }
                    });
                }
                let mut formal_ids = node.items(ast).iter();
                if matches!(
                    first.map(|entry| entry.node),
                    Some(
                        RuntimeParameter::Callable(CallableParameter::Formal(_))
                            | RuntimeParameter::Property(_)
                    )
                ) {
                    // The prepared head already carries this actual formal.
                    formal_ids.next();
                }
                let formals = formal_ids.map(|id| {
                    RuntimeParameter::from_formal(ast.get_node_in_sub_range(id), ast, constructor)
                        .map(|node| RuntimeParameterEntry::new(ast, node))
                });
                let mut parameters = first.into_iter().map(Ok).chain(formals).chain(
                    rest.map(|rest| {
                        RuntimeParameterEntry::new(
                            ast,
                            RuntimeParameter::Callable(CallableParameter::Rest(rest)),
                        )
                    })
                    .into_iter()
                    .map(Ok),
                );
                let mut next = parameters.next().transpose()?;
                let mut position = ListPosition::new(content.start, leading_mode);
                while let Some(parameter) = next {
                    if let Some(shape) = callback_shape.as_deref_mut() {
                        shape.include(parameter.node, ast);
                    }
                    next = parameters.next().transpose()?;
                    let span = parameter.span;
                    if let Some(separator) = position.separator {
                        if frame == ParameterFrame::Ordinary
                            && matches!(separator, Separator::EmptyLine)
                        {
                            writer.break_parent();
                        }
                        let (gap, mut constraint) =
                            position.separator_constraint(self, span.start)?;
                        if covered_line_start.is_some()
                            && constraint == LineConstraint::Unconstrained
                        {
                            constraint = self
                                .lint_gap_constraint(gap.start, gap.end)
                                .unwrap_or(constraint);
                        }
                        match (frame, separator) {
                            (ParameterFrame::Fixed, Separator::Line | Separator::EmptyLine) => {
                                constraint.write(writer, FlatSeparator::Space, Writer::space);
                            }
                            _ => ListLayout::Lines.separator(separator, constraint, writer),
                        }
                    }
                    let following = next
                        .map(|parameter| parameter.span)
                        .map_or(FollowingItem::End, FollowingItem::Node);
                    let following = private_boundary
                        .as_ref()
                        .filter(|source| {
                            RuntimeParameter::Callable(source.parameter) == parameter.node
                        })
                        .map_or(following, |source| {
                            FollowingItem::ResolvedTerminal(source.relation)
                        });
                    let mut item = self.prepare_delimited_item(
                        span,
                        following,
                        Span::new(position.end, content.end),
                        TrailingCommaPolicy::optional(
                            !matches!(
                                parameter.node,
                                RuntimeParameter::Callable(CallableParameter::Rest(_))
                            ) && !hug
                                && frame == ParameterFrame::Ordinary
                                && self.options.trailing_commas == TrailingCommas::All,
                        ),
                        position.transition,
                        writer,
                    )?;
                    if self.options.trailing_commas != TrailingCommas::All {
                        item.omit_source_terminal_comma();
                    }
                    position.apply_leading_mode(&mut item);
                    if suppressed_tail == Some(parameter.node) {
                        item.set_leading_mode(ContentMode::Verbatim);
                    }
                    let terminal_line = if protect_runtime_items {
                        self.protect_runtime_item(
                            &mut item,
                            RuntimeItemProtection::AdjacentOperands,
                        )
                    } else {
                        None
                    };
                    let tail = if (position.separator.is_some() || !hug)
                        && let Some(start) = covered_line_start
                        && span.start < start
                        && start < span.end
                    {
                        self.format_covered_parameter(parameter, start, item.mode, writer)?;
                        item.set_leading_mode(ContentMode::Verbatim);
                        None
                    } else {
                        let (hug, prepared) = if position.separator.is_none() {
                            (hugged_parameter, first_parameter.take())
                        } else {
                            (None, None)
                        };
                        self.with_covered_item_end(span.end, terminal_line, |formatter| {
                            formatter.format_runtime_parameter(
                                parameter, item.mode, hug, prepared, writer,
                            )
                        })?
                    };
                    if next.is_none() && private_boundary.is_none() {
                        let source_closing = DelimitedClose::Terminal(
                            self.terminal_close_boundary(content, || Some((span, position.end))),
                        );
                        let gap = Span::new(span.end, content.end);
                        closing = if protect_runtime_items
                            && self.lint_gap_owns_next_line(gap)
                            && let Some(last) = self.source_comments_in_range(gap).last()
                        {
                            // The marker after the parameter targets the closer's line.
                            DelimitedClose::Fixed(
                                self.source_line_constraint(last.span.end, content.end),
                            )
                        } else if covered_line_start.is_some() {
                            let end = tail.as_ref().map_or(span.end, |tail| tail.source_end);
                            let end = self
                                .source_comments_in_range(Span::new(end, content.end))
                                .last()
                                .map_or(end, |comment| comment.span.end);
                            DelimitedClose::Fixed(self.source_line_constraint(end, content.end))
                        } else if protect_runtime_items
                            && source_closing.constraint(self, span.end, content.end)
                                == LineConstraint::Unconstrained
                        {
                            // The function body can share the final parameter's source line.
                            // A released operand pair leaves its comment as the printed end.
                            let printed_end = tail.as_ref().map_or(span.end, |tail| {
                                tail.comments
                                    .last()
                                    .map_or(tail.source_end, |last| last.span.end)
                            });
                            self.lint_closing_constraint(printed_end, content.end)
                                .map_or(source_closing, DelimitedClose::Fixed)
                        } else {
                            source_closing
                        };
                    }
                    let boundary =
                        self.finish_delimited_item_with_closing(item, tail, closing, writer)?;
                    position.advance(boundary);
                }
                let end = position.end;
                let dangling = self.comments.claim_between(Span::new(end, content.end))?;
                self.format_comment_run(dangling, CommentRunLayout::Lines, writer)?;
                if dangling
                    .iter()
                    .any(|comment| comment.kind == swc_next_ecma_ast::CommentKind::Line)
                {
                    writer.break_parent();
                }
                if !has_parameters
                    && terminal_lint_owner.is_some()
                    && let Some(marker) = dangling.last()
                {
                    // The closer can share the target line with the body.
                    closing = DelimitedClose::Fixed(
                        self.source_line_constraint(marker.span.end, content.end),
                    );
                }
                Ok::<_, FormatError>((
                    dangling.last().map_or(end, |comment| comment.span.end),
                    position.terminal_close,
                ))
            };
            let (end, terminal_close) = if hug || frame == ParameterFrame::Fixed {
                write_items(writer)?
            } else {
                writer.indent(write_items)?
            };
            if !hug && (has_parameters || end != content.start) {
                terminal_close
                    .unwrap_or_else(|| closing.constraint(self, end, content.end))
                    .write(writer, FlatSeparator::Empty, |writer| {
                        if frame == ParameterFrame::Ordinary {
                            writer.soft_line();
                        }
                    });
            }
            writer.text(")");
            Ok(())
        };
        match layout {
            SignatureParameterLayout::Shared => write(writer),
            SignatureParameterLayout::Independent | SignatureParameterLayout::CoveredLine(_) => {
                writer.group(false, write)
            }
            SignatureParameterLayout::Forced => writer.group(true, write),
        }
    }
}

#[cfg(test)]
mod tests {
    use swc_next_ecma_ast::Lang;

    use crate::formatter::test_support::assert_output_after_claims_in;

    #[test]
    fn private_method_key_boundaries() {
        let inline =
            "class C { #read /* prettier-ignore */ (value = read( /* inside */ key  )) {} }";
        assert_output_after_claims_in(inline, Lang::Js, " key  )");

        let own_line = "class C { #read\n/* prettier-ignore */\n() { return  read(  key  ); } }";
        assert_output_after_claims_in(own_line, Lang::Js, "return  read(  key  );");

        let key = "class C { #\\u0072ead // prettier-ignore\n() {} }";
        assert_output_after_claims_in(key, Lang::Js, "#\\u0072ead");

        let typed = "class C { #\\u0072ead /* prettier-ignore */ (value: number) {} }";
        assert_output_after_claims_in(typed, Lang::Ts, "#\\u0072ead");
    }

    #[test]
    fn method_body_boundaries() {
        let body =
            "class C { #read()\n/* prettier-ignore */\n{ return  read(  key  /* inner */); } }";
        assert_output_after_claims_in(body, Lang::Js, "return  read(  key  ");

        let parameter = "class C { #read(value = read(  key  )) // prettier-ignore\n{} }";
        assert_output_after_claims_in(parameter, Lang::Js, "read(  key  )");

        let empty = "class C { #\\u0072ead() // prettier-ignore\n{} }";
        assert_output_after_claims_in(empty, Lang::Js, "#\\u0072ead");

        let ordinary = "class C { read() // prettier-ignore\n{ return  read(  key  ); } }";
        assert_output_after_claims_in(ordinary, Lang::Js, "return  read(  key  )");

        let typed = "class C { #read(): number // prettier-ignore\n{ return  read(  key  ); } }";
        assert_output_after_claims_in(typed, Lang::Ts, "return  read(  key  )");
    }

    #[test]
    fn rest_parameter_bindings() {
        let array = "class C { #read(... /* prettier-ignore */ [ first ,   second ]) {} }";
        assert_output_after_claims_in(array, Lang::Js, "first ,   second");

        let object =
            "class C { read(... /* prettier-ignore */ { /* inner */ field  : local }) {} }";
        assert_output_after_claims_in(object, Lang::Js, "field  : local");

        let typed = "class C { #read(... /* prettier-ignore */ [ first ,   second ]: Pair) {} }";
        assert_output_after_claims_in(typed, Lang::Ts, "first ,   second");
    }

    #[test]
    fn generic_parameter_boundaries() {
        let argument =
            "class C { #read<T> /* prettier-ignore */ (x = read( /* inner */ key  )) {} }";
        assert_output_after_claims_in(argument, Lang::Ts, " key  )");

        let generic =
            "class C { read<T  extends /* inner */ number> // prettier-ignore\n(x: T) {} }";
        assert_output_after_claims_in(generic, Lang::Ts, "T  extends");

        let empty = "class C { read<T  extends number> /* prettier-ignore */ () {} }";
        assert_output_after_claims_in(empty, Lang::Ts, "T  extends");

        let result =
            "class C { read<T>\n/* prettier-ignore */\n(): number  |  string { return 1; } }";
        assert_output_after_claims_in(result, Lang::Ts, "number  |  string");

        let body = "function read<T>\n/* prettier-ignore */\n() { return  call(  key  ); }";
        assert_output_after_claims_in(body, Lang::Ts, "return  call(  key  );");
    }

    #[test]
    fn verbatim_method_signatures() {
        let method = "class C { #read\n/* prettier-ignore */\n(x: number) { return  read( /* inner */ key  ); } }";
        assert_output_after_claims_in(method, Lang::Ts, "return  read(");

        let repeated = "class C { #read\n/* prettier-ignore */\n(x: number) { /* prettier-ignore */ return  read(  key  ); } }";
        assert_output_after_claims_in(repeated, Lang::Ts, "return  read(");

        let empty =
            "class C { read( /* prettier-ignore */ ) { return  read( /* inner */ key  ); } }";
        assert_output_after_claims_in(empty, Lang::Js, "return  read(");

        let function =
            "function read( /* prettier-ignore */ ) { return  call( /* inner */ key  ); }";
        assert_output_after_claims_in(function, Lang::Ts, "return  call(");
    }

    #[test]
    fn private_parameter_tails() {
        let method = "class C { #read(value\n/* prettier-ignore */\n) { return  read(  key  ); } }";
        assert_output_after_claims_in(method, Lang::Js, "return  read(  key  );");

        let rest = "class C { #read(...args\n/* prettier-ignore */\n) { return  args[  0 ]; } }";
        assert_output_after_claims_in(rest, Lang::Js, "return  args[  0 ];");

        let empty =
            "class C { #read(\n/* before */\n/* prettier-ignore */\n) { return  read(  key  ); } }";
        assert_output_after_claims_in(empty, Lang::Js, "return  read(  key  );");

        let inline = "class C { #read(value = read(  key  ) /* prettier-ignore */) {} }";
        assert_output_after_claims_in(inline, Lang::Js, "read(  key  )");
    }
}
