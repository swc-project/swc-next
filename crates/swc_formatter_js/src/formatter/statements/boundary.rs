//! Semicolon ownership between the current statement and the syntax that follows it.

mod head;
mod left_shift;

pub(in crate::formatter) use head::GuardPlacement;
pub(super) use head::StatementStart;
pub(super) use left_shift::ShiftContinuation;

use swc_next_ecma_ast::{
    Ast, DeclData, Expr, Span, StmtData, TsModuleReferenceData, TsTypeNameData, VariableDeclarator,
};
use swc_next_ecma_parser::{TokenReader, TokenTag};

use super::tails::{StatementComments, StatementContent, VerbatimContent};
use super::{
    Formatter, PreparedStatement, StatementItem, StatementMode, StatementPunctuation,
    StatementSequenceKind, StatementSourceTerminator,
};
use crate::formatter::expressions::{
    CopiedRawOwner, ExpressionContext, ExpressionOpening, ExpressionOutput, ExpressionPosition,
    ExpressionRightEdge, StringStatement,
};
use crate::formatter::suppression::ContentMode;
use crate::formatter::types::{RawTypeTerminal, type_tail_is_bare_abstract};
use crate::{FormatError, Semicolons};

impl StatementSequenceKind<'_> {
    pub(super) fn string_statement(self) -> StringStatement {
        match self {
            Self::Case { .. } | Self::Static { .. } => StringStatement::Bare,
            _ => StringStatement::Parenthesized,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum FollowingSyntax {
    Statement,
    ExpressionStatement {
        expression: Expr,
        string_statement: StringStatement,
        mode: ContentMode,
    },
    Keyword,
}

impl FollowingSyntax {
    fn needs_asi_guard(self, formatter: &Formatter<'_, '_>) -> Result<bool, FormatError> {
        self.opens_with(formatter, ExpressionOpening::AsiContinuation)
    }

    fn opens_with(
        self,
        formatter: &Formatter<'_, '_>,
        expected: ExpressionOpening,
    ) -> Result<bool, FormatError> {
        let Self::ExpressionStatement {
            expression,
            string_statement,
            mode,
        } = self
        else {
            return Ok(false);
        };
        expression_opens_with(formatter, expression, string_statement, mode, expected)
    }
}

fn expression_opens_with(
    formatter: &Formatter<'_, '_>,
    expression: Expr,
    string_statement: StringStatement,
    mode: ContentMode,
    expected: ExpressionOpening,
) -> Result<bool, FormatError> {
    let context = ExpressionContext::at(ExpressionPosition::Statement(string_statement))
        .with_content_mode(mode);
    let actual = if expected == ExpressionOpening::Identifier {
        formatter.expression_statement_opening::<true>(expression, context)?
    } else {
        formatter.expression_statement_opening::<false>(expression, context)?
    };
    Ok(actual == expected)
}

impl PreparedStatement {
    /// Bindings can cross a line even when the comment trails its owner.
    pub(super) fn prepare_guard(&mut self, formatter: &Formatter<'_, '_>, start: u32) {
        if start >= self.span.start || self.item.expression(formatter.ast).is_none() {
            return;
        }
        let comments = formatter.source_comments_in_range(Span::new(start, self.span.start));
        self.guard = Some(GuardPlacement::for_asi(
            formatter,
            comments,
            self.span.start,
        ));
    }

    pub(super) fn needs_previous_terminator<'ast>(
        &self,
        formatter: &Formatter<'ast, '_>,
        kind: StatementSequenceKind<'ast>,
        mode: impl FnOnce() -> ContentMode,
    ) -> Result<bool, FormatError> {
        let Some(GuardPlacement::PreviousStatement(start)) = self.guard else {
            return Ok(false);
        };
        let Some(expression) = self.item.expression(formatter.ast) else {
            return Ok(false);
        };
        let mode = mode();
        if self.needs_directive_barrier(formatter, mode) {
            return Ok(false);
        }
        let context = ExpressionContext::at(ExpressionPosition::Statement(kind.string_statement()))
            .with_content_mode(mode);
        // A generated pair can enclose the annotation itself. Its opening
        // delimiter then takes the normal leading guard outside the pair.
        let comments = formatter.source_comments_in_range(Span::new(start, self.span.start));
        if formatter.expression_encloses_head(expression, comments, context) {
            return Ok(false);
        }
        Ok(
            formatter.expression_statement_opening::<false>(expression, context)?
                == ExpressionOpening::AsiContinuation,
        )
    }
}

impl StatementPunctuation {
    /// The successor's source head cannot receive the formatter's usual leading guard.
    pub(super) fn before_unformatted(
        self,
        formatter: &Formatter<'_, '_>,
        item: StatementItem,
        next: Option<&PreparedStatement>,
        kind: StatementSequenceKind<'_>,
    ) -> Result<Self, FormatError> {
        let current = item.span(formatter.ast);
        if matches!(self, Self::Canonical(_))
            && let Some(terminator) = formatter.statement_source_terminator(current)
            && let StatementContent::Semicolon(end) = formatter.statement_content(item)
            && end < terminator.start
            && !formatter
                .comments
                .in_range(Span::new(end, terminator.start))
                .is_empty()
        {
            // The edit consumes the source separator. Emit the comments before
            // it here, since an untouched successor cannot print them.
            return Ok(Self::Source(terminator));
        }
        if !matches!(self, Self::Canonical(Semicolons::AsNeeded)) {
            return Ok(self);
        }
        let ast = formatter.ast;
        let Some(token) =
            TokenReader::new(ast.allocator(), ast.source(), ast.source_type()).read(current.end)
        else {
            return Ok(self);
        };
        if token.tag() == TokenTag::RightBrace {
            return Ok(self);
        }
        if token.tag() == TokenTag::Semicolon {
            // An untouched empty statement can close a directive prologue.
            // It must not become the selected statement's terminator.
            return Ok(formatter
                .statement_source_terminator(current)
                .map_or(self, Self::Source));
        }
        // This also covers the next case/default keyword outside a switch case's list.
        if !token.has_line_terminator_before() {
            return Ok(Self::Canonical(Semicolons::Always));
        }
        let continues = if let Some(expression) = next.and_then(|next| next.item.expression(ast)) {
            expression_opens_with(
                formatter,
                expression,
                kind.string_statement(),
                ContentMode::Verbatim,
                ExpressionOpening::AsiContinuation,
            )?
        } else {
            false
        };
        Ok(if continues {
            Self::Canonical(Semicolons::Always)
        } else {
            self
        })
    }
}

/// An unresolved optional separator follows the terminal body into a compound statement.
#[derive(Clone, Copy)]
pub(super) enum ContinuationBoundary {
    End,
    Following {
        kind: FollowingSyntax,
        source: Option<StatementSourceTerminator>,
    },
}

/// The source owner that actually reaches a statement's right edge.
pub(in crate::formatter) enum StatementSourceTail {
    Expression(CopiedRawOwner),
    Declarator(VariableDeclarator),
    Statement { item: StatementItem, end: u32 },
}

impl StatementSourceTail {
    pub(in crate::formatter) fn expression(edge: &ExpressionRightEdge) -> Option<Self> {
        match *edge {
            ExpressionRightEdge::SourceFenceCandidate(raw) => Some(Self::Expression(raw)),
            ExpressionRightEdge::Closed => None,
        }
    }

    fn type_end(self, enclosing: Span, ast: &Ast<'_>) -> Option<(u32, RawTypeTerminal)> {
        Some(match self {
            Self::Expression(raw) => {
                let span = raw.span(ast);
                if enclosing.start > span.start || enclosing.end < span.end {
                    return None;
                }
                (span.end, raw.terminal(ast))
            }
            Self::Declarator(declarator) => {
                (enclosing.end, copied_declarator_terminal(declarator, ast))
            }
            Self::Statement { item, end } => (end, item.raw_type_terminal(ast)),
        })
    }
}

fn copied_declarator_terminal(declarator: VariableDeclarator, ast: &Ast<'_>) -> RawTypeTerminal {
    if let Some(initializer) = declarator.init(ast) {
        return crate::formatter::expressions::raw_tail::raw_expression_terminal(initializer, ast);
    }
    declarator
        .type_annotation(ast)
        .map_or(RawTypeTerminal::Closed, |annotation| {
            crate::formatter::types::raw_type_terminal(annotation.type_annotation(ast), ast)
        })
}

impl ContinuationBoundary {
    pub(super) fn for_child(self, span: Span) -> Self {
        match self {
            Self::End => Self::End,
            Self::Following { kind, source } => Self::Following {
                kind,
                source: source.filter(|candidate| {
                    span.start <= candidate.start()
                        && candidate.start().checked_add(1) == Some(span.end)
                }),
            },
        }
    }

    #[inline(always)]
    pub(super) fn after_source_tail(
        self,
        punctuation: StatementPunctuation,
        ast: &Ast<'_>,
        source_tail: impl FnOnce() -> Option<(Span, StatementSourceTail)>,
    ) -> StatementPunctuation {
        let (
            StatementPunctuation::Canonical(Semicolons::AsNeeded),
            Self::Following { kind, source },
        ) = (punctuation, self)
        else {
            return punctuation;
        };
        // Only TypeScript syntax can leave a copied type open to continuation.
        if !ast.is_ts() {
            return punctuation;
        }
        let Some((enclosing, tail)) = source_tail() else {
            return punctuation;
        };
        Self::punctuate_source_tail(kind, source, enclosing, tail, ast)
    }

    fn punctuate_source_tail(
        kind: FollowingSyntax,
        source: Option<StatementSourceTerminator>,
        enclosing: Span,
        tail: StatementSourceTail,
        ast: &Ast<'_>,
    ) -> StatementPunctuation {
        let punctuation = StatementPunctuation::Canonical(Semicolons::AsNeeded);
        let Some((content_end, terminal)) = tail.type_end(enclosing, ast) else {
            return punctuation;
        };
        if terminal == RawTypeTerminal::Closed {
            return punctuation;
        }
        if let Some(source) = source.filter(|source| content_end <= source.start()) {
            return StatementPunctuation::Source(source);
        }
        match (kind, terminal) {
            (FollowingSyntax::Keyword, RawTypeTerminal::PostfixQuestion) => punctuation,
            _ => StatementPunctuation::Canonical(Semicolons::Always),
        }
    }

    pub(super) fn after_unterminated_body(
        self,
        formatter: &Formatter<'_, '_>,
        punctuation: StatementPunctuation,
        statement: StatementItem,
    ) -> Result<StatementPunctuation, FormatError> {
        if let (
            StatementPunctuation::Canonical(Semicolons::AsNeeded),
            Self::Following { kind, .. },
        ) = (punctuation, self)
        {
            // A guard on the next head would become part of this copied branch.
            if kind.needs_asi_guard(formatter)? {
                return Ok(StatementPunctuation::Canonical(Semicolons::Always));
            }
            let span = statement.span(formatter.ast);
            return Ok(self
                .for_child(span)
                .after_source_tail(punctuation, formatter.ast, || {
                    Some((
                        span,
                        StatementSourceTail::Statement {
                            item: statement,
                            end: span.end,
                        },
                    ))
                }));
        }
        Ok(punctuation)
    }
}

pub(super) struct StatementGap<'a, 'ast> {
    pub(super) current: &'a PreparedStatement,
    pub(super) content: StatementMode,
    pub(super) next: Option<&'a PreparedStatement>,
    pub(super) next_is_unformatted: bool,
    pub(super) lookahead: Option<&'a super::StatementCursor>,
    pub(super) kind: StatementSequenceKind<'ast>,
}

pub(super) struct StatementEnding {
    pub(super) punctuation: StatementPunctuation,
    pub(super) continuation: ContinuationBoundary,
}

pub(super) struct RangeSourceSeparator {
    pub(super) content_end: u32,
    pub(super) terminator: StatementSourceTerminator,
}

impl<'ast> StatementGap<'_, 'ast> {
    pub(super) fn resolve_range_end(
        &self,
        formatter: &Formatter<'ast, '_>,
        ending: &mut StatementEnding,
        requested: Span,
    ) -> Result<Option<RangeSourceSeparator>, FormatError> {
        if matches!(
            ending.punctuation,
            StatementPunctuation::Canonical(Semicolons::AsNeeded)
        ) && let Some(separator) = self.range_source_separator(formatter, requested)
        {
            // The untouched semicolon already separates the following head.
            ending.continuation = ContinuationBoundary::End;
            return Ok(Some(separator));
        }
        ending.punctuation = ending.punctuation.before_unformatted(
            formatter,
            self.current.item,
            self.next,
            self.kind,
        )?;
        Ok(None)
    }

    fn range_source_separator(
        &self,
        formatter: &Formatter<'ast, '_>,
        requested: Span,
    ) -> Option<RangeSourceSeparator> {
        if !matches!(self.content, StatementMode::Formatted) {
            return None;
        }
        let next = self.next?;
        let terminator = formatter.statement_source_terminator(self.current.span)?;
        let start = terminator.start();
        if requested.end > start
            || !formatter.source_position_starts_line(start)
            || formatter.source_line_breaks(start, next.span.start) != 0
        {
            return None;
        }
        let StatementContent::Semicolon(content_end) =
            formatter.statement_content(self.current.item)
        else {
            return None;
        };
        // The parser includes the guard in the preceding statement, but the
        // range edit can leave it and the following line in the source.
        (requested.start < content_end && content_end < start).then_some(RangeSourceSeparator {
            content_end,
            terminator,
        })
    }

    fn following_syntax(
        &self,
        formatter: &Formatter<'ast, '_>,
        style: Semicolons,
    ) -> Option<FollowingSyntax> {
        if let Some(next) = self.next {
            if style == Semicolons::AsNeeded
                && (formatter.ast.is_ts() || self.lookahead.is_some())
                && let Some(expression) = next.item.expression(formatter.ast)
            {
                return Some(FollowingSyntax::ExpressionStatement {
                    expression,
                    string_statement: self.kind.string_statement(),
                    mode: self.following_mode(formatter, next),
                });
            }
            return Some(FollowingSyntax::Statement);
        }
        matches!(
            self.kind,
            StatementSequenceKind::Case {
                has_following: true,
                ..
            }
        )
        .then_some(FollowingSyntax::Keyword)
    }

    fn following_mode(
        &self,
        formatter: &Formatter<'ast, '_>,
        next: &PreparedStatement,
    ) -> ContentMode {
        if let Some(cursor) = self.lookahead
            && next.leading_mode != ContentMode::Verbatim
        {
            return next.content_mode(cursor.peek_tail(formatter, next));
        }
        next.leading_mode
    }

    #[inline]
    fn retains_terminal_separator(&self) -> bool {
        if self.next.is_some() {
            return false;
        }
        match self.kind {
            StatementSequenceKind::Case {
                retain_last_terminator,
                ..
            } => retain_last_terminator,
            StatementSequenceKind::Program { .. } => false,
            _ => false,
        }
    }

    #[inline(always)]
    pub(super) fn resolve(
        &self,
        formatter: &Formatter<'ast, '_>,
        semicolons: Semicolons,
        comments: Option<&StatementComments>,
        shift: &mut ShiftContinuation,
    ) -> Result<StatementEnding, FormatError> {
        // A separator between ordered comment runs already terminates this
        // statement. A range may leave that separator outside the edit.
        if !self.next_is_unformatted
            && self.next.is_some()
            && comments.is_some_and(|gap| gap.owners.needs_separator() && !gap.retain_separator)
        {
            return Ok(StatementEnding {
                punctuation: StatementPunctuation::Canonical(Semicolons::AsNeeded),
                continuation: ContinuationBoundary::End,
            });
        }
        // Ordinary formatted statements with explicit semicolons need no lookahead.
        if semicolons == Semicolons::Always
            && matches!(self.content, StatementMode::Formatted)
            && comments.is_none_or(|gap| !gap.retain_separator)
            && !self.retains_terminal_separator()
        {
            return Ok(StatementEnding {
                punctuation: StatementPunctuation::Canonical(Semicolons::Always),
                continuation: ContinuationBoundary::End,
            });
        }
        self.resolve_source_or_asi(formatter, semicolons, comments, shift)
    }

    fn resolve_source_or_asi(
        &self,
        formatter: &Formatter<'ast, '_>,
        semicolons: Semicolons,
        comments: Option<&StatementComments>,
        shift: &mut ShiftContinuation,
    ) -> Result<StatementEnding, FormatError> {
        let mode = self.content.content_mode();
        let source = formatter.statement_source_terminator(self.current.span);
        let style = if semicolons == Semicolons::Always
            && matches!(
                self.content,
                StatementMode::Verbatim(VerbatimContent::UnterminatedSource(_))
            ) {
            Semicolons::AsNeeded
        } else {
            semicolons
        };
        let following = self.following_syntax(formatter, style);
        let punctuation = if let Some(source) = source
            && self.retains_terminal_separator()
        {
            StatementPunctuation::Source(source)
        } else if formatter.has_suppression
            && self.controlled_body_terminates_before_ignore(formatter, following)?
        {
            source.map_or(
                StatementPunctuation::Canonical(Semicolons::Always),
                StatementPunctuation::Source,
            )
        } else {
            let retained = if let Some(source) = source
                && (comments.is_some_and(|gap| gap.retain_separator)
                    || self.retains_source_terminator(formatter, mode, following))
            {
                Some(source)
            } else {
                None
            };
            self.asi_punctuation(formatter, style, mode, following, retained, shift)?
        };
        let continuation = match (punctuation, following) {
            (StatementPunctuation::Canonical(Semicolons::AsNeeded), Some(kind)) => {
                let source = source.filter(|_| {
                    if mode != ContentMode::Formatted {
                        return false;
                    }
                    formatter.has_suppression
                        || self
                            .current
                            .item
                            .declaration(formatter.ast)
                            .is_some_and(|decl| {
                                matches!(
                                    formatter.ast.decl_data(decl),
                                    DeclData::VariableDeclaration(_)
                                )
                            })
                });
                ContinuationBoundary::Following { kind, source }
            }
            _ => ContinuationBoundary::End,
        };
        Ok(StatementEnding {
            punctuation,
            continuation,
        })
    }

    fn controlled_body_terminates_before_ignore(
        &self,
        formatter: &Formatter<'ast, '_>,
        following: Option<FollowingSyntax>,
    ) -> Result<bool, FormatError> {
        let Some(
            head @ FollowingSyntax::ExpressionStatement {
                mode: ContentMode::Verbatim,
                ..
            },
        ) = following
        else {
            return Ok(false);
        };
        let StatementItem::Statement(mut owner) = self.current.item else {
            return Ok(false);
        };
        let ast = formatter.ast;
        while let StmtData::LabeledStatement(label) = ast.stmt_data(owner) {
            owner = label.body(ast);
        }
        if !matches!(
            ast.stmt_data(owner),
            StmtData::IfStatement(_)
                | StmtData::ForStatement(_)
                | StmtData::ForInStatement(_)
                | StmtData::ForOfStatement(_)
                | StmtData::WhileStatement(_)
                | StmtData::WithStatement(_)
        ) {
            return Ok(false);
        }
        let terminal = self.current.item.terminal_statement(ast);
        // Emitting the separator after the ignore would bring the comment
        // into the unbraced body's source span on the next parse.
        Ok(!terminal.is_do_while(ast)
            && matches!(
                formatter.statement_content(terminal),
                StatementContent::Semicolon(_)
            )
            && head.needs_asi_guard(formatter)?)
    }

    fn retains_source_terminator(
        &self,
        formatter: &Formatter<'ast, '_>,
        mode: ContentMode,
        following: Option<FollowingSyntax>,
    ) -> bool {
        formatter.options.semicolons == Semicolons::AsNeeded
            && following.is_some()
            && mode == ContentMode::Verbatim
            && formatter.ast.is_ts()
            && self.current.item.raw_type_terminal(formatter.ast) != RawTypeTerminal::Closed
    }

    fn asi_punctuation(
        &self,
        formatter: &Formatter<'ast, '_>,
        style: Semicolons,
        mode: ContentMode,
        following: Option<FollowingSyntax>,
        retained: Option<StatementSourceTerminator>,
        shift: &mut ShiftContinuation,
    ) -> Result<StatementPunctuation, FormatError> {
        let punctuation = retained.map_or(
            StatementPunctuation::Canonical(style),
            StatementPunctuation::Source,
        );
        if style == Semicolons::Always {
            return Ok(punctuation);
        }
        let ast = formatter.ast;
        // The next expression has no leading guard in explicit-semicolon mode.
        // A verbatim node that owns its terminator also needs any guard on its tail.
        let guard_on_tail = formatter.options.semicolons == Semicolons::Always
            || matches!(
                self.content,
                StatementMode::Verbatim(VerbatimContent::UnterminatedSource(_))
            );
        if guard_on_tail
            && let Some(head) = following
            && !self.current.item.closes_type_declaration(ast)
            && head.needs_asi_guard(formatter)?
        {
            return Ok(StatementPunctuation::Canonical(Semicolons::Always));
        }
        // At a range end, before_unformatted inspects the untouched opening.
        if retained.is_none()
            && !self.next_is_unformatted
            && let Some(next) = self.next
            && next.needs_previous_terminator(formatter, self.kind, || {
                self.following_mode(formatter, next)
            })?
        {
            return Ok(StatementPunctuation::Canonical(Semicolons::Always));
        }
        let bare_let = retained.is_none()
            && self.next.is_some()
            && self.current.item.bare_identifier(ast) == Some("let");
        if bare_let {
            return Ok(StatementPunctuation::Canonical(Semicolons::Always));
        }
        if !ast.is_ts() {
            return Ok(punctuation);
        }
        let open_tail = retained.is_none()
            && (following.is_some() && self.current.item.has_open_type_tail(ast)
                || self.next.is_some() && shift.needs_terminator(self, formatter, mode));
        if open_tail || self.typescript_grammar_requires_terminator(formatter, following)? {
            Ok(StatementPunctuation::Canonical(Semicolons::Always))
        } else {
            Ok(punctuation)
        }
    }

    fn typescript_grammar_requires_terminator(
        &self,
        formatter: &Formatter<'ast, '_>,
        following: Option<FollowingSyntax>,
    ) -> Result<bool, FormatError> {
        let ast = formatter.ast;
        let previous = self.current.item;
        let Some(next) = self.next else {
            return Ok(false);
        };
        let StatementItem::Statement(node) = next.item else {
            return Ok(false);
        };
        match ast.stmt_data(node) {
            StmtData::ExpressionStatement(_) => {
                let Some(expected) = previous.contextual_successor(ast) else {
                    return Ok(false);
                };
                return following.map_or(Ok(false), |head| head.opens_with(formatter, expected));
            }
            StmtData::BlockStatement(_) => {
                return Ok(previous.needs_terminator_before_block(ast)
                    || previous.terminal_statement(ast).bare_identifier(ast) == Some("global"));
            }
            StmtData::LabeledStatement(_)
            | StmtData::ExportNamedDeclaration(_)
            | StmtData::ExportDefaultDeclaration(_)
            | StmtData::ExportAllDeclaration(_)
            | StmtData::TsExportAssignment(_)
            | StmtData::TsNamespaceExportDeclaration(_) => {}
            _ => return Ok(false),
        }
        // TypeScript's declaration lookahead for `global` crosses a line break.
        // A released source pair can expose the following identifier, while a
        // required or copied pair still starts with punctuation.
        if previous.terminal_statement(ast).bare_identifier(ast) == Some("global") {
            let source = formatter.source(next.span);
            return Ok(TokenReader::new(ast.allocator(), source, ast.source_type())
                .read(0)
                .is_some_and(|token| {
                    matches!(
                        token.tag(),
                        TokenTag::Export | TokenTag::Identifier | TokenTag::Source
                    )
                }));
        }
        Ok(false)
    }
}

