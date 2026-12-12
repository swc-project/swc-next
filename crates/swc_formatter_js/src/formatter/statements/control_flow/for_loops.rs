//! Real for-header owners and the independent punctuation between them.

use swc_next_ecma_ast::{
    AssignmentTargetData, BindingPattern, Comment, CommentKind, Expr, ForInStatement,
    ForOfStatement, ForStatement, ForStatementInitData, ForStatementLeftData, GetSpan, Span, Stmt,
};

use super::{
    ControlledBodyContent, ControlledBodyEnd, ControlledBodyRole, EmptyBlock, Formatter,
    PrintedStatement, StatementPunctuation,
};
use crate::formatter::comments::{
    CommentBinding, CommentGap, CommentRunLayout, ExpressionTail, NodeHead,
    PreparedCommentAdjacency, comments_in_range,
};
use crate::formatter::comments::{PunctuationDestination, PunctuationTail};
use crate::formatter::expressions::targets::SourceTarget;
use crate::formatter::expressions::{
    ExpressionContext, ExpressionPosition, ForInitializerGrammar, IterationSourceKind, TailOwner,
};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::suppression::{
    ContentMode, DelimitedFollowing, DelimitedSourceGap, SuppressionPosition,
};
use crate::formatter::variables::VariableContext;
use crate::{FormatError, document::Writer};

pub(in crate::formatter::statements) enum IterationStatement {
    In(ForInStatement),
    Of(ForOfStatement),
}

struct HeaderNode<'ast> {
    span: Span,
    data: HeaderData<'ast>,
}

/// Only comments and deferred operator suffixes pass from a header item to its separator.
#[derive(Default)]
struct HeaderItemTail<'ast> {
    pending: Option<ExpressionTail<'ast>>,
    punctuation_tail: Option<&'ast PunctuationTail<'ast>>,
}

impl<'ast> HeaderItemTail<'ast> {
    fn comments(pending: Option<ExpressionTail<'ast>>) -> Self {
        Self {
            pending,
            punctuation_tail: None,
        }
    }
}

enum HeaderData<'ast> {
    Expression {
        node: Expr,
        context: ExpressionContext<'ast>,
    },
    SourceExpression {
        node: Expr,
        context: ExpressionContext<'ast>,
        leading: &'ast [Comment],
        following: LineConstraint,
    },
    SourceEnclosure {
        span: Span,
        leading: &'ast [Comment],
    },
    Variable {
        node: swc_next_ecma_ast::VariableDeclaration,
        context: VariableContext,
    },
    Target {
        node: SourceTarget,
        context: ExpressionContext<'ast>,
    },
    Pattern(BindingPattern),
}

#[derive(Clone, Copy)]
struct HeaderToken {
    span: Span,
    text: &'static str,
    space: bool,
    // An omitted slot has no trailing expression owner for a same-line packet.
    ends_node: bool,
    // Absent init/test nodes still own a break before their semicolon.
    empty_slot: Option<FlatSeparator>,
}

struct HeaderSyntax<'ast> {
    comments: &'ast [Comment],
    keyword_end: u32,
    closing: Span,
    tokens: [Option<HeaderToken>; 4],
    classic: bool,
}

#[derive(Clone, Copy)]
enum HeaderRelation {
    First,
    Items(Span),
    Body(Span),
    Empty,
}

#[derive(Clone, Copy)]
enum HeaderHeadLayout {
    Grouped,
    Inline,
}

struct PreparedHeaderToken<'ast, 'header> {
    token: &'header HeaderToken,
    before: &'ast [Comment],
    trailing: &'ast [Comment],
    following: CommentGap,
}

struct HeaderGap<'ast> {
    span: Span,
    comments: &'ast [Comment],
    tokens: std::ops::Range<usize>,
    leading: &'ast [Comment],
    source: bool,
    head_layout: HeaderHeadLayout,
    preceding: ContentMode,
    following: ContentMode,
}

struct IterationGap {
    operator: HeaderToken,
    right: Expr,
}

enum HeaderGapOutput<'ast> {
    Canonical {
        start: u32,
        leading: &'ast [Comment],
        following: CommentGap,
        adjacency: PreparedCommentAdjacency,
        head_layout: CommentRunLayout,
    },
    Source(HeaderSourceGap),
}

struct HeaderSourceGap {
    gap: DelimitedSourceGap,
    start_on_new_line: bool,
    comment_end: bool,
}

impl HeaderSourceGap {
    fn breaks(&self) -> bool {
        self.start_on_new_line
            || self.gap.contains_line
            || matches!(self.gap.following, LineConstraint::NewLine(_))
    }

    fn format<'ast>(
        mut self,
        formatter: &mut Formatter<'ast, '_>,
        writer: &mut Writer<'ast>,
    ) -> Result<LineConstraint, FormatError> {
        if self.start_on_new_line {
            formatter.start_source_gap_on_new_line(&mut self.gap, writer);
        }
        formatter
            .format_prepared_delimited_source_gap(self.gap, writer)
            .map(|gap| gap.following)
    }
}

struct PreparedHeaderItem<'ast, 'header> {
    node: &'header HeaderNode<'ast>,
    before: HeaderGap<'ast>,
    mode: ContentMode,
    punctuation_destination: PunctuationDestination,
}

