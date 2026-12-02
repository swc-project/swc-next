//! The argument list chooses among the layouts offered by its real arguments.

use super::callback::{
    CallbackBody, CallbackRecording, GroupedSignature, RecordedCallback, SelectedCallback,
};
use super::{
    ArgumentBreaks, ArgumentGroup, ArgumentHead, ArgumentListLayout, CallAlternatives,
    CallArgumentFrame, ChainArgumentExpansion, ChainArgumentFacts, SelectedArgumentSequence,
};
use crate::formatter::expressions::arrays::{
    ArrayArgumentArity, RecordedArray, RecordedArrayArgument,
};
use crate::formatter::expressions::objects::RecordedObject;
use crate::formatter::expressions::parentheses::ExpressionContent;
use crate::formatter::expressions::{
    ExpressionContext, ExpressionLayout, ExpressionOutput, ExpressionPosition, Formatter,
};
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::lists::PreparedItem;
use crate::formatter::suppression::ContentMode;
use crate::{
    FormatError, TrailingCommas,
    document::{FlatFragment, Fragment, Writer},
};
use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrayExpression, Expr, ExprData, GetSpan, ObjectExpression,
    ObjectPropertyKindData, PropertyKeyData, SimpleAssignmentTargetData, Span, SubRange,
    UnaryOperator,
};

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
            Self::Callback(callback) => callback.accepts_boundary(formatter, item),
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
    Callback(RecordedCallback<'a>),
}

impl<'a> RecordedValue<'a> {
    fn normal(&self) -> Fragment<'a> {
        match self {
            Self::Ordinary(normal) | Self::TypeWrapped(normal) => *normal,
            Self::Callback(callback) => callback.normal,
            Self::FinalObject(object) => object.normal,
            Self::FinalArray(array) => array.normal,
        }
    }
}

