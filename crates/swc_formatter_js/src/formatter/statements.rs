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
use self::tails::{
    StatementAnnotationTail, StatementContent, StatementTailRelation, VerbatimContent,
};

use swc_next_ecma_ast::{
    Ast, BlockStatement, Comment, CommentKind, Decl, DeclData, Directive, EmptyStatement,
    ExportDefaultDeclarationKindData, Expr, ExprData, FunctionBody, GetSpan, Span, StaticBlock,
    Stmt, StmtData, SubRange, TsModuleBlock, TsType,
};

use super::comments::{
    CommentBinding, CommentRunLayout, ExpressionTail, NodeHead, SourceCommentText,
};
use super::comments::{PunctuationDestination, PunctuationTail};
use super::coverage::{gap_is_covered, ranges_in};
use super::decorators::StatementDecorators;
use super::expressions::{
    ExpressionContext, ExpressionPosition, ExpressionStart, StringStatement, TailBoundary,
};
use super::line_layout::{FlatSeparator, LineConstraint};
use super::literals::StringContext;
use super::range::{BlockRangeTrigger, RangeFormatting, StatementRange};
use super::source::is_source_whitespace;
use super::suppression::ContentMode;
use super::{Formatter, InputOrigin};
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
    punctuation_destination: PunctuationDestination,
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

/// Directives precede the ordinary statements in a program or function body.
#[derive(Clone, Copy)]
pub(super) struct StatementItems {
    directives: SubRange<Directive>,
    body: SubRange<Stmt>,
}

impl StatementItems {
    pub(super) fn new(directives: Option<SubRange<Directive>>, body: SubRange<Stmt>) -> Self {
        Self {
            directives: directives.unwrap_or_else(SubRange::empty),
            body,
        }
    }

    fn first(self, ast: &Ast<'_>) -> Option<StatementItem> {
        self.directives
            .get_node(ast, 0)
            .map(StatementItem::Directive)
            .or_else(|| self.body.get_node(ast, 0).map(StatementItem::Statement))
    }

    fn next(&mut self, ast: &Ast<'_>) -> Option<StatementItem> {
        if !self.directives.is_empty() {
            Some(StatementItem::Directive(
                ast.get_node_in_sub_range(self.directives.remove_first()),
            ))
        } else if !self.body.is_empty() {
            Some(StatementItem::Statement(
                ast.get_node_in_sub_range(self.body.remove_first()),
            ))
        } else {
            None
        }
    }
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

impl BodySource<'_> {
    fn select_block(&mut self, ast: &Ast<'_>, range: &mut RangeFormatting<'_>) -> Option<Span> {
        let (span, mut items, trigger, leading) = match self {
            Self::Block { node, leading, .. } => (
                node.span(ast),
                StatementItems::new(None, node.body(ast)),
                BlockRangeTrigger::BracesOrWhitespace,
                Some(leading),
            ),
            Self::Function(node, _, leading, _) => (
                node.span(ast),
                StatementItems::new(Some(node.directives(ast)), node.body(ast)),
                BlockRangeTrigger::BracesOrWhitespace,
                Some(leading),
            ),
            // The enclosing class statement owns selections of the delimiters.
            Self::Static { body, span, .. } => (
                *span,
                StatementItems::new(None, body.body(ast)),
                BlockRangeTrigger::Whitespace,
                None,
            ),
            Self::Module(_) => return None,
        };
        let children = std::iter::from_fn(|| items.next(ast).map(|item| item.span(ast)));
        if !range.enter_block(span, trigger, children) {
            return None;
        }
        // A header or switch case may transfer comments to the first body item.
        // Those outside the edit are already present in the original source.
        if let Some(leading) = leading
            && !leading.comments.is_empty()
        {
            leading.comments = super::comments::comments_in_range(leading.comments, span);
            if let Self::Function(_, _, _, layout) = self {
                layout.braces = None;
            }
        }
        Some(span)
    }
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

