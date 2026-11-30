//! Shared parameter items retain real bindings and annotation wrappers.

use swc_next_ecma_ast::{
    Ast, BindingPattern, CommentKind, Expr, FormalParameter, FormalParameterItemData,
    FormalParameterPatternData, FormalParameterRest, FormalParameters, GetSpan, Span,
    TsConstructorType, TsFunctionType, TsThisParameter, TsType, TsTypeAnnotation, TsTypeData,
    TsTypeParameterDeclaration, TsTypePredicate, TsTypePredicateNameData,
};

use super::generics::TypeParameterContext;
use super::{
    Formatter, PreparedAnnotation, PreparedType, PreparedTypeParentheses, TypeBoundaryLayout,
    TypeContext, TypeContinuation, TypeGap, TypeLayout, TypeOutput,
};
use crate::formatter::bindings::{
    BindingGroup, DefaultCommentPlacement, DefaultOwner, InitializerLayout,
};
use crate::formatter::comments::{
    CommentBinding, CommentGap, CommentRunLayout, ExpressionTail, NodeHead,
};
use crate::formatter::expressions::ExpressionContext;
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lists::{
    DelimitedClose, FollowingItem, ListLayout, Separator, TrailingCommaPolicy,
};
use crate::formatter::parameters::RestParameterHead;
use crate::formatter::suppression::{ContentMode, DelimitedSuppression, SuppressionPosition};
use crate::{
    FormatError, TrailingCommas,
    document::{Fragment, RecordedGroup, Writer},
};

#[derive(Clone, Copy)]
pub(super) enum CallableType {
    Function(TsFunctionType),
    Constructor(TsConstructorType),
}

struct CallableParts {
    parameters: FormalParameters,
    this_parameter: Option<TsThisParameter>,
    type_parameters: Option<TsTypeParameterDeclaration>,
    return_type: TsTypeAnnotation,
}

impl CallableType {
    fn span(self, ast: &Ast<'_>) -> Span {
        match self {
            Self::Function(node) => node.span(ast),
            Self::Constructor(node) => node.span(ast),
        }
    }

    fn parts(self, ast: &Ast<'_>) -> CallableParts {
        match self {
            Self::Function(node) => CallableParts {
                parameters: node.params(ast),
                this_parameter: node.this_param(ast),
                type_parameters: node.type_parameters(ast),
                return_type: node.return_type(ast),
            },
            Self::Constructor(node) => CallableParts {
                parameters: node.params(ast),
                this_parameter: None,
                type_parameters: node.type_parameters(ast),
                return_type: node.return_type(ast),
            },
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::formatter) enum SignatureIncoming {
    Parameter(CallableParameter),
    Return(TsTypeAnnotation),
    Empty,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::formatter) enum CallableParameter {
    This(TsThisParameter),
    Formal(FormalParameter),
    Rest(FormalParameterRest),
}

impl CallableParameter {
    pub(in crate::formatter) fn span(self, ast: &Ast<'_>) -> Span {
        match self {
            Self::This(node) => node.span(ast),
            Self::Formal(node) => node.span(ast),
            Self::Rest(node) => node.span(ast),
        }
    }
}

pub(super) enum AnnotationContent {
    Wrapper(TsTypeAnnotation),
    Type(PreparedType),
}

struct PredicateBound<'ast> {
    content: AnnotationContent,
    prefix: TypeBoundaryLayout<'ast>,
}

pub(in crate::formatter) struct SignatureReturn<'ast> {
    pub(super) content: AnnotationContent,
    prefix: TypeBoundaryLayout<'ast>,
    pub(in crate::formatter) preceding_mode: ContentMode,
    delimiter: SignatureReturnDelimiter,
}

enum FunctionReturnContent<'ast> {
    Annotation(AnnotationContent),
    Parenthesized(PreparedTypeParentheses<'ast>),
}

pub(in crate::formatter) struct FunctionReturn<'ast> {
    content: FunctionReturnContent<'ast>,
    prefix: TypeBoundaryLayout<'ast>,
    delimiter: SignatureReturnDelimiter,
}

impl FunctionReturn<'_> {
    fn has_object_type(&self) -> bool {
        matches!(
            &self.content,
            FunctionReturnContent::Annotation(AnnotationContent::Type(node))
                if matches!(node.data, TsTypeData::TsTypeLiteral(_) | TsTypeData::TsMappedType(_))
        )
    }
}

pub(in crate::formatter) enum SignatureReturnBody<'ast> {
    Off,
    Observe,
    Recorded(Fragment<'ast>),
}

#[derive(Default)]
pub(in crate::formatter) struct SignatureResultLayout {
    pub(super) grouped: bool,
    pub(super) continuation_width: usize,
}

pub(in crate::formatter) struct RecordedSignature<'ast> {
    parameters: RecordedGroup<'ast>,
    result: Fragment<'ast>,
    independent_parameters: bool,
}

impl<'ast> RecordedSignature<'ast> {
    pub(in crate::formatter) fn write(self, writer: &mut Writer<'ast>) {
        writer.write_fragment(if self.independent_parameters {
            self.parameters.grouped()
        } else {
            self.parameters.contents()
        });
        writer.write_fragment(self.result);
    }
}

#[derive(Clone, Copy)]
pub(in crate::formatter) enum SignatureReturnDelimiter {
    Arrow,
    Colon,
}

#[derive(Clone, Copy)]
pub(in crate::formatter) enum SignatureParameterLayout {
    Shared,
    Independent,
    Forced,
    /// An exterior lint suffix covers the end of a multiline signature.
    CoveredLine(u32),
}

#[derive(Clone, Copy)]
pub(in crate::formatter) enum SignatureParameterHug {
    Pattern,
    Object,
    Type,
}

pub(in crate::formatter) enum SignatureGenerics<'ast> {
    InHeader(TsTypeParameterDeclaration),
    WithParameters {
        node: TsTypeParameterDeclaration,
        mode: ContentMode,
        following: TypeGap<'ast>,
    },
}

impl SignatureGenerics<'_> {
    fn node(&self) -> TsTypeParameterDeclaration {
        match self {
            Self::InHeader(node) | Self::WithParameters { node, .. } => *node,
        }
    }
}

pub(in crate::formatter) enum SignatureReturnEolTarget<'mode> {
    Parameter,
    Header(&'mode mut ContentMode),
    Annotation,
}

impl SignatureReturnDelimiter {
    fn token(self) -> &'static str {
        match self {
            Self::Arrow => "=>",
            Self::Colon => ":",
        }
    }
}

enum CallableHead<'ast> {
    Function,
    Constructor { abstract_gap: Option<TypeGap<'ast>> },
}

#[derive(Clone, Copy)]
enum CallableIncomingOwner {
    Parameter(CallableParameter),
    Return(TsTypeAnnotation),
}

struct CallableTerminal {
    parameter: CallableParameter,
    closing: LineConstraint,
}

#[derive(Clone, Copy)]
struct IncomingParameterHead {
    packet: Span,
    target_start: u32,
}

pub(in crate::formatter) struct CallableParameters {
    node: FormalParameters,
    this_parameter: Option<TsThisParameter>,
    count: usize,
    hug: Option<SignatureParameterHug>,
    pub(in crate::formatter) source_head: Option<CallableParameter>,
    suppressed_tail: Option<CallableParameter>,
    terminal: Option<CallableTerminal>,
    incoming_head: Option<IncomingParameterHead>,
}

