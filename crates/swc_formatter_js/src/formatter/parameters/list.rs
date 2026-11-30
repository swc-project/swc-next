//! Parameter lists in callable types and bodyless signatures.

use swc_next_ecma_ast::{
    CommentKind, FormalParameterItemData, FormalParameterPatternData, FormalParameters, GetSpan,
    Span, TsThisParameter, TsType, TsTypeData,
};

use super::{CallableParameter, Formatter, SignatureParameterHug};
use crate::formatter::comments::CommentRunLayout;
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lists::{
    DelimitedClose, FollowingItem, ListLayout, Separator, TrailingCommaPolicy,
};
use crate::formatter::suppression::{ContentMode, DelimitedSuppression};
use crate::formatter::types::TypeGap;
use crate::{FormatError, TrailingCommas, document::Writer};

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
    source_head: Option<CallableParameter>,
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

    pub(in crate::formatter) fn suppress_head(&mut self, parameter: CallableParameter) {
        self.source_head = Some(parameter);
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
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

    pub(super) fn callable_parameter_hug(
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

    pub(in crate::formatter) fn first_callable_parameter(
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
    pub(in crate::formatter) fn prepare_incoming_parameter_head(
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

    pub(in crate::formatter) fn format_callable_parameters(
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::types::tests::{check_each_claim, with_asserted_type};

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
