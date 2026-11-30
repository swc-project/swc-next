//! Basic statement bodies and their enclosing source boundaries.

mod boundary;
mod control_flow;
mod declarations;
mod enums;
mod functions;
mod modules;
mod namespaces;
mod typescript_modules;
pub(in crate::formatter) use self::declarations::DeclarationKeyword;
mod tails;

pub(in crate::formatter) use self::boundary::StatementSourceTail;
use self::boundary::{ContinuationBoundary, FollowingSyntax, StatementEnding, StatementGap};
use self::tails::{StatementContent, StatementTailModes, StatementTailRelation, VerbatimContent};

use swc_next_ecma_ast::{
    Ast, BlockStatement, Comment, CommentKind, Decl, DeclData, Directive, EmptyStatement,
    ExportDefaultDeclarationKindData, Expr, ExprData, FunctionBody, GetSpan, Span, StaticBlock,
    Stmt, StmtData, SubRange, TsModuleBlock, TsType,
};

use super::Formatter;
use super::comments::{
    CommentBinding, CommentRoles, CommentRunLayout, ExpressionTail, NodeHead,
    StatementCommentBoundary, StatementTerminatorPlacement,
};
use super::decorators::StatementDecorators;
use super::expressions::assignment::{DeferredOperatorTail, OperatorTailDestination};
use super::expressions::{
    ExpressionContext, ExpressionPosition, ExpressionStart, StringStatement, TailBoundary,
};
use super::line_layout::{FlatSeparator, LineConstraint};
use super::literals::StringContext;
use super::source::is_source_whitespace;
use super::suppression::ContentMode;
use crate::{FormatError, Semicolons, document::Writer};

#[derive(Clone, Copy)]
pub(super) enum StatementSequenceKind<'ast> {
    Program {
        hashbang_end: Option<u32>,
        has_source_items: bool,
        header_barrier: Option<Span>,
    },
    Block {
        incoming: Option<IncomingStatement>,
        leading: StatementBodyLeading<'ast>,
    },
    Function {
        incoming: Option<IncomingStatement>,
        leading: StatementBodyLeading<'ast>,
    },
    Module,
    Static {
        incoming: Option<IncomingStatement>,
    },
    Case {
        leading: StatementBodyLeading<'ast>,
        incoming: Option<CaseIncoming>,
        retain_last_terminator: bool,
        has_following: bool,
    },
}

/// A claimed ordinary packet transferred to its actual statement body.
#[derive(Clone, Copy)]
pub(super) struct StatementBodyLeading<'ast> {
    comments: &'ast [Comment],
    target: Option<Stmt>,
}

impl<'ast> StatementBodyLeading<'ast> {
    pub(super) fn new(comments: &'ast [Comment], target: Option<Stmt>) -> Self {
        Self { comments, target }
    }

    pub(super) fn empty() -> Self {
        Self {
            comments: &[],
            target: None,
        }
    }

    pub(super) fn comments(&self) -> &'ast [Comment] {
        self.comments
    }

    pub(super) fn take_for(&mut self, statement: Stmt) -> &'ast [Comment] {
        if self.target == Some(statement) {
            std::mem::take(&mut self.comments)
        } else {
            &[]
        }
    }

    pub(super) fn take_dangling(&mut self) -> &'ast [Comment] {
        if self.target.is_none() {
            std::mem::take(&mut self.comments)
        } else {
            &[]
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct IncomingStatement {
    pub(super) span: Span,
    pub(super) mode: ContentMode,
}

#[derive(Clone, Copy)]
pub(super) enum CaseIncoming {
    Statement(IncomingStatement),
    Block {
        block: BlockStatement,
        incoming: IncomingStatement,
    },
}

#[derive(Clone, Copy)]
pub(super) enum EmptyBlock {
    Compact,
    Expanded,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DirectivePrologue {
    Open,
    Closed,
}

impl DirectivePrologue {
    /// The parser distinguishes source directives from ordinary string statements.
    /// Only omitted empty statements can expose an ordinary string to the prologue.
    fn before(&mut self, item: StatementItem, retention: StatementRetention) -> Self {
        let before = *self;
        if matches!(item, StatementItem::Statement(_)) && retention != StatementRetention::OmitEmpty
        {
            *self = Self::Closed;
        }
        before
    }

    fn needs_barrier(self, item: StatementItem, mode: ContentMode, ast: &Ast<'_>) -> bool {
        mode == ContentMode::Verbatim
            && self == Self::Open
            && matches!(item, StatementItem::Statement(node)
                if matches!(ast.stmt_data(node), StmtData::ExpressionStatement(node)
                    if matches!(ast.expr_data(node.expression(ast)), ExprData::StringLiteral(_))))
    }
}

/// Layout supplied by the real parent without bypassing statement ownership.
#[derive(Clone, Copy)]
struct StatementLayout {
    start: ExpressionStart,
    string_statement: StringStatement,
    empty_block: EmptyBlock,
    control_header: Option<Span>,
    source_candidate: ContinuationBoundary,
    operator_tail_destination: OperatorTailDestination,
}

pub(super) struct StatementSequence {
    pub(super) has_content: bool,
    end: u32,
    closing_gap: Option<LineConstraint>,
    dangling_line: Option<Comment>,
}

#[derive(Clone, Copy)]
pub(super) enum StatementItem {
    Directive(Directive),
    Statement(Stmt),
}

#[derive(Clone, Copy)]
enum ExpressionOrType {
    Expression(Expr),
    Type(TsType),
}

enum BodySource<'ast> {
    Module(TsModuleBlock),
    Block {
        node: BlockStatement,
        incoming: Option<IncomingStatement>,
        leading: StatementBodyLeading<'ast>,
        empty: EmptyBlock,
        control_header: Option<Span>,
    },
    Function(
        FunctionBody,
        Option<IncomingStatement>,
        StatementBodyLeading<'ast>,
        FunctionBodyLayout,
    ),
    Static {
        body: StaticBlock,
        span: Span,
        incoming: Option<IncomingStatement>,
    },
}

pub(super) struct FunctionBodyLayout {
    parameter_lint_owner: Option<Span>,
    pub(super) braces: Option<BracedBodyLayout>,
}

impl FunctionBodyLayout {
    pub(super) fn after_parameters(parameter_lint_owner: Option<Span>) -> Self {
        Self {
            parameter_lint_owner,
            braces: None,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum BracedBodyLayout {
    Verbatim,
    Empty(LineConstraint),
    Nonempty(LineConstraint),
}

struct StatementAnnotationTail<'ast> {
    comments: &'ast [Comment],
    end: u32,
    suppression: StatementTailModes,
    following_gap: Option<LineConstraint>,
}

#[derive(Clone, Copy)]
struct OmittedStatementTail<'ast> {
    comments: &'ast [Comment],
    binding: CommentBinding,
    source_gap: Span,
    has_following_comments: bool,
}

#[derive(Clone, Copy, Default)]
struct StatementSourceLine {
    incoming: Option<StatementSourceGapKind>,
    outgoing: Option<(Span, StatementSourceGapKind)>,
    mode: StatementSourceLineMode,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum StatementSourceLineMode {
    #[default]
    Formatted,
    WholeLintLine,
    PartialLintLine,
    Coverage,
}

#[derive(Clone, Copy)]
enum StatementSourceGapKind {
    Lint,
    Coverage,
}

impl StatementSourceLine {
    fn owns(&self) -> bool {
        self.mode != StatementSourceLineMode::Formatted
    }

    fn follows_lint_line(&self) -> bool {
        matches!(self.incoming, Some(StatementSourceGapKind::Lint))
    }

    fn has_coverage_gap(&self) -> bool {
        matches!(self.outgoing, Some((_, StatementSourceGapKind::Coverage)))
    }

    fn coverage_retains_empty(&self) -> bool {
        self.mode == StatementSourceLineMode::Coverage
            || matches!(self.incoming, Some(StatementSourceGapKind::Coverage))
            || self.has_coverage_gap()
    }
}

#[derive(Clone, Copy)]
struct StatementLineSources<'coverage> {
    lint: bool,
    coverage: &'coverage [Span],
}

#[derive(Clone, Copy)]
struct StatementPreparation<'coverage> {
    end: u32,
    /// Source relationship for the most recently prepared pending item.
    source_line: StatementSourceLine,
    line_sources: Option<StatementLineSources<'coverage>>,
    header_barrier: Option<Span>,
    prologue: DirectivePrologue,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatementRetention {
    Keep,
    BoundEmpty,
    OmitEmpty,
}

struct PreparedStatement<'ast> {
    item: StatementItem,
    span: Span,
    decorators: Option<StatementDecorators>,
    mode: ContentMode,
    source_gap: Option<LineConstraint>,
    annotation_tail: Option<StatementAnnotationTail<'ast>>,
    retention: StatementRetention,
    prologue: DirectivePrologue,
}

impl PreparedStatement<'_> {
    fn has_verbatim_mode(&self, previous_tail: Option<&StatementAnnotationTail<'_>>) -> bool {
        self.mode == ContentMode::Verbatim
            || previous_tail.is_some_and(|tail| tail.suppression.following == ContentMode::Verbatim)
            || self
                .annotation_tail
                .as_ref()
                .is_some_and(|tail| tail.suppression.current == ContentMode::Verbatim)
    }

    fn needs_suppression_frontier(
        &self,
        ast: &Ast<'_>,
        previous_tail: Option<&StatementAnnotationTail<'_>>,
    ) -> bool {
        let StatementItem::Statement(node) = self.item else {
            return false;
        };
        if self.has_verbatim_mode(previous_tail) {
            return false;
        }
        match ast.stmt_data(node) {
            StmtData::ExpressionStatement(_) => true,
            StmtData::Declaration(node) if ast.is_ts() => {
                matches!(ast.decl_data(node), DeclData::VariableDeclaration(_))
            }
            _ => false,
        }
    }
}

enum StatementMode {
    Formatted,
    Verbatim(VerbatimContent),
    SourceLine,
}

fn statement_body_has_items(
    ast: &Ast<'_>,
    directives: Option<SubRange<Directive>>,
    body: SubRange<Stmt>,
) -> bool {
    directives.is_some_and(|directives| !directives.is_empty())
        || body
            .iter()
            .any(|id| StatementItem::Statement(ast.get_node_in_sub_range(id)).is_nonempty(ast))
}

impl StatementItem {
    fn empty(self, ast: &Ast<'_>) -> Option<EmptyStatement> {
        match self {
            Self::Statement(node) => match ast.stmt_data(node) {
                StmtData::EmptyStatement(empty) => Some(empty),
                _ => None,
            },
            Self::Directive(_) => None,
        }
    }