impl StatementItem {
    fn contextual_successor(self, ast: &Ast<'_>) -> Option<ExpressionOpening> {
        let terminal = self.terminal_statement(ast);
        if terminal.bare_identifier(ast) == Some("global") {
            return Some(ExpressionOpening::Identifier);
        }
        if let Some(declaration) = self.declaration(ast)
            && let DeclData::TsImportEqualsDeclaration(node) = ast.decl_data(declaration)
            && let TsModuleReferenceData::TsTypeName(name) =
                ast.ts_module_reference_data(node.module_reference(ast))
            && let TsTypeNameData::IdentifierReference(name) = ast.ts_type_name_data(name)
            && ast.get_utf8(name.name(ast)) == "require"
        {
            return Some(ExpressionOpening::AsiContinuation);
        }
        terminal
            .tail_type(ast, true)
            .is_some_and(|node| type_tail_is_bare_abstract(node, ast))
            .then_some(ExpressionOpening::New)
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn verbatim_statement_punctuation(
        &self,
        punctuation: StatementPunctuation,
        span: Span,
        content_end: u32,
        following: Option<(StatementItem, ContinuationBoundary)>,
    ) -> StatementPunctuation {
        let StatementPunctuation::Canonical(_) = punctuation else {
            return punctuation;
        };
        // A statement list has already resolved the source terminator and
        // any guard for the next head. Only standalone bodies still need it.
        let Some((item, boundary)) = following else {
            if self.has_suppression
                && let Some(source) = self.statement_source_terminator(span)
                && self.source_content_mode(Span::new(content_end, source.start()))
                    == ContentMode::Verbatim
            {
                return StatementPunctuation::Source(source);
            }
            return punctuation;
        };
        boundary
            .for_child(span)
            .after_source_tail(punctuation, self.ast, || {
                Some((
                    span,
                    StatementSourceTail::Statement {
                        item,
                        end: content_end,
                    },
                ))
            })
    }

    pub(super) fn punctuation_for_expression_output(
        &self,
        punctuation: StatementPunctuation,
        boundary: ContinuationBoundary,
        statement: Span,
        output: &ExpressionOutput<'ast>,
    ) -> StatementPunctuation {
        boundary.after_source_tail(punctuation, self.ast, || {
            StatementSourceTail::expression(&output.right_edge).map(|tail| (statement, tail))
        })
    }
}
