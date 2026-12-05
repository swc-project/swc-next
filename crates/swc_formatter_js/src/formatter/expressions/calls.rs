//! Callees and source-owned argument delimiters.
use super::arguments::{ArgumentGroup, CallArgumentFrame, SourceArguments};
use super::chains::{FluentChainEligibility, RhsCallChainOwnership};
use super::members::PreparedMember;
use super::parentheses::ExpressionContent;
use super::{AccessKind, EmittedHeadBinding, OperandIndent};
use super::{
    CallArgumentOwner, ExpressionContext, ExpressionHeadStep, ExpressionPosition, Formatter,
    JsxCallbackContext, MemberLayout, TailOwner,
};
use crate::formatter::comments::{CommentBinding, ExpressionTail};
use crate::formatter::literals::StringContext;
use crate::formatter::suppression::ContentMode;
use crate::formatter::types::generics::CallTypeArgumentLayout;
use crate::{FormatError, document::Writer};
use swc_next_ecma_ast::ArgumentData;
use swc_next_ecma_ast::{
    Argument, ArrowFunctionBodyData, ArrowFunctionExpression, CallExpression, Expr, ExprData,
    GetSpan, MemberExpression, PropertyKeyData, Span, SubRange, TsTypeParameterInstantiation,
};
enum TestCallee {
    It,
    Describe,
    Test,
    TestDescribe,
    ParallelOrSerial,
    Terminal,
}

enum ModuleCallee {
    Define,
    Require,
    Resolve,
    ImportMeta,
    Terminal,
}

struct CompactCallee {
    head: Expr,
    enclosed_optional_chain: bool,
}

pub(super) struct CallCallee {
    pub(super) expression: Expr,
    pub(super) mode: ContentMode,
    pub(super) access: AccessKind,
    pub(super) curried_call: Option<CallExpression>,
}

impl CallCallee {
    pub(super) fn context<'ast>(
        &self,
        context: ExpressionContext<'ast>,
    ) -> ExpressionContext<'ast> {
        let mut callee = ExpressionContext::at(ExpressionPosition::CallCallee {
            access: self.access,
            curried_call: self.curried_call,
        })
        .with_parent_head(context)
        .with_tail_owner(TailOwner::ParentOperation)
        .with_content_mode(self.mode);
        callee.member_chain_layout = context.member_chain_layout;
        callee.conditional_envelope = context.conditional_envelope.chain_head();
        callee
    }
}
impl<'ast, 'source> Formatter<'ast, 'source> {
    /// Only source-clear short call frames can exchange an operator break
    /// for the break supplied by their type argument layout.
    pub(super) fn call_rhs_layout(
        &self,
        call: CallExpression,
        types: TsTypeParameterInstantiation,
    ) -> Option<CallTypeArgumentLayout> {
        let layout = self.call_type_argument_layout(types)?;
        let span = call.span(self.ast);
        (self.call_span_is_source_clear(span)
            && self.rhs_call_chain_ownership(call, span, Some(call))
                == Some(RhsCallChainOwnership::Compact))
        .then_some(layout)
    }

    /// Classify values after the chain owner has checked diagnostic coverage.
    /// It separately validates each frame's immutable comment window.
    pub(super) fn call_has_short_rhs_frame(
        &self,
        call: CallExpression,
        has_layout_candidates: bool,
    ) -> bool {
        self.assignment_call_values_are_short(call)
            && (has_layout_candidates
                || call
                    .type_arguments(self.ast)
                    .is_none_or(|types| self.call_type_arguments_are_compact(types)))
    }

    fn assignment_call_values_are_short(&self, call: CallExpression) -> bool {
        let ast = self.ast;
        let arguments = call.arguments(ast);
        match arguments.len() {
            0 => true,
            1 => {
                let Some(first) = arguments.first() else {
                    return false;
                };
                let argument = ast.get_node_in_sub_range(first);
                let ArgumentData::Expr(expression) = ast.argument_data(argument) else {
                    return false;
                };
                self.assignment_call_argument_is_short(expression)
            }
            _ => false,
        }
    }

