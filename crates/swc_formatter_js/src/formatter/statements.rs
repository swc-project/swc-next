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

use std::cell::OnceCell;

use self::boundary::{ContinuationBoundary, FollowingSyntax, StatementEnding, StatementGap};
pub(in crate::formatter) use self::boundary::{GuardPlacement, StatementSourceTail};
use self::tails::{StatementComments, StatementContent, StatementTailRelation, VerbatimContent};

use swc_next_ecma_ast::{
    Ast, BlockStatement, Comment, CommentKind, Decl, DeclData, Directive,
    ExportDefaultDeclarationKindData, Expr, ExprData, FunctionBody, GetSpan, Span, StaticBlock,
    Stmt, StmtData, SubRange, TsModuleBlock, TsType,
};

use super::comments::{CommentRunLayout, ExpressionTail, NodeHead};
use super::comments::{PunctuationDestination, PunctuationTail};
use super::decorators::StatementDecorators;
use super::expressions::{
    ExpressionContext, ExpressionPosition, ExpressionStart, StringStatement, TailBoundary,
    unparenthesized,
};
use super::line_layout::{FlatSeparator, LineConstraint};
use super::literals::StringContext;
use super::range::{BlockRangeTrigger, RangeFormatting, StatementRange};
use super::suppression::ContentMode;
use super::{Formatter, InputOrigin};
use crate::{FormatError, Semicolons, document::Writer};

#[derive(Clone, Copy)]
pub(super) enum StatementSequenceKind<'ast> {
    Program {
        hashbang_end: Option<u32>,
        has_source_items: bool,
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
    fn before(&mut self, item: StatementItem) -> Self {
        let before = *self;
        if matches!(item, StatementItem::Statement(_)) {
            *self = Self::Closed;
        }
        before
    }

    #[cold]
    fn needs_verbatim_barrier(self, item: StatementItem, ast: &Ast<'_>) -> bool {
        self == Self::Open
            && item
                .expression(ast)
                .is_some_and(|expr| matches!(ast.expr_data(expr), ExprData::StringLiteral(_)))
    }
}

/// Layout supplied by the real parent without bypassing statement ownership.
#[derive(Clone, Copy)]
struct StatementLayout {
    start: ExpressionStart,
    guard: Option<GuardPlacement>,
    string_statement: StringStatement,
    empty_block: EmptyBlock,
    source_candidate: ContinuationBoundary,
    punctuation_destination: PunctuationDestination,
}

pub(super) struct StatementSequence {
    pub(super) has_content: bool,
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

/// The cursor owns the lookahead for one statement list. A punctuation
/// decision can inspect the next tail before the printer reaches it.
struct StatementCursor {
    remaining: StatementItems,
    end: u32,
    // An initialized None records a gap without comments.
    pending_tail: OnceCell<Option<StatementComments>>,
}

impl StatementCursor {
    fn take_tail(
        &mut self,
        formatter: &Formatter<'_, '_>,
        current: &PreparedStatement,
        following: Option<u32>,
    ) -> Option<StatementComments> {
        self.pending_tail
            .take()
            .unwrap_or_else(|| self.prepare_tail(formatter, current, following))
    }

    fn peek_tail(
        &self,
        formatter: &Formatter<'_, '_>,
        next: &PreparedStatement,
    ) -> Option<&StatementComments> {
        self.pending_tail
            .get_or_init(|| {
                let following = self
                    .remaining
                    .first_nonempty(formatter.ast)
                    .map(|item| formatter.sequence_statement_start(item));
                self.prepare_tail(formatter, next, following)
            })
            .as_ref()
    }

    fn prepare_tail(
        &self,
        formatter: &Formatter<'_, '_>,
        current: &PreparedStatement,
        following: Option<u32>,
    ) -> Option<StatementComments> {
        let (limit, relation) = match following {
            Some(start) => (start, StatementTailRelation::Statement),
            None => (self.end, StatementTailRelation::Terminal),
        };
        formatter.statement_comments(current.item, current.span, limit, relation)
    }
}

impl StatementItems {
    pub(super) fn new(directives: Option<SubRange<Directive>>, body: SubRange<Stmt>) -> Self {
        Self {
            directives: directives.unwrap_or_else(SubRange::empty),
            body,
        }
    }