impl CallableParameters {
    pub(in crate::formatter) fn has_parameters(&self) -> bool {
        self.count != 0
    }

    pub(in crate::formatter) fn count(&self) -> usize {
        self.count
    }
}

enum ParameterBinding<'ast> {
    Pattern {
        node: BindingPattern,
        mode: ContentMode,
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
    annotation_layout: TypeLayout,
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

pub(in crate::formatter) struct PreparedParameterItem<'ast>(ParameterItemState<'ast>);

impl PreparedParameterItem<'_> {
    pub(in crate::formatter) fn is_source(&self) -> bool {
        matches!(self.0, ParameterItemState::Source(_))
    }

    pub(in crate::formatter) fn has_binding_head(&self) -> bool {
        matches!(self.0, ParameterItemState::Default { head: Some(_), .. })
    }

    pub(in crate::formatter) fn share_signature_group(
        mut self,
        hug: SignatureParameterHug,
    ) -> Self {
        if let ParameterItemState::Formatted(left) = &mut self.0 {
            if matches!(hug, SignatureParameterHug::Object)
                && let ParameterBinding::Pattern {
                    node,
                    mode: ContentMode::Formatted,
                } = &left.binding
            {
                left.binding = ParameterBinding::SignatureObject(*node);
            }
            if let Some(annotation) = &left.annotation
                && matches!(&annotation.content, super::AnnotationContent::Formatted(_))
            {
                left.annotation_layout = TypeLayout::SignatureParameter;
            }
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

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter) fn signature_incoming(
        &self,
        parameters: &CallableParameters,
        result: Option<TsTypeAnnotation>,
        selected: &mut Option<SignatureIncoming>,
    ) -> Result<SignatureIncoming, FormatError> {
        if let Some(owner) = *selected {
            return Ok(owner);
        }
        let owner = if let Some(first) = self.first_callable_parameter(parameters)? {
            SignatureIncoming::Parameter(first)
        } else if let Some(annotation) = result {
            SignatureIncoming::Return(annotation)
        } else {
            SignatureIncoming::Empty
        };
        *selected = Some(owner);
        Ok(owner)
    }

    pub(super) fn format_callable_type(
        &mut self,
        node: CallableType,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let parts = node.parts(ast);
        let parameters_span = parts.parameters.span(ast);
        let mut parameters = self.callable_parameters(parts.parameters, parts.this_parameter);
        if self.has_suppression
            && !parameters.has_parameters()
            && self.source_content_mode(parameters_span) == ContentMode::Verbatim
        {
            self.format_verbatim(span, writer)?;
            return Ok(TypeOutput::copied(parts.return_type.type_annotation(ast)));
        }
        let head_end = parts
            .type_parameters
            .map_or(parameters_span.start, |node| node.span(ast).start);
        let mut generic_mode = ContentMode::Formatted;
        let mut incoming = None;
        let (head, prefix_end) = match node {
            CallableType::Function(_) => (CallableHead::Function, span.start),
            CallableType::Constructor(constructor) => {
                let start = span.start;
                let gap = Span::new(start, head_end);
                let Some(keyword) = self.find_source_token(gap, "new") else {
                    return Err(self.unsupported("constructor type keyword", constructor));
                };
                let abstract_gap = if constructor.r#abstract(ast) {
                    let gap = Span::new(start + 8, keyword);
                    let source = self.has_suppression
                        && self.source_content_mode(gap) == ContentMode::Verbatim;
                    if source {
                        if parts.type_parameters.is_some() {
                            generic_mode = ContentMode::Verbatim;
                        } else {
                            self.select_callable_incoming(
                                &parameters,
                                parts.return_type,
                                &mut incoming,
                            )?;
                        }
                    }
                    Some(self.prepare_type_gap(gap, source))
                } else {
                    None
                };
                (CallableHead::Constructor { abstract_gap }, keyword + 3)
            }
        };
        let head_gap = Span::new(prefix_end, head_end);
        let head_source =
            self.has_suppression && self.source_content_mode(head_gap) == ContentMode::Verbatim;
        if head_source {
            if parts.type_parameters.is_some() {
                generic_mode = ContentMode::Verbatim;
            } else {
                self.select_callable_incoming(&parameters, parts.return_type, &mut incoming)?;
            }
        }
        let relocated = !head_source
            && head_end == parameters_span.start
            && matches!(head, CallableHead::Constructor { .. })
            && self.prepare_incoming_parameter_head(&mut parameters, head_gap)?;
        let prefix = self.prepare_type_gap(
            if relocated {
                Span::new(head_gap.end, head_gap.end)
            } else {
                head_gap
            },
            head_source,
        );
        let generic_tail = parts
            .type_parameters
            .map(|generic| {
                let gap = Span::new(generic.span(ast).end, parameters_span.start);
                let source = self.source_content_mode(gap) == ContentMode::Verbatim;
                if source {
                    let comments = self.source_comments_in_range(gap);
                    for (_, position) in self.suppressed_comment_runs(comments, gap.end) {
                        if matches!(position, SuppressionPosition::EndOfLine) {
                            generic_mode = ContentMode::Verbatim;
                        } else {
                            self.select_callable_incoming(
                                &parameters,
                                parts.return_type,
                                &mut incoming,
                            )?;
                        }
                    }
                }
                let following = if matches!(head, CallableHead::Function) {
                    self.prepare_bodyless_parameter_gap(&mut parameters, gap, source)?
                } else {
                    self.prepare_type_gap(gap, source)
                };
                Ok((generic, following))
            })
            .transpose()?;
        let source_return = match incoming {
            Some(CallableIncomingOwner::Parameter(parameter)) => {
                parameters.source_head = Some(parameter);
                None
            }
            Some(CallableIncomingOwner::Return(annotation)) => Some(annotation),
            None => None,
        };
        let eol_target = if parameters.has_parameters() {
            SignatureReturnEolTarget::Parameter
        } else {
            SignatureReturnEolTarget::Annotation
        };
        let return_type = self.prepare_signature_return(
            parameters_span.end,
            eol_target,
            parts.return_type,
            source_return,
            SignatureReturnDelimiter::Arrow,
        );
        self.prepare_callable_parameter_tail(&mut parameters, return_type.preceding_mode)?;
        let generics = generic_tail.map(|(node, following)| SignatureGenerics::WithParameters {
            node,
            mode: generic_mode,
            following,
        });
        let continuation_width = self
            .callable_type_continuation
            .filter(|&(owner, _)| owner == span)
            .map_or(0, |(_, width)| width);
        writer.group(false, |writer| {
            if let CallableHead::Constructor { abstract_gap } = head {
                if let Some(gap) = abstract_gap {
                    writer.text("abstract");
                    self.format_type_gap(gap, FlatSeparator::Space, writer)?;
                }
                writer.text("new");
                self.format_type_gap(prefix, FlatSeparator::Space, writer)?;
            } else {
                self.format_type_gap(prefix, FlatSeparator::Empty, writer)?;
            }
            self.format_callable_signature_contents(
                parameters,
                Some(return_type),
                generics,
                SignatureResultLayout {
                    grouped: false,
                    continuation_width,
                },
                writer,
            )
        })
    }

    pub(in crate::formatter) fn callable_parameters(
        &self,
        node: FormalParameters,
        this_parameter: Option<TsThisParameter>,
    ) -> CallableParameters {
        let count = node.items(self.ast).len()
            + usize::from(this_parameter.is_some())
            + usize::from(node.rest(self.ast).is_some());
        let hug = if count == 1 {
            let parameter = if let Some(this) = this_parameter {
                Some(CallableParameter::This(this))
            } else {
                node.items(self.ast).iter().next().and_then(|id| {
                    match self
                        .ast
                        .formal_parameter_item_data(self.ast.get_node_in_sub_range(id))
                    {
                        FormalParameterItemData::FormalParameter(parameter) => {
                            Some(CallableParameter::Formal(parameter))
                        }
                        FormalParameterItemData::TsParameterProperty(_) => None,
                    }
                })
            };
            parameter
                .and_then(|parameter| self.callable_parameter_hug(parameter, node.span(self.ast)))
        } else {
            None
        };
        CallableParameters {
            node,
            this_parameter,
            count,
            hug,
            source_head: None,
            suppressed_tail: None,
            terminal: None,
            incoming_head: None,
        }
    }

    pub(in crate::formatter) fn callable_parameter_hug(
        &self,
        parameter: CallableParameter,
        envelope: Span,
    ) -> Option<SignatureParameterHug> {
        let ast = self.ast;
        let (hug, start) = match parameter {
            CallableParameter::Formal(node) => {
                if !node.decorators(ast).is_empty() {
                    return None;
                }
                let pattern = node.pattern(ast);
                if self.empty_binding_has_line_comment(pattern.into()) {
                    return None;
                }
                let initializer = node.initializer(ast);
                if initializer.is_some_and(|expression| match self.expression_data(expression) {
                    swc_next_ecma_ast::ExprData::IdentifierReference(_) => false,
                    swc_next_ecma_ast::ExprData::ArrayExpression(array) => {
                        !array.elements(ast).is_empty()
                    }
                    swc_next_ecma_ast::ExprData::ObjectExpression(object) => {
                        !object.properties(ast).is_empty()
                    }
                    _ => true,
                }) {
                    return None;
                }
                let hug = match ast.formal_parameter_pattern_data(pattern) {
                    FormalParameterPatternData::ObjectPattern(_) if initializer.is_none() => {
                        SignatureParameterHug::Object
                    }
                    FormalParameterPatternData::ObjectPattern(_)
                    | FormalParameterPatternData::ArrayPattern(_) => SignatureParameterHug::Pattern,
                    FormalParameterPatternData::BindingIdentifier(_) if initializer.is_none() => {
                        let annotation = node.type_annotation(ast)?;
                        let type_node = annotation.type_annotation(ast);
                        if !self.parameter_has_object_type(type_node)
                            || self.source_has_comment_in_range(Span::new(
                                pattern.span(ast).end,
                                type_node.span(ast).start,
                            ))
                        {
                            return None;
                        }
                        SignatureParameterHug::Type
                    }
                    _ => return None,
                };
                (hug, pattern.span(ast).start)
            }
            CallableParameter::This(node) => {
                let annotation = node.type_annotation(ast)?;
                let type_node = annotation.type_annotation(ast);
                if !self.parameter_has_object_type(type_node)
                    || self.source_has_comment_in_range(Span::new(
                        node.span(ast).start + 4,
                        type_node.span(ast).start,
                    ))
                {
                    return None;
                }
                (SignatureParameterHug::Type, node.span(ast).start)
            }
            CallableParameter::Rest(_) => return None,
        };
        if self.diagnostic_range_is_sensitive(envelope) {
            return None;
        }
        if self.source_has_comment_in_range(Span::new(envelope.start, start))
            || self.source_has_comment_in_range(Span::new(parameter.span(ast).end, envelope.end))
        {
            return None;
        }
        Some(hug)
    }

    fn parameter_has_object_type(&self, mut node: TsType) -> bool {
        loop {
            match self.ast.ts_type_data(node) {
                TsTypeData::TsTypeLiteral(_) | TsTypeData::TsMappedType(_) => return true,
                TsTypeData::TsParenthesizedType(parentheses) => {
                    node = parentheses.type_annotation(self.ast)
                }
                _ => return false,
            }
        }
    }

    pub(super) fn first_callable_parameter(
        &self,
        parameters: &CallableParameters,
    ) -> Result<Option<CallableParameter>, FormatError> {
        let ast = self.ast;
        let first = if let Some(this) = parameters.this_parameter {
            Some(CallableParameter::This(this))
        } else if let Some(id) = parameters.node.items(ast).iter().next() {
            let item = ast.get_node_in_sub_range(id);
            match ast.formal_parameter_item_data(item) {
                FormalParameterItemData::FormalParameter(parameter) => {
                    Some(CallableParameter::Formal(parameter))
                }
                FormalParameterItemData::TsParameterProperty(_) => {
                    return Err(self.unsupported("callable type parameter property", item));
                }
            }
        } else {
            parameters.node.rest(ast).map(CallableParameter::Rest)
        };
        Ok(first)
    }

    pub(in crate::formatter) fn prepare_bodyless_parameter_gap(
        &self,
        parameters: &mut CallableParameters,
        gap: Span,
        source: bool,
    ) -> Result<TypeGap<'ast>, FormatError> {
        let comments = self.source_comments_in_range(gap);
        let relocated = !source
            && !comments.is_empty()
            && comments
                .iter()
                .all(|comment| comment.kind == CommentKind::Block)
            && self.line_breaks(gap.start, gap.end) == 0
            && self.prepare_incoming_parameter_head(parameters, gap)?;
        Ok(self.prepare_type_gap(
            if relocated {
                Span::new(gap.end, gap.end)
            } else {
                gap
            },
            source,
        ))
    }

    /// The real first parameter owns an ordinary packet immediately before its opener.
    /// An empty frame has no such target, and its existing inner packet stays ordered.
    pub(super) fn prepare_incoming_parameter_head(
        &self,
        parameters: &mut CallableParameters,
        packet: Span,
    ) -> Result<bool, FormatError> {
        let comments = self.source_comments_in_range(packet);
        if comments.is_empty()
            || !self
                .comment_binding(comments, packet, None)
                .allows_relocation(None)
        {
            return Ok(false);
        }
        let Some(first) = self.first_callable_parameter(parameters)? else {
            return Ok(false);
        };
        let target = first.span(self.ast);
        let leading = Span::new(parameters.node.span(self.ast).start + 1, target.start);
        if !self
            .comment_binding(
                self.source_comments_in_range(leading),
                leading,
                Some(target),
            )
            .allows_relocation(Some(target))
        {
            return Ok(false);
        }
        parameters.incoming_head = Some(IncomingParameterHead {
            packet,
            target_start: target.start,
        });
        parameters.hug = None;
        Ok(true)
    }

    pub(in crate::formatter) fn prepare_callable_parameter_tail(
        &self,
        parameters: &mut CallableParameters,
        preceding_mode: ContentMode,
    ) -> Result<(), FormatError> {
        if !self.has_suppression {
            return Ok(());
        }
        let ast = self.ast;
        let parameters_span = parameters.node.span(ast);
        let content = Span::new(parameters_span.start + 1, parameters_span.end - 1);
        let candidate = self.source_content_mode(content) == ContentMode::Verbatim;
        if candidate || preceding_mode == ContentMode::Verbatim {
            let last = self.last_callable_parameter(parameters)?;
            if preceding_mode == ContentMode::Verbatim {
                parameters.suppressed_tail = last;
            }
            if let Some(last) = last {
                let end = last.span(ast).end;
                let comments = self.source_comments_in_range(Span::new(end, content.end));
                if self.content_mode(comments) == ContentMode::Verbatim {
                    parameters.suppressed_tail = Some(last);
                    let last_end = comments.last().map_or(end, |comment| comment.span.end);
                    parameters.terminal = Some(CallableTerminal {
                        parameter: last,
                        closing: self.source_line_constraint(last_end, content.end),
                    });
                }
            }
        }
        Ok(())
    }

    fn select_callable_incoming(
        &self,
        parameters: &CallableParameters,
        annotation: TsTypeAnnotation,
        owner: &mut Option<CallableIncomingOwner>,
    ) -> Result<(), FormatError> {
        if owner.is_some() {
            return Ok(());
        }
        let first = self.first_callable_parameter(parameters)?;
        *owner = Some(first.map_or(
            CallableIncomingOwner::Return(annotation),
            CallableIncomingOwner::Parameter,
        ));
        Ok(())
    }

    pub(in crate::formatter) fn prepare_signature_return(
        &self,
        preceding_end: u32,
        mut eol_target: SignatureReturnEolTarget<'_>,
        annotation: TsTypeAnnotation,
        source_return: Option<TsTypeAnnotation>,
        delimiter: SignatureReturnDelimiter,
    ) -> SignatureReturn<'ast> {
        let ast = self.ast;
        let delimiter_start = annotation.span(ast).start;
        let before = self.source_comments_in_range(Span::new(preceding_end, delimiter_start));
        let mut preceding_mode = ContentMode::Formatted;
        let mut source_before = false;
        let mut wrapper_mode =
            source_return.map_or(ContentMode::Formatted, |_| ContentMode::Verbatim);
        if self.has_suppression && self.content_mode(before) == ContentMode::Verbatim {
            for (_, position) in self.suppressed_comment_runs(before, delimiter_start) {
                if matches!(position, SuppressionPosition::EndOfLine) {
                    match &mut eol_target {
                        SignatureReturnEolTarget::Parameter => {
                            preceding_mode = ContentMode::Verbatim;
                            source_before = true;
                        }
                        SignatureReturnEolTarget::Header(mode) => {
                            **mode = ContentMode::Verbatim;
                            source_before = true;
                        }
                        SignatureReturnEolTarget::Annotation => {
                            wrapper_mode = ContentMode::Verbatim;
                        }
                    }
                } else {
                    wrapper_mode = ContentMode::Verbatim;
                }
            }
        }
        if wrapper_mode == ContentMode::Verbatim {
            return SignatureReturn {
                content: AnnotationContent::Wrapper(source_return.unwrap_or(annotation)),
                prefix: TypeBoundaryLayout::Source(Span::new(preceding_end, delimiter_start)),
                preceding_mode,
                delimiter,
            };
        }
        let mut node = self.prepare_type(annotation.type_annotation(ast), ContentMode::Formatted);
        let type_start = node.node.span(ast).start;
        let after = self.source_comments_in_range(Span::new(
            delimiter_start + delimiter.token().len() as u32,
            type_start,
        ));
        self.select_type_head_comments(&mut node, after, type_start);
        let prefix = if source_before || node.source_owner.is_some() {
            TypeBoundaryLayout::Source(Span::new(preceding_end, type_start))
        } else {
            TypeBoundaryLayout::Formatted {
                before: self.prepare_comment_boundary(before, preceding_end, delimiter_start),
                after: self.prepare_comment_boundary(
                    after,
                    delimiter_start + delimiter.token().len() as u32,
                    type_start,
                ),
            }
        };
        SignatureReturn {
            content: AnnotationContent::Type(node),
            prefix,
            preceding_mode,
            delimiter,
        }
    }

    pub(in crate::formatter) fn prepare_function_return(
        &self,
        result: SignatureReturn<'ast>,
    ) -> FunctionReturn<'ast> {
        let content = match result.content {
            AnnotationContent::Wrapper(annotation) => {
                FunctionReturnContent::Annotation(AnnotationContent::Wrapper(annotation))
            }
            AnnotationContent::Type(node) => self.prepare_function_return_type(node),
        };
        FunctionReturn {
            content,
            prefix: result.prefix,
            delimiter: result.delimiter,
        }
    }

    fn prepare_function_return_type(&self, mut node: PreparedType) -> FunctionReturnContent<'ast> {
        while node.source_owner != Some(node.node) {
            let swc_next_ecma_ast::TsTypeData::TsParenthesizedType(parentheses) = node.data else {
                break;
            };
            let parentheses = self.prepare_type_parentheses(
                parentheses,
                node.source_owner,
                node.source_head,
                TypeContext::Root,
            );
            if parentheses.retained {
                return FunctionReturnContent::Parenthesized(parentheses);
            }
            node = parentheses.child;
        }
        FunctionReturnContent::Annotation(AnnotationContent::Type(node))
    }

    fn format_function_return_output(
        &mut self,
        result: FunctionReturn<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.format_function_return_with_context(result, TypeContext::Root, None, writer)
    }

    pub(in crate::formatter) fn format_function_return_before_body_output(
        &mut self,
        result: FunctionReturn<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.format_function_return_with_context(
            result,
            TypeContext::BeforeFunctionBody,
            Some(TypeContinuation::Body),
            writer,
        )
    }

    pub(in crate::formatter) fn format_signature_return(
        &mut self,
        result: SignatureReturn<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.format_signature_return_at_continuation(result, TypeContext::Root, None, writer)
    }

    pub(in crate::formatter) fn format_arrow_return(
        &mut self,
        result: SignatureReturn<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_signature_return_at_continuation(
            result,
            TypeContext::ArrowReturn,
            Some(TypeContinuation::Arrow),
            writer,
        )
        .map(|output| output.pending)
    }

    fn format_signature_return_at_continuation(
        &mut self,
        result: SignatureReturn<'ast>,
        context: TypeContext,
        continuation: Option<TypeContinuation>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        self.format_function_return_with_context(
            FunctionReturn {
                content: FunctionReturnContent::Annotation(result.content),
                prefix: result.prefix,
                delimiter: result.delimiter,
            },
            context,
            continuation,
            writer,
        )
    }

    pub(in crate::formatter) fn format_signature_return_before_body(
        &mut self,
        result: SignatureReturn<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_signature_return_at_continuation(
            result,
            TypeContext::BeforeFunctionBody,
            Some(TypeContinuation::Body),
            writer,
        )
        .map(|output| output.pending)
    }

    pub(in crate::formatter) fn signature_parameters_can_group(
        &self,
        has_single_parameter: bool,
        generics: Option<TsTypeParameterDeclaration>,
        result: Option<&SignatureReturn<'ast>>,
    ) -> bool {
        if !has_single_parameter {
            return false;
        }
        let Some(result) = result else {
            return false;
        };
        if let AnnotationContent::Type(node) = &result.content
            && node.source_owner.is_none()
            && let TypeBoundaryLayout::Formatted { before, after } = &result.prefix
            && before.is_empty()
            && after.is_empty()
            && !before.gap().requires_line()
            && !after.gap().requires_line()
        {
            let simple = match node.data {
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
                | TsTypeData::TsThisType(_) => true,
                TsTypeData::TsTypeReference(reference) => {
                    reference.type_arguments(self.ast).is_none()
                        && !self.source_has_comment_in_range(reference.span(self.ast))
                }
                _ => false,
            };
            if simple {
                return false;
            }
        }
        let Some(generics) = generics else {
            return true;
        };
        let parameters = generics.params(self.ast);
        if parameters.len() > 1 {
            return false;
        }
        parameters.iter().next().is_none_or(|id| {
            let parameter = self.ast.get_node_in_sub_range(id);
            parameter.constraint(self.ast).is_none() && parameter.default(self.ast).is_none()
        })
    }

    pub(in crate::formatter) fn format_callable_signature_contents(
        &mut self,
        parameters: CallableParameters,
        result: Option<SignatureReturn<'ast>>,
        generics: Option<SignatureGenerics<'ast>>,
        result_layout: SignatureResultLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        if self.signature_parameters_can_group(
            parameters.count() == 1,
            generics.as_ref().map(SignatureGenerics::node),
            result.as_ref(),
        ) && let Some(result) = result
        {
            let (parameters, ()) = writer.record_group_with_value(|writer| {
                self.format_callable_signature_parameters(parameters, generics, writer)
            })?;
            let result = self.prepare_function_return(result);
            let (signature, output) = self.record_signature(
                parameters,
                result,
                result_layout.continuation_width,
                writer,
                |formatter, result, writer| {
                    if result_layout.grouped {
                        writer.group(false, |writer| {
                            formatter.format_function_return_output(result, writer)
                        })
                    } else {
                        formatter.format_function_return_output(result, writer)
                    }
                },
            )?;
            signature.write(writer);
            return Ok(output);
        }
        if result
            .as_ref()
            .is_some_and(|result| result.preceding_mode == ContentMode::Verbatim)
        {
            writer.group(false, |writer| {
                self.format_callable_signature_parameters(parameters, generics, writer)
            })?;
        } else {
            self.format_callable_signature_parameters(parameters, generics, writer)?;
        }
        match result {
            Some(result) if result_layout.grouped => {
                writer.group(false, |writer| self.format_signature_return(result, writer))
            }
            Some(result) => self.format_signature_return(result, writer),
            None => Ok(TypeOutput::closed()),
        }
    }

    pub(in crate::formatter) fn record_signature<T>(
        &mut self,
        parameters: RecordedGroup<'ast>,
        result: FunctionReturn<'ast>,
        continuation_width: usize,
        writer: &mut Writer<'ast>,
        write: impl FnOnce(&mut Self, FunctionReturn<'ast>, &mut Writer<'ast>) -> Result<T, FormatError>,
    ) -> Result<(RecordedSignature<'ast>, T), FormatError> {
        let object_return = result.has_object_type();
        let observation = if object_return {
            SignatureReturnBody::Off
        } else {
            SignatureReturnBody::Observe
        };
        let outer = std::mem::replace(&mut self.signature_return_body, observation);
        let recorded = writer.record_with_value(|writer| write(self, result, writer));
        let observed = std::mem::replace(&mut self.signature_return_body, outer);
        let (doc, output) = recorded?;
        // A type body preserves a printed break after its opening brace on
        // the next pass. Give the parameters their own group whenever the
        // body already expands or could not stay flat even after a broken `)`.
        let independent_parameters = object_return
            || doc.preferred_breaks()
            || match observed {
                SignatureReturnBody::Recorded(body) => body.try_flat().is_some_and(|flat| {
                    writer.flat_child_line_exceeds_width(
                        parameters,
                        doc,
                        flat,
                        ")".len(),
                        continuation_width,
                        self.options.into(),
                    )
                }),
                _ => false,
            };
        Ok((
            RecordedSignature {
                parameters,
                result: doc,
                independent_parameters,
            },
            output,
        ))
    }

    pub(super) fn format_observed_return_body(
        &mut self,
        span: Span,
        writer: &mut Writer<'ast>,
        write: impl FnOnce(&mut Self, &mut Writer<'ast>) -> Result<TypeOutput<'ast>, FormatError>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        if !matches!(self.signature_return_body, SignatureReturnBody::Observe)
            || self.diagnostic_range_is_sensitive(span)
        {
            return write(self, writer);
        }
        self.signature_return_body = SignatureReturnBody::Off;
        let (body, output) = writer.record_with_value(|writer| write(self, writer))?;
        self.signature_return_body = SignatureReturnBody::Recorded(body);
        writer.write_fragment(body);
        Ok(output)
    }

    fn format_callable_signature_parameters(
        &mut self,
        parameters: CallableParameters,
        generics: Option<SignatureGenerics<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if let Some(SignatureGenerics::WithParameters {
            node,
            mode,
            following,
        }) = generics
        {
            self.format_type_parameters(node, TypeParameterContext::Callable, mode, writer)?;
            self.format_type_gap(following, FlatSeparator::Empty, writer)?;
        }
        self.format_callable_parameters(parameters, writer)
    }

    fn format_function_return_with_context(
        &mut self,
        result: FunctionReturn<'ast>,
        context: TypeContext,
        continuation: Option<TypeContinuation>,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let layout = match result.prefix {
            TypeBoundaryLayout::Source(gap) => {
                self.format_verbatim_with_comments(
                    gap,
                    self.source_comments_in_range(gap),
                    writer,
                )?;
                TypeLayout::OpeningProvided
            }
            TypeBoundaryLayout::Formatted { before, after } => {
                let before = before.pending(&self.comments);
                match result.delimiter {
                    SignatureReturnDelimiter::Colon => {
                        self.format_annotation_colon(&before, writer)?;
                    }
                    SignatureReturnDelimiter::Arrow => {
                        self.format_comment_boundary(&before, writer)?;
                        before
                            .line_constraint()
                            .write(writer, FlatSeparator::Space, Writer::space);
                        writer.text("=>");
                    }
                }
                if let FunctionReturnContent::Annotation(AnnotationContent::Type(node)) =
                    &result.content
                    && let Some(opening) =
                        self.union_opening_line(*node, after.gap(), after.comments())
                {
                    return self.format_union_on_opening_line(
                        *node,
                        context,
                        continuation,
                        opening,
                        writer,
                    );
                }
                let after = after.pending(&self.comments);
                if let FunctionReturnContent::Annotation(AnnotationContent::Type(node)) =
                    &result.content
                {
                    let span = node.node.span(self.ast);
                    let continuation_layout = continuation.map(|continuation| {
                        self.type_layout_at_continuation(span, TypeLayout::Root, continuation)
                    });
                    let inline_line_comment =
                        matches!(result.delimiter, SignatureReturnDelimiter::Colon)
                            && after
                                .comments()
                                .first()
                                .is_some_and(|comment| comment.kind == CommentKind::Line)
                            && after.comments().iter().all(|&comment| {
                                comment.kind == CommentKind::Line
                                    && self.comment_roles(comment).is_empty()
                            })
                            && matches!(
                                self.comment_boundary_binding(&after, span),
                                CommentBinding::Unbound
                            )
                            && !self.diagnostic_range_is_sensitive(Span::new(
                                after.source_end(),
                                span.end,
                            ))
                            && !self.type_uses_comment_head(*node);
                    if inline_line_comment
                        && continuation_layout != Some(TypeLayout::ContinuationRoot)
                    {
                        self.comments.claim(after.comments())?;
                        let (content, output) = writer.record_with_value(|writer| {
                            self.format_prepared_type_body(*node, context, TypeLayout::Root, writer)
                        })?;
                        // A neutral type has no layout-dependent breaks; moving an
                        // unbound line packet cannot change its break ownership.
                        if content.try_neutral().is_some() {
                            writer.space();
                            self.format_comment_run(
                                after.comments(),
                                CommentRunLayout::FlatLeading(span.start),
                                writer,
                            )?;
                        } else {
                            self.format_comment_run(
                                after.comments(),
                                CommentRunLayout::SourceAfter(after.source_end()),
                                writer,
                            )?;
                            after.line_constraint().write(
                                writer,
                                FlatSeparator::Space,
                                Writer::space,
                            );
                        }
                        writer.write_fragment(content);
                        return Ok(output);
                    }
                    if let (Some(continuation), Some(layout)) = (continuation, continuation_layout)
                        && (after.is_empty() || layout == TypeLayout::ContinuationRoot)
                    {
                        self.format_type_comment_gap(&after, FlatSeparator::Space, writer)?;
                        return self.format_type_body_at_continuation(
                            span,
                            continuation,
                            writer,
                            |formatter, writer| {
                                formatter.format_prepared_type_body(*node, context, layout, writer)
                            },
                        );
                    }
                    return self.format_prepared_type_after_comments_body(
                        *node,
                        context,
                        &after,
                        TypeLayout::Root,
                        writer,
                    );
                }
                if let FunctionReturnContent::Parenthesized(parentheses) = result.content {
                    if matches!(continuation, Some(TypeContinuation::Body))
                        && after.is_empty()
                        && matches!(after.gap(), CommentGap::Source(LineConstraint::NewLine(_)))
                        && self.union_has_clear_opening(parentheses.child)
                    {
                        // A continued return union starts at the same indent
                        // whether its pair is generated or already in the source.
                        return writer.indent(|writer| {
                            self.format_prepared_parentheses_after_comments_body(
                                parentheses,
                                &after,
                                context,
                                TypeLayout::Root,
                                writer,
                            )
                        });
                    }
                    return self.format_prepared_parentheses_after_comments_body(
                        parentheses,
                        &after,
                        context,
                        TypeLayout::Root,
                        writer,
                    );
                }
                self.format_type_comment_gap(&after, FlatSeparator::Space, writer)?;
                TypeLayout::Root
            }
        };
        match result.content {
            FunctionReturnContent::Annotation(AnnotationContent::Wrapper(annotation)) => {
                self.format_copied_annotation(annotation, writer)
            }
            FunctionReturnContent::Annotation(AnnotationContent::Type(node)) => {
                self.format_prepared_type_body(node, context, layout, writer)
            }
            FunctionReturnContent::Parenthesized(parentheses) => {
                self.format_prepared_type_parentheses_body(parentheses, context, layout, writer)
            }
        }
    }

    fn format_annotation_owner_body(
        &mut self,
        content: AnnotationContent,
        context: TypeContext,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        match content {
            AnnotationContent::Wrapper(annotation) => {
                self.format_copied_annotation(annotation, writer)
            }
            AnnotationContent::Type(node) => {
                self.format_prepared_type_body(node, context, TypeLayout::Root, writer)
            }
        }
    }

    fn format_copied_annotation(
        &mut self,
        annotation: TsTypeAnnotation,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let span = annotation.span(self.ast);
        self.format_verbatim_with_comments(span, self.source_comments_in_range(span), writer)?;
        Ok(TypeOutput::copied(annotation.type_annotation(self.ast)))
    }

    fn last_callable_parameter(
        &self,
        parameters: &CallableParameters,
    ) -> Result<Option<CallableParameter>, FormatError> {
        let ast = self.ast;
        if let Some(rest) = parameters.node.rest(ast) {
            return Ok(Some(CallableParameter::Rest(rest)));
        }
        if let Some(id) = parameters.node.items(ast).iter().next_back() {
            let item = ast.get_node_in_sub_range(id);
            return match ast.formal_parameter_item_data(item) {
                FormalParameterItemData::FormalParameter(node) => {
                    Ok(Some(CallableParameter::Formal(node)))
                }
                FormalParameterItemData::TsParameterProperty(_) => {
                    Err(self.unsupported("callable type parameter property", item))
                }
            };
        }
        Ok(parameters.this_parameter.map(CallableParameter::This))
    }

    pub(super) fn format_callable_parameters(
        &mut self,
        parameters: CallableParameters,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let span = parameters.node.span(ast);
        let content = Span::new(span.start + 1, span.end - 1);
        let sensitive_content = self.diagnostic_range_is_sensitive(content);
        let last = if sensitive_content {
            self.last_callable_parameter(&parameters)?
        } else {
            None
        };
        let closing = if sensitive_content {
            DelimitedClose::SourceComma(self.terminal_close_boundary(content, || {
                last.map(|last| (last.span(ast), content.start))
            }))
        } else {
            DelimitedClose::Source
        };
        let has_parameters = parameters.has_parameters();
        let hug = parameters
            .hug
            .filter(|_| parameters.source_head.is_none() && parameters.suppressed_tail.is_none());
        let members = parameters
            .this_parameter
            .into_iter()
            .map(|node| Ok(CallableParameter::This(node)))
            .chain(parameters.node.items(ast).iter().map(|id| {
                let item = ast.get_node_in_sub_range(id);
                match ast.formal_parameter_item_data(item) {
                    FormalParameterItemData::FormalParameter(node) => {
                        Ok(CallableParameter::Formal(node))
                    }
                    FormalParameterItemData::TsParameterProperty(_) => {
                        Err(FormatError::unsupported(
                            "callable type parameter property",
                            None,
                            item.span(ast),
                        ))
                    }
                }
            }))
            .chain(
                parameters
                    .node
                    .rest(ast)
                    .into_iter()
                    .map(|node| Ok(CallableParameter::Rest(node))),
            );
        writer.text("(");
        let write_items = |writer: &mut Writer<'ast>| {
            if hug.is_none() && (has_parameters || !self.comments.in_range(content).is_empty()) {
                self.opening_line_constraint(content)
                    .write_breakable(writer, FlatSeparator::Empty);
            }
            if let Some(head) = parameters.incoming_head {
                let comments = self.comments.in_range(head.packet);
                self.comments.claim(comments)?;
                self.format_comment_run(
                    comments,
                    CommentRunLayout::FlatLeading(head.target_start),
                    writer,
                )?;
            }
            let mut members = members.peekable();
            let mut end = content.start;
            let mut following_mode = None;
            let mut transition = None;
            let mut separator = Separator::Line;
            let mut has_previous = false;
            let mut terminal_close = None;
            while let Some(member) = members.next() {
                let member = member?;
                let member_span = member.span(ast);
                if has_previous {
                    let next = self
                        .comments
                        .between(Span::new(end, member_span.start))?
                        .first()
                        .map_or(member_span.start, |comment| comment.span.start);
                    ListLayout::Lines.separator(
                        separator,
                        self.source_separator_constraint(end, next, transition.as_ref()),
                        writer,
                    );
                }
                let following = match members.peek() {
                    Some(Ok(node)) => FollowingItem::Node(node.span(ast)),
                    Some(Err(_)) | None => FollowingItem::End,
                };
                let following = parameters
                    .terminal
                    .as_ref()
                    .filter(|terminal| terminal.parameter == member)
                    .map_or(following, |_| {
                        FollowingItem::ResolvedTerminal(DelimitedSuppression {
                            preceding: Some(member_span),
                            following: ContentMode::Formatted,
                        })
                    });
                let mut item = self.prepare_delimited_item(
                    member_span,
                    following,
                    Span::new(end, content.end),
                    TrailingCommaPolicy::optional(
                        hug.is_none()
                            && !matches!(member, CallableParameter::Rest(_))
                            && self.options.trailing_commas == TrailingCommas::All,
                    ),
                    transition,
                    writer,
                )?;
                if let Some(mode) = following_mode {
                    item.set_leading_mode(mode);
                }
                if parameters.source_head == Some(member)
                    || parameters.suppressed_tail == Some(member)
                {
                    item.set_leading_mode(ContentMode::Verbatim);
                }
                let prepared = self.prepare_callable_parameter(member, item.mode)?;
                let prepared = if let Some(hug) = hug {
                    prepared.share_signature_group(hug)
                } else {
                    prepared
                };
                let tail = self.format_prepared_parameter_item(prepared, writer)?;
                let boundary =
                    self.finish_delimited_item_with_closing(item, tail, closing, writer)?;
                end = boundary.end;
                following_mode = Some(boundary.following_mode);
                separator = boundary.separator;
                transition = boundary.transition;
                has_previous = true;
                terminal_close = boundary.terminal_close;
            }
            let dangling = self.comments.between(Span::new(end, content.end))?;
            let boundary = self.prepare_comment_boundary(dangling, end, content.end);
            self.comments.claim(dangling)?;
            self.format_comment_run(dangling, CommentRunLayout::Lines, writer)?;
            Ok::<_, FormatError>((
                dangling.last().map_or(end, |comment| comment.span.end),
                boundary.gap(),
                terminal_close,
            ))
        };
        let (end, gap, terminal_close) = if hug.is_some() {
            write_items(writer)?
        } else {
            writer.indent(write_items)?
        };
        if hug.is_none() && (has_parameters || end != content.start) {
            if let Some(terminal) = &parameters.terminal {
                terminal
                    .closing
                    .write_breakable(writer, FlatSeparator::Empty);
            } else {
                if let Some(terminal_close) = terminal_close {
                    terminal_close.write_breakable(writer, FlatSeparator::Empty);
                } else {
                    gap.constraint()
                        .write_breakable(writer, FlatSeparator::Empty);
                }
            }
        }
        writer.text(")");
        Ok(())
    }

    fn prepare_callable_parameter(
        &self,
        node: CallableParameter,
        mode: ContentMode,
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
        self.prepare_parameter_item(
            node,
            annotation,
            optional,
            ParameterConsumer::CallableSignature,
        )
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
                        mode: ContentMode::Formatted,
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
                .map(|annotation| self.prepare_annotation_content(end, annotation))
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
                annotation_layout: TypeLayout::Root,
                end,
            }),
        };
        Ok(PreparedParameterItem(parameter))
    }

    pub(in crate::formatter) fn format_prepared_parameter_item(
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
                                mode: ContentMode::Formatted,
                            },
                            optional,
                            annotation,
                            annotation_layout: TypeLayout::Root,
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
        let shared_annotation = left.annotation.is_some()
            && matches!(&left.binding, ParameterBinding::Pattern {
                node, mode: ContentMode::Formatted,
            } if node.as_object_pattern(self.ast).is_some());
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
                ParameterBinding::Pattern { node, mode } => {
                    let group = if shared_annotation {
                        BindingGroup::Parent
                    } else {
                        BindingGroup::Auto
                    };
                    let tail = self.format_binding_pattern(node, group, mode, writer)?;
                    self.format_expression_tail(tail, writer)?;
                    node.span(self.ast).end
                }
            };
            let optional = left.optional;
            if let Some(annotation) = left.annotation {
                if optional && matches!(&annotation.prefix, TypeBoundaryLayout::Formatted { .. }) {
                    writer.text("?");
                }
                self.format_annotation_content_with_layout(
                    annotation,
                    left.annotation_layout,
                    true,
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
        if shared_annotation {
            BindingGroup::Auto.write(writer, write)
        } else {
            write(writer)
        }
    }

    pub(super) fn format_type_predicate_body(
        &mut self,
        node: TsTypePredicate,
        continuation: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let ast = self.ast;
        let name = node.parameter_name(ast);
        let name_span = name.span(ast);
        let mut name_mode = ContentMode::Formatted;
        let asserts_prefix = node.asserts(ast).then(|| {
            let gap = Span::new(node.span(ast).start + 7, name_span.start);
            if self.has_suppression && self.source_content_mode(gap) == ContentMode::Verbatim {
                name_mode = ContentMode::Verbatim;
            }
            self.prepare_type_gap(gap, name_mode == ContentMode::Verbatim)
        });
        let bound = node
            .type_annotation(ast)
            .map(|annotation| {
                let gap = Span::new(name_span.end, annotation.span(ast).start);
                let comments = self.source_comments_in_range(gap);
                let Some(keyword) = self.find_token(gap, comments, "is") else {
                    return Err(self.unsupported("type predicate keyword", node));
                };
                let split = comments.partition_point(|comment| comment.span.end <= keyword);
                let (before, after) = comments.split_at(split);
                let mut mode = ContentMode::Formatted;
                if self.has_suppression && self.content_mode(comments) == ContentMode::Verbatim {
                    for (_, position) in self.suppressed_comment_runs(before, keyword) {
                        if matches!(position, SuppressionPosition::OwnLine) {
                            mode = ContentMode::Verbatim;
                        } else {
                            name_mode = ContentMode::Verbatim;
                        }
                    }
                    for (_, position) in
                        self.suppressed_comment_runs(after, annotation.span(ast).start)
                    {
                        if matches!(position, SuppressionPosition::EndOfLine) {
                            name_mode = ContentMode::Verbatim;
                        } else {
                            mode = ContentMode::Verbatim;
                        }
                    }
                }
                let prefix = if name_mode == ContentMode::Verbatim || mode == ContentMode::Verbatim
                {
                    TypeBoundaryLayout::Source(gap)
                } else {
                    TypeBoundaryLayout::Formatted {
                        before: self.prepare_comment_boundary(before, gap.start, keyword),
                        after: self.prepare_comment_boundary(after, keyword + 2, gap.end),
                    }
                };
                let content = if mode == ContentMode::Verbatim {
                    AnnotationContent::Wrapper(annotation)
                } else {
                    AnnotationContent::Type(
                        self.prepare_type(annotation.type_annotation(ast), ContentMode::Formatted),
                    )
                };
                Ok(PredicateBound { content, prefix })
            })
            .transpose()?;
        if let Some(prefix) = asserts_prefix {
            writer.text("asserts");
            self.format_type_gap(prefix, FlatSeparator::Space, writer)?;
        }
        if name_mode == ContentMode::Verbatim {
            self.format_verbatim(name_span, writer)?;
        } else {
            match ast.ts_type_predicate_name_data(name) {
                TsTypePredicateNameData::IdentifierName(name) => {
                    writer.text(ast.get_utf8(name.name(ast)))
                }
                TsTypePredicateNameData::TsThisType(_) => writer.text("this"),
            }
        }
        if let Some(bound) = bound {
            match bound.prefix {
                TypeBoundaryLayout::Source(gap) => self.format_remaining_verbatim(gap, writer)?,
                TypeBoundaryLayout::Formatted { before, after } => {
                    let before = before.pending(&self.comments);
                    self.format_comment_boundary(&before, writer)?;
                    before
                        .line_constraint()
                        .write(writer, FlatSeparator::Space, Writer::space);
                    writer.text("is");
                    let after = after.pending(&self.comments);
                    self.format_comment_boundary(&after, writer)?;
                    after
                        .line_constraint()
                        .write(writer, FlatSeparator::Space, Writer::space);
                }
            }
            if continuation {
                let span = match bound.content {
                    AnnotationContent::Wrapper(node) => node.span(self.ast),
                    AnnotationContent::Type(node) => node.node.span(self.ast),
                };
                let layout = self.continuation_type_layout(span, TypeLayout::Root);
                return self.format_type_body_before_continuation(
                    span,
                    writer,
                    |formatter, writer| match bound.content {
                        AnnotationContent::Wrapper(node) => {
                            formatter.format_copied_annotation(node, writer)
                        }
                        AnnotationContent::Type(node) => formatter.format_prepared_type_body(
                            node,
                            TypeContext::Root,
                            layout,
                            writer,
                        ),
                    },
                );
            }
            return self.format_annotation_owner_body(bound.content, TypeContext::Root, writer);
        }
        Ok(TypeOutput::closed())
    }

    pub(in crate::formatter) fn prepare_typed_formal_parameter(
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

    pub(in crate::formatter) fn prepare_typed_rest_parameter(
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

    pub(in crate::formatter) fn prepare_runtime_this_parameter(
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

    pub(in crate::formatter) fn prepare_constructor_parameter_item(
        &self,
        property: swc_next_ecma_ast::TsParameterProperty,
    ) -> Result<PreparedParameterItem<'ast>, FormatError> {
        let parameter = property.parameter(self.ast);
        self.prepare_parameter_item(
            CallableParameter::Formal(parameter),
            parameter.type_annotation(self.ast),
            parameter.optional(self.ast),
            ParameterConsumer::ConstructorProperty(property),
        )
    }

    pub(in crate::formatter) fn prepare_decorated_rest_parameter(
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::types::tests::{check_each_claim, with_asserted_type};
    use crate::formatter::{assert_output_after_claims, with_first_statement};
    use swc_next_ecma_ast::TsTypeElementData;

    fn check(source: &str, copy_parameter: bool, owner: Option<&str>) {
        with_asserted_type(source, |formatter, node| {
            let ast = formatter.ast;
            let (params, annotation, delimiter) = match ast.ts_type_data(node) {
                TsTypeData::TsFunctionType(n) => (
                    n.params(ast),
                    n.return_type(ast),
                    SignatureReturnDelimiter::Arrow,
                ),
                TsTypeData::TsTypeLiteral(n) => {
                    let member = ast.get_node_in_sub_range(n.members(ast).first().unwrap());
                    let TsTypeElementData::TsMethodSignature(m) = ast.ts_type_element_data(member)
                    else {
                        panic!("expected method signature")
                    };
                    (
                        m.params(ast),
                        m.return_type(ast).unwrap(),
                        SignatureReturnDelimiter::Colon,
                    )
                }
                _ => panic!("expected callable signature"),
            };
            let preceding_end = params.span(ast).end;
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                let before = f.prepare_signature_return(
                    preceding_end,
                    SignatureReturnEolTarget::Parameter,
                    annotation,
                    None,
                    delimiter,
                );
                f.comments.claim(&comments[..claimed]).unwrap();
                let after = f.prepare_signature_return(
                    preceding_end,
                    SignatureReturnEolTarget::Parameter,
                    annotation,
                    None,
                    delimiter,
                );
                assert_eq!(
                    after.preceding_mode == ContentMode::Verbatim,
                    copy_parameter
                );
                let span = match after.content {
                    AnnotationContent::Wrapper(n) => Some(n.span(ast)),
                    AnnotationContent::Type(n) => n.source_owner.map(|o| o.span(ast)),
                };
                assert_eq!(span.map(|s| f.source(s)), owner);
                let mut writer = Writer::new(f.allocator);
                let result = f.format_signature_return(before, &mut writer).unwrap();
                f.format_expression_tail(result.pending, &mut writer)
                    .unwrap();
                assert!(f.comments.first().is_none());
                let printed = writer.finish().print(f.options.into());
                for (i, comment) in comments.iter().enumerate() {
                    assert_eq!(
                        printed.matches(f.source(comment.span)).count(),
                        usize::from(i >= claimed)
                    );
                }
            }
        });
    }

    #[test]
    fn signature_return_comments() {
        check(
            "value as (x: T) /* prettier-ignore */ => N /* nested */ . V;",
            false,
            Some("=> N /* nested */ . V"),
        );

        check(
            "value as (x: T) => /* prettier-ignore */ N . V;",
            false,
            Some("N . V"),
        );

        check(
            "value as { m(x: T) /* prettier-ignore */\n: V };",
            true,
            None,
        );

        check(
            "value as { m(x: T): /* prettier-ignore */ N . V };",
            false,
            Some("N . V"),
        );

        check(
            "value as (x: T) /* fake => */ => /* after */ V;",
            false,
            None,
        );
    }

    #[test]
    fn callable_type_head_comments() {
        let source = "type Load = <T> /* prettier-ignore */ (value :  T) => T;";
        assert_output_after_claims(source, "value :  T");
    }

    #[test]
    fn constructor_type_comments() {
        let source = "type M = abstract /* new */ new /* prettier-ignore */ < T >(x: T) => T;";
        with_first_statement(source, |base, _| {
            let comments = base.ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(base.ast, base.options, base.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                let mut writer = Writer::new(f.allocator);
                f.format_program(&mut writer).unwrap();
                let output = writer.finish().print(base.options.into());
                assert!(output.contains("< T >"));
                assert_eq!(output.matches("new").count(), 1 + usize::from(claimed == 0));
                for (i, comment) in comments.iter().enumerate() {
                    assert_eq!(
                        output.matches(base.source(comment.span)).count(),
                        usize::from(i >= claimed)
                    );
                }
            }
        });
    }

    #[test]
    fn predicate_comments() {
        let source = "value as (x: unknown) => x /* fake is */ is /* prettier-ignore */ N . V;";
        assert_output_after_claims(source, "N . V");
    }

    #[test]
    fn signature_parameter_grouping() {
        with_asserted_type("value as (x: T) => N /* inner */ . V;", |f, node| {
            let TsTypeData::TsFunctionType(function) = f.ast.ts_type_data(node) else {
                panic!("expected a function type");
            };
            assert!(check_each_claim(f, |f| {
                let result = f.prepare_signature_return(
                    function.params(f.ast).span(f.ast).end,
                    SignatureReturnEolTarget::Parameter,
                    function.return_type(f.ast),
                    None,
                    SignatureReturnDelimiter::Arrow,
                );
                f.signature_parameters_can_group(true, None, Some(&result))
            }));
        });
    }

    fn signature_hugs_after_claims(source: &str) -> bool {
        with_asserted_type(source, |formatter, node| {
            let ast = formatter.ast;
            let TsTypeData::TsFunctionType(function) = ast.ts_type_data(node) else {
                panic!("expected a function type");
            };
            check_each_claim(formatter, |formatter| {
                formatter
                    .callable_parameters(function.params(ast), function.this_param(ast))
                    .hug
                    .is_some()
            })
        })
    }

    #[test]
    fn signature_parameter_hugging() {
        assert!(signature_hugs_after_claims(
            "value as (arg: { id: T }) => T;"
        ));
        assert!(!signature_hugs_after_claims(
            "value as (arg /* name */ : { id: T }) => T;"
        ));
        assert!(!signature_hugs_after_claims(
            "value as (this: /* type */ { id: T }) => T;"
        ));
        assert!(!signature_hugs_after_claims(
            "value as (/* first */ arg: { id: T }) => T;"
        ));
        assert!(!signature_hugs_after_claims(
            "value as (arg: { id: T } /* last */) => T;"
        ));
    }
}
