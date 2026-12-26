//! Expression arrows with parameter, arrow-token and body boundary ownership.

use swc_next_ecma_ast::{
    ArrowFunctionBody, ArrowFunctionBodyData, ArrowFunctionExpression, AssignmentTargetData,
    Comment, CommentKind, Expr, ExprData, FormalParameterItemData, FormalParameterPatternData,
    FormalParameters, FunctionBody, GetSpan, Span, TsTypeAnnotation, TsTypeParameterDeclaration,
};

use super::parentheses::{ExpressionContent, ResolvedExpressionHead, SourceParentheses};
use super::{
    CopiedRawExpression, ExpressionContext, ExpressionLayout, ExpressionOpening, ExpressionOutput,
    ExpressionPosition, ExpressionStart, Formatter, JsxCallbackContext, SourceTailOwner, TailOwner,
};
use crate::formatter::comments::{
    CommentBinding, CommentRunLayout, ExpressionTail, HeadGapPlacement, NodeHead,
};
use crate::formatter::functions::{
    FunctionBodyAttachment, SignatureBoundaryRole, SignatureLintCoverage,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lists::TrailingCommaPolicy;
use crate::formatter::parameters::{
    ArrowParameterParentheses, ParameterFrame, SignatureParameterLayout, SourceParameters,
};
use crate::formatter::statements::{FunctionBodyLayout, IncomingStatement, StatementBodyLeading};
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::formatter::types::TypeGap;
use crate::formatter::types::callable::{
    SignatureReturn, SignatureReturnDelimiter, SignatureReturnEolTarget,
};
use crate::formatter::types::generics::TypeParameterContext;
use crate::{
    FormatError, TrailingCommas,
    document::{ConditionTarget, Fragment, RecordedGroup, Writer},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ArrowLayout {
    Ordinary,
    Assignment(ArrowHeadGap),
    /// The assignment already supplies the chain's opening gap and indent.
    AssignmentContinuation,
    Callee,
    Argument,
    JsxExpression,
}

pub(super) enum ArrowFrame {
    Expression,
    FixedCall(ParameterFrame),
}

/// A leading comment run owns the gap to the arrow's first signature.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ArrowHeadGap {
    Expression,
    LeadingComments,
}

impl ArrowLayout {
    pub(super) fn with_leading_comments(self) -> Self {
        match self {
            Self::Assignment(_) => Self::Assignment(ArrowHeadGap::LeadingComments),
            _ => self,
        }
    }
}

pub(super) enum RecordedArrow<'a> {
    Verbatim(Fragment<'a>),
    Formatted(FormattedRecordedArrow<'a>),
}

pub(super) struct FormattedRecordedArrow<'a> {
    pub(super) signature: Fragment<'a>,
    pub(super) independent_signature: bool,
    pub(super) body: RecordedGroup<'a>,
    pub(super) body_layout: ArrowBodyLayout,
    pub(super) normal: Fragment<'a>,
    pub(super) output: ExpressionOutput<'a>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ArrowBodyLayout {
    Hug,
    Block,
    Expression,
}

#[derive(Clone, Copy)]
pub(super) enum ArrowBodyGroup {
    Independent,
    TerminalArgument,
}

struct ArrowLink<'a> {
    signature: Fragment<'a>,
    following: Option<Fragment<'a>>,
    trailing: Option<ArrowLinkTail>,
}

struct ArrowLinkTail {
    span: Span,
    owner: ArrowLinkTailOwner,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArrowLinkTailOwner {
    Body,
    ParentOperation,
}

struct RecordedArrowChain<'a> {
    first: ArrowLink<'a>,
    rest: Vec<ArrowLink<'a>>,
    body: RecordedGroup<'a>,
    output: ExpressionOutput<'a>,
    should_break: bool,
    body_layout: ArrowBodyLayout,
}

struct ArrowChainChild<'a> {
    head: FormattedArrowHead<'a>,
    leading: &'a [Comment],
    start: u32,
    parentheses: Option<SourceParentheses>,
    lint_line_start: Option<u32>,
}

pub(super) struct VerbatimArrow {
    span: Span,
    opening: ArrowOpening,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ArrowOpening {
    Async,
    TypeParameters,
    Parenthesis,
    Identifier,
}

impl ArrowOpening {
    pub(super) fn statement_opening(self) -> ExpressionOpening {
        match self {
            Self::TypeParameters | Self::Parenthesis => ExpressionOpening::AsiContinuation,
            Self::Async | Self::Identifier => ExpressionOpening::Other,
        }
    }

    fn write_guard(self, start: ExpressionStart, writer: &mut Writer<'_>) {
        if start.needs_asi_guard() && self.statement_opening().needs_asi_guard() {
            start.write_statement_guard(writer);
        }
    }
}

struct ArrowReturnInput {
    annotation: TsTypeAnnotation,
    mode: ContentMode,
}

struct PreparedArrowGenerics<'ast> {
    node: TsTypeParameterDeclaration,
    mode: ContentMode,
    prefix: TypeGap<'ast>,
    following: TypeGap<'ast>,
    requires_comma: bool,
}

pub(super) struct FormattedArrowHead<'a> {
    arrow: ArrowFunctionExpression,
    opening: ArrowOpening,
    parameters: SourceParameters,
    generics: Option<PreparedArrowGenerics<'a>>,
    body_mode: ContentMode,
    result: Option<ArrowReturnInput>,
    parameter_start: u32,
    signature_end: u32,
    body: ArrowFunctionBody,
    body_span: Span,
    operator: u32,
    comments: &'a [Comment],
    before_count: usize,
}

pub(super) enum SourceArrow<'a> {
    Verbatim(VerbatimArrow),
    Formatted(FormattedArrowHead<'a>),
}

impl SourceArrow<'_> {
    pub(super) fn opening(&self) -> ArrowOpening {
        match self {
            Self::Formatted(head) => head.opening,
            Self::Verbatim(head) => head.opening,
        }
    }
}

pub(super) struct FormattedSourceArrow<'a> {
    arrow: ArrowFunctionExpression,
    opening: ArrowOpening,
    next: Option<ArrowChainChild<'a>>,
    parameters: SourceParameters,
    generics: Option<PreparedArrowGenerics<'a>>,
    parameter_start: u32,
    signature_end: u32,
    lint_coverage: SignatureLintCoverage,
    result: Option<SignatureReturn<'a>>,
    before: &'a [Comment],
    body: SourceArrowBody<'a>,
}

struct ArrowBoundary<'ast> {
    parameters: FormalParameters,
    parameter_span: Span,
    signature_end: u32,
    body: ArrowFunctionBody,
    body_span: Span,
    operator: u32,
    comments: &'ast [Comment],
    before_count: usize,
}

pub(super) enum PreparedArrowBody {
    FunctionBody(FunctionBody),
    Expression {
        expression: Expr,
        content: ExpressionContent,
    },
}

/// A JSX layout pair owns its ordinary head and line-owning source tail.
struct ArrowJsxComments<'ast> {
    prefix: &'ast [Comment],
    head: ResolvedExpressionHead<'ast>,
    tail: ArrowJsxTail<'ast>,
}

enum ArrowJsxTail<'ast> {
    Empty,
    Enclosed(ExpressionTail<'ast>),
    // Inline block tails keep the parent punctuation owner when the pair collapses.
    Parent(ExpressionTail<'ast>),
}

#[derive(Clone, Copy)]
enum ArrowBlockHead {
    Inline,
    OwnLine { following: LineConstraint },
}

impl ArrowBlockHead {
    fn before(self) -> LineConstraint {
        match self {
            Self::Inline => LineConstraint::SameLine,
            Self::OwnLine { .. } => LineConstraint::NewLine(1),
        }
    }
}

pub(super) struct SourceArrowBody<'a> {
    body: PreparedArrowBody,
    parameter_lint_owner: Option<Span>,
    parent_layout: ArrowLayout,
    body_span: Span,
    operator: u32,
    leading: &'a [Comment],
    body_leading: StatementBodyLeading<'a>,
    mode: ContentMode,
    first_statement: Option<IncomingStatement>,
    trailing_constraint: LineConstraint,
    leading_layout: CommentRunLayout,
    body_starts_line: bool,
    block_head: Option<ArrowBlockHead>,
    hug_body: bool,
    flat_conditional_pair: bool,
    jsx_callback: JsxCallbackContext,
    jsx_comments: Option<ArrowJsxComments<'a>>,
}

