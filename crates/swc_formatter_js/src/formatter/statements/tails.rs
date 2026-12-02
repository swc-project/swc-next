//! Source ownership of suppression and annotation packets at statement boundaries.

mod trailing_comments;

use swc_next_ecma_ast::{Comment, CommentKind, Decl, DeclData, GetSpan, Span, StmtData};

use super::{Formatter, StatementItem, StatementSourceTerminator};
use crate::formatter::comments::CommentBinding;
use crate::formatter::line_layout::LineConstraint;
use crate::formatter::source::is_source_whitespace;
use crate::formatter::suppression::{ContentMode, SuppressionPosition};

#[derive(Clone, Copy)]
pub(super) enum StatementTailRelation {
    Terminal,
    Statement,
    Keyword,
}

#[derive(Clone, Copy)]
enum StatementTailOwner {
    Current,
    Following,
    Enclosing,
}

#[derive(Clone, Copy)]
pub(super) struct StatementTailModes {
    pub(super) current: ContentMode,
    pub(super) following: ContentMode,
    pub(super) enclosing: ContentMode,
}

pub(super) struct StatementAnnotationTail<'ast> {
    pub(super) comments: &'ast [Comment],
    pub(super) end: u32,
    pub(super) suppression: StatementTailModes,
    pub(super) following_gap: Option<LineConstraint>,
}

pub(super) struct OmittedStatementTail<'ast> {
    comments: &'ast [Comment],
    binding: CommentBinding,
    pub(super) source_gap: Span,
    has_following_comments: bool,
}

/// Retains an empty statement after the preceding statement's source span.
#[derive(Clone, Copy)]
pub(super) struct StatementSourcePacket {
    pub(super) span: Span,
    pub(super) following: LineConstraint,
}

pub(super) struct StatementSuppressionTail {
    pub(super) content: StatementContent,
    pub(super) terminator: Option<StatementSourceTerminator>,
    pub(super) modes: StatementTailModes,
    pub(super) following_gap: Option<LineConstraint>,
    pub(super) source_packet: Option<StatementSourcePacket>,
}

#[derive(Clone, Copy)]
pub(super) enum StatementContent {
    Semicolon(u32),
    Complete(u32),
}

impl StatementContent {
    pub(super) fn end(self) -> u32 {
        match self {
            Self::Semicolon(end) | Self::Complete(end) => end,
        }
    }
}

/// Prepared source boundary for a statement printed verbatim.
/// The retained envelope can surround a protected descendant; it does not
/// identify the consumer's ignored target. Grammar content ends stay separate:
/// a declaration can own its source terminator while an export wrapper does not.
#[derive(Clone, Copy)]
pub(super) enum VerbatimContent {
    SourceNode,
    /// A source-owned terminator is absent. A guard belongs on this tail:
    /// a leading guard would become part of the verbatim node on reparse.
    UnterminatedSource(u32),
    FormattedTerminator(u32),
}