    fn can_format_flat(&self, formatter: &Formatter<'_, '_>, span: Span) -> bool {
        match self.mode {
            StatementSourceLineMode::WholeLintLine => true,
            StatementSourceLineMode::Coverage if formatter.coverage_lines.intersects(span) => {
                let following = formatter.ast.source()[span.end as usize..]
                    .trim_start_matches(super::source::is_source_horizontal_whitespace);
                formatter.layout_position_starts_line(span.start)
                    && !formatter.source(span).contains(['\r', '\n'])
                    && (following.is_empty() || following.starts_with(['\r', '\n']))
            }
            _ => false,
        }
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

struct StatementBoundaries<'coverage> {
    lines: Option<StatementLineSources<'coverage>>,
    code_fence: bool,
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
    printing: StatementPrinting,
    source_gap: Option<LineConstraint>,
    annotation_tail: Option<StatementAnnotationTail<'ast>>,
    retention: StatementRetention,
    prologue: DirectivePrologue,
}

impl PreparedStatement<'_> {
    fn effective_printing(&self, protected: bool, ast: &Ast<'_>) -> StatementPrinting {
        if protected {
            StatementPrinting::Suppressed
        } else if self.printing == StatementPrinting::FlatOrSource
            && self
                .prologue
                .needs_barrier(self.item, ContentMode::Verbatim, ast)
        {
            StatementPrinting::SourceLine
        } else {
            self.printing
        }
    }