impl SourceArrowBody<'_> {
    fn layout(&self) -> ArrowBodyLayout {
        if self.hug_body {
            ArrowBodyLayout::Hug
        } else if matches!(self.body, PreparedArrowBody::FunctionBody(_)) {
            ArrowBodyLayout::Block
        } else {
            ArrowBodyLayout::Expression
        }
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    #[inline(always)]
    fn source_arrow_boundary(
        &self,
        arrow: ArrowFunctionExpression,
        generics: Option<TsTypeParameterDeclaration>,
        annotation: Option<TsTypeAnnotation>,
    ) -> Result<ArrowBoundary<'ast>, FormatError> {
        if (generics.is_some() || annotation.is_some()) && !self.ast.is_ts() {
            return Err(self.unsupported("typed arrow", arrow));
        }
        let params = arrow.params(self.ast);
        let parameter_span = params.span(self.ast);
        let body = arrow.body(self.ast);
        let body_span = body.span(self.ast);
        let signature_end = annotation.map_or(parameter_span.end, |node| node.span(self.ast).end);
        let gap = Span::new(signature_end, body_span.start);
        let comments = self.source_comments_in_range(gap);
        let Some(operator) = self.find_token(gap, comments, "=>") else {
            return Err(self.unsupported("arrow token boundary", arrow));
        };
        let before_count = comments.partition_point(|comment| comment.span.end <= operator);
        Ok(ArrowBoundary {
            parameters: params,
            parameter_span,
            signature_end,
            body,
            body_span,
            operator,
            comments,
            before_count,
        })
    }

    pub(super) fn source_arrow(
        &self,
        arrow: ArrowFunctionExpression,
    ) -> Result<SourceArrow<'ast>, FormatError> {
        let annotation = arrow.return_type(self.ast);
        let generic_node = arrow.type_parameters(self.ast);
        let boundary = self.source_arrow_boundary(arrow, generic_node, annotation)?;
        let parentheses =
            if generic_node.is_some() || annotation.is_some() || boundary.before_count != 0 {
                ArrowParameterParentheses::Required
            } else {
                ArrowParameterParentheses::Optional
            };
        let mut parameters = self.source_arrow_parameters(boundary.parameters, parentheses)?;
        let opening = if arrow.r#async(self.ast) {
            ArrowOpening::Async
        } else if generic_node.is_some() {
            ArrowOpening::TypeParameters
        } else if parameters.starts_with_parenthesis() {
            ArrowOpening::Parenthesis
        } else {
            ArrowOpening::Identifier
        };
        if parameters.enclosing_mode() == ContentMode::Verbatim {
            return Ok(SourceArrow::Verbatim(VerbatimArrow {
                span: arrow.span(self.ast),
                opening,
            }));
        }
        let mut source_return = None;
        let mut body_mode = ContentMode::Formatted;
        let generics = generic_node.map(|node| {
            let generic_span = node.span(self.ast);
            let prefix_start =
                arrow.span(self.ast).start + if opening == ArrowOpening::Async { 5 } else { 0 };
            let prefix_gap = Span::new(prefix_start, generic_span.start);
            let mut mode = self.source_content_mode(prefix_gap);
            let prefix_source = mode == ContentMode::Verbatim;
            let following_gap = Span::new(generic_span.end, boundary.parameter_span.start);
            let mut following_source = false;
            if self.has_suppression {
                let comments = self.source_comments_in_range(following_gap);
                following_source = self.content_mode(comments) == ContentMode::Verbatim;
                if following_source {
                    for (_, position) in self.suppressed_comment_runs(comments, following_gap.end) {
                        if matches!(position, SuppressionPosition::EndOfLine)
                            || (!parameters.has_parameters()
                                && matches!(position, SuppressionPosition::Inline))
                        {
                            mode = ContentMode::Verbatim;
                        } else if parameters.has_parameters() {
                            parameters.set_leading_mode(ContentMode::Verbatim);
                        } else if let Some(annotation) = annotation {
                            source_return = Some(annotation);
                        } else {
                            body_mode = ContentMode::Verbatim;
                        }
                    }
                }
            }
            let members = node.params(self.ast);
            let requires_comma = self.ast.lang().requires_generic_arrow_disambiguation()
                && members.len() == 1
                && members.iter().next().is_some_and(|id| {
                    let member = self.ast.get_node_in_sub_range(id);
                    member.constraint(self.ast).is_none()
                });
            PreparedArrowGenerics {
                node,
                mode,
                prefix: self.prepare_type_gap(prefix_gap, prefix_source),
                following: self.prepare_type_gap(following_gap, following_source),
                requires_comma,
            }
        });
        let result = annotation.map(|annotation| ArrowReturnInput {
            annotation,
            mode: if source_return.is_some() {
                ContentMode::Verbatim
            } else {
                ContentMode::Formatted
            },
        });
        if self.has_suppression
            && body_mode == ContentMode::Formatted
            && matches!(
                self.ast.arrow_function_body_data(boundary.body),
                ArrowFunctionBodyData::Expr(_)
            )
        {
            body_mode = self.content_mode(&boundary.comments[boundary.before_count..]);
        }
        Ok(SourceArrow::Formatted(FormattedArrowHead {
            arrow,
            opening,
            parameters,
            generics,
            body_mode,
            result,
            parameter_start: boundary.parameter_span.start,
            signature_end: boundary.signature_end,
            body: boundary.body,
            body_span: boundary.body_span,
            operator: boundary.operator,
            comments: boundary.comments,
            before_count: boundary.before_count,
        }))
    }

    /// The enclosing signature may protect the whole arrow or just its result.
    pub(in crate::formatter) fn concise_arrow_body_mode(
        &self,
        arrow: ArrowFunctionExpression,
    ) -> Option<ContentMode> {
        match self.source_arrow(arrow).ok()? {
            SourceArrow::Verbatim(_) => Some(ContentMode::Verbatim),
            SourceArrow::Formatted(head) => Some(head.body_mode),
        }
    }

    pub(super) fn prepare_arrow_body(&self, body: ArrowFunctionBody) -> PreparedArrowBody {
        match self.ast.arrow_function_body_data(body) {
            ArrowFunctionBodyData::FunctionBody(body) => PreparedArrowBody::FunctionBody(body),
            ArrowFunctionBodyData::Expr(expression) => PreparedArrowBody::Expression {
                expression,
                content: self.expression_content(expression),
            },
        }
    }

    fn source_formatted_arrow(
        &self,
        head: FormattedArrowHead<'ast>,
        prepared_body: Option<PreparedArrowBody>,
    ) -> Result<FormattedSourceArrow<'ast>, FormatError> {
        let FormattedArrowHead {
            arrow,
            opening,
            mut parameters,
            mut generics,
            body_mode,
            result,
            parameter_start,
            signature_end,
            body,
            body_span,
            operator,
            comments,
            before_count,
        } = head;
        let result = if let Some(input) = result {
            let target = if parameters.has_parameters() {
                SignatureReturnEolTarget::Parameter
            } else if let Some(generic) = &mut generics {
                SignatureReturnEolTarget::Header(&mut generic.mode)
            } else {
                SignatureReturnEolTarget::Annotation
            };
            let source_return = (input.mode == ContentMode::Verbatim).then_some(input.annotation);
            let result = self.prepare_signature_return(
                parameters.span(self.ast).end,
                target,
                input.annotation,
                source_return,
                SignatureReturnDelimiter::Colon,
            );
            if result.preceding_mode == ContentMode::Verbatim {
                parameters.suppress_last(self.ast)?;
            }
            Some(result)
        } else {
            None
        };
        let (before, leading) = comments.split_at(before_count);
        let mut body = prepared_body.unwrap_or_else(|| self.prepare_arrow_body(body));
        let (mode, first_statement, trailing_constraint) = match &body {
            PreparedArrowBody::FunctionBody(body) if self.has_suppression => {
                let modes = self.signature_body_modes(
                    *body,
                    leading,
                    body_span.start,
                    operator + 2,
                    SignatureBoundaryRole::Arrow {
                        has_parameters: parameters.has_parameters(),
                    },
                );
                let mode = if body_mode == ContentMode::Verbatim {
                    body_mode
                } else {
                    modes.body
                };
                (
                    self.function_body_content_mode(*body, mode),
                    modes.first_statement,
                    modes.constraint,
                )
            }
            _ => (body_mode, None, LineConstraint::Unconstrained),
        };
        let block_head = leading
            .first()
            .filter(|comment| {
                mode == ContentMode::Formatted
                    && first_statement.is_none()
                    && comment.kind == CommentKind::Block
            })
            .and_then(|comment| {
                let concise_start = match &body {
                    PreparedArrowBody::Expression { content, .. } => {
                        Some(content.expression.span(self.ast).start)
                    }
                    PreparedArrowBody::FunctionBody(_) => None,
                };
                if self.layout_position_starts_line(comment.span.start) {
                    // The leading break belongs to the arrow. The comment's
                    // gap to the value remains inline when a pair is released.
                    let following = if concise_start
                        .zip(leading.last())
                        .is_some_and(|(start, last)| self.line_breaks(last.span.end, start) == 0)
                    {
                        LineConstraint::SameLine
                    } else {
                        LineConstraint::NewLine(1)
                    };
                    Some(ArrowBlockHead::OwnLine { following })
                } else {
                    concise_start.map(|_| ArrowBlockHead::Inline)
                }
            })
            .filter(|_| {
                leading
                    .iter()
                    .all(|&comment| self.comment_roles(comment).is_empty())
            });
        let own_line_block_head = matches!(block_head, Some(ArrowBlockHead::OwnLine { .. }));
        let (leading, body_leading) = if let PreparedArrowBody::FunctionBody(function_body) = body
            && parameters.has_parameters()
            && mode == ContentMode::Formatted
            && first_statement.is_none()
            && !own_line_block_head
            && !leading.is_empty()
            && matches!(
                self.comment_binding(leading, Span::new(operator + 2, body_span.start), None),
                CommentBinding::Unbound
            ) {
            self.prepare_function_body_leading(
                leading,
                function_body,
                FunctionBodyAttachment::Arrow,
            )
        } else {
            (leading, StatementBodyLeading::empty())
        };
        let trailing_constraint = if mode == ContentMode::Verbatim
            && matches!(body, PreparedArrowBody::FunctionBody(_))
            && leading
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Line)
        {
            self.line_constraint_after_comments(leading, operator + 2, body_span.start)
        } else {
            trailing_constraint
        };
        let retained_sequence_head = if mode == ContentMode::Formatted
            && let PreparedArrowBody::Expression {
                expression,
                content,
            } = &mut body
            && let ExprData::SequenceExpression(sequence) = content.data
            && let Some(removed) = content.parentheses
            && (removed.head.has_comments
                || self.prepare_enclosed_sequence_head(sequence).is_some())
        {
            // The sequence's required body pair still owns its first member's head.
            *content = ExpressionContent {
                expression: *expression,
                data: self.ast.expr_data(*expression),
                parentheses: None,
            };
            true
        } else {
            false
        };
        let (head_end, hugs_shape, leading_layout) = match &body {
            PreparedArrowBody::Expression { content, .. } => (
                content.expression.span(self.ast).start,
                retained_sequence_head || self.arrow_body_hugs_shape(content.data),
                CommentRunLayout::GroupedLeading(body_span.start),
            ),
            PreparedArrowBody::FunctionBody(_) => (
                body_span.start,
                true,
                CommentRunLayout::FlatLeading(body_span.start),
            ),
        };
        let head_comments = match body {
            PreparedArrowBody::FunctionBody(_) => leading,
            PreparedArrowBody::Expression { .. } => {
                self.source_comments_in_range(Span::new(operator + 2, head_end))
            }
        };
        let released_opening = match &body {
            PreparedArrowBody::Expression { content, .. } if mode == ContentMode::Formatted => {
                content
                    .parentheses
                    .map(|removed| removed.source.outer.start)
            }
            _ => None,
        };
        let body_starts_line = own_line_block_head
            || head_comments.iter().enumerate().any(|(index, comment)| {
                let next_start = head_comments
                    .get(index + 1)
                    .map_or(head_end, |next| next.span.start);
                // A break inside a removed pair belongs to the body, beyond its exterior head.
                let next_start = released_opening
                    .filter(|&opening| comment.span.end <= opening)
                    .map_or(next_start, |opening| next_start.min(opening));
                comment.kind == CommentKind::Line
                    || (matches!(leading_layout, CommentRunLayout::GroupedLeading(_))
                        && self.layout_position_starts_line(comment.span.start)
                        && self.line_breaks(comment.span.end, next_start) != 0)
            });
        let jsx_comments = if mode == ContentMode::Formatted {
            self.prepare_arrow_jsx_comments(&body, head_comments, operator, body_span.end)
        } else {
            None
        };
        let enclosed_sequence_head = mode == ContentMode::Formatted
            && matches!(&body, PreparedArrowBody::Expression { content, .. }
            if matches!(content.data, ExprData::SequenceExpression(_))
                && matches!(
                    self.enclosed_expression_head_binding(content, head_comments),
                    Some(CommentBinding::Unbound)
                ));
        let body_starts_line =
            body_starts_line && jsx_comments.is_none() && !enclosed_sequence_head;
        let hug_body = hugs_shape && !body_starts_line;
        let flat_conditional_pair = !body_starts_line
            && mode == ContentMode::Formatted
            && matches!(&body, PreparedArrowBody::Expression { content, .. }
                if self.arrow_conditional_needs_flat_pair(content.data));
        let parameter_lint_owner = match &body {
            PreparedArrowBody::FunctionBody(_) => self.terminal_parameter_lint_owner(&parameters),
            PreparedArrowBody::Expression { .. } => None,
        };
        let mut body = SourceArrowBody {
            body,
            parameter_lint_owner,
            parent_layout: ArrowLayout::Ordinary,
            body_span,
            operator,
            leading,
            body_leading,
            mode,
            first_statement,
            trailing_constraint,
            leading_layout,
            body_starts_line,
            block_head,
            hug_body,
            flat_conditional_pair,
            jsx_callback: JsxCallbackContext::Ordinary,
            jsx_comments,
        };
        let next = self.arrow_chain_child(&mut body)?;
        let lint_coverage = if self.has_lint_line_directives() {
            let start = arrow.span(self.ast).start;
            let result_start = result.as_ref().map(|_| parameters.span(self.ast).end);
            if matches!(body.body, PreparedArrowBody::FunctionBody(_)) {
                self.signature_lint_coverage(start, result_start, body_span)
            } else if let Some(line_start) = next
                .as_ref()
                .and_then(|child| child.lint_line_start)
                .filter(|&line_start| line_start <= operator)
            {
                SignatureLintCoverage::on_line(start, result_start, line_start)
            } else {
                SignatureLintCoverage::None
            }
        } else {
            SignatureLintCoverage::None
        };
        Ok(FormattedSourceArrow {
            arrow,
            opening,
            next,
            parameters,
            generics,
            parameter_start,
            signature_end,
            lint_coverage,
            result,
            before,
            body,
        })
    }

    fn arrow_body_hugs_shape(&self, data: ExprData) -> bool {
        let (start, template) = match data {
            ExprData::TemplateLiteral(template) => (template.span(self.ast).start, template),
            ExprData::TaggedTemplateExpression(tagged) => {
                (tagged.span(self.ast).start, tagged.quasi(self.ast))
            }
            _ => {
                // A retained template pair has its own opening break.
                return matches!(
                    self.expression_or_jsdoc_cast(data),
                    ExprData::ArrayExpression(_)
                        | ExprData::ObjectExpression(_)
                        | ExprData::SequenceExpression(_)
                        | ExprData::ArrowFunctionExpression(_)
                        | ExprData::JsxElement(_)
                        | ExprData::JsxFragment(_)
                );
            }
        };
        if self.layout_line_starts_line(start) {
            return false;
        }
        self.template_raw_parts(template)
            .any(|raw| raw.contains('\n'))
    }

    fn prepare_arrow_jsx_comments(
        &self,
        body: &PreparedArrowBody,
        leading: &'ast [Comment],
        operator: u32,
        source_end: u32,
    ) -> Option<ArrowJsxComments<'ast>> {
        let PreparedArrowBody::Expression {
            expression,
            content,
        } = body
        else {
            return None;
        };
        if !matches!(
            content.data,
            ExprData::JsxElement(_) | ExprData::JsxFragment(_)
        ) {
            return None;
        }
        let content_span = content.expression.span(self.ast);
        let tail_span = Span::new(content_span.end, source_end);
        let trailing = self.source_comments_in_range(tail_span);
        let encloses_tail = trailing
            .iter()
            .any(|comment| comment.kind == CommentKind::Line);
        if leading.is_empty() && !encloses_tail {
            return None;
        }
        let head_binding =
            self.comment_binding(leading, Span::new(operator + 2, content_span.start), None);
        let diagnostic_head = !matches!(head_binding, CommentBinding::Unbound);
        if diagnostic_head
            && self
                .prepare_diagnostic_jsx_initializer_head(
                    content,
                    leading,
                    ExpressionContext::at(ExpressionPosition::ArrowBody),
                )
                .is_none()
        {
            return None;
        }
        let tail_binding = self.comment_binding(trailing, tail_span, None);
        if !matches!(tail_binding, CommentBinding::Unbound) {
            return None;
        }
        let joined = leading.first().is_some_and(|first| {
            !self.layout_position_starts_line(first.span.start)
                || leading
                    .windows(2)
                    .any(|pair| self.source_comment_gap_is_run(pair[0], pair[1]))
        });
        // The complete source binding is settled before splitting the packet.
        // Only the exterior prefix joins across removed opening delimiters;
        // interior source rows and the arrow pair's final gap keep their owners.
        let joined_blocks = joined
            && leading.iter().all(|&comment| {
                comment.kind == CommentKind::Block && self.comment_roles(comment).is_empty()
            });
        let prefix_len = if joined_blocks {
            let mut envelope = *expression;
            let mut prefix_end = envelope.span(self.ast).start;
            while envelope != content.expression
                && let ExprData::ParenthesizedExpression(pair) = self.ast.expr_data(envelope)
            {
                prefix_end = pair.span(self.ast).start;
                envelope = pair.expression(self.ast);
            }
            // Keep the final comment with its gap even without a source pair.
            leading
                .partition_point(|comment| comment.span.end <= prefix_end)
                .min(leading.len().saturating_sub(1))
        } else {
            0
        };
        let (prefix, leading) = leading.split_at(prefix_len);
        let head_layout = if diagnostic_head {
            CommentRunLayout::RetainedLeading(content_span.start)
        } else if joined_blocks {
            CommentRunLayout::SourceLeading {
                next: content_span.start,
                placement: HeadGapPlacement::Inline,
            }
        } else {
            CommentRunLayout::Leading(content_span.start)
        };
        let tail = if trailing.is_empty() {
            ArrowJsxTail::Empty
        } else {
            let tail = ExpressionTail {
                source_end: content_span.end,
                comments: trailing,
            };
            if encloses_tail {
                ArrowJsxTail::Enclosed(tail)
            } else {
                ArrowJsxTail::Parent(tail)
            }
        };
        Some(ArrowJsxComments {
            prefix,
            head: ResolvedExpressionHead {
                head: NodeHead {
                    comments: leading,
                    content_start: content_span.start,
                    layout: head_layout,
                    gap_end: None,
                },
                binding: head_binding,
            },
            tail,
        })
    }

    pub(super) fn format_arrow(
        &mut self,
        arrow: ArrowFunctionExpression,
        context: ExpressionContext<'ast>,
        frame: ArrowFrame,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let mut source = match self.source_arrow(arrow)? {
            SourceArrow::Verbatim(source) => {
                let layout = match frame {
                    ArrowFrame::Expression => ExpressionLayout::Normal,
                    ArrowFrame::FixedCall(_) => {
                        self.expression_layout(Expr::ArrowFunctionExpression(arrow))
                    }
                };
                layout.write(writer, |writer| {
                    self.format_verbatim_arrow(source, context, writer)
                })?;
                return Ok(ExpressionOutput::copied(
                    None,
                    Some(CopiedRawExpression {
                        owner: Expr::ArrowFunctionExpression(arrow),
                    }),
                ));
            }
            SourceArrow::Formatted(mut head) => {
                if let ArrowFrame::FixedCall(parameters) = frame {
                    head.parameters.set_frame(parameters);
                }
                self.source_formatted_arrow(head, None)?
            }
        };
        if let Some(child) = source.next.take() {
            let chain = self.record_arrow_chain(source, child, context, writer)?;
            chain.write(context.arrow_layout, writer);
            return Ok(chain.output);
        }
        let write = |writer: &mut Writer<'ast>| {
            let body = self.format_arrow_head(source, context, writer)?;
            self.format_arrow_body(body, writer)
        };
        match frame {
            ArrowFrame::Expression => writer.group(false, write),
            // The fixed call owns the single-arrow frame. A chain always
            // owns its signature group and decides how to indent its body.
            ArrowFrame::FixedCall(_) => write(writer),
        }
    }

    fn format_verbatim_arrow(
        &mut self,
        source: VerbatimArrow,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        source.opening.write_guard(context.expression_start, writer);
        self.format_verbatim_with_comments(
            source.span,
            self.source_comments_in_range(source.span),
            writer,
        )
    }

    fn arrow_chain_child(
        &self,
        body: &mut SourceArrowBody<'ast>,
    ) -> Result<Option<ArrowChainChild<'ast>>, FormatError> {
        let PreparedArrowBody::Expression {
            expression,
            content,
        } = &body.body
        else {
            return Ok(None);
        };
        let ExprData::ArrowFunctionExpression(arrow) = content.data else {
            return Ok(None);
        };
        let start = arrow.span(self.ast).start;
        let leading = self.source_comments_in_range(Span::new(body.operator + 2, start));
        if body.mode != ContentMode::Formatted
            || !self
                .comment_binding(leading, Span::new(body.operator + 2, start), None)
                .allows_relocation(None)
        {
            return Ok(None);
        }
        if self.expression_layout(*expression) == ExpressionLayout::Flat
            || self.expression_layout(content.expression) == ExpressionLayout::Flat
        {
            return Ok(None);
        }
        let parentheses = content.parentheses.map(|removed| removed.source);
        if self.retain_curried_body_tail_pair(body) {
            return Ok(None);
        }
        let head = match self.source_arrow(arrow)? {
            SourceArrow::Verbatim(_) => {
                body.mode = ContentMode::Verbatim;
                return Ok(None);
            }
            SourceArrow::Formatted(head) => head,
        };
        Ok(Some(ArrowChainChild {
            head,
            leading,
            start,
            parentheses,
            lint_line_start: self
                .has_lint_line_directives()
                .then(|| self.trailing_lint_line_start(arrow.span(self.ast)))
                .flatten(),
        }))
    }

    fn arrow_chain_breaks(&self, source: &FormattedSourceArrow<'ast>) -> bool {
        if source.generics.is_some()
            || source.result.is_some() && source.parameters.has_parameters()
        {
            return true;
        }
        let ast = self.ast;
        let params = source.arrow.params(ast);
        params.rest(ast).is_some()
            || params.items(ast).iter().any(|id| {
                let parameter = ast.get_node_in_sub_range(id);
                match ast.formal_parameter_item_data(parameter) {
                    FormalParameterItemData::FormalParameter(parameter) => {
                        parameter.initializer(ast).is_some()
                            || !matches!(
                                ast.formal_parameter_pattern_data(parameter.pattern(ast)),
                                FormalParameterPatternData::BindingIdentifier(_)
                            )
                    }
                    FormalParameterItemData::TsParameterProperty(_) => true,
                }
            })
    }

    pub(super) fn record_arrow(
        &mut self,
        source: SourceArrow<'ast>,
        prepared_body: Option<PreparedArrowBody>,
        body_group: ArrowBodyGroup,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<RecordedArrow<'ast>, FormatError> {
        let mut source = match source {
            SourceArrow::Verbatim(source) => {
                let (value, ()) = writer.record_with_value(|writer| {
                    self.format_verbatim_arrow(source, context, writer)
                })?;
                return Ok(RecordedArrow::Verbatim(value));
            }
            SourceArrow::Formatted(head) => self.source_formatted_arrow(head, prepared_body)?,
        };
        let Some(first_child) = source.next.take() else {
            let independent_signature = !source.parameters.has_parameters()
                && source.generics.is_none()
                && source.result.is_none();
            let (signature, source_body) = writer
                .record_with_value(|writer| self.format_arrow_head(source, context, writer))?;
            let body_layout = source_body.layout();
            let (body, output) = writer.record_group_with_value(|writer| {
                self.format_arrow_body_content(source_body, body_group, writer, |_, _, output| {
                    Ok(output)
                })
            })?;
            let (normal, ()) = writer.record_with_value(|writer| {
                writer.group(false, |writer| {
                    writer.write_fragment(signature);
                    writer.write_fragment(if body_layout == ArrowBodyLayout::Hug {
                        body.contents()
                    } else {
                        body.grouped()
                    });
                });
                Ok::<_, FormatError>(())
            })?;
            return Ok(RecordedArrow::Formatted(FormattedRecordedArrow {
                signature,
                independent_signature,
                body,
                body_layout,
                normal,
                output,
            }));
        };
        let chain = self.record_arrow_chain(source, first_child, context, writer)?;
        let (signature, ()) = writer.record_with_value(|writer| {
            for link in std::iter::once(&chain.first).chain(&chain.rest) {
                writer.write_fragment(link.signature);
                if let Some(following) = link.following {
                    writer.write_fragment(following);
                }
            }
            writer.text("=>");
            Ok::<_, FormatError>(())
        })?;
        let (normal, ()) = writer.record_with_value(|writer| {
            chain.write(context.arrow_layout, writer);
            Ok::<_, FormatError>(())
        })?;
        Ok(RecordedArrow::Formatted(FormattedRecordedArrow {
            signature,
            independent_signature: false,
            body: chain.body,
            body_layout: chain.body_layout,
            normal,
            output: chain.output,
        }))
    }

    fn record_arrow_chain(
        &mut self,
        mut source: FormattedSourceArrow<'ast>,
        first_child: ArrowChainChild<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<RecordedArrowChain<'ast>, FormatError> {
        let mut should_break = self.arrow_chain_breaks(&source);
        let (signature, source_body) = writer
            .record_with_value(|writer| self.format_arrow_signature(source, context, writer))?;
        let (following, ()) = writer.record_with_value(|writer| {
            self.format_arrow_link(source_body, &first_child, writer)
        })?;
        let first = ArrowLink {
            signature,
            following: Some(following),
            trailing: first_child
                .parentheses
                .map(|boundary| self.prepare_arrow_link_tail(boundary)),
        };
        source = self.source_formatted_arrow(first_child.head, None)?;
        let mut links = Vec::new();
        let (body, tail, body_layout) = loop {
            should_break |= self.arrow_chain_breaks(&source);
            let next = source.next.take();
            let (signature, mut source_body) = writer.record_with_value(|writer| {
                self.format_arrow_signature(
                    source,
                    ExpressionContext::at(ExpressionPosition::ArrowBody),
                    writer,
                )
            })?;
            if let Some(child) = next {
                let (following, ()) = writer.record_with_value(|writer| {
                    self.format_arrow_link(source_body, &child, writer)
                })?;
                links.push(ArrowLink {
                    signature,
                    following: Some(following),
                    trailing: child
                        .parentheses
                        .map(|boundary| self.prepare_arrow_link_tail(boundary)),
                });
                source = self.source_formatted_arrow(child.head, None)?;
            } else {
                source_body.flat_conditional_pair &= !should_break;
                let body_layout = source_body.layout();
                links.push(ArrowLink {
                    signature,
                    following: None,
                    trailing: None,
                });
                let body_binding = match &source_body.body {
                    PreparedArrowBody::Expression {
                        expression,
                        content,
                    } => {
                        let binding =
                            self.expression_head_binding(source_body.leading, *expression);
                        content
                            .parentheses
                            .as_ref()
                            .map_or(binding, |removed| binding.combine(removed.head.binding))
                    }
                    PreparedArrowBody::FunctionBody(_) => self.comment_binding(
                        source_body.leading,
                        Span::new(source_body.operator + 2, source_body.body_span.start),
                        None,
                    ),
                };
                let inline_tails = context.arrow_layout != ArrowLayout::Callee
                    && source_body.mode == ContentMode::Formatted
                    && matches!(body_binding, CommentBinding::Unbound)
                    && !matches!(
                        &source_body.body,
                        PreparedArrowBody::Expression { content, .. }
                            if matches!(content.data, ExprData::ParenthesizedExpression(_))
                    )
                    && links.iter().chain(std::iter::once(&first)).all(|link| {
                        link.trailing
                            .as_ref()
                            .is_none_or(|tail| tail.owner == ArrowLinkTailOwner::Body)
                    });
                source_body.parent_layout = context.arrow_layout;
                self.retain_curried_body_tail_pair(&mut source_body);
                let (body, tail) = writer.record_group_with_value(|writer| {
                    self.format_arrow_body_content(
                        source_body,
                        ArrowBodyGroup::Independent,
                        writer,
                        |formatter, writer, mut output| {
                            // The enclosing operation owns any released body tail
                            // together with the suffixes of removed link pairs.
                            let inline_tails = inline_tails && output.pending.is_none();
                            for link in links.iter().rev().chain(std::iter::once(&first)) {
                                if let Some(trailing) = &link.trailing {
                                    if inline_tails {
                                        let pending =
                                            formatter.comments.claim_between(trailing.span)?;
                                        formatter.format_comment_run(
                                            pending,
                                            CommentRunLayout::SourceAfter(trailing.span.start),
                                            writer,
                                        )?;
                                    } else {
                                        output.pending = formatter.capture_expression_tail(
                                            trailing.span,
                                            output.pending,
                                        )?;
                                    }
                                }
                            }
                            Ok(output)
                        },
                    )
                })?;
                break (body, tail, body_layout);
            }
        };
        Ok(RecordedArrowChain {
            first,
            rest: links,
            body,
            output: tail,
            should_break,
            body_layout,
        })
    }

    fn retain_curried_body_tail_pair(&self, source: &mut SourceArrowBody<'ast>) -> bool {
        if source.mode != ContentMode::Formatted || source.jsx_comments.is_some() {
            return false;
        }
        let PreparedArrowBody::Expression {
            expression,
            content,
        } = &mut source.body
        else {
            return false;
        };
        let Some(tail) = content.parentheses.and_then(|removed| removed.tail) else {
            return false;
        };
        if !matches!(content.data, ExprData::ArrowFunctionExpression(_)) && !tail.owns_line(self) {
            return false;
        }
        // Keep the body's trailing comment before the enclosing operation's separator.
        *content = ExpressionContent {
            expression: *expression,
            data: self.ast.expr_data(*expression),
            parentheses: None,
        };
        source.flat_conditional_pair = false;
        true
    }

    fn prepare_arrow_link_tail(&self, boundary: SourceParentheses) -> ArrowLinkTail {
        let span = Span::new(boundary.inner.end, boundary.outer.end);
        let comments = self.source_comments_in_range(span);
        let inline = !self.diagnostic_range_is_sensitive(span)
            && comments.iter().all(|&comment| {
                comment.kind == CommentKind::Block
                    && !self.layout_position_starts_line(comment.span.start)
                    && self.comment_roles(comment).is_empty()
            });
        ArrowLinkTail {
            span,
            owner: if inline {
                ArrowLinkTailOwner::Body
            } else {
                ArrowLinkTailOwner::ParentOperation
            },
        }
    }

    fn format_arrow_link(
        &mut self,
        source: SourceArrowBody<'ast>,
        child: &ArrowChainChild<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        writer.text("=>");
        if child.lint_line_start.is_some() {
            let pending = self.comments.claim_pending(child.leading)?;
            self.format_comment_run(
                pending,
                CommentRunLayout::SourceAfter(source.operator + 2),
                writer,
            )?;
            let last = child
                .leading
                .last()
                .map_or(source.operator + 2, |comment| comment.span.end);
            self.source_line_constraint(last, child.start).write(
                writer,
                FlatSeparator::Space,
                Writer::space,
            );
            return Ok(());
        }
        let first = child
            .leading
            .first()
            .map_or(child.start, |comment| comment.span.start);
        self.line_constraint(source.operator + 2, first).write(
            writer,
            FlatSeparator::Space,
            |writer| {
                if source.body_starts_line {
                    writer.hard_line();
                } else {
                    writer.line();
                }
            },
        );
        let pending = self.comments.claim_pending(child.leading)?;
        self.format_comment_run(
            pending,
            CommentRunLayout::GroupedLeading(child.start),
            writer,
        )
    }

    pub(super) fn format_arrow_head(
        &mut self,
        source: FormattedSourceArrow<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<SourceArrowBody<'ast>, FormatError> {
        let body = self.format_arrow_signature(source, context, writer)?;
        writer.text("=>");
        Ok(body)
    }

    fn format_arrow_signature(
        &mut self,
        source: FormattedSourceArrow<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<SourceArrowBody<'ast>, FormatError> {
        let arrow = source.arrow;
        let before = source.before;
        let signature_end = source.signature_end;
        source.opening.write_guard(context.expression_start, writer);
        let mut body = if let SignatureLintCoverage::Whole(start) = source.lint_coverage {
            self.format_covered_signature(
                Span::new(start, signature_end),
                writer,
                |formatter, writer| formatter.format_arrow_signature_contents(source, writer),
            )?
        } else {
            self.format_arrow_signature_contents(source, writer)?
        };
        let pending = self.comments.claim_pending(before)?;
        self.format_comment_run(
            pending,
            CommentRunLayout::SourceAfter(signature_end),
            writer,
        )?;
        let before_end = before
            .last()
            .map_or(signature_end, |comment| comment.span.end);
        self.line_constraint(before_end, body.operator).write(
            writer,
            FlatSeparator::Space,
            Writer::space,
        );
        body.parent_layout = context.arrow_layout;
        body.jsx_callback = context.jsx_callback.body(arrow);
        Ok(body)
    }

    fn format_arrow_signature_contents(
        &mut self,
        source: FormattedSourceArrow<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<SourceArrowBody<'ast>, FormatError> {
        let FormattedSourceArrow {
            arrow,
            opening,
            parameters,
            generics,
            parameter_start,
            signature_end,
            lint_coverage,
            result,
            body,
            ..
        } = source;
        if opening == ArrowOpening::Async {
            writer.text("async");
            if generics.is_none() {
                self.format_source_token_gap(
                    arrow.span(self.ast).start + 5,
                    parameter_start,
                    true,
                    writer,
                )?;
            }
        }
        let source_generic_gap = generics.as_ref().is_some_and(|generic| {
            matches!(generic.prefix, TypeGap::Source(_))
                || matches!(generic.following, TypeGap::Source(_))
        });
        // Preserved signature gaps must not make the parameter list break.
        let return_start = if let SignatureLintCoverage::Return { .. } = lint_coverage {
            Some(parameters.span(self.ast).end)
        } else {
            None
        };
        let parameter_layout = if let SignatureLintCoverage::Return { line_start } = lint_coverage {
            SignatureParameterLayout::CoveredLine(line_start)
        } else if source_generic_gap
            || result
                .as_ref()
                .is_some_and(|result| result.preceding_mode == ContentMode::Verbatim)
        {
            SignatureParameterLayout::Independent
        } else {
            SignatureParameterLayout::Shared
        };
        writer.group(false, |writer| {
            if let Some(generic) = generics {
                let prefix_separator = if opening == ArrowOpening::Async {
                    FlatSeparator::Space
                } else {
                    FlatSeparator::Empty
                };
                self.format_type_gap(generic.prefix, prefix_separator, writer)?;
                let tail = if generic.requires_comma {
                    TrailingCommaPolicy::Required
                } else if self.options.trailing_commas == TrailingCommas::None {
                    TrailingCommaPolicy::Forbidden
                } else {
                    TrailingCommaPolicy::IfBreak(ConditionTarget::Current)
                };
                let mut write_generics = |writer: &mut Writer<'ast>| {
                    self.format_type_parameters_with_tail(
                        generic.node,
                        TypeParameterContext::Callable,
                        generic.mode,
                        tail,
                        writer,
                    )
                };
                if parameters.frame() == ParameterFrame::Fixed {
                    writer.flat(write_generics)?;
                } else {
                    write_generics(writer)?;
                }
                self.format_type_gap(generic.following, FlatSeparator::Empty, writer)?;
            }
            self.format_source_parameters_with_layout(parameters, None, parameter_layout, writer)?;
            if let Some(result) = result {
                let write_result = |formatter: &mut Self, writer: &mut Writer<'ast>| {
                    let tail = formatter.format_arrow_return(result, writer)?;
                    formatter.format_expression_tail(tail, writer)
                };
                if let Some(start) = return_start {
                    self.format_covered_signature(
                        Span::new(start, signature_end),
                        writer,
                        write_result,
                    )?;
                } else {
                    write_result(self, writer)?;
                }
            }
            Ok::<_, FormatError>(())
        })?;
        Ok(body)
    }

    fn arrow_conditional_needs_flat_pair(&self, data: ExprData) -> bool {
        let ExprData::ConditionalExpression(conditional) = data else {
            return false;
        };
        let ast = self.ast;
        let mut head = conditional.test(ast);
        loop {
            head = match ast.expr_data(head) {
                ExprData::ObjectExpression(_) => return false,
                ExprData::ParenthesizedExpression(node) => node.expression(ast),
                ExprData::BinaryExpression(node) => node.left(ast),
                ExprData::LogicalExpression(node) => node.left(ast),
                ExprData::AssignmentExpression(node) => {
                    let AssignmentTargetData::SimpleAssignmentTarget(target) =
                        ast.assignment_target_data(node.left(ast))
                    else {
                        return true;
                    };
                    super::targets::SimpleTarget::new(ast, target).expression()
                }
                ExprData::MemberExpression(node) => node.object(ast),
                ExprData::CallExpression(node) => node.callee(ast),
                ExprData::TaggedTemplateExpression(node) => node.tag(ast),
                ExprData::ConditionalExpression(node) => node.test(ast),
                ExprData::UpdateExpression(node) if !node.prefix(ast) => {
                    super::targets::SimpleTarget::new(ast, node.argument(ast)).expression()
                }
                ExprData::SequenceExpression(node) => {
                    let Some(first) = node.expressions(ast).iter().next() else {
                        return true;
                    };
                    ast.get_node_in_sub_range(first)
                }
                ExprData::ChainExpression(node) => node.expression(ast),
                ExprData::TsNonNullExpression(node) => node.expression(ast),
                ExprData::TsAsExpression(node) => node.expression(ast),
                ExprData::TsSatisfiesExpression(node) => node.expression(ast),
                _ => return true,
            };
        }
    }

    pub(super) fn format_arrow_body(
        &mut self,
        source: SourceArrowBody<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let hug_body = source.hug_body;
        let write = |writer: &mut Writer<'ast>| {
            self.format_arrow_body_content(
                source,
                ArrowBodyGroup::Independent,
                writer,
                |_, _, output| Ok(output),
            )
        };
        if hug_body {
            write(writer)
        } else {
            writer.group(false, write)
        }
    }

    fn format_arrow_jsx_comments(
        &mut self,
        content: ExpressionContent,
        comments: ArrowJsxComments<'ast>,
        context: ExpressionContext<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let ArrowJsxComments {
            prefix,
            head: ResolvedExpressionHead { head, binding },
            tail,
        } = comments;
        let closing_line = matches!(&tail, ArrowJsxTail::Enclosed(tail)
            if tail.comments.last().is_some_and(|comment| comment.kind == CommentKind::Line));
        let pending_tail = |mut tail: ExpressionTail<'ast>| {
            let pending = self.comments.pending_suffix(tail.comments);
            let claimed = &tail.comments[..tail.comments.len() - pending.len()];
            if let Some(last) = claimed.last() {
                tail.source_end = last.span.end;
            }
            tail.comments = pending;
            (!pending.is_empty()).then_some(tail)
        };
        let (enclosed, pending) = match tail {
            ArrowJsxTail::Empty => (None, None),
            ArrowJsxTail::Enclosed(tail) => (pending_tail(tail), None),
            ArrowJsxTail::Parent(tail) => (None, pending_tail(tail)),
        };
        let prefix = self.comments.pending_suffix(prefix);
        let head = NodeHead {
            comments: self.comments.pending_suffix(head.comments),
            ..head
        };
        self.comments.claim(prefix)?;
        self.comments.claim(head.comments)?;
        writer.group(
            matches!(context.jsx_callback, JsxCallbackContext::Body),
            |writer| {
                writer.if_break("(");
                writer.indent(|writer| {
                    writer.soft_line();
                    let expression = content.expression;
                    let content = ExpressionContent {
                        parentheses: None,
                        ..content
                    };
                    self.format_comment_run(
                        prefix,
                        CommentRunLayout::Leading(
                            head.comments
                                .first()
                                .map_or(head.content_start, |comment| comment.span.start),
                        ),
                        writer,
                    )?;
                    let pending = self.format_prepared_expression_with_resolved_head(
                        expression,
                        content,
                        ResolvedExpressionHead { head, binding },
                        context.inside_parentheses(),
                        writer,
                    )?;
                    self.format_expression_tail(pending, writer)?;
                    self.format_expression_tail(enclosed, writer)
                })?;
                if closing_line {
                    writer.hard_line();
                } else {
                    writer.soft_line();
                }
                writer.if_break(")");
                Ok(pending)
            },
        )
    }

    fn format_arrow_body_content(
        &mut self,
        source: SourceArrowBody<'ast>,
        body_group: ArrowBodyGroup,
        writer: &mut Writer<'ast>,
        finish: impl FnOnce(
            &mut Self,
            &mut Writer<'ast>,
            ExpressionOutput<'ast>,
        ) -> Result<ExpressionOutput<'ast>, FormatError>,
    ) -> Result<ExpressionOutput<'ast>, FormatError> {
        let SourceArrowBody {
            body,
            parameter_lint_owner,
            parent_layout,
            body_span,
            operator,
            leading,
            body_leading,
            mode,
            first_statement,
            trailing_constraint,
            leading_layout,
            body_starts_line,
            block_head,
            hug_body,
            flat_conditional_pair,
            jsx_callback,
            jsx_comments,
        } = source;
        let first = leading
            .first()
            .map_or(body_span.start, |comment| comment.span.start);
        let needs_gap = !matches!(body, PreparedArrowBody::FunctionBody(_))
            || mode != ContentMode::Verbatim && first_statement.is_none();
        let leading_constraint =
            needs_gap.then(|| match self.line_constraint(operator + 2, first) {
                LineConstraint::Unconstrained => {
                    block_head.map_or(LineConstraint::Unconstrained, ArrowBlockHead::before)
                }
                constraint => constraint,
            });
        let embedded_body = if self.embedded_templates.is_some()
            && mode == ContentMode::Formatted
            && let PreparedArrowBody::Expression { expression, .. } = &body
            && let Some(template) = self.embedded_operand(*expression, None)
            && (leading.is_empty() || block_head.is_some())
            && (!body_starts_line
                || matches!(
                    block_head,
                    Some(ArrowBlockHead::OwnLine {
                        following: LineConstraint::SameLine
                    })
                ))
            && self.line_constraint(operator + 2, first) == LineConstraint::Unconstrained
        {
            Some(template)
        } else {
            None
        };
        let write_exterior_head =
            |formatter: &mut Self, writer: &mut Writer<'ast>| -> Result<_, FormatError> {
                let leading = formatter.comments.pending_suffix(leading);
                formatter.comments.claim(leading)?;
                if let Some(ArrowBlockHead::OwnLine { following }) = block_head {
                    // The exterior packet keeps its line even if the expression's
                    // opener disappears or the body has its own leading comments.
                    if !leading.is_empty() {
                        formatter.format_comment_run(leading, CommentRunLayout::Source, writer)?;
                        following.write(writer, FlatSeparator::Space, Writer::space);
                    }
                    return Ok(&[][..]);
                }
                Ok(leading)
            };
        let write_body = |formatter: &mut Self, writer: &mut Writer<'ast>| match body {
            PreparedArrowBody::Expression {
                expression,
                content,
            } => {
                let context = ExpressionContext::at(ExpressionPosition::ArrowBody)
                    .with_source_tail_owner(SourceTailOwner::Enclosure)
                    .with_content_mode(mode)
                    .with_jsx_callback(jsx_callback)
                    .with_tail_owner(TailOwner::ParentOperation);
                if let Some(comments) = jsx_comments {
                    return formatter
                        .format_arrow_jsx_comments(content, comments, context, writer)
                        .map(ExpressionOutput::closed);
                }
                let leading = write_exterior_head(formatter, writer)?;
                formatter.format_prepared_expression_with_leading_comments_and_raw_end(
                    expression,
                    content,
                    NodeHead {
                        comments: leading,
                        content_start: body_span.start,
                        layout: leading_layout,
                        gap_end: None,
                    },
                    context,
                    writer,
                )
            }
            PreparedArrowBody::FunctionBody(body) => {
                let leading = write_exterior_head(formatter, writer)?;
                if mode == ContentMode::Verbatim || first_statement.is_some() {
                    formatter.format_comment_run(
                        leading,
                        CommentRunLayout::SourceAfter(operator + 2),
                        writer,
                    )?;
                    trailing_constraint.write(writer, FlatSeparator::Space, Writer::space);
                } else {
                    formatter.format_comment_run(leading, leading_layout, writer)?;
                }
                formatter.format_function_body(
                    body,
                    mode,
                    first_statement,
                    body_leading,
                    FunctionBodyLayout::after_parameters(parameter_lint_owner),
                    writer,
                )?;
                Ok(ExpressionOutput::closed(None))
            }
        };
        let close_jsx = parent_layout == ArrowLayout::JsxExpression && !hug_body;
        let tail = if flat_conditional_pair {
            writer.space();
            let write_pair = |formatter: &mut Self, writer: &mut Writer<'ast>| {
                writer.if_flat("(");
                let tail = writer.indent(|writer| {
                    if let Some(constraint) = leading_constraint {
                        constraint.write_breakable(writer, FlatSeparator::Empty);
                    }
                    write_body(formatter, writer)
                })?;
                writer.if_flat(")");
                Ok::<_, FormatError>(tail)
            };
            if close_jsx {
                // Fit the conditional and the container's closing brace together.
                return writer.group(false, |writer| {
                    let output = write_pair(self, writer)?;
                    let output = finish(self, writer, output)?;
                    writer.soft_line();
                    Ok(output)
                });
            }
            if matches!(body_group, ArrowBodyGroup::TerminalArgument)
                && leading_constraint == Some(LineConstraint::Unconstrained)
            {
                // The selected callback's body and the call's closing lines
                // use the same group. The conditional still owns its branches.
                write_pair(self, writer)
            } else {
                writer.group(false, |writer| write_pair(self, writer))
            }
        } else {
            let gap = |writer: &mut Writer<'ast>| {
                if let Some(constraint) = leading_constraint {
                    constraint.write(writer, FlatSeparator::Space, |writer| {
                        if body_starts_line {
                            writer.hard_line();
                        } else if hug_body {
                            writer.space();
                        } else {
                            writer.line();
                        }
                    });
                }
            };
            if let Some(template) = embedded_body {
                self.template_records().start_parent();
                let (operand, tail) = writer.record_with_value(|w| write_body(self, w))?;
                let ordinary = |w: &mut Writer<'ast>| {
                    gap(w);
                    w.write_fragment(operand);
                };
                let fallback = crate::document::record(writer, |w| {
                    if hug_body {
                        ordinary(w);
                    } else {
                        w.indent(ordinary);
                    }
                });
                self.template_records()
                    .write_parent(template, fallback, writer, |w, _| {
                        let hugged = crate::document::record(w, |w| {
                            w.space();
                            w.write_fragment(operand);
                        });
                        let separate = crate::document::record(w, |w| {
                            w.indent(|w| {
                                w.line();
                                w.write_fragment(operand);
                            })
                        });
                        Some((hugged, Some(separate)))
                    });
                Ok(tail)
            } else {
                let write = |w: &mut Writer<'ast>| {
                    gap(w);
                    write_body(self, w)
                };
                if hug_body {
                    write(writer)
                } else {
                    writer.indent(write)
                }
            }
        }?;
        let output = finish(self, writer, tail)?;
        if close_jsx {
            writer.soft_line();
        }
        Ok(output)
    }
}