    fn assignment_call_argument_is_short(&self, mut expression: Expr) -> bool {
        let ast = self.ast;
        let threshold = usize::from(self.options.line_width) / 4;
        loop {
            let data = self.expression_data(expression);
            return match data {
                ExprData::IdentifierReference(identifier) => {
                    rhs_text_is_short(ast.get_utf8(identifier.name(ast)), threshold)
                }
                ExprData::UnaryExpression(unary) => {
                    expression = unary.argument(ast);
                    continue;
                }
                ExprData::RegExpLiteral(literal) => {
                    rhs_text_is_short(ast.get_utf8(literal.pattern(ast)), threshold)
                }
                ExprData::StringLiteral(literal) => {
                    let text = self.string_literal_text(literal, StringContext::Expression);
                    rhs_text_is_short(&text, threshold)
                }
                ExprData::TemplateLiteral(template) => self
                    .single_template_raw(template)
                    .is_some_and(|raw| !raw.contains('\n') && rhs_text_is_short(raw, threshold)),
                ExprData::CallExpression(call) => {
                    call.arguments(ast).is_empty()
                        && threshold >= 2
                        && matches!(
                            ast.expr_data(call.callee(ast)),
                            ExprData::IdentifierReference(identifier)
                                if rhs_text_is_short(ast.get_utf8(identifier.name(ast)), threshold - 2)
                        )
                }
                ExprData::ThisExpression(_)
                | ExprData::NullLiteral(_)
                | ExprData::BigIntLiteral(_)
                | ExprData::BooleanLiteral(_)
                | ExprData::NumericLiteral(_) => true,
                _ => false,
            };
        }
    }

    pub(super) fn call_span_is_source_clear(&self, span: Span) -> bool {
        !self.diagnostic_range_is_sensitive(span)
            && self.source_comments_overlapping(span).is_empty()
    }

    fn compact_member_callee(&self, mut current: Expr) -> Option<CompactCallee> {
        let mut enclosed_optional_chain = false;
        loop {
            current = match self.expression_data(current) {
                ExprData::MemberExpression(member) => {
                    let object = member.object(self.ast);
                    // An ordinary receiver can require a blank-line boundary only
                    // after a call, which the next iteration already rejects.
                    // A retained pair or suppression has its own source owner.
                    if self.has_suppression
                        || object.as_parenthesized_expression(self.ast).is_some()
                    {
                        let head = self.prepare_member_head(member).ok()?;
                        if self.source_clear_member_has_chain_barrier(&head).ok()? {
                            return None;
                        }
                    }
                    object
                }
                ExprData::TsNonNullExpression(node) => node.expression(self.ast),
                ExprData::ChainExpression(node) => {
                    enclosed_optional_chain |= matches!(
                        self.ast.expr_data(current),
                        ExprData::ParenthesizedExpression(_)
                    );
                    node.expression(self.ast)
                }
                ExprData::CallExpression(_) => return None,
                _ => {
                    return Some(CompactCallee {
                        head: current,
                        enclosed_optional_chain,
                    });
                }
            };
        }
    }

    /// A single call owns its static prefix and arguments even when terminal
    /// lookups follow. Source-owned and optional-chain boundaries keep their
    /// complete operation printer.
    pub(super) fn call_owns_member_continuation(
        &self,
        call: CallExpression,
        terminal: MemberExpression,
    ) -> bool {
        let callee = call.callee(self.ast);
        matches!(self.ast.expr_data(callee), ExprData::MemberExpression(_))
            && self.call_span_is_source_clear(terminal.span(self.ast))
            && self.source_cast_head(callee).is_none()
            && self
                .compact_member_callee(callee)
                .is_some_and(|path| !path.enclosed_optional_chain)
    }

