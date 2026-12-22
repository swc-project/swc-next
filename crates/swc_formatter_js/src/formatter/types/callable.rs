//! Callable signatures and their return annotations.

use swc_next_ecma_ast::{
    Ast, CommentKind, FormalParameters, GetSpan, Span, TsConstructorType, TsFunctionType,
    TsThisParameter, TsType, TsTypeAnnotation, TsTypeData, TsTypeParameterDeclaration,
    TsTypePredicate, TsTypePredicateNameData,
};

use super::generics::TypeParameterContext;
use super::{
    Formatter, PreparedType, PreparedTypeParentheses, TypeBoundaryLayout, TypeContext,
    TypeContinuation, TypeGap, TypeLayout, TypeOutput, UnionOpening,
};
use crate::formatter::comments::{
    CommentBinding, CommentBoundary, CommentGap, CommentRunLayout, ExpressionTail,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::parameters::{CallableParameter, list::CallableParameters};
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::{
    FormatError,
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
    pub(super) fn from_data(data: TsTypeData) -> Option<Self> {
        match data {
            TsTypeData::TsFunctionType(node) => Some(Self::Function(node)),
            TsTypeData::TsConstructorType(node) => Some(Self::Constructor(node)),
            _ => None,
        }
    }

    fn node(self) -> TsType {
        match self {
            Self::Function(node) => TsType::TsFunctionType(node),
            Self::Constructor(node) => TsType::TsConstructorType(node),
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
    Parenthesized {
        node: PreparedType,
        parentheses: PreparedTypeParentheses<'ast>,
    },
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
    /// Sibling bodies or a nested signature control their own groups.
    SeparateGroups,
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
        continuation_width: usize,
        writer: &mut Writer<'ast>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        let owner = node.node();
        let _scope = self.recursion_scope(owner)?;
        let ast = self.ast;
        let span = owner.span(ast);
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
                parameters.suppress_head(parameter);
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
                return FunctionReturnContent::Parenthesized { node, parentheses };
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
        if matches!(
            self.signature_return_body,
            SignatureReturnBody::Observe | SignatureReturnBody::Recorded(_)
        ) && (object_return
            || matches!(
                observed,
                SignatureReturnBody::Recorded(_) | SignatureReturnBody::SeparateGroups
            ))
        {
            self.signature_return_body = SignatureReturnBody::SeparateGroups;
        }
        // A type body preserves a break after its opening brace on the next pass.
        // Only a single local body can tell us whether breaking the parameters
        // would let it fit. Keep the signature group when other bodies choose
        // their own breaks, including when those breaks are already in the source.
        let independent_parameters = match observed {
            SignatureReturnBody::SeparateGroups => false,
            _ if object_return || doc.preferred_breaks() => true,
            SignatureReturnBody::Recorded(body) => {
                if let Some(layout) = self.standalone_layout()
                    && let Some(flat) = body.try_flat()
                {
                    writer.flat_child_line_exceeds_width(
                        parameters,
                        doc,
                        flat,
                        ")".len(),
                        continuation_width,
                        layout,
                    )
                } else {
                    false
                }
            }
            SignatureReturnBody::Off | SignatureReturnBody::Observe => false,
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
        node: impl GetSpan,
        writer: &mut Writer<'ast>,
        write: impl FnOnce(&mut Self, &mut Writer<'ast>) -> Result<TypeOutput<'ast>, FormatError>,
    ) -> Result<TypeOutput<'ast>, FormatError> {
        match self.signature_return_body {
            SignatureReturnBody::Off | SignatureReturnBody::SeparateGroups => {
                return write(self, writer);
            }
            _ if self.diagnostic_range_is_sensitive(node.span(self.ast)) => {
                return write(self, writer);
            }
            SignatureReturnBody::Recorded(_) => {
                self.signature_return_body = SignatureReturnBody::SeparateGroups;
                return write(self, writer);
            }
            SignatureReturnBody::Observe => {}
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

    fn return_union_opening(
        &self,
        node: PreparedType,
        after: &CommentBoundary<'ast>,
        context: TypeContext,
    ) -> Option<UnionOpening<'ast>> {
        // Once a pair is removed, its leading comment can become the first
        // token after the delimiter. The required line still opens the union.
        let gap = after.first_comment_start().map_or_else(
            || after.gap(),
            |first| CommentGap::Source(self.line_constraint(after.source_end(), first)),
        );
        let CommentGap::Source(line @ LineConstraint::NewLine(_)) = gap else {
            return None;
        };
        let leading = self.union_opening_span(node, context, |pair| {
            pair.leading_comments.is_empty()
                || pair.movable && !context.preserves_union_head(pair.child.node, self.ast)
        })?;
        if self
            .source_comments_in_range(leading)
            .iter()
            .any(|&comment| !self.comment_roles(comment).is_empty())
        {
            return None;
        }
        let comments = after.comments();
        let span = node.node.span(self.ast);
        if let Some(first) = comments.first()
            && !matches!(
                self.comment_binding(
                    comments,
                    Span::new(first.span.start, span.start),
                    Some(span),
                ),
                CommentBinding::Unbound
            )
        {
            return None;
        }
        Some(UnionOpening { line, comments })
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
                let opening_node = match &result.content {
                    FunctionReturnContent::Annotation(AnnotationContent::Type(node)) => Some(*node),
                    FunctionReturnContent::Parenthesized { node, parentheses }
                        if parentheses.movable =>
                    {
                        Some(*node)
                    }
                    _ => None,
                };
                if let Some(node) = opening_node
                    && let Some(opening) = self.return_union_opening(node, &after, context)
                {
                    return self.format_union_on_opening_line(
                        node,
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
                if let FunctionReturnContent::Parenthesized { parentheses, .. } = result.content {
                    if matches!(continuation, Some(TypeContinuation::Body))
                        && after.is_empty()
                        && self
                            .return_union_opening(parentheses.child, &after, context)
                            .is_some()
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
            FunctionReturnContent::Parenthesized { parentheses, .. } => {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::{
        assert_output_after_claims, check_each_claim, with_asserted_type, with_first_statement,
    };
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
}
