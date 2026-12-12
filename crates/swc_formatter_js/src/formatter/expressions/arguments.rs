//! Call argument selection, grouping, and recording for call chains.

mod callback;
mod layout;

use super::calls::CallCallee;
use super::typescript::ExpressionTypeArguments;
use super::{
    AccessKind, ArgumentValueOwner, ExpressionContext, ExpressionOutput, ExpressionPosition,
    Formatter, JsxCallbackContext, OperandIndent,
};
use crate::formatter::comments::{
    CommentBinding, CommentRoles, CommentRunLayout, ExpressionTail, NodeHead,
    SourceSeparatorTransition,
};
use crate::formatter::coverage::gap_is_covered;
use crate::formatter::diagnostics::TerminalCloseBoundary;
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lists::{
    DelimitedClose, FollowingItem, ItemBoundary, ItemOpening, ListLayout, PreparedItem,
    RuntimeItemProtection, Separator, TrailingCommaPolicy,
};
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::{
    FormatError, TrailingCommas,
    document::{FlatFragment, Fragment, Writer},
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
        transition: Option<SourceSeparatorTransition>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedItem, FormatError> {
        self.prepare_call_argument_item_with_policy(
            item_span,
            following,
            span,
            CallArgumentPolicy {
                trailing_comma,
                protect_runtime_items: true,
                source_head: false,
            },
            transition,
            writer,
        )
    }

    fn prepare_call_argument_item_with_policy(
        &mut self,
        item_span: Span,
        following: FollowingItem,
        span: Span,
        policy: CallArgumentPolicy,
        transition: Option<SourceSeparatorTransition>,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedItem, FormatError> {
        let head = if policy.source_head {
            CommentRunLayout::Source
        } else {
            CommentRunLayout::GroupedLeading(item_span.start)
        };
        self.prepare_delimited_item_with_comments(
            item_span,
            following,
            span,
            TrailingCommaPolicy::optional(policy.trailing_comma),
            ItemOpening {
                head,
                separator_transition: transition,
                protect_lint_lines: policy.protect_runtime_items,
                layout: ListLayout::Lines,
            },
            writer,
        )
    }
}

/// An actual source argument list and its borrowed pre-opener comment owner.
pub(super) struct SourceArguments<'ast> {
    arguments: SubRange<Argument>,
    first: Option<SourceFirstArgument>,
    delimiters: Span,
    closing: TerminalCloseBoundary,
    pub(super) callee: Expr,
    pub(super) call: Option<CallExpression>,
    callee_span: Span,
    type_arguments: Option<ExpressionTypeArguments<'ast>>,
    source_opening: Option<SourceArgumentOpening>,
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
    mode: ContentMode,
}

/// The ordinary and selected layouts share the same source boundaries for each slot.
struct ArgumentListLayout<'a> {
    content: Span,
    first_mode: ContentMode,
    frame: CallArgumentFrame,
    trailing_comma: bool,
    protect_runtime_items: bool,
    covered_ranges: &'a [Span],
}

#[derive(Clone, Copy)]
struct CallArgumentPolicy {
    trailing_comma: bool,
    protect_runtime_items: bool,
    source_head: bool,
}

/// Source-owned gaps for one argument. Ordinary calls have no covered slots.
#[derive(Clone, Copy, Default)]
struct ArgumentSlotLines {
    head: bool,
    separator: bool,
    following: bool,
}

struct CoveredCallArguments {
    opening: Option<Span>,
    closing: Option<Span>,
    blocks_selection: bool,
}

struct SelectedArgumentSequence {
    protect_runtime_items: bool,
    arguments: SubRange<Argument>,
    content: Span,
}

struct ArgumentHead {
    first_mode: ContentMode,
    source_opening: Option<SourceArgumentOpening>,
    covered_opening: Option<LineConstraint>,
    ordinary_group: ArgumentGroup,
    /// Ordinary and selected layouts consume the same prepared list closer.
    closing: DelimitedClose,
    jsx_call: Option<CallExpression>,
    independent_callback: Option<ArrowFunctionExpression>,
    constructor: bool,
    binary_indent: OperandIndent,
}

#[derive(Clone, Copy)]
struct SourceArgumentOpening {
    span: Span,
    following: LineConstraint,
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
    Module {
        commented_first: bool,
    },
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

