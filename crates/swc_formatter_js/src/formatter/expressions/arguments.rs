//! Call argument selection, grouping, and recording for call chains.

mod callback;
mod layout;

use super::calls::CallCallee;
use super::typescript::ExpressionTypeArguments;
use super::{
    AccessKind, ArgumentValueOwner, ExpressionContext, ExpressionOutput, ExpressionPosition,
    Formatter, JsxCallbackContext, OperandIndent,
};
use crate::formatter::comments::{CommentRunLayout, ExpressionTail, InputPlacement, NodeHead};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lists::{
    DelimitedClose, FollowingItem, ItemBoundary, ItemHead, ItemOpening, ListLayout, PreparedItem,
    Separator, TrailingCommaPolicy,
};
use crate::formatter::suppression::ContentMode;
use crate::{
    FormatError, TrailingCommas,
    document::{Fragment, GroupId, Writer},
};
use callback::TestCallback;
use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrowFunctionExpression, CallExpression, Comment, CommentKind, Expr,
    ExprData, GetSpan, Span, SubRange, TemplateLiteral,
};

impl<'ast, 'source> Formatter<'ast, 'source> {
    // A comment on the parentheses keeps the argument's source boundary observable.
    fn unwrapped_argument_data(&self, argument: Argument) -> Option<ExprData> {
        let ArgumentData::Expr(expression) = self.ast.argument_data(argument) else {
            return None;
        };
        self.uncommented_operand_data(expression)
    }

    pub(super) fn prepare_call_argument_item(
        &mut self,
        item_span: Span,
        following: FollowingItem,
        span: Span,
        trailing_comma: bool,
        previous: Option<&ItemBoundary>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedItem, FormatError> {
        self.prepare_delimited_item_with_comments(
            item_span,
            following,
            span,
            TrailingCommaPolicy::optional(trailing_comma),
            ItemOpening {
                head: if previous.is_none() {
                    ItemHead::First
                } else {
                    ItemHead::Grouped
                },
                separator_transition: previous.and_then(|boundary| boundary.transition),
                layout: ListLayout::Lines,
            },
            writer,
        )
    }
}

/// The prefix ends at the opening parenthesis. Only the list owns its contents.
pub(super) struct SourceArguments<'ast> {
    arguments: SubRange<Argument>,
    first: Option<SourceFirstArgument>,
    delimiters: Span,
    pub(super) callee: Expr,
    pub(super) call: Option<CallExpression>,
    callee_span: Span,
    type_arguments: Option<ExpressionTypeArguments<'ast>>,
    optional_operator: Option<Span>,
    prefix: SourceArgumentPrefix<'ast>,
    prefix_mode: ContentMode,
    pub(super) callee_mode: ContentMode,
    /// An ignore inside an empty list owns the complete call, not an argument.
    pub(super) call_mode: ContentMode,
    pub(super) group: ArgumentGroup,
    pub(super) frame: CallArgumentFrame,
    pub(super) curried_callee: Option<CallExpression>,
    pub(super) allow_composition: bool,
    pub(super) jsx_call: Option<CallExpression>,
    pub(super) binary_indent: OperandIndent,
    pub(super) constructor: bool,
    template_argument: bool,
}