impl From<StatementContent> for VerbatimContent {
    fn from(content: StatementContent) -> Self {
        match content {
            StatementContent::Semicolon(end) => Self::FormattedTerminator(end),
            StatementContent::Complete(_) => Self::SourceNode,
        }
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn verbatim_sequence_content(
        &self,
        item: StatementItem,
        span: Span,
        content: StatementContent,
    ) -> VerbatimContent {
        let raw = self.verbatim_statement_content(item, content);
        if matches!(
            (raw, content),
            (VerbatimContent::SourceNode, StatementContent::Semicolon(_))
        ) && self.statement_source_terminator(span).is_none()
        {
            VerbatimContent::UnterminatedSource(span.end)
        } else {
            raw
        }
    }

    pub(super) fn verbatim_statement_content(
        &self,
        item: StatementItem,
        content: StatementContent,
    ) -> VerbatimContent {
        if let StatementItem::Statement(node) = item {
            match self.ast.stmt_data(node) {
                StmtData::Declaration(declaration) => {
                    return self.verbatim_declaration_content(declaration, Some(content));
                }
                StmtData::TsExportAssignment(_) | StmtData::TsNamespaceExportDeclaration(_) => {
                    return VerbatimContent::SourceNode;
                }
                _ => {}
            }
        }
        content.into()
    }

    pub(super) fn verbatim_declaration_content(
        &self,
        declaration: Decl,
        prepared: Option<StatementContent>,
    ) -> VerbatimContent {
        if matches!(
            self.ast.decl_data(declaration),
            DeclData::VariableDeclaration(_)
        ) {
            VerbatimContent::FormattedTerminator(
                prepared
                    .unwrap_or_else(|| self.declaration_content(declaration))
                    .end(),
            )
        } else {
            VerbatimContent::SourceNode
        }
    }

    /// Probe the lexical tail before following a compound statement's final body.
    pub(super) fn prepare_statement_suppression_tail(
        &self,
        statement: StatementItem,
        limit: u32,
        relation: StatementTailRelation,
    ) -> Option<StatementSuppressionTail> {
        if !self.has_suppression {
            return None;
        }
        let span = statement.span(self.ast);
        self.prepare_statement_suppression_tail_at(statement, span, limit, relation)
    }

    pub(super) fn prepare_statement_suppression_tail_at(
        &self,
        statement: StatementItem,
        span: Span,
        limit: u32,
        relation: StatementTailRelation,
    ) -> Option<StatementSuppressionTail> {
        let scope = Span::new(span.start, limit);
        if !self.has_suppression_in(scope) {
            return None;
        }
        let comments = self.source_comments_in_range(scope);
        let mut first = comments.len();
        let mut following = limit;
        let mut suppression = false;
        for (index, comment) in comments.iter().enumerate().rev() {
            let gap = self.source(Span::new(comment.span.end, following));
            if !gap
                .chars()
                .all(|character| is_source_whitespace(character) || character == ';')
            {
                break;
            }
            first = index;
            following = comment.span.start;
            suppression |= self.has_suppression_in(comment.span);
        }
        if !suppression {
            return None;
        }
        let content = self.statement_content(statement);
        let content_end = content.end();
        let comments = &comments[first..];
        let first = comments.partition_point(|comment| comment.span.start < content_end);
        let comments = &comments[first..];
        if self.content_mode(comments) != ContentMode::Verbatim {
            return None;
        }
        let source_terminator = self.statement_source_terminator(span);
        let split = source_terminator.map_or(0, |terminator| {
            comments.partition_point(|comment| comment.span.end <= terminator.start)
        });
        let (before, after) = comments.split_at(split);
        let child_tail = matches!(statement, StatementItem::Statement(node)
            if matches!(self.ast.stmt_data(node), StmtData::Declaration(declaration)
                if matches!(self.ast.decl_data(declaration), DeclData::TsTypeAliasDeclaration(_))));
        // The alias prepares its own type tail; only packets after its terminator
        // select the whole statement.
        let modes =
            self.statement_tail_modes(if child_tail { after } else { comments }, limit, relation);
        let terminator =
            source_terminator.filter(|_| self.content_mode(before) == ContentMode::Verbatim);
        let following_gap = match (modes.following, after.is_empty(), terminator, relation) {
            (ContentMode::Verbatim, true, Some(terminator), StatementTailRelation::Statement) => {
                Some(self.source_line_constraint(terminator.start + 1, limit))
            }
            _ => None,
        };
        let source_packet = if modes.current == ContentMode::Verbatim {
            self.statement_source_packet(span, content_end, comments, limit)
        } else {
            None
        };
        Some(StatementSuppressionTail {
            content,
            terminator,
            modes,
            following_gap,
            source_packet,
        })
    }

    /// Empty sequence semicolons can separate distinct, already active ignore owners.
    fn statement_source_packet(
        &self,
        statement: Span,
        content_end: u32,
        comments: &[Comment],
        limit: u32,
    ) -> Option<StatementSourcePacket> {
        let mut previous = content_end;
        let mut empty_terminator = false;
        let mut preserve = false;
        for &comment in comments {
            let gap = self.source(Span::new(previous, comment.span.start));
            if !gap
                .chars()
                .all(|character| is_source_whitespace(character) || character == ';')
            {
                return None;
            }
            if comment.span.start >= statement.end {
                let start = previous.max(statement.end);
                empty_terminator |= self
                    .source(Span::new(start, comment.span.start))
                    .contains(';');
            }
            preserve |= empty_terminator && self.has_suppression_in(comment.span);
            previous = comment.span.end;
        }
        if !preserve {
            return None;
        }
        let remaining = self.source(Span::new(previous, limit));
        let end = remaining
            .rfind(';')
            .map_or(previous, |offset| previous + offset as u32 + 1);
        Some(StatementSourcePacket {
            span: Span::new(content_end, end),
            following: self.source_line_constraint(end, limit),
        })
    }

    pub(super) fn statement_content_end(&self, item: StatementItem) -> u32 {
        self.statement_content(item).end()
    }

    pub(super) fn statement_content(&self, item: StatementItem) -> StatementContent {
        use StatementContent::{Complete, Semicolon};

        let mut statement = match item {
            StatementItem::Directive(node) => {
                return Semicolon(node.expression(self.ast).span(self.ast).end);
            }
            StatementItem::Statement(statement) => statement,
        };
        loop {
            match self.ast.stmt_data(statement) {
                StmtData::IfStatement(node) => {
                    statement = match node.alternate(self.ast) {
                        Some(alternate) => alternate,
                        None => node.consequent(self.ast),
                    };
                }
                StmtData::ForStatement(node) => statement = node.body(self.ast),
                StmtData::ForInStatement(node) => statement = node.body(self.ast),
                StmtData::ForOfStatement(node) => statement = node.body(self.ast),
                StmtData::WhileStatement(node) => {
                    statement = node.body(self.ast);
                }
                StmtData::DoWhileStatement(node) => {
                    let expression = node.test(self.ast).span(self.ast);
                    let end = node.span(self.ast).end;
                    let span = Span::new(expression.end, end);
                    let closing = self.find_source_token(span, ")");
                    return Semicolon(closing.map_or(end, |closing| closing + 1));
                }
                StmtData::WithStatement(node) => {
                    statement = node.body(self.ast);
                }
                StmtData::LabeledStatement(node) => {
                    statement = node.body(self.ast);
                }
                StmtData::BreakStatement(node) => {
                    let end = node
                        .label(self.ast)
                        .map_or(node.span(self.ast).start + "break".len() as u32, |label| {
                            label.span(self.ast).end
                        });
                    return Semicolon(end);
                }
                StmtData::ContinueStatement(node) => {
                    let end = node.label(self.ast).map_or(
                        node.span(self.ast).start + "continue".len() as u32,
                        |label| label.span(self.ast).end,
                    );
                    return Semicolon(end);
                }
                StmtData::ExpressionStatement(node) => {
                    return Semicolon(node.expression(self.ast).span(self.ast).end);
                }
                StmtData::ReturnStatement(node) => {
                    let end = node.argument(self.ast).map_or(
                        node.span(self.ast).start + "return".len() as u32,
                        |argument| argument.span(self.ast).end,
                    );
                    return Semicolon(end);
                }
                StmtData::ThrowStatement(node) => {
                    return Semicolon(node.argument(self.ast).span(self.ast).end);
                }
                StmtData::Declaration(declaration) => {
                    return self.declaration_content(declaration);
                }
                StmtData::ImportDeclaration(node) => {
                    return Semicolon(self.module_source_content_end(
                        node.source(self.ast),
                        node.attributes(self.ast),
                        node.span(self.ast).end,
                    ));
                }
                StmtData::ExportAllDeclaration(node) => {
                    return Semicolon(self.module_source_content_end(
                        node.source(self.ast),
                        node.attributes(self.ast),
                        node.span(self.ast).end,
                    ));
                }
                StmtData::ExportNamedDeclaration(node) => {
                    return node.declaration(self.ast).map_or_else(
                        || Semicolon(self.module_named_content_end(node)),
                        |declaration| self.declaration_content(declaration),
                    );
                }
                StmtData::ExportDefaultDeclaration(node) => {
                    let declaration = node.declaration(self.ast);
                    return match self.ast.export_default_declaration_kind_data(declaration) {
                        swc_next_ecma_ast::ExportDefaultDeclarationKindData::Expr(expression) => {
                            Semicolon(expression.span(self.ast).end)
                        }
                        swc_next_ecma_ast::ExportDefaultDeclarationKindData::TsFunction(
                            function,
                        ) => self.declaration_content(Decl::TsFunction(function)),
                        _ => Complete(declaration.span(self.ast).end),
                    };
                }
                StmtData::TsExportAssignment(node) => {
                    return Semicolon(node.expression(self.ast).span(self.ast).end);
                }
                StmtData::TsNamespaceExportDeclaration(node) => {
                    return Semicolon(node.id(self.ast).span(self.ast).end);
                }
                StmtData::DebuggerStatement(node) => {
                    return Semicolon(node.span(self.ast).start + "debugger".len() as u32);
                }
                _ => return Complete(statement.span(self.ast).end),
            }
        }
    }

    pub(super) fn declaration_content_end(&self, declaration: Decl) -> u32 {
        self.declaration_content(declaration).end()
    }

    fn declaration_content(&self, declaration: Decl) -> StatementContent {
        use StatementContent::{Complete, Semicolon};

        let variable = match self.ast.decl_data(declaration) {
            DeclData::TsFunction(function) => {
                let end = function
                    .return_type(self.ast)
                    .map_or(function.params(self.ast).span(self.ast).end, |annotation| {
                        annotation.span(self.ast).end
                    });
                return Semicolon(end);
            }
            DeclData::VariableDeclaration(variable) => variable,
            DeclData::TsTypeAliasDeclaration(alias) => {
                return Semicolon(alias.type_annotation(self.ast).span(self.ast).end);
            }
            DeclData::TsModuleDeclaration(node) => return self.namespace_source_content(node),
            DeclData::TsGlobalDeclaration(node) => {
                return Complete(node.body(self.ast).span(self.ast).end);
            }
            DeclData::TsImportEqualsDeclaration(node) => {
                return Semicolon(node.module_reference(self.ast).span(self.ast).end);
            }
            _ => return Complete(declaration.span(self.ast).end),
        };
        let Some(last) = variable.declarators(self.ast).last() else {
            return Complete(variable.span(self.ast).end);
        };
        Semicolon(self.ast.get_node_in_sub_range(last).span(self.ast).end)
    }

    pub(in crate::formatter) fn statement_source_terminator(
        &self,
        span: Span,
    ) -> Option<StatementSourceTerminator> {
        let start = span.end.checked_sub(1)?;
        (self.ast.source().as_bytes().get(start as usize) == Some(&b';'))
            .then_some(StatementSourceTerminator { start })
    }

    pub(super) fn prepare_statement_annotation_tail(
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
        let before_empty = !following.is_nonempty(self.ast);
        if before_empty {
            if !self.has_suppression {
                return None;
            }
        } else if !matches!(
            self.statement_content(statement),
            StatementContent::Semicolon(_)
        ) {
            return None;
        }
        let span = Span::new(statement_span.end, self.sequence_statement_start(following));
        let comments = if span.end < following_start {
            &comments[..comments.partition_point(|comment| comment.span.end <= span.end)]
        } else {
            comments
        };
        let mut end = span.start;
        let mut count = 0;
        for &comment in comments {
            let gap = self.source(Span::new(end, comment.span.start));
            if before_empty && self.source_line_breaks(end, comment.span.start) != 0
                || !gap.chars().all(is_source_whitespace)
            {
                break;
            }
            end = comment.span.end;
            count += 1;
            if before_empty && comment.kind == CommentKind::Line {
                break;
            }
        }
        let comments = &comments[..count];
        let suppression = if before_empty {
            let current = self.content_mode(comments);
            if current == ContentMode::Formatted
                && (!self.has_target_annotations
                    || !comments
                        .iter()
                        .any(|&comment| self.comment_has_target_annotation(comment)))
            {
                return None;
            }
            StatementTailModes {
                current,
                following: ContentMode::Formatted,
                enclosing: ContentMode::Formatted,
            }
        } else {
            self.statement_tail_modes(comments, span.end, StatementTailRelation::Statement)
        };
        let previous_ignore = before_empty || suppression.current == ContentMode::Verbatim;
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

        let following_gap = (suppression.following == ContentMode::Verbatim)
            .then(|| self.source_line_constraint(end, following_start));
        Some(StatementAnnotationTail {
            comments,
            end,
            suppression,
            following_gap,
        })
    }

    fn statement_tail_modes(
        &self,
        mut comments: &[Comment],
        following_start: u32,
        relation: StatementTailRelation,
    ) -> StatementTailModes {
        let mut modes = StatementTailModes {
            current: ContentMode::Formatted,
            following: ContentMode::Formatted,
            enclosing: ContentMode::Formatted,
        };
        if !self.has_suppression {
            return modes;
        }
        while !comments.is_empty() {
            let count = comments
                .windows(2)
                .position(|pair| {
                    self.source_line_breaks(pair[0].span.end, pair[1].span.start) != 0
                        || self
                            .source(Span::new(pair[0].span.end, pair[1].span.start))
                            .contains(';')
                })
                .map_or(comments.len(), |index| index + 1);
            let (run, remaining) = comments.split_at(count);
            let following = remaining
                .first()
                .map_or(following_start, |comment| comment.span.start);
            let position = self.suppression_position(run, following);
            let owner = match (position, relation) {
                (Some(SuppressionPosition::OwnLine), StatementTailRelation::Keyword) => {
                    StatementTailOwner::Enclosing
                }
                (Some(SuppressionPosition::OwnLine), StatementTailRelation::Statement) => {
                    StatementTailOwner::Following
                }
                (Some(SuppressionPosition::Inline), StatementTailRelation::Statement) => {
                    let end = run.last().map_or(following, |comment| comment.span.end);
                    if self.source(Span::new(end, following)).contains(';') {
                        StatementTailOwner::Current
                    } else {
                        StatementTailOwner::Following
                    }
                }
                (Some(_), _) => StatementTailOwner::Current,
                (None, _) => {
                    comments = remaining;
                    continue;
                }
            };
            match owner {
                StatementTailOwner::Current => modes.current = ContentMode::Verbatim,
                StatementTailOwner::Following => modes.following = ContentMode::Verbatim,
                StatementTailOwner::Enclosing => modes.enclosing = ContentMode::Verbatim,
            }
            comments = remaining;
        }
        modes
    }
}

#[cfg(test)]
mod tests {
    use super::{ContentMode, StatementItem, StatementTailRelation};
    use crate::formatter::test_support::{assert_output_after_claims, with_statement_claims};
    use swc_next_ecma_ast::GetSpan;

    #[test]
    fn statement_gap_comments() {
        let source = "a;\n/* prettier-ignore */ [ 1 ];";
        with_statement_claims(source, |formatter, statement| {
            let limit = source.find('[').unwrap() as u32;
            let tail = formatter
                .prepare_statement_suppression_tail(
                    StatementItem::Statement(statement),
                    limit,
                    StatementTailRelation::Statement,
                )
                .unwrap();
            assert!(tail.modes.following == ContentMode::Verbatim);
        });

        let source = "a; /* tail */ ; /* @__PURE__ */ call();";
        with_statement_claims(source, |formatter, statement| {
            let ast = formatter.ast;
            let body = ast.root_program().body(ast);
            let omitted = body.get_node(ast, 1).unwrap().span(ast);
            let following = body.get_node(ast, 2).unwrap().span(ast);
            let tail = formatter.prepare_omitted_statement_tail(
                statement.span(ast).end,
                omitted,
                Some(following.start),
                following.end,
            );
            assert_eq!(tail.comments, &ast.comments()[..1]);
            assert!(tail.has_following_comments);
        });

        assert_output_after_claims("call(); /* note */ // @__PURE__\nnext();", "next();");
    }
}
