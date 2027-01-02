use super::TypeScriptLowerer;
use swc_next_ecma_ast::{
    DUMMY_SP, Decl, DeclData, ExportAllDeclaration, ExportDefaultDeclaration,
    ExportNamedDeclaration, GetSpan, ImportDeclaration, ImportOrExportKind, Program, Stmt,
    StmtData, SubRange, TsEnumDeclaration, TsExportAssignment, TsImportEqualsDeclaration,
    TsModuleDeclaration,
};

enum StatementAction {
    Remove,
    Enum(TsEnumDeclaration),
    Namespace(TsModuleDeclaration),
    ImportEquals(TsImportEqualsDeclaration),
    Import(ImportDeclaration),
    ExportNamed(ExportNamedDeclaration),
    ExportDefault(ExportDefaultDeclaration),
    ExportAll(ExportAllDeclaration),
    ExportAssignment(TsExportAssignment),
}

pub(super) enum StatementExpansion {
    Remove,
    Single(Stmt),
    Pair(Stmt, Stmt),
}

impl StatementExpansion {
    pub(super) fn with_prefix(prefix: Option<Stmt>, statement: Stmt) -> Self {
        match prefix {
            Some(prefix) => Self::Pair(prefix, statement),
            None => Self::Single(statement),
        }
    }

    pub(super) fn extend_into(self, output: &mut Vec<Stmt>) {
        match self {
            Self::Remove => {}
            Self::Single(statement) => output.push(statement),
            Self::Pair(first, second) => output.extend([first, second]),
        }
    }
}