fn argument_opening_gap(prefix_start: u32, first: Option<Span>, end: u32) -> Span {
    Span::new(prefix_start, first.map_or(end - 1, |span| span.start))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TemplateArgumentLayout {
    Other,
    Ordinary,
    Multiline,
}

#[derive(Clone, Copy)]
struct SourceFirstArgument {
    node: Argument,
    /// An inline directive before `(` can bind the opener to the raw argument.
    opening: Option<Span>,
    mode: ContentMode,
}

/// The ordinary and selected layouts share the same source boundaries for each slot.
struct ArgumentListLayout {
    content: Span,
    first_mode: ContentMode,
    frame: CallArgumentFrame,
    trailing_comma: bool,
}

struct SelectedArgumentSequence {
    arguments: SubRange<Argument>,
    first: Argument,
    content: Span,
}

struct ArgumentHead {
    first_mode: ContentMode,
    source_opening: Option<Span>,
    ordinary_group: ArgumentGroup,
    /// Ordinary and selected layouts consume the same prepared list closer.
    closing: DelimitedClose,
    jsx_call: Option<CallExpression>,
    independent_callback: Option<ArrowFunctionExpression>,
    constructor: bool,
    binary_indent: OperandIndent,
}

#[derive(Clone, Copy)]
pub(super) enum CallArgumentFrame {
    Ordinary,
    /// The selected block arrow retains its complete signature's own groups.
    DecoratedFunction(ArrowFunctionExpression),
    Fixed {
        role: CallFrameRole,
        closing: LineConstraint,
    },
}

#[derive(Clone, Copy)]
pub(super) enum CallFrameRole {
    Module,
    TestCallback(TestCallback),
    TestWrapper {
        expression: Expr,
        call: CallExpression,
    },
    AngularWrapper,
    MultilineTemplate,
    CallbackDependencies,
}

impl CallArgumentFrame {
    pub(super) fn fixed(role: CallFrameRole) -> Self {
        Self::Fixed {
            role,
            closing: LineConstraint::Unconstrained,
        }
    }

    fn is_fixed(self) -> bool {
        matches!(self, Self::Fixed { .. })
    }

    fn independent_callback(self) -> Option<ArrowFunctionExpression> {
        match self {
            Self::DecoratedFunction(callback) => Some(callback),
            Self::Ordinary | Self::Fixed { .. } => None,
        }
    }

    fn angular_wrapper(self) -> Option<(Expr, CallExpression)> {
        match self {
            Self::Fixed {
                role: CallFrameRole::TestWrapper { expression, call },
                ..
            } => Some((expression, call)),
            _ => None,
        }
    }

    fn test_callback(self) -> Option<TestCallback> {
        match self {
            Self::Fixed {
                role: CallFrameRole::TestCallback(callback),
                ..
            } => Some(callback),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum ArgumentGroup {
    Local,
    ParentCall,
}

impl ArgumentGroup {
    pub(super) fn write<'a, T>(
        self,
        expand: bool,
        writer: &mut Writer<'a>,
        write: impl FnOnce(&mut Writer<'a>) -> T,
    ) -> T {
        match (self, expand) {
            (Self::ParentCall, false) => write(writer),
            _ => writer.group(expand, write),
        }
    }
}

impl<'ast> SourceArguments<'ast> {
    pub(super) fn arguments(&self) -> SubRange<Argument> {
        self.arguments
    }

    /// An empty call has no first argument that could own this ordinary packet.
    pub(super) fn empty_call_head(&self) -> Option<NodeHead<'ast>> {
        if !self.arguments.is_empty()
            || self.type_arguments.is_some()
            || self.callee_mode != ContentMode::Formatted
            || self.call_mode != ContentMode::Formatted
            || self.frame.is_fixed()
        {
            return None;
        }
        let comments = match self.prefix {
            SourceArgumentPrefix::Clear => &[][..],
            SourceArgumentPrefix::EmptyCallHead(comments) => comments,
            SourceArgumentPrefix::Commented => return None,
        };
        Some(NodeHead {
            comments,
            content_start: self.delimiters.start,
            layout: CommentRunLayout::GroupedLeading(self.delimiters.start),
            gap_end: None,
        })
    }

    /// Move the prepared packet without claiming it; the chain keeps its source order.
    pub(super) fn take_empty_call_head(&mut self) -> Option<NodeHead<'ast>> {
        let head = self.empty_call_head()?;
        self.prefix = SourceArgumentPrefix::Clear;
        Some(head)
    }

    pub(super) fn empty_argument_content(&self) -> Option<Span> {
        (self.arguments.is_empty() && self.call_mode == ContentMode::Formatted)
            .then(|| Span::new(self.delimiters.start + 1, self.delimiters.end - 1))
    }

    pub(super) fn access(&self) -> AccessKind {
        if let Some(types) = &self.type_arguments {
            return types.access;
        }
        if self.optional_operator.is_some() {
            AccessKind::Optional
        } else {
            AccessKind::Ordinary
        }
    }

    /// The selected argument frame preserves the callee's independent break.
    pub(super) fn has_fixed_argument_frame(&self) -> bool {
        self.frame.is_fixed()
    }

    pub(super) fn has_multiline_template_frame(&self) -> bool {
        matches!(
            self.frame,
            CallArgumentFrame::Fixed {
                role: CallFrameRole::MultilineTemplate,
                ..
            }
        )
    }

    pub(super) fn use_ordinary_template_frame(&mut self) {
        debug_assert!(self.has_multiline_template_frame());
        self.frame = CallArgumentFrame::Ordinary;
    }

    pub(super) fn has_outside_prefix(&self) -> bool {
        self.prefix.has_comments()
            || self
                .type_arguments
                .as_ref()
                .is_some_and(ExpressionTypeArguments::has_comments)
    }

    pub(super) fn callee_head(&self) -> CallCallee {
        CallCallee {
            expression: self.callee,
            access: self.access(),
            curried_call: self.curried_callee,
            mode: if self.call_mode == ContentMode::Verbatim {
                self.call_mode
            } else {
                self.callee_mode
            },
        }
    }

    pub(super) fn callee_context(
        &self,
        context: ExpressionContext<'ast>,
    ) -> ExpressionContext<'ast> {
        self.callee_head().context(context)
    }
}

/// A source-expanded object can affect the chain only when its argument
/// frame has no independent reason to expand.
#[derive(Clone, Copy, Default, Eq, Ord, PartialEq, PartialOrd)]
enum ArgumentBreaks {
    #[default]
    ByWidth,
    SourceObject,
    SourceObjectInInlineList,
    Independent,
}

#[derive(Default)]
pub(super) struct ChainArgumentFacts {
    pub(super) has_function: bool,
    breaks: ArgumentBreaks,
}

impl ChainArgumentFacts {
    fn observe_value(&mut self, expanded: bool, value: Fragment<'_>) {
        let breaks = if expanded && !value.has_intrinsic_lines() {
            ArgumentBreaks::SourceObject
        } else if value.preferred_breaks() {
            ArgumentBreaks::Independent
        } else {
            ArgumentBreaks::ByWidth
        };
        self.breaks = self.breaks.max(breaks);
    }

    pub(super) fn source_expanded_object(&self) -> bool {
        matches!(
            self.breaks,
            ArgumentBreaks::SourceObject | ArgumentBreaks::SourceObjectInInlineList
        )
    }

    pub(super) fn can_retain_source_break(&self) -> bool {
        self.breaks == ArgumentBreaks::SourceObject
    }

    pub(super) fn merge(&mut self, other: Self) {
        self.has_function |= other.has_function;
        self.breaks = self.breaks.max(other.breaks);
    }
}

pub(super) struct RecordedChainArguments<'ast> {
    pub(super) arguments: FormattedArguments<'ast>,
    pub(super) facts: ChainArgumentFacts,
    pub(super) type_breaks: &'ast [GroupId],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LastArgumentObservation {
    AllBreaks,
    /// No later value in the chain group can supply a competing source layout.
    SourceObject,
    /// The final call also reports breaks in its type arguments.
    FinalCall,
}

struct ChainRecording<'ast> {
    type_breaks: &'ast [GroupId],
    last_argument: LastArgumentObservation,
    facts: ChainArgumentFacts,
}

/// The actual prefix owner reports its emitted boundary after receiving a tail.
/// Its ordinary caller only needs the tail; a chain also consumes the layout fact.
pub(super) struct FormattedArguments<'ast> {
    pub(super) tail: Option<ExpressionTail<'ast>>,
    pub(super) has_outside_prefix: bool,
}

enum SourceArgumentPrefix<'ast> {
    Clear,
    Commented,
    /// An empty call in a chain can print the prefix with the call operation.
    EmptyCallHead(&'ast [Comment]),
}