    fn with_borrowed_argument_prefix(self) -> Self {
        match self {
            Self::Fixed {
                role:
                    CallFrameRole::Module {
                        commented_first: true,
                    },
                ..
            } => self,
            Self::Fixed { .. } => Self::Ordinary,
            _ => self,
        }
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

    fn separator(self, separator: Separator, constraint: LineConstraint, writer: &mut Writer<'_>) {
        match self {
            Self::Ordinary | Self::DecoratedFunction(_) => {
                // The resolved boundary, rather than the source gap alone,
                // decides whether an empty separator actually reaches the group.
                if matches!(separator, Separator::EmptyLine)
                    && matches!(constraint, LineConstraint::Unconstrained)
                {
                    writer.break_parent();
                }
                ListLayout::Lines.separator(separator, constraint, writer)
            }
            Self::Fixed { .. } => match separator {
                Separator::Source(source) => {
                    source.write_breakable(writer, FlatSeparator::Space);
                }
                Separator::OwnLineComment | Separator::TrailingLine => writer.hard_line(),
                _ => constraint.write(writer, FlatSeparator::Space, Writer::space),
            },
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
        let comments = match &self.prefix {
            SourceArgumentPrefix::Empty { comments, .. } => *comments,
            SourceArgumentPrefix::Direct(prefix) if prefix.comments().is_empty() => {
                prefix.comments()
            }
            SourceArgumentPrefix::Optional { before, after, .. }
                if before.is_empty() && after.comments().is_empty() =>
            {
                after.comments()
            }
            _ => return None,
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
        let operator = match self.prefix {
            SourceArgumentPrefix::Empty { operator, .. } => operator,
            SourceArgumentPrefix::Optional { operator, .. } => Some(operator),
            SourceArgumentPrefix::Direct(_) => None,
        };
        self.prefix = match operator {
            Some(operator) => SourceArgumentPrefix::Optional {
                operator,
                before: &[],
                after: ArgumentPrefix::Outside(&[]),
            },
            None => SourceArgumentPrefix::Direct(ArgumentPrefix::Outside(&[])),
        };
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
        match self.prefix {
            SourceArgumentPrefix::Direct(_) => AccessKind::Ordinary,
            SourceArgumentPrefix::Optional { .. } => AccessKind::Optional,
            SourceArgumentPrefix::Empty { operator, .. } => {
                if operator.is_some() {
                    AccessKind::Optional
                } else {
                    AccessKind::Ordinary
                }
            }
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
        if self
            .type_arguments
            .as_ref()
            .is_some_and(ExpressionTypeArguments::has_comments)
        {
            return true;
        }
        match &self.prefix {
            SourceArgumentPrefix::Direct(prefix) => {
                !prefix.belongs_to_arguments() && !prefix.comments().is_empty()
            }
            SourceArgumentPrefix::Optional { before, after, .. } => {
                !before.is_empty() || !after.belongs_to_arguments() && !after.comments().is_empty()
            }
            SourceArgumentPrefix::Empty { .. } => true,
        }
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
        self.breaks == ArgumentBreaks::SourceObject
    }

    pub(super) fn merge(&mut self, other: Self) {
        self.has_function |= other.has_function;
        self.breaks = self.breaks.max(other.breaks);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CallAlternatives {
    Omit,
    Record,
}

/// Both fragments use the opener and comments emitted by the same call.
pub(super) struct CallArgumentAlternative<'ast> {
    pub(super) prefix: Option<Fragment<'ast>>,
    pub(super) expansion: ChainArgumentExpansion<'ast>,
}

pub(super) struct RecordedChainArguments<'ast> {
    pub(super) arguments: FormattedArguments<'ast>,
    pub(super) facts: ChainArgumentFacts,
    pub(super) alternative: Option<CallArgumentAlternative<'ast>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LastArgumentObservation {
    AllBreaks,
    /// No later value in the chain group can supply a competing source layout.
    SourceObject,
}

struct ChainRecording<'ast> {
    alternatives: CallAlternatives,
    last_argument: LastArgumentObservation,
    facts: ChainArgumentFacts,
    candidate: Option<CallArgumentAlternative<'ast>>,
}

pub(super) enum ChainArgumentExpansion<'ast> {
    Array(Fragment<'ast>),
    Object {
        flat: FlatFragment<'ast>,
        expanded: Fragment<'ast>,
    },
}

/// The actual prefix owner reports its emitted boundary after receiving a tail.
/// Its ordinary caller only needs the tail; a chain also consumes the layout fact.
pub(super) struct FormattedArguments<'ast> {
    pub(super) tail: Option<ExpressionTail<'ast>>,
    pub(super) has_outside_prefix: bool,
}

enum ArgumentPrefix<'ast> {
    Outside(&'ast [Comment]),
    Arguments(&'ast [Comment]),
}

impl<'ast> ArgumentPrefix<'ast> {
    fn comments(&self) -> &'ast [Comment] {
        match self {
            Self::Outside(comments) | Self::Arguments(comments) => comments,
        }
    }

    fn belongs_to_arguments(&self) -> bool {
        matches!(self, Self::Arguments(_))
    }

    fn can_relocate(
        comments: &[Comment],
        binding: CommentBinding,
        target: Option<Span>,
        starts_line: impl Fn(u32) -> bool,
    ) -> bool {
        binding.allows_relocation(target)
            && comments.iter().all(|comment| {
                comment.kind != CommentKind::Line
                    || matches!(binding, CommentBinding::Unbound) && starts_line(comment.span.start)
            })
    }
}

enum SourceArgumentPrefix<'ast> {
    Direct(ArgumentPrefix<'ast>),
    Optional {
        operator: Span,
        before: &'ast [Comment],
        after: ArgumentPrefix<'ast>,
    },
    Empty {
        operator: Option<Span>,
        comments: &'ast [Comment],
    },
}

impl SourceArgumentPrefix<'_> {
    fn has_comments(&self) -> bool {
        match self {
            Self::Direct(prefix) => !prefix.comments().is_empty(),
            Self::Optional { before, after, .. } => {
                !before.is_empty() || !after.comments().is_empty()
            }
            Self::Empty { .. } => true,
        }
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

    /// The enclosing chain has already proved that this argument boundary is
    /// comment- and diagnostic-clear. Preserve the actual source token geometry.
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

    /// A packet moves into an empty call only if that prefix can own it again.
    pub(super) fn empty_call_prefix_can_relocate(
        &self,
        callee: Expr,
        opening: u32,
        comments: &[Comment],
    ) -> bool {
        let callee_start = callee.span(self.ast).start;
        let start = comments
            .first()
            .map_or(callee_start, |comment| callee_start.min(comment.span.start));
        self.comment_binding(comments, Span::new(start, opening + 1), None)
            .allows_relocation(None)
            && self.source_cast_head(callee).is_none()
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
        let prefix_comments = &boundary_comments[..prefix_count];
        let (prefix, mut callee_mode) = match operator {
            None => {
                let span = Span::new(prefix_start, opening);
                let (prefix, mode) = self.argument_prefix(first.as_mut(), span, prefix_comments);
                (SourceArgumentPrefix::Direct(prefix), mode)
            }
            Some(operator) => {
                let before_count =
                    prefix_comments.partition_point(|comment| comment.span.end <= operator.start);
                let (before, after) = prefix_comments.split_at(before_count);
                let before_span = Span::new(prefix_start, operator.start);
                self.prepare_first_argument_suppression(first.as_mut(), before, operator.start);
                let before_mode = self.trailing_content_mode(before_span, false);
                let after_span = Span::new(operator.end, opening);
                let (after, after_mode) = self.argument_prefix(first.as_mut(), after_span, after);
                let mode = if before_mode == ContentMode::Verbatim
                    || after_mode == ContentMode::Verbatim
                {
                    ContentMode::Verbatim
                } else {
                    ContentMode::Formatted
                };
                let prefix = SourceArgumentPrefix::Optional {
                    operator,
                    before,
                    after,
                };
                (prefix, mode)
            }
        };
        let mut prefix =
            if first.is_none() && prefix.has_comments() && callee_mode == ContentMode::Formatted {
                let comments = prefix_comments;
                if !comments.is_empty()
                    && self.empty_call_prefix_can_relocate(
                        callee,
                        opening,
                        self.source_comments_in_range(Span::new(callee_span.start, opening)),
                    )
                {
                    SourceArgumentPrefix::Empty { operator, comments }
                } else {
                    prefix
                }
            } else {
                prefix
            };
        // The packet after the angle list can protect that list independently
        // of the mode selected for its callee.
        let prefix_mode = callee_mode;
        let mut source_opening = None;
        if let Some(types) = &mut type_arguments {
            let empty_prefix_mode = if first.is_none() && self.has_suppression {
                self.content_mode(prefix_comments)
            } else {
                ContentMode::Formatted
            };
            if callee_mode == ContentMode::Verbatim || empty_prefix_mode == ContentMode::Verbatim {
                types.mode = ContentMode::Verbatim;
            }
            if self.has_suppression
                && let Some(first) = &mut first
            {
                let inside = &boundary_comments[prefix_count..];
                let mut trailing_types = false;
                for position in self.suppression_positions(inside, gap.end) {
                    match position {
                        SuppressionPosition::EndOfLine => {
                            types.mode = ContentMode::Verbatim;
                            trailing_types = true;
                        }
                        SuppressionPosition::OwnLine | SuppressionPosition::Inline => {
                            first.mode = ContentMode::Verbatim;
                        }
                    }
                }
                if trailing_types && let Some(last) = inside.last() {
                    // The actual angle owner precedes this end-of-line packet.
                    // Carry only the opener and leading comments; argument values
                    // and their selected layouts keep their independent modes.
                    source_opening = Some(SourceArgumentOpening {
                        span: Span::new(opening, last.span.end),
                        following: self.source_line_constraint(last.span.end, gap.end),
                    });
                }
            }
            callee_mode = types.callee_mode;
        }
        if source_opening.is_some() {
            // The retained opener starts at the source `(`. Its exterior
            // prefix must be consumed before either argument layout emits it.
            let exterior = match &mut prefix {
                SourceArgumentPrefix::Direct(prefix) => Some(prefix),
                SourceArgumentPrefix::Optional { after, .. } => Some(after),
                SourceArgumentPrefix::Empty { .. } => None,
            };
            if let Some(prefix) = exterior {
                *prefix = ArgumentPrefix::Outside(prefix.comments());
            }
        }
        let content = Span::new(opening + 1, end - 1);
        let closing = self.terminal_close_boundary(content, || {
            let mut arguments = arguments.iter().rev();
            let last: Argument = ast.get_node_in_sub_range(arguments.next()?);
            let head_start = arguments.next().map_or(content.start, |id| {
                let argument: Argument = ast.get_node_in_sub_range(id);
                argument.span(ast).end
            });
            Some((self.terminal_argument_content_span(last), head_start))
        });
        let mut list = SourceArguments {
            arguments,
            first,
            delimiters: Span::new(opening, end),
            closing,
            callee,
            call: None,
            callee_span,
            type_arguments,
            source_opening,
            prefix,
            prefix_mode,
            callee_mode,
            call_mode: if first.is_none() {
                self.content_mode(&boundary_comments[prefix_count..])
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

    fn argument_prefix(
        &self,
        first: Option<&mut SourceFirstArgument>,
        span: Span,
        comments: &'ast [Comment],
    ) -> (ArgumentPrefix<'ast>, ContentMode) {
        if comments.is_empty() {
            return (ArgumentPrefix::Outside(comments), ContentMode::Formatted);
        }
        let Some(first) = first else {
            return (
                ArgumentPrefix::Outside(comments),
                self.trailing_content_mode(span, false),
            );
        };
        let first_span = first.node.span(self.ast);
        let last_line_break = if self.has_suppression {
            self.source(Span::new(span.start, first_span.start))
                .rfind(['\n', '\r', '\u{2028}', '\u{2029}'])
                .map(|offset| span.start + offset as u32)
        } else {
            None
        };
        let mut callee_mode = ContentMode::Formatted;
        let mut first_mode = ContentMode::Formatted;
        for (run, position) in self.suppressed_comment_runs(comments, span.end) {
            // The complete opening gap decides the target before relocation.
            // A same-line marker followed by a source line break trails the callee,
            // including when the break is inside the argument opening packet.
            if !matches!(position, SuppressionPosition::OwnLine)
                && last_line_break.is_some_and(|end| run[run.len() - 1].span.end <= end)
            {
                callee_mode = ContentMode::Verbatim;
            } else {
                first_mode = ContentMode::Verbatim;
            }
        }
        if first_mode == ContentMode::Verbatim {
            first.mode = first_mode;
        }
        let target = self.has_suppression.then_some(first_span);
        let boundary = Span::new(span.start, span.end + 1);
        let binding = if first_mode == ContentMode::Verbatim {
            // An opaque argument carries the complete annotation packet with it.
            // Line directives still retain their source boundary.
            let binding = self.comment_run_binding(comments.iter().copied(), |comment| {
                let roles = self.comment_roles(comment);
                if roles.intersects(CommentRoles::DIAGNOSTIC | CommentRoles::FILE_DIRECTIVE) {
                    CommentBinding::SourceBound
                } else if roles.is_empty() {
                    CommentBinding::Unbound
                } else {
                    CommentBinding::BoundTo(first_span)
                }
            });
            if self.diagnostic_range_is_sensitive(boundary) {
                CommentBinding::SourceBound
            } else {
                binding
            }
        } else {
            self.comment_binding(comments, boundary, target)
        };
        let prefix = if callee_mode == ContentMode::Formatted
            && ArgumentPrefix::can_relocate(comments, binding, target, |start| {
                self.layout_line_starts_line(start)
            }) {
            ArgumentPrefix::Arguments(comments)
        } else {
            ArgumentPrefix::Outside(comments)
        };
        (prefix, callee_mode)
    }

    fn prepare_first_argument_suppression(
        &self,
        first: Option<&mut SourceFirstArgument>,
        comments: &[Comment],
        following_start: u32,
    ) {
        if !self.has_suppression {
            return;
        }
        let Some(first) = first else {
            return;
        };
        // Relocation and consumption are separate: an own-line marker before
        // the opener still targets this actual argument when it stays outside.
        if self
            .suppression_positions(comments, following_start)
            .any(|position| matches!(position, SuppressionPosition::OwnLine))
        {
            first.mode = ContentMode::Verbatim;
        }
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
            let own_line = if self.comment_roles(*comment).is_empty() {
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
        if list.source_opening.is_some()
            || list.callee_mode != ContentMode::Formatted
            || first.mode != ContentMode::Formatted
        {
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
            && self.argument_boundaries_are_clear(list)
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
        if !multiline || self.diagnostic_range_is_sensitive(content) {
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
    fn argument_boundaries_are_clear(&self, list: &SourceArguments<'ast>) -> bool {
        if list.source_opening.is_some()
            || list.callee_mode != ContentMode::Formatted
            || list
                .first
                .is_some_and(|first| first.mode != ContentMode::Formatted)
            || list.has_outside_prefix()
        {
            return false;
        }
        let mut previous = list.callee_span.end;
        for id in list.arguments.iter() {
            let argument: Argument = self.ast.get_node_in_sub_range(id);
            let span = argument.span(self.ast);
            if !self.call_span_is_source_clear(Span::new(previous, span.start)) {
                return false;
            }
            previous = span.end;
        }
        self.call_span_is_source_clear(Span::new(previous, list.delimiters.end - 1))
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
        if list.source_opening.is_some()
            || list.callee_mode == ContentMode::Verbatim
            || first.mode == ContentMode::Verbatim
        {
            return CallArgumentFrame::Ordinary;
        }
        let ast = self.ast;
        if !commented_first {
            if matches!(&list.prefix, SourceArgumentPrefix::Direct(prefix)
            if prefix.belongs_to_arguments() && !prefix.comments().is_empty())
            {
                return CallArgumentFrame::Ordinary;
            }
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
            role: CallFrameRole::Module { commented_first },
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
        alternatives: Option<CallAlternatives>,
        last_argument: LastArgumentObservation,
        writer: &mut Writer<'ast>,
    ) -> Result<RecordedChainArguments<'ast>, FormatError> {
        let mut recording = ChainRecording {
            alternatives: alternatives.unwrap_or(CallAlternatives::Omit),
            last_argument,
            facts: ChainArgumentFacts::default(),
            candidate: None,
        };
        let arguments = self.format_observed_source_arguments(
            list,
            tail,
            alternatives.map(|_| &mut recording),
            writer,
        )?;
        Ok(RecordedChainArguments {
            arguments,
            facts: recording.facts,
            alternative: recording.candidate,
        })
    }

    fn embed_argument_head_is_inline(&self, opening: u32, start: u32) -> bool {
        let comments = self.source_comments_in_range(Span::new(opening, start));
        comments.iter().all(|&comment| {
            comment.kind == CommentKind::Block
                && self.comment_roles(comment).is_empty()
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
            && list.source_opening.is_none()
            && !list.has_outside_prefix()
            && self.call_span_is_source_clear(Span::new(
                list.callee_span.end,
                list.delimiters.start + 1,
            ))
            && self.call_span_is_source_clear(Span::new(span.end, list.delimiters.end - 1))
            && self.embed_argument_head_is_inline(list.delimiters.start + 1, span.start)
            && self.coverage_lines.ranges(list.delimiters).is_empty()
            && !self.has_line_directive_in(list.delimiters)
            && !self.diagnostic_range_is_sensitive(list.delimiters))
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
                    gap,
                    span,
                    leading,
                    None,
                    ItemOpening {
                        head: CommentRunLayout::GroupedLeading(span.start),
                        separator_transition: None,
                        protect_lint_lines: false,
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

    fn format_source_argument_list(
        &mut self,
        list: &SourceArguments<'ast>,
        tail: Option<ExpressionTail<'ast>>,
        mut recording: Option<&mut ChainRecording<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<FormattedArguments<'ast>, FormatError> {
        let alternatives = recording
            .as_ref()
            .map_or(CallAlternatives::Omit, |recording| recording.alternatives);
        let ast = self.ast;
        let SourceArguments {
            arguments,
            first,
            delimiters,
            closing,
            callee_span,
            callee_mode,
            call_mode,
            prefix_mode,
            ref type_arguments,
            source_opening,
            ref prefix,
            group,
            mut frame,
            jsx_call,
            binary_indent,
            constructor,
            allow_composition,
            ..
        } = *list;
        let first_mode = first.map_or(ContentMode::Formatted, |argument| argument.mode);
        let opening = delimiters.start;
        let carries_operator =
            type_arguments.is_some() || matches!(prefix, SourceArgumentPrefix::Optional { .. });
        let write_prefix = |formatter: &mut Self, writer: &mut Writer<'ast>| {
            let mut has_outside_prefix = false;
            let (prefix_start, tail) = if let Some(types) = type_arguments {
                // The angle owner prints this pending tail before its opener.
                has_outside_prefix = types.has_comments()
                    || tail.as_ref().is_some_and(|tail| !tail.comments.is_empty());
                let end = types.node.span(ast).end;
                formatter.format_expression_type_arguments(types, tail, writer)?;
                (end, None)
            } else {
                (callee_span.end, tail)
            };
            let source_end = tail.as_ref().map_or(prefix_start, |tail| tail.source_end);
            let content_start = match prefix {
                SourceArgumentPrefix::Empty { operator, comments } => {
                    let comments = if tail.is_some() {
                        formatter.comments.between(Span::new(source_end, opening))?
                    } else {
                        *comments
                    };
                    has_outside_prefix |= !comments.is_empty();
                    formatter.comments.claim(comments)?;
                    formatter
                        .format_empty_argument_prefix(comments, *operator, source_end, writer)?;
                    if operator.is_some() {
                        writer.text("?.");
                    }
                    opening + 1
                }
                SourceArgumentPrefix::Direct(prefix) => {
                    let before = formatter.comments.between(Span::new(source_end, opening))?;
                    if before.is_empty() && tail.is_none() {
                        if source_end != opening {
                            let gap = if first.is_none()
                                && formatter.has_line_directive_in(Span::new(
                                    opening + 1,
                                    delimiters.end - 1,
                                )) {
                                formatter.token_gap_constraint(source_end, opening)
                            } else {
                                formatter.line_constraint(source_end, opening)
                            };
                            gap.write(writer, FlatSeparator::Empty, |_| {});
                        }
                        return Ok((opening + 1, has_outside_prefix));
                    }
                    let prefix_belongs_to_arguments = prefix.belongs_to_arguments();
                    let move_tail = first.is_some()
                        && (prefix.comments().is_empty() || prefix_belongs_to_arguments)
                        && tail.as_ref().is_some_and(|tail| {
                            let binding = formatter.comment_binding(
                                tail.comments,
                                Span::new(source_end, opening + 1),
                                None,
                            );
                            // The formatter's visual line placement ignores
                            // indentation that will disappear with the source pair.
                            ArgumentPrefix::can_relocate(tail.comments, binding, None, |start| {
                                formatter.layout_position_starts_line(start)
                            })
                        });
                    let outside_count = if move_tail {
                        // A borrowed callee tail becomes part of the first argument
                        // boundary, including for frames that require it to be clear.
                        frame = frame.with_borrowed_argument_prefix();
                        0
                    } else if prefix_belongs_to_arguments {
                        tail.as_ref().map_or(0, |tail| tail.comments.len())
                    } else {
                        before.len()
                    };
                    let (outside, inside) = before.split_at(outside_count);
                    has_outside_prefix |= !outside.is_empty();
                    let boundary = formatter.prepare_comment_boundary(outside, source_end, opening);
                    formatter.format_comment_boundary(&boundary, writer)?;
                    if prefix_mode == ContentMode::Verbatim
                        && formatter.content_mode(outside) == ContentMode::Verbatim
                        && (first.is_some() || !formatter.diagnostic_line_is_covered(opening))
                    {
                        // A line break keeps this marker attached to the callee.
                        // With no first argument to receive it, the opener can
                        // stay on a covered source line with the rest of the call.
                        writer.hard_line();
                    } else {
                        boundary
                            .line_constraint()
                            .write(writer, FlatSeparator::Empty, |_| {});
                    }
                    if inside.is_empty() {
                        opening + 1
                    } else if move_tail {
                        source_end
                    } else {
                        prefix_start
                    }
                }
                SourceArgumentPrefix::Optional {
                    operator,
                    before,
                    after,
                } => {
                    let before = if tail.is_some() {
                        formatter
                            .comments
                            .between(Span::new(source_end, operator.start))?
                    } else {
                        *before
                    };
                    has_outside_prefix |= !before.is_empty();
                    let boundary =
                        formatter.prepare_comment_boundary(before, source_end, operator.start);
                    formatter.format_comment_boundary(&boundary, writer)?;
                    boundary
                        .line_constraint()
                        .write(writer, FlatSeparator::Empty, |_| {});
                    writer.text("?.");
                    if after.belongs_to_arguments() {
                        operator.end
                    } else {
                        let after = after.comments();
                        has_outside_prefix |= !after.is_empty();
                        let boundary =
                            formatter.prepare_comment_boundary(after, operator.end, opening);
                        formatter.format_comment_boundary(&boundary, writer)?;
                        if first.is_some()
                            && prefix_mode == ContentMode::Verbatim
                            && formatter.content_mode(after) == ContentMode::Verbatim
                        {
                            writer.hard_line();
                        } else {
                            boundary
                                .line_constraint()
                                .write(writer, FlatSeparator::Empty, |_| {});
                        }
                        opening + 1
                    }
                }
            };
            Ok::<_, FormatError>((content_start, has_outside_prefix))
        };
        let ((content_start, has_outside_prefix), call_prefix) =
            if carries_operator && alternatives == CallAlternatives::Record {
                let (prefix, opening) =
                    writer.record_with_value(|writer| write_prefix(self, writer))?;
                writer.write_fragment(prefix);
                (opening, Some(prefix))
            } else {
                (write_prefix(self, writer)?, None)
            };
        let content_start = source_opening.map_or(content_start, |opening| opening.span.end);
        let content = Span::new(content_start, delimiters.end - 1);
        if first.is_none() {
            if call_mode == ContentMode::Verbatim {
                self.format_verbatim(delimiters, writer)?;
                return Ok(FormattedArguments {
                    tail: None,
                    has_outside_prefix,
                });
            }
            let comments = self.comments.between(content)?;
            if comments.is_empty() {
                writer.text("(");
                writer.text(")");
                return Ok(FormattedArguments {
                    tail: None,
                    has_outside_prefix,
                });
            }
            if content.start == opening + 1 && self.has_line_directive_in(content) {
                self.comments.claim(comments)?;
                group.write(false, writer, |writer| {
                    writer.text("(");
                    self.format_empty_list_comments(content, comments, writer)?;
                    writer.text(")");
                    Ok::<_, FormatError>(())
                })?;
                return Ok(FormattedArguments {
                    tail: None,
                    has_outside_prefix,
                });
            }
        }
        let (lint, covered_opening) = if self.has_lint_line_directives()
            && let Some(argument) = first
        {
            self.runtime_call_lint(
                Span::new(content.start.min(opening), delimiters.end),
                content,
                callee_span.end,
                source_opening
                    .is_none()
                    .then(|| Span::new(opening + 1, argument.node.span(ast).start)),
            )
        } else {
            Default::default()
        };
        let protect_runtime_items = lint.protect_items;
        let ranges = self.coverage_lines.ranges(delimiters);
        let covered;
        let coverage = if ranges.is_empty() {
            None
        } else {
            let content = Span::new(
                source_opening.map_or(opening + 1, |opening| opening.span.end),
                content.end,
            );
            covered = self.covered_call_arguments(ranges, content, arguments);
            Some(&covered)
        };
        let fixed_frame = frame.is_fixed();
        // An emitted empty separator expands the actual call group below.
        let expand =
            !fixed_frame && allow_composition && self.arguments_are_function_composition(arguments);
        let closing = if let Some(gap) = coverage.and_then(|lines| lines.closing) {
            DelimitedClose::Fixed(self.source_line_constraint(gap.start, gap.end))
        } else if fixed_frame || source_opening.is_some() || callee_mode != ContentMode::Formatted {
            DelimitedClose::Source
        } else {
            DelimitedClose::Terminal(closing)
        };
        let hugs_collection = || {
            source_opening.is_none()
                && arguments.len() == 1
                && first.is_some_and(|argument| match ast.argument_data(argument.node) {
                    ArgumentData::Expr(expression) => {
                        self.sole_collection_argument_can_hug(expression)
                    }
                    ArgumentData::SpreadElement(_) => false,
                })
                && !self.source_has_comment_in_range(content)
                && !self.diagnostic_range_is_sensitive(content)
        };
        let can_select =
            !fixed_frame && !expand && coverage.is_none_or(|lines| !lines.blocks_selection);
        // A sole collection already hugs a covered opener in its ordinary frame.
        let covered_hug = (can_select && covered_opening.is_some()).then(hugs_collection);
        let can_select = can_select && covered_hug != Some(true);
        let formatted = first_mode == ContentMode::Formatted
            && callee_mode == ContentMode::Formatted
            && prefix_mode == ContentMode::Formatted;
        let mut selected = None;
        if can_select && formatted {
            selected = self.select_argument_layout(arguments);
        }
        // Protected content keeps its ordinary hugging layout before considering
        // a selected argument. Unprotected content tries selection first.
        let hugged = selected.is_none()
            && (fixed_frame || covered_hug.unwrap_or_else(hugs_collection))
            && coverage.is_none_or(|lines| lines.opening.is_none() && lines.closing.is_none());
        if can_select && !formatted && !hugged {
            selected = self.select_argument_layout(arguments);
        }
        if let Some(selected) = selected {
            let write = |formatter: &mut Self, covered_opening| {
                formatter.format_selected_arguments(
                    SelectedArgumentSequence {
                        arguments,
                        content,
                        protect_runtime_items,
                    },
                    ArgumentHead {
                        first_mode,
                        source_opening,
                        covered_opening,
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
                    alternatives,
                    writer,
                )
            };
            let expansion = match covered_opening {
                Some(constraint) => {
                    self.with_lint_continuation(callee_span.end, opening, |formatter, released| {
                        write(formatter, (!released).then_some(constraint))
                    })
                }
                None => write(self, None),
            }?;
            if let (Some(recording), Some(expansion)) = (recording, expansion) {
                recording.candidate = Some(CallArgumentAlternative {
                    prefix: call_prefix,
                    expansion,
                });
            }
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
            protect_runtime_items,
            covered_ranges: ranges,
        };
        let tail = group.write(expand, writer, |writer| {
            if let Some(opening) = source_opening {
                self.format_verbatim(opening.span, writer)?;
            } else {
                writer.text("(");
            }
            let mut write_items = |writer: &mut Writer<'ast>| {
                if let Some(gap) = coverage.and_then(|lines| lines.opening) {
                    self.write_coverage_gap(gap, FlatSeparator::Empty, writer);
                } else if !hugged && (first.is_some() || !self.comments.in_range(content).is_empty()) {
                    if let Some(opening) = source_opening {
                        opening
                            .following
                            .write_breakable(writer, FlatSeparator::Empty);
                    } else {
                        self.write_list_opening(content, covered_opening, writer);
                    }
                }
                let mut arguments = arguments
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id))
                    .peekable();
                let mut previous = None;
                while let Some(argument) = arguments.next() {
                    let (item, terminal_line) = self.prepare_argument_slot(
                        argument,
                        arguments.peek().copied(),
                        previous,
                        &layout,
                        writer,
                    )?;
                    let output = self.with_covered_item_end(item.item_end(), terminal_line, |formatter| {
                        if let Some(callback) = frame.test_callback()
                            && callback.argument == argument && item.mode == ContentMode::Formatted
                        {
                            if let Some(recording) = recording.as_deref_mut() {
                                recording.facts.has_function = true;
                            }
                            formatter.format_test_callback(callback, jsx_call, writer)
                        } else if let Some((wrapper_expression, wrapper)) = frame.angular_wrapper()
                            && matches!(ast.argument_data(argument), ArgumentData::Expr(expression) if expression == wrapper_expression)
                        {
                            formatter.format_expression_output(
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
                            if recording.last_argument == LastArgumentObservation::SourceObject && arguments.peek().is_none()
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
                                    formatter.observe_source_object_expansion(|formatter| {
                                        writer.write_with_intrinsic_lines(|writer| write(formatter, writer))
                                    })?;
                                if expanded && !intrinsic {
                                    facts.breaks = ArgumentBreaks::SourceObject;
                                }
                                Ok(output)
                            } else {
                                let (value, output) = formatter.record_argument_with_chain_facts(
                                    argument, item.mode, binary_indent, jsx_call, Some(facts), writer,
                                )?;
                                writer.write_fragment(value);
                                Ok(output)
                            }
                        } else {
                            formatter.format_argument_with_context(
                                argument,
                                item.mode,
                                binary_indent,
                                jsx_call,
                                recording.as_deref_mut().map(|recording| &mut recording.facts),
                                writer,
                            )
                        }
                    })?;
                    previous = Some(self.finish_delimited_item_with_closing(item, output.pending, closing, writer)?);
                }
                let end = previous.map_or(content.start, |boundary| boundary.end);
                let end = self.format_argument_dangling(Span::new(end, content.end), writer)?;
                Ok((end, previous.and_then(|boundary| boundary.terminal_close)))
            };
            let (end, terminal_close) = if hugged {
                write_items(writer)?
            } else {
                writer.indent(write_items)?
            };
            if let Some(gap) = coverage.and_then(|lines| lines.closing) {
                self.write_coverage_gap(gap, FlatSeparator::Empty, writer);
            } else {
                if !hugged && (first.is_some() || end != content.start) {
                    terminal_close.unwrap_or_else(|| closing.constraint(self, end, content.end))
                        .write_breakable(writer, FlatSeparator::Empty);
                }
                if let CallArgumentFrame::Fixed { closing, .. } = frame {
                    let closing = match closing {
                        LineConstraint::Unconstrained => terminal_close.unwrap_or(closing),
                        _ => closing,
                    };
                    closing.write(writer, FlatSeparator::Empty, |_| {});
                }
            }
            writer.text(")");
            Ok(None)
        })?;
        // A fixed or structurally expanded argument frame already owns its
        // collection preferences; they must not expand the enclosing chain.
        if (fixed_frame || expand)
            && let Some(recording) = recording
        {
            recording.facts.breaks = ArgumentBreaks::Independent;
        }
        Ok(FormattedArguments {
            tail,
            has_outside_prefix,
        })
    }
    #[cold]
    fn covered_call_arguments(
        &self,
        coverage: &'ast [Span],
        content: Span,
        arguments: SubRange<Argument>,
    ) -> CoveredCallArguments {
        let ast = self.ast;
        let first = arguments.first().map_or(content.end, |id| {
            let first: Argument = ast.get_node_in_sub_range(id);
            first.span(ast).start
        });
        let opening = gap_is_covered(coverage, Span::new(content.start - 1, first)).then(|| {
            let next = self
                .source_comments_in_range(Span::new(content.start, first))
                .first()
                .map_or(first, |comment| comment.span.start);
            Span::new(content.start, next)
        });
        let closing = arguments.last().and_then(|id| {
            let last: Argument = ast.get_node_in_sub_range(id);
            let end = last.span(ast).end;
            gap_is_covered(coverage, Span::new(end - 1, content.end)).then(|| {
                let previous = self
                    .source_comments_in_range(Span::new(end, content.end))
                    .last()
                    .map_or(end, |comment| comment.span.end);
                Span::new(previous, content.end)
            })
        });
        let blocks_selection = opening.is_some()
            || closing.is_some()
            || self.coverage_reaches_call_separator(coverage, arguments);
        CoveredCallArguments {
            opening,
            closing,
            blocks_selection,
        }
    }

    #[cold]
    fn covered_argument_slot_lines(
        &self,
        coverage: &[Span],
        span: Span,
        following: Option<Span>,
        end: u32,
    ) -> ArgumentSlotLines {
        let leading = Span::new(end.saturating_sub(1), span.start);
        let head = gap_is_covered(coverage, leading);
        let separator = head
            && self
                .comments
                .in_range(Span::new(end, span.start))
                .first()
                .is_none_or(|first| {
                    gap_is_covered(coverage, Span::new(leading.start, first.span.start))
                });
        let following = following
            .is_some_and(|next| gap_is_covered(coverage, Span::new(span.end - 1, next.start)));
        ArgumentSlotLines {
            head,
            separator,
            following,
        }
    }

    #[cold]
    fn coverage_reaches_call_separator(
        &self,
        coverage: &[Span],
        arguments: SubRange<Argument>,
    ) -> bool {
        let ast = self.ast;
        let mut arguments = arguments
            .iter()
            .map(|id| {
                let argument: Argument = ast.get_node_in_sub_range(id);
                argument.span(ast)
            })
            .peekable();
        coverage.iter().any(|range| {
            while arguments
                .next_if(|argument| argument.end <= range.start)
                .is_some()
            {}
            // An interior marker belongs to the value and leaves list candidates available.
            arguments
                .peek()
                .is_none_or(|argument| range.start <= argument.start || argument.end <= range.end)
        })
    }

    fn prepare_argument_slot(
        &mut self,
        argument: Argument,
        following: Option<Argument>,
        previous: Option<ItemBoundary>,
        layout: &ArgumentListLayout<'_>,
        writer: &mut Writer<'ast>,
    ) -> Result<(PreparedItem, Option<Span>), FormatError> {
        let span = argument.span(self.ast);
        let following = following.map(|argument| argument.span(self.ast));
        let frame = layout.frame;
        let end = previous.map_or(layout.content.start, |boundary| boundary.end);
        let lines = if layout.covered_ranges.is_empty() {
            ArgumentSlotLines::default()
        } else {
            self.covered_argument_slot_lines(layout.covered_ranges, span, following, end)
        };
        let empty_line_after = following
            .filter(|_| !frame.is_fixed())
            .map(|next| self.call_argument_has_empty_line_after(Span::new(span.end, next.start)));
        if let Some(previous) = previous {
            let leading = self.comments.between(Span::new(end, span.start))?;
            let next = leading
                .first()
                .map_or(span.start, |comment| comment.span.start);
            let separator = if matches!(frame, CallArgumentFrame::Fixed { .. })
                && (matches!(previous.separator, Separator::EmptyLine)
                    && leading
                        .iter()
                        .any(|comment| comment.kind == CommentKind::Line)
                    || leading.first().is_some_and(|comment| {
                        self.layout_position_starts_line(comment.span.start)
                    }) && leading
                        .last()
                        .is_some_and(|comment| self.line_breaks(comment.span.end, span.start) != 0))
            {
                Separator::OwnLineComment
            } else {
                previous.separator
            };
            if lines.separator {
                self.write_coverage_gap(Span::new(end, next), FlatSeparator::Space, writer);
            } else {
                frame.separator(
                    separator,
                    self.source_separator_constraint(end, next, previous.transition.as_ref()),
                    writer,
                );
            }
        }
        let mut item = self.prepare_call_argument_item_with_policy(
            span,
            following.map_or(FollowingItem::End, FollowingItem::Node),
            Span::new(end, layout.content.end),
            CallArgumentPolicy {
                trailing_comma: layout.trailing_comma,
                protect_runtime_items: layout.protect_runtime_items,
                source_head: lines.head,
            },
            previous.and_then(|boundary| boundary.transition),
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
        let terminal_line = if layout.protect_runtime_items {
            // A token contained on the covered line has no internal layout to protect.
            let protection = match self.ast.argument_data(argument) {
                ArgumentData::Expr(expression)
                    if super::is_single_token_value(self.ast.expr_data(expression)) =>
                {
                    RuntimeItemProtection::Separator
                }
                _ => RuntimeItemProtection::ContainedOperand,
            };
            self.protect_runtime_item(&mut item, protection)
        } else {
            None
        };
        if lines.following {
            item.retain_coverage_gap();
        }
        Ok((item, terminal_line))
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
    /// Effective trailing ignore targets are already excluded by the item's mode;
    /// mandatory line breaks are checked on the recorded fragments.
    fn first_callback_has_boundary_comments(&self, item: &PreparedItem) -> bool {
        if self.source_has_comment_in_range(item.leading_gap()) {
            return true;
        }
        let gap = item.trailing_gap();
        let comments = self.source_comments_in_range(gap);
        let Some(comment) = comments.first() else {
            return false;
        };
        let comma = self.find_comma(gap, comments);
        comma.is_none_or(|comma| comment.span.start < comma)
    }

    pub(super) fn format_argument_dangling(
        &mut self,
        span: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<u32, FormatError> {
        let dangling = self.comments.claim_between(span)?;
        let Some(last) = dangling.last() else {
            return Ok(span.start);
        };
        if dangling
            .iter()
            .any(|comment| comment.kind == CommentKind::Line)
        {
            writer.break_parent();
        }
        self.format_comment_run(dangling, CommentRunLayout::Lines, writer)?;
        Ok(last.span.end)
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

    #[test]
    fn covered_terminal_comments() {
        let context = ExpressionContext::at(ExpressionPosition::Nested);
        with_call_claims("// @ts-ignore\nrun<T>(value /* tail */);", |f, call| {
            let list = f.source_call(call, &context).unwrap();
            let end = list.first.unwrap().node.span(f.ast).end;
            assert!(matches!(
                f.terminal_close_constraint(list.closing, end),
                LineConstraint::SameLine
            ));
        });

        with_call_claims("// @ts-ignore\nrun<T>(value);", |f, call| {
            let list = f.source_call(call, &context).unwrap();
            let end = list.first.unwrap().node.span(f.ast).end;
            assert!(matches!(
                f.terminal_close_constraint(list.closing, end),
                LineConstraint::Unconstrained
            ));
        });
    }

    #[test]
    fn terminal_argument_diagnostic_head() {
        let source = "run<T>((// @ts-ignore\nvalue));";
        with_call_claims(source, |f, call| {
            let item = f
                .ast
                .get_node_in_sub_range(call.arguments(f.ast).first().unwrap());
            assert_eq!(f.source(f.terminal_argument_content_span(item)), "value");
        });
    }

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
                    role: CallFrameRole::Module { .. },
                    closing: LineConstraint::NewLine(_)
                }
            )
        });

        assert_call_frame("require('path');", |frame| {
            matches!(
                frame,
                CallArgumentFrame::Fixed {
                    role: CallFrameRole::Module { .. },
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
            let printed = writer.finish().print(f.options.into());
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
