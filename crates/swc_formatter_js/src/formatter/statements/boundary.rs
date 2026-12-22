//! Semicolon ownership between the current statement and the syntax that follows it.

mod head;
mod left_shift;

pub(super) use head::StatementStart;
pub(super) use left_shift::ShiftContinuation;

use swc_next_ecma_ast::{
    Ast, CommentKind, DeclData, Expr, GetSpan, Span, StmtData, TsModuleReferenceData,
    TsTypeNameData, VariableDeclarator,
};
use swc_next_ecma_parser::{TokenReader, TokenTag};

use super::tails::{
    StatementContent, StatementSourcePacket, StatementSuppressionTail, StatementTailRelation,
    VerbatimContent,
};
use super::{
    Formatter, PreparedStatement, StatementItem, StatementMode, StatementPrinting,
    StatementPunctuation, StatementRetention, StatementSequenceKind, StatementSourceLine,
    StatementSourceTerminator,
};
use crate::formatter::expressions::{
    CopiedRawOwner, ExpressionContext, ExpressionOpening, ExpressionOutput, ExpressionPosition,
    ExpressionRightEdge, StringStatement,
};
use crate::formatter::line_layout::LineConstraint;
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
        printing: StatementPrinting,
    },
    Keyword,
}

impl FollowingSyntax {
    fn starts_with_verbatim_angle(self, formatter: &Formatter<'_, '_>) -> bool {
        matches!(self, Self::ExpressionStatement { expression, printing: StatementPrinting::Suppressed, .. }
            if formatter.source(expression.span(formatter.ast)).starts_with('<'))
    }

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
            printing,
        } = self
        else {
            return Ok(false);
        };
        let opens =
            |mode| expression_opens_with(formatter, expression, string_statement, mode, expected);
        // A trailing separator must work for both spellings of a covered successor.
        if printing == StatementPrinting::FlatOrSource && opens(printing.fallback_mode())? {
            return Ok(true);
        }
        opens(printing.preferred_mode())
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

