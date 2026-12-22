//! A callback offers its recorded signature and body to the enclosing argument list.

use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrowFunctionBodyData, ArrowFunctionExpression, CallExpression, Expr,
    ExprData, Function, GetSpan, SubRange,
};

use super::{CallArgumentFrame, CallFrameRole, SourceArguments};
use crate::formatter::expressions::arrows::{
    ArrowBodyGroup, ArrowBodyLayout, ArrowFrame, ArrowLayout, PreparedArrowBody, RecordedArrow,
};
use crate::formatter::expressions::parentheses::ExpressionContent;
use crate::formatter::expressions::{
    ExpressionContext, ExpressionLayout, ExpressionOutput, ExpressionPosition, Formatter,
    JsxCallbackContext,
};
use crate::formatter::functions::FunctionSignatureOwner;
use crate::formatter::lists::PreparedItem;
use crate::formatter::parameters::{CallbackParameterShape, ParameterFrame};
use crate::formatter::suppression::ContentMode;
use crate::{
    FormatError,
    document::{FlatFragment, Fragment, Writer},
};

#[derive(Clone, Copy)]
enum CallbackKind {
    Arrow(ArrowFunctionExpression),
    Function(Function),
}

#[derive(Clone, Copy)]
struct Callback {
    expression: Expr,
    kind: CallbackKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CallbackRole {
    First,
    Last,
}

#[derive(Clone, Copy)]
pub(in crate::formatter::expressions) struct TestCallback {
    pub(super) argument: Argument,
    callback: Callback,
    parameter_frame: ParameterFrame,
}

pub(super) struct SelectedCallback {
    pub(super) argument: Argument,
    callback: Callback,
    role: CallbackRole,
    prepared_body: Option<PreparedArrowBody>,
}

impl SelectedCallback {
    pub(super) fn accepts_boundary(
        &self,
        formatter: &Formatter<'_, '_>,
        item: &PreparedItem,
    ) -> bool {
        match self.role {
            CallbackRole::First => !formatter.first_callback_has_boundary_comments(item),
            CallbackRole::Last => !formatter.argument_has_boundary_comments(item),
        }
    }
}

pub(super) enum CallbackRecording<'a> {
    Verbatim(Fragment<'a>),
    Formatted(RecordedCallback<'a>),
}

pub(super) struct RecordedCallback<'a> {
    pub(super) signature: Option<GroupedSignature<'a>>,
    pub(super) body: CallbackBody<'a>,
    pub(super) normal: Fragment<'a>,
    pub(super) layout: ExpressionLayout,
}

#[derive(Clone, Copy)]
pub(super) enum CallbackBody<'a> {
    /// Keep the existing body group or source hug layout.
    Retained(Fragment<'a>),
    /// The expression body and the actual terminal argument boundary share a group.
    Terminal(Fragment<'a>),
}

#[derive(Clone, Copy)]
pub(super) enum GroupedSignature<'a> {
    Independent(Fragment<'a>),
    /// Fit the signature in the call with its named groups intact.
    CallFit(Fragment<'a>),
    Flat(FlatFragment<'a>),
}

impl<'a> GroupedSignature<'a> {
    pub(super) fn write(self, writer: &mut Writer<'a>) {
        match self {
            Self::Independent(signature) | Self::CallFit(signature) => {
                writer.write_fragment(signature)
            }
            Self::Flat(signature) => writer.write_flat_fragment(signature),
        }
    }
}

fn arrow_callback_context<'ast>(
    arrow: ArrowFunctionExpression,
    jsx_call: Option<CallExpression>,
) -> ExpressionContext<'ast> {
    ExpressionContext::at(ExpressionPosition::Nested)
        .with_arrow_layout(ArrowLayout::Argument)
        .with_jsx_callback(JsxCallbackContext::argument(
            jsx_call,
            ExprData::ArrowFunctionExpression(arrow),
        ))
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter::expressions) fn test_call_frame(
        &self,
        call: CallExpression,
        list: &SourceArguments<'ast>,
    ) -> Option<CallArgumentFrame> {
        let ast = self.ast;
        if call.optional(ast) {
            return None;
        }
        let arguments = call.arguments(ast);
        let mut items = arguments.iter().map(|id| ast.get_node_in_sub_range(id));
        let first = items.next()?;
        let role = if arguments.len() == 1 {
            if !self.is_test_setup_callee(call.callee(ast)) {
                return None;
            }
            let (expression, call) = self.angular_test_wrapper(first)?;
            CallFrameRole::TestWrapper { expression, call }
        } else {
            if !matches!(arguments.len(), 2 | 3) || !self.is_test_callee(call.callee(ast)) {
                return None;
            }
            if !matches!(
                self.unwrapped_argument_data(first),
                Some(ExprData::StringLiteral(_) | ExprData::TemplateLiteral(_))
            ) {
                return None;
            }
            let argument = items.next()?;
            let timeout = items.next();
            if timeout.is_some_and(|argument| {
                !matches!(
                    self.unwrapped_argument_data(argument),
                    Some(ExprData::NumericLiteral(_))
                )
            }) {
                return None;
            }
            if let Some((expression, call)) = self.angular_test_wrapper(argument) {
                CallFrameRole::TestWrapper { expression, call }
            } else {
                let callback = self.callback(argument)?;
                let (parameters, this_parameter) = match callback.kind {
                    CallbackKind::Arrow(arrow) => (arrow.params(ast), false),
                    CallbackKind::Function(function) => {
                        (function.params(ast), function.this_param(ast).is_some())
                    }
                };
                if timeout.is_some() {
                    let count = parameters.items(ast).len()
                        + usize::from(parameters.rest(ast).is_some())
                        + usize::from(this_parameter);
                    if !self.callback_has_block(callback) || count > 1 {
                        return None;
                    }
                }
                // A line comment in the signature owns its following separator.
                let parameter_frame = if self
                    .source_comments_in_range(parameters.span(ast))
                    .iter()
                    .any(|comment| comment.kind == swc_next_ecma_ast::CommentKind::Line)
                {
                    ParameterFrame::Ordinary
                } else {
                    ParameterFrame::Fixed
                };
                CallFrameRole::TestCallback(TestCallback {
                    argument,
                    callback,
                    parameter_frame,
                })
            }
        };
        self.argument_boundaries_allow_fixed_frame(list)
            .then(|| CallArgumentFrame::fixed(role))
    }

    pub(super) fn callback_dependency_arguments(&self, arguments: SubRange<Argument>) -> bool {
        if !matches!(arguments.len(), 2 | 3) {
            return false;
        }
        let ast = self.ast;
        let mut items = arguments.iter().map(|id| ast.get_node_in_sub_range(id));
        if arguments.len() == 3
            && !items.next().is_some_and(|argument| {
                matches!(
                    self.unwrapped_argument_data(argument),
                    Some(ExprData::IdentifierReference(_))
                )
            })
        {
            return false;
        }
        let Some(ExprData::ArrowFunctionExpression(callback)) = items
            .next()
            .and_then(|argument| self.unwrapped_argument_data(argument))
        else {
            return false;
        };
        let parameters = callback.params(ast);
        parameters.items(ast).is_empty()
            && parameters.rest(ast).is_none()
            && matches!(
                ast.arrow_function_body_data(callback.body(ast)),
                ArrowFunctionBodyData::FunctionBody(_)
            )
            && items.next().is_some_and(|argument| {
                matches!(
                    self.unwrapped_argument_data(argument),
                    Some(ExprData::ArrayExpression(_))
                )
            })
    }

    fn angular_test_wrapper(&self, argument: Argument) -> Option<(Expr, CallExpression)> {
        let ast = self.ast;
        let ArgumentData::Expr(expression) = ast.argument_data(argument) else {
            return None;
        };
        let Some(ExprData::CallExpression(call)) = self.unwrapped_argument_data(argument) else {
            return None;
        };
        let ExprData::IdentifierReference(identifier) = self.expression_data(call.callee(ast))
        else {
            return None;
        };
        matches!(
            ast.get_utf8(identifier.name(ast)),
            "async" | "inject" | "fakeAsync" | "waitForAsync"
        )
        .then_some((expression, call))
    }

    pub(in crate::formatter::expressions) fn angular_wrapper_frame(
        &self,
        list: &SourceArguments<'ast>,
    ) -> Option<CallArgumentFrame> {
        let arguments = list.arguments();
        if arguments.len() != 1 || !self.argument_boundaries_allow_fixed_frame(list) {
            return None;
        }
        let argument = self.ast.get_node_in_sub_range(arguments.first()?);
        self.callback(argument)?;
        Some(CallArgumentFrame::fixed(CallFrameRole::AngularWrapper))
    }

    pub(super) fn format_test_callback(
        &mut self,
        callback: TestCallback,
        jsx_call: Option<CallExpression>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let frame = callback.parameter_frame;
        match callback.callback.kind {
            CallbackKind::Arrow(arrow) => {
                let context = arrow_callback_context(arrow, jsx_call);
                self.format_arrow(arrow, context, ArrowFrame::FixedCall(frame), writer)
            }
            CallbackKind::Function(function) => {
                let source = self
                    .source_function_signature(function, FunctionSignatureOwner::Function)?
                    .with_parameter_frame(frame);
                if source.enclosing_mode() == ContentMode::Verbatim {
                    let layout = self.expression_layout(callback.callback.expression);
                    layout.write(writer, |writer| {
                        self.format_verbatim(function.span(self.ast), writer)
                    })?;
                } else {
                    let body =
                        self.format_function_head_with_shape(function, source, None, writer)?;
                    self.format_function_body_boundary(body, writer)?;
                }
                Ok(ExpressionOutput::closed(None))
            }
        }
    }

    fn callback(&self, argument: Argument) -> Option<Callback> {
        self.callback_data(self.ast.argument_data(argument))
    }

    fn callback_data(&self, data: ArgumentData) -> Option<Callback> {
        let ArgumentData::Expr(expression) = data else {
            return None;
        };
        let content = self.expression_content(expression);
        self.callback_content(&content)
    }

    fn callback_content(&self, content: &ExpressionContent) -> Option<Callback> {
        if content.has_parentheses_comments() {
            return None;
        }
        let kind = match content.data {
            ExprData::ArrowFunctionExpression(arrow) => CallbackKind::Arrow(arrow),
            ExprData::Function(function) => CallbackKind::Function(function),
            _ => return None,
        };
        Some(Callback {
            expression: content.expression,
            kind,
        })
    }

    pub(super) fn first_callback_argument(&self, argument: Argument) -> Option<SelectedCallback> {
        let callback = self.callback(argument)?;
        self.callback_has_block(callback)
            .then_some(SelectedCallback {
                argument,
                callback,
                role: CallbackRole::First,
                prepared_body: None,
            })
    }

    pub(super) fn last_callback_argument(
        &self,
        argument: Argument,
        content: &ExpressionContent,
        previous: Option<Argument>,
    ) -> Option<SelectedCallback> {
        let callback = self.callback_content(content)?;
        if let Some(previous) = previous
            && let Some(previous) = self.callback(previous)
            && std::mem::discriminant(&previous.kind) == std::mem::discriminant(&callback.kind)
        {
            return None;
        }
        let prepared_body = match callback.kind {
            CallbackKind::Function(_) => None,
            CallbackKind::Arrow(arrow) => Some(self.callback_can_expand(arrow)?),
        };
        Some(SelectedCallback {
            argument,
            callback,
            role: CallbackRole::Last,
            prepared_body,
        })
    }

    pub(super) fn callback_can_expand(
        &self,
        arrow: ArrowFunctionExpression,
    ) -> Option<PreparedArrowBody> {
        let root = self.prepare_arrow_body(arrow.body(self.ast));
        let mut child = None;
        loop {
            let body = child.as_ref().unwrap_or(&root);
            let content = match body {
                PreparedArrowBody::FunctionBody(_) => return Some(root),
                PreparedArrowBody::Expression { content, .. } => content,
            };
            match content.data {
                ExprData::ObjectExpression(_)
                | ExprData::ArrayExpression(_)
                | ExprData::JsxElement(_)
                | ExprData::JsxFragment(_) => return Some(root),
                ExprData::ArrowFunctionExpression(arrow) => {
                    child = Some(self.prepare_arrow_body(arrow.body(self.ast)));
                }
                ExprData::ConditionalExpression(_) | ExprData::CallExpression(_) => {
                    return child.is_none().then_some(root);
                }
                ExprData::ChainExpression(_) | ExprData::TsNonNullExpression(_)
                    if matches!(
                        self.chain_element_data(content.data),
                        ExprData::CallExpression(_)
                    ) =>
                {
                    return child.is_none().then_some(root);
                }
                _ => return None,
            }
        }
    }

    fn callback_has_block(&self, callback: Callback) -> bool {
        match callback.kind {
            CallbackKind::Function(_) => true,
            CallbackKind::Arrow(arrow) => matches!(
                self.ast.arrow_function_body_data(arrow.body(self.ast)),
                ArrowFunctionBodyData::FunctionBody(_)
            ),
        }
    }

    pub(super) fn record_callback(
        &mut self,
        selected: &mut SelectedCallback,
        sole_argument: bool,
        constructor: bool,
        jsx_call: Option<CallExpression>,
        independent_callback: Option<ArrowFunctionExpression>,
        writer: &mut Writer<'ast>,
    ) -> Result<(CallbackRecording<'ast>, ExpressionOutput<'ast>), FormatError> {
        let callback = selected.callback;
        let layout = self.expression_layout(callback.expression);
        let (signature, body, normal, output, independent) = match callback.kind {
            CallbackKind::Arrow(arrow) => {
                let source = self.source_arrow(arrow)?;
                let context = arrow_callback_context(arrow, jsx_call);
                let recorded = match self.record_arrow(
                    source,
                    selected.prepared_body.take(),
                    if selected.role == CallbackRole::Last {
                        ArrowBodyGroup::TerminalArgument
                    } else {
                        ArrowBodyGroup::Independent
                    },
                    context,
                    writer,
                )? {
                    RecordedArrow::Verbatim(value) => {
                        let (value, ()) = writer.record_with_value(|writer| {
                            layout.write(writer, |writer| writer.write_fragment(value));
                            Ok::<_, FormatError>(())
                        })?;
                        return Ok((
                            CallbackRecording::Verbatim(value),
                            ExpressionOutput::closed(None),
                        ));
                    }
                    RecordedArrow::Formatted(recorded) => recorded,
                };
                (
                    recorded.signature,
                    if selected.role == CallbackRole::Last
                        && recorded.body_layout == ArrowBodyLayout::Expression
                    {
                        CallbackBody::Terminal(recorded.body.contents())
                    } else {
                        CallbackBody::Retained(if recorded.body_layout == ArrowBodyLayout::Hug {
                            recorded.body.contents()
                        } else {
                            recorded.body.grouped()
                        })
                    },
                    recorded.normal,
                    recorded.output,
                    recorded.independent_signature,
                )
            }
            CallbackKind::Function(function) => {
                let source =
                    self.source_function_signature(function, FunctionSignatureOwner::Function)?;
                if source.enclosing_mode() == ContentMode::Verbatim {
                    let (value, ()) = writer.record_with_value(|writer| {
                        layout.write(writer, |writer| {
                            self.format_verbatim(function.span(self.ast), writer)
                        })
                    })?;
                    return Ok((
                        CallbackRecording::Verbatim(value),
                        ExpressionOutput::closed(None),
                    ));
                }
                let independent = !source.has_parameters()
                    && !source.has_generics()
                    && function.return_type(self.ast).is_none();
                let mut shape = (selected.role == CallbackRole::Last
                    && sole_argument
                    && layout == ExpressionLayout::Normal)
                    .then_some(CallbackParameterShape::Identifiers);
                let (signature, body) = writer.record_with_value(|writer| {
                    self.format_function_head_with_shape(function, source, shape.as_mut(), writer)
                })?;
                let (body, ()) = writer
                    .record_with_value(|writer| self.format_function_body_boundary(body, writer))?;
                let (normal, ()) = writer.record_with_value(|writer| {
                    writer.write_fragment(signature);
                    writer.write_fragment(body);
                    Ok::<_, FormatError>(())
                })?;
                (
                    signature,
                    CallbackBody::Retained(body),
                    normal,
                    ExpressionOutput::closed(None),
                    independent || constructor || shape == Some(CallbackParameterShape::Other),
                )
            }
        };
        let (normal, ()) = writer.record_with_value(|writer| {
            layout.write(writer, |writer| writer.write_fragment(normal));
            Ok::<_, FormatError>(())
        })?;
        // A signature with a required break needs the ordinary argument layout.
        // The call can measure optional breaks even when a flat view would erase
        // the named groups that own them.
        let call_fit = if signature.preferred_breaks() {
            None
        } else if let Some(flat) = signature.try_flat() {
            Some(GroupedSignature::Flat(flat))
        } else {
            (!signature.has_intrinsic_lines()).then_some(GroupedSignature::CallFit(signature))
        };
        // Without runtime parameters, the generic list owns the signature's
        // optional breaks. Otherwise the call candidate fits the whole head,
        // while the callback body remains free to expand.
        let independent_parameterless_head = sole_argument
            && matches!(call_fit, Some(GroupedSignature::CallFit(_)))
            && match callback.kind {
                CallbackKind::Arrow(arrow) => {
                    let parameters = arrow.params(self.ast);
                    parameters.items(self.ast).is_empty() && parameters.rest(self.ast).is_none()
                }
                CallbackKind::Function(function) => {
                    let parameters = function.params(self.ast);
                    parameters.items(self.ast).is_empty()
                        && parameters.rest(self.ast).is_none()
                        && function.this_param(self.ast).is_none()
                }
            };
        let signature = match (selected.role, callback.kind, layout) {
            (CallbackRole::First, CallbackKind::Function(_), ExpressionLayout::Normal) => {
                Some(GroupedSignature::Independent(signature))
            }
            _ if selected.role == CallbackRole::Last
                && (independent
                    || independent_parameterless_head
                    || matches!(callback.kind, CallbackKind::Arrow(arrow)
                        if independent_callback == Some(arrow))) =>
            {
                Some(GroupedSignature::Independent(signature))
            }
            _ => call_fit,
        };
        Ok((
            CallbackRecording::Formatted(RecordedCallback {
                signature,
                body,
                normal,
                layout,
            }),
            output,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::super::with_call_claims;
    use super::{
        CallArgumentFrame, CallFrameRole, ExpressionContext, ExpressionPosition, ParameterFrame,
    };

    fn assert_signature_frame(source: &str, expected: ParameterFrame) {
        with_call_claims(source, |f, call| {
            let list = f
                .source_call(call, &ExpressionContext::at(ExpressionPosition::Nested))
                .unwrap();
            let CallArgumentFrame::Fixed {
                role: CallFrameRole::TestCallback(callback),
                ..
            } = list.frame
            else {
                panic!("expected a test callback");
            };
            assert!(callback.parameter_frame == expected);
        });
    }

    #[test]
    fn test_callback_parameter_comments() {
        assert_signature_frame(
            "test('name', (first, // note\nsecond) => {});",
            ParameterFrame::Ordinary,
        );

        assert_signature_frame(
            "test('name', function (first, /* note */ second) {});",
            ParameterFrame::Fixed,
        );
    }
}