impl SourceArgumentPrefix<'_> {
    fn has_comments(&self) -> bool {
        !matches!(self, Self::Clear)
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn source_arguments(
        &self,
        arguments: SubRange<Argument>,
        callee: Expr,
        end: u32,
        access: AccessKind,
    ) -> Option<SourceArguments<'ast>> {
        self.prepare_source_arguments(arguments, callee, end, access, None)
    }

    pub(super) fn source_arguments_after_types(
        &self,
        arguments: SubRange<Argument>,
        callee: Expr,
        end: u32,
        types: ExpressionTypeArguments<'ast>,
    ) -> Option<SourceArguments<'ast>> {
        self.prepare_source_arguments(arguments, callee, end, AccessKind::Ordinary, Some(types))
    }

    pub(super) fn source_clear_argument_opening(
        &self,
        arguments: SubRange<Argument>,
        callee: Expr,
        end: u32,
        access: AccessKind,
    ) -> bool {
        let ast = self.ast;
        let first = arguments.first().map(|id| {
            let argument: Argument = ast.get_node_in_sub_range(id);
            argument.span(ast)
        });
        let gap = argument_opening_gap(callee.span(ast).end, first, end);
        match access {
            AccessKind::Ordinary => self.find_token(gap, &[], "(").is_some(),
            AccessKind::Optional => self.source_optional_argument_opening(gap, &[]).is_some(),
        }
    }

    /// A chain can share an empty call's prefix only when the comments are unbound.
    pub(super) fn empty_call_prefix_can_relocate(&self, comments: &[Comment]) -> bool {
        self.comment_binding(comments, None).allows_relocation(None)
    }

    fn source_optional_argument_opening(
        &self,
        gap: Span,
        comments: &[Comment],
    ) -> Option<(Span, u32)> {
        let start = self.find_token(gap, comments, "?.")?;
        let operator = Span::new(start, start + 2);
        let opening = self.find_token(Span::new(operator.end, gap.end), comments, "(")?;
        Some((operator, opening))
    }

    fn prepare_source_arguments(
        &self,
        arguments: SubRange<Argument>,
        callee: Expr,
        end: u32,
        access: AccessKind,
        mut type_arguments: Option<ExpressionTypeArguments<'ast>>,
    ) -> Option<SourceArguments<'ast>> {
        let ast = self.ast;
        let callee_span = callee.span(ast);
        let prefix_start = type_arguments
            .as_ref()
            .map_or(callee_span.end, |types| types.node.span(ast).end);
        let mut first = arguments.iter().next().map(|id| SourceFirstArgument {
            node: ast.get_node_in_sub_range(id),
            opening: None,
            mode: ContentMode::Formatted,
        });
        let first_span = first.map(|argument| argument.node.span(ast));
        let gap = argument_opening_gap(prefix_start, first_span, end);
        let (operator, opening, boundary_comments) = match access {
            AccessKind::Ordinary => {
                let (opening, comments) = self.source_delimiter(gap, b'(')?;
                (None, opening, comments)
            }
            AccessKind::Optional => {
                let comments = self.source_comments_in_range(gap);
                let (operator, opening) = self.source_optional_argument_opening(gap, comments)?;
                (Some(operator), opening, comments)
            }
        };
        let prefix_count = boundary_comments.partition_point(|comment| comment.span.end <= opening);
        let (prefix_comments, inside) = boundary_comments.split_at(prefix_count);
        let mut callee_mode = self.prepare_argument_suppression(
            first.as_mut(),
            Span::new(prefix_start, opening),
            operator,
            prefix_comments,
            inside,
        );
        let prefix = match prefix_comments.last() {
            None => SourceArgumentPrefix::Clear,
            Some(last)
                if first.is_none()
                    && callee_mode == ContentMode::Formatted
                    && operator.is_none_or(|op| last.span.end <= op.start)
                    && self.empty_call_prefix_can_relocate(
                        self.source_comments_in_range(Span::new(callee_span.start, opening)),
                    ) =>
            {
                SourceArgumentPrefix::EmptyCallHead(prefix_comments)
            }
            Some(_) => SourceArgumentPrefix::Commented,
        };
        // Only the prefix before `(` can protect the type arguments. The
        // argument list resolves directives inside its own delimiters.
        let prefix_mode = callee_mode;
        if let Some(types) = &mut type_arguments {
            let empty_prefix_mode = if first.is_none() && self.has_suppression {
                self.content_mode(prefix_comments)
            } else {
                ContentMode::Formatted
            };
            if callee_mode == ContentMode::Verbatim || empty_prefix_mode == ContentMode::Verbatim {
                types.mode = ContentMode::Verbatim;
            }
            callee_mode = types.callee_mode;
        }
        let mut list = SourceArguments {
            arguments,
            first,
            delimiters: Span::new(opening, end),
            callee,
            call: None,
            callee_span,
            type_arguments,
            optional_operator: operator,
            prefix,
            prefix_mode,
            callee_mode,
            call_mode: if first.is_none() {
                self.content_mode(inside)
            } else {
                ContentMode::Formatted
            },
            group: ArgumentGroup::Local,
            frame: CallArgumentFrame::Ordinary,
            allow_composition: true,
            curried_callee: None,
            jsx_call: None,
            binary_indent: OperandIndent::Expression,
            constructor: false,
            template_argument: false,
        };
        list.frame = self.structural_argument_frame(&mut list);
        Some(list)
    }

    fn format_argument_with_context(
        &mut self,
        argument: Argument,
        mode: ContentMode,
        binary_indent: OperandIndent,
        jsx_call: Option<CallExpression>,
        facts: Option<&mut ChainArgumentFacts>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        if binary_indent == OperandIndent::Expression
            && facts.is_none()
            && (jsx_call.is_none() || mode == ContentMode::Verbatim)
        {
            return self.format_argument_value(argument, ArgumentValueOwner::Call, mode, writer);
        }
        let data = self.ast.argument_data(argument);
        let content = match data {
            ArgumentData::Expr(expression) => Some(self.expression_content(expression)),
            ArgumentData::SpreadElement(_) => None,
        };
        if let Some(facts) = facts {
            facts.has_function |= matches!(
                content.as_ref().map(|content| content.data),
                Some(ExprData::Function(_) | ExprData::ArrowFunctionExpression(_))
            );
        }
        let jsx_callback = content
            .as_ref()
            .map_or(JsxCallbackContext::Ordinary, |content| {
                JsxCallbackContext::argument(
                    jsx_call.filter(|_| mode == ContentMode::Formatted),
                    content.data,
                )
            });
        let mut context = ArgumentValueOwner::Call
            .context(mode)
            .with_jsx_callback(jsx_callback);
        if binary_indent == OperandIndent::Parent
            && matches!(
                content.as_ref().map(|content| content.data),
                Some(
                    ExprData::BinaryExpression(_)
                        | ExprData::LogicalExpression(_)
                        | ExprData::ParenthesizedExpression(_)
                )
            )
        {
            context = context.with_operand_indent(OperandIndent::Parent);
        }
        match data {
            ArgumentData::Expr(expression) => {
                self.format_expression_prepared_output(expression, content, context, writer)
            }
            ArgumentData::SpreadElement(spread) => {
                self.format_spread_element(spread, mode, None, writer)
            }
        }
    }

    fn record_argument_with_chain_facts(
        &mut self,
        argument: Argument,
        mode: ContentMode,
        binary_indent: OperandIndent,
        jsx_call: Option<CallExpression>,
        facts: Option<&mut ChainArgumentFacts>,
        writer: &mut Writer<'ast>,
    ) -> Result<(Fragment<'ast>, ExpressionOutput<'ast>), FormatError> {
        let mut record = |formatter: &mut Self, facts: Option<&mut ChainArgumentFacts>| {
            writer.record_with_value(|writer| {
                formatter.format_argument_with_context(
                    argument,
                    mode,
                    binary_indent,
                    jsx_call,
                    facts,
                    writer,
                )
            })
        };
        match facts {
            Some(facts) if facts.breaks != ArgumentBreaks::Independent => {
                let ((value, output), expanded) = self
                    .observe_source_object_expansion(|formatter| record(formatter, Some(facts)))?;
                facts.observe_value(expanded, value);
                Ok((value, output))
            }
            facts => record(self, facts),
        }
    }

    fn prepare_argument_suppression(
        &self,
        mut first: Option<&mut SourceFirstArgument>,
        span: Span,
        operator: Option<Span>,
        comments: &[Comment],
        inside: &[Comment],
    ) -> ContentMode {
        if comments.is_empty() || !self.has_suppression {
            return ContentMode::Formatted;
        }
        let mut callee_mode = ContentMode::Formatted;
        let (start, comments) = if let Some(operator) = operator {
            let split = comments.partition_point(|comment| comment.span.end <= operator.start);
            let (before, after) = comments.split_at(split);
            if let Some(first) = first.as_mut()
                && self
                    .suppression_positions(before, operator.start)
                    .any(|position| matches!(position, InputPlacement::Leading))
            {
                first.mode = ContentMode::Verbatim;
            }
            callee_mode = self.trailing_content_mode(Span::new(span.start, operator.start), false);
            (operator.end, after)
        } else {
            (span.start, comments)
        };
        if comments.is_empty() {
            return callee_mode;
        }
        let Some(first) = first else {
            return if callee_mode == ContentMode::Verbatim {
                callee_mode
            } else {
                self.trailing_content_mode(Span::new(start, span.end), false)
            };
        };
        let first_start = first.node.span(self.ast).start;
        let last_line_break = self
            .source(Span::new(start, first_start))
            .rfind(['\n', '\r', '\u{2028}', '\u{2029}'])
            .map(|offset| start + offset as u32);
        for (run, position) in self.suppressed_comment_runs(comments, span.end) {
            // A line break after an inline directive, even after the opener,
            // makes the callee its target on the next pass.
            if matches!(position, InputPlacement::Leading) {
                first.mode = ContentMode::Verbatim;
            } else if last_line_break.is_some_and(|end| run[run.len() - 1].span.end <= end) {
                callee_mode = ContentMode::Verbatim;
            } else {
                first.mode = ContentMode::Verbatim;
                let end = if inside.is_empty() {
                    span.end + 1
                } else {
                    first_start
                };
                first.opening = Some(Span::new(span.end, end));
            }
        }
        callee_mode
    }

    pub(super) fn format_empty_argument_prefix(
        &self,
        comments: &'ast [Comment],
        operator: Option<Span>,
        source_end: u32,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let mut previous_end = source_end;
        let mut pending_line = false;
        for comment in comments {
            let own_line = if !self.has_suppression_in(comment.span) {
                self.layout_position_starts_line(comment.span.start)
            } else {
                self.source_position_starts_line(comment.span.start)
            };
            let gap_start = operator
                .filter(|operator| {
                    previous_end <= operator.start && operator.end <= comment.span.start
                })
                .map_or(previous_end, |operator| operator.end);
            let starts_line = pending_line || own_line;
            if starts_line {
                writer.hard_line();
                if self.next_line_is_empty(gap_start, comment.span.start) {
                    writer.hard_line();
                }
            } else {
                writer.space();
            }
            self.format_comment_run(
                std::slice::from_ref(comment),
                CommentRunLayout::Source,
                writer,
            )?;
            pending_line = starts_line || comment.kind == CommentKind::Line;
            previous_end = comment.span.end;
        }
        if pending_line {
            writer.hard_line();
        }
        Ok(())
    }

    fn structural_argument_frame(&self, list: &mut SourceArguments<'ast>) -> CallArgumentFrame {
        let Some(first) = list.first else {
            return CallArgumentFrame::Ordinary;
        };
        if list.callee_mode != ContentMode::Formatted || first.mode != ContentMode::Formatted {
            return CallArgumentFrame::Ordinary;
        }
        let ast = self.ast;
        if list.arguments.len() == 1 {
            let ArgumentData::Expr(expression) = ast.argument_data(first.node) else {
                return CallArgumentFrame::Ordinary;
            };
            let content = Span::new(list.delimiters.start + 1, list.delimiters.end - 1);
            let layout = self.template_argument_layout(expression, content);
            list.template_argument =
                layout != TemplateArgumentLayout::Other && self.embedded_templates.is_some();
            if layout == TemplateArgumentLayout::Multiline {
                return CallArgumentFrame::fixed(CallFrameRole::MultilineTemplate);
            }
        } else if self.callback_dependency_arguments(list.arguments)
            && self.argument_boundaries_allow_fixed_frame(list)
        {
            return CallArgumentFrame::fixed(CallFrameRole::CallbackDependencies);
        }
        CallArgumentFrame::Ordinary
    }

    /// Raw template quasis retain their source lines; interpolation documents
    /// keep their independent groups inside the fixed argument frame.
    pub(super) fn template_argument_layout(
        &self,
        expression: Expr,
        content: Span,
    ) -> TemplateArgumentLayout {
        let ast = self.ast;
        let (template, span) = match self.expression_data(expression) {
            ExprData::TemplateLiteral(template) => (template, template.span(ast)),
            ExprData::TaggedTemplateExpression(tagged) => (tagged.quasi(ast), tagged.span(ast)),
            _ => return TemplateArgumentLayout::Other,
        };
        if self.layout_position_starts_line(span.start) {
            return TemplateArgumentLayout::Ordinary;
        }
        let multiline = self
            .template_raw_parts(template)
            .any(|raw| raw.contains(['\r', '\n']));
        if !multiline {
            return TemplateArgumentLayout::Ordinary;
        }
        if self.source_has_comment_in_range(Span::new(content.start, span.start))
            || self.source_has_comment_in_range(Span::new(span.end, content.end))
        {
            TemplateArgumentLayout::Ordinary
        } else {
            TemplateArgumentLayout::Multiline
        }
    }

    /// Only the list boundaries belong to the call frame. Comments inside an
    /// argument (including a callback body) remain that expression's concern.
    fn argument_boundaries_allow_fixed_frame(&self, list: &SourceArguments<'ast>) -> bool {
        if list.callee_mode != ContentMode::Formatted
            || list
                .first
                .is_some_and(|first| first.mode != ContentMode::Formatted)
            || list.prefix.has_comments()
            || list.type_arguments.as_ref().is_some_and(|types| {
                types.has_comments() || self.source_has_comment_in_range(types.node.span(self.ast))
            })
        {
            return false;
        }
        let mut previous = list.delimiters.start + 1;
        for id in list.arguments.iter() {
            let argument: Argument = self.ast.get_node_in_sub_range(id);
            let span = argument.span(self.ast);
            if !self.list_boundary_allows_inline(previous, span.start) {
                return false;
            }
            previous = span.end;
        }
        self.list_boundary_allows_inline(previous, list.delimiters.end - 1)
    }

    /// The module frame owns delimiters; each argument retains its document
    /// and source/comment boundaries, including an AMD dependency array.
    pub(super) fn module_argument_frame(
        &self,
        list: &SourceArguments<'ast>,
        commented_first: bool,
    ) -> CallArgumentFrame {
        let Some(first) = list.first else {
            return CallArgumentFrame::Ordinary;
        };
        if list.callee_mode == ContentMode::Verbatim || first.mode == ContentMode::Verbatim {
            return CallArgumentFrame::Ordinary;
        }
        let ast = self.ast;
        if !commented_first {
            let span = first.node.span(ast);
            if self.source_has_comment_in_range(Span::new(list.delimiters.start + 1, span.start)) {
                return CallArgumentFrame::Ordinary;
            }
            let mut remaining = list.arguments;
            let following = remaining
                .split_off(1)
                .first()
                .map(|id| ast.get_node_in_sub_range(id));
            let following_start = following.map(|argument: Argument| argument.span(ast).start);
            let gap = Span::new(span.end, following_start.unwrap_or(list.delimiters.end - 1));
            let trailing = self.source_comments_in_range(gap);
            if !trailing.is_empty() {
                let owned = self.trailing_list_comments(gap, trailing, following_start);
                if following.is_none() || !owned.is_empty() {
                    return CallArgumentFrame::Ordinary;
                }
            }
        }
        let mut closing = LineConstraint::Unconstrained;
        if !self.ast.comments().is_empty()
            && let Some(last) = list.arguments.last()
        {
            let last: Argument = ast.get_node_in_sub_range(last);
            let trailing = self
                .source_comments_in_range(Span::new(last.span(ast).end, list.delimiters.end - 1));
            if let Some(comment) = trailing.last()
                && comment.kind == CommentKind::Line
            {
                closing = self.source_line_constraint(comment.span.end, list.delimiters.end - 1);
            }
        }
        CallArgumentFrame::Fixed {
            role: CallFrameRole::Module,
            closing,
        }
    }

    pub(super) fn format_source_arguments(
        &mut self,
        list: &SourceArguments<'ast>,
        tail: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        self.format_observed_source_arguments(list, tail, None, writer)
            .map(|output| output.tail)
    }

    pub(super) fn format_chain_arguments(
        &mut self,
        list: &SourceArguments<'ast>,
        tail: Option<ExpressionTail<'ast>>,
        last_argument: Option<LastArgumentObservation>,
        writer: &mut Writer<'ast>,
    ) -> Result<RecordedChainArguments<'ast>, FormatError> {
        let mut recording = last_argument.map(|last_argument| ChainRecording {
            last_argument,
            type_breaks: &[],
            facts: ChainArgumentFacts::default(),
        });
        let arguments =
            self.format_observed_source_arguments(list, tail, recording.as_mut(), writer)?;
        Ok(RecordedChainArguments {
            arguments,
            type_breaks: recording
                .as_ref()
                .map_or(&[][..], |recording| recording.type_breaks),
            facts: recording.map_or_else(ChainArgumentFacts::default, |recording| recording.facts),
        })
    }

    fn embed_argument_head_is_inline(&self, opening: u32, start: u32) -> bool {
        let comments = self.source_comments_in_range(Span::new(opening, start));
        comments.iter().all(|&comment| {
            comment.kind == CommentKind::Block
                && !self.has_suppression_in(comment.span)
                && self.line_breaks(comment.span.start, comment.span.end) == 0
        }) && comments
            .last()
            .is_none_or(|last| self.line_breaks(last.span.end, start) == 0)
    }

    fn embedded_argument(&self, list: &SourceArguments<'ast>) -> Option<(TemplateLiteral, Span)> {
        let first = list.first?;
        let ast = self.ast;
        let span = first.node.span(ast);
        let ArgumentData::Expr(expression) = ast.argument_data(first.node) else {
            return None;
        };
        let template = self.embedded_operand(expression, list.call)?;
        (list.type_arguments.is_none()
            && first.mode == ContentMode::Formatted
            && list.callee_mode == ContentMode::Formatted
            && !list.has_outside_prefix()
            && self.call_span_is_source_clear(Span::new(
                list.callee_span.end,
                list.delimiters.start + 1,
            ))
            && self.call_span_is_source_clear(Span::new(span.end, list.delimiters.end - 1))
            && self.embed_argument_head_is_inline(list.delimiters.start + 1, span.start))
        .then_some((template, span))
    }

    /// A raw multiline argument owns its callee. A formatted guest leaves the
    /// callee to the fluent-chain printer. Only that choice needs host feedback.
    pub(super) fn multiline_argument_owns_callee(&self, list: &SourceArguments<'ast>) -> bool {
        if !list.has_multiline_template_frame() {
            return false;
        }
        if let Some(records) = self.embedded_templates.as_deref()
            && let Some((template, _)) = self.embedded_argument(list)
        {
            return records.raw_argument_owns_callee(template.span(self.ast).start);
        }
        true
    }

    #[cold]
    fn format_embedded_argument(
        &mut self,
        list: &SourceArguments<'ast>,
        template: TemplateLiteral,
        span: Span,
        recording: Option<&mut ChainRecording<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<FormattedArguments<'ast>, FormatError> {
        let gap = Span::new(list.delimiters.start + 1, span.start);
        let leading = self.comments.in_range(gap);
        let head = if leading.is_empty() {
            None
        } else {
            let (head, ()) = writer.record_with_value(|w| {
                self.format_list_item_opening(
                    span,
                    leading,
                    None,
                    ItemOpening {
                        head: ItemHead::First,
                        separator_transition: None,
                        layout: ListLayout::Lines,
                    },
                    w,
                )
            })?;
            Some(head)
        };
        self.template_records().start_parent();
        let (fallback, result) = writer
            .record_with_value(|w| self.format_source_argument_list(list, None, recording, w))?;
        self.template_records()
            .write_parent(template, fallback, writer, |w, value| {
                let hugged = crate::document::record(w, |w| {
                    w.text(match list.access() {
                        AccessKind::Ordinary => "(",
                        AccessKind::Optional => "?.(",
                    });
                    if let Some(head) = head {
                        w.write_fragment(head);
                    }
                    w.write_fragment(value);
                    w.text(")");
                });
                Some((hugged, None))
            });
        Ok(result)
    }

    fn format_observed_source_arguments(
        &mut self,
        list: &SourceArguments<'ast>,
        tail: Option<ExpressionTail<'ast>>,
        recording: Option<&mut ChainRecording<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<FormattedArguments<'ast>, FormatError> {
        let Some(templates) = &self.embedded_templates else {
            return self.write_call_arguments(list, tail, recording, writer);
        };
        let parent = templates.pending_call.replace(list.call);
        let result = self.write_call_arguments(list, tail, recording, writer);
        if let Some(templates) = &self.embedded_templates {
            templates.pending_call.set(parent);
        }
        result
    }

    fn write_call_arguments(
        &mut self,
        list: &SourceArguments<'ast>,
        tail: Option<ExpressionTail<'ast>>,
        recording: Option<&mut ChainRecording<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<FormattedArguments<'ast>, FormatError> {
        let ast = self.ast;
        let arguments = list.arguments;
        let end = list.delimiters.end - 1;
        if list.template_argument
            && (matches!(list.frame, CallArgumentFrame::Ordinary)
                || list.has_multiline_template_frame())
            && tail.is_none()
            && let Some((template, span)) = self.embedded_argument(list)
        {
            return self.format_embedded_argument(list, template, span, recording, writer);
        }
        let format = |formatter: &mut Self| {
            formatter.format_source_argument_list(list, tail, recording, writer)
        };
        // The comparison guard resolves a speculative type argument list that
        // spans multiple values across commas.
        if arguments.len() < 2 {
            return format(self);
        }
        let items = arguments
            .iter()
            .map(|id| Some(ast.get_node_in_sub_range(id)));
        self.with_comparison_list(items, end, format)
    }

    fn format_argument_prefix(
        &mut self,
        list: &SourceArguments<'ast>,
        tail: Option<ExpressionTail<'ast>>,
        recording: Option<&mut ChainRecording<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<bool, FormatError> {
        let opening = list.delimiters.start;
        let mut has_comments = tail.as_ref().is_some_and(|tail| !tail.comments.is_empty());
        let source_end = if let Some(types) = &list.type_arguments {
            has_comments |= types.has_comments();
            if let Some(recording) = recording
                && recording.last_argument == LastArgumentObservation::FinalCall
                && self.options.object_wrap == crate::ObjectWrap::Preserve
            {
                let (_, groups) = writer.observe_breaks(|writer| {
                    self.format_expression_type_arguments(types, tail, writer)
                })?;
                recording.type_breaks = groups;
            } else {
                self.format_expression_type_arguments(types, tail, writer)?;
            }
            types.node.span(self.ast).end
        } else {
            tail.as_ref()
                .map_or(list.callee_span.end, |tail| tail.source_end)
        };

        if matches!(list.prefix, SourceArgumentPrefix::EmptyCallHead(_)) {
            let comments = self
                .comments
                .claim_between(Span::new(source_end, opening))?;
            self.format_empty_argument_prefix(
                comments,
                list.optional_operator,
                source_end,
                writer,
            )?;
            if list.optional_operator.is_some() {
                writer.text("?.");
            }
            return Ok(has_comments || !comments.is_empty());
        }

        let start = if let Some(operator) = list.optional_operator {
            has_comments |=
                self.format_call_gap(Span::new(source_end, operator.start), false, writer)?;
            writer.text("?.");
            operator.end
        } else {
            source_end
        };
        let protect_callee = list.first.is_some() && list.prefix_mode == ContentMode::Verbatim;
        has_comments |= self.format_call_gap(Span::new(start, opening), protect_callee, writer)?;
        Ok(has_comments)
    }

    /// Emit only pending comments between the tokens of a call prefix.
    pub(super) fn format_call_gap(
        &mut self,
        gap: Span,
        protect_callee: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<bool, FormatError> {
        let comments = self.comments.between(gap)?;
        if comments.is_empty() {
            return Ok(false);
        }
        let boundary = self.prepare_comment_boundary(comments, gap.start, gap.end);
        self.format_comment_boundary(&boundary, writer)?;
        if protect_callee && self.content_mode(comments) == ContentMode::Verbatim {
            writer.hard_line();
        } else {
            boundary
                .line_constraint()
                .write(writer, FlatSeparator::Empty, |_| {});
        }
        Ok(true)
    }

    fn format_source_argument_list(
        &mut self,
        list: &SourceArguments<'ast>,
        tail: Option<ExpressionTail<'ast>>,
        mut recording: Option<&mut ChainRecording<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<FormattedArguments<'ast>, FormatError> {
        let ast = self.ast;
        let has_outside_prefix =
            self.format_argument_prefix(list, tail, recording.as_deref_mut(), writer)?;
        let SourceArguments {
            arguments,
            first,
            delimiters,
            callee_mode,
            call_mode,
            prefix_mode,
            group,
            frame,
            jsx_call,
            binary_indent,
            constructor,
            allow_composition,
            ..
        } = *list;
        let source_opening = first.and_then(|first| first.opening);
        let content_start = source_opening.map_or(delimiters.start + 1, |opening| opening.end);
        let content = Span::new(content_start, delimiters.end - 1);
        let Some(first) = first else {
            if call_mode == ContentMode::Verbatim {
                self.format_verbatim(delimiters, writer)?;
            } else {
                let comments = self.comments.claim_between(content)?;
                if comments.is_empty() {
                    writer.text("()");
                } else {
                    group.write(false, writer, |writer| {
                        writer.text("(");
                        self.format_empty_list_comments(content, comments, writer)?;
                        writer.text(")");
                        Ok::<_, FormatError>(())
                    })?;
                }
            }
            return Ok(FormattedArguments {
                tail: None,
                has_outside_prefix,
            });
        };
        let first_mode = first.mode;
        let fixed_frame = frame.is_fixed();
        // An emitted empty separator expands the actual call group below.
        let expand =
            !fixed_frame && allow_composition && self.arguments_are_function_composition(arguments);
        let closing = DelimitedClose::Source;
        let hugs_collection = || {
            source_opening.is_none()
                && arguments.len() == 1
                && match ast.argument_data(first.node) {
                    ArgumentData::Expr(expression) => {
                        self.sole_collection_argument_can_hug(expression)
                    }
                    ArgumentData::SpreadElement(_) => false,
                }
                && !self.source_has_comment_in_range(content)
        };
        let can_select = !fixed_frame && !expand;
        let formatted = first_mode == ContentMode::Formatted
            && callee_mode == ContentMode::Formatted
            && prefix_mode == ContentMode::Formatted;
        let mut selected = None;
        if can_select && formatted {
            selected = self.select_argument_layout(arguments);
        }
        // Protected content keeps its ordinary hugging layout before considering
        // a selected argument. Unprotected content tries selection first.
        let hugged = selected.is_none() && (fixed_frame || hugs_collection());
        if can_select && !formatted && !hugged {
            selected = self.select_argument_layout(arguments);
        }
        if let Some(selected) = selected {
            self.format_selected_arguments(
                SelectedArgumentSequence {
                    arguments,
                    first: first.node,
                    content,
                },
                ArgumentHead {
                    first_mode,
                    source_opening,
                    ordinary_group: group,
                    closing,
                    jsx_call,
                    independent_callback: frame.independent_callback(),
                    constructor,
                    binary_indent,
                },
                selected,
                recording
                    .as_deref_mut()
                    .map(|recording| &mut recording.facts),
                writer,
            )?;
            return Ok(FormattedArguments {
                tail: None,
                has_outside_prefix,
            });
        }
        let layout = ArgumentListLayout {
            content,
            first_mode,
            frame,
            trailing_comma: !hugged && self.options.trailing_commas == TrailingCommas::All,
        };
        let tail = group.write(expand, writer, |writer| {
            if let Some(opening) = source_opening {
                self.format_verbatim(opening, writer)?;
            } else {
                writer.text("(");
            }
            let mut write_items = |writer: &mut Writer<'ast>| {
                if !hugged && source_opening.is_none() {
                    self.write_list_opening(Span::new(content.start, first.node.span(ast).start), writer);
                }
                let mut arguments = arguments
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id))
                    .peekable();
                let mut previous = None;
                while let Some(argument) = arguments.next() {
                    let item = self.prepare_argument_slot(
                        argument,
                        arguments.peek().copied(),
                        previous,
                        &layout,
                        writer,
                    )?;
                    let output = {
                        if let Some(callback) = frame.test_callback()
                            && callback.argument == argument
                            && item.mode == ContentMode::Formatted
                        {
                            if let Some(recording) = recording.as_deref_mut() {
                                recording.facts.has_function = true;
                            }
                            self.format_test_callback(callback, jsx_call, writer)
                        } else if let Some((wrapper_expression, wrapper)) = frame.angular_wrapper()
                            && matches!(ast.argument_data(argument), ArgumentData::Expr(expression) if expression == wrapper_expression)
                        {
                            self.format_expression_output(
                                wrapper_expression,
                                ExpressionContext::at(ExpressionPosition::Nested)
                                    .with_content_mode(item.mode)
                                    .with_angular_test_wrapper(wrapper),
                                writer,
                            )
                        } else if let Some(recording) = recording.as_deref_mut()
                            && recording.facts.breaks != ArgumentBreaks::Independent
                        {
                            let facts = &mut recording.facts;
                            if recording.last_argument != LastArgumentObservation::AllBreaks
                                && arguments.peek().is_none()
                                && facts.breaks == ArgumentBreaks::ByWidth
                            {
                                // Independent breaks matter only alongside a source-expanded
                                // sibling. This last value can report its own source layout.
                                let mut write = |formatter: &mut Self, writer: &mut Writer<'ast>| {
                                    formatter.format_argument_with_context(
                                        argument, item.mode, binary_indent, jsx_call, Some(facts), writer,
                                    )
                                };
                                let ((output, intrinsic), expanded) =
                                    self.observe_source_object_expansion(|formatter| {
                                        writer.write_with_intrinsic_lines(|writer| write(formatter, writer))
                                    })?;
                                if expanded && !intrinsic {
                                    facts.breaks = ArgumentBreaks::SourceObject;
                                }
                                Ok(output)
                            } else {
                                let (value, output) = self.record_argument_with_chain_facts(
                                    argument, item.mode, binary_indent, jsx_call, Some(facts), writer,
                                )?;
                                writer.write_fragment(value);
                                Ok(output)
                            }
                        } else {
                            self.format_argument_with_context(
                                argument,
                                item.mode,
                                binary_indent,
                                jsx_call,
                                recording.as_deref_mut().map(|recording| &mut recording.facts),
                                writer,
                            )
                        }
                    }?;
                    previous = Some(self.finish_delimited_item_with_closing(item, output.pending, closing, writer)?);
                }
                let end = previous.map_or(content.start, |boundary| boundary.end);
                self.format_argument_dangling(Span::new(end, content.end), writer)
            };
            if hugged {
                write_items(writer)?;
            } else {
                writer.indent(write_items)?;
                closing.constraint()
                    .write_breakable(writer, FlatSeparator::Empty);
            }
            if let CallArgumentFrame::Fixed { closing, .. } = frame {
                closing.write(writer, FlatSeparator::Empty, |_| {});
            }
            writer.text(")");
            Ok(None)
        })?;
        // A fixed or structurally expanded argument frame already owns its
        // collection preferences; they must not expand the enclosing chain.
        if let Some(recording) = recording {
            if fixed_frame || expand {
                recording.facts.breaks = ArgumentBreaks::Independent;
            } else if !hugged
                && recording.facts.source_expanded_object()
                && self.line_breaks(delimiters.start + 1, first.node.span(ast).start) == 0
            {
                // An expanded list breaks after '(', before any leading comments.
                recording.facts.breaks = ArgumentBreaks::SourceObjectInInlineList;
            }
        }
        Ok(FormattedArguments {
            tail,
            has_outside_prefix,
        })
    }

    fn prepare_argument_slot(
        &mut self,
        argument: Argument,
        following: Option<Argument>,
        previous: Option<ItemBoundary>,
        layout: &ArgumentListLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedItem, FormatError> {
        let span = argument.span(self.ast);
        let following = following.map(|argument| argument.span(self.ast));
        let frame = layout.frame;
        let end = previous.map_or(layout.content.start, |boundary| boundary.end);
        let empty_line_after = following
            .filter(|_| !frame.is_fixed())
            .map(|next| self.call_argument_has_empty_line_after(Span::new(span.end, next.start)));
        if let Some(previous) = previous {
            if frame.is_fixed() {
                let gap = Span::new(end, span.start);
                self.fixed_argument_separator(previous.separator, gap)?
                    .write_fixed(writer);
            } else {
                previous.separator.write_grouped(writer);
            }
        }
        let mut item = self.prepare_call_argument_item(
            span,
            following.map_or(FollowingItem::End, FollowingItem::Node),
            Span::new(end, layout.content.end),
            layout.trailing_comma,
            previous.as_ref(),
            writer,
        )?;
        if let Some(empty_line) = empty_line_after {
            item.set_separator_empty_line(empty_line);
        }
        if self.options.trailing_commas != TrailingCommas::All {
            item.omit_source_terminal_comma();
        }
        if let Some(previous) = previous {
            item.set_leading_mode(previous.following_mode);
        } else if layout.first_mode == ContentMode::Verbatim {
            item.set_leading_mode(layout.first_mode);
        }
        Ok(item)
    }

    fn fixed_argument_separator(
        &self,
        separator: Separator,
        gap: Span,
    ) -> Result<Separator, FormatError> {
        let leading = self.comments.between(gap)?;
        let (Some(first), Some(last)) = (leading.first(), leading.last()) else {
            return Ok(separator);
        };
        let line_after_blank = matches!(separator, Separator::EmptyLine)
            && leading
                .iter()
                .any(|comment| comment.kind == CommentKind::Line);
        let own_line = self.layout_position_starts_line(first.span.start)
            && self.line_breaks(last.span.end, gap.end) != 0;
        if line_after_blank || own_line {
            return Ok(Separator::HardLine);
        }
        Ok(separator)
    }

    /// Inline comments belong to the argument's final line; an own-line packet ends it.
    fn call_argument_has_empty_line_after(&self, gap: Span) -> bool {
        let mut end = gap.start;
        for comment in self.source_comments_in_range(gap) {
            if self.line_breaks(end, comment.span.start) != 0 {
                break;
            }
            end = comment.span.end;
        }
        self.next_line_is_empty(end, gap.end)
    }

    /// Only the source gaps outside this argument belong to its slot.
    /// Object-internal comments remain owned by the value formatter.
    pub(super) fn argument_has_boundary_comments(&self, item: &PreparedItem) -> bool {
        if self.source_has_comment_in_range(item.leading_gap()) {
            return true;
        }
        self.source_has_comment_in_range(item.trailing_gap())
    }

    /// Inline blocks after the comma may stay with the following argument.
    fn first_callback_has_boundary_comments(&self, item: &PreparedItem) -> bool {
        self.source_has_comment_in_range(item.leading_gap()) || item.has_trailing_comments(self)
    }

    pub(super) fn format_argument_dangling(
        &mut self,
        span: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let dangling = self.comments.claim_between(span)?;
        if dangling.iter().any(|&c| self.comment_ends_line(c)) {
            writer.break_parent();
        }
        self.format_comment_run(dangling, CommentRunLayout::Lines, writer)
    }
}