// Prepared owners stay borrowed while printing consumes only the comment cursor.
struct PreparedHeader<'ast, 'header> {
    items: [Option<PreparedHeaderItem<'ast, 'header>>; 3],
    tokens: [Option<PreparedHeaderToken<'ast, 'header>>; 4],
    trailing: HeaderGap<'ast>,
    final_tail: Option<&'ast [Comment]>,
    iteration: Option<IterationGap>,
    classic_opening: Option<(u32, PreparedHeaderToken<'ast, 'header>)>,
    closing: Span,
    classic: bool,
    empty: bool,
    body_mode: ContentMode,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter::statements) fn format_for_statement(
        &mut self,
        node: ForStatement,
        punctuation: StatementPunctuation,
        source_candidate: crate::formatter::statements::ContinuationBoundary,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        self.with_for_initializer(None, |formatter| {
            formatter.format_classic_for(node, punctuation, source_candidate, writer)
        })
    }

    fn format_classic_for(
        &mut self,
        node: ForStatement,
        punctuation: StatementPunctuation,
        source_candidate: crate::formatter::statements::ContinuationBoundary,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let ast = self.ast;
        let body = node.body(ast);
        let body_start = body.span(ast).start;
        let init = node.init(ast).map(|init| {
            let span = init.span(ast);
            let data = match ast.for_statement_init_data(init) {
                ForStatementInitData::VariableDeclaration(node) => HeaderData::Variable {
                    node,
                    context: VariableContext::ForInitializer,
                },
                ForStatementInitData::Expr(node) => self.prepare_for_initializer_expression(node),
            };
            HeaderNode { span, data }
        });
        let test = node
            .test(ast)
            .map(|node| self.for_expression_node(node, ExpressionPosition::ForTest));
        let update = node
            .update(ast)
            .map(|node| self.for_expression_node(node, ExpressionPosition::ForUpdate));
        let keyword_end = node.span(ast).start + 3;
        if init.is_none() {
            let end = test
                .as_ref()
                .or(update.as_ref())
                .map_or(body_start, |node| node.span.start);
            if self.has_comment_directive_in(Span::new(keyword_end, end)) {
                let statement = super::super::StatementItem::Statement(Stmt::ForStatement(node));
                let content = self.statement_content(statement);
                return self.format_verbatim_statement_with_source_fence(
                    node.span(ast),
                    content.into(),
                    punctuation,
                    Some((statement, source_candidate)),
                    writer,
                );
            }
        }
        let comments = self.source_comments_in_range(Span::new(keyword_end, body_start));
        let token = |span: Span, text: &'static str| {
            self.find_token(span, comments_in_range(comments, span), text)
                .map(|start| HeaderToken {
                    span: Span::new(start, start + 1),
                    text,
                    space: false,
                    ends_node: false,
                    empty_slot: None,
                })
                .ok_or_else(|| self.unsupported("for header boundary", node))
        };
        let mut first = token(
            Span::new(
                init.as_ref().map_or(keyword_end, |node| node.span.end),
                test.as_ref()
                    .or(update.as_ref())
                    .map_or(body_start, |node| node.span.start),
            ),
            ";",
        )?;
        let mut second = token(
            Span::new(
                test.as_ref().map_or(first.span.end, |node| node.span.end),
                update.as_ref().map_or(body_start, |node| node.span.start),
            ),
            ";",
        )?;
        let closing = token(
            Span::new(
                update
                    .as_ref()
                    .map_or(second.span.end, |node| node.span.end),
                body_start,
            ),
            ")",
        )?;
        let opening = token(
            Span::new(
                keyword_end,
                init.as_ref()
                    .map_or(first.span.start, |node| node.span.start),
            ),
            "(",
        )?;
        first.ends_node = init.is_some();
        second.ends_node = test.is_some();
        if init.is_some() || test.is_some() || update.is_some() {
            first.empty_slot = init.is_none().then_some(FlatSeparator::Empty);
            second.empty_slot = test.is_none().then_some(FlatSeparator::Space);
        }
        let syntax = HeaderSyntax {
            comments,
            keyword_end,
            closing: closing.span,
            tokens: [Some(opening), Some(first), Some(second), None],
            classic: true,
        };
        let nodes = [init, test, update];
        let mut header = self.prepare_for_header(&syntax, &nodes, body);
        header.final_tail = self.prepare_classic_final_tail(&header)?;
        self.format_for_with_body(
            &header,
            body,
            node.span(ast),
            punctuation,
            source_candidate,
            writer,
        )
    }

    pub(in crate::formatter::statements) fn format_iteration_statement(
        &mut self,
        statement: IterationStatement,
        punctuation: StatementPunctuation,
        source_candidate: crate::formatter::statements::ContinuationBoundary,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        self.with_for_initializer(None, |formatter| {
            formatter.format_iteration_for(statement, punctuation, source_candidate, writer)
        })
    }

    fn format_iteration_for(
        &mut self,
        statement: IterationStatement,
        punctuation: StatementPunctuation,
        source_candidate: crate::formatter::statements::ContinuationBoundary,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let ast = self.ast;
        let (span, left, right, body, of, awaited) = match statement {
            IterationStatement::In(node) => (
                node.span(ast),
                node.left(ast),
                node.right(ast),
                node.body(ast),
                false,
                false,
            ),
            IterationStatement::Of(node) => (
                node.span(ast),
                node.left(ast),
                node.right(ast),
                node.body(ast),
                true,
                node.r#await(ast),
            ),
        };
        let keyword_end = span.start + 3;
        let body_start = body.span(ast).start;
        let comments = self.source_comments_in_range(Span::new(keyword_end, body_start));
        let left_span = left.span(ast);
        let right_span = right.span(ast);
        let opening_gap = Span::new(keyword_end, left_span.start);
        let opening_comments = comments_in_range(comments, opening_gap);
        let opening_start = self
            .find_token(opening_gap, opening_comments, "(")
            .ok_or_else(|| self.unsupported("iteration opening boundary", left))?;
        let opening = HeaderToken {
            span: Span::new(opening_start, opening_start + 1),
            text: "(",
            space: true,
            ends_node: false,
            empty_slot: None,
        };
        let operator_gap = Span::new(left_span.end, right_span.start);
        let operator_text = if of { "of" } else { "in" };
        let operator_start = self
            .find_token(
                operator_gap,
                comments_in_range(comments, operator_gap),
                operator_text,
            )
            .ok_or_else(|| self.unsupported("iteration operator boundary", left))?;
        let operator = HeaderToken {
            span: Span::new(operator_start, operator_start + 2),
            text: operator_text,
            space: true,
            ends_node: false,
            empty_slot: None,
        };
        let closing_gap = Span::new(right_span.end, body_start);
        let closing_start = self
            .find_token(closing_gap, comments_in_range(comments, closing_gap), ")")
            .ok_or_else(|| self.unsupported("iteration closing boundary", right))?;
        let closing = Span::new(closing_start, closing_start + 1);
        let await_token = if awaited {
            let start = self
                .find_token(opening_gap, opening_comments, "await")
                .ok_or_else(|| self.unsupported("for-await keyword boundary", left))?;
            Some(HeaderToken {
                span: Span::new(start, start + 5),
                text: "await",
                space: true,
                ends_node: false,
                empty_slot: None,
            })
        } else {
            None
        };
        let left = match ast.for_statement_left_data(left) {
            ForStatementLeftData::VariableDeclaration(node) => HeaderNode {
                span: left_span,
                data: HeaderData::Variable {
                    node,
                    context: if of {
                        VariableContext::Iteration
                    } else {
                        VariableContext::ForIn
                    },
                },
            },
            ForStatementLeftData::AssignmentTarget(target) => {
                match ast.assignment_target_data(target) {
                    AssignmentTargetData::SimpleAssignmentTarget(target) => {
                        let node = self.iteration_source_target(
                            target,
                            Span::new(opening.span.end, left_span.start),
                            operator.span,
                            of,
                        )?;
                        let context = self.iteration_left_context(&node, of, awaited)?;
                        HeaderNode {
                            span: node.span(),
                            data: HeaderData::Target { node, context },
                        }
                    }
                    AssignmentTargetData::ArrayAssignmentTarget(node) => HeaderNode {
                        span: left_span,
                        data: HeaderData::Pattern(BindingPattern::ArrayPattern(node)),
                    },
                    AssignmentTargetData::ObjectAssignmentTarget(node) => HeaderNode {
                        span: left_span,
                        data: HeaderData::Pattern(BindingPattern::ObjectPattern(node)),
                    },
                }
            }
        };
        let iteration = IterationGap { operator, right };
        let kind = if of {
            IterationSourceKind::Of
        } else {
            IterationSourceKind::In
        };
        let right = self.for_expression_node(right, ExpressionPosition::IterationSource(kind));
        let syntax = HeaderSyntax {
            comments,
            keyword_end,
            closing,
            tokens: [await_token, Some(opening), Some(operator), None],
            classic: false,
        };
        let nodes = [Some(left), Some(right), None];
        let mut header = self.prepare_for_header(&syntax, &nodes, body);
        if header
            .items
            .get(1)
            .and_then(Option::as_ref)
            .is_some_and(|item| !item.before.comments.is_empty())
            && header
                .items
                .iter()
                .flatten()
                .all(|item| item.mode == ContentMode::Formatted)
        {
            header.iteration = Some(iteration);
        }
        self.format_for_with_body(&header, body, span, punctuation, source_candidate, writer)
    }

    fn prepare_classic_final_tail(
        &self,
        header: &PreparedHeader<'ast, '_>,
    ) -> Result<Option<&'ast [Comment]>, FormatError> {
        let gap = &header.trailing;
        if header.empty
            || gap.source
            || gap.preceding != ContentMode::Formatted
            || gap.following != ContentMode::Formatted
            || !header.tokens[gap.tokens.start..gap.tokens.end]
                .iter()
                .flatten()
                .any(|prepared| prepared.token.ends_node)
        {
            return Ok(None);
        }
        let comments = &gap.comments[gap
            .comments
            .partition_point(|comment| comment.span.start < gap.span.start)..];
        if comments.is_empty()
            || !self
                .control_flow_comment_binding(comments, gap.span, None, false)?
                .allows_relocation(None)
        {
            return Ok(None);
        }
        let mut previous_end = gap.span.start;
        for comment in comments {
            if self.source_line_breaks(previous_end, comment.span.start) != 0 {
                return Ok(None);
            }
            previous_end = comment.span.end;
        }
        Ok(Some(comments))
    }

    fn for_expression_node(&self, node: Expr, position: ExpressionPosition) -> HeaderNode<'ast> {
        HeaderNode {
            span: node.span(self.ast),
            data: HeaderData::Expression {
                node,
                context: ExpressionContext::at(position),
            },
        }
    }

    fn prepare_for_initializer_expression(&self, node: Expr) -> HeaderData<'ast> {
        let (context, ignored) = self.prepare_for_initializer_context(
            node,
            ForInitializerGrammar::Expression,
            TailOwner::ParentOperation,
        );
        let Some(ignored) = ignored else {
            return HeaderData::Expression { node, context };
        };
        if context.for_initializer_requires_enclosure() {
            let span = ignored.parenthesized.span(self.ast);
            let prefix = Span::new(ignored.leading.start, span.start);
            return HeaderData::SourceEnclosure {
                span,
                leading: self.source_comments_in_range(prefix),
            };
        }
        let leading = self.source_comments_in_range(ignored.leading);
        let end = leading
            .last()
            .map_or(ignored.leading.start, |comment| comment.span.end);
        HeaderData::SourceExpression {
            node: ignored.expression,
            context,
            leading,
            following: self.source_line_constraint(end, ignored.expression.span(self.ast).start),
        }
    }

    fn iteration_left_context(
        &self,
        target: &SourceTarget,
        of: bool,
        awaited: bool,
    ) -> Result<ExpressionContext<'ast>, FormatError> {
        let mut context = ExpressionContext::at(ExpressionPosition::Nested);
        if target.has_retained_parentheses() {
            return Ok(context);
        }
        let Some(target) = target.simple() else {
            return Ok(context);
        };
        let mut expression = target.expression();
        let root_data = self.expression_data(expression);
        let bare = matches!(
            root_data,
            swc_next_ecma_ast::ExprData::IdentifierReference(_)
        );
        let mut data = root_data;
        loop {
            if self.expression_is_parenthesized(data, context)
                || matches!(
                    data,
                    swc_next_ecma_ast::ExprData::ParenthesizedExpression(_)
                        | swc_next_ecma_ast::ExprData::TsTypeAssertion(_)
                )
                || context.is_verbatim()
            {
                return Ok(ExpressionContext::at(ExpressionPosition::Nested));
            }
            if let swc_next_ecma_ast::ExprData::IdentifierReference(node) = data {
                let name = self.ast.get_utf8(node.name(self.ast));
                let needs =
                    name == "let" && (of || !bare) || name == "async" && of && !awaited && bare;
                return Ok(ExpressionContext::at(ExpressionPosition::Nested)
                    .with_lexical_head(needs.then_some(node)));
            }
            let Some((child, child_context)) = self.expression_head_operand(data, context)? else {
                return Ok(ExpressionContext::at(ExpressionPosition::Nested));
            };
            expression = child;
            context = child_context;
            data = self.expression_data(expression);
        }
    }

    fn prepare_for_header<'header>(
        &self,
        syntax: &'header HeaderSyntax<'ast>,
        nodes: &'header [Option<HeaderNode<'ast>>; 3],
        body: Stmt,
    ) -> PreparedHeader<'ast, 'header> {
        let mut nodes = nodes
            .iter()
            .enumerate()
            .filter_map(|(index, node)| node.as_ref().map(|node| (index, node)))
            .peekable();
        let body_span = body.span(self.ast);
        let lint_line_end = self.lint_control_header_line_end(
            syntax.keyword_end,
            syntax.closing.end,
            body_span.start,
        );
        let mut tokens = [None, None, None, None];
        let first_start = nodes
            .peek()
            .map_or(syntax.closing.start, |(_, node)| node.span.start);
        let empty = nodes.peek().is_none();
        let initial_relation = if empty {
            HeaderRelation::Empty
        } else {
            HeaderRelation::First
        };
        let mut before = self.prepare_for_gap(
            Span::new(syntax.keyword_end, first_start),
            initial_relation,
            body_span.start,
            syntax,
            &mut tokens,
            syntax.keyword_end,
        );
        before.source |= lint_line_end.is_some_and(|end| before.span.start <= end.get());
        let classic_opening = if syntax.classic && !before.source {
            // The opener is part of the header, at the keyword's indentation.
            let opening = tokens[0].take().expect("classic for opener");
            before.span.start = opening.token.span.end;
            before.comments = &before.comments[opening.before.len()..];
            Some((syntax.keyword_end, opening))
        } else {
            None
        };
        let mut items = [None, None, None];
        while let Some((index, node)) = nodes.next() {
            let (end, relation) = if let Some((_, next)) = nodes.peek() {
                let separator = syntax
                    .tokens
                    .iter()
                    .flatten()
                    .rfind(|token| {
                        token.span.start >= node.span.end && token.span.end <= next.span.start
                    })
                    .map_or(Span::new(node.span.end, node.span.end), |token| token.span);
                (next.span.start, HeaderRelation::Items(separator))
            } else {
                (syntax.closing.start, HeaderRelation::Body(syntax.closing))
            };
            let mut after = self.prepare_for_gap(
                Span::new(node.span.end, end),
                relation,
                body_span.start,
                syntax,
                &mut tokens,
                node.span.start,
            );
            after.source |= lint_line_end.is_some_and(|end| after.span.start <= end.get());
            let mode = if before.following == ContentMode::Verbatim
                || after.preceding == ContentMode::Verbatim
            {
                ContentMode::Verbatim
            } else {
                ContentMode::Formatted
            };
            let punctuation_destination = if syntax.classic
                && index != 1
                && mode == ContentMode::Formatted
                && !after.source
                && after.following == ContentMode::Formatted
            {
                PunctuationDestination::ForHeader
            } else {
                PunctuationDestination::Local
            };
            items[index] = Some(PreparedHeaderItem {
                node,
                before,
                mode,
                punctuation_destination,
            });
            before = after;
        }
        let body_mode = before.following;
        PreparedHeader {
            items,
            tokens,
            trailing: before,
            final_tail: None,
            iteration: None,
            classic_opening,
            closing: syntax.closing,
            classic: syntax.classic,
            empty,
            body_mode,
        }
    }

    fn prepare_for_gap<'header>(
        &self,
        span: Span,
        relation: HeaderRelation,
        body_start: u32,
        syntax: &'header HeaderSyntax<'ast>,
        tokens: &mut [Option<PreparedHeaderToken<'ast, 'header>>; 4],
        owner_start: u32,
    ) -> HeaderGap<'ast> {
        let mut syntax_tokens = syntax
            .tokens
            .iter()
            .enumerate()
            .filter_map(|(index, token)| token.as_ref().map(|token| (index, token)))
            .filter(|(_, token)| token.span.start >= span.start && token.span.end <= span.end)
            .peekable();
        let token_start = syntax_tokens.peek().map_or(0, |(index, _)| *index);
        let mut token_end = token_start;
        let comments = comments_in_range(syntax.comments, Span::new(owner_start, span.end));
        let mut remaining = comments;
        while let Some((index, token)) = syntax_tokens.next() {
            let next = syntax_tokens.peek();
            let end = next.map_or(span.end, |(_, next)| next.span.start);
            let before_end =
                remaining.partition_point(|comment| comment.span.end <= token.span.start);
            let (before, after) = remaining.split_at(before_end);
            let after_end = after.partition_point(|comment| comment.span.end <= end);
            // The closer owns the complete packet after the final semicolon.
            let (trailing, leading) = if token.ends_node
                && (next.is_some() || !matches!(relation, HeaderRelation::Body(_)))
            {
                self.split_separator_comments(&after[..after_end], 0, token.span.end, Some(end))
            } else {
                (&after[..0], &after[..after_end])
            };
            let next = leading.first().map_or(end, |comment| comment.span.start);
            let boundary = self.prepare_comment_boundary(trailing, token.span.end, next);
            remaining = &after[trailing.len()..];
            tokens[index] = Some(PreparedHeaderToken {
                token,
                before,
                trailing,
                following: boundary.gap(),
            });
            token_end = index + 1;
        }
        let leading = if token_start == token_end {
            &comments[comments.partition_point(|comment| comment.span.end <= span.start)..]
        } else {
            remaining
        };
        // Comments after an iteration opener or operator start inline unless
        // the delimiter itself requires a break.
        let head_layout = if !comments.is_empty()
            && !syntax.classic
            && matches!(relation, HeaderRelation::First | HeaderRelation::Items(_))
            && token_start != token_end
            && tokens[token_end - 1]
                .as_ref()
                .is_some_and(|token| !token.following.requires_line())
        {
            HeaderHeadLayout::Inline
        } else {
            HeaderHeadLayout::Grouped
        };
        let mut gap = HeaderGap {
            span,
            comments,
            tokens: token_start..token_end,
            leading,
            source: false,
            head_layout,
            preceding: ContentMode::Formatted,
            following: ContentMode::Formatted,
        };
        if !self.has_suppression {
            return gap;
        }
        let end = if matches!(relation, HeaderRelation::Body(_) | HeaderRelation::Empty) {
            body_start
        } else {
            span.end
        };
        let comments = comments_in_range(syntax.comments, Span::new(span.start, end));
        for (run, position) in self.suppressed_comment_runs(comments, end) {
            let Some(last) = run.last() else {
                continue;
            };
            gap.source |= run.iter().any(|comment| {
                comment.span.end <= span.end && self.has_suppression_in(comment.span)
            });
            let preceding = match relation {
                HeaderRelation::First | HeaderRelation::Empty => false,
                HeaderRelation::Items(separator) => match position {
                    SuppressionPosition::OwnLine => false,
                    SuppressionPosition::EndOfLine => true,
                    SuppressionPosition::Inline => last.span.end <= separator.start,
                },
                HeaderRelation::Body(closing) => {
                    last.span.end <= closing.start
                        && !matches!(position, SuppressionPosition::OwnLine)
                }
            };
            if preceding {
                gap.preceding = ContentMode::Verbatim;
            } else {
                gap.following = ContentMode::Verbatim;
            }
        }
        gap
    }

    fn format_for_with_body(
        &mut self,
        header: &PreparedHeader<'ast, '_>,
        statement: Stmt,
        span: Span,
        punctuation: StatementPunctuation,
        source_candidate: crate::formatter::statements::ContinuationBoundary,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let body = self
            .prepare_controlled_body(
                statement,
                Span::new(span.start, header.closing.end),
                ControlledBodyEnd::Enclosing(span.end),
                ControlledBodyRole::Body,
                header.body_mode.into(),
            )
            .with_empty_block(if header.classic {
                EmptyBlock::Compact
            } else {
                EmptyBlock::Expanded
            })
            .with_enclosing_boundary(punctuation, source_candidate);
        let punctuation_destination = self.iteration_punctuation_destination(header, &body);
        writer.group(false, |writer| {
            let punctuation_tail = if header.classic {
                writer.group(false, |writer| {
                    self.format_for_header(header, punctuation_destination, writer)
                })?
            } else {
                self.format_for_header(header, punctuation_destination, writer)?
            };
            self.format_controlled_body(body.with_operator_tail(punctuation_tail), writer)
        })
    }

    fn iteration_punctuation_destination(
        &self,
        header: &PreparedHeader<'ast, '_>,
        body: &super::ControlledBody<'ast>,
    ) -> PunctuationDestination {
        let Some(first) = header.items[0].as_ref() else {
            return PunctuationDestination::Local;
        };
        if header.classic
            || !matches!(
                first.node.data,
                HeaderData::Variable {
                    context: VariableContext::ForIn,
                    ..
                }
            )
            || body.mode != ControlledBodyContent::Formatted
            || matches!(body.shape, super::ControlledBodyShape::Empty)
            || header.trailing.source
            || header
                .items
                .iter()
                .flatten()
                .any(|item| item.mode != ContentMode::Formatted || item.before.source)
            || self.diagnostic_range_is_sensitive(Span::new(first.node.span.start, body.span.start))
            || !self
                .comment_binding(
                    body.leading,
                    Span::new(body.head.end, body.span.start),
                    Some(body.span),
                )
                .allows_relocation(Some(body.span))
        {
            PunctuationDestination::Local
        } else {
            PunctuationDestination::ControlledBody
        }
    }

    fn format_for_header(
        &mut self,
        header: &PreparedHeader<'ast, '_>,
        iteration_destination: PunctuationDestination,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<&'ast PunctuationTail<'ast>>, FormatError> {
        let classic = header.classic;
        let empty = header.empty;
        let closing = header.closing;
        writer.text("for");
        if let Some((keyword_end, opening)) = &header.classic_opening {
            self.format_control_header_gap(
                opening.before,
                *keyword_end,
                opening.token.span.start,
                writer,
            )?;
            writer.text("(");
        }
        let mut body_operator_tail = None;
        let mut write = |writer: &mut Writer<'ast>| {
            let mut pending = None;
            let mut punctuation_tail = None;
            for (index, item) in header.items.iter().enumerate() {
                let Some(item) = item else {
                    continue;
                };
                let output = if index == 1
                    && let Some(iteration) = &header.iteration
                {
                    self.format_iteration_gap(
                        &item.before,
                        &header.tokens,
                        iteration,
                        pending,
                        writer,
                    )?
                } else {
                    self.format_for_gap(
                        &item.before,
                        &header.tokens,
                        pending,
                        punctuation_tail,
                        writer,
                    )?
                };
                let first = index == 0;
                let flat = if first {
                    FlatSeparator::Empty
                } else {
                    FlatSeparator::Space
                };
                let default = |writer: &mut Writer<'ast>| {
                    if classic {
                        if first {
                            writer.soft_line();
                        } else {
                            writer.line();
                        }
                    } else if !first {
                        writer.space();
                    }
                };
                let fixed_break = !classic
                    && matches!(&output, HeaderGapOutput::Source(source) if source.breaks());
                let write_item = |writer: &mut Writer<'ast>| {
                    let mut layout = CommentRunLayout::GroupedLeading(item.node.span.start);
                    let comments = match output {
                        HeaderGapOutput::Canonical {
                            leading,
                            following,
                            head_layout,
                            ..
                        } => {
                            layout = head_layout;
                            following.constraint().write(writer, flat, default);
                            leading
                        }
                        HeaderGapOutput::Source(source) => {
                            let flat = if source.comment_end {
                                FlatSeparator::Space
                            } else {
                                flat
                            };
                            let following = source.format(self, writer)?;
                            following.write(writer, flat, default);
                            &[]
                        }
                    };
                    let head = NodeHead {
                        comments,
                        content_start: item.node.span.start,
                        layout,
                        gap_end: None,
                    };
                    self.format_for_header_item(
                        item.node,
                        item.mode,
                        head,
                        if index == 0 && !classic {
                            iteration_destination
                        } else {
                            item.punctuation_destination
                        },
                        writer,
                    )
                };
                let output = if fixed_break {
                    writer.indent(write_item)
                } else {
                    write_item(writer)
                }?;
                pending = output.pending;
                punctuation_tail = output.punctuation_tail;
                if punctuation_tail.is_some_and(|tail| {
                    tail.destination() == PunctuationDestination::ControlledBody
                }) {
                    debug_assert!(body_operator_tail.is_none());
                    body_operator_tail = punctuation_tail.take();
                }
            }
            match self.format_for_final_gap(header, pending, punctuation_tail, writer)? {
                HeaderGapOutput::Source(source) => {
                    source.format(self, writer).map(CommentGap::Source)
                }
                HeaderGapOutput::Canonical {
                    leading: [],
                    following,
                    ..
                } => Ok(following),
                HeaderGapOutput::Canonical {
                    start,
                    leading,
                    adjacency,
                    ..
                } => {
                    let boundary = self.prepare_comment_boundary(leading, start, closing.start);
                    self.format_comment_boundary_after(
                        &boundary.pending(&self.comments),
                        adjacency,
                        writer,
                    )?;
                    Ok(boundary.gap())
                }
            }
        };
        let closing_gap = if classic && !empty {
            writer.indent(write)?
        } else {
            write(writer)?
        };
        closing_gap
            .constraint()
            .write(writer, FlatSeparator::Empty, |writer| {
                if classic && !empty {
                    writer.soft_line();
                }
            });
        writer.text(")");
        Ok(body_operator_tail)
    }

    fn format_for_final_gap(
        &mut self,
        header: &PreparedHeader<'ast, '_>,
        pending: Option<ExpressionTail<'ast>>,
        punctuation_tail: Option<&'ast PunctuationTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<HeaderGapOutput<'ast>, FormatError> {
        let gap = &header.trailing;
        if let Some(operator) = punctuation_tail {
            if header.tokens[gap.tokens.start..gap.tokens.end]
                .iter()
                .flatten()
                .any(|prepared| prepared.token.ends_node)
            {
                return self.format_for_gap(gap, &header.tokens, pending, Some(operator), writer);
            }
            let pending = self.capture_expression_tail(gap.span, pending)?;
            let completion = self.prepare_operator_tail_completion(pending);
            self.format_expression_tail(completion.prefix, writer)?;
            let adjacency = self.format_deferred_operator_tail(operator, writer)?;
            return Ok(HeaderGapOutput::Canonical {
                start: completion
                    .following
                    .as_ref()
                    .map_or(gap.span.end, |tail| tail.source_end),
                leading: completion.following.map_or(&[], |tail| tail.comments),
                following: CommentGap::LineComment,
                adjacency,
                head_layout: CommentRunLayout::Source,
            });
        }
        let final_tail = header.final_tail.filter(|_| {
            // A child line suffix and the following packet need one source
            // boundary so a later comment cannot overtake the leased tail.
            pending.as_ref().is_none_or(|tail| {
                !tail
                    .comments
                    .iter()
                    .any(|comment| comment.kind == swc_next_ecma_ast::CommentKind::Line)
            })
        });
        if let Some(comments) = final_tail {
            self.format_expression_tail(pending, writer)?;
            let pending = self.comments.claim_pending(comments)?;
            self.format_inline_trailing_comments(pending, writer)?;
            for prepared in header.tokens[gap.tokens.start..gap.tokens.end]
                .iter()
                .flatten()
            {
                if let Some(flat) = prepared.token.empty_slot {
                    match flat {
                        FlatSeparator::Empty => writer.soft_line(),
                        FlatSeparator::Space => writer.line(),
                    }
                }
                writer.text(prepared.token.text);
            }
            return Ok(HeaderGapOutput::Canonical {
                start: gap.span.end,
                leading: &[],
                following: CommentGap::Source(LineConstraint::Unconstrained),
                adjacency: PreparedCommentAdjacency::default(),
                head_layout: CommentRunLayout::Source,
            });
        }
        self.format_for_gap(gap, &header.tokens, pending, None, writer)
    }

    fn format_iteration_gap(
        &mut self,
        gap: &HeaderGap<'ast>,
        tokens: &[Option<PreparedHeaderToken<'ast, '_>>; 4],
        iteration: &IterationGap,
        pending: Option<ExpressionTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<HeaderGapOutput<'ast>, FormatError> {
        if gap.source
            || gap.preceding != ContentMode::Formatted
            || gap.following != ContentMode::Formatted
        {
            return self.format_for_gap(gap, tokens, pending, None, writer);
        }
        let start = pending
            .as_ref()
            .map_or(gap.span.start, |tail| tail.source_end);
        let span = Span::new(start, gap.span.end);
        let comments = comments_in_range(gap.comments, span);
        let head = comments
            .last()
            .is_some_and(|comment| comment.kind == CommentKind::Line)
            && !self.diagnostic_range_is_sensitive(span)
            && matches!(
                self.expression_head_binding(comments, iteration.right),
                CommentBinding::Unbound
            );
        if !head {
            return self.format_for_gap(gap, tokens, pending, None, writer);
        }
        // This complete packet has a RHS owner. Its final Line is emitted here,
        // so it cannot become a suffix that crosses a later statement comment.
        writer.space();
        writer.text(iteration.operator.text);
        Ok(HeaderGapOutput::Canonical {
            start: iteration.operator.span.end,
            leading: comments,
            following: CommentGap::Source(LineConstraint::Unconstrained),
            adjacency: PreparedCommentAdjacency::default(),
            head_layout: CommentRunLayout::FlatLeading(gap.span.end),
        })
    }

    fn format_for_gap(
        &mut self,
        gap: &HeaderGap<'ast>,
        tokens: &[Option<PreparedHeaderToken<'ast, '_>>; 4],
        pending: Option<ExpressionTail<'ast>>,
        mut punctuation_tail: Option<&'ast PunctuationTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<HeaderGapOutput<'ast>, FormatError> {
        debug_assert!(!gap.source || punctuation_tail.is_none());
        if gap.source {
            let adjacency = self.format_expression_tail_adjacency(pending, writer)?;
            let mut source = self.prepare_delimited_source_gap(gap.span, DelimitedFollowing::Node);
            // The last byte may belong to a covered line without being a UTF-8 boundary.
            let covered_edge = source.end.saturating_sub(1).max(gap.span.start);
            if self.lint_gap_is_covered(covered_edge, gap.span.end) {
                source.following = self.source_line_constraint(source.end, gap.span.end);
            }
            return Ok(HeaderGapOutput::Source(HeaderSourceGap {
                gap: source,
                start_on_new_line: adjacency.ends_in_line_comment()
                    && !source.leading_line
                    && !gap.comments.is_empty(),
                comment_end: gap
                    .comments
                    .last()
                    .is_some_and(|comment| comment.span.end == source.end),
            }));
        }
        let mut start = pending
            .as_ref()
            .map_or(gap.span.start, |tail| tail.source_end);
        let mut pending = pending;
        let mut following = None;
        let mut adjacency = PreparedCommentAdjacency::default();
        for prepared in tokens[gap.tokens.start..gap.tokens.end].iter().flatten() {
            let PreparedHeaderToken {
                token,
                before,
                trailing,
                following: after,
            } = prepared;
            let before = &before[before.partition_point(|comment| comment.span.end <= start)..];
            let completion = if token.ends_node && punctuation_tail.is_some() {
                let tail = self
                    .capture_expression_tail(Span::new(start, token.span.start), pending.take())?;
                let completion = self.prepare_operator_tail_completion(tail);
                if let Some(prefix) = completion.prefix.as_ref() {
                    start = prefix
                        .comments
                        .last()
                        .map_or(start, |comment| comment.span.end);
                }
                self.format_expression_tail(completion.prefix, writer)?;
                completion.following
            } else {
                None
            };
            let before = if token.ends_node && punctuation_tail.is_some() {
                &before[..0]
            } else {
                before
            };
            let riding = token.ends_node
                && !before.is_empty()
                && self
                    .prepare_delimited_trailing_run(before, start, token.span.start, true)
                    .is_some_and(|run| run.len() == before.len());
            if riding {
                let pending = self.comments.claim_pending(before)?;
                self.format_inline_trailing_comments(pending, writer)?;
            } else if let Some(flat) = token.empty_slot {
                let pending = self.comments.claim_pending(before)?;
                self.format_comment_run_after(
                    pending,
                    CommentRunLayout::SourceAfter(start),
                    adjacency,
                    writer,
                )?;
                let constraint = match following.filter(|_| before.is_empty()) {
                    Some(gap) => gap,
                    None => self
                        .prepare_comment_boundary(before, start, token.span.start)
                        .gap(),
                };
                constraint
                    .constraint()
                    .write(writer, flat, |writer| match flat {
                        FlatSeparator::Empty => writer.soft_line(),
                        FlatSeparator::Space => writer.line(),
                    });
            } else if matches!(token.text, "(" | "await") && !before.is_empty() {
                self.format_control_header_gap(before, start, token.span.start, writer)?;
            } else if token.space || token.text == "(" {
                let pending = self.comments.claim_pending(before)?;
                let constraint = match following.filter(|_| before.is_empty()) {
                    Some(gap) => gap,
                    None => {
                        let first = before
                            .first()
                            .map_or(token.span.start, |comment| comment.span.start);
                        CommentGap::Source(self.line_constraint(start, first))
                    }
                };
                constraint
                    .constraint()
                    .write(writer, FlatSeparator::Space, Writer::space);
                self.format_comment_run(
                    pending,
                    CommentRunLayout::FlatLeading(token.span.start),
                    writer,
                )?;
            } else {
                let pending = self.comments.claim_pending(before)?;
                self.format_comment_run(pending, CommentRunLayout::SourceAfter(start), writer)?;
                let constraint = match following.filter(|_| before.is_empty()) {
                    Some(gap) => gap,
                    None => self
                        .prepare_comment_boundary(before, start, token.span.start)
                        .gap(),
                };
                constraint
                    .constraint()
                    .write(writer, FlatSeparator::Empty, |_| {});
            }
            writer.text(token.text);
            let operator_adjacency = if token.ends_node
                && let Some(operator) = punctuation_tail.take()
            {
                self.format_punctuation_tail_with_pending(operator, completion, writer)?
            } else {
                PreparedCommentAdjacency::default()
            };
            let source_end = if riding {
                before
                    .last()
                    .map_or(token.span.end, |comment| comment.span.end)
            } else {
                token.span.end
            };
            if !trailing.is_empty() {
                let boundary = self.prepare_comment_boundary(trailing, source_end, gap.span.end);
                self.format_comment_boundary_after(
                    &boundary.pending(&self.comments),
                    operator_adjacency,
                    writer,
                )?;
            }
            start = trailing
                .last()
                .map_or(token.span.end, |comment| comment.span.end);
            adjacency = if !trailing.is_empty() {
                PreparedCommentAdjacency::after_comments(trailing)
            } else if riding {
                PreparedCommentAdjacency::after_comments(before)
            } else {
                operator_adjacency
            };
            following = Some(if adjacency.ends_in_line_comment() {
                CommentGap::LineComment
            } else {
                *after
            });
        }
        debug_assert!(punctuation_tail.is_none());
        let leading = if following.is_some() {
            gap.leading
        } else {
            &gap.comments[gap
                .comments
                .partition_point(|comment| comment.span.end <= start)..]
        };
        let following = match following {
            Some(gap) => gap,
            None => {
                let first = leading
                    .first()
                    .map_or(gap.span.end, |comment| comment.span.start);
                CommentGap::Source(self.line_constraint(start, first))
            }
        };
        let head_layout = match gap.head_layout {
            HeaderHeadLayout::Grouped => CommentRunLayout::GroupedLeading(gap.span.end),
            HeaderHeadLayout::Inline => CommentRunLayout::InlineLeading(gap.span.end),
        };
        Ok(HeaderGapOutput::Canonical {
            start,
            leading,
            following,
            adjacency,
            head_layout,
        })
    }

    fn format_for_header_item(
        &mut self,
        node: &HeaderNode<'ast>,
        mode: ContentMode,
        head: NodeHead<'ast>,
        punctuation_destination: PunctuationDestination,
        writer: &mut Writer<'ast>,
    ) -> Result<HeaderItemTail<'ast>, FormatError> {
        let initializer = match &node.data {
            HeaderData::Expression { context, .. }
            | HeaderData::SourceExpression { context, .. } => context.is_for_initializer(),
            HeaderData::Variable { context, .. } => {
                matches!(context, VariableContext::ForInitializer)
            }
            _ => false,
        };
        if initializer {
            return self.with_for_initializer(Some(node.span), |formatter| {
                formatter.format_for_header_content(
                    node,
                    mode,
                    head,
                    punctuation_destination,
                    writer,
                )
            });
        }
        self.format_for_header_content(node, mode, head, punctuation_destination, writer)
    }

    fn format_for_header_content(
        &mut self,
        node: &HeaderNode<'ast>,
        mode: ContentMode,
        head: NodeHead<'ast>,
        punctuation_destination: PunctuationDestination,
        writer: &mut Writer<'ast>,
    ) -> Result<HeaderItemTail<'ast>, FormatError> {
        let head = NodeHead {
            comments: self.comments.claim_pending(head.comments)?,
            ..head
        };
        if mode == ContentMode::Verbatim {
            self.format_comment_run(head.comments, head.layout, writer)?;
            self.format_remaining_verbatim(node.span, writer)?;
            return Ok(HeaderItemTail::default());
        }
        match &node.data {
            HeaderData::Expression { node, context } => self
                .format_expression_with_leading_comments_and_raw_end(
                    *node,
                    head,
                    context
                        .with_content_mode(mode)
                        .with_tail_owner(TailOwner::ParentOperation)
                        .with_punctuation_destination(punctuation_destination),
                    writer,
                )
                .map(|output| HeaderItemTail {
                    pending: output.pending,
                    punctuation_tail: output.punctuation_tail,
                }),
            HeaderData::SourceEnclosure { span, leading } => {
                self.format_comment_run(head.comments, head.layout, writer)?;
                let before = self.comments.claim_pending(leading)?;
                self.format_comment_run(before, CommentRunLayout::Leading(span.start), writer)?;
                self.format_remaining_verbatim(*span, writer)?;
                self.capture_expression_tail(Span::new(span.end, node.span.end), None)
                    .map(HeaderItemTail::comments)
            }
            HeaderData::SourceExpression {
                node: expression,
                context,
                leading,
                following,
            } => {
                self.format_comment_run(head.comments, head.layout, writer)?;
                let leading = self.comments.claim_pending(leading)?;
                self.format_comment_run(leading, CommentRunLayout::Source, writer)?;
                following.write(writer, FlatSeparator::Space, |_| {});
                let span = expression.span(self.ast);
                let tail = self.format_expression_with_leading_comments(
                    *expression,
                    NodeHead {
                        comments: &[],
                        content_start: span.start,
                        layout: CommentRunLayout::Source,
                        gap_end: None,
                    },
                    context
                        .with_content_mode(ContentMode::Verbatim)
                        .with_tail_owner(TailOwner::ParentOperation),
                    writer,
                )?;
                self.capture_expression_tail(Span::new(span.end, node.span.end), tail)
                    .map(HeaderItemTail::comments)
            }
            HeaderData::Variable {
                node: declaration,
                context,
            } => {
                self.format_comment_run(head.comments, head.layout, writer)?;
                let output = self.format_variable_declaration_parts(
                    *declaration,
                    *context,
                    None,
                    punctuation_destination,
                    writer,
                )?;
                Ok(HeaderItemTail {
                    pending: output.tail,
                    punctuation_tail: output.punctuation_tail,
                })
            }
            HeaderData::Target {
                node: target,
                context,
            } => {
                self.format_comment_run(head.comments, head.layout, writer)?;
                self.format_source_target(target, context.with_content_mode(mode), writer)
                    .map(HeaderItemTail::comments)
            }
            HeaderData::Pattern(pattern) => {
                self.format_comment_run(head.comments, head.layout, writer)?;
                self.format_declaration_binding(*pattern, mode, writer)
                    .map(HeaderItemTail::comments)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::formatter::test_support::assert_output_after_claims;

    #[test]
    fn protected_header_item_comments() {
        let source = "for (read(  /* first */ x, /* last */ y  ) /* prettier-ignore */; ready; next) work();";
        assert_output_after_claims(source, "read(  ");

        let source = "for (const item of /* prettier-ignore */ load(  /* first */ x, /* last */ y  )) work();";
        assert_output_after_claims(source, "load(  ");
    }

    #[test]
    fn classic_operand_owners() {
        assert_output_after_claims(
            "for (; ready; /* prettier-ignore */ advance(  key  )) work();",
            "advance(  key  )",
        );

        assert_output_after_claims(
            "for (start(  key  ) /* prettier-ignore */; ready; step()) work();",
            "start(  key  )",
        );
    }

    #[test]
    fn classic_separator_owners() {
        let first = "for (seed(  key  ) /* ; */ /* prettier-ignore */; ready; step()) work();";
        assert_output_after_claims(first, "seed(  key  )");

        let second = "for (; check(  key  ) /* ; */ /* prettier-ignore */; step()) work();";
        assert_output_after_claims(second, "check(  key  )");

        let last = "for (; ready; next(  key  ) /* ) */ /* prettier-ignore */) work();";
        assert_output_after_claims(last, "next(  key  )");

        let empty =
            "for /* ( */ (/* init */ start /* tail */; /* vacant */ ; /* update */ step) work();";
        assert_output_after_claims(empty, "work()");

        let closing = "for (start; ready /* before */; /* last */) work();";
        assert_output_after_claims(closing, "work()");
    }

    #[test]
    fn iteration_separator_owners() {
        let left = "for (const {  key  } /* of */ /* prettier-ignore */ of entries) work();";
        assert_output_after_claims(left, "const {  key  }");

        let right = "for (const item in keys(  value  ) /* ) */ /* prettier-ignore */) work();";
        assert_output_after_claims(right, "keys(  value  )");

        let binding = "for /* ( */ (const key /* in */ in entries) work();";
        assert_output_after_claims(binding, "const key");

        let awaited =
            "for /* await */ await /* ( */ (const entry /* of */ of /* list */ stream) work();";
        assert_output_after_claims(awaited, "work()");
    }

    #[test]
    fn iteration_operand_owners() {
        assert_output_after_claims(
            "for (const entry of /* prettier-ignore */ values(  key  )) consume(entry);",
            "values(  key  )",
        );

        assert_output_after_claims(
            "for (const entry in /* prettier-ignore */ fields(  key  )) consume(entry);",
            "fields(  key  )",
        );

        assert_output_after_claims(
            "for await (const entry of /* prettier-ignore */ stream(  key  )) consume(entry);",
            "stream(  key  )",
        );
    }

    #[test]
    fn iteration_source_parentheses() {
        let source =
            "for (const entry of (// prettier-ignore\nread(  key, /* value */ item  ))) step();";
        assert_output_after_claims(source, "read(  key,");
    }
}
