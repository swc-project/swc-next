//! Typed argument selection and immutable layouts over source-owned slots.

use crate::formatter::functions::FunctionSignatureOwner;

use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrayExpression, ArrowFunctionBodyData, ArrowFunctionExpression,
    CallExpression, Expr, ExprData, Function, GetSpan, ObjectExpression, ObjectPropertyKindData,
    PropertyKeyData, SimpleAssignmentTargetData, Span, SubRange, UnaryOperator,
};

use super::arguments::{
    ArgumentGroup, ArgumentHead, CallAlternatives, CallArgumentFrame, CallArgumentPolicy,
    CallFrameRole, ChainArgumentExpansion, ChainArgumentFacts, SelectedArgumentSequence,
    SourceArguments,
};
use super::arrays::{ArrayArgumentArity, RecordedArray, RecordedArrayArgument};
use super::arrows::{ArrowBodyGroup, ArrowBodyLayout, PreparedArrowBody, RecordedArrow};
use super::objects::RecordedObject;
use super::parentheses::ExpressionContent;
use super::{
    ExpressionContext, ExpressionLayout, ExpressionPosition, Formatter, JsxCallbackContext,
};
use crate::formatter::comments::ExpressionTail;
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::lists::PreparedItem;
use crate::formatter::parameters::{CallbackParameterShape, ParameterFrame};
use crate::formatter::suppression::ContentMode;
use crate::{
    FormatError, TrailingCommas,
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
pub(super) enum CallbackRole {
    First,
    Last,
    Test(ParameterFrame),
}

#[derive(Clone, Copy)]
pub(super) struct TestCallback {
    pub(super) argument: Argument,
    callback: Callback,
    parameter_frame: ParameterFrame,
}

pub(super) struct SelectedCallback {
    argument: Argument,
    callback: Callback,
    role: CallbackRole,
    prepared_body: Option<PreparedArrowBody>,
}

pub(super) struct SelectedObject {
    argument: Argument,
    expression: Expr,
    object: ObjectExpression,
}

pub(super) struct SelectedArray {
    argument: Argument,
    expression: Expr,
    array: ArrayExpression,
    arity: ArrayArgumentArity,
}

pub(super) struct SelectedTypeWrapped {
    argument: Argument,
    expression: Expr,
    content: ExpressionContent,
}

pub(super) enum SelectedArgument {
    Callback(SelectedCallback),
    FinalObject(SelectedObject),
    FinalArray(SelectedArray),
    TypeWrapped(SelectedTypeWrapped),
}

impl SelectedArgument {
    fn argument(&self) -> Argument {
        match self {
            Self::Callback(selected) => selected.argument,
            Self::FinalObject(selected) => selected.argument,
            Self::FinalArray(selected) => selected.argument,
            Self::TypeWrapped(selected) => selected.argument,
        }
    }

    fn can_use_selected_layout(&self, formatter: &Formatter<'_, '_>, item: &PreparedItem) -> bool {
        match self {
            Self::Callback(callback) => match callback.role {
                CallbackRole::First => !formatter.first_callback_has_boundary_comments(item),
                CallbackRole::Last => !formatter.argument_has_boundary_comments(item),
                CallbackRole::Test(_) => true,
            },
            _ => !formatter.argument_has_boundary_comments(item),
        }
    }
}

enum SelectionOutcome {
    Callback,
    FinalObject { has_forced: bool },
    FinalArray { has_forced: bool },
    TypeWrapped { has_forced: bool },
    Ordinary,
}

#[derive(Clone, Copy)]
enum GroupingPolicy {
    Callback,
    FinalValue,
}

enum RecordedValue<'a> {
    Ordinary(Fragment<'a>),
    FinalObject(RecordedObject<'a>),
    FinalArray(RecordedArray<'a>),
    TypeWrapped(Fragment<'a>),
    Callback {
        signature: Option<GroupedSignature<'a>>,
        body: CallbackBody<'a>,
        normal: Fragment<'a>,
        layout: ExpressionLayout,
    },
}

impl<'a> RecordedValue<'a> {
    fn normal(&self) -> Fragment<'a> {
        match self {
            Self::Ordinary(normal) | Self::TypeWrapped(normal) | Self::Callback { normal, .. } => {
                *normal
            }
            Self::FinalObject(object) => object.normal,
            Self::FinalArray(array) => array.normal,
        }
    }
}

#[derive(Clone, Copy)]
enum CallbackBody<'a> {
    /// Keep the existing body group or source hug layout.
    Retained(Fragment<'a>),
    /// The expression body and the actual terminal argument boundary share a group.
    Terminal(Fragment<'a>),
}

struct RecordedArgument<'a> {
    prefix: Fragment<'a>,
    value: RecordedValue<'a>,
    suffix: Fragment<'a>,
}

#[derive(Clone, Copy)]
enum GroupedSignature<'a> {
    Independent(Fragment<'a>),
    /// Retain named signature groups while fitting the head in the call.
    CallFit(Fragment<'a>),
    Flat(FlatFragment<'a>),
}

enum GroupedValue<'a> {
    Ordinary(FlatFragment<'a>),
    Retained(Fragment<'a>),
    FinalObject(RecordedObject<'a>),
    FinalArray(RecordedArray<'a>),
    TypeWrapped(Fragment<'a>),
    Callback {
        signature: GroupedSignature<'a>,
        body: CallbackBody<'a>,
        suffix: Fragment<'a>,
    },
}

struct GroupedArgument<'a> {
    prefix: FlatFragment<'a>,
    value: GroupedValue<'a>,
    suffix: FlatFragment<'a>,
}

#[derive(Clone, Copy)]
enum GroupedClosing<'a> {
    CallbackBody(Fragment<'a>),
    Flat(FlatFragment<'a>),
}

impl<'a> GroupedClosing<'a> {
    fn prepare(
        items: &[GroupedArgument<'a>],
        closing: Fragment<'a>,
        policy: GroupingPolicy,
    ) -> Option<Self> {
        if matches!(
            items.last()?.value,
            GroupedValue::Callback {
                body: CallbackBody::Terminal(_),
                ..
            }
        ) {
            Some(Self::CallbackBody(closing))
        } else {
            grouping_view(closing, policy).map(Self::Flat)
        }
    }

    fn write(self, writer: &mut Writer<'a>) {
        match self {
            Self::CallbackBody(closing) => writer.write_fragment(closing),
            Self::Flat(closing) => writer.write_flat_fragment(closing),
        }
    }
}

impl<'a> RecordedArgument<'a> {
    fn try_group(&self, policy: GroupingPolicy) -> Option<GroupedArgument<'a>> {
        let prefix = grouping_view(self.prefix, policy)?;
        let suffix = grouping_view(self.suffix, policy)?;
        let value = match self.value {
            RecordedValue::Ordinary(value) => {
                // A neighboring value retains its own source layout preference.
                if value.preferred_breaks() {
                    return None;
                }
                match grouping_view(value, policy) {
                    Some(value) => GroupedValue::Ordinary(value),
                    // Preserve a neighboring value's independent groups when
                    // the complete flat view cannot represent them. Its first
                    // line still participates in the selected layout fit.
                    None if !value.has_intrinsic_lines() => GroupedValue::Retained(value),
                    None => return None,
                }
            }
            RecordedValue::FinalObject(value) => GroupedValue::FinalObject(value),
            RecordedValue::FinalArray(value) => GroupedValue::FinalArray(value),
            RecordedValue::TypeWrapped(value) => GroupedValue::TypeWrapped(value),
            RecordedValue::Callback {
                signature,
                body,
                normal,
                layout,
            } => {
                if layout == ExpressionLayout::Flat
                    && let Some(normal) = normal.try_flat()
                {
                    GroupedValue::Ordinary(normal)
                } else {
                    GroupedValue::Callback {
                        signature: signature?,
                        body,
                        suffix: self.suffix,
                    }
                }
            }
        };
        Some(GroupedArgument {
            prefix,
            value,
            suffix,
        })
    }
}

fn grouping_view(fragment: Fragment<'_>, policy: GroupingPolicy) -> Option<FlatFragment<'_>> {
    if matches!(policy, GroupingPolicy::FinalValue) && fragment.preferred_breaks() {
        return None;
    }
    fragment.try_flat()
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn test_call_frame(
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
                self.call_argument_data(first),
                Some(ExprData::StringLiteral(_) | ExprData::TemplateLiteral(_))
            ) {
                return None;
            }
            let argument = items.next()?;
            let timeout = items.next();
            if timeout.is_some_and(|argument| {
                !matches!(
                    self.call_argument_data(argument),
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
        self.argument_boundaries_are_clear(list)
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
                    self.call_argument_data(argument),
                    Some(ExprData::IdentifierReference(_))
                )
            })
        {
            return false;
        }
        let Some(ExprData::ArrowFunctionExpression(callback)) = items
            .next()
            .and_then(|argument| self.call_argument_data(argument))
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
                    self.call_argument_data(argument),
                    Some(ExprData::ArrayExpression(_))
                )
            })
    }

    fn call_argument_data(&self, argument: Argument) -> Option<ExprData> {
        let ArgumentData::Expr(expression) = self.ast.argument_data(argument) else {
            return None;
        };
        let content = self.expression_content(expression);
        if content.has_parentheses_comments() {
            return None;
        }
        Some(content.data)
    }

    fn angular_test_wrapper(&self, argument: Argument) -> Option<(Expr, CallExpression)> {
        let ast = self.ast;
        let ArgumentData::Expr(expression) = ast.argument_data(argument) else {
            return None;
        };
        let Some(ExprData::CallExpression(call)) = self.call_argument_data(argument) else {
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

    pub(super) fn angular_wrapper_frame(
        &self,
        list: &SourceArguments<'ast>,
    ) -> Option<CallArgumentFrame> {
        let arguments = list.arguments();
        if arguments.len() != 1 || !self.argument_boundaries_are_clear(list) {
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
        chain_facts: &mut Option<&mut ChainArgumentFacts>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        if let Some(facts) = chain_facts.as_deref_mut() {
            facts.has_function = true;
        }
        let mut selected = SelectedCallback {
            argument: callback.argument,
            callback: callback.callback,
            role: CallbackRole::Test(callback.parameter_frame),
            prepared_body: None,
        };
        let (value, tail) =
            self.record_callback(&mut selected, false, false, jsx_call, None, writer)?;
        match value {
            RecordedValue::Callback {
                signature: Some(signature),
                body: CallbackBody::Retained(body),
                ..
            } => {
                match signature {
                    GroupedSignature::Independent(signature)
                    | GroupedSignature::CallFit(signature) => writer.write_fragment(signature),
                    GroupedSignature::Flat(signature) => writer.write_flat_fragment(signature),
                }
                writer.write_fragment(body);
            }
            RecordedValue::Callback { normal, .. } | RecordedValue::Ordinary(normal) => {
                writer.write_fragment(normal);
            }
            RecordedValue::FinalObject(_)
            | RecordedValue::FinalArray(_)
            | RecordedValue::TypeWrapped(_) => unreachable!(
                "record_callback only records callback or source-owned ordinary content"
            ),
        }
        Ok(tail)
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

    pub(super) fn arguments_are_function_composition(&self, arguments: SubRange<Argument>) -> bool {
        if arguments.len() <= 1 {
            return false;
        }
        let ast = self.ast;
        let mut has_function = false;
        for argument in arguments.iter().map(|id| ast.get_node_in_sub_range(id)) {
            match self.composition_argument_data(argument) {
                Some(ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)) => {
                    if has_function {
                        return true;
                    }
                    has_function = true;
                }
                Some(ExprData::CallExpression(call)) => {
                    let has_callback = call.arguments(ast).iter().any(|id| {
                        let argument = ast.get_node_in_sub_range(id);
                        matches!(
                            self.composition_argument_data(argument),
                            Some(ExprData::Function(_) | ExprData::ArrowFunctionExpression(_))
                        )
                    });
                    if has_callback {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    fn composition_argument_data(&self, argument: Argument) -> Option<ExprData> {
        let ArgumentData::Expr(expression) = self.ast.argument_data(argument) else {
            return None;
        };
        let data = self.expression_data(expression);
        if matches!(
            data,
            ExprData::ChainExpression(_) | ExprData::TsNonNullExpression(_)
        ) {
            return match self.chain_element_data(data) {
                data @ ExprData::CallExpression(_) => Some(data),
                _ => None,
            };
        }
        Some(data)
    }

    pub(super) fn select_argument_layout(
        &self,
        arguments: SubRange<Argument>,
    ) -> Option<SelectedArgument> {
        let ast = self.ast;
        let mut items = arguments.iter().map(|id| ast.get_node_in_sub_range(id));
        let first = items.next()?;
        if arguments.len() == 2
            && let Some(callback) = self.callback(first)
            && self.callback_has_block(callback)
            && let Some(second) = items.next()
            && let ArgumentData::Expr(expression) = ast.argument_data(second)
            && self.short_callback_neighbor(expression)
        {
            return Some(SelectedArgument::Callback(SelectedCallback {
                argument: first,
                callback,
                role: CallbackRole::First,
                prepared_body: None,
            }));
        }
        let mut items = arguments.iter().map(|id| ast.get_node_in_sub_range(id));
        let argument = items.next_back()?;
        let ArgumentData::Expr(expression) = ast.argument_data(argument) else {
            return None;
        };
        let content = self.expression_content(expression);
        let clear_parentheses = !content.has_parentheses_comments();
        let callback = match content.data {
            ExprData::ArrowFunctionExpression(_)
            | ExprData::Function(_)
            | ExprData::ParenthesizedExpression(_) => self.callback_content(&content)?,
            ExprData::TsAsExpression(_) | ExprData::TsSatisfiesExpression(_)
                if clear_parentheses =>
            {
                return self.select_type_wrapped_argument(
                    argument,
                    expression,
                    content,
                    items.next_back(),
                    arguments.len(),
                );
            }
            ExprData::ObjectExpression(object) if clear_parentheses => {
                if let Some(previous) = items.next_back()
                    && matches!(ast.argument_data(previous), ArgumentData::Expr(expression)
                        if matches!(self.expression_data(expression), ExprData::ObjectExpression(_)))
                {
                    return None;
                }
                let span = object.span(ast);
                if arguments.len() > 1
                    && self.collection_argument_is_empty(object.properties(ast).is_empty(), span)
                {
                    return None;
                }
                return Some(SelectedArgument::FinalObject(SelectedObject {
                    argument,
                    expression,
                    object,
                }));
            }
            ExprData::ArrayExpression(array) if clear_parentheses => {
                if let Some(previous) = items.next_back()
                    && let ArgumentData::Expr(expression) = ast.argument_data(previous)
                {
                    let previous = self.expression_data(expression);
                    if matches!(previous, ExprData::ArrayExpression(_))
                        || arguments.len() == 2
                            && matches!(previous, ExprData::ArrowFunctionExpression(_))
                    {
                        return None;
                    }
                }
                let span = array.span(ast);
                if arguments.len() > 1
                    && self.collection_argument_is_empty(array.elements(ast).is_empty(), span)
                {
                    return None;
                }
                return Some(SelectedArgument::FinalArray(SelectedArray {
                    argument,
                    expression,
                    array,
                    arity: if arguments.len() == 1 {
                        ArrayArgumentArity::Single
                    } else {
                        ArrayArgumentArity::Multiple
                    },
                }));
            }
            _ => return None,
        };
        if let Some(previous) = items.next_back()
            && let Some(previous) = self.callback(previous)
            && std::mem::discriminant(&previous.kind) == std::mem::discriminant(&callback.kind)
        {
            return None;
        }
        let prepared_body = match callback.kind {
            CallbackKind::Function(_) => None,
            CallbackKind::Arrow(arrow) => Some(self.callback_can_expand(arrow)?),
        };
        Some(SelectedArgument::Callback(SelectedCallback {
            argument,
            callback,
            role: CallbackRole::Last,
            prepared_body,
        }))
    }

    /// A comment between otherwise empty delimiters is still argument content.
    fn collection_argument_is_empty(&self, no_elements: bool, span: Span) -> bool {
        no_elements && !self.source_has_comment_in_range(span)
    }

    /// Eligibility follows the operand; layout and comments belong to the assertion.
    fn select_type_wrapped_argument(
        &self,
        argument: Argument,
        expression: Expr,
        content: ExpressionContent,
        previous: Option<Argument>,
        arity: usize,
    ) -> Option<SelectedArgument> {
        let ast = self.ast;
        let outer_kind = std::mem::discriminant(&content.data);
        let mut data = content.data;
        loop {
            let operand = match data {
                ExprData::TsAsExpression(assertion) => assertion.expression(ast),
                ExprData::TsSatisfiesExpression(assertion) => assertion.expression(ast),
                _ => break,
            };
            let operand = self.expression_content(operand);
            // An exposed head can become a call-slot comment after printing.
            // Exposed tails stay inside the assertion's operator boundary.
            if operand
                .parentheses
                .is_some_and(|removed| removed.head.has_comments)
            {
                return None;
            }
            data = operand.data;
        }
        let previous = previous.and_then(|argument| self.call_argument_data(argument));
        let sole_with_comments = || self.source_has_comment_in_range(argument.span(ast));
        let eligible = match data {
            ExprData::ObjectExpression(object) => {
                previous.is_none_or(|data| !matches!(data, ExprData::ObjectExpression(_)))
                    && if arity == 1 {
                        sole_with_comments()
                    } else {
                        !self.collection_argument_is_empty(
                            object.properties(ast).is_empty(),
                            object.span(ast),
                        )
                    }
            }
            ExprData::ArrayExpression(array) => {
                previous.is_none_or(|data| {
                    !matches!(data, ExprData::ArrayExpression(_))
                        && !(arity == 2 && matches!(data, ExprData::ArrowFunctionExpression(_)))
                }) && if arity == 1 {
                    sole_with_comments()
                } else {
                    !self.collection_argument_is_empty(
                        array.elements(ast).is_empty(),
                        array.span(ast),
                    )
                }
            }
            ExprData::Function(_) => true,
            ExprData::ArrowFunctionExpression(arrow) => self.callback_can_expand(arrow).is_some(),
            _ => false,
        };
        (eligible && previous.is_none_or(|data| std::mem::discriminant(&data) != outer_kind))
            .then_some(SelectedArgument::TypeWrapped(SelectedTypeWrapped {
                argument,
                expression,
                content,
            }))
    }

    fn callback_can_expand(&self, arrow: ArrowFunctionExpression) -> Option<PreparedArrowBody> {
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

    fn short_callback_neighbor(&self, mut expression: Expr) -> bool {
        let ast = self.ast;
        // This root query inspects the neighbor beneath retained source pairs.
        // Recursive simplicity still observes those pairs as complex syntax.
        let data = loop {
            match ast.expr_data(expression) {
                ExprData::ParenthesizedExpression(parentheses) => {
                    expression = parentheses.expression(ast);
                }
                data => break data,
            }
        };
        match data {
            ExprData::TsAsExpression(assertion) => {
                self.short_argument_type(assertion.type_annotation(ast))
                    && self.simple_callback_neighbor(assertion.expression(ast), 1)
            }
            ExprData::TsSatisfiesExpression(assertion) => {
                self.short_argument_type(assertion.type_annotation(ast))
                    && self.simple_callback_neighbor(assertion.expression(ast), 1)
            }
            ExprData::BinaryExpression(binary) => {
                self.simple_callback_neighbor(binary.left(ast), 1)
                    && self.simple_callback_neighbor(binary.right(ast), 1)
            }
            ExprData::LogicalExpression(logical) => {
                self.simple_callback_neighbor(logical.left(ast), 1)
                    && self.simple_callback_neighbor(logical.right(ast), 1)
            }
            ExprData::CallExpression(call) if call.arguments(ast).len() > 1 => false,
            ExprData::NewExpression(new) if new.arguments(ast).len() > 1 => false,
            ExprData::RegExpLiteral(_) => true,
            ExprData::ObjectExpression(object) => {
                let span = object.span(ast);
                self.collection_argument_is_empty(object.properties(ast).is_empty(), span)
            }
            ExprData::ArrayExpression(array) => {
                let span = array.span(ast);
                self.collection_argument_is_empty(array.elements(ast).is_empty(), span)
            }
            _ => self.simple_callback_neighbor_data(data, 2),
        }
    }

    fn simple_callback_neighbor(&self, expression: Expr, depth: u8) -> bool {
        if depth == 0 {
            return false;
        }
        let data = self.expression_data(expression);
        self.simple_callback_neighbor_data(data, depth)
    }

    pub(super) fn simple_call_argument(&self, argument: Argument, depth: u8) -> bool {
        let ArgumentData::Expr(expression) = self.ast.argument_data(argument) else {
            return false;
        };
        self.simple_callback_neighbor(expression, depth)
    }

    fn simple_callback_neighbor_data(&self, mut data: ExprData, depth: u8) -> bool {
        if depth == 0 {
            return false;
        }
        let ast = self.ast;
        let child_depth = depth - 1;
        loop {
            let next = match data {
                ExprData::IdentifierReference(_)
                | ExprData::ThisExpression(_)
                | ExprData::Super(_)
                | ExprData::PrivateIdentifier(_)
                | ExprData::StringLiteral(_)
                | ExprData::NumericLiteral(_)
                | ExprData::BooleanLiteral(_)
                | ExprData::NullLiteral(_)
                | ExprData::BigIntLiteral(_) => return true,
                ExprData::RegExpLiteral(literal) => {
                    return swc_next_formatter_core::measure_text_width(
                        ast.get_utf8(literal.pattern(ast)),
                    ) <= 5;
                }
                ExprData::TemplateLiteral(template) => {
                    if self
                        .template_raw_parts(template)
                        .any(|raw| raw.contains('\n'))
                    {
                        return false;
                    }
                    return template.expressions(ast).iter().all(|id| {
                        self.simple_callback_neighbor(ast.get_node_in_sub_range(id), child_depth)
                    });
                }
                ExprData::ImportExpression(import) => {
                    let options = import.options(ast);
                    if options.is_some() && depth < 2
                        || !self.simple_callback_neighbor(import.source(ast), child_depth)
                    {
                        return false;
                    }
                    return options
                        .is_none_or(|options| self.simple_callback_neighbor(options, child_depth));
                }
                ExprData::ChainExpression(chain) => chain.expression(ast),
                ExprData::TsNonNullExpression(assertion) => assertion.expression(ast),
                ExprData::UnaryExpression(unary)
                    if matches!(
                        unary.operator(ast),
                        UnaryOperator::LogicalNot
                            | UnaryOperator::Negate
                            | UnaryOperator::Positive
                            | UnaryOperator::BitwiseNot
                    ) =>
                {
                    unary.argument(ast)
                }
                ExprData::UpdateExpression(update) => {
                    match ast.simple_assignment_target_data(update.argument(ast)) {
                        SimpleAssignmentTargetData::IdentifierReference(_) => return true,
                        SimpleAssignmentTargetData::MemberExpression(member) => {
                            Expr::MemberExpression(member)
                        }
                        _ => return false,
                    }
                }
                ExprData::MemberExpression(member) => {
                    if let PropertyKeyData::Expr(property) =
                        ast.property_key_data(member.property(ast))
                        && !self.simple_callback_neighbor(property, depth)
                    {
                        return false;
                    }
                    member.object(ast)
                }
                ExprData::CallExpression(call) => {
                    let arguments = call.arguments(ast);
                    if arguments.len() > usize::from(depth)
                        || !arguments.iter().all(|id| {
                            self.simple_call_argument(ast.get_node_in_sub_range(id), child_depth)
                        })
                    {
                        return false;
                    }
                    call.callee(ast)
                }
                ExprData::NewExpression(new) => {
                    let arguments = new.arguments(ast);
                    if arguments.len() > usize::from(depth)
                        || !arguments.iter().all(|id| {
                            self.simple_call_argument(ast.get_node_in_sub_range(id), child_depth)
                        })
                    {
                        return false;
                    }
                    new.callee(ast)
                }
                ExprData::ArrayExpression(array) => {
                    return array.elements(ast).iter().all(|id| {
                        ast.get_node_in_sub_range(id)
                            .is_none_or(|argument| self.simple_call_argument(argument, child_depth))
                    });
                }
                ExprData::ObjectExpression(object) => {
                    return object.properties(ast).iter().all(|id| {
                        let property = ast.get_node_in_sub_range(id);
                        let ObjectPropertyKindData::ObjectProperty(property) =
                            ast.object_property_kind_data(property)
                        else {
                            return false;
                        };
                        !property.computed(ast)
                            && !property.method(ast)
                            && (property.shorthand(ast)
                                || self.simple_callback_neighbor(property.value(ast), child_depth))
                    });
                }
                _ => return false,
            };
            data = self.expression_data(next);
        }
    }

    fn record_callback(
        &mut self,
        selected: &mut SelectedCallback,
        sole_argument: bool,
        constructor: bool,
        jsx_call: Option<CallExpression>,
        independent_callback: Option<ArrowFunctionExpression>,
        writer: &mut Writer<'ast>,
    ) -> Result<(RecordedValue<'ast>, Option<ExpressionTail<'ast>>), FormatError> {
        let callback = selected.callback;
        let frame = match selected.role {
            CallbackRole::Test(frame) => frame,
            CallbackRole::First | CallbackRole::Last => ParameterFrame::Ordinary,
        };
        let layout = self.expression_layout(callback.expression);
        let (signature, body, normal, tail, independent) = match callback.kind {
            CallbackKind::Arrow(arrow) => {
                let source = self.source_arrow(arrow)?.with_parameter_frame(frame);
                let context = ExpressionContext::at(ExpressionPosition::Nested)
                    .with_arrow_layout(super::arrows::ArrowLayout::Argument)
                    .with_jsx_callback(JsxCallbackContext::argument(
                        jsx_call,
                        ExprData::ArrowFunctionExpression(arrow),
                    ));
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
                        return Ok((RecordedValue::Ordinary(value), None));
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
                    recorded.tail,
                    recorded.independent_signature,
                )
            }
            CallbackKind::Function(function) => {
                let source = self
                    .source_function_signature(function, FunctionSignatureOwner::Function)?
                    .with_parameter_frame(frame);
                if source.enclosing_mode() == ContentMode::Verbatim {
                    let (value, ()) = writer.record_with_value(|writer| {
                        layout.write(writer, |writer| {
                            self.format_verbatim(function.span(self.ast), writer)
                        })
                    })?;
                    return Ok((RecordedValue::Ordinary(value), None));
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
                    None,
                    independent
                        || constructor && sole_argument
                        || shape == Some(CallbackParameterShape::Other),
                )
            }
        };
        let (normal, ()) = writer.record_with_value(|writer| {
            layout.write(writer, |writer| writer.write_fragment(normal));
            Ok::<_, FormatError>(())
        })?;
        let retain_signature = sole_argument
            && !signature.preferred_breaks()
            && !signature.has_intrinsic_lines()
            && signature.try_flat().is_none();
        // Without runtime parameters, the generic list owns the signature's
        // optional breaks. Otherwise the call candidate fits the whole head,
        // while the callback body remains free to expand.
        let independent_parameterless_head = retain_signature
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
            (CallbackRole::Test(_), _, _) => Some(GroupedSignature::Independent(signature)),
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
            _ if selected.role == CallbackRole::Last && retain_signature => {
                Some(GroupedSignature::CallFit(signature))
            }
            _ => signature.try_flat().map(GroupedSignature::Flat),
        };
        Ok((
            RecordedValue::Callback {
                signature,
                body,
                normal,
                layout,
            },
            tail,
        ))
    }

    pub(super) fn format_selected_arguments(
        &mut self,
        sequence: SelectedArgumentSequence,
        head: ArgumentHead,
        selected: SelectedArgument,
        chain_facts: Option<&mut ChainArgumentFacts>,
        alternatives: CallAlternatives,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ChainArgumentExpansion<'ast>>, FormatError> {
        let ast = self.ast;
        let SelectedArgumentSequence {
            arguments,
            content,
            protect_runtime_items,
        } = sequence;
        let source_opening = head
            .source_opening
            .map(|opening| {
                writer.record_with_value(|writer| self.format_verbatim(opening.span, writer))
            })
            .transpose()?
            .map(|(fragment, ())| fragment);
        let selected_argument = selected.argument();
        let mut selected = Some(selected);
        let mut outcome = SelectionOutcome::Ordinary;
        let (opening, ()) = writer.record_with_value(|writer| {
            if let Some(opening) = head.source_opening {
                opening
                    .following
                    .write_breakable(writer, FlatSeparator::Empty);
            } else {
                self.opening_line_constraint(content)
                    .write_breakable(writer, FlatSeparator::Empty);
            }
            Ok::<_, FormatError>(())
        })?;
        let mut observed_facts = ChainArgumentFacts::default();
        let mut argument_facts = chain_facts.as_ref().map(|_| &mut observed_facts);
        let mut recorded = Vec::with_capacity(arguments.len());
        let sole_argument = arguments.len() == 1;
        let mut arguments = arguments
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .peekable();
        let mut previous = None;
        let policy = CallArgumentPolicy {
            trailing_comma: self.options.trailing_commas == TrailingCommas::All,
            protect_runtime_items,
        };
        while let Some(argument) = arguments.next() {
            let (prefix, mut item) = writer.record_with_value(|writer| {
                self.prepare_argument_slot(
                    argument,
                    arguments.peek().copied(),
                    previous,
                    content,
                    policy,
                    writer,
                )
            })?;
            if previous.is_none() && head.first_mode == ContentMode::Verbatim {
                item.set_leading_mode(head.first_mode);
            }
            let selection = selected
                .take_if(|_| argument == selected_argument && item.mode == ContentMode::Formatted);
            let (value, tail) = if let Some(selection) = selection
                && selection.can_use_selected_layout(self, &item)
            {
                let mut facts = argument_facts.as_deref_mut();
                if let Some(facts) = facts.as_deref_mut() {
                    facts.has_function |= matches!(&selection, SelectedArgument::Callback(_));
                }
                let record_value = |formatter: &mut Self| {
                    Ok::<_, FormatError>(match selection {
                        SelectedArgument::Callback(mut selected) => {
                            let (mut value, tail) = formatter.record_callback(
                                &mut selected,
                                sole_argument,
                                head.constructor,
                                head.jsx_call,
                                head.independent_callback,
                                writer,
                            )?;
                            if tail.as_ref().is_some_and(|tail| !tail.comments.is_empty())
                                && let RecordedValue::Callback { normal, .. } = value
                            {
                                value = RecordedValue::Ordinary(normal);
                            }
                            if matches!(value, RecordedValue::Callback { .. }) {
                                outcome = SelectionOutcome::Callback;
                            }
                            (value, tail)
                        }
                        SelectedArgument::FinalObject(selected) => {
                            let object = formatter.record_object_argument(
                                selected.expression,
                                selected.object,
                                writer,
                            )?;
                            outcome = SelectionOutcome::FinalObject {
                                has_forced: object.forced.is_some(),
                            };
                            (RecordedValue::FinalObject(object), None)
                        }
                        SelectedArgument::FinalArray(selected) => {
                            match formatter.record_array_argument(
                                selected.expression,
                                selected.array,
                                selected.arity,
                                writer,
                            )? {
                                RecordedArrayArgument::Selected(array) => {
                                    outcome = SelectionOutcome::FinalArray {
                                        has_forced: array.forced.is_some(),
                                    };
                                    (RecordedValue::FinalArray(array), None)
                                }
                                RecordedArrayArgument::Ordinary(value) => {
                                    (RecordedValue::Ordinary(value), None)
                                }
                            }
                        }
                        SelectedArgument::TypeWrapped(selected) => {
                            let (value, tail) = writer.record_with_value(|writer| {
                                formatter.format_expression_prepared(
                                    selected.expression,
                                    Some(selected.content),
                                    ExpressionContext::at(ExpressionPosition::Nested),
                                    writer,
                                )
                            })?;
                            outcome = SelectionOutcome::TypeWrapped {
                                has_forced: !value.preferred_breaks(),
                            };
                            (RecordedValue::TypeWrapped(value), tail)
                        }
                    })
                };
                if let Some(facts) = facts
                    && !facts.source_expanded_object
                {
                    let ((value, tail), expanded) =
                        self.observe_source_object_expansion(record_value)?;
                    facts.observe_object_expansion(expanded, value.normal().has_intrinsic_lines());
                    (value, tail)
                } else {
                    record_value(self)?
                }
            } else {
                let (value, tail) = writer.record_with_value(|writer| {
                    self.format_argument_with_chain_facts(
                        argument,
                        item.mode,
                        head.binary_indent,
                        head.jsx_call,
                        argument_facts.as_deref_mut(),
                        writer,
                    )
                })?;
                (RecordedValue::Ordinary(value), tail)
            };
            let (suffix, boundary) = writer.record_with_value(|writer| {
                self.finish_runtime_argument(
                    item,
                    tail,
                    head.closing,
                    protect_runtime_items,
                    writer,
                )
            })?;
            previous = Some(boundary);
            recorded.push(RecordedArgument {
                prefix,
                value,
                suffix,
            });
        }
        let (closing, ()) = writer.record_with_value(|writer| {
            let end = previous.map_or(content.start, |boundary| boundary.end);
            let end = self.format_argument_dangling(Span::new(end, content.end), writer)?;
            previous
                .and_then(|boundary| boundary.terminal_close)
                .unwrap_or_else(|| head.closing.constraint(self, end, content.end))
                .write_breakable(writer, FlatSeparator::Empty);
            Ok::<_, FormatError>(())
        })?;
        let fallback_group = match outcome {
            SelectionOutcome::Ordinary => head.ordinary_group,
            _ => ArgumentGroup::Local,
        };
        // A rejected callback expansion owns a broken argument frame, even when
        // its neighbor only requested source layout. Chain measurement must see
        // that complete frame instead of flattening the neighbor in isolation.
        let expand_fallback = matches!(outcome, SelectionOutcome::Callback)
            && recorded.iter().any(|item| match item.value {
                RecordedValue::Ordinary(value) => value.preferred_breaks(),
                RecordedValue::Callback {
                    signature: None,
                    layout: ExpressionLayout::Normal,
                    ..
                } => true,
                _ => false,
            });
        if let Some(facts) = chain_facts {
            facts.has_function |= observed_facts.has_function;
            // A locally expanded fallback owns its argument breaks. Only source
            // preferences that escape that frame can expand the enclosing chain.
            facts.source_expanded_object |=
                observed_facts.source_expanded_object && !expand_fallback;
        }
        let mut alternative = None;
        let (fallback, ()) = writer.record_with_value(|writer| {
            fallback_group.write(expand_fallback, writer, |writer| {
                if let Some(opening) = source_opening {
                    writer.write_fragment(opening);
                } else {
                    writer.text("(");
                }
                writer.indent(|writer| {
                    writer.write_fragment(opening);
                    for item in &recorded {
                        writer.write_fragment(item.prefix);
                        writer.write_fragment(item.value.normal());
                        writer.write_fragment(item.suffix);
                    }
                });
                writer.write_fragment(closing);
                writer.text(")");
            });
            Ok::<_, FormatError>(())
        })?;
        let policy = match outcome {
            SelectionOutcome::Callback => GroupingPolicy::Callback,
            SelectionOutcome::FinalObject { .. }
            | SelectionOutcome::FinalArray { .. }
            | SelectionOutcome::TypeWrapped { .. } => GroupingPolicy::FinalValue,
            SelectionOutcome::Ordinary => {
                writer.write_fragment(fallback);
                return Ok(None);
            }
        };
        if source_opening.is_none()
            && let Some(grouped_items) = recorded
                .iter()
                .map(|item| item.try_group(policy))
                .collect::<Option<Vec<_>>>()
            && let Some(opening) = grouping_view(opening, policy)
            && let Some(closing) = GroupedClosing::prepare(&grouped_items, closing, policy)
        {
            // Expanding a selected argument also expands its surrounding syntax.
            // Conditional groups isolate candidate-local requests, so the call
            // owner emits this explicitly, as Prettier's willBreak check does.
            if fallback.preferred_breaks() {
                writer.break_parent();
            }
            let (grouped, ()) = writer.record_with_value(|writer| {
                write_grouped_arguments(opening, &grouped_items, closing, false, writer);
                Ok::<_, FormatError>(())
            })?;
            let expanded = if matches!(
                outcome,
                SelectionOutcome::FinalObject { has_forced: true }
                    | SelectionOutcome::FinalArray { has_forced: true }
                    | SelectionOutcome::TypeWrapped { has_forced: true }
            ) || matches!(outcome, SelectionOutcome::Callback)
                && grouped_items
                    .iter()
                    .any(|item| matches!(item.value, GroupedValue::Callback { .. }))
            {
                let (expanded, ()) = writer.record_with_value(|writer| {
                    write_grouped_arguments(opening, &grouped_items, closing, true, writer);
                    Ok::<_, FormatError>(())
                })?;
                Some(expanded)
            } else {
                None
            };
            if alternatives == CallAlternatives::Record {
                let expanded = expanded.unwrap_or(grouped);
                alternative = match outcome {
                    SelectionOutcome::FinalArray { .. } => {
                        Some(ChainArgumentExpansion::Array(expanded))
                    }
                    SelectionOutcome::FinalObject { .. } => grouped
                        .try_flat()
                        .map(|flat| ChainArgumentExpansion::Object { flat, expanded }),
                    _ => None,
                };
            }
            if let Some(expanded) = expanded {
                writer.write_alternatives(&[grouped, expanded], fallback);
            } else {
                writer.write_alternatives(&[grouped], fallback);
            }
        } else {
            writer.write_fragment(fallback);
        }
        Ok(alternative)
    }
}

fn write_grouped_arguments<'a>(
    opening: FlatFragment<'a>,
    items: &[GroupedArgument<'a>],
    closing: GroupedClosing<'a>,
    expand_body: bool,
    writer: &mut Writer<'a>,
) {
    writer.text("(");
    writer.write_flat_fragment(opening);
    for item in items {
        writer.write_flat_fragment(item.prefix);
        match item.value {
            GroupedValue::Ordinary(value) => writer.write_flat_fragment(value),
            GroupedValue::Retained(value) => writer.write_fragment(value),
            GroupedValue::TypeWrapped(value) => {
                if expand_body {
                    writer.group(true, |writer| writer.write_fragment(value));
                } else {
                    writer.write_fragment(value);
                }
            }
            GroupedValue::FinalObject(object) => {
                let value = if expand_body {
                    object.forced.unwrap_or(object.normal)
                } else {
                    object.normal
                };
                writer.write_fragment(value);
            }
            GroupedValue::FinalArray(array) => {
                let value = if expand_body {
                    array.forced.unwrap_or(array.normal)
                } else {
                    array.normal
                };
                writer.write_fragment(value);
            }
            GroupedValue::Callback {
                signature,
                body: CallbackBody::Terminal(body),
                suffix,
            } => {
                match signature {
                    GroupedSignature::Independent(signature)
                    | GroupedSignature::CallFit(signature) => writer.write_fragment(signature),
                    GroupedSignature::Flat(signature) => writer.write_flat_fragment(signature),
                }
                writer.group(expand_body, |writer| {
                    writer.write_fragment(body);
                    writer.write_fragment(suffix);
                    closing.write(writer);
                });
                writer.text(")");
                return;
            }
            GroupedValue::Callback {
                signature,
                body: CallbackBody::Retained(body),
                ..
            } => match signature {
                GroupedSignature::Independent(signature) => {
                    writer.group(expand_body, |writer| {
                        writer.write_fragment(signature);
                        writer.write_fragment(body);
                    });
                }
                GroupedSignature::CallFit(signature) => {
                    writer.write_fragment(signature);
                    writer.group(expand_body, |writer| writer.write_fragment(body));
                }
                GroupedSignature::Flat(signature) => {
                    writer.write_flat_fragment(signature);
                    writer.group(expand_body, |writer| writer.write_fragment(body));
                }
            },
        }
        writer.write_flat_fragment(item.suffix);
    }
    closing.write(writer);
    writer.text(")");
}

#[cfg(test)]
mod tests {
    use super::{
        CallArgumentFrame, CallFrameRole, ExpressionContext, ExpressionPosition, ParameterFrame,
    };
    use crate::formatter::with_call_claims;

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