#[cfg(test)]
fn with_call_claims(source: &str, check: impl Fn(&mut Formatter<'_, '_>, CallExpression)) {
    crate::formatter::test_support::with_first_expression(source, |base, expression| {
        let ast = base.ast;
        let expression = match ast.expr_data(expression) {
            ExprData::ChainExpression(chain) => chain.expression(ast),
            _ => expression,
        };
        let ExprData::CallExpression(call) = ast.expr_data(expression) else {
            panic!("expected a call")
        };
        for count in 0..=ast.comments().len() {
            let mut formatter = Formatter::new(ast, base.options, base.allocator);
            formatter.comments.claim(&ast.comments()[..count]).unwrap();
            check(&mut formatter, call);
        }
    });
}

#[cfg(test)]
mod tests {
    use swc_next_ecma_ast::{ExprData, GetSpan, Span};

    use super::{
        CallArgumentFrame, CallFrameRole, FollowingItem, layout::SelectedArgument, with_call_claims,
    };
    use crate::document::Writer;
    use crate::formatter::expressions::{ExpressionContext, ExpressionPosition, StringStatement};
    use crate::formatter::line_layout::LineConstraint;
    use crate::formatter::suppression::ContentMode;
    use crate::formatter::test_support::with_first_expression;

    fn assert_call_frame(source: &str, check: impl Fn(CallArgumentFrame) -> bool) {
        let context = ExpressionContext::at(ExpressionPosition::Statement(StringStatement::Bare));
        with_call_claims(source, |f, call| {
            assert!(check(f.source_call(call, &context).unwrap().frame));
        });
    }