impl<'a> RecordedArrowChain<'a> {
    fn write(&self, layout: ArrowLayout, writer: &mut Writer<'a>) {
        let Self {
            first,
            rest,
            body,
            should_break,
            body_layout,
            ..
        } = self;
        let hug_body = *body_layout == ArrowBodyLayout::Hug;
        writer.group(false, |writer| {
            let callee = layout == ArrowLayout::Callee;
            // A broken callee can keep its signatures flat. The final arrow and
            // body observe the enclosing group independently of the signatures.
            let group = writer.named_group(callee && !hug_body, |writer| {
                let write_remaining = |writer: &mut Writer<'a>| {
                    if let Some(following) = first.following {
                        writer.write_fragment(following);
                    }
                    for link in rest {
                        writer.write_fragment(link.signature);
                        if let Some(following) = link.following {
                            writer.write_fragment(following);
                        }
                    }
                };
                let write_signatures = |writer: &mut Writer<'a>| {
                    writer.group(*should_break, |writer| {
                        writer.write_fragment(first.signature);
                        if layout == ArrowLayout::Argument {
                            writer.indent(write_remaining);
                        } else {
                            write_remaining(writer);
                        }
                    });
                };
                match layout {
                    ArrowLayout::Argument | ArrowLayout::AssignmentContinuation => {
                        write_signatures(writer)
                    }
                    ArrowLayout::Callee | ArrowLayout::Assignment(ArrowHeadGap::Expression) => {
                        writer.indent(|writer| {
                            writer.soft_line();
                            write_signatures(writer);
                        })
                    }
                    ArrowLayout::Ordinary
                    | ArrowLayout::JsxExpression
                    | ArrowLayout::Assignment(ArrowHeadGap::LeadingComments) => {
                        writer.indent(write_signatures)
                    }
                }
            });
            writer.text("=>");
            if layout == ArrowLayout::AssignmentContinuation {
                writer.write_fragment(body.contents());
            } else {
                writer.indent_if_break(group, |writer| writer.write_fragment(body.contents()));
            }
            if callee {
                writer.soft_line_if_break(group);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Expr, ExpressionContext, ExpressionPosition};
    use crate::ArrowParentheses;
    use crate::formatter::expressions::StringStatement;
    use crate::formatter::test_support::{
        assert_output_after_claims, with_first_expression, with_first_statement_in,
    };

    fn check_body_mode(source: &str, mode: super::ContentMode) {
        with_first_expression(source, |f, expr| {
            let super::ExprData::ArrowFunctionExpression(arrow) = f.ast.expr_data(expr) else {
                panic!("expected an arrow");
            };
            let comments = f.ast.comments();
            for claimed in 0..=comments.len() {
                let mut formatter = super::Formatter::new(f.ast, f.options, f.allocator);
                formatter.comments.claim(&comments[..claimed]).unwrap();
                let super::SourceArrow::Formatted(head) = formatter.source_arrow(arrow).unwrap()
                else {
                    panic!("expected a formatted signature");
                };
                assert!(head.body_mode == mode);
                assert!(
                    formatter
                        .source_formatted_arrow(head, None)
                        .unwrap()
                        .body
                        .mode
                        == mode
                );
            }
        });
    }

    #[test]
    fn concise_body_ownership() {
        use super::ContentMode::*;
        check_body_mode(
            "(arg = /* prettier-ignore */ fallback) => typeof read<T>;",
            Formatted,
        );
        check_body_mode("() => /* prettier-ignore */ typeof (read<T>);", Verbatim);
    }

    #[test]
    fn lint_signature_lines() {
        let source = "(node: Node): JSDoc | undefined => { // eslint-disable-line no-restricted-syntax\n  return node;\n};";
        assert_output_after_claims(source, "(node: Node): JSDoc | undefined => {");

        let source = "(values: List) => (node: Node): JSDoc | undefined => { // eslint-disable-line no-restricted-syntax\n  return node;\n};";
        assert_output_after_claims(
            source,
            "(values: List) => (node: Node): JSDoc | undefined => {",
        );

        let source = "(node: Node = () => { /* note */ return source }): JSDoc | undefined => { // eslint-disable-line no-restricted-syntax\n  return node;\n};";
        assert_output_after_claims(source, "return source }): JSDoc | undefined => {");
    }

    fn statement_guard_before_and_after_claim(source: &str) -> (bool, bool) {
        with_first_expression(source, |formatter, expression| {
            formatter.options.arrow_parentheses = ArrowParentheses::AsNeeded;
            let context =
                ExpressionContext::at(ExpressionPosition::Statement(StringStatement::Bare));
            let before = formatter
                .expression_needs_asi_guard(expression, context)
                .unwrap();
            formatter.comments.claim(formatter.ast.comments()).unwrap();
            let after = formatter
                .expression_needs_asi_guard(expression, context)
                .unwrap();
            (before, after)
        })
    }

    fn check_curried_tail(source: &str, retain: bool, parent_owns: bool) {
        with_first_expression(source, |formatter, expression| {
            let ast = formatter.ast;
            let super::ExprData::ArrowFunctionExpression(arrow) = ast.expr_data(expression) else {
                panic!("expected an arrow");
            };
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = super::Formatter::new(ast, formatter.options, formatter.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                let super::SourceArrow::Formatted(head) = f.source_arrow(arrow).unwrap() else {
                    panic!("expected a formatted arrow");
                };
                let mut body = f.source_formatted_arrow(head, None).unwrap().body;
                let super::PreparedArrowBody::Expression { content, .. } = &body.body else {
                    panic!("expected an expression body");
                };
                let pair = content.parentheses.unwrap().source;
                let tail = f.prepare_arrow_link_tail(pair);
                assert_eq!(
                    tail.owner == super::ArrowLinkTailOwner::ParentOperation,
                    parent_owns
                );
                assert_eq!(f.retain_curried_body_tail_pair(&mut body), retain);
            }
        });
    }

    #[test]
    fn curried_body_tails() {
        check_curried_tail("x => (item /* note */ // close\n);", true, true);

        check_curried_tail("x => (item\n/* close */);", true, true);

        check_curried_tail("x => (item /* inline */);", false, false);
    }

    fn assert_pending_comments(f: &mut super::Formatter<'_, '_>, expression: Expr, claimed: usize) {
        let mut writer = super::Writer::new(f.allocator);
        let context = ExpressionContext::at(ExpressionPosition::Nested);
        let tail = f
            .format_expression(expression, context, &mut writer)
            .unwrap();
        f.format_expression_tail(tail, &mut writer).unwrap();
        assert!(f.comments.first().is_none());
        let output = writer.finish().print(f.options.into());
        for (i, comment) in f.ast.comments().iter().enumerate() {
            assert_eq!(
                output.matches(f.source(comment.span)).count(),
                usize::from(i >= claimed)
            );
        }
    }

    fn check_chain_head(source: &str) {
        with_first_expression(source, |formatter, expression| {
            let ast = formatter.ast;
            let super::ExprData::ArrowFunctionExpression(arrow) = ast.expr_data(expression) else {
                panic!("expected an arrow");
            };
            let comments = ast.comments();
            let prepared = |f: &super::Formatter<'_, '_>| {
                let super::SourceArrow::Formatted(head) = f.source_arrow(arrow).unwrap() else {
                    panic!("expected a formatted arrow");
                };
                let source = f.source_formatted_arrow(head, None).unwrap();
                (
                    source.body.body_starts_line,
                    source.next.map(|link| link.leading.len()),
                )
            };
            let expected = prepared(formatter);
            for claimed in 0..=comments.len() {
                let mut f = super::Formatter::new(ast, formatter.options, formatter.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                assert_eq!(prepared(&f), expected);
                assert_pending_comments(&mut f, expression, claimed);
            }
        });
    }

    #[test]
    fn curried_body_heads() {
        check_chain_head("x /* signature */ => // body\ny => y;");

        check_chain_head("x => (// inner\ny => y);");

        check_chain_head("x => /* prettier-ignore */ (y  =>  y);");
    }

    fn check_jsx_comments(source: &str, enclosed: bool) {
        use swc_next_ecma_ast::{ExprData, Lang, StmtData};
        with_first_statement_in(source, Lang::Tsx, |formatter, stmt| {
            let ast = formatter.ast;
            let StmtData::ExpressionStatement(stmt) = ast.stmt_data(stmt) else {
                panic!("expected an expression");
            };
            let expr = stmt.expression(ast);
            let ExprData::ArrowFunctionExpression(arrow) = ast.expr_data(expr) else {
                panic!("expected an arrow");
            };
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = super::Formatter::new(ast, formatter.options, formatter.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                let super::SourceArrow::Formatted(head) = f.source_arrow(arrow).unwrap() else {
                    panic!("expected a formatted arrow");
                };
                let source = f.source_formatted_arrow(head, None).unwrap();
                let packet = source.body.jsx_comments.unwrap();
                assert_eq!(
                    matches!(packet.tail, super::ArrowJsxTail::Enclosed(_)),
                    enclosed
                );
                assert_pending_comments(&mut f, expr, claimed);
            }
        });
    }

    #[test]
    fn jsx_body_comments() {
        check_jsx_comments(
            "x => /* outer */ (/* inner */ <Item /> /* tail */ // close\n);",
            true,
        );

        check_jsx_comments("x => /* outer */ (<>text</> /* tail */);", false);
    }

    #[test]
    fn arrow_statement_heads() {
        assert_eq!(
            statement_guard_before_and_after_claim("(value /* parameter */) => value;"),
            (true, true)
        );

        assert_eq!(
            statement_guard_before_and_after_claim("value /* signature */ => value;"),
            (true, true)
        );

        assert_eq!(
            statement_guard_before_and_after_claim("async (value /* parameter */) => value;"),
            (false, false)
        );
    }
}