    fn has_verbatim_mode(&self, previous_tail: Option<&StatementAnnotationTail<'_>>) -> bool {
        self.printing == StatementPrinting::Suppressed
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatementPrinting {
    Formatted,
    Suppressed,
    SourceLine,
    FlatOrSource,
}

impl StatementPrinting {
    fn preferred_mode(self) -> ContentMode {
        match self {
            Self::Formatted | Self::FlatOrSource => ContentMode::Formatted,
            Self::Suppressed | Self::SourceLine => ContentMode::Verbatim,
        }
    }

    fn fallback_mode(self) -> ContentMode {
        match self {
            Self::Formatted => ContentMode::Formatted,
            Self::Suppressed | Self::SourceLine | Self::FlatOrSource => ContentMode::Verbatim,
        }
    }
}

#[derive(Clone, Copy)]
enum StatementMode {
    Formatted,
    Verbatim(VerbatimContent),
    SourceLine,
}

impl StatementMode {
    fn content_mode(self) -> ContentMode {
        match self {
            Self::Formatted => ContentMode::Formatted,
            Self::Verbatim(_) | Self::SourceLine => ContentMode::Verbatim,
        }
    }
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

    fn expression(self, ast: &Ast<'_>) -> Option<Expr> {
        let Self::Statement(statement) = self else {
            return None;
        };
        match ast.stmt_data(statement) {
            StmtData::ExpressionStatement(node) => Some(node.expression(ast)),
            _ => None,
        }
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
    fn punctuation_destination(self) -> PunctuationDestination {
        match self {
            Self::Canonical(_) => PunctuationDestination::Terminator,
            Self::Source(_) | Self::SourcePacket => PunctuationDestination::Local,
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
    punctuation_tail: Option<&'ast PunctuationTail<'ast>>,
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
            punctuation_tail: None,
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
        statements: StatementItems,
        span: Span,
        kind: StatementSequenceKind<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<StatementSequence, FormatError> {
        let has_lint_lines = self.lint_line_intersects(span);
        self.format_statement_sequence_with_lines(
            statements,
            span,
            kind,
            has_lint_lines,
            self.coverage_lines.ranges(span),
            writer,
        )
    }

    /// Coverage is scoped to this sequence, including its closing brace when it has one.
    fn format_statement_sequence_with_lines(
        &mut self,
        statements: StatementItems,
        span: Span,
        kind: StatementSequenceKind<'ast>,
        has_lint_lines: bool,
        coverage: &[Span],
        writer: &mut Writer<'ast>,
    ) -> Result<StatementSequence, FormatError> {
        let lines = (has_lint_lines || !coverage.is_empty()).then_some(StatementLineSources {
            lint: has_lint_lines,
            coverage,
        });
        // Only a program can inherit a fence. Keep ordinary statement loops,
        // including nested blocks inside a fence, free of source boundary checks.
        let boundaries = StatementBoundaries {
            lines,
            code_fence: matches!(kind, StatementSequenceKind::Program { .. })
                && self.input_origin == InputOrigin::CodeFence,
        };
        if self.range.is_some() {
            self.write_statement_sequence::<true, true>(statements, span, kind, boundaries, writer)
        } else if boundaries.lines.is_some() || boundaries.code_fence {
            self.write_statement_sequence::<false, true>(statements, span, kind, boundaries, writer)
        } else {
            self.write_statement_sequence::<false, false>(
                statements, span, kind, boundaries, writer,
            )
        }
    }

    fn write_statement_sequence<const RANGE: bool, const SOURCE_BOUNDARIES: bool>(
        &mut self,
        mut statements: StatementItems,
        span: Span,
        kind: StatementSequenceKind<'ast>,
        boundaries: StatementBoundaries<'_>,
        outer_writer: &mut Writer<'ast>,
    ) -> Result<StatementSequence, FormatError> {
        let ast = self.ast;
        if !RANGE {
            // Estimate the sequence's share of the program's nodes using its source span.
            // Each node can add instructions for text, delimiters, and layout.
            let bytes = u64::from(span.end.saturating_sub(span.start));
            let nodes = (ast.node_count() as u64 * bytes)
                .checked_div(ast.source().len() as u64)
                .unwrap_or_default() as usize;
            outer_writer.reserve_instructions(nodes.saturating_mul(4));
        }
        let mut range = if RANGE {
            self.range
                .as_mut()
                .and_then(|range| range.in_sequence(span))
        } else {
            None
        };
        let lines = if SOURCE_BOUNDARIES {
            boundaries.lines
        } else {
            None
        };
        let has_lint_lines = lines.is_some_and(|lines| lines.lint);
        let coverage = lines.map_or(&[][..], |lines| lines.coverage);
        let coverage_end = coverage.last().map(|range| range.end);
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
        let typescript_asi = ast.is_ts() && as_needed;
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
        let mut previous_omitted_gap: Option<Span> = None;
        let mut preparation = StatementPreparation {
            end: hashbang_end.unwrap_or(span.start),
            source_line: StatementSourceLine::default(),
            line_sources: lines,
            header_barrier,
            prologue,
        };
        let mut pending = self.prepare_next_statement::<SOURCE_BOUNDARIES>(
            &mut statements,
            incoming,
            &mut preparation,
        );
        while let Some(prepared) = pending {
            let source_line = if SOURCE_BOUNDARIES {
                preparation.source_line
            } else {
                StatementSourceLine::default()
            };
            pending = self.prepare_next_statement::<SOURCE_BOUNDARIES>(
                &mut statements,
                incoming,
                &mut preparation,
            );
            if prepared.retention == StatementRetention::OmitEmpty {
                continue;
            }
            let PreparedStatement {
                item: statement,
                span: statement_span,
                decorators,
                source_gap,
                ref annotation_tail,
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
                pending = self.prepare_next_statement::<SOURCE_BOUNDARIES>(
                    &mut statements,
                    incoming,
                    &mut preparation,
                );
            }
            let following = pending.as_ref().map(|next| next.span.start);
            let outside_range = range
                .as_ref()
                .is_some_and(|range| !range.intersects(statement_span));
            let range_start = range
                .as_ref()
                .is_some_and(|range| range.starts(statement_span));
            let range_end = range
                .as_ref()
                .and_then(|range| range.selection_ending_after(statement_span, following));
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
                    next.printing = StatementPrinting::Suppressed;
                    next.source_gap = tail.following_gap;
                }
                if tail.source_packet.is_some() && source_line.outgoing.is_none() {
                    // This source gap retains an empty statement between two ignore targets.
                    next.prologue = DirectivePrologue::Closed;
                }
            }
            let protected = prepared.printing == StatementPrinting::Suppressed
                || leading_mode == ContentMode::Verbatim
                || annotation_tail
                    .as_ref()
                    .is_some_and(|tail| tail.suppression.current == ContentMode::Verbatim)
                || suppression_tail
                    .as_ref()
                    .is_some_and(|tail| tail.modes.current == ContentMode::Verbatim);
            let printing = prepared.effective_printing(protected, ast);
            if RANGE && protected {
                self.preserve_range_in(statement_span);
            }
            let mode = printing.fallback_mode();
            let flat_source = printing == StatementPrinting::FlatOrSource;
            // For a command on a preceding line, the surrounding statement
            // sequence owns source punctuation along with the counted gaps.
            let flat_terminator = flat_source
                && (source_line.mode != StatementSourceLineMode::Coverage
                    || self.lint_lines.has_coverage_command_in(statement_span));
            if typescript_asi && previous.is_some_and(StatementBoundary::has_terminator) {
                shift = boundary::ShiftContinuation::default();
            }
            if typescript_asi
                && let Some(next) = pending.as_mut()
                && next.printing == StatementPrinting::FlatOrSource
            {
                next.preserve_contextual_opening(self, statement, string_statement)?;
            }
            let content = if source_line.owns() {
                StatementMode::SourceLine
            } else if mode == ContentMode::Verbatim {
                let grammar = suppression_tail
                    .as_ref()
                    .map_or_else(|| self.statement_content(statement), |tail| tail.content);
                StatementMode::Verbatim(self.verbatim_sequence_content(
                    statement,
                    statement_span,
                    grammar,
                ))
            } else {
                StatementMode::Formatted
            };
            // Only optional punctuation or a copied statement can need the successor's
            // suppression frontier.
            let after_next = if self.has_suppression
                && (as_needed || matches!(content, StatementMode::Verbatim(_)))
            {
                let after_next = statements.first(ast);
                if after_next.is_some_and(|item| item.empty(ast).is_some())
                    && pending.as_ref().is_some_and(|next| {
                        next.needs_suppression_frontier(ast, prepared.annotation_tail.as_ref())
                    })
                {
                    // The following statement's suppression tail extends past omitted empty owners.
                    self.next_retained_statement(statements, preparation)
                } else {
                    after_next
                }
            } else {
                None
            };
            // A fence delimits a lone JSX example at both ends. Count only
            // retained statements so a discarded ASI guard cannot change the next pass.
            let fenced_jsx = SOURCE_BOUNDARIES
                && boundaries.code_fence
                && first_statement
                && pending.is_none()
                && statement.expression(ast).is_some_and(|expression| {
                    matches!(
                        self.expression_data(expression),
                        ExprData::JsxElement(_) | ExprData::JsxFragment(_)
                    )
                });
            let gap = StatementGap {
                current: &prepared,
                content,
                next: pending.as_ref(),
                after_next,
                sequence_end: span.end,
                kind,
                coverage_end,
            };
            let semicolons = if fenced_jsx && matches!(content, StatementMode::Formatted) {
                Semicolons::AsNeeded
            } else {
                self.options.semicolons
            };
            let mut ending = gap.resolve(
                self,
                semicolons,
                source_line,
                flat_terminator,
                suppression_tail.as_ref(),
                &mut shift,
            )?;
            let range_separator = match range_end {
                Some(selection) => gap.resolve_range_end(self, &mut ending, selection)?,
                None => None,
            };
            let StatementEnding {
                punctuation,
                continuation: source_candidate,
                source_packet,
            } = ending;
            if mode == ContentMode::Verbatim
                && statement.empty(ast).is_some()
                && (protected || source_line.mode != StatementSourceLineMode::Coverage)
                && let Some(next) = pending.as_mut()
            {
                // Ignore targets skip empty owners even when an annotation retains one.
                next.printing = StatementPrinting::Suppressed;
            }
            let leading = self.comments.claim_between(leading_gap)?;
            let leading = if range_start {
                self.range_leading_comments(leading, span)
            } else {
                leading
            };
            let next_start = leading
                .first()
                .map_or(statement_span.start, |comment| comment.span.start);
            let preceding = previous.map(|boundary| {
                let constraint =
                    source_gap.unwrap_or_else(|| self.line_constraint(boundary.end(), next_start));
                (boundary, constraint)
            });
            let mut start = if fenced_jsx {
                boundary::StatementStart::GUARDED
            } else {
                boundary::StatementStart::resolve(
                    self,
                    preceding,
                    source_line,
                    first_statement.then_some(&kind),
                    &prepared,
                    mode,
                    leading,
                )?
            };
            if range_start && let Some(previous) = previous {
                start.after_unformatted(previous);
            }
            let expression_start = start.expression;
            if let Some((boundary, constraint)) = preceding {
                let writer = StatementRange::writer(range.as_mut(), outer_writer);
                // A leading block comment can start on the marker's line and
                // end on the target's. Its placement does not require an ASI separator.
                let constraint = if constraint == LineConstraint::Unconstrained
                    && has_lint_lines
                    && !leading.is_empty()
                    && self
                        .lint_marker_suffix_at(boundary.end().saturating_sub(1))
                        .is_some_and(|line| next_start < line.end)
                {
                    LineConstraint::SameLine
                } else {
                    constraint
                };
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
                    let empty_line = if let Some(gap) = previous_omitted_gap {
                        self.next_line_is_empty(gap.start, gap.end)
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
            let transferred = if range_start {
                self.range_leading_comments(transferred, span)
            } else {
                transferred
            };
            if range_start {
                let start = transferred
                    .first()
                    .map_or(next_start, |comment| comment.span.start.min(next_start));
                range
                    .as_mut()
                    .unwrap()
                    .begin(start, self.allocator, &mut self.embedded_templates);
            }
            let writer = StatementRange::writer(range.as_mut(), outer_writer);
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
                // The surrounding sequence still owns the gaps and comments. A sibling
                // outside the selection only contributes its original statement boundary.
                _ if outside_range
                    || matches!(statement, StatementItem::Directive(_)) && source_line.owns() =>
                {
                    self.format_node_head(head, expression_start, writer)?;
                    self.format_verbatim(statement_span, writer)?;
                    let boundary = StatementBoundary::SourceEnd {
                        end: statement_span.end,
                        has_terminator: self.statement_source_terminator(statement_span).is_some(),
                    };
                    match statement {
                        StatementItem::Statement(node) => {
                            self.statement_grammar_boundary(node, boundary)
                        }
                        StatementItem::Directive(_) => boundary,
                    }
                    .into()
                }
                StatementItem::Directive(directive) => {
                    self.format_node_head(head, expression_start, writer)?;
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
                        let block_coverage = ranges_in(coverage, block.span(ast));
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
                        self.format_node_head(head, expression_start, writer)?;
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
                            Some(coverage),
                            writer,
                        )?;
                        StatementBoundary::SourceEnd {
                            end: block.span(ast).end,
                            has_terminator: false,
                        }
                        .into()
                    } else {
                        let layout = StatementLayout {
                            start: expression_start,
                            string_statement,
                            empty_block: EmptyBlock::Expanded,
                            control_header: None,
                            source_candidate,
                            punctuation_destination: if source_packet.is_none()
                                && annotation_tail.is_none()
                            {
                                punctuation.punctuation_destination()
                            } else {
                                PunctuationDestination::Local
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
            let (statement_end, following_start) = range_separator.as_ref().map_or(
                (statement_span.end, following.unwrap_or(span.end)),
                |separator| (separator.content_end, separator.terminator.start()),
            );
            let tail_limit = if source_packet.is_none()
                && let Some(first) = annotation_tail
                    .as_ref()
                    .and_then(|tail| tail.comments.first())
            {
                first.span.start
            } else {
                following_start
            };
            printed.retain_pending_before(tail_limit);
            if source_packet.is_some() || annotation_tail.is_some() {
                printed = self.flush_statement_tail(printed, writer)?.into();
            }
            first_statement = false;
            if let Some(packet) = source_packet {
                let start = packet.span.start.max(printed.boundary.end());
                let gap = Span::new(start, packet.span.end);
                if source_line.has_coverage_gap() {
                    self.format_covered_statement_gap(gap, writer)?;
                } else {
                    self.format_verbatim(gap, writer)?;
                }
                if let Some(next) = pending.as_mut() {
                    next.source_gap = Some(packet.following);
                }
                printed.boundary = if source_line.has_coverage_gap() {
                    printed.boundary.with_end(packet.span.end)
                } else {
                    printed.boundary.with_source_packet(packet.span.end)
                };
            } else if let Some(tail) = annotation_tail {
                if printed.boundary.end() < statement_span.end {
                    let comments = self
                        .comments
                        .between(Span::new(printed.boundary.end(), statement_span.end))?;
                    self.comments.claim(comments)?;
                    self.format_comment_run(
                        comments,
                        CommentRunLayout::SourceLineTail(printed.boundary.end()),
                        writer,
                    )?;
                }
                if let Some(next) = pending.as_mut()
                    && tail.suppression.following == ContentMode::Verbatim
                {
                    next.printing = StatementPrinting::Suppressed;
                    next.source_gap = tail.following_gap;
                }
                let end = self.comments.claimed_end().max(statement_span.end);
                let comments = self.comments.claim_pending(tail.comments)?;
                self.format_comment_run(comments, CommentRunLayout::SourceAfter(end), writer)?;
                printed.boundary = printed.boundary.with_end(tail.end);
            }
            let following_gap = self.format_statement_tail(
                &mut printed,
                statement_end,
                following_start,
                following.is_some(),
                omitted
                    .as_ref()
                    .filter(|_| source_packet.is_none() && range_separator.is_none()),
                writer,
            )?;
            if range_end.is_some() {
                let end = statement_end
                    .max(printed.boundary.end())
                    .max(self.comments.claimed_end());
                range.as_mut().unwrap().finish(
                    end,
                    outer_writer,
                    self.range.as_mut().unwrap(),
                    &mut self.embedded_templates,
                );
                if let Some(separator) = range_separator {
                    self.format_verbatim(Span::new(end, statement_span.end), outer_writer)?;
                    printed.boundary = StatementBoundary::SourceTerminator {
                        end: statement_span.end,
                        terminator: separator.terminator.start(),
                    };
                }
            }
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
            previous = Some(printed.boundary);
            closing_gap = following_gap;
            previous_omitted_gap = omitted.map(|tail| tail.source_gap);
        }
        let writer = outer_writer;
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
            && matches!(kind, StatementSequenceKind::Block { .. })
            && coverage_end.is_some_and(|covered_end| end < covered_end)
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

    #[cold]
    fn next_retained_statement(
        &self,
        mut statements: StatementItems,
        mut preparation: StatementPreparation,
    ) -> Option<StatementItem> {
        while let Some(item) = statements.next(self.ast) {
            let Some(empty) = item.empty(self.ast) else {
                return Some(item);
            };
            let span = empty.span(self.ast);
            let gap_start = preparation.end;
            self.advance_statement_source_line(item, span, statements, &mut preparation);
            if self.empty_statement_retention(span, gap_start, &preparation)
                != StatementRetention::OmitEmpty
            {
                return Some(item);
            }
            // An omitted empty statement preserves the directive prologue state.
        }
        None
    }

    fn prepare_next_statement<const SOURCE_LINES: bool>(
        &self,
        statements: &mut StatementItems,
        incoming: Option<IncomingStatement>,
        preparation: &mut StatementPreparation<'_>,
    ) -> Option<PreparedStatement<'ast>> {
        let item = statements.next(self.ast)?;
        let decorators = match item {
            StatementItem::Statement(node) => self.statement_decorators(node),
            StatementItem::Directive(_) => None,
        };
        let (span, decorators) = match decorators {
            Some((span, decorators)) => (span, Some(decorators)),
            None => (item.span(self.ast), None),
        };
        let gap_start = preparation.end;
        if SOURCE_LINES {
            self.advance_statement_source_line(item, span, *statements, preparation);
        } else {
            preparation.end = span.end;
        }
        let empty = item.empty(self.ast).is_some();
        let retention = if empty {
            self.empty_statement_retention(span, gap_start, preparation)
        } else {
            StatementRetention::Keep
        };
        let annotation_tail = if (self.has_target_annotations || self.has_suppression) && !empty {
            self.prepare_statement_annotation_tail(item, span, statements.first(self.ast))
        } else {
            None
        };
        Some(PreparedStatement {
            item,
            span,
            decorators,
            printing: if incoming
                .is_some_and(|target| target.span == span && target.mode == ContentMode::Verbatim)
            {
                StatementPrinting::Suppressed
            } else if !SOURCE_LINES || !preparation.source_line.owns() {
                StatementPrinting::Formatted
            } else if preparation.source_line.can_format_flat(self, span) {
                StatementPrinting::FlatOrSource
            } else {
                StatementPrinting::SourceLine
            },
            source_gap: None,
            annotation_tail,
            retention,
            prologue: preparation.prologue.before(item, retention),
        })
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
        item: StatementItem,
        span: Span,
        following: StatementItems,
        preparation: &mut StatementPreparation<'_>,
    ) {
        preparation.end = span.end;
        // Without line directives the sequence frontier stays empty.
        if let Some(sources) = &mut preparation.line_sources {
            self.advance_constrained_statement_line(
                item,
                span,
                following.first(self.ast),
                sources,
                &mut preparation.source_line,
            );
        }
    }

    #[cold]
    fn advance_constrained_statement_line(
        &self,
        item: StatementItem,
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
            let adjacent = line.and_then(|line| {
                let next = following?;
                let start = self.sequence_statement_start(next);
                (span.end <= start && start < line.end).then_some((
                    line,
                    next,
                    Span::new(span.end, start),
                ))
            });
            let leading_guard = adjacent.is_some_and(|(line, next, gap)| {
                self.lint_line_expression_guard(item, span, line, next, gap)
            });
            source_line.outgoing = adjacent
                .filter(|_| !leading_guard)
                .map(|(_, _, gap)| (gap, StatementSourceGapKind::Lint));
            let whole = line.is_some_and(|line| line.start <= span.start && span.end <= line.end);
            source_line.mode = if whole
                && !leading_guard
                && (source_line.incoming.is_some()
                    || source_line.outgoing.is_some()
                    || item.expression(self.ast).is_none())
            {
                StatementSourceLineMode::WholeLintLine
            } else if source_line.follows_lint_line() || source_line.outgoing.is_some() {
                StatementSourceLineMode::PartialLintLine
            } else {
                // An isolated expression's head and suffix own the directive gaps.
                // Its body and optional punctuation can use the normal syntax layout.
                StatementSourceLineMode::Formatted
            };
        }
        if !sources.coverage.is_empty() {
            self.advance_statement_coverage(span, following, &mut sources.coverage, source_line);
        }
    }

    /// A leading guard reparses as an empty statement or the previous statement's
    /// terminator. It does not put the previous statement's code on this line.
    fn lint_line_expression_guard(
        &self,
        item: StatementItem,
        span: Span,
        line: Span,
        next: StatementItem,
        gap: Span,
    ) -> bool {
        let Some(terminator) = self.statement_source_terminator(span) else {
            return false;
        };
        if span.start != terminator.start()
            && (span.start >= line.start || self.statement_content_end(item) > line.start)
        {
            return false;
        }
        next.expression(self.ast).is_some()
            && self.source_position_starts_line(terminator.start())
            && self.source_content_mode(gap) == ContentMode::Formatted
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
        // A child that crosses a counted line boundary owns its internal layout.
        // A covered signature alone does not make its entire body verbatim.
        if ranges
            .first()
            .is_some_and(|range| range.start <= span.start && span.end <= range.end)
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
        self.format_indented_source_gap(prefix.unwrap_or(gap), SourceCommentText::Literal, writer)?;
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
            layout.start = self.format_node_head(head, layout.start, writer)?;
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
        let formatted = self.try_flat_candidate(
            writer,
            |formatter, writer| {
                formatter.format_prepared_statement(
                    statement,
                    span,
                    decorators,
                    layout,
                    StatementMode::Formatted,
                    head,
                    punctuation,
                    writer,
                )
            },
            |printed| printed.pending.is_none() && printed.punctuation_tail.is_none(),
        );
        if let Ok((mut printed, true)) = formatted {
            let end = printed.boundary.end();
            if end < span.end
                && self
                    .source(Span::new(end, span.end))
                    .trim_matches(is_source_whitespace)
                    == ";"
            {
                // This candidate already decided the terminator. A source-owned
                // brace gap starts after its original spelling.
                printed.boundary = printed.boundary.with_end(span.end);
            }
            return Ok(printed);
        }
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
        let mode = content.content_mode();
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
                    .with_punctuation_destination(layout.punctuation_destination)
                    .with_content_mode(mode),
                writer,
            )?;
            if matches!(content, StatementMode::SourceLine) {
                if output.pending.is_some() || output.punctuation_tail.is_some() {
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
            return self.finish_statement_with_punctuation_tail(
                content_end,
                tail,
                output.punctuation_tail,
                punctuation,
                writer,
            );
        }
        self.format_node_head(head, layout.start, writer)?;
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
                    layout.punctuation_destination,
                    |writer| writer.text("return"),
                    writer,
                )?;
                let punctuation = self.punctuation_for_expression_output(
                    punctuation,
                    layout.source_candidate,
                    span,
                    &output,
                );
                self.finish_statement_with_punctuation_tail(
                    argument.span(self.ast).end,
                    output.pending,
                    output.punctuation_tail,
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
                    layout.punctuation_destination,
                    |writer| writer.text("throw"),
                    writer,
                )?;
                let punctuation = self.punctuation_for_expression_output(
                    punctuation,
                    layout.source_candidate,
                    span,
                    &output,
                );
                self.finish_statement_with_punctuation_tail(
                    argument.span(self.ast).end,
                    output.pending,
                    output.punctuation_tail,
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
                    layout.punctuation_destination,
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
                    layout.punctuation_destination,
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
                            printing: StatementPrinting::Suppressed,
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
                    None,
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
        let terminal = item.terminal_statement(self.ast);
        let content = self.statement_content(terminal);
        if matches!(content, StatementContent::Complete(_))
            || item.closes_type_declaration(self.ast)
        {
            return boundary.grammar_end();
        }
        // The grammar of do-while allows the separator to be absent even
        // before a token that could otherwise extend a preceding expression.
        // Keep a source fence that already starts a different line.
        if terminal.is_do_while(self.ast)
            && self
                .statement_source_terminator(terminal.span(self.ast))
                .is_none_or(|terminator| {
                    self.source_line_breaks(content.end(), terminator.start()) == 0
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
            VerbatimContent::FormattedTerminator(end)
            | VerbatimContent::UnterminatedSource(end) => {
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
        self.finish_statement_with_punctuation_tail(content_end, tail, None, punctuation, writer)
    }

    fn finish_statement_with_punctuation_tail(
        &mut self,
        content_end: u32,
        tail: Option<ExpressionTail<'ast>>,
        punctuation_tail: Option<&'ast PunctuationTail<'ast>>,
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
                punctuation_tail,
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
                punctuation_tail,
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
            punctuation_tail,
        })
    }

    fn flush_statement_tail(
        &mut self,
        printed: PrintedStatement<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<StatementBoundary, FormatError> {
        debug_assert!(printed.punctuation_tail.is_none());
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
            None,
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
            None,
            writer,
        )
    }

    fn format_braced_body(
        &mut self,
        mut source: BodySource<'ast>,
        mode: ContentMode,
        inherited_lines: Option<&[Span]>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if let Some(range) = self.range.as_deref_mut()
            && let Some(span) = source.select_block(self.ast, range)
        {
            let mut block = super::range::RangeCapture::begin(
                self.allocator,
                &mut self.embedded_templates,
                range.formatted_arguments,
            );
            self.write_braced_body(source, mode, inherited_lines, &mut block.writer)?;
            self.range.as_mut().unwrap().finish_block(
                span,
                block,
                writer,
                &mut self.embedded_templates,
            );
            return Ok(());
        }
        self.write_braced_body(source, mode, inherited_lines, writer)
    }

    fn write_braced_body(
        &mut self,
        source: BodySource<'ast>,
        mode: ContentMode,
        inherited_lines: Option<&[Span]>,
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
            let coverage = inherited_lines.unwrap_or_else(|| self.coverage_lines.ranges(span));
            let items = StatementItems::new(directives, body);
            // Share the body's coverage with its statement frontier and brace gaps.
            let has_lint_lines = self.lint_line_intersects(content);
            let opening = if opening == LineConstraint::Unconstrained
                && has_lint_lines
                && self.lint_brace_owns_line(content.start - 1, span, enclosing_header, || {
                    items.first(ast).map(|item| item.span(ast))
                }) {
                let first = items.first(ast).map_or(content.end, |item| match item {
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
                        .first(ast)
                        .map(|first| Span::new(content.start, self.sequence_statement_start(first)))
                        .filter(|&gap| gap_is_covered(coverage, gap))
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
            if coverage
                .last()
                .is_some_and(|range| closing_gap.start < range.end)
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
        self.format_braced_body(BodySource::Module(body), mode, None, writer)
    }
}