    #[test]
    fn callback_dependency_frame() {
        assert_call_frame("useEffect(() => {}, /* deps */ []);", |frame| {
            matches!(frame, CallArgumentFrame::Ordinary)
        });

        assert_call_frame("useEffect(() => { /* body */ }, []);", |frame| {
            matches!(
                frame,
                CallArgumentFrame::Fixed {
                    role: CallFrameRole::CallbackDependencies,
                    ..
                }
            )
        });
    }

    #[test]
    fn multiline_template_frame() {
        assert_call_frame("run(tag`a\nb` /* tail */);", |frame| {
            matches!(frame, CallArgumentFrame::Ordinary)
        });

        assert_call_frame("run(/* head */ tag`a\nb`);", |frame| {
            matches!(frame, CallArgumentFrame::Ordinary)
        });

        assert_call_frame("run(tag`a\nb`);", |frame| {
            matches!(
                frame,
                CallArgumentFrame::Fixed {
                    role: CallFrameRole::MultilineTemplate,
                    ..
                }
            )
        });
    }

    #[test]
    fn module_argument_comments() {
        assert_call_frame("require(/* head */ 'path');", |frame| {
            matches!(frame, CallArgumentFrame::Ordinary)
        });

        assert_call_frame("require('path' /* tail */);", |frame| {
            matches!(frame, CallArgumentFrame::Ordinary)
        });

        assert_call_frame("define([], factory // note\n);", |frame| {
            matches!(
                frame,
                CallArgumentFrame::Fixed {
                    role: CallFrameRole::Module,
                    closing: LineConstraint::NewLine(_)
                }
            )
        });

        assert_call_frame("require('path');", |frame| {
            matches!(
                frame,
                CallArgumentFrame::Fixed {
                    role: CallFrameRole::Module,
                    ..
                }
            )
        });
    }