impl<'ast> TypeScriptLowerer<'_, 'ast> {
    pub(super) fn had_esm_syntax(&self, statements: SubRange<Stmt>) -> bool {
        let ast = self.ast_ref();
        statements.iter().any(
            |slot| match ast.stmt_data(ast.get_node_in_sub_range(slot)) {
                StmtData::ImportDeclaration(_)
                | StmtData::ExportDefaultDeclaration(_)
                | StmtData::ExportAllDeclaration(_) => true,
                StmtData::ExportNamedDeclaration(export) => !export
                    .declaration(ast)
                    .is_some_and(|decl| decl.is_ts_import_equals_declaration(ast)),
                _ => false,
            },
        )
    }

    pub(super) fn has_module_indicator(&self, statements: SubRange<Stmt>) -> bool {
        statements.iter().any(|statement_id| {
            let statement = self.ast_ref().get_node_in_sub_range(statement_id);
            statement.is_module_indicator(self.ast_ref())
        })
    }

    pub(super) fn append_esm_marker(&mut self, program: Program) {
        let body = program.body(self.ast_ref());
        let mut statements = Vec::with_capacity(body.len() + 1);
        for statement_id in body.iter() {
            statements.push(self.ast_ref().get_node_in_sub_range(statement_id));
        }
        let marker = self.ast().stmt_export_named_declaration(
            DUMMY_SP,
            None,
            SubRange::empty(),
            None,
            SubRange::empty(),
            ImportOrExportKind::Value,
        );
        statements.push(marker);
        let body = self.ast().add_sub_range(statements);
        program.set_body(self.ast(), body);
    }

    // Only changes to the statement itself matter here. Type annotations on
    // ordinary declarations are removed by the shared walk over their children.
    #[inline(always)]
    fn statement_action(&self, statement: Stmt) -> Option<StatementAction> {
        let ast = self.ast_ref();
        match ast.stmt_data(statement) {
            StmtData::Declaration(declaration) => self.declaration_action(declaration),
            StmtData::TsNamespaceExportDeclaration(_) => Some(StatementAction::Remove),
            StmtData::ImportDeclaration(node) => Some(StatementAction::Import(node)),
            StmtData::ExportNamedDeclaration(node) => Some(StatementAction::ExportNamed(node)),
            StmtData::ExportDefaultDeclaration(node) => Some(StatementAction::ExportDefault(node)),
            StmtData::ExportAllDeclaration(node) => Some(StatementAction::ExportAll(node)),
            StmtData::TsExportAssignment(node) => Some(StatementAction::ExportAssignment(node)),
            _ => None,
        }
    }

    #[inline(always)]
    fn declaration_action(&self, declaration: Decl) -> Option<StatementAction> {
        let ast = self.ast_ref();
        match ast.decl_data(declaration) {
            DeclData::VariableDeclaration(var) => {
                var.declare(ast).then_some(StatementAction::Remove)
            }
            DeclData::Function(_) => None,
            DeclData::Class(class) => class.declare(ast).then_some(StatementAction::Remove),
            DeclData::TsFunction(_)
            | DeclData::TsTypeAliasDeclaration(_)
            | DeclData::TsInterfaceDeclaration(_)
            | DeclData::TsGlobalDeclaration(_) => Some(StatementAction::Remove),
            DeclData::TsEnumDeclaration(node) => Some(StatementAction::Enum(node)),
            DeclData::TsModuleDeclaration(node) => Some(StatementAction::Namespace(node)),
            DeclData::TsImportEqualsDeclaration(node) => Some(StatementAction::ImportEquals(node)),
        }
    }

    #[inline(always)]
    pub(super) fn lower_statement_list(
        &mut self,
        statements: SubRange<Stmt>,
    ) -> Option<SubRange<Stmt>> {
        // Leave ordinary blocks alone. A later declaration may merge with
        // a function before this position, so register the whole scope.
        let start = statements.iter().position(|slot| {
            self.statement_action(self.ast_ref().get_node_in_sub_range(slot))
                .is_some()
        })?;
        self.enter_binding_scope();
        if self.state.analysis.has_merged_runtime_bindings() {
            self.register_scope_runtime_bindings(statements);
        }
        let lowered = self.lower_statement_list_in_current_scope(statements, start);
        self.exit_binding_scope();
        lowered
    }

    pub(super) fn lower_statement_list_in_current_scope(
        &mut self,
        statements: SubRange<Stmt>,
        start: usize,
    ) -> Option<SubRange<Stmt>> {
        debug_assert!(!self.state.runtime_binding_scopes.is_empty());

        let mut lowered: Option<Vec<Stmt>> = None;
        for (index, statement_id) in statements.iter().enumerate().skip(start) {
            let statement = self.ast().get_node_in_sub_range(statement_id);
            if let Some(replacement) = self.lower_statement(statement) {
                let output = lowered.get_or_insert_with(|| {
                    let mut prefix = Vec::with_capacity(statements.len());
                    prefix.extend(
                        statements
                            .iter()
                            .take(index)
                            .map(|id| self.ast_ref().get_node_in_sub_range(id)),
                    );
                    prefix
                });
                replacement.extend_into(output);
            } else if let Some(output) = &mut lowered {
                output.push(statement);
            }
        }

        lowered.map(|statements| self.ast().add_sub_range(statements))
    }

    /// A branch, loop or label owns a single statement. An erased declaration
    /// needs an empty statement there and a runtime expansion can need a block.
    #[inline(always)]
    pub(super) fn single_statement(&mut self, stmt: Stmt) -> Option<Stmt> {
        let action = self.statement_action(stmt)?;
        self.expand_single_statement(stmt, action)
    }

    fn expand_single_statement(&mut self, stmt: Stmt, action: StatementAction) -> Option<Stmt> {
        use swc_next_ecma_semantic::scope::{ScopeFlags, ScopeKind};
        self.enter_binding_scope();
        let expansion = self.apply_action(action, false);
        self.exit_binding_scope();
        let span = stmt.span(self.ctx.ast);
        let value = match expansion {
            None => None,
            Some(StatementExpansion::Remove) => Some(self.ctx.ast.stmt_empty_statement(span)),
            Some(StatementExpansion::Single(value)) => Some(value),
            Some(StatementExpansion::Pair(first, second)) => {
                let body = self.ctx.ast.add_sub_range([first, second]);
                let block = self.ctx.ast.stmt_block_statement(span, body);
                let outer = self.ctx.current_scope();
                let flags = self.ctx.semantic().scope(outer).flags & ScopeFlags::STRICT;
                let scope =
                    self.ctx
                        .create_child_scope(outer, block.node_id(), ScopeKind::Block, flags);
                self.ctx.adopt_unvisited_children(outer, scope);
                Some(block)
            }
        };
        let value = value.map(|value| self.ctx.inherits_comments(value, stmt));
        self.ctx.index_allocations();
        value
    }

    // None preserves the statement handle; children are still lowered in place.
    #[inline(always)]
    pub(super) fn lower_statement(&mut self, statement: Stmt) -> Option<StatementExpansion> {
        let action = self.statement_action(statement)?;
        self.apply_action(action, false)
    }

    fn apply_action(
        &mut self,
        action: StatementAction,
        exported: bool,
    ) -> Option<StatementExpansion> {
        match action {
            StatementAction::Remove => return Some(StatementExpansion::Remove),
            StatementAction::Enum(node) => return Some(self.lower_enum(node, exported)),
            StatementAction::Namespace(node) => return Some(self.lower_namespace(node, exported)),
            StatementAction::ImportEquals(node) => {
                return Some(
                    self.lower_import_equals(node, exported)
                        .map_or(StatementExpansion::Remove, StatementExpansion::Single),
                );
            }
            StatementAction::Import(import) => {
                if import.import_kind(self.ast_ref()) == ImportOrExportKind::Type
                    || (!self.state.defer_imports && !self.lower_import_declaration(import))
                {
                    return Some(StatementExpansion::Remove);
                }
            }
            StatementAction::ExportNamed(export) => {
                if let Some(declaration) = export.declaration(self.ast_ref())
                    && let Some(action) = self.declaration_action(declaration)
                    && let Some(expansion) = self.apply_action(action, true)
                {
                    return Some(expansion);
                }
                if !self.lower_export_named_declaration(export) {
                    return Some(StatementExpansion::Remove);
                }
            }
            StatementAction::ExportDefault(export) => {
                let declaration = export.declaration(self.ast_ref());
                if declaration
                    .as_expr(self.ast_ref())
                    .is_some_and(|expr| self.export_expression_is_erased(expr))
                    || declaration.is_ts_function(self.ast_ref())
                    || declaration.is_ts_interface_declaration(self.ast_ref())
                    || declaration
                        .as_class(self.ast_ref())
                        .is_some_and(|class| class.declare(self.ast_ref()))
                {
                    return Some(StatementExpansion::Remove);
                }
            }
            StatementAction::ExportAll(export) => {
                if export.export_kind(self.ast_ref()) == ImportOrExportKind::Type {
                    return Some(StatementExpansion::Remove);
                }
                export.set_export_kind(self.ast(), ImportOrExportKind::Value);
            }
            StatementAction::ExportAssignment(export) => {
                self.state.commonjs_assignment = !self.ctx.converts_modules();
                if self.export_expression_is_erased(export.expression(self.ast_ref())) {
                    return Some(StatementExpansion::Remove);
                }
                if self.state.commonjs_assignment {
                    return Some(StatementExpansion::Single(self.export_assignment(export)));
                }
            }
        }

        None
    }
}