    fn call_member_callee_is_compact(
        &self,
        expression: Expr,
        context: ExpressionContext<'ast>,
    ) -> bool {
        let span = expression.span(self.ast);
        if self.diagnostic_range_is_sensitive(span) {
            return false;
        }
        let Some(CompactCallee { head, .. }) = self.compact_member_callee(expression) else {
            return false;
        };
        let emitted = context.emitted_head_binding;
        // A bound packet or cast can begin before the callee span. Its
        // structured receiver keeps the source-owned continuation frame.
        if context.protected_head_start.is_some()
            || !matches!(emitted, EmittedHeadBinding::Absent)
            || self.source_cast_head(head).is_some()
        {
            let data = self.expression_data(head);
            if !super::chains::atomic_chain_head(data) && !matches!(data, ExprData::Super(_)) {
                return false;
            }
        }
        let comments = self.source_comments_overlapping(span);
        if comments.is_empty() {
            return true;
        }
        let EmittedHeadBinding::Resolved {
            packet,
            binding: CommentBinding::Unbound,
        } = emitted
        else {
            return false;
        };
        // The complete unbound packet is emitted before the callee. Every
        // other source comment still prevents compact receiver layout.
        comments
            .first()
            .is_some_and(|first| first.span.start == packet.start)
            && comments
                .last()
                .is_some_and(|last| last.span.end == packet.end)
    }