    fn assert_argument_edges(source: &str, callback_owns: bool) {
        with_call_claims(source, |f, call| {
            let mut args = call
                .arguments(f.ast)
                .iter()
                .map(|id| f.ast.get_node_in_sub_range(id));
            let first: swc_next_ecma_ast::Argument = args.next().unwrap();
            let second: swc_next_ecma_ast::Argument = args.next().unwrap();
            let end = second.span(f.ast).start;
            let opening = call.callee(f.ast).span(f.ast).end + 1;
            let head_gap = Span::new(opening, first.span(f.ast).start);
            let source_head = f.source_comments_in_range(head_gap);
            let pending = f.comments.in_range(head_gap);
            let mut writer = Writer::new(f.allocator);
            let item = f
                .prepare_call_argument_item(
                    first.span(f.ast),
                    FollowingItem::Node(second.span(f.ast)),
                    Span::new(opening, end),
                    false,
                    None,
                    &mut writer,
                )
                .unwrap();
            let printed = writer.finish().print(Default::default());
            for comment in source_head {
                assert_eq!(
                    printed.matches(f.source(comment.span)).count(),
                    usize::from(pending.iter().any(|c| c.span == comment.span))
                );
            }
            assert!(f.argument_has_boundary_comments(&item));
            assert_eq!(f.first_callback_has_boundary_comments(&item), callback_owns);
        });
    }

