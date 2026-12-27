//! Grammar-owned statement content. The surrounding list owns its punctuation.

mod ownership;
mod trailing_comments;
pub(super) use trailing_comments::StatementTailLayout;

pub(super) use ownership::{StatementComments, StatementTailRelation};

use super::{Formatter, StatementItem, StatementSourceTerminator};
use swc_next_ecma_ast::{Decl, DeclData, GetSpan, Span, StmtData};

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
}