    pub(super) fn source_call_head(
        &self,
        call: CallExpression,
        context: ExpressionContext<'ast>,
    ) -> Result<ExpressionHeadStep<'ast>, FormatError> {
        if context.is_verbatim() {
            return Ok(ExpressionHeadStep::Verbatim(Expr::CallExpression(call)));
        }
        let callee = if self.has_suppression {
            let arguments = self.source_call(call, &context)?;
            if arguments.call_mode == ContentMode::Verbatim {
                return Ok(ExpressionHeadStep::Verbatim(Expr::CallExpression(call)));
            }
            arguments.callee_head()
        } else {
            self.formatted_call_callee(call)
        };
        Ok(ExpressionHeadStep::Operand(
            callee.expression,
            callee.context(context),
        ))
    }

    fn formatted_call_callee(&self, call: CallExpression) -> CallCallee {
        let ast = self.ast;
        let expression = call.callee(ast);
        let access = if call.optional(ast) {
            AccessKind::Optional
        } else {
            AccessKind::Ordinary
        };
        let mode = ContentMode::Formatted;
        let curried_call = self.curried_call_callee(expression, call.arguments(ast), mode);
        CallCallee {
            expression,
            access,
            mode,
            curried_call,
        }
    }
    /// The RHS spine owner has verified this call's suffix window.
    /// Suppression still uses the complete source argument owner.
    pub(super) fn rhs_call_callee(
        &self,
        call: CallExpression,
        context: ExpressionContext<'ast>,
    ) -> Option<CallCallee> {
        let ast = self.ast;
        if self.has_suppression || call.type_arguments(ast).is_some() {
            let source = self.source_call(call, &context).ok()?;
            if source.call_mode != ContentMode::Formatted
                || source.callee_mode != ContentMode::Formatted
                || source.has_outside_prefix()
            {
                return None;
            }
            return Some(source.callee_head());
        }
        let callee = self.formatted_call_callee(call);
        self.source_clear_argument_opening(
            call.arguments(ast),
            callee.expression,
            call.span(ast).end,
            callee.access,
        )
        .then_some(callee)
    }

    /// Only a possible template argument can give an otherwise fluent call its
    /// own frame. The normal call and chain printers prepare their own lists.
    pub(super) fn call_has_multiline_template_frame(
        &self,
        call: CallExpression,
        context: &ExpressionContext<'ast>,
    ) -> Result<bool, FormatError> {
        let ast = self.ast;
        let arguments = call.arguments(ast);
        if arguments.len() != 1 {
            return Ok(false);
        }
        let Some(argument) = arguments.get_node(ast, 0) else {
            return Ok(false);
        };
        if !matches!(ast.argument_data(argument), ArgumentData::Expr(expression)
            if matches!(ast.expr_data(expression),
                ExprData::TemplateLiteral(_)
                    | ExprData::TaggedTemplateExpression(_)
                    | ExprData::ParenthesizedExpression(_)))
        {
            return Ok(false);
        }
        Ok(self
            .source_call(call, context)?
            .has_multiline_template_frame())
    }

    pub(super) fn format_call(
        &mut self,
        call: CallExpression,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let arguments = self.source_call(call, &context)?;
        if arguments.call_mode == ContentMode::Verbatim {
            self.format_verbatim_expression(Expr::CallExpression(call), context, writer)?;
            return Ok(None);
        }
        let mut callee_context = arguments.callee_context(context);
        let member_callee = arguments.callee_mode == ContentMode::Formatted
            && !arguments.has_fixed_argument_frame()
            && matches!(
                self.expression_data(arguments.callee),
                ExprData::MemberExpression(_)
            )
            && self.expression_needs_parentheses(
                self.ast.expr_data(arguments.callee),
                callee_context.position,
                arguments.callee_mode,
            ) != Some(true)
            && !arguments.has_outside_prefix();
        if matches!(
            callee_context.emitted_head_binding,
            EmittedHeadBinding::Pending
        ) {
            // Resolve the complete emitted call once, then carry its packet fact
            // through the lexical callee/receiver path to the original printer.
            let exposed = if arguments.callee_mode == ContentMode::Formatted {
                self.exposed_expression_head(arguments.callee, &callee_context)?
            } else {
                None
            };
            callee_context.emitted_head_binding = match exposed {
                Some(exposed) => {
                    let comments = exposed.head.comments;
                    match comments.first().zip(comments.last()) {
                        Some((first, last)) => EmittedHeadBinding::Resolved {
                            packet: Span::new(first.span.start, last.span.end),
                            binding: self.prospective_expression_head_binding(
                                comments,
                                Expr::CallExpression(call),
                                exposed.binding,
                            ),
                        },
                        None => EmittedHeadBinding::Absent,
                    }
                }
                None => EmittedHeadBinding::Absent,
            };
        }
        if member_callee && self.call_member_callee_is_compact(arguments.callee, callee_context) {
            callee_context.member_layout = MemberLayout::Tight;
            callee_context.member_chain_layout = super::MemberChainLayout::Local;
        }
        // The containing curried call can own the complete member call's group.
        let group = arguments.group;
        if member_callee
            && callee_context.member_layout != MemberLayout::Tight
            && let Some((member, callee_context)) =
                self.direct_member_callee(arguments.callee, callee_context)?
        {
            return group.write(false, writer, |writer| {
                let (tail, frame) = self.format_member_callee(member, callee_context, writer)?;
                let write = |writer: &mut Writer<'ast>| {
                    self.format_source_arguments(&arguments, tail, writer)
                };
                frame.write(writer, write)
            });
        }
        let group_call = member_callee || arguments.curried_callee.is_some();
        let mut write = |writer: &mut Writer<'ast>| {
            let tail = self.format_expression(arguments.callee, callee_context, writer)?;
            self.format_source_arguments(&arguments, tail, writer)
        };
        if group_call {
            group.write(false, writer, write)
        } else {
            write(writer)
        }
    }

    fn direct_member_callee(
        &self,
        expression: Expr,
        mut context: ExpressionContext<'ast>,
    ) -> Result<Option<(PreparedMember<'ast>, ExpressionContext<'ast>)>, FormatError> {
        // Bound heads retain their complete expression-envelope printer.
        if context.protected_head_start.is_some()
            || self.diagnostic_range_is_sensitive(expression.span(self.ast))
            || matches!(context.emitted_head_binding,
                EmittedHeadBinding::Resolved { binding, .. }
                    if !matches!(binding, CommentBinding::Unbound))
        {
            return Ok(None);
        }
        let content = self.expression_content(expression);
        if content.has_parentheses_comments() {
            return Ok(None);
        }
        let data = content.data;
        let ExprData::MemberExpression(member) = data else {
            return Ok(None);
        };
        match self.fluent_chain_eligibility(data, context, self.expression_layout(expression)) {
            FluentChainEligibility::Fluent => return Ok(None),
            FluentChainEligibility::LocalMembers => {
                context.member_chain_layout = super::MemberChainLayout::Local;
            }
            FluentChainEligibility::Unqualified => {}
        }
        let member = self.source_member(member)?;
        if matches!(&member, PreparedMember::Formatted(member)
            if member.receiver_mode != ContentMode::Formatted)
        {
            return Ok(None);
        }
        Ok(Some((member, context)))
    }

    pub(super) fn source_call(
        &self,
        call: CallExpression,
        context: &ExpressionContext<'ast>,
    ) -> Result<SourceArguments<'ast>, FormatError> {
        let ast = self.ast;
        let callee = call.callee(ast);
        let call_arguments = call.arguments(ast);
        if let Some(templates) = &self.embedded_templates {
            templates.mark_graphql_arguments(self.ast, callee, call_arguments);
        }
        let access = if call.optional(ast) {
            AccessKind::Optional
        } else {
            AccessKind::Ordinary
        };
        let source = if let Some(node) = call.type_arguments(ast) {
            let types = self.prepare_expression_type_arguments(callee, node, access)?;
            self.source_arguments_after_types(call_arguments, callee, call.span(ast).end, types)
        } else {
            self.source_arguments(call_arguments, callee, call.span(ast).end, access)
        };
        let mut arguments =
            source.ok_or_else(|| self.unsupported("call opening boundary", call))?;
        arguments.allow_composition = !matches!(context.position, ExpressionPosition::Decorator);
        // Keep Boolean coercion operands aligned with ! and !!.
        // https://github.com/prettier/prettier/commit/c93e014c288aa94c22aa5641a71bf8d8be76d4ce
        if !call.optional(ast)
            && call_arguments.len() == 1
            && matches!(self.expression_data(callee), ExprData::IdentifierReference(identifier)
                if ast.get_utf8(identifier.name(ast)) == "Boolean")
        {
            arguments.binary_indent = OperandIndent::Parent;
        }
        if let Some(frame) = self.test_call_frame(call, &arguments) {
            arguments.frame = frame;
        } else if matches!(context.call_argument_owner,
            CallArgumentOwner::AngularTestWrapper(owner) if owner == call)
            && !call.optional(ast)
            && let Some(frame) = self.angular_wrapper_frame(&arguments)
        {
            arguments.frame = frame;
        }
        arguments.jsx_call = match context.jsx_callback {
            JsxCallbackContext::ContainerCall(owner) if owner == call => Some(call),
            _ => None,
        };
        arguments.group = if matches!(context.position,
            ExpressionPosition::CallCallee { curried_call: Some(curried), .. } if curried == call)
        {
            ArgumentGroup::ParentCall
        } else {
            ArgumentGroup::Local
        };
        if !arguments.has_fixed_argument_frame()
            && let Some(frame) = self.module_call_frame(call, context, &arguments)
        {
            arguments.frame = frame;
        }
        if matches!(arguments.frame, CallArgumentFrame::Ordinary)
            && matches!(context.call_argument_owner,
                CallArgumentOwner::DecoratedFunction(owner) if owner == call)
            && arguments.callee_mode == ContentMode::Formatted
            && let Some(callback) = self.decorated_function_callback(call)
        {
            arguments.frame = CallArgumentFrame::DecoratedFunction(callback);
        }
        arguments.curried_callee =
            self.curried_call_callee(callee, call_arguments, arguments.callee_mode);
        Ok(arguments)
    }
    pub(super) fn is_test_setup_callee(&self, expression: Expr) -> bool {
        let ast = self.ast;
        matches!(self.expression_data(expression), ExprData::IdentifierReference(identifier)
            if matches!(ast.get_utf8(identifier.name(ast)), "beforeEach" | "beforeAll" | "afterEach" | "afterAll"))
    }

    pub(super) fn is_test_callee(&self, expression: Expr) -> bool {
        self.test_callee(expression).is_some()
    }

    fn test_callee(&self, expression: Expr) -> Option<TestCallee> {
        let ast = self.ast;
        match self.expression_data(expression) {
            ExprData::IdentifierReference(identifier) => match ast.get_utf8(identifier.name(ast)) {
                "it" => Some(TestCallee::It),
                "describe" => Some(TestCallee::Describe),
                "test" => Some(TestCallee::Test),
                "skip" | "xit" | "xdescribe" | "xtest" | "fit" | "fdescribe" | "ftest" => {
                    Some(TestCallee::Terminal)
                }
                _ => None,
            },
            ExprData::MemberExpression(member)
                if !member.computed(ast) && !member.optional(ast) =>
            {
                let PropertyKeyData::IdentifierName(property) =
                    ast.property_key_data(member.property(ast))
                else {
                    return None;
                };
                let receiver = self.test_callee(member.object(ast))?;
                match (receiver, ast.get_utf8(property.name(ast))) {
                    (
                        TestCallee::It
                        | TestCallee::Describe
                        | TestCallee::Test
                        | TestCallee::TestDescribe,
                        "only" | "skip",
                    )
                    | (TestCallee::Test, "fixme" | "step")
                    | (TestCallee::TestDescribe, "fixme")
                    | (TestCallee::ParallelOrSerial, "only") => Some(TestCallee::Terminal),
                    (TestCallee::Test, "describe") => Some(TestCallee::TestDescribe),
                    (TestCallee::TestDescribe, "parallel" | "serial") => {
                        Some(TestCallee::ParallelOrSerial)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn module_call_frame(
        &self,
        call: CallExpression,
        context: &ExpressionContext<'ast>,
        list: &SourceArguments<'ast>,
    ) -> Option<CallArgumentFrame> {
        let ast = self.ast;
        if call.optional(ast) || list.callee_mode != ContentMode::Formatted {
            return None;
        }
        let module = self.module_callee(list.callee)?;
        if matches!(module, ModuleCallee::ImportMeta)
            || matches!(module, ModuleCallee::Define)
                && !matches!(context.position, ExpressionPosition::Statement(_))
        {
            return None;
        }
        let arguments = list.arguments();
        let mut items = arguments.iter().map(|id| ast.get_node_in_sub_range(id));
        let first = items.next()?;
        let data = match ast.argument_data(first) {
            ArgumentData::Expr(expression) => Some(self.expression_data(expression)),
            ArgumentData::SpreadElement(_) => None,
        };
        let definition = matches!(module, ModuleCallee::Define);
        let shape = if definition {
            arguments.len() == 1
                || arguments.len() == 2 && matches!(data, Some(ExprData::ArrayExpression(_)))
                || arguments.len() == 3
                    && matches!(data, Some(ExprData::StringLiteral(_)))
                    && items.next().is_some_and(|argument| {
                        matches!(ast.argument_data(argument), ArgumentData::Expr(expression)
                        if matches!(self.expression_data(expression), ExprData::ArrayExpression(_)))
                    })
        } else {
            matches!(module, ModuleCallee::Require) && arguments.len() > 1
                || arguments.len() == 1 && matches!(data, Some(ExprData::StringLiteral(_)))
        };
        shape.then(|| self.module_argument_frame(list, definition))
    }

    pub(in crate::formatter) fn is_require_call(&self, data: ExprData) -> bool {
        matches!(data, ExprData::CallExpression(call)
            if !call.optional(self.ast) && self.is_require_callee(call.callee(self.ast)))
    }

    pub(in crate::formatter) fn is_require_callee(&self, expression: Expr) -> bool {
        matches!(self.module_callee(expression), Some(ModuleCallee::Require))
    }

    fn module_callee(&self, expression: Expr) -> Option<ModuleCallee> {
        let ast = self.ast;
        match self.expression_data(expression) {
            ExprData::IdentifierReference(identifier) => match ast.get_utf8(identifier.name(ast)) {
                "require" => Some(ModuleCallee::Require),
                "define" => Some(ModuleCallee::Define),
                _ => None,
            },
            ExprData::MetaProperty(meta)
                if ast.get_utf8(meta.meta(ast).name(ast)) == "import"
                    && ast.get_utf8(meta.property(ast).name(ast)) == "meta" =>
            {
                Some(ModuleCallee::ImportMeta)
            }
            ExprData::MemberExpression(member)
                if !member.computed(ast) && !member.optional(ast) =>
            {
                let PropertyKeyData::IdentifierName(property) =
                    ast.property_key_data(member.property(ast))
                else {
                    return None;
                };
                let property = ast.get_utf8(property.name(ast));
                if !matches!(property, "resolve" | "paths") {
                    return None;
                }
                match (self.module_callee(member.object(ast))?, property) {
                    (ModuleCallee::Require, "resolve") => Some(ModuleCallee::Resolve),
                    (ModuleCallee::ImportMeta, "resolve") | (ModuleCallee::Resolve, "paths") => {
                        Some(ModuleCallee::Terminal)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub(in crate::formatter) fn decorated_function_call(
        &self,
        expression: Expr,
    ) -> Option<CallExpression> {
        self.decorated_function_call_content(&self.expression_content(expression))
    }

    pub(in crate::formatter) fn decorated_function_call_content(
        &self,
        content: &ExpressionContent,
    ) -> Option<CallExpression> {
        let ExprData::CallExpression(call) = content.data else {
            return None;
        };
        self.decorated_function_callback(call)?;
        Some(call)
    }

    fn decorated_function_callback(&self, call: CallExpression) -> Option<ArrowFunctionExpression> {
        let ast = self.ast;
        let arguments = call.arguments(ast);
        if call.optional(ast) || arguments.len() != 1 {
            return None;
        }
        let argument = ast.get_node_in_sub_range(arguments.first()?);
        let ArgumentData::Expr(expression) = ast.argument_data(argument) else {
            return None;
        };
        let ExprData::ArrowFunctionExpression(arrow) = self.expression_data(expression) else {
            return None;
        };
        if !matches!(
            ast.arrow_function_body_data(arrow.body(ast)),
            ArrowFunctionBodyData::FunctionBody(_)
        ) {
            return None;
        }
        let ExprData::CallExpression(factory) = self.expression_data(call.callee(ast)) else {
            return None;
        };
        if factory.optional(ast) {
            return None;
        }
        match self.expression_data(factory.callee(ast)) {
            ExprData::IdentifierReference(_) => Some(arrow),
            ExprData::MemberExpression(member)
                if !member.computed(ast)
                    && !member.optional(ast)
                    && matches!(
                        self.expression_data(member.object(ast)),
                        ExprData::IdentifierReference(_)
                    )
                    && matches!(
                        ast.property_key_data(member.property(ast)),
                        PropertyKeyData::IdentifierName(_)
                    ) =>
            {
                Some(arrow)
            }
            _ => None,
        }
    }

    fn curried_call_callee(
        &self,
        callee: Expr,
        arguments: SubRange<Argument>,
        mode: ContentMode,
    ) -> Option<CallExpression> {
        if arguments.is_empty() || mode != ContentMode::Formatted {
            return None;
        }
        match self.expression_data(callee) {
            ExprData::CallExpression(child)
                if child.arguments(self.ast).len() > arguments.len() =>
            {
                Some(child)
            }
            _ => None,
        }
    }
}

/// The lone-short policy counts JavaScript string length, not display columns.
fn rhs_text_is_short(text: &str, threshold: usize) -> bool {
    text.len() <= threshold || text.encode_utf16().take(threshold + 1).count() <= threshold
}