    #[test]
    fn argument_slot_comment_edges() {
        assert_argument_edges("run(/* head */ /* label */ first, second);", true);
        assert_argument_edges("run(first /* before */, second);", true);
        assert_argument_edges("run(first, /* after */ second);", false);
    }

    #[test]
    fn callback_parentheses_comments() {
        assert_call_frame("test(('name' /* label */), () => {});", |frame| {
            matches!(frame, CallArgumentFrame::Ordinary)
        });

        assert_call_frame("test('name', (/* callback */ () => {}));", |frame| {
            matches!(frame, CallArgumentFrame::Ordinary)
        });

        assert_call_frame("test('name', () => { /* body */ });", |frame| {
            matches!(
                frame,
                CallArgumentFrame::Fixed {
                    role: CallFrameRole::TestCallback(_),
                    ..
                }
            )
        });
    }

    fn assert_selection(source: &str, check: impl Fn(Option<SelectedArgument>) -> bool) {
        with_call_claims(source, |f, call| {
            assert!(check(f.select_argument_layout(call.arguments(f.ast))));
        });
    }

    #[test]
    fn collection_argument_content() {
        assert_selection("run(first, { /* body */ });", |item| {
            matches!(item, Some(SelectedArgument::FinalObject(_)))
        });

        assert_selection("run(first, [ /* body */ ]);", |item| {
            matches!(item, Some(SelectedArgument::FinalArray(_)))
        });

        assert_selection("run([ /* body */ ] as const);", |item| {
            matches!(item, Some(SelectedArgument::TypeWrapped(_)))
        });

        assert_selection("run(first, { /* body */ } satisfies Shape);", |item| {
            matches!(item, Some(SelectedArgument::TypeWrapped(_)))
        });

        assert_selection("run(function work() {}, { /* neighbor */ });", |item| {
            matches!(item, Some(SelectedArgument::FinalObject(_)))
        });

        assert_selection("run(first, {});", |item| item.is_none());
    }

    fn empty_call_is_protected(source: &str) -> (bool, bool) {
        with_first_expression(source, |formatter, expression| {
            let ast = formatter.ast;
            let expression = match ast.expr_data(expression) {
                ExprData::ChainExpression(chain) => chain.expression(ast),
                _ => expression,
            };
            let ExprData::CallExpression(call) = ast.expr_data(expression) else {
                panic!("expected a call")
            };
            let context = ExpressionContext::at(ExpressionPosition::Nested);
            let before = formatter.source_call(call, &context).unwrap().call_mode;
            formatter.comments.claim(ast.comments()).unwrap();
            let after = formatter.source_call(call, &context).unwrap().call_mode;
            (
                before == ContentMode::Verbatim,
                after == ContentMode::Verbatim,
            )
        })
    }

    #[test]
    fn empty_call_ownership() {
        assert_eq!(
            empty_call_is_protected("run(/* prettier-ignore */);"),
            (true, true)
        );

        assert_eq!(
            empty_call_is_protected("run?.<T>(/* prettier-ignore */);"),
            (true, true)
        );

        assert_eq!(
            empty_call_is_protected("factory(/* prettier-ignore */)();"),
            (false, false)
        );
    }
}