    /// A wrapper call can contain almost the entire program in a single
    /// callback. Its block reserves its own instructions, often in a separate
    /// recording. Keep the callee and all other arguments in the outer estimate.
    fn sole_call_callback_body(self, ast: &Ast<'_>) -> Option<Span> {
        if self.body.len() != 1 {
            return None;
        }
        let expression = self.first_nonempty(ast)?.expression(ast)?;
        let call = unparenthesized(ast, expression).as_call_expression(ast)?;
        let argument = ast.get_node_in_sub_range(call.arguments(ast).last()?);
        let callback = unparenthesized(ast, argument.as_expr(ast)?);
        let body = match ast.expr_data(callback) {
            ExprData::Function(function) => function.body(ast),
            ExprData::ArrowFunctionExpression(arrow) => arrow.body(ast).as_function_body(ast)?,
            _ => return None,
        };
        Some(body.span(ast))
    }

    fn first_nonempty(mut self, ast: &Ast<'_>) -> Option<StatementItem> {
        self.next_nonempty(ast)
    }

    /// Standalone empty statements are separators in the source gap. Their
    /// comments and any necessary punctuation belong to the surrounding syntax.
    fn next_nonempty(&mut self, ast: &Ast<'_>) -> Option<StatementItem> {
        while let Some(item) = self.next(ast) {
            if item.is_nonempty(ast) {
                return Some(item);
            }
        }
        None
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
    },
    Function(
        FunctionBody,
        Option<IncomingStatement>,
        StatementBodyLeading<'ast>,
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
            Self::Function(node, _, leading) => (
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
        }
        Some(span)
    }
}

enum BracedBodyLayout {
    Verbatim,
    Empty,
    Nonempty(LineConstraint),
}

struct PreparedStatement {
    item: StatementItem,
    span: Span,
    decorators: Option<StatementDecorators>,
    leading_mode: ContentMode,
    guard: Option<GuardPlacement>,
    prologue: DirectivePrologue,
}

impl PreparedStatement {
    fn needs_directive_barrier(&self, formatter: &Formatter<'_, '_>, mode: ContentMode) -> bool {
        mode == ContentMode::Verbatim
            && self
                .prologue
                .needs_verbatim_barrier(self.item, formatter.ast)
    }