    fn is_nonempty(self, ast: &Ast<'_>) -> bool {
        !matches!(self, Self::Statement(statement) if matches!(ast.stmt_data(statement), StmtData::EmptyStatement(_)))
    }

    fn declaration(self, ast: &Ast<'_>) -> Option<Decl> {
        let Self::Statement(statement) = self else {
            return None;
        };
        match ast.stmt_data(statement) {
            StmtData::Declaration(node) => Some(node),
            StmtData::ExportNamedDeclaration(node) => node.declaration(ast),
            StmtData::ExportDefaultDeclaration(node) => {
                match ast.export_default_declaration_kind_data(node.declaration(ast)) {
                    ExportDefaultDeclarationKindData::Function(node) => Some(Decl::Function(node)),
                    ExportDefaultDeclarationKindData::Class(node) => Some(Decl::Class(node)),
                    ExportDefaultDeclarationKindData::TsFunction(node) => {
                        Some(Decl::TsFunction(node))
                    }
                    ExportDefaultDeclarationKindData::TsInterfaceDeclaration(node) => {
                        Some(Decl::TsInterfaceDeclaration(node))
                    }
                    ExportDefaultDeclarationKindData::Expr(_) => None,
                }
            }
            _ => None,
        }
    }

    fn closes_type_declaration(self, ast: &Ast<'_>) -> bool {
        self.declaration(ast).is_some_and(|declaration| {
            matches!(
                ast.decl_data(declaration),
                DeclData::TsFunction(_)
                    | DeclData::TsTypeAliasDeclaration(_)
                    | DeclData::TsInterfaceDeclaration(_)
                    | DeclData::TsModuleDeclaration(_)
                    | DeclData::TsGlobalDeclaration(_)
                    | DeclData::TsImportEqualsDeclaration(_)
                    | DeclData::TsEnumDeclaration(_)
            )
        }) || matches!(self, Self::Statement(node)
            if matches!(ast.stmt_data(node), StmtData::TsNamespaceExportDeclaration(_)))
    }

    fn needs_terminator_before_block(mut self, ast: &Ast<'_>) -> bool {
        while let Self::Statement(statement) = self
            && let StmtData::LabeledStatement(label) = ast.stmt_data(statement)
        {
            self = Self::Statement(label.body(ast));
        }
        let Some(declaration) = self.declaration(ast) else {
            return false;
        };
        match ast.decl_data(declaration) {
            DeclData::TsFunction(_) => true,
            DeclData::TsModuleDeclaration(module) => module.body(ast).is_none(),
            _ => false,
        }
    }