struct RecordedArgument<'a> {
    prefix: Fragment<'a>,
    value: RecordedValue<'a>,
    suffix: Fragment<'a>,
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
            RecordedValue::Callback(RecordedCallback {
                signature,
                body,
                normal,
                layout,
            }) => {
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
        let argument = items.next_back()?;
        if arguments.len() == 2
            && let Some(first) = items.clone().next()
            && let Some(callback) = self.first_callback_argument(first)
            && let ArgumentData::Expr(expression) = ast.argument_data(argument)
            && self.short_callback_neighbor(expression)
        {
            return Some(SelectedArgument::Callback(callback));
        }
        let ArgumentData::Expr(expression) = ast.argument_data(argument) else {
            return None;
        };
        let content = self.expression_content(expression);
        let clear_parentheses = !content.has_parentheses_comments();
        match content.data {
            ExprData::ArrowFunctionExpression(_)
            | ExprData::Function(_)
            | ExprData::ParenthesizedExpression(_) => self
                .last_callback_argument(argument, &content, items.next_back())
                .map(SelectedArgument::Callback),
            ExprData::TsAsExpression(_) | ExprData::TsSatisfiesExpression(_)
                if clear_parentheses =>
            {
                self.select_type_wrapped_argument(
                    argument,
                    expression,
                    content,
                    items.next_back(),
                    arguments.len(),
                )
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
                Some(SelectedArgument::FinalObject(SelectedObject {
                    argument,
                    expression,
                    object,
                }))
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
                Some(SelectedArgument::FinalArray(SelectedArray {
                    argument,
                    expression,
                    array,
                    arity: if arguments.len() == 1 {
                        ArrayArgumentArity::Single
                    } else {
                        ArrayArgumentArity::Multiple
                    },
                }))
            }
            _ => None,
        }
    }

    /// A comment between otherwise empty delimiters is still argument content.
    fn collection_argument_is_empty(&self, no_elements: bool, span: Span) -> bool {
        no_elements && !self.source_has_comment_in_range(span)
    }

    pub(super) fn sole_collection_argument_can_hug(&self, expression: Expr) -> bool {
        let outer = self.expression_data(expression);
        if matches!(
            outer,
            ExprData::ArrayExpression(_) | ExprData::ObjectExpression(_)
        ) {
            return true;
        }
        match self.type_wrapped_argument_content(outer) {
            Some(ExprData::ArrayExpression(array)) => !array.elements(self.ast).is_empty(),
            Some(ExprData::ObjectExpression(object)) => !object.properties(self.ast).is_empty(),
            _ => false,
        }
    }

    /// Inspect the assertion's contents while its syntax and comments keep their owners.
    fn type_wrapped_argument_content(&self, mut data: ExprData) -> Option<ExprData> {
        let ast = self.ast;
        loop {
            let operand = match data {
                ExprData::TsAsExpression(assertion) => assertion.expression(ast),
                ExprData::TsSatisfiesExpression(assertion) => assertion.expression(ast),
                ExprData::TsTypeAssertion(assertion) => assertion.expression(ast),
                _ => return Some(data),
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
    }

    fn select_type_wrapped_argument(
        &self,
        argument: Argument,
        expression: Expr,
        content: ExpressionContent,
        previous: Option<Argument>,
        arity: usize,
    ) -> Option<SelectedArgument> {
        // Adjacent arguments compare their outer syntax. The operand determines
        // whether the selected argument can break inside its own frame.
        if previous
            .and_then(|argument| self.unwrapped_argument_data(argument))
            .is_some_and(|data| {
                std::mem::discriminant(&data) == std::mem::discriminant(&content.data)
            })
        {
            return None;
        }
        let operand = self.type_wrapped_argument_content(content.data)?;
        let ast = self.ast;
        let eligible = match operand {
            ExprData::ObjectExpression(_) | ExprData::ArrayExpression(_) if arity == 1 => {
                self.source_has_comment_in_range(argument.span(ast))
            }
            ExprData::ObjectExpression(object) => !self
                .collection_argument_is_empty(object.properties(ast).is_empty(), object.span(ast)),
            ExprData::ArrayExpression(array) => {
                !self.collection_argument_is_empty(array.elements(ast).is_empty(), array.span(ast))
            }
            ExprData::Function(_) => true,
            ExprData::ArrowFunctionExpression(arrow) => self.callback_can_expand(arrow).is_some(),
            _ => false,
        };
        eligible.then_some(SelectedArgument::TypeWrapped(SelectedTypeWrapped {
            argument,
            expression,
            content,
        }))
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

    pub(in crate::formatter::expressions) fn simple_call_argument(
        &self,
        argument: Argument,
        depth: u8,
    ) -> bool {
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
        let mut source_sensitive_array = false;
        let (opening, ()) = writer.record_with_value(|writer| {
            if let Some(opening) = head.source_opening {
                opening
                    .following
                    .write_breakable(writer, FlatSeparator::Empty);
            } else {
                self.write_list_opening(content, head.covered_opening, writer);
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
        let layout = ArgumentListLayout {
            content,
            first_mode: head.first_mode,
            frame: CallArgumentFrame::Ordinary,
            covered_ranges: &[],
            trailing_comma: self.options.trailing_commas == TrailingCommas::All,
            protect_runtime_items,
        };
        while let Some(argument) = arguments.next() {
            let (prefix, (item, terminal_line)) = writer.record_with_value(|writer| {
                self.prepare_argument_slot(
                    argument,
                    arguments.peek().copied(),
                    previous,
                    &layout,
                    writer,
                )
            })?;
            let selection = selected
                .take_if(|_| argument == selected_argument && item.mode == ContentMode::Formatted);
            let (value, output) = if let Some(selection) = selection
                && selection.can_use_selected_layout(self, &item)
            {
                let mut facts = argument_facts.as_deref_mut();
                if let Some(facts) = facts.as_deref_mut() {
                    facts.has_function |= matches!(&selection, SelectedArgument::Callback(_));
                }
                let record = |formatter: &mut Self| {
                    Ok::<_, FormatError>(match selection {
                        SelectedArgument::Callback(mut selected) => {
                            let (callback, output) = formatter.record_callback(
                                &mut selected,
                                sole_argument,
                                head.constructor,
                                head.jsx_call,
                                head.independent_callback,
                                writer,
                            )?;
                            let value = match callback {
                                CallbackRecording::Formatted(callback)
                                    if output
                                        .pending
                                        .as_ref()
                                        .is_none_or(|tail| tail.comments.is_empty()) =>
                                {
                                    outcome = SelectionOutcome::Callback;
                                    RecordedValue::Callback(callback)
                                }
                                CallbackRecording::Formatted(callback) => {
                                    RecordedValue::Ordinary(callback.normal)
                                }
                                CallbackRecording::Verbatim(normal) => {
                                    RecordedValue::Ordinary(normal)
                                }
                            };
                            (value, output)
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
                            (
                                RecordedValue::FinalObject(object),
                                ExpressionOutput::closed(None),
                            )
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
                                    (
                                        RecordedValue::FinalArray(array),
                                        ExpressionOutput::closed(None),
                                    )
                                }
                                RecordedArrayArgument::Ordinary(value) => (
                                    RecordedValue::Ordinary(value),
                                    ExpressionOutput::closed(None),
                                ),
                            }
                        }
                        SelectedArgument::TypeWrapped(selected) => {
                            let (value, output) = writer.record_with_value(|writer| {
                                formatter.format_expression_prepared_output(
                                    selected.expression,
                                    Some(selected.content),
                                    ExpressionContext::at(ExpressionPosition::Nested),
                                    writer,
                                )
                            })?;
                            outcome = SelectionOutcome::TypeWrapped {
                                has_forced: !value.preferred_breaks(),
                            };
                            (RecordedValue::TypeWrapped(value), output)
                        }
                    })
                };
                let record_value = |formatter: &mut Self| {
                    formatter.with_covered_item_end(item.item_end(), terminal_line, record)
                };
                if let Some(facts) = facts
                    && facts.breaks != ArgumentBreaks::Independent
                {
                    let ((value, output), objects) = self.observe_source_objects(record_value)?;
                    if matches!(value, RecordedValue::FinalArray(_)) {
                        source_sensitive_array = objects.source_sensitive();
                    }
                    facts.observe_value(objects.expanded(), value.normal());
                    (value, output)
                } else {
                    record_value(self)?
                }
            } else {
                let (value, output) =
                    self.with_covered_item_end(item.item_end(), terminal_line, |formatter| {
                        formatter.record_argument_with_chain_facts(
                            argument,
                            item.mode,
                            head.binary_indent,
                            head.jsx_call,
                            argument_facts.as_deref_mut(),
                            writer,
                        )
                    })?;
                (RecordedValue::Ordinary(value), output)
            };
            let (suffix, boundary) = writer.record_with_value(|writer| {
                self.finish_delimited_item_with_closing(item, output.pending, head.closing, writer)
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
                RecordedValue::Callback(RecordedCallback {
                    signature: None,
                    layout: ExpressionLayout::Normal,
                    ..
                }) => true,
                _ => false,
            });
        if let Some(facts) = chain_facts {
            if expand_fallback {
                observed_facts.breaks = ArgumentBreaks::Independent;
            }
            facts.merge(observed_facts);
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
            let (grouped, ()) = writer.record_with_value(|writer| {
                write_grouped_arguments(opening, &grouped_items, closing, false, writer);
                Ok::<_, FormatError>(())
            })?;
            // Conditional groups isolate breaks. Propagate the breaks in the
            // layout that the enclosing expression measures.
            if grouped.preferred_breaks() {
                writer.break_parent();
            }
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
                    // Width-only arrays can break with the chain. Keep the local
                    // collection layout available on both passes when an object
                    // inside the array can acquire a source-preserved newline.
                    SelectionOutcome::FinalArray { has_forced }
                        if !has_forced || source_sensitive_array =>
                    {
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
                signature.write(writer);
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