    fn content_mode(&self, tail: Option<&StatementComments>) -> ContentMode {
        if self.leading_mode == ContentMode::Verbatim {
            return ContentMode::Verbatim;
        }
        tail.map_or(ContentMode::Formatted, |tail| tail.owners.targets.preceding)
    }
}

#[derive(Clone, Copy)]
enum StatementMode {
    Formatted,
    Verbatim(VerbatimContent),
}

impl StatementMode {
    fn content_mode(self) -> ContentMode {
        match self {
            Self::Formatted => ContentMode::Formatted,
            Self::Verbatim(_) => ContentMode::Verbatim,
        }
    }
}

impl StatementItem {
    fn is_nonempty(self, ast: &Ast<'_>) -> bool {
        !matches!(self, Self::Statement(node) if matches!(ast.stmt_data(node), StmtData::EmptyStatement(_)))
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
        let expression = unparenthesized(ast, self.expression(ast)?);
        let identifier = expression.as_identifier_reference(ast)?;
        Some(ast.get_utf8(identifier.name(ast)))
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
}

impl StatementPunctuation {
    fn punctuation_destination(self) -> PunctuationDestination {
        match self {
            Self::Canonical(_) => PunctuationDestination::Terminator,
            Self::Source(_) => PunctuationDestination::Local,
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
    /// A required empty body does not guard the next expression.
    EmptyBody {
        end: u32,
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
            | Self::EmptyBody { end }
            | Self::SourceEnd { end, .. }
            | Self::GrammarEnd { end, .. } => end,
        }
    }

    fn has_terminator(self) -> bool {
        match self {
            Self::Hashbang { .. } | Self::EmptyBody { .. } => true,
            Self::SourceEnd { has_terminator, .. } | Self::GrammarEnd { has_terminator, .. } => {
                has_terminator
            }
        }
    }

    fn guards_expression(self) -> bool {
        matches!(
            self,
            Self::GrammarEnd { .. }
                | Self::SourceEnd {
                    has_terminator: true,
                    ..
                }
        )
    }

    fn with_end(self, end: u32) -> Self {
        match self {
            Self::Hashbang { .. } => Self::Hashbang { end },
            Self::EmptyBody { .. } => Self::EmptyBody { end },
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
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_statement_sequence(
        &mut self,
        statements: StatementItems,
        span: Span,
        kind: StatementSequenceKind<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<StatementSequence, FormatError> {
        let code_fence = matches!(kind, StatementSequenceKind::Program { .. })
            && self.input_origin == InputOrigin::CodeFence;
        if self.range.is_some() {
            self.write_statement_sequence::<true, true>(statements, span, kind, code_fence, writer)
        } else if code_fence || self.has_suppression {
            self.write_statement_sequence::<false, true>(statements, span, kind, code_fence, writer)
        } else {
            self.write_statement_sequence::<false, false>(
                statements, span, kind, code_fence, writer,
            )
        }
    }

    fn write_statement_sequence<const RANGE: bool, const SOURCE_BOUNDARIES: bool>(
        &mut self,
        statements: StatementItems,
        span: Span,
        kind: StatementSequenceKind<'ast>,
        code_fence: bool,
        outer_writer: &mut Writer<'ast>,
    ) -> Result<StatementSequence, FormatError> {
        let ast = self.ast;
        if !RANGE {
            // Estimate the sequence's share of the program's nodes using its source span.
            // Each node can add instructions for text, delimiters, and layout.
            let mut bytes = span.end.saturating_sub(span.start);
            if matches!(kind, StatementSequenceKind::Program { .. })
                && let Some(body) = statements.sole_call_callback_body(ast)
            {
                bytes = bytes.saturating_sub(body.end.saturating_sub(body.start));
            }
            let nodes = (ast.node_count() as u64 * u64::from(bytes))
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
        let string_statement = kind.string_statement();
        let mut prologue = match kind {
            StatementSequenceKind::Program { .. }
            | StatementSequenceKind::Function { .. }
            | StatementSequenceKind::Module => DirectivePrologue::Open,
            _ => DirectivePrologue::Closed,
        };
        let mut first_statement = true;
        let mut previous_span_end = hashbang_end.unwrap_or(span.start);
        let has_suppression = SOURCE_BOUNDARIES && self.has_suppression;
        let mut cursor = StatementCursor {
            remaining: statements,
            end: span.end,
            pending_tail: OnceCell::new(),
        };
        let mut pending =
            self.prepare_next_statement(&mut cursor.remaining, incoming, &mut prologue);
        while let Some(prepared) = pending {
            pending = self.prepare_next_statement(&mut cursor.remaining, incoming, &mut prologue);
            let PreparedStatement {
                item: statement,
                span: statement_span,
                decorators,
                ..
            } = prepared;
            let leading_gap = Span::new(
                previous.map_or(span.start, StatementBoundary::end),
                statement_span.start,
            );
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
            let limit = following.unwrap_or(span.end);
            let statement_comments = if has_suppression {
                cursor.take_tail(self, &prepared, following)
            } else if following.is_some()
                && (self
                    .comments
                    .first()
                    .is_some_and(|comment| comment.span.end <= limit)
                    || self.comments.has_claimed_after(statement_span.start))
            {
                cursor.prepare_tail(self, &prepared, following)
            } else {
                None
            };
            if has_suppression
                && let Some(tail) = statement_comments.as_ref()
                && tail.owners.targets.following == ContentMode::Verbatim
                && let Some(next) = pending.as_mut()
            {
                next.leading_mode = ContentMode::Verbatim;
            }
            // Only the first head has no preceding tail to resolve its directives.
            // Later leading gaps also contain comments left for the head by layout.
            let mode = if !has_suppression {
                prepared.leading_mode
            } else if first_statement
                && self.source_content_mode(leading_gap) == ContentMode::Verbatim
            {
                ContentMode::Verbatim
            } else {
                prepared.content_mode(statement_comments.as_ref())
            };
            if RANGE && mode == ContentMode::Verbatim {
                self.preserve_range_in(statement_span);
            }
            if typescript_asi && previous.is_some_and(StatementBoundary::has_terminator) {
                shift = boundary::ShiftContinuation::default();
            }
            let content = if mode == ContentMode::Verbatim {
                let grammar = self.statement_content(statement);
                StatementMode::Verbatim(self.verbatim_sequence_content(
                    statement,
                    statement_span,
                    grammar,
                ))
            } else {
                StatementMode::Formatted
            };
            // A fence delimits a lone JSX example at both ends. Count only
            // retained statements so a discarded ASI guard cannot change the next pass.
            let fenced_jsx = SOURCE_BOUNDARIES
                && code_fence
                && first_statement
                && pending.is_none()
                && statement.expression(ast).is_some_and(|expression| {
                    matches!(
                        self.expression_data(expression),
                        ExprData::JsxElement(_) | ExprData::JsxFragment(_)
                    )
                });
            if (as_needed || RANGE && outside_range)
                && let Some(next) = pending.as_mut()
                && let Some(comments) = &statement_comments
            {
                let start = if outside_range {
                    comments.binding_start.max(statement_span.end)
                } else {
                    comments.binding_start
                };
                next.prepare_guard(self, start);
            }
            let gap = StatementGap {
                current: &prepared,
                content,
                next: pending.as_ref(),
                next_is_unformatted: range_end.is_some(),
                lookahead: has_suppression.then_some(&cursor),
                kind,
            };
            let semicolons = if fenced_jsx && matches!(content, StatementMode::Formatted) {
                Semicolons::AsNeeded
            } else {
                self.options.semicolons
            };
            let mut ending =
                gap.resolve(self, semicolons, statement_comments.as_ref(), &mut shift)?;
            let range_separator = match range_end {
                Some(selection) => gap.resolve_range_end(self, &mut ending, selection)?,
                None => None,
            };
            let StatementEnding {
                punctuation,
                continuation: source_candidate,
            } = ending;
            let leading = self.comments.claim_between(leading_gap)?;
            let leading = if range_start {
                self.range_leading_comments(leading, span)
            } else {
                leading
            };
            let next_start = leading
                .first()
                .map_or(statement_span.start, |comment| comment.span.start);
            let mut start = if fenced_jsx {
                boundary::StatementStart::GUARDED
            } else {
                boundary::StatementStart::resolve(self, previous, &prepared, mode)
            };
            if range_start && let Some(previous) = previous {
                start.after_unformatted(previous, || {
                    prepared.needs_previous_terminator(self, kind, || mode)
                })?;
            }
            let expression_start = start.expression;
            if let Some(boundary) = previous {
                let writer = StatementRange::writer(range.as_mut(), outer_writer);
                let constraint = closing_gap.unwrap_or(LineConstraint::Unconstrained);
                if !matches!(boundary, StatementBoundary::Hashbang { .. }) {
                    constraint.write(writer, FlatSeparator::Empty, Writer::hard_line);
                }
                if constraint == LineConstraint::Unconstrained {
                    let gap_start = previous_span_end.max(boundary.end());
                    let before_separator = boundary.end() < gap_start
                        && self.next_line_is_empty(boundary.end(), gap_start.min(next_start));
                    // A leading comment inside the previous statement prints before
                    // its following gap; do not project that gap ahead of the comment.
                    let after_separator =
                        gap_start < next_start && self.next_line_is_empty(gap_start, next_start);
                    if before_separator || after_separator {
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
                let head_start = transferred
                    .first()
                    .map_or(next_start, |comment| comment.span.start.min(next_start));
                range.as_mut().unwrap().begin(
                    self,
                    head_start,
                    start.terminate_previous.then_some(previous_span_end),
                );
            }
            let writer = StatementRange::writer(range.as_mut(), outer_writer);
            if !transferred.is_empty() {
                self.format_comment_run(
                    transferred,
                    CommentRunLayout::Leading(statement_span.start),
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
                _ if outside_range => {
                    self.format_node_head(head, expression_start, writer)?;
                    self.format_verbatim(statement_span, writer)?;
                    let boundary = StatementBoundary::SourceEnd {
                        end: statement_span.end,
                        has_terminator: self.statement_source_terminator(statement_span).is_some(),
                    };
                    match statement {
                        StatementItem::Statement(node) => {
                            self.source_grammar_boundary(node, boundary)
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
                    let braced_body = if first_statement
                        && matches!(kind, StatementSequenceKind::Case { .. })
                        && mode == ContentMode::Formatted
                        && let StmtData::BlockStatement(block) = ast.stmt_data(statement)
                    {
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
                        if incoming.is_some() || has_leading {
                            Some((block, incoming, has_leading))
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some((block, incoming, has_leading)) = braced_body {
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
                            },
                            mode,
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
                            guard: prepared.guard,
                            string_statement,
                            empty_block: EmptyBlock::Expanded,
                            source_candidate,
                            punctuation_destination: punctuation.punctuation_destination(),
                        };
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
            };
            let (statement_end, following_start) = range_separator
                .as_ref()
                .map_or((statement_span.end, limit), |separator| {
                    (separator.content_end, separator.terminator.start())
                });
            printed.retain_pending_before(following_start);
            first_statement = false;
            let following_gap = self.format_statement_tail(
                &mut printed,
                tails::StatementTailLayout {
                    limit: following_start,
                    has_following: following.is_some(),
                    comments: statement_comments.as_ref(),
                },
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
                if range_separator.is_some() {
                    self.format_verbatim(Span::new(end, statement_span.end), outer_writer)?;
                    printed.boundary = StatementBoundary::SourceEnd {
                        end: statement_span.end,
                        has_terminator: true,
                    };
                }
            }
            previous_span_end = statement_span.end;
            previous = Some(printed.boundary);
            closing_gap = following_gap;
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
        Ok(StatementSequence {
            has_content: !first_statement || !dangling.is_empty() || !transferred.is_empty(),
            closing_gap,
            dangling_line: dangling
                .last()
                .or_else(|| transferred.last())
                .copied()
                .filter(|comment| comment.kind == CommentKind::Line),
        })
    }

    fn prepare_next_statement(
        &self,
        statements: &mut StatementItems,
        incoming: Option<IncomingStatement>,
        prologue: &mut DirectivePrologue,
    ) -> Option<PreparedStatement> {
        let item = statements.next_nonempty(self.ast)?;
        let decorators = match item {
            StatementItem::Statement(node) => self.statement_decorators(node),
            StatementItem::Directive(_) => None,
        };
        let (span, decorators) = match decorators {
            Some((span, decorators)) => (span, Some(decorators)),
            None => (item.span(self.ast), None),
        };
        Some(PreparedStatement {
            item,
            span,
            decorators,
            leading_mode: incoming
                .filter(|target| target.span == span)
                .map_or(ContentMode::Formatted, |target| target.mode),
            guard: None,
            prologue: prologue.before(item),
        })
    }

    fn sequence_statement_start(&self, item: StatementItem) -> u32 {
        match item {
            StatementItem::Statement(node) => self
                .statement_decorators(node)
                .map_or_else(|| node.span(self.ast).start, |(span, _)| span.start),
            StatementItem::Directive(node) => node.span(self.ast).start,
        }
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
            let output = self.format_statement_expression(
                expression,
                head,
                layout.guard,
                ExpressionContext::at(ExpressionPosition::Statement(layout.string_statement))
                    .with_expression_start(layout.start)
                    .with_tail_boundary(punctuation.tail_boundary())
                    .with_punctuation_destination(layout.punctuation_destination)
                    .with_content_mode(mode),
                writer,
            )?;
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
                Ok(StatementBoundary::EmptyBody {
                    end: node.span(self.ast).end,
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
                self.format_labeled_statement(node, punctuation, layout.source_candidate, writer)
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
                    // The formatted loop ends at its closing parenthesis. A
                    // source guard on the next line must not be replayed
                    // between the ignore directive and its expression.
                    printed.boundary = printed.boundary.grammar_end();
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
                    },
                    mode,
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
                printed.boundary = self.source_grammar_boundary(statement, printed.boundary);
                Ok(printed)
            }
        }
    }

    fn source_grammar_boundary(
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
            // A leading ASI guard parses as the preceding statement's
            // terminator. Keep the comment gap on either pass.
            if let Some(&last) = comments.last().or_else(|| source_comments.last()) {
                self.comment_gap_after_constraint(last, terminator.start)
                    .write(writer, FlatSeparator::Empty, |_| {});
            } else if self.line_breaks(content_end, terminator.start) != 0 {
                writer.hard_line();
            }
            writer.text(";");
            return Ok(PrintedStatement {
                boundary: StatementBoundary::SourceEnd {
                    end: source_end,
                    has_terminator: true,
                },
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
        StatementItems::new(Some(body.directives(self.ast)), body.body(self.ast))
            .first_nonempty(self.ast)
            .is_some()
    }

    pub(super) fn format_function_body(
        &mut self,
        body: FunctionBody,
        mode: ContentMode,
        incoming: Option<IncomingStatement>,
        leading: StatementBodyLeading<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.comments.claim(leading.comments())?;
        self.format_braced_body(BodySource::Function(body, incoming, leading), mode, writer)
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
        let items = StatementItems::new(directives, body);
        if let Some(first) = items.first_nonempty(self.ast) {
            let gap = Span::new(content.start, first.span(self.ast).start);
            return BracedBodyLayout::Nonempty(self.child_opening_constraint(gap));
        }
        let dangling = self.source_comments_in_range(content);
        if self.content_mode(dangling) == ContentMode::Verbatim {
            BracedBodyLayout::Verbatim
        } else if dangling.is_empty() && leading.comments().is_empty() {
            BracedBodyLayout::Empty
        } else {
            BracedBodyLayout::Nonempty(LineConstraint::Unconstrained)
        }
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
            writer,
        )
    }

    fn format_braced_body(
        &mut self,
        mut source: BodySource<'ast>,
        mode: ContentMode,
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
            self.write_braced_body(source, mode, &mut block.writer)?;
            self.range.as_mut().unwrap().finish_block(
                span,
                block,
                writer,
                &mut self.embedded_templates,
            );
            return Ok(());
        }
        self.write_braced_body(source, mode, writer)
    }

    fn write_braced_body(
        &mut self,
        source: BodySource<'ast>,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;

        let (span, directives, body, kind, empty_layout, leading) = match source {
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
            ),
            BodySource::Module(module) => (
                module.span(ast),
                Some(module.directives(ast)),
                module.body(ast),
                StatementSequenceKind::Module,
                EmptyBlock::Compact,
                StatementBodyLeading::empty(),
            ),
            BodySource::Function(function, incoming, leading) => (
                function.span(ast),
                Some(function.directives(ast)),
                function.body(ast),
                StatementSequenceKind::Function { incoming, leading },
                EmptyBlock::Compact,
                leading,
            ),
        };
        let content = Span::new(span.start + 1, span.end - 1);
        let opening =
            match self.prepare_braced_body_layout(content, directives, body, mode, leading) {
                BracedBodyLayout::Verbatim => return self.format_remaining_verbatim(span, writer),
                BracedBodyLayout::Empty => None,
                BracedBodyLayout::Nonempty(opening) => Some(opening),
            };
        writer.text("{");
        if let Some(opening) = opening {
            let items = StatementItems::new(directives, body);
            let _scope = self.anonymous_recursion_scope()?;
            let sequence = writer.indent(|writer| {
                opening.write(writer, FlatSeparator::Space, Writer::hard_line);
                self.format_statement_sequence(items, content, kind, writer)
            })?;
            let closing = sequence
                .closing_gap
                .unwrap_or(LineConstraint::Unconstrained);
            closing.write(writer, FlatSeparator::Space, Writer::hard_line);
        } else if matches!(empty_layout, EmptyBlock::Expanded) {
            writer.hard_line();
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
        self.format_braced_body(BodySource::Module(body), mode, writer)
    }
}