    fn bare_identifier<'a>(self, ast: &Ast<'a>) -> Option<&'a str> {
        let Self::Statement(statement) = self else {
            return None;
        };
        let StmtData::ExpressionStatement(statement) = ast.stmt_data(statement) else {
            return None;
        };
        let mut expression = statement.expression(ast);
        loop {
            match ast.expr_data(expression) {
                ExprData::ParenthesizedExpression(node) => expression = node.expression(ast),
                ExprData::IdentifierReference(node) => {
                    return Some(ast.get_utf8(node.name(ast)));
                }
                _ => return None,
            }
        }
    }

    fn has_open_type_tail(self, ast: &Ast<'_>) -> bool {
        let Some(declaration) = self.declaration(ast) else {
            return false;
        };
        let annotation = match ast.decl_data(declaration) {
            DeclData::TsTypeAliasDeclaration(node) => Some(node.type_annotation(ast)),
            DeclData::VariableDeclaration(node) => node.declarators(ast).last().and_then(|id| {
                let node = ast.get_node_in_sub_range(id);
                if node.init(ast).is_some() {
                    return None;
                }
                node.type_annotation(ast)
                    .map(|annotation| annotation.type_annotation(ast))
            }),
            DeclData::TsFunction(node) => node
                .return_type(ast)
                .map(|annotation| annotation.type_annotation(ast)),
            _ => None,
        };
        annotation.is_some_and(|node| super::types::type_requires_terminator(node, ast))
    }

    /// The terminal grammar of the selected raw statement or declaration.
    fn raw_type_terminal(self, ast: &Ast<'_>) -> super::types::RawTypeTerminal {
        self.tail_type(ast, false)
            .map_or(super::types::RawTypeTerminal::Closed, |node| {
                super::types::raw_type_terminal(node, ast)
            })
    }

    fn tail_type(self, ast: &Ast<'_>, unwrap_pairs: bool) -> Option<TsType> {
        match self.tail_syntax(ast)? {
            ExpressionOrType::Expression(expression) => {
                super::expressions::raw_tail::expression_tail_type(expression, ast, unwrap_pairs)
            }
            ExpressionOrType::Type(node) => Some(node),
        }
    }

    fn terminal_statement(mut self, ast: &Ast<'_>) -> Self {
        // Only the final unbraced body reaches the enclosing statement boundary.
        while let Self::Statement(statement) = self {
            let next = match ast.stmt_data(statement) {
                StmtData::IfStatement(node) => {
                    Some(node.alternate(ast).unwrap_or_else(|| node.consequent(ast)))
                }
                StmtData::WhileStatement(node) => Some(node.body(ast)),
                StmtData::ForStatement(node) => Some(node.body(ast)),
                StmtData::ForInStatement(node) => Some(node.body(ast)),
                StmtData::ForOfStatement(node) => Some(node.body(ast)),
                StmtData::WithStatement(node) => Some(node.body(ast)),
                StmtData::LabeledStatement(node) => Some(node.body(ast)),
                _ => None,
            };
            let Some(next) = next else {
                break;
            };
            self = Self::Statement(next);
        }
        self
    }

    fn is_do_while(self, ast: &Ast<'_>) -> bool {
        matches!(self, Self::Statement(node) if matches!(ast.stmt_data(node), StmtData::DoWhileStatement(_)))
    }

    fn tail_syntax(self, ast: &Ast<'_>) -> Option<ExpressionOrType> {
        let terminal = self.terminal_statement(ast);
        if let Self::Statement(statement) = terminal {
            let expression = match ast.stmt_data(statement) {
                StmtData::ExpressionStatement(node) => Some(node.expression(ast)),
                StmtData::ReturnStatement(node) => node.argument(ast),
                StmtData::ThrowStatement(node) => Some(node.argument(ast)),
                StmtData::TsExportAssignment(node) => Some(node.expression(ast)),
                StmtData::ExportDefaultDeclaration(node) => {
                    match ast.export_default_declaration_kind_data(node.declaration(ast)) {
                        ExportDefaultDeclarationKindData::Expr(expression) => Some(expression),
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some(expression) = expression {
                return Some(ExpressionOrType::Expression(expression));
            }
        }
        match ast.decl_data(terminal.declaration(ast)?) {
            DeclData::TsTypeAliasDeclaration(node) => {
                Some(ExpressionOrType::Type(node.type_annotation(ast)))
            }
            DeclData::VariableDeclaration(node) => {
                let last = node.declarators(ast).last()?;
                let declarator = ast.get_node_in_sub_range(last);
                if let Some(initializer) = declarator.init(ast) {
                    return Some(ExpressionOrType::Expression(initializer));
                }
                declarator
                    .type_annotation(ast)
                    .map(|annotation| ExpressionOrType::Type(annotation.type_annotation(ast)))
            }
            DeclData::TsFunction(node) => node
                .return_type(ast)
                .map(|annotation| ExpressionOrType::Type(annotation.type_annotation(ast))),
            _ => None,
        }
    }

    fn span(self, ast: &Ast<'_>) -> Span {
        match self {
            Self::Directive(node) => node.span(ast),
            Self::Statement(node) => node.span(ast),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct StatementSourceTerminator {
    start: u32,
}

impl StatementSourceTerminator {
    pub(in crate::formatter) fn start(self) -> u32 {
        self.start
    }
}

#[derive(Clone, Copy)]
enum StatementPunctuation {
    Canonical(Semicolons),
    Source(StatementSourceTerminator),
    SourcePacket,
}

impl StatementPunctuation {
    fn operator_tail_destination(self) -> OperatorTailDestination {
        match self {
            Self::Canonical(_) => OperatorTailDestination::Terminator,
            Self::Source(_) | Self::SourcePacket => OperatorTailDestination::Local,
        }
    }

    fn tail_boundary(self) -> TailBoundary {
        match self {
            Self::Canonical(Semicolons::Always) => TailBoundary::Separated,
            _ => TailBoundary::Adjacent,
        }
    }
}

#[derive(Clone, Copy)]
enum StatementBoundary {
    /// The program already emitted this prefix's literal terminating line.
    Hashbang {
        end: u32,
    },
    Semicolon {
        end: u32,
        terminator: u32,
    },
    /// A printed source separator has already consumed the following head's guard.
    SourceTerminator {
        end: u32,
        terminator: u32,
    },
    SourceEnd {
        end: u32,
        has_terminator: bool,
    },
    /// Grammar closes the statement before the following token.
    GrammarEnd {
        end: u32,
        has_terminator: bool,
    },
}

/// A compound statement forwards a pending run beyond its own layout group.
/// Source terminators consume their bound run before returning this result.
struct PrintedStatement<'ast> {
    boundary: StatementBoundary,
    pending: Option<ExpressionTail<'ast>>,
    operator_tail: Option<&'ast DeferredOperatorTail<'ast>>,
}

impl PrintedStatement<'_> {
    /// An enclosing source gap or annotation packet owns the tail after this point.
    fn retain_pending_before(&mut self, end: u32) {
        if let Some(tail) = &mut self.pending {
            let count = tail
                .comments
                .partition_point(|comment| comment.span.end <= end);
            tail.comments = &tail.comments[..count];
            if tail.comments.is_empty() {
                self.pending = None;
            }
        }
    }
}

impl From<StatementBoundary> for PrintedStatement<'_> {
    fn from(boundary: StatementBoundary) -> Self {
        Self {
            boundary,
            pending: None,
            operator_tail: None,
        }
    }
}

impl StatementBoundary {
    fn end(self) -> u32 {
        match self {
            Self::Hashbang { end }
            | Self::Semicolon { end, .. }
            | Self::SourceTerminator { end, .. }
            | Self::SourceEnd { end, .. }
            | Self::GrammarEnd { end, .. } => end,
        }
    }

    fn has_terminator(self) -> bool {
        match self {
            Self::Hashbang { .. } | Self::Semicolon { .. } | Self::SourceTerminator { .. } => true,
            Self::SourceEnd { has_terminator, .. } | Self::GrammarEnd { has_terminator, .. } => {
                has_terminator
            }
        }
    }

    fn comment_terminator_placement(self) -> StatementTerminatorPlacement {
        if self.has_terminator() {
            StatementTerminatorPlacement::BeforeTail
        } else {
            StatementTerminatorPlacement::Adjacent
        }
    }

    fn guards_expression(self) -> bool {
        // An empty body's semicolon does not consume the next printed head's guard.
        // Source packets and grammar-closed statements guard the next head.
        matches!(
            self,
            Self::GrammarEnd { .. }
                | Self::SourceTerminator { .. }
                | Self::SourceEnd {
                    has_terminator: true,
                    ..
                }
        )
    }

    fn with_end(self, end: u32) -> Self {
        match self {
            Self::Hashbang { .. } => Self::Hashbang { end },
            Self::Semicolon { terminator, .. } => Self::Semicolon { end, terminator },
            Self::SourceTerminator { terminator, .. } => Self::SourceTerminator { end, terminator },
            Self::SourceEnd { has_terminator, .. } => Self::SourceEnd {
                end,
                has_terminator,
            },
            Self::GrammarEnd { has_terminator, .. } => Self::GrammarEnd {
                end,
                has_terminator,
            },
        }
    }

    fn grammar_end(self) -> Self {
        match self {
            Self::SourceEnd {
                end,
                has_terminator,
            } => Self::GrammarEnd {
                end,
                has_terminator,
            },
            boundary => boundary,
        }
    }

    fn with_source_packet(self, end: u32) -> Self {
        match self {
            Self::GrammarEnd { .. } => Self::GrammarEnd {
                end,
                has_terminator: true,
            },
            _ => Self::SourceEnd {
                end,
                has_terminator: true,
            },
        }
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_statement_sequence(
        &mut self,
        mut statements: std::iter::Peekable<impl Iterator<Item = StatementItem> + Clone>,
        span: Span,
        kind: StatementSequenceKind<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<StatementSequence, FormatError> {
        let has_lint_lines = statements.peek().is_some() && self.lint_line_intersects(span);
        self.format_statement_sequence_with_lines(
            statements,
            span,
            kind,
            has_lint_lines,
            &[],
            writer,
        )
    }

    fn format_statement_sequence_with_lines(
        &mut self,
        mut statements: std::iter::Peekable<impl Iterator<Item = StatementItem> + Clone>,
        span: Span,
        kind: StatementSequenceKind<'ast>,
        has_lint_lines: bool,
        coverage: &[Span],
        writer: &mut Writer<'ast>,
    ) -> Result<StatementSequence, FormatError> {
        let ast = self.ast;
        let incoming = match kind {
            StatementSequenceKind::Block { incoming, .. }
            | StatementSequenceKind::Function { incoming, .. }
            | StatementSequenceKind::Static { incoming } => incoming,
            StatementSequenceKind::Case {
                incoming: Some(CaseIncoming::Statement(incoming)),
                ..
            } => Some(incoming),
            _ => None,
        };
        let mut body_leading = match kind {
            StatementSequenceKind::Block { leading, .. }
            | StatementSequenceKind::Function { leading, .. }
            | StatementSequenceKind::Case { leading, .. } => leading,
            _ => StatementBodyLeading::empty(),
        };
        let hashbang_end = match kind {
            StatementSequenceKind::Program { hashbang_end, .. } => hashbang_end,
            _ => None,
        };
        let mut previous = hashbang_end.map(|end| StatementBoundary::Hashbang { end });
        let as_needed = self.options.semicolons == Semicolons::AsNeeded;
        let check_shifts = ast.is_ts() && as_needed;
        let mut shift = boundary::ShiftContinuation::default();
        let mut closing_gap = None;
        let header_barrier = match kind {
            StatementSequenceKind::Program { header_barrier, .. } => header_barrier,
            _ => None,
        };
        let string_statement = kind.string_statement();
        let prologue = match kind {
            StatementSequenceKind::Program { .. }
            | StatementSequenceKind::Function { .. }
            | StatementSequenceKind::Module => DirectivePrologue::Open,
            _ => DirectivePrologue::Closed,
        };
        let mut first_statement = true;
        let mut previous_span_end = hashbang_end.unwrap_or(span.start);
        let mut previous_omitted: Option<OmittedStatementTail<'ast>> = None;
        let mut preparation = StatementPreparation {
            end: hashbang_end.unwrap_or(span.start),
            source_line: StatementSourceLine::default(),
            line_sources: (has_lint_lines || !coverage.is_empty()).then_some(
                StatementLineSources {
                    lint: has_lint_lines,
                    coverage,
                },
            ),
            header_barrier,
            prologue,
        };
        let mut pending = statements.next().map(|item| {
            self.prepare_sequence_statement(
                item,
                statements.peek().copied(),
                incoming,
                &mut preparation,
            )
        });
        while let Some(prepared) = pending {
            let source_line = preparation.source_line;
            pending = statements.next().map(|item| {
                self.prepare_sequence_statement(
                    item,
                    statements.peek().copied(),
                    incoming,
                    &mut preparation,
                )
            });
            if prepared.retention == StatementRetention::OmitEmpty {
                continue;
            }
            let PreparedStatement {
                item: statement,
                span: statement_span,
                decorators,
                mode: source_mode,
                source_gap,
                ref annotation_tail,
                prologue,
                ..
            } = prepared;
            let leading_gap = Span::new(
                previous.map_or(span.start, StatementBoundary::end),
                statement_span.start,
            );
            let leading_mode = self.source_content_mode(leading_gap);
            let mut omitted: Option<Span> = None;
            while let Some(next) = pending.as_ref() {
                if next.retention != StatementRetention::OmitEmpty {
                    break;
                }
                let empty = next.span;
                omitted = Some(Span::new(
                    omitted.map_or(empty.start, |span| span.start),
                    empty.end,
                ));
                pending = statements.next().map(|item| {
                    self.prepare_sequence_statement(
                        item,
                        statements.peek().copied(),
                        incoming,
                        &mut preparation,
                    )
                });
            }
            let following = pending.as_ref().map(|next| next.span.start);
            let omitted = omitted.map(|statements| {
                self.prepare_omitted_statement_tail(
                    statement_span.end,
                    statements,
                    following,
                    span.end,
                )
            });
            let suppression_tail = if self.has_suppression {
                let limit = following.unwrap_or(span.end);
                let relation = if following.is_some() {
                    StatementTailRelation::Statement
                } else {
                    StatementTailRelation::Terminal
                };
                self.prepare_statement_suppression_tail_at(
                    statement,
                    statement_span,
                    limit,
                    relation,
                )
            } else {
                None
            };
            if let Some(tail) = suppression_tail.as_ref()
                && let Some(next) = pending.as_mut()
            {
                if tail.modes.following == ContentMode::Verbatim {
                    next.mode = ContentMode::Verbatim;
                    next.source_gap = tail.following_gap;
                }
                if tail.source_packet.is_some() && source_line.outgoing.is_none() {
                    // This source gap retains an empty statement between two ignore targets.
                    next.prologue = DirectivePrologue::Closed;
                }
            }
            let protected = source_mode == ContentMode::Verbatim
                || leading_mode == ContentMode::Verbatim
                || annotation_tail
                    .as_ref()
                    .is_some_and(|tail| tail.suppression.current == ContentMode::Verbatim)
                || suppression_tail
                    .as_ref()
                    .is_some_and(|tail| tail.modes.current == ContentMode::Verbatim);
            let mode = if source_line.owns() || protected {
                ContentMode::Verbatim
            } else {
                ContentMode::Formatted
            };
            let flat_source = source_line.mode == StatementSourceLineMode::WholeLintLine
                && !protected
                && !prologue.needs_barrier(statement, mode, ast);
            if check_shifts && previous.is_some_and(StatementBoundary::has_terminator) {
                shift = boundary::ShiftContinuation::default();
            }
            let mut after_next = statements.peek().copied();
            if as_needed
                && self.has_suppression
                && after_next.is_some_and(|item| item.empty(ast).is_some())
                && pending.as_ref().is_some_and(|next| {
                    next.needs_suppression_frontier(ast, prepared.annotation_tail.as_ref())
                })
            {
                // The following statement's suppression tail extends past omitted empty owners.
                after_next = self.next_retained_statement(statements.clone(), preparation);
            }
            let StatementEnding {
                punctuation,
                continuation: source_candidate,
                source_packet,
            } = StatementGap {
                current: &prepared,
                next: pending.as_ref(),
                after_next,
                sequence_end: span.end,
                kind,
            }
            .resolve(
                self,
                mode,
                source_line,
                flat_source,
                suppression_tail.as_ref(),
                &mut shift,
            )?;
            if mode == ContentMode::Verbatim
                && statement.empty(ast).is_some()
                && (protected || source_line.mode != StatementSourceLineMode::Coverage)
                && let Some(next) = pending.as_mut()
            {
                // Ignore targets skip empty owners even when an annotation retains one.
                next.mode = ContentMode::Verbatim;
            }
            let leading = self.comments.claim_between(leading_gap)?;
            let next_start = leading
                .first()
                .map_or(statement_span.start, |comment| comment.span.start);
            let preceding = previous.map(|boundary| {
                let constraint =
                    source_gap.unwrap_or_else(|| self.line_constraint(boundary.end(), next_start));
                (boundary, constraint)
            });
            let start = boundary::StatementStart::resolve(
                self,
                preceding,
                source_line,
                first_statement.then_some(&kind),
                &prepared,
                mode,
                leading,
            )?;
            let expression_start = start.expression;
            if let Some((boundary, constraint)) = preceding {
                if start.terminate_previous {
                    writer.text(";");
                }
                let separator = if matches!(boundary, StatementBoundary::Semicolon { end, terminator } | StatementBoundary::SourceTerminator { end, terminator } if end == terminator + 1)
                {
                    FlatSeparator::Empty
                } else {
                    FlatSeparator::Space
                };
                if !matches!(boundary, StatementBoundary::Hashbang { .. })
                    && source_line.incoming.is_none()
                {
                    constraint.write(writer, separator, Writer::hard_line);
                }
                if constraint == LineConstraint::Unconstrained {
                    let empty_line = if let Some(tail) = previous_omitted {
                        self.next_line_is_empty(tail.source_gap.start, tail.source_gap.end)
                    } else {
                        let gap_start = previous_span_end.max(boundary.end());
                        let before_separator = boundary.end() < gap_start
                            && self.next_line_is_empty(boundary.end(), gap_start.min(next_start));
                        // A leading comment inside the previous statement prints before
                        // its following gap; do not project that gap ahead of the comment.
                        let after_separator = gap_start < next_start
                            && self.next_line_is_empty(gap_start, next_start);
                        before_separator || after_separator
                    };
                    if empty_line {
                        writer.hard_line();
                    }
                }
            }
            let transferred = match statement {
                StatementItem::Statement(node) => body_leading.take_for(node),
                StatementItem::Directive(_) => &[],
            };
            if !transferred.is_empty() {
                self.format_comment_run(
                    transferred,
                    CommentRunLayout::Leading(statement_span.start),
                    writer,
                )?;
            }
            let (header, leading) = leading.split_at(start.header_prefix);
            if let Some(first) = leading.first()
                && !header.is_empty()
            {
                self.format_node_head(
                    NodeHead {
                        comments: header,
                        content_start: first.span.start,
                        layout: CommentRunLayout::Source,
                        gap_end: Some(first.span.start),
                    },
                    ExpressionStart::None,
                    None,
                    writer,
                )?;
            }
            let head = NodeHead {
                comments: leading,
                content_start: statement_span.start,
                layout: if previous.is_some()
                    && leading
                        .first()
                        .is_some_and(|comment| comment.span.start < previous_span_end)
                {
                    CommentRunLayout::SourceProjected(previous_span_end)
                } else {
                    CommentRunLayout::Source
                },
                gap_end: leading.last().map(|_| statement_span.start),
            };
            let mut printed = match statement {
                StatementItem::Directive(_) if source_line.owns() => {
                    self.format_node_head(head, expression_start, None, writer)?;
                    self.format_verbatim(statement_span, writer)?;
                    StatementBoundary::SourceEnd {
                        end: statement_span.end,
                        has_terminator: self.statement_source_terminator(statement_span).is_some(),
                    }
                    .into()
                }
                StatementItem::Directive(directive) => {
                    self.format_node_head(head, expression_start, None, writer)?;
                    let expression = directive.expression(ast);
                    if mode == ContentMode::Verbatim {
                        self.format_verbatim(expression.span(ast), writer)?;
                    } else {
                        self.format_string_literal(expression, StringContext::Directive, writer);
                    }
                    self.finish_statement(expression.span(ast).end, None, punctuation, writer)?
                }
                StatementItem::Statement(statement) => {
                    let braced_body = if (!coverage.is_empty()
                        || first_statement && matches!(kind, StatementSequenceKind::Case { .. }))
                        && mode == ContentMode::Formatted
                        && let StmtData::BlockStatement(block) = ast.stmt_data(statement)
                    {
                        let block_coverage = statement_coverage_in(coverage, block.span(ast));
                        let (incoming, has_leading) = match kind {
                            StatementSequenceKind::Case { incoming, .. } if first_statement => {
                                let incoming = match incoming {
                                    Some(CaseIncoming::Block {
                                        block: target,
                                        incoming,
                                    }) if target == block => Some(incoming),
                                    _ => None,
                                };
                                (incoming, !body_leading.comments().is_empty())
                            }
                            _ => (None, false),
                        };
                        if incoming.is_some() || has_leading || !block_coverage.is_empty() {
                            Some((block, incoming, has_leading, block_coverage))
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some((block, incoming, has_leading, coverage)) = braced_body {
                        self.format_node_head(head, expression_start, None, writer)?;
                        // The case has already claimed this packet; the actual
                        // braced body consumes it at its typed statement target.
                        self.format_braced_body(
                            BodySource::Block {
                                node: block,
                                incoming,
                                leading: if has_leading {
                                    std::mem::replace(
                                        &mut body_leading,
                                        StatementBodyLeading::empty(),
                                    )
                                } else {
                                    StatementBodyLeading::empty()
                                },
                                empty: EmptyBlock::Expanded,
                                control_header: None,
                            },
                            mode,
                            coverage,
                            writer,
                        )?;
                        StatementBoundary::SourceEnd {
                            end: block.span(ast).end,
                            has_terminator: false,
                        }
                        .into()
                    } else {
                        let content = if source_line.owns() {
                            StatementMode::SourceLine
                        } else if mode == ContentMode::Verbatim {
                            let content = suppression_tail.as_ref().map_or_else(
                                || self.statement_content(StatementItem::Statement(statement)),
                                |tail| tail.content,
                            );
                            StatementMode::Verbatim(self.verbatim_statement_content(
                                StatementItem::Statement(statement),
                                content,
                            ))
                        } else {
                            StatementMode::Formatted
                        };
                        let layout = StatementLayout {
                            start: expression_start,
                            string_statement,
                            empty_block: EmptyBlock::Expanded,
                            control_header: None,
                            source_candidate,
                            operator_tail_destination: if source_packet.is_none()
                                && annotation_tail.is_none()
                            {
                                punctuation.operator_tail_destination()
                            } else {
                                OperatorTailDestination::Local
                            },
                        };
                        if flat_source {
                            self.format_flat_source_statement(
                                statement,
                                statement_span,
                                decorators,
                                layout,
                                head,
                                punctuation,
                                writer,
                            )?
                        } else {
                            self.format_prepared_statement(
                                statement,
                                statement_span,
                                decorators,
                                layout,
                                content,
                                head,
                                punctuation,
                                writer,
                            )?
                        }
                    }
                }
            };
            let tail_limit = if source_packet.is_none()
                && let Some(first) = annotation_tail
                    .as_ref()
                    .and_then(|tail| tail.comments.first())
            {
                first.span.start
            } else {
                following.unwrap_or(span.end)
            };
            printed.retain_pending_before(tail_limit);
            let operator_tail = printed.operator_tail;
            let (mut boundary, pending_tail) =
                if source_packet.is_some() || annotation_tail.is_some() {
                    (self.flush_statement_tail(printed, writer)?, None)
                } else {
                    (printed.boundary, printed.pending)
                };
            first_statement = false;
            let trailing_start = if let Some(packet) = source_packet {
                let start = packet.span.start.max(boundary.end());
                let gap = Span::new(start, packet.span.end);
                if source_line.has_coverage_gap() {
                    self.format_covered_statement_gap(gap, writer)?;
                } else {
                    self.format_verbatim(gap, writer)?;
                }
                if let Some(next) = pending.as_mut() {
                    next.source_gap = Some(packet.following);
                }
                boundary = if source_line.has_coverage_gap() {
                    boundary.with_end(packet.span.end)
                } else {
                    boundary.with_source_packet(packet.span.end)
                };
                packet.span.end
            } else if let Some(tail) = annotation_tail {
                if boundary.end() < statement_span.end {
                    let comments = self
                        .comments
                        .between(Span::new(boundary.end(), statement_span.end))?;
                    self.comments.claim(comments)?;
                    self.format_comment_run(
                        comments,
                        CommentRunLayout::SourceLineTail(boundary.end()),
                        writer,
                    )?;
                }
                if let Some(next) = pending.as_mut()
                    && tail.suppression.following == ContentMode::Verbatim
                {
                    next.mode = ContentMode::Verbatim;
                    next.source_gap = tail.following_gap;
                }
                self.comments.claim(tail.comments)?;
                self.format_comment_run(
                    tail.comments,
                    CommentRunLayout::SourceAfter(statement_span.end),
                    writer,
                )?;
                tail.end
            } else {
                boundary.end()
            };
            let (end, following_gap) = if let Some(tail) = omitted
                && source_packet.is_none()
            {
                self.format_omitted_statement_tail(
                    tail,
                    trailing_start,
                    pending_tail,
                    following.is_some(),
                    operator_tail,
                    writer,
                )?
            } else {
                self.format_trailing_comments_with_operator(
                    Span::new(trailing_start, following.unwrap_or(span.end)),
                    StatementCommentBoundary {
                        source_end: statement_span.end,
                        terminator: boundary.comment_terminator_placement(),
                    },
                    following.is_some(),
                    pending_tail,
                    operator_tail,
                    writer,
                )?
            };
            if let Some(LineConstraint::NewLine(required)) = following_gap
                && let Some(next) = pending.as_mut()
            {
                // The deferred suffix and the next head share this source gap.
                let count = match next.source_gap {
                    Some(LineConstraint::NewLine(existing)) => existing.max(required),
                    _ => required,
                };
                next.source_gap = Some(LineConstraint::NewLine(count));
            }
            previous_span_end = statement_span.end;
            previous = Some(boundary.with_end(end));
            closing_gap = following_gap;
            previous_omitted = omitted;
        }
        let layout = match (previous, kind) {
            (
                None,
                StatementSequenceKind::Block { .. }
                | StatementSequenceKind::Function { .. }
                | StatementSequenceKind::Module
                | StatementSequenceKind::Static { .. }
                | StatementSequenceKind::Case { .. }
                | StatementSequenceKind::Program {
                    has_source_items: true,
                    ..
                },
            ) => CommentRunLayout::Lines,
            _ => CommentRunLayout::Source,
        };
        let transferred = body_leading.take_dangling();
        if !transferred.is_empty() {
            if previous.is_some() {
                closing_gap
                    .take()
                    .unwrap_or(LineConstraint::NewLine(1))
                    .write(writer, FlatSeparator::Empty, |_| {});
            }
            self.format_comment_run(transferred, CommentRunLayout::Lines, writer)?;
        }
        let end = previous.map_or(span.start, StatementBoundary::end);
        let dangling = self.comments.between(Span::new(end, span.end))?;
        if !transferred.is_empty() && !dangling.is_empty() {
            writer.hard_line();
        }
        if let Some(first) = dangling.first()
            && !coverage.is_empty()
            && matches!(kind, StatementSequenceKind::Block { .. })
            && !statement_coverage_in(coverage, Span::new(end, span.end + 1)).is_empty()
        {
            // The closer only sees the gap after these comments. Keep the
            // counted lines between the last statement and each comment here.
            let mut start = previous.map_or(first.span.start, StatementBoundary::end);
            for &comment in dangling {
                self.format_covered_statement_gap(Span::new(start, comment.span.start), writer)?;
                self.format_verbatim(comment.span, writer)?;
                start = comment.span.end;
            }
            closing_gap = None;
        } else {
            self.comments.take(dangling.len());
            if let Some(first) = dangling.first()
                && let Some(boundary) = previous
            {
                if matches!(boundary, StatementBoundary::Hashbang { .. }) {
                    if self.next_line_is_empty(boundary.end(), first.span.start) {
                        writer.hard_line();
                    }
                } else if let Some(gap) = closing_gap.take() {
                    gap.write(writer, FlatSeparator::Empty, |_| {});
                } else {
                    self.comment_gap(boundary.end(), first.span.start, writer);
                }
            }
            self.format_comment_run(dangling, layout, writer)?;
        }
        Ok(StatementSequence {
            has_content: !first_statement || !dangling.is_empty() || !transferred.is_empty(),
            closing_gap,
            dangling_line: dangling
                .last()
                .or_else(|| transferred.last())
                .copied()
                .filter(|comment| comment.kind == CommentKind::Line),
            end: dangling.last().map_or(end, |comment| comment.span.end),
        })
    }

    fn prepare_omitted_statement_tail(
        &self,
        start: u32,
        statements: Span,
        following: Option<u32>,
        end: u32,
    ) -> OmittedStatementTail<'ast> {
        let limit = following.unwrap_or(end);
        let comments = self.comments.in_range(Span::new(start, limit));
        let mut gap_start = start;
        for comment in comments {
            if self.line_breaks(gap_start, comment.span.start) != 0 {
                break;
            }
            gap_start = comment.span.end;
        }
        let before = comments.partition_point(|comment| comment.span.end <= statements.end);
        let after = self.trailing_comment_prefix(
            &comments[before..],
            Span::new(statements.end, limit),
            statements.end,
            following.is_some(),
        );
        let mut count = 0;
        let mut previous = start;
        for comment in &comments[..before + after.len()] {
            if following.is_some()
                && self.has_target_annotations
                && self.comment_has_target_annotation(*comment)
            {
                break;
            }
            let gap = self.source(Span::new(previous, comment.span.start));
            if gap
                .rsplit_once(['\n', '\r'])
                .is_some_and(|(_, line)| line.chars().all(is_source_whitespace))
            {
                break;
            }
            previous = comment.span.end;
            count += 1;
        }
        let has_following_comments = count < comments.len();
        let comments = &comments[..count];
        let end = comments.last().map_or(start, |comment| comment.span.end);
        OmittedStatementTail {
            comments,
            binding: self.comment_binding(comments, Span::new(start, end), None),
            source_gap: Span::new(gap_start, limit),
            has_following_comments,
        }
    }

    fn format_omitted_statement_tail(
        &mut self,
        tail: OmittedStatementTail<'ast>,
        start: u32,
        pending: Option<ExpressionTail<'ast>>,
        has_following: bool,
        operator_tail: Option<&DeferredOperatorTail<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<(u32, Option<LineConstraint>), FormatError> {
        let source_end = pending.as_ref().map_or(start, |pending| pending.source_end);
        let end = tail
            .comments
            .last()
            .map_or(start, |comment| start.max(comment.span.end));
        let end = pending
            .as_ref()
            .and_then(|pending| pending.comments.last())
            .map_or(end, |comment| end.max(comment.span.end));
        let comments = self.comments.between(Span::new(source_end, end))?;
        if operator_tail.is_none() {
            self.comments.claim(comments)?;
        }
        let following_gap = comments.last().and_then(|comment| {
            (pending.is_some()
                && (!has_following || tail.has_following_comments)
                && comment.kind == CommentKind::Line)
                .then(|| self.line_suffix_following_gap(comment.span.end))
        });
        let binding =
            tail.binding
                .combine(self.comment_binding(comments, Span::new(source_end, end), None));
        if let Some(operator) = operator_tail {
            self.format_operator_tail_with_pending(
                operator,
                (!comments.is_empty()).then_some(ExpressionTail {
                    source_end,
                    comments,
                }),
                writer,
            )?;
        } else if pending.is_some() {
            self.format_comment_run(
                comments,
                CommentRunLayout::StatementTail(source_end),
                writer,
            )?;
        } else if !binding.allows_relocation(None) {
            self.format_comment_run(comments, CommentRunLayout::SourceAfter(source_end), writer)?;
        } else {
            self.format_trailing_comment_run(comments, None, None, writer)?;
        }
        Ok((end, following_gap))
    }

    #[cold]
    fn next_retained_statement(
        &self,
        mut statements: std::iter::Peekable<impl Iterator<Item = StatementItem>>,
        mut preparation: StatementPreparation,
    ) -> Option<StatementItem> {
        while let Some(item) = statements.next() {
            let Some(empty) = item.empty(self.ast) else {
                return Some(item);
            };
            let span = empty.span(self.ast);
            let gap_start = preparation.end;
            self.advance_statement_source_line(span, statements.peek().copied(), &mut preparation);
            if self.empty_statement_retention(span, gap_start, &preparation)
                != StatementRetention::OmitEmpty
            {
                return Some(item);
            }
            // An omitted empty statement preserves the directive prologue state.
        }
        None
    }

    fn prepare_sequence_statement(
        &self,
        item: StatementItem,
        following: Option<StatementItem>,
        incoming: Option<IncomingStatement>,
        preparation: &mut StatementPreparation<'_>,
    ) -> PreparedStatement<'ast> {
        let decorators = match item {
            StatementItem::Statement(node) => self.statement_decorators(node),
            StatementItem::Directive(_) => None,
        };
        let (span, decorators) = match decorators {
            Some((span, decorators)) => (span, Some(decorators)),
            None => (item.span(self.ast), None),
        };
        let gap_start = preparation.end;
        self.advance_statement_source_line(span, following, preparation);
        let empty = item.empty(self.ast).is_some();
        let retention = if empty {
            self.empty_statement_retention(span, gap_start, preparation)
        } else {
            StatementRetention::Keep
        };
        let annotation_tail = if (self.has_target_annotations || self.has_suppression) && !empty {
            self.prepare_statement_annotation_tail(item, span, following)
        } else {
            None
        };
        PreparedStatement {
            item,
            span,
            decorators,
            mode: incoming
                .filter(|target| target.span == span)
                .map_or(ContentMode::Formatted, |target| target.mode),
            source_gap: None,
            annotation_tail,
            retention,
            prologue: preparation.prologue.before(item, retention),
        }
    }

    #[cold]
    fn empty_statement_retention(
        &self,
        span: Span,
        gap_start: u32,
        preparation: &StatementPreparation<'_>,
    ) -> StatementRetention {
        // Only direct statement gaps can contain this owner's leading packet.
        // Descendant comments belong to the preceding child's own sequence.
        let leading = self.source_comments_in_range(Span::new(gap_start, span.start));
        if preparation.source_line.coverage_retains_empty()
            || !self
                .empty_statement_binding(leading, span)
                .allows_relocation(None)
            || self.diagnostic_lines.owns_statement_terminator(span.end)
        {
            StatementRetention::BoundEmpty
        } else if !preparation.source_line.owns() && preparation.header_barrier != Some(span) {
            StatementRetention::OmitEmpty
        } else {
            StatementRetention::Keep
        }
    }

    #[inline(always)]
    fn advance_statement_source_line(
        &self,
        span: Span,
        following: Option<StatementItem>,
        preparation: &mut StatementPreparation<'_>,
    ) {
        preparation.end = span.end;
        // Without line directives the sequence frontier stays empty.
        if let Some(sources) = &mut preparation.line_sources {
            self.advance_constrained_statement_line(
                span,
                following,
                sources,
                &mut preparation.source_line,
            );
        }
    }

    #[cold]
    fn advance_constrained_statement_line(
        &self,
        span: Span,
        following: Option<StatementItem>,
        sources: &mut StatementLineSources<'_>,
        source_line: &mut StatementSourceLine,
    ) {
        let incoming = source_line.outgoing.map(|(_, kind)| kind);
        *source_line = StatementSourceLine {
            incoming,
            ..StatementSourceLine::default()
        };
        if sources.lint {
            let line = if span.start < span.end {
                self.lint_line_at(span.end - 1)
            } else {
                None
            };
            source_line.outgoing = line.and_then(|line| {
                let start = self.sequence_statement_start(following?);
                (span.end <= start
                    && start <= line.end
                    && (start as usize) < self.ast.source().len())
                .then_some((Span::new(span.end, start), StatementSourceGapKind::Lint))
            });
            source_line.mode =
                if line.is_some_and(|line| line.start <= span.start && span.end <= line.end) {
                    StatementSourceLineMode::WholeLintLine
                } else if source_line.follows_lint_line() || source_line.outgoing.is_some() {
                    StatementSourceLineMode::PartialLintLine
                } else {
                    StatementSourceLineMode::Formatted
                };
        }
        if !sources.coverage.is_empty() {
            self.advance_statement_coverage(span, following, &mut sources.coverage, source_line);
        }
    }

    fn sequence_statement_start(&self, item: StatementItem) -> u32 {
        match item {
            StatementItem::Statement(node) => self
                .statement_decorators(node)
                .map_or_else(|| node.span(self.ast).start, |(span, _)| span.start),
            StatementItem::Directive(node) => node.span(self.ast).start,
        }
    }

    fn advance_statement_coverage(
        &self,
        span: Span,
        following: Option<StatementItem>,
        ranges: &mut &[Span],
        source_line: &mut StatementSourceLine,
    ) {
        while let [range, remaining @ ..] = *ranges {
            if span.start < range.end {
                break;
            }
            *ranges = remaining;
        }
        // A directive inside a later line of the child belongs to that child.
        if ranges
            .first()
            .is_some_and(|range| range.start <= span.start)
        {
            source_line.mode = StatementSourceLineMode::Coverage;
        }
        if source_line.outgoing.is_none()
            && let Some(following) = following
        {
            let start = self.sequence_statement_start(following);
            let preserves_gap = ranges
                .iter()
                .find(|range| span.end < range.end)
                .is_some_and(|range| range.start <= start);
            if span.end <= start && preserves_gap {
                source_line.outgoing =
                    Some((Span::new(span.end, start), StatementSourceGapKind::Coverage));
            }
        }
    }

    fn format_covered_statement_gap(
        &mut self,
        gap: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if self.format_covered_statement_gap_prefix(gap, writer)? {
            writer.hard_line();
        }
        Ok(())
    }

    fn covered_gap_before_last_line(&self, gap: Span) -> Option<Span> {
        if let Some((prefix, indent)) = self.source(gap).rsplit_once('\n')
            && indent
                .chars()
                .all(super::source::is_source_horizontal_whitespace)
        {
            let end = gap.start + prefix.strip_suffix('\r').unwrap_or(prefix).len() as u32;
            if self
                .source_comments_in_range(gap)
                .last()
                .is_none_or(|comment| comment.span.end <= end)
            {
                return Some(Span::new(gap.start, end));
            }
        }
        None
    }

    /// Keep counted lines while letting the next owner choose its indentation.
    fn format_covered_statement_gap_prefix(
        &mut self,
        gap: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<bool, FormatError> {
        let prefix = self.covered_gap_before_last_line(gap);
        let mut start = gap.start;
        for &comment in self.source_comments_in_range(gap) {
            if matches!(
                self.comment_directive(comment),
                Some(crate::formatter::lint_lines::CommentDirective::Coverage)
            ) && let Some(previous) =
                self.covered_gap_before_last_line(Span::new(start, comment.span.start))
            {
                self.format_remaining_verbatim(previous, writer)?;
                writer.hard_line();
                start = comment.span.start;
            }
        }
        self.format_remaining_verbatim(
            Span::new(start, prefix.map_or(gap.end, |span| span.end)),
            writer,
        )?;
        Ok(prefix.is_some())
    }

    fn empty_statement_binding(&self, comments: &[Comment], span: Span) -> CommentBinding {
        let mut next_start = span.start;
        CommentBinding::combine_all(comments.iter().rev().map_while(|&comment| {
            if !self
                .source(Span::new(comment.span.end, next_start))
                .chars()
                .all(is_source_whitespace)
            {
                return None;
            }
            next_start = comment.span.start;
            Some(
                if self.comment_is_jsdoc_binding(comment)
                    || self.comment_is_optimizer_annotation(comment)
                {
                    CommentBinding::BoundTo(span)
                } else {
                    CommentBinding::Unbound
                },
            )
        }))
    }

    fn prepare_statement_annotation_tail(
        &self,
        statement: StatementItem,
        statement_span: Span,
        following: Option<StatementItem>,
    ) -> Option<StatementAnnotationTail<'ast>> {
        let following = following?;
        let following_start = following.span(self.ast).start;
        let comments =
            self.source_comments_in_range(Span::new(statement_span.end, following_start));
        if comments.is_empty() {
            return None;
        }
        let target = if following.is_nonempty(self.ast) {
            if !matches!(
                self.statement_content(statement),
                StatementContent::Semicolon(_)
            ) {
                return None;
            }
            None
        } else {
            if !self.has_suppression {
                return None;
            }
            Some(statement_span)
        };
        let following_span = match following {
            StatementItem::Statement(node) => self
                .statement_decorators(node)
                .map_or_else(|| node.span(self.ast), |(span, _)| span),
            StatementItem::Directive(node) => node.span(self.ast),
        };
        let span = Span::new(statement_span.end, following_span.start);
        let comments = if following_span.start < following_start {
            &comments[..comments.partition_point(|comment| comment.span.end <= span.end)]
        } else {
            comments
        };
        let mut end = span.start;
        let mut count = 0;
        for &comment in comments {
            let gap = self.source(Span::new(end, comment.span.start));
            if target.is_some() && self.source_line_breaks(end, comment.span.start) != 0
                || !gap.chars().all(is_source_whitespace)
            {
                break;
            }
            end = comment.span.end;
            count += 1;
            if target.is_some() && comment.kind == CommentKind::Line {
                break;
            }
        }
        let comments = &comments[..count];
        let suppression = if target.is_some() {
            StatementTailModes {
                current: self.content_mode(comments),
                following: ContentMode::Formatted,
                enclosing: ContentMode::Formatted,
            }
        } else {
            self.statement_annotation_tail_modes(comments, span.end)
        };
        let previous_ignore = target.is_some() || suppression.current == ContentMode::Verbatim;
        // Following-owned ignore packets and block annotations stay with the
        // next statement's head, so its ASI guard precedes the entire packet.
        if !previous_ignore
            && (suppression.following == ContentMode::Verbatim
                || comments
                    .iter()
                    .all(|comment| comment.kind == CommentKind::Block)
                || !comments
                    .iter()
                    .any(|&comment| self.comment_is_optimizer_annotation(comment)))
        {
            return None;
        }

        if !previous_ignore
            && let StatementItem::Statement(statement) = following
            && let StmtData::ExpressionStatement(statement) = self.ast.stmt_data(statement)
            && let Some(cast) = self.source_cast_head_owner(statement.expression(self.ast))
            && comments.contains(&cast.annotation)
        {
            // The complete following cast head owns its annotation packet.
            return None;
        }

        let binding = self.comment_run_binding(comments.iter().copied(), |comment| {
            let roles = self.comment_roles(comment);
            if roles.intersects(CommentRoles::SUPPRESSION | CommentRoles::TARGET_ANNOTATION) {
                CommentBinding::SourceBound
            } else {
                CommentBinding::Unbound
            }
        });
        if binding.allows_relocation(None) {
            return None;
        }
        let following_gap = if suppression.following == ContentMode::Verbatim {
            Some(
                match self.source_line_breaks(end, following.span(self.ast).start) {
                    0 => LineConstraint::SameLine,
                    count => LineConstraint::NewLine(count),
                },
            )
        } else {
            None
        };
        Some(StatementAnnotationTail {
            comments,
            end,
            suppression,
            following_gap,
        })
    }

    fn format_statement(
        &mut self,
        statement: Stmt,
        layout: StatementLayout,
        mode: ContentMode,
        head: NodeHead<'ast>,
        punctuation: StatementPunctuation,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let decorators = self.statement_decorators(statement);
        let (span, decorators) = match decorators {
            Some((span, decorators)) => (span, Some(decorators)),
            None => (statement.span(self.ast), None),
        };
        let content = if mode == ContentMode::Verbatim {
            let item = StatementItem::Statement(statement);
            StatementMode::Verbatim(
                self.verbatim_statement_content(item, self.statement_content(item)),
            )
        } else {
            StatementMode::Formatted
        };
        self.format_prepared_statement(
            statement,
            span,
            decorators,
            layout,
            content,
            head,
            punctuation,
            writer,
        )
    }

    /// Prefer a flat canonical statement while its covered source line remains intact.
    #[expect(
        clippy::too_many_arguments,
        reason = "Keep the prepared statement envelope and its real head together."
    )]
    fn format_flat_source_statement(
        &mut self,
        statement: Stmt,
        span: Span,
        decorators: Option<StatementDecorators>,
        mut layout: StatementLayout,
        head: NodeHead<'ast>,
        punctuation: StatementPunctuation,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        // Expressions own their head together with parentheses and ASI.
        // Other statements emit the already-claimed head independently.
        let head = if matches!(
            self.ast.stmt_data(statement),
            StmtData::ExpressionStatement(_)
        ) {
            head
        } else {
            layout.start = self.format_node_head(head, layout.start, None, writer)?;
            NodeHead {
                comments: &[],
                content_start: span.start,
                layout: CommentRunLayout::Source,
                gap_end: None,
            }
        };
        let fallback_head = NodeHead {
            comments: head.comments,
            content_start: head.content_start,
            layout: head.layout,
            gap_end: head.gap_end,
        };
        let checkpoint = self.comments.clone();
        let generation = self.source_object_layout.generation;
        let formatted = writer.record_with_value(|writer| {
            self.format_prepared_statement(
                statement,
                span,
                decorators,
                layout,
                StatementMode::Formatted,
                head,
                punctuation,
                writer,
            )
        });
        if let Ok((fragment, printed)) = formatted
            && printed.pending.is_none()
            && printed.operator_tail.is_none()
            && let Some(flat) = fragment.try_flat()
        {
            writer.write_flat_fragment(flat);
            return Ok(printed);
        }
        // Discarded documents may have claimed internal or trailing comments.
        // Restore the immutable source frontier before emitting the raw owner.
        self.comments = checkpoint;
        self.source_object_layout.generation = generation;
        self.format_prepared_statement(
            statement,
            span,
            decorators,
            layout,
            StatementMode::SourceLine,
            fallback_head,
            punctuation,
            writer,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Carry the prepared statement envelope and class handle instead of rediscovering them."
    )]
    fn format_prepared_statement(
        &mut self,
        statement: Stmt,
        span: Span,
        decorators: Option<StatementDecorators>,
        layout: StatementLayout,
        content: StatementMode,
        head: NodeHead<'ast>,
        punctuation: StatementPunctuation,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let mode = match content {
            StatementMode::Formatted => ContentMode::Formatted,
            StatementMode::Verbatim(_) | StatementMode::SourceLine => ContentMode::Verbatim,
        };
        let data = self.ast.stmt_data(statement);
        if let StmtData::ExpressionStatement(node) = data {
            let expression = node.expression(self.ast);
            let const_tail = if mode == ContentMode::Formatted
                && matches!(punctuation, StatementPunctuation::Canonical(_))
                && self.content_mode(head.comments) == ContentMode::Formatted
                && let ExprData::TsAsExpression(assertion) = self.ast.expr_data(expression)
            {
                self.prepare_const_assertion_statement_tail(assertion, span)
            } else {
                None
            };
            let output = self.format_expression_with_leading_comments_and_raw_end(
                expression,
                head,
                ExpressionContext::at(ExpressionPosition::Statement(layout.string_statement))
                    .with_expression_start(layout.start)
                    .with_tail_boundary(punctuation.tail_boundary())
                    .with_operator_tail_destination(layout.operator_tail_destination)
                    .with_content_mode(mode),
                None,
                writer,
            )?;
            if matches!(content, StatementMode::SourceLine) {
                if output.pending.is_some() || output.operator_tail.is_some() {
                    return Err(self.unsupported("covered statement expression tail", statement));
                }
                self.format_verbatim(Span::new(expression.span(self.ast).end, span.end), writer)?;
                return Ok(StatementBoundary::SourceEnd {
                    end: span.end,
                    has_terminator: self.statement_source_terminator(span).is_some(),
                }
                .into());
            }
            let punctuation = self.punctuation_for_expression_output(
                punctuation,
                layout.source_candidate,
                span,
                &output,
            );
            let mut tail = output.pending;
            let mut content_end = expression.span(self.ast).end;
            if let Some(suffix) = const_tail {
                content_end = suffix
                    .comments
                    .last()
                    .map_or(content_end, |last| content_end.max(last.span.end));
                self.format_expression_tail(tail, writer)?;
                self.format_expression_tail(Some(suffix), writer)?;
                tail = None;
            }
            return self.finish_statement_with_operator_tail(
                content_end,
                tail,
                output.operator_tail,
                punctuation,
                writer,
            );
        }
        self.format_node_head(head, layout.start, None, writer)?;
        if matches!(content, StatementMode::SourceLine) {
            self.format_verbatim(span, writer)?;
            let boundary = StatementBoundary::SourceEnd {
                end: span.end,
                has_terminator: self.statement_source_terminator(span).is_some(),
            };
            return Ok(self.statement_grammar_boundary(statement, boundary).into());
        }
        if mode == ContentMode::Formatted
            && let Some(decorators) = decorators
        {
            return match decorators {
                StatementDecorators::Class { node, sequence } => {
                    let _scope = self.recursion_scope(node)?;
                    let prefix = sequence.with_envelope(span);
                    let prepared = self.prepare_class(node, Some(prefix))?;
                    self.format_prepared_class(prepared, true, writer)?;
                    Ok(StatementBoundary::SourceEnd {
                        end: span.end,
                        has_terminator: false,
                    }
                    .into())
                }
                StatementDecorators::Export {
                    node,
                    sequence,
                    native,
                    default,
                } => {
                    let _scope = self.recursion_scope(statement)?;
                    let prefix = sequence.with_envelope(span);
                    self.format_decorated_export_class(node, prefix, native, default, writer)
                }
            };
        }
        match data {
            StmtData::EmptyStatement(node) => {
                writer.text(";");
                Ok(StatementBoundary::Semicolon {
                    end: node.span(self.ast).end,
                    terminator: node.span(self.ast).end - 1,
                }
                .into())
            }
            StmtData::DebuggerStatement(node) => {
                writer.text("debugger");
                self.finish_statement(
                    node.span(self.ast).start + "debugger".len() as u32,
                    None,
                    punctuation,
                    writer,
                )
            }
            StmtData::ReturnStatement(node) if mode == ContentMode::Formatted => {
                let span = node.span(self.ast);
                let keyword_end = span.start + "return".len() as u32;
                let Some(argument) = node.argument(self.ast) else {
                    writer.text("return");
                    return self.finish_statement(keyword_end, None, punctuation, writer);
                };
                let output = self.format_restricted_argument(
                    keyword_end,
                    argument,
                    |writer| writer.text("return"),
                    writer,
                )?;
                let punctuation = self.punctuation_for_expression_output(
                    punctuation,
                    layout.source_candidate,
                    span,
                    &output,
                );
                self.finish_statement(
                    argument.span(self.ast).end,
                    output.pending,
                    punctuation,
                    writer,
                )
            }
            StmtData::ThrowStatement(node) if mode == ContentMode::Formatted => {
                let span = node.span(self.ast);
                let argument = node.argument(self.ast);
                let output = self.format_restricted_argument(
                    span.start + "throw".len() as u32,
                    argument,
                    |writer| writer.text("throw"),
                    writer,
                )?;
                let punctuation = self.punctuation_for_expression_output(
                    punctuation,
                    layout.source_candidate,
                    span,
                    &output,
                );
                self.finish_statement(
                    argument.span(self.ast).end,
                    output.pending,
                    punctuation,
                    writer,
                )
            }
            StmtData::Declaration(declaration) if mode == ContentMode::Formatted => self
                .format_declaration(
                    modules::DeclarationOwner::Statement(declaration),
                    mode,
                    punctuation,
                    layout.source_candidate,
                    layout.operator_tail_destination,
                    writer,
                ),
            StmtData::ImportDeclaration(node) if mode == ContentMode::Formatted => {
                self.format_import_declaration(node, punctuation, writer)
            }
            StmtData::ExportNamedDeclaration(node) if mode == ContentMode::Formatted => self
                .format_export_named(
                    node,
                    punctuation,
                    layout.source_candidate,
                    layout.operator_tail_destination,
                    writer,
                ),
            StmtData::TsExportAssignment(node) if mode == ContentMode::Formatted => {
                self.format_ts_export_assignment(node, punctuation, layout.source_candidate, writer)
            }
            StmtData::TsNamespaceExportDeclaration(node) if mode == ContentMode::Formatted => {
                self.format_ts_namespace_export(node, punctuation, writer)
            }
            StmtData::ExportAllDeclaration(node) if mode == ContentMode::Formatted => {
                self.format_export_all(node, punctuation, writer)
            }
            StmtData::ExportDefaultDeclaration(node) if mode == ContentMode::Formatted => {
                self.format_export_default(node, punctuation, layout.source_candidate, writer)
            }
            StmtData::BreakStatement(node) if mode == ContentMode::Formatted => self
                .format_jump_statement(
                    control_flow::JumpStatement::Break(node),
                    punctuation,
                    writer,
                ),
            StmtData::ContinueStatement(node) if mode == ContentMode::Formatted => self
                .format_jump_statement(
                    control_flow::JumpStatement::Continue(node),
                    punctuation,
                    writer,
                ),
            StmtData::LabeledStatement(node) if mode == ContentMode::Formatted => {
                let _scope = self.recursion_scope(node)?;
                self.format_labeled_statement(
                    node,
                    punctuation,
                    layout.source_candidate,
                    matches!(layout.start, ExpressionStart::StatementBody),
                    writer,
                )
            }
            StmtData::WhileStatement(node) if mode == ContentMode::Formatted => {
                let _scope = self.recursion_scope(node)?;
                self.format_while_statement(node, punctuation, layout.source_candidate, writer)
            }
            StmtData::DoWhileStatement(node) if mode == ContentMode::Formatted => {
                let _scope = self.recursion_scope(node)?;
                let mut printed = self.format_do_while_statement(node, punctuation, writer)?;
                if matches!(
                    layout.source_candidate,
                    ContinuationBoundary::Following {
                        kind: FollowingSyntax::ExpressionStatement {
                            mode: ContentMode::Verbatim,
                            ..
                        },
                        ..
                    }
                ) {
                    // A guard here would become an empty statement and move the
                    // ignore off the retained expression on reparse.
                    printed.boundary = self.statement_grammar_boundary(statement, printed.boundary);
                }
                Ok(printed)
            }
            StmtData::ForStatement(node) if mode == ContentMode::Formatted => {
                let _scope = self.recursion_scope(node)?;
                self.format_for_statement(node, punctuation, layout.source_candidate, writer)
            }
            StmtData::ForInStatement(node) if mode == ContentMode::Formatted => {
                let _scope = self.recursion_scope(node)?;
                self.format_iteration_statement(
                    control_flow::IterationStatement::In(node),
                    punctuation,
                    layout.source_candidate,
                    writer,
                )
            }
            StmtData::ForOfStatement(node) if mode == ContentMode::Formatted => {
                let _scope = self.recursion_scope(node)?;
                self.format_iteration_statement(
                    control_flow::IterationStatement::Of(node),
                    punctuation,
                    layout.source_candidate,
                    writer,
                )
            }
            StmtData::IfStatement(node) if mode == ContentMode::Formatted => {
                let _scope = self.recursion_scope(node)?;
                self.format_if_statement(node, punctuation, layout.source_candidate, writer)
            }
            StmtData::WithStatement(node) if mode == ContentMode::Formatted => {
                let _scope = self.recursion_scope(node)?;
                self.format_with_statement(node, punctuation, layout.source_candidate, writer)
            }
            StmtData::SwitchStatement(node) if mode == ContentMode::Formatted => {
                let _scope = self.recursion_scope(node)?;
                Ok(self.format_switch_statement(node, writer)?.into())
            }
            StmtData::TryStatement(node) if mode == ContentMode::Formatted => {
                let _scope = self.recursion_scope(node)?;
                Ok(self.format_try_statement(node, writer)?.into())
            }
            StmtData::BlockStatement(block) => {
                self.format_braced_body(
                    BodySource::Block {
                        node: block,
                        incoming: None,
                        leading: StatementBodyLeading::empty(),
                        empty: layout.empty_block,
                        control_header: layout.control_header,
                    },
                    mode,
                    &[],
                    writer,
                )?;
                Ok(StatementBoundary::SourceEnd {
                    end: block.span(self.ast).end,
                    has_terminator: false,
                }
                .into())
            }
            _ => {
                let StatementMode::Verbatim(content) = content else {
                    return Err(self.unsupported("statement", statement));
                };
                if !matches!(
                    data,
                    StmtData::ReturnStatement(_)
                        | StmtData::ThrowStatement(_)
                        | StmtData::Declaration(_)
                        | StmtData::ImportDeclaration(_)
                        | StmtData::ExportNamedDeclaration(_)
                        | StmtData::ExportAllDeclaration(_)
                        | StmtData::ExportDefaultDeclaration(_)
                        | StmtData::TsExportAssignment(_)
                        | StmtData::TsNamespaceExportDeclaration(_)
                        | StmtData::IfStatement(_)
                        | StmtData::ForStatement(_)
                        | StmtData::ForInStatement(_)
                        | StmtData::ForOfStatement(_)
                        | StmtData::WithStatement(_)
                        | StmtData::SwitchStatement(_)
                        | StmtData::TryStatement(_)
                        | StmtData::WhileStatement(_)
                        | StmtData::DoWhileStatement(_)
                        | StmtData::LabeledStatement(_)
                        | StmtData::BreakStatement(_)
                        | StmtData::ContinueStatement(_)
                ) {
                    return Err(self.unsupported("statement", statement));
                }
                let source_fence =
                    Some((StatementItem::Statement(statement), layout.source_candidate));
                let mut printed = self.format_verbatim_statement_with_source_fence(
                    span,
                    content,
                    punctuation,
                    source_fence,
                    writer,
                )?;
                printed.boundary = self.statement_grammar_boundary(statement, printed.boundary);
                Ok(printed)
            }
        }
    }

    fn statement_grammar_boundary(
        &self,
        statement: Stmt,
        boundary: StatementBoundary,
    ) -> StatementBoundary {
        let item = StatementItem::Statement(statement);
        if item.closes_type_declaration(self.ast) {
            return boundary.grammar_end();
        }
        let terminal = item.terminal_statement(self.ast);
        // The grammar of do-while allows the separator to be absent even
        // before a token that could otherwise extend a preceding expression.
        // Keep a source fence that already starts a different line.
        if terminal.is_do_while(self.ast)
            && self
                .statement_source_terminator(terminal.span(self.ast))
                .is_none_or(|terminator| {
                    self.source_line_breaks(
                        self.statement_content_end(terminal),
                        terminator.start(),
                    ) == 0
                })
        {
            boundary.grammar_end()
        } else {
            boundary
        }
    }

    fn format_verbatim_statement(
        &mut self,
        span: Span,
        content: VerbatimContent,
        punctuation: StatementPunctuation,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        self.format_verbatim_statement_with_source_fence(span, content, punctuation, None, writer)
    }

    fn format_verbatim_statement_with_source_fence(
        &mut self,
        span: Span,
        content: VerbatimContent,
        punctuation: StatementPunctuation,
        source_fence: Option<(StatementItem, ContinuationBoundary)>,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        match content {
            VerbatimContent::FormattedTerminator(end) => {
                let punctuation =
                    self.verbatim_statement_punctuation(punctuation, span, end, source_fence);
                self.format_remaining_verbatim(Span::new(span.start, end), writer)?;
                self.finish_statement(end, None, punctuation, writer)
            }
            VerbatimContent::SourceNode => {
                self.format_remaining_verbatim(span, writer)?;
                Ok(StatementBoundary::SourceEnd {
                    end: span.end,
                    has_terminator: self.statement_source_terminator(span).is_some(),
                }
                .into())
            }
        }
    }

    fn finish_statement(
        &mut self,
        content_end: u32,
        tail: Option<ExpressionTail<'ast>>,
        punctuation: StatementPunctuation,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        self.finish_statement_with_operator_tail(content_end, tail, None, punctuation, writer)
    }

    fn finish_statement_with_operator_tail(
        &mut self,
        content_end: u32,
        tail: Option<ExpressionTail<'ast>>,
        operator_tail: Option<&'ast DeferredOperatorTail<'ast>>,
        punctuation: StatementPunctuation,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        if matches!(punctuation, StatementPunctuation::SourcePacket) {
            let end = tail
                .as_ref()
                .and_then(|tail| tail.comments.last())
                .map_or(content_end, |comment| comment.span.end);
            self.format_expression_tail(tail, writer)?;
            return Ok(PrintedStatement {
                boundary: StatementBoundary::SourceEnd {
                    end,
                    has_terminator: false,
                },
                pending: None,
                operator_tail,
            });
        }
        if let StatementPunctuation::Source(terminator) = punctuation {
            let source_end = terminator.start + 1;
            let tail_start = tail.as_ref().map_or(content_end, |tail| tail.source_end);
            let source_comments = self.comments.in_range(Span::new(tail_start, source_end));
            let printed_end = tail
                .as_ref()
                .and_then(|tail| tail.comments.last())
                .map_or(content_end, |comment| comment.span.end);
            self.format_expression_tail(tail, writer)?;
            let comments = self.comments.between(Span::new(content_end, source_end))?;
            self.comments.claim(comments)?;
            self.format_comment_run(comments, CommentRunLayout::SourceAfter(printed_end), writer)?;
            let last = comments.last().or_else(|| source_comments.last());
            let end = last.map_or(content_end, |comment| comment.span.end);
            self.line_constraint(end, terminator.start).write(
                writer,
                FlatSeparator::Empty,
                |writer| {
                    if self.line_breaks(end, terminator.start) != 0
                        || last.is_some_and(|comment| comment.kind == CommentKind::Line)
                    {
                        writer.hard_line();
                    }
                },
            );
            writer.text(";");
            let boundary = if self.line_breaks(content_end, terminator.start) != 0 {
                StatementBoundary::SourceTerminator {
                    end: source_end,
                    terminator: terminator.start,
                }
            } else {
                StatementBoundary::SourceEnd {
                    end: source_end,
                    has_terminator: true,
                }
            };
            return Ok(PrintedStatement {
                boundary,
                pending: None,
                operator_tail,
            });
        }
        if matches!(
            punctuation,
            StatementPunctuation::Canonical(Semicolons::Always)
        ) {
            writer.text(";");
        }
        Ok(PrintedStatement {
            boundary: StatementBoundary::SourceEnd {
                end: content_end,
                has_terminator: matches!(
                    punctuation,
                    StatementPunctuation::Canonical(Semicolons::Always)
                ),
            },
            pending: tail,
            operator_tail,
        })
    }

    fn flush_statement_tail(
        &mut self,
        printed: PrintedStatement<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<StatementBoundary, FormatError> {
        debug_assert!(printed.operator_tail.is_none());
        let end = printed
            .pending
            .as_ref()
            .and_then(|tail| tail.comments.last())
            .map_or(printed.boundary.end(), |comment| {
                printed.boundary.end().max(comment.span.end)
            });
        self.format_expression_tail(printed.pending, writer)?;
        Ok(printed.boundary.with_end(end))
    }

    pub(in crate::formatter) fn function_body_requires_break(&self, body: FunctionBody) -> bool {
        statement_body_has_items(
            self.ast,
            Some(body.directives(self.ast)),
            body.body(self.ast),
        )
    }

    pub(super) fn format_function_body(
        &mut self,
        body: FunctionBody,
        mode: ContentMode,
        incoming: Option<IncomingStatement>,
        leading: StatementBodyLeading<'ast>,
        layout: FunctionBodyLayout,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.comments.claim(leading.comments())?;
        self.format_braced_body(
            BodySource::Function(body, incoming, leading, layout),
            mode,
            &[],
            writer,
        )
    }

    pub(super) fn prepare_function_body_layout(
        &self,
        body: FunctionBody,
        mode: ContentMode,
        leading: StatementBodyLeading<'ast>,
    ) -> BracedBodyLayout {
        let ast = self.ast;
        let span = body.span(ast);
        self.prepare_braced_body_layout(
            Span::new(span.start + 1, span.end - 1),
            Some(body.directives(ast)),
            body.body(ast),
            mode,
            leading,
        )
    }

    fn prepare_braced_body_layout(
        &self,
        content: Span,
        directives: Option<SubRange<Directive>>,
        body: SubRange<Stmt>,
        mode: ContentMode,
        leading: StatementBodyLeading<'ast>,
    ) -> BracedBodyLayout {
        if mode == ContentMode::Verbatim {
            return BracedBodyLayout::Verbatim;
        }
        if !statement_body_has_items(self.ast, directives, body) {
            let dangling = self.source_comments_in_range(content);
            if self.content_mode(dangling) == ContentMode::Verbatim {
                return BracedBodyLayout::Verbatim;
            }
            if dangling.is_empty() && leading.comments().is_empty() {
                return BracedBodyLayout::Empty(self.opening_line_constraint(content));
            }
        }
        BracedBodyLayout::Nonempty(self.opening_line_constraint(content))
    }

    pub(super) fn format_static_block_body(
        &mut self,
        body: StaticBlock,
        span: Span,
        incoming: Option<IncomingStatement>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_braced_body(
            BodySource::Static {
                body,
                span,
                incoming,
            },
            ContentMode::Formatted,
            &[],
            writer,
        )
    }

    fn format_braced_body(
        &mut self,
        source: BodySource<'ast>,
        mode: ContentMode,
        coverage: &[Span],
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let enclosing_header = match source {
            BodySource::Block { control_header, .. } => control_header,
            BodySource::Function(_, _, _, ref layout) => layout.parameter_lint_owner,
            _ => None,
        };
        let (span, directives, body, kind, empty_layout, leading, layout) = match source {
            BodySource::Static {
                body,
                span,
                incoming,
            } => (
                span,
                None,
                body.body(ast),
                StatementSequenceKind::Static { incoming },
                EmptyBlock::Compact,
                StatementBodyLeading::empty(),
                None,
            ),
            BodySource::Block {
                node,
                incoming,
                leading,
                empty,
                ..
            } => (
                node.span(ast),
                None,
                node.body(ast),
                StatementSequenceKind::Block { incoming, leading },
                empty,
                leading,
                None,
            ),
            BodySource::Module(module) => (
                module.span(ast),
                Some(module.directives(ast)),
                module.body(ast),
                StatementSequenceKind::Module,
                EmptyBlock::Compact,
                StatementBodyLeading::empty(),
                None,
            ),
            BodySource::Function(function, incoming, leading, layout) => (
                function.span(ast),
                Some(function.directives(ast)),
                function.body(ast),
                StatementSequenceKind::Function { incoming, leading },
                EmptyBlock::Compact,
                leading,
                layout.braces,
            ),
        };
        let content = Span::new(span.start + 1, span.end - 1);
        let (opening, empty) = match layout.unwrap_or_else(|| {
            self.prepare_braced_body_layout(content, directives, body, mode, leading)
        }) {
            BracedBodyLayout::Verbatim => return self.format_remaining_verbatim(span, writer),
            BracedBodyLayout::Empty(opening) => (opening, true),
            BracedBodyLayout::Nonempty(opening) => (opening, false),
        };
        writer.text("{");
        if empty {
            opening.write(writer, FlatSeparator::Empty, |writer| {
                if matches!(empty_layout, EmptyBlock::Expanded) {
                    writer.hard_line();
                }
            });
        } else {
            let directives = directives
                .into_iter()
                .flat_map(|directives| directives.iter())
                .map(|id| StatementItem::Directive(ast.get_node_in_sub_range(id)));
            let statements = body
                .iter()
                .map(|id| StatementItem::Statement(ast.get_node_in_sub_range(id)));
            let mut items = directives.chain(statements).peekable();
            // Share the body's coverage with its statement frontier and brace gaps.
            let has_lint_lines = self.lint_line_intersects(content);
            let opening = if opening == LineConstraint::Unconstrained
                && has_lint_lines
                && self.lint_brace_owns_line(content.start - 1, span, enclosing_header, || {
                    items.peek().map(|item| item.span(ast))
                }) {
                let first = items.peek().map_or(content.end, |item| match *item {
                    StatementItem::Statement(node) => self
                        .statement_decorators(node)
                        .map_or_else(|| node.span(ast).start, |(span, _)| span.start),
                    StatementItem::Directive(node) => node.span(ast).start,
                });
                self.lint_opening_constraint(content.start, first)
                    .unwrap_or(opening)
            } else {
                opening
            };
            let _scope = self.anonymous_recursion_scope()?;
            let sequence = writer.indent(|writer| {
                let source_opening = if coverage.is_empty() {
                    None
                } else {
                    items
                        .peek()
                        .map(|&first| {
                            Span::new(content.start, self.sequence_statement_start(first))
                        })
                        .filter(|&gap| statement_gap_is_covered(coverage, gap))
                };
                if let Some(gap) = source_opening {
                    self.format_covered_statement_gap(gap, writer)?;
                } else {
                    opening.write(writer, FlatSeparator::Space, Writer::hard_line);
                }
                self.format_statement_sequence_with_lines(
                    items,
                    content,
                    kind,
                    has_lint_lines,
                    coverage,
                    writer,
                )
            })?;
            let closing_gap = Span::new(sequence.end, content.end);
            // Removing lines before the closer can move a following statement
            // into an active counted coverage range.
            if !coverage.is_empty()
                && !statement_coverage_in(coverage, Span::new(closing_gap.start, span.end))
                    .is_empty()
            {
                self.format_covered_statement_gap(closing_gap, writer)?;
                writer.text("}");
                return Ok(());
            }
            let closing = sequence.closing_gap.unwrap_or_else(|| {
                let closing = self.line_constraint(sequence.end, content.end);
                if closing == LineConstraint::Unconstrained && has_lint_lines {
                    self.lint_closing_constraint(sequence.end, content.end)
                        .filter(|_| {
                            self.lint_brace_owns_line(content.end, span, enclosing_header, || {
                                body.last()
                                    .map(|id| ast.get_node_in_sub_range(id).span(ast))
                            })
                        })
                        .unwrap_or(closing)
                } else {
                    closing
                }
            });
            closing.write(writer, FlatSeparator::Space, Writer::hard_line);
        }
        writer.text("}");
        Ok(())
    }

    pub(super) fn format_module_body(
        &mut self,
        body: TsModuleBlock,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_braced_body(BodySource::Module(body), mode, &[], writer)
    }
}

/// The following token can share its covered line with the preceding gap.
fn statement_gap_is_covered(ranges: &[Span], gap: Span) -> bool {
    let first = ranges.partition_point(|line| line.end <= gap.start);
    ranges.get(first).is_some_and(|line| line.start <= gap.end)
}

fn statement_coverage_in(ranges: &[Span], span: Span) -> &[Span] {
    let start = ranges.partition_point(|line| line.end <= span.start);
    let end = ranges.partition_point(|line| line.start < span.end);
    &ranges[start..end]
}