impl StatementPunctuation {
    /// The successor's source head cannot receive the formatter's usual leading guard.
    pub(super) fn before_unformatted(
        self,
        formatter: &Formatter<'_, '_>,
        item: StatementItem,
        next: Option<&PreparedStatement<'_>>,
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

impl PreparedStatement<'_> {
    pub(super) fn preserve_contextual_opening(
        &mut self,
        formatter: &Formatter<'_, '_>,
        previous: StatementItem,
        string_statement: StringStatement,
    ) -> Result<(), FormatError> {
        let ast = formatter.ast;
        let Some(expression) = self.item.expression(ast) else {
            return Ok(());
        };
        let Some(expected) = previous.contextual_successor(ast) else {
            return Ok(());
        };
        let opens =
            |mode| expression_opens_with(formatter, expression, string_statement, mode, expected);
        // A flat candidate and its source fallback must agree about a separator
        // that the preceding statement has already emitted.
        if opens(ContentMode::Formatted).ok() != Some(opens(ContentMode::Verbatim)?) {
            self.printing = StatementPrinting::SourceLine;
        }
        Ok(())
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
    pub(super) current: &'a PreparedStatement<'ast>,
    pub(super) content: StatementMode,
    pub(super) next: Option<&'a PreparedStatement<'ast>>,
    pub(super) after_next: Option<StatementItem>,
    pub(super) sequence_end: u32,
    pub(super) kind: StatementSequenceKind<'ast>,
    pub(super) coverage_end: Option<u32>,
}

pub(super) struct StatementEnding {
    pub(super) punctuation: StatementPunctuation,
    pub(super) continuation: ContinuationBoundary,
    pub(super) source_packet: Option<StatementSourcePacket>,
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
        ) && ending.source_packet.is_none()
            && let Some(separator) = self.range_source_separator(formatter, requested)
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
        if !matches!(self.content, StatementMode::Formatted)
            || self.current.annotation_tail.is_some()
        {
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
                && (formatter.ast.is_ts()
                    || formatter.has_suppression
                    || self.current.annotation_tail.is_some())
                && let Some(expression) = next.item.expression(formatter.ast)
            {
                return Some(FollowingSyntax::ExpressionStatement {
                    expression,
                    string_statement: self.kind.string_statement(),
                    printing: self.following_printing(formatter, next),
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

    fn following_printing(
        &self,
        formatter: &Formatter<'ast, '_>,
        next: &PreparedStatement<'ast>,
    ) -> StatementPrinting {
        next.effective_printing(
            next.has_verbatim_mode(self.current.annotation_tail.as_ref())
                || formatter.has_suppression && self.following_tail_is_verbatim(formatter, next),
            formatter.ast,
        )
    }

    fn following_tail_is_verbatim(
        &self,
        formatter: &Formatter<'ast, '_>,
        next: &PreparedStatement<'ast>,
    ) -> bool {
        let (limit, relation) = self.after_next.map_or(
            (self.sequence_end, StatementTailRelation::Terminal),
            |item| {
                (
                    item.span(formatter.ast).start,
                    StatementTailRelation::Statement,
                )
            },
        );
        formatter
            .prepare_statement_suppression_tail_at(next.item, next.span, limit, relation)
            .is_some_and(|tail| tail.modes.current == ContentMode::Verbatim)
    }

    #[inline]
    fn retains_terminal_separator(&self, formatter: &Formatter<'ast, '_>) -> bool {
        if formatter
            .diagnostic_lines
            .owns_statement_terminator(self.current.span.end)
        {
            return true;
        }
        if self.next.is_some() {
            return false;
        }
        match self.kind {
            StatementSequenceKind::Case {
                retain_last_terminator,
                ..
            } => retain_last_terminator,
            StatementSequenceKind::Program { .. } => false,
            StatementSequenceKind::Block { .. }
            | StatementSequenceKind::Function { .. }
            | StatementSequenceKind::Module
            | StatementSequenceKind::Static { .. } => {
                // The closing brace copies its covered gap from the statement's reported end.
                // Consume the source separator here so that gap begins after the semicolon.
                self.coverage_end
                    .is_some_and(|end| formatter.statement_content_end(self.current.item) < end)
            }
        }
    }

    #[inline(always)]
    pub(super) fn resolve(
        &self,
        formatter: &Formatter<'ast, '_>,
        semicolons: Semicolons,
        source_line: StatementSourceLine,
        flat_source: bool,
        suppression: Option<&StatementSuppressionTail>,
        shift: &mut ShiftContinuation,
    ) -> Result<StatementEnding, FormatError> {
        // Ordinary formatted statements with explicit semicolons need no lookahead.
        if semicolons == Semicolons::Always
            && matches!(self.content, StatementMode::Formatted)
            && source_line.outgoing.is_none()
            && suppression.is_none()
            && self.current.annotation_tail.is_none()
            && !self.retains_terminal_separator(formatter)
        {
            return Ok(StatementEnding {
                punctuation: StatementPunctuation::Canonical(Semicolons::Always),
                continuation: ContinuationBoundary::End,
                source_packet: None,
            });
        }
        self.resolve_source_or_asi(
            formatter,
            semicolons,
            source_line,
            flat_source,
            suppression,
            shift,
        )
    }

    fn resolve_source_or_asi(
        &self,
        formatter: &Formatter<'ast, '_>,
        semicolons: Semicolons,
        source_line: StatementSourceLine,
        flat_source: bool,
        suppression: Option<&StatementSuppressionTail>,
        shift: &mut ShiftContinuation,
    ) -> Result<StatementEnding, FormatError> {
        let mode = self.content.content_mode();
        let source = formatter.statement_source_terminator(self.current.span);
        let source_packet = source_line
            .outgoing
            .map(|(span, kind)| StatementSourcePacket {
                span,
                following: match kind {
                    super::StatementSourceGapKind::Lint => LineConstraint::SameLine,
                    super::StatementSourceGapKind::Coverage => {
                        formatter.source_line_constraint(span.start, span.end)
                    }
                },
            })
            .or_else(|| suppression.and_then(|tail| tail.source_packet));
        let style = if semicolons == Semicolons::Always
            && matches!(
                self.content,
                StatementMode::Verbatim(VerbatimContent::FormattedTerminator(_) | VerbatimContent::UnterminatedSource(_))
            )
            // The preceding source separator can own the ignore packet and this head.
            && self.current.source_gap != Some(LineConstraint::SameLine)
            && source.is_none()
            && self
                .current
                .item
                .preserves_missing_terminator(formatter.ast)
        {
            Semicolons::AsNeeded
        } else {
            semicolons
        };
        let following = self.following_syntax(formatter, style);
        let punctuation = if source_line.owns()
            && (!flat_source || source_line.incoming.is_some() || source_line.outgoing.is_some())
        {
            source.map_or(
                StatementPunctuation::Canonical(Semicolons::AsNeeded),
                StatementPunctuation::Source,
            )
        } else if let Some(source) = source
            && (self.retains_terminal_separator(formatter)
                || source_line.has_coverage_gap()
                    && self.next.is_some_and(|next| {
                        formatter.source_line_breaks(source.start(), next.span.start) == 0
                    }))
        {
            // A leading guard on a counted line parses as the preceding
            // statement's terminator. Keep it beside the covered expression.
            StatementPunctuation::Source(source)
        } else if source_packet.is_some() && !source_line.has_coverage_gap() {
            StatementPunctuation::SourcePacket
        } else if formatter.has_suppression
            && self.controlled_body_terminates_before_ignore(formatter, following)?
        {
            source.map_or(
                StatementPunctuation::Canonical(Semicolons::Always),
                StatementPunctuation::Source,
            )
        } else {
            let retained = if let Some(source) = source
                && (suppression.is_some_and(|tail| tail.terminator.is_some())
                    || self.retains_source_terminator(formatter, mode, following)?)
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
            source_packet,
        })
    }

    fn controlled_body_terminates_before_ignore(
        &self,
        formatter: &Formatter<'ast, '_>,
        following: Option<FollowingSyntax>,
    ) -> Result<bool, FormatError> {
        let Some(
            head @ FollowingSyntax::ExpressionStatement {
                printing: StatementPrinting::Suppressed,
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
    ) -> Result<bool, FormatError> {
        let as_needed = formatter.options.semicolons == Semicolons::AsNeeded;
        if let Some(tail) = &self.current.annotation_tail {
            // A guard after this packet would acquire a new empty-statement owner.
            if tail.suppression.current == ContentMode::Verbatim
                || tail.comments.iter().any(|&comment| {
                    comment.kind == CommentKind::Block
                        && formatter.comment_has_target_annotation(comment)
                })
                || tail.comments.first().is_some_and(|comment| {
                    formatter.source_line_breaks(self.current.span.end, comment.span.start) == 0
                })
            {
                return Ok(true);
            }
            if as_needed
                && let Some(kind) = following
                && kind.needs_asi_guard(formatter)?
            {
                return Ok(true);
            }
        }
        let Some(following) = following.filter(|_| as_needed) else {
            return Ok(false);
        };
        if mode == ContentMode::Verbatim
            && self.current.item.raw_type_terminal(formatter.ast) != RawTypeTerminal::Closed
        {
            return Ok(true);
        }
        // An ignored leading angle must keep its separator outside the copied source.
        Ok(following.starts_with_verbatim_angle(formatter)
            && !self.current.item.closes_type_declaration(formatter.ast))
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
        if self
            .next
            .is_some_and(|next| next.retention == StatementRetention::BoundEmpty)
        {
            // The retained empty statement needs a semicolon of its own.
            return Ok(retained.map_or(
                StatementPunctuation::Canonical(Semicolons::Always),
                StatementPunctuation::Source,
            ));
        }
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
    fn preserves_missing_terminator(self, ast: &Ast<'_>) -> bool {
        // Variable declarations and jump/debugger statements format their own
        // terminator. An ignored export wrapper owns the source of its declaration.
        let Self::Statement(terminal) = self.terminal_statement(ast) else {
            return true;
        };
        match ast.stmt_data(terminal) {
            StmtData::BreakStatement(_)
            | StmtData::ContinueStatement(_)
            | StmtData::DebuggerStatement(_) => false,
            StmtData::Declaration(decl) => {
                !matches!(ast.decl_data(decl), DeclData::VariableDeclaration(_))
            }
            _ => true,
        }
    }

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
        if self.has_suppression
            && let Some(source) = self.statement_source_terminator(span)
            && self.source_content_mode(Span::new(content_end, source.start()))
                == ContentMode::Verbatim
        {
            return StatementPunctuation::Source(source);
        }
        let Some((item, boundary)) = following else {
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
