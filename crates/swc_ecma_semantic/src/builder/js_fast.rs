//! Dedicated single-dispatch traversal for pure JavaScript and JSX when syntax
//! checking is disabled (`!CHECK_SYNTAX && !IS_TS`).

use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrowFunctionBodyData, ArrowFunctionExpression, AssignmentOperator,
    AssignmentTarget, AssignmentTargetData, AstNode, BindingPatternData, BlockStatement,
    CatchClause, Class, ClassElementData, ClassType, Decl, DeclData, Decorator,
    ExportDefaultDeclaration, ExportDefaultDeclarationKind, ExportDefaultDeclarationKindData,
    ExportNamedDeclaration, Expr, ExprData, ForInStatement, ForOfStatement, ForStatement,
    ForStatementInitData, ForStatementLeftData, FormalParameterItemData,
    FormalParameterPatternData, FormalParameters, Function, FunctionBody, FunctionType,
    ImportDeclaration, ImportDeclarationSpecifierData, ImportOrExportKind, JsxAttributeItemData,
    JsxAttributeValueData, JsxChild, JsxChildData, JsxElement, JsxExpressionData, JsxFragment,
    NodeId, NodeKindData, ObjectPropertyKindData, Program, PropertyKey, PropertyKeyData,
    SimpleAssignmentTarget, SimpleAssignmentTargetData, Stmt, StmtData, SubRange, SwitchStatement,
    TryStatement, TsIndexSignature, TsMethodDefinition, TsTypeAnnotation, UnaryOperator,
    VariableDeclaration, VariableKind, VisitWith, WithStatement,
};

use super::{BuilderVisitor, SemanticBuilder, export_expression_space};
use crate::{
    ReferenceFlags, ReferenceSpace, SymbolFlags,
    binder::{Excludes, ExportState},
    ecmascript,
    scope::{ScopeFlags, ScopeKind},
};

/// Functions and programs with more parameters and top-level statements than
/// this reserve their bindings up front. Smaller scopes keep the default growth.
const RESERVE_BINDINGS_THRESHOLD: usize = 7;

impl<'traverse, 'a> SemanticBuilder<'traverse, 'a> {
    pub(super) fn visit_js_program(&mut self, node: Program) {
        let tree = self.ast;
        let body = node.body(tree);
        if body.len() > RESERVE_BINDINGS_THRESHOLD {
            self.symbols
                .reserve_bindings(self.current_scope, body.len());
        }
        self.visit_js_stmts(body);
    }

    #[inline(always)]
    fn visit_js_stmts(&mut self, stmts: SubRange<Stmt>) {
        let tree = self.ast;
        for stmt in stmts.iter() {
            let stmt = tree.get_node_in_sub_range(stmt);
            match tree.stmt_data(stmt) {
                StmtData::ExpressionStatement(node) => {
                    self.visit_js_expr(node.expression(tree));
                }
                StmtData::ReturnStatement(node) => {
                    if let Some(arg) = node.argument(tree) {
                        self.visit_js_expr(arg);
                    }
                }
                StmtData::Declaration(decl) => match tree.decl_data(decl) {
                    DeclData::VariableDeclaration(node) => {
                        self.visit_js_variable_declaration(node);
                    }
                    DeclData::Function(node) => self.visit_js_function(node, false),
                    DeclData::Class(node) => self.visit_js_class(node),
                    _ => self.visit_js_decl_fallback(decl),
                },
                StmtData::BlockStatement(node) => self.visit_js_block_statement(node),
                StmtData::IfStatement(node) => self.visit_js_if_statement(node),
                StmtData::BreakStatement(_)
                | StmtData::ContinueStatement(_)
                | StmtData::EmptyStatement(_)
                | StmtData::DebuggerStatement(_)
                | StmtData::ExportAllDeclaration(_) => {}
                other => self.visit_js_stmt_other(other),
            }
        }
    }

    #[inline]
    fn visit_js_stmt(&mut self, stmt: Stmt) {
        let tree = self.ast;
        match tree.stmt_data(stmt) {
            StmtData::ExpressionStatement(node) => {
                self.visit_js_expr(node.expression(tree));
            }
            StmtData::ReturnStatement(node) => {
                if let Some(arg) = node.argument(tree) {
                    self.visit_js_expr(arg);
                }
            }
            StmtData::Declaration(decl) => match tree.decl_data(decl) {
                DeclData::VariableDeclaration(node) => self.visit_js_variable_declaration(node),
                DeclData::Function(node) => self.visit_js_function(node, false),
                DeclData::Class(node) => self.visit_js_class(node),
                _ => self.visit_js_decl_fallback(decl),
            },
            StmtData::BlockStatement(node) => self.visit_js_block_statement(node),
            StmtData::IfStatement(node) => self.visit_js_if_statement(node),
            StmtData::BreakStatement(_)
            | StmtData::ContinueStatement(_)
            | StmtData::EmptyStatement(_)
            | StmtData::DebuggerStatement(_)
            | StmtData::ExportAllDeclaration(_) => {}
            other => self.visit_js_stmt_other(other),
        }
    }

    fn visit_js_if_statement(&mut self, mut node: swc_next_ecma_ast::IfStatement) {
        let tree = self.ast;
        loop {
            self.visit_js_expr(node.test(tree));
            let consequent = node.consequent(tree);
            match tree.stmt_data(consequent) {
                StmtData::BlockStatement(block) => self.visit_js_block_statement(block),
                StmtData::Declaration(decl) => match tree.decl_data(decl) {
                    DeclData::Function(func) => self.visit_js_function(func, true),
                    DeclData::VariableDeclaration(var) => self.visit_js_variable_declaration(var),
                    DeclData::Class(class) => self.visit_js_class(class),
                    _ => self.visit_js_decl_fallback(decl),
                },
                StmtData::ExpressionStatement(expr) => self.visit_js_expr(expr.expression(tree)),
                StmtData::ReturnStatement(ret) => {
                    if let Some(arg) = ret.argument(tree) {
                        self.visit_js_expr(arg);
                    }
                }
                StmtData::BreakStatement(_)
                | StmtData::ContinueStatement(_)
                | StmtData::EmptyStatement(_)
                | StmtData::DebuggerStatement(_) => {}
                other => self.visit_js_stmt_other(other),
            }
            let Some(alternate) = node.alternate(tree) else {
                return;
            };
            match tree.stmt_data(alternate) {
                StmtData::IfStatement(next_if) => {
                    node = next_if;
                }
                StmtData::BlockStatement(block) => {
                    self.visit_js_block_statement(block);
                    return;
                }
                StmtData::Declaration(decl) => {
                    match tree.decl_data(decl) {
                        DeclData::Function(func) => self.visit_js_function(func, true),
                        DeclData::VariableDeclaration(var) => {
                            self.visit_js_variable_declaration(var);
                        }
                        DeclData::Class(class) => self.visit_js_class(class),
                        _ => self.visit_js_decl_fallback(decl),
                    }
                    return;
                }
                StmtData::ExpressionStatement(expr) => {
                    self.visit_js_expr(expr.expression(tree));
                    return;
                }
                StmtData::ReturnStatement(ret) => {
                    if let Some(arg) = ret.argument(tree) {
                        self.visit_js_expr(arg);
                    }
                    return;
                }
                StmtData::BreakStatement(_)
                | StmtData::ContinueStatement(_)
                | StmtData::EmptyStatement(_)
                | StmtData::DebuggerStatement(_) => return,
                other => {
                    self.visit_js_stmt_other(other);
                    return;
                }
            }
        }
    }

    #[inline(never)]
    fn visit_js_stmt_other(&mut self, mut stmt_data: StmtData) {
        let tree = self.ast;
        loop {
            match stmt_data {
                StmtData::ForStatement(node) => {
                    self.visit_js_for_statement(node);
                    return;
                }
                StmtData::ForInStatement(node) => {
                    self.visit_js_for_in_statement(node);
                    return;
                }
                StmtData::ForOfStatement(node) => {
                    self.visit_js_for_of_statement(node);
                    return;
                }
                StmtData::WhileStatement(node) => {
                    self.visit_js_expr(node.test(tree));
                    stmt_data = tree.stmt_data(node.body(tree));
                }
                StmtData::DoWhileStatement(node) => {
                    self.visit_js_stmt(node.body(tree));
                    self.visit_js_expr(node.test(tree));
                    return;
                }
                StmtData::SwitchStatement(node) => {
                    self.visit_js_switch_statement(node);
                    return;
                }
                StmtData::TryStatement(node) => {
                    self.visit_js_try_statement(node);
                    return;
                }
                StmtData::ThrowStatement(node) => {
                    self.visit_js_expr(node.argument(tree));
                    return;
                }
                StmtData::LabeledStatement(node) => {
                    stmt_data = tree.stmt_data(node.body(tree));
                }
                StmtData::WithStatement(node) => {
                    self.visit_js_with_statement(node);
                    return;
                }
                StmtData::ImportDeclaration(node) => {
                    self.visit_js_import_declaration(node);
                    return;
                }
                StmtData::ExportNamedDeclaration(node) => {
                    self.visit_js_export_named_declaration(node);
                    return;
                }
                StmtData::ExportDefaultDeclaration(node) => {
                    self.visit_js_export_default_declaration(node);
                    return;
                }
                StmtData::ExpressionStatement(node) => {
                    self.visit_js_expr(node.expression(tree));
                    return;
                }
                StmtData::ReturnStatement(node) => {
                    if let Some(arg) = node.argument(tree) {
                        self.visit_js_expr(arg);
                    }
                    return;
                }
                StmtData::BlockStatement(node) => {
                    self.visit_js_block_statement(node);
                    return;
                }
                StmtData::IfStatement(node) => {
                    self.visit_js_if_statement(node);
                    return;
                }
                StmtData::Declaration(decl) => {
                    match tree.decl_data(decl) {
                        DeclData::VariableDeclaration(node) => {
                            self.visit_js_variable_declaration(node);
                        }
                        DeclData::Function(node) => self.visit_js_function(node, false),
                        DeclData::Class(node) => self.visit_js_class(node),
                        _ => self.visit_js_decl_fallback(decl),
                    }
                    return;
                }
                StmtData::BreakStatement(_)
                | StmtData::ContinueStatement(_)
                | StmtData::EmptyStatement(_)
                | StmtData::DebuggerStatement(_)
                | StmtData::ExportAllDeclaration(_) => return,
                StmtData::TsExportAssignment(node) => {
                    self.visit_js_ts_export_assignment_fallback(node);
                    return;
                }
                StmtData::TsNamespaceExportDeclaration(node) => {
                    self.visit_js_ts_namespace_export_fallback(node);
                    return;
                }
            }
        }
    }

    #[inline(never)]
    fn visit_js_for_statement(&mut self, node: ForStatement) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        if let Some(init) = node.init(tree) {
            match tree.for_statement_init_data(init) {
                ForStatementInitData::VariableDeclaration(decl) => {
                    self.visit_js_variable_declaration(decl);
                }
                ForStatementInitData::Expr(expr) => self.visit_js_expr(expr),
            }
        }
        if let Some(test) = node.test(tree) {
            self.visit_js_expr(test);
        }
        if let Some(update) = node.update(tree) {
            self.visit_js_expr(update);
        }
        self.visit_js_stmt(node.body(tree));
        self.current_scope = saved_scope;
    }

    #[inline(never)]
    fn visit_js_for_in_statement(&mut self, node: ForInStatement) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        match tree.for_statement_left_data(node.left(tree)) {
            ForStatementLeftData::VariableDeclaration(decl) => {
                self.visit_js_variable_declaration(decl);
            }
            ForStatementLeftData::AssignmentTarget(target) => {
                self.visit_js_assignment_target(target, ReferenceFlags::default().write_only());
            }
        }
        self.visit_js_expr(node.right(tree));
        self.visit_js_stmt(node.body(tree));
        self.current_scope = saved_scope;
    }

    #[inline(never)]
    fn visit_js_for_of_statement(&mut self, node: ForOfStatement) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        match tree.for_statement_left_data(node.left(tree)) {
            ForStatementLeftData::VariableDeclaration(decl) => {
                self.visit_js_variable_declaration(decl);
            }
            ForStatementLeftData::AssignmentTarget(target) => {
                self.visit_js_assignment_target(target, ReferenceFlags::default().write_only());
            }
        }
        self.visit_js_expr(node.right(tree));
        self.visit_js_stmt(node.body(tree));
        self.current_scope = saved_scope;
    }

    #[inline(never)]
    fn visit_js_switch_statement(&mut self, node: SwitchStatement) {
        let tree = self.ast;
        self.visit_js_expr(node.discriminant(tree));
        let cases = node.cases(tree);
        if !cases.is_empty() {
            let saved_scope = self.current_scope;
            let flags = self.inherit_strict_flag();
            self.push_scope(ScopeKind::Block, node.node_id(), flags);
            for case in cases.iter() {
                let case = tree.get_node_in_sub_range(case);
                if let Some(test) = case.test(tree) {
                    self.visit_js_expr(test);
                }
                self.visit_js_stmts(case.consequent(tree));
            }
            self.current_scope = saved_scope;
        }
    }

    #[inline(never)]
    fn visit_js_try_statement(&mut self, node: TryStatement) {
        let tree = self.ast;
        self.visit_js_block_statement(node.block(tree));
        if let Some(handler) = node.handler(tree) {
            self.visit_js_catch_clause(handler);
        }
        if let Some(finalizer) = node.finalizer(tree) {
            self.visit_js_block_statement(finalizer);
        }
    }

    #[cold]
    fn visit_js_with_statement(&mut self, node: WithStatement) {
        let tree = self.ast;
        self.visit_js_expr(node.object(tree));
        let saved_scope = self.current_scope;
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::With, node.node_id(), flags);
        self.visit_js_stmt(node.body(tree));
        self.current_scope = saved_scope;
    }

    fn visit_js_block_statement(&mut self, node: BlockStatement) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        self.visit_js_stmts(node.body(tree));
        self.current_scope = saved_scope;
    }

    fn visit_js_catch_clause(&mut self, node: CatchClause) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let current = self.current_scope;
        let shares_scope = if let Some(param) = node.param(tree) {
            match tree.binding_pattern_data(param) {
                BindingPatternData::BindingIdentifier(ident) => {
                    self.symbols.declare_js_simple_binding(
                        tree,
                        ident,
                        current,
                        SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::CATCH_VAR,
                        Excludes::CATCH_VAR,
                    );
                    true
                }
                _ => {
                    let param_id = param.node_id();
                    let saved = self.symbols.enter_catch_clause(current);
                    self.visit_js_binding_pattern(param_id);
                    self.symbols.restore_context(saved);
                    ecmascript::find_pattern_expression(tree, Some(param_id)).is_none()
                }
            }
        } else {
            true
        };
        let body = node.body(tree);
        if shares_scope {
            self.visit_js_stmts(body.body(tree));
        } else {
            self.visit_js_block_statement(body);
        }
        self.current_scope = saved_scope;
    }

    fn visit_js_variable_declaration(&mut self, node: VariableDeclaration) {
        let tree = self.ast;
        let current_scope = self.current_scope;
        let export_state = self.symbols.export_state;
        let (base_flags, excludes, target, is_hoisting) = match node.kind(tree) {
            VariableKind::Var => {
                let target = self.scope.get(current_scope).hoist_target;
                let mut excludes = Excludes::FUNCTION_SCOPED_VAR;
                // JS permits var/function merges in hoist scopes, except modules.
                if self.scope.get(target).kind != ScopeKind::Module {
                    excludes.remove(SymbolFlags::FUNCTION);
                }
                (
                    SymbolFlags::FUNCTION_SCOPED_VAR,
                    excludes,
                    target,
                    current_scope != target,
                )
            }
            VariableKind::Const | VariableKind::Using | VariableKind::AwaitUsing => (
                SymbolFlags::BLOCK_SCOPED_VAR | SymbolFlags::CONST_VAR,
                Excludes::BLOCK_SCOPED_VAR,
                current_scope,
                false,
            ),
            VariableKind::Let => (
                SymbolFlags::BLOCK_SCOPED_VAR,
                Excludes::BLOCK_SCOPED_VAR,
                current_scope,
                false,
            ),
        };
        let mut simple_flags = base_flags;
        if export_state != ExportState::None {
            simple_flags.insert(SymbolFlags::EXPORTED);
            if export_state == ExportState::Default {
                simple_flags.insert(SymbolFlags::IS_DEFAULT);
            }
        }
        for declarator in node.declarators(tree).iter() {
            let declarator = tree.get_node_in_sub_range(declarator);
            let id = declarator.id(tree);
            match tree.binding_pattern_data(id) {
                BindingPatternData::BindingIdentifier(ident) => {
                    let decl_id = self.symbols.declare_js_simple_binding(
                        tree,
                        ident,
                        target,
                        simple_flags,
                        excludes,
                    );
                    if is_hoisting {
                        self.symbols.record_hoisting_var(
                            tree,
                            ident.name(tree),
                            decl_id,
                            &self.scope,
                            current_scope,
                        );
                    }
                }
                _ => {
                    let saved = self
                        .symbols
                        .enter_js_pattern_binding(base_flags, excludes, target);
                    self.visit_js_binding_pattern(id.node_id());
                    self.symbols.restore_context(saved);
                }
            }
            if let Some(ty) = declarator.type_annotation(tree) {
                self.visit_js_type_annotation_fallback(ty);
            }
            if let Some(init) = declarator.init(tree) {
                self.visit_js_expr(init);
            }
        }
    }

    fn visit_js_function(&mut self, node: Function, annex_b_if_body: bool) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let enclosing_scope = self.scope.get(saved_scope);
        let is_declaration = node.function_type(tree) == FunctionType::FunctionDeclaration;
        let body = node.body(tree);
        let flags = ScopeFlags {
            strict: enclosing_scope.flags.strict || self.has_retroactive_use_strict(body),
            ..ScopeFlags::default()
        };
        self.push_function_scope(node.node_id(), flags);
        self.reserve_function_bindings(node.params(tree), body);
        let id = node.id(tree);
        if !is_declaration && id.is_none() {
            let saved_export = self.symbols.enter_arrow_function_expression();
            let has_param_expr = self.visit_js_formal_parameters(node.params(tree));
            self.visit_js_function_body(body, has_param_expr);
            self.symbols.exit_arrow_function_expression(saved_export);
            self.current_scope = saved_scope;
            return;
        }
        if is_declaration && let Some(id) = id {
            let enclosing_strict = enclosing_scope.flags.strict;
            let ordinary = !node.generator(tree) && !node.r#async(tree);
            let branch_local = annex_b_if_body && !enclosing_strict && ordinary;
            if !branch_local {
                debug_assert!(!self.symbols.in_ambient_context());
                let saved_export = self.symbols.enter_arrow_function_expression();
                let target_kind = enclosing_scope.kind;
                let annex_b_block_function =
                    target_kind == ScopeKind::Block && !enclosing_strict && ordinary;
                if annex_b_block_function {
                    self.symbols.push_annex_b_function(id, saved_scope);
                }
                let hoist_scope = target_kind.is_hoist_target() && target_kind != ScopeKind::Module;
                let mut decl_flags = SymbolFlags::FUNCTION | SymbolFlags::FUNCTION_IMPLEMENTATION;
                if !ordinary {
                    decl_flags.insert(SymbolFlags::NON_ANNEX_B_FUNCTION);
                }
                if saved_export != ExportState::None {
                    decl_flags.insert(SymbolFlags::EXPORTED);
                    if saved_export == ExportState::Default {
                        decl_flags.insert(SymbolFlags::IS_DEFAULT);
                    }
                }
                let mut decl_excludes = Excludes::FUNCTION | SymbolFlags::CLASS;
                decl_excludes.set(SymbolFlags::FUNCTION_SCOPED_VAR, !hoist_scope);
                decl_excludes.set(
                    SymbolFlags::FUNCTION_IMPLEMENTATION,
                    !hoist_scope && !annex_b_block_function,
                );
                decl_excludes.set(SymbolFlags::NON_ANNEX_B_FUNCTION, annex_b_block_function);
                self.symbols.declare_js_simple_binding(
                    tree,
                    id,
                    saved_scope,
                    decl_flags,
                    decl_excludes,
                );
                let has_param_expr = self.visit_js_formal_parameters(node.params(tree));
                self.visit_js_function_body(body, has_param_expr);
                self.symbols.exit_arrow_function_expression(saved_export);
                self.current_scope = saved_scope;
                return;
            }
        }
        let saved_ctx = self.symbols.enter_function(
            tree,
            node,
            &self.scope,
            self.current_scope,
            annex_b_if_body && is_declaration,
        );
        if let Some(id) = id {
            self.symbols
                .declare_js_binding_identifier(tree, id, &self.scope, self.current_scope);
        }
        let has_param_expr = self.visit_js_formal_parameters(node.params(tree));
        self.visit_js_function_body(body, has_param_expr);
        self.symbols.restore_context(saved_ctx);
        self.current_scope = saved_scope;
    }

    /// Reserves one binding per parameter and top-level statement of a large
    /// function, which bounds most of its own bindings, so that its scope map
    /// does not rehash every name while it grows.
    #[inline]
    fn reserve_function_bindings(&mut self, params: FormalParameters, body: FunctionBody) {
        let tree = self.ast;
        let estimate = params.items(tree).len() + body.body(tree).len();
        if estimate > RESERVE_BINDINGS_THRESHOLD {
            self.symbols.reserve_bindings(self.current_scope, estimate);
        }
    }

    #[inline]
    fn visit_js_function_body(&mut self, node: FunctionBody, has_param_expr: bool) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        if has_param_expr {
            let function = self.current_scope;
            let flags = self.inherit_strict_flag();
            self.push_scope(ScopeKind::FunctionBody, node.node_id(), flags);
            let body_scope = self.current_scope;
            self.scope.list[function].function_body = Some(body_scope);
        }
        self.visit_js_stmts(node.body(tree));
        if has_param_expr {
            let current = self.current_scope;
            self.symbols.link_parameter_vars(&self.scope, current);
            self.current_scope = saved_scope;
        }
    }

    fn visit_js_arrow_function(&mut self, node: ArrowFunctionExpression) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let body_data = tree.arrow_function_body_data(node.body(tree));
        let function_body = match body_data {
            ArrowFunctionBodyData::FunctionBody(body) => Some(body),
            ArrowFunctionBodyData::Expr(_) => None,
        };
        let flags = ScopeFlags {
            strict: self.is_strict()
                || function_body.is_some_and(|body| self.has_retroactive_use_strict(body)),
            ..ScopeFlags::default()
        };
        self.push_scope(ScopeKind::Function, node.node_id(), flags);
        if let Some(body) = function_body {
            self.reserve_function_bindings(node.params(tree), body);
        }
        let export_state = self.symbols.enter_arrow_function_expression();
        let has_param_expr = self.visit_js_formal_parameters(node.params(tree));
        match body_data {
            ArrowFunctionBodyData::FunctionBody(body) => {
                self.visit_js_function_body(body, has_param_expr);
            }
            ArrowFunctionBodyData::Expr(expr) => {
                self.visit_js_expr(expr);
            }
        }
        self.symbols.exit_arrow_function_expression(export_state);
        self.current_scope = saved_scope;
    }

    #[inline]
    fn visit_js_formal_parameters(&mut self, node: FormalParameters) -> bool {
        let tree = self.ast;
        self.symbols.export_state = ExportState::None;
        let items = node.items(tree);
        let rest = node.rest(tree);
        if items.is_empty() && rest.is_none() {
            return false;
        }
        let current = self.current_scope;
        let param_flags = SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::PARAMETER;
        let mut has_param_expr = false;
        for item in items.iter() {
            let item = tree.get_node_in_sub_range(item);
            let parameter = match tree.formal_parameter_item_data(item) {
                FormalParameterItemData::FormalParameter(parameter) => parameter,
                FormalParameterItemData::TsParameterProperty(property) => {
                    let decorators = property.decorators(tree);
                    if !decorators.is_empty() {
                        for decorator in decorators.iter() {
                            let decorator = tree.get_node_in_sub_range(decorator);
                            self.visit_js_decorator(decorator);
                        }
                    }
                    property.parameter(tree)
                }
            };
            let decorators = parameter.decorators(tree);
            if !decorators.is_empty() {
                for decorator in decorators.iter() {
                    let decorator = tree.get_node_in_sub_range(decorator);
                    self.visit_js_decorator(decorator);
                }
            }
            let pattern = parameter.pattern(tree);
            match tree.formal_parameter_pattern_data(pattern) {
                FormalParameterPatternData::BindingIdentifier(ident) => {
                    self.symbols.declare_js_simple_binding(
                        tree,
                        ident,
                        current,
                        param_flags,
                        Excludes::PARAMETER,
                    );
                }
                _ => {
                    let pattern_id = pattern.node_id();
                    let saved = self.symbols.enter_formal_parameters(current);
                    self.visit_js_binding_pattern(pattern_id);
                    self.symbols.exit_formal_parameters(saved);
                    if !has_param_expr
                        && ecmascript::find_pattern_expression(tree, Some(pattern_id)).is_some()
                    {
                        has_param_expr = true;
                    }
                }
            }
            if let Some(ty) = parameter.type_annotation(tree) {
                self.visit_js_type_annotation_fallback(ty);
            }
            if let Some(initializer) = parameter.initializer(tree) {
                has_param_expr = true;
                self.visit_js_expr(initializer);
            }
        }
        if let Some(rest) = rest {
            let arg = rest.argument(tree);
            match tree.formal_parameter_pattern_data(arg) {
                FormalParameterPatternData::BindingIdentifier(ident) => {
                    self.symbols.declare_js_simple_binding(
                        tree,
                        ident,
                        current,
                        param_flags,
                        Excludes::PARAMETER,
                    );
                }
                _ => {
                    let arg_id = arg.node_id();
                    let saved = self.symbols.enter_formal_parameters(current);
                    self.visit_js_binding_pattern(arg_id);
                    self.symbols.exit_formal_parameters(saved);
                    if !has_param_expr
                        && ecmascript::find_pattern_expression(tree, Some(arg_id)).is_some()
                    {
                        has_param_expr = true;
                    }
                }
            }
        }
        has_param_expr
    }

    fn visit_js_class(&mut self, node: Class) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        // Classes are always strict mode (section 15.7.14).
        let flags = ScopeFlags {
            strict: true,
            ..ScopeFlags::default()
        };
        self.push_scope(ScopeKind::Class, node.node_id(), flags);
        let saved_ctx = self
            .symbols
            .enter_class(tree, node, &self.scope, self.current_scope);
        let decorators = node.decorators(tree);
        if !decorators.is_empty() {
            let prev = self.decorator_class_type.replace(node.class_type(tree));
            for decorator in decorators.iter() {
                let decorator = tree.get_node_in_sub_range(decorator);
                self.visit_js_decorator(decorator);
            }
            self.decorator_class_type = prev;
        }
        if let Some(id) = node.id(tree) {
            self.symbols
                .declare_js_binding_identifier(tree, id, &self.scope, self.current_scope);
        }
        if let Some(super_class) = node.super_class(tree) {
            self.visit_js_expr(super_class);
        }
        self.symbols.enter_class_body();
        for element in node.body(tree).body(tree).iter() {
            let element = tree.get_node_in_sub_range(element);
            match tree.class_element_data(element) {
                ClassElementData::MethodDefinition(method) => {
                    let decorators = method.decorators(tree);
                    if !decorators.is_empty() {
                        for decorator in decorators.iter() {
                            let decorator = tree.get_node_in_sub_range(decorator);
                            self.visit_js_decorator(decorator);
                        }
                    }
                    if method.computed(tree) {
                        self.visit_js_property_key(method.key(tree));
                    }
                    self.visit_js_function(method.value(tree), false);
                }
                ClassElementData::PropertyDefinition(prop) => {
                    let decorators = prop.decorators(tree);
                    if !decorators.is_empty() {
                        for decorator in decorators.iter() {
                            let decorator = tree.get_node_in_sub_range(decorator);
                            self.visit_js_decorator(decorator);
                        }
                    }
                    if prop.computed(tree) {
                        self.visit_js_property_key(prop.key(tree));
                    }
                    if let Some(ty) = prop.type_annotation(tree) {
                        self.visit_js_type_annotation_fallback(ty);
                    }
                    if let Some(value) = prop.value(tree) {
                        self.visit_js_expr(value);
                    }
                }
                ClassElementData::StaticBlock(block) => {
                    let saved_block_scope = self.current_scope;
                    let flags = ScopeFlags {
                        strict: true,
                        arguments_barrier: true,
                    };
                    self.push_scope(ScopeKind::StaticBlock, block.node_id(), flags);
                    self.visit_js_stmts(block.body(tree));
                    self.current_scope = saved_block_scope;
                }
                ClassElementData::TsMethodDefinition(method) => {
                    self.visit_js_ts_method_definition_fallback(method);
                }
                ClassElementData::TsIndexSignature(sig) => {
                    self.visit_js_ts_index_signature_fallback(sig);
                }
            }
        }
        self.symbols.restore_context(saved_ctx);
        self.current_scope = saved_scope;
    }

    #[cold]
    fn visit_js_decorator(&mut self, node: Decorator) {
        let saved_scope = self.current_scope;
        let class_type = self.decorator_class_type.take();
        let class = self
            .scope
            .ancestors(Some(self.current_scope))
            .find(|&scope| self.scope.get(scope).kind == ScopeKind::Class);
        if let Some(class) = class
            && let Some(outer) = self.scope.get(class).parent
        {
            match class_type {
                Some(ClassType::ClassDeclaration) => {
                    self.current_scope = outer;
                }
                Some(_) => {
                    let flags = ScopeFlags {
                        strict: self.scope.get(outer).flags.strict,
                        ..ScopeFlags::default()
                    };
                    self.current_scope = class;
                    self.push_scope(ScopeKind::ClassDecorator, node.node_id(), flags);
                }
                None => self.current_scope = class,
            }
        }
        self.visit_js_expr(node.expression(self.ast));
        self.decorator_class_type = class_type;
        self.current_scope = saved_scope;
    }

    fn visit_js_import_declaration(&mut self, node: ImportDeclaration) {
        let tree = self.ast;
        let specifiers = node.specifiers(tree);
        if specifiers.is_empty() {
            return;
        }
        let current = self.current_scope;
        let decl_flags = if node.import_kind(tree) == ImportOrExportKind::Type {
            SymbolFlags::TYPE_IMPORT
        } else {
            SymbolFlags::IMPORT
        };
        for spec in specifiers.iter() {
            let spec = tree.get_node_in_sub_range(spec);
            let (local, flags) = match tree.import_declaration_specifier_data(spec) {
                ImportDeclarationSpecifierData::ImportSpecifier(spec) => {
                    let flags = if spec.import_kind(tree) == ImportOrExportKind::Type {
                        SymbolFlags::TYPE_IMPORT
                    } else {
                        decl_flags
                    };
                    (spec.local(tree), flags)
                }
                ImportDeclarationSpecifierData::ImportDefaultSpecifier(spec) => {
                    (spec.local(tree), decl_flags)
                }
                ImportDeclarationSpecifierData::ImportNamespaceSpecifier(spec) => {
                    (spec.local(tree), decl_flags)
                }
            };
            self.symbols.declare_js_simple_binding(
                tree,
                local,
                current,
                flags,
                Excludes::IMPORT_BINDING,
            );
        }
    }

    fn visit_js_export_named_declaration(&mut self, node: ExportNamedDeclaration) {
        let tree = self.ast;
        if let Some(decl) = node.declaration(tree) {
            self.symbols.enter_export_named_declaration(tree, node);
            match tree.decl_data(decl) {
                DeclData::VariableDeclaration(decl) => self.visit_js_variable_declaration(decl),
                DeclData::Function(func) => self.visit_js_function(func, false),
                DeclData::Class(class) => self.visit_js_class(class),
                _ => self.visit_js_decl_fallback(decl),
            }
            self.symbols.exit_export_declaration();
            return;
        }
        if node.source(tree).is_some() {
            return;
        }
        let current = self.current_scope;
        let decl_type_only = node.export_kind(tree) == ImportOrExportKind::Type;
        for spec in node.specifiers(tree).iter() {
            let spec = tree.get_node_in_sub_range(spec);
            if let Some(local) = spec.local(tree).as_identifier_name(tree) {
                let type_only =
                    decl_type_only || spec.export_kind(tree) == ImportOrExportKind::Type;
                let mut flags = ReferenceFlags::default().with_space(ReferenceSpace::Any);
                if type_only {
                    flags = flags.no_access();
                }
                self.symbols.add_js_reference(
                    tree,
                    local.name(tree),
                    current,
                    local.node_id(),
                    flags,
                );
            }
        }
    }

    fn visit_js_export_default_declaration(&mut self, node: ExportDefaultDeclaration) {
        let tree = self.ast;
        self.symbols.enter_export_default_declaration();
        let declaration = node.declaration(tree);
        match tree.export_default_declaration_kind_data(declaration) {
            ExportDefaultDeclarationKindData::Function(func) => {
                self.visit_js_function(func, false);
            }
            ExportDefaultDeclarationKindData::Class(class) => {
                self.visit_js_class(class);
            }
            ExportDefaultDeclarationKindData::Expr(expr) => {
                if export_expression_space(tree, expr.node_id()) == ReferenceSpace::Any {
                    self.visit_js_reference_target_id(
                        expr.node_id(),
                        ReferenceFlags::default().with_space(ReferenceSpace::Any),
                    );
                } else {
                    self.visit_js_expr(expr);
                }
            }
            _ => self.visit_js_export_default_fallback(declaration),
        }
        self.symbols.exit_export_declaration();
    }

    #[inline(always)]
    fn visit_js_property_key(&mut self, key: PropertyKey) {
        if let PropertyKeyData::Expr(expr) = self.ast.property_key_data(key) {
            self.visit_js_expr(expr);
        }
    }

    #[inline(always)]
    fn visit_js_argument(&mut self, arg: Argument) {
        let tree = self.ast;
        match tree.argument_data(arg) {
            ArgumentData::Expr(expr) => self.visit_js_expr(expr),
            ArgumentData::SpreadElement(spread) => self.visit_js_expr(spread.argument(tree)),
        }
    }

    #[inline(always)]
    fn visit_js_expr(&mut self, expr: Expr) {
        let tree = self.ast;
        match tree.expr_data(expr) {
            ExprData::IdentifierReference(ident) => {
                self.symbols.add_js_identifier_reference(
                    tree,
                    ident,
                    self.current_scope,
                    ReferenceFlags::default(),
                );
            }
            ExprData::Super(_)
            | ExprData::ThisExpression(_)
            | ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_) => {}
            other => self.visit_js_expr_complex(other),
        }
    }

    #[inline(never)]
    fn visit_js_expr_complex(&mut self, mut expr: ExprData) {
        let tree = self.ast;
        loop {
            match expr {
                ExprData::IdentifierReference(ident) => {
                    self.symbols.add_js_identifier_reference(
                        tree,
                        ident,
                        self.current_scope,
                        ReferenceFlags::default(),
                    );
                    return;
                }
                ExprData::StringLiteral(_)
                | ExprData::NumericLiteral(_)
                | ExprData::BooleanLiteral(_)
                | ExprData::NullLiteral(_)
                | ExprData::ThisExpression(_)
                | ExprData::Super(_)
                | ExprData::BigIntLiteral(_)
                | ExprData::RegExpLiteral(_)
                | ExprData::MetaProperty(_)
                | ExprData::PrivateIdentifier(_) => return,
                ExprData::MemberExpression(mut member) => loop {
                    if member.computed(tree) {
                        self.visit_js_expr(member.object(tree));
                        match tree.property_key_data(member.property(tree)) {
                            PropertyKeyData::Expr(prop_expr) => {
                                expr = tree.expr_data(prop_expr);
                                break;
                            }
                            PropertyKeyData::IdentifierName(_) => return,
                        }
                    }
                    match tree.expr_data(member.object(tree)) {
                        ExprData::MemberExpression(inner) => {
                            member = inner;
                        }
                        ExprData::IdentifierReference(ident) => {
                            self.symbols.add_js_identifier_reference(
                                tree,
                                ident,
                                self.current_scope,
                                ReferenceFlags::default(),
                            );
                            return;
                        }
                        ExprData::ThisExpression(_) => return,
                        other => {
                            expr = other;
                            break;
                        }
                    }
                },
                ExprData::CallExpression(call) => {
                    let args = call.arguments(tree);
                    if args.is_empty() {
                        expr = tree.expr_data(call.callee(tree));
                    } else {
                        match tree.expr_data(call.callee(tree)) {
                            ExprData::IdentifierReference(ident) => {
                                self.symbols.add_js_identifier_reference(
                                    tree,
                                    ident,
                                    self.current_scope,
                                    ReferenceFlags::default(),
                                );
                            }
                            ExprData::MemberExpression(member) if !member.computed(tree) => {
                                match tree.expr_data(member.object(tree)) {
                                    ExprData::IdentifierReference(ident) => {
                                        self.symbols.add_js_identifier_reference(
                                            tree,
                                            ident,
                                            self.current_scope,
                                            ReferenceFlags::default(),
                                        );
                                    }
                                    ExprData::ThisExpression(_) => {}
                                    other => self.visit_js_expr_complex(other),
                                }
                            }
                            other => self.visit_js_expr_complex(other),
                        }
                        for arg in args.iter() {
                            let arg = tree.get_node_in_sub_range(arg);
                            self.visit_js_argument(arg);
                        }
                        return;
                    }
                }
                ExprData::BinaryExpression(bin) => {
                    self.visit_js_expr(bin.left(tree));
                    expr = tree.expr_data(bin.right(tree));
                }
                ExprData::LogicalExpression(log) => {
                    self.visit_js_expr(log.left(tree));
                    expr = tree.expr_data(log.right(tree));
                }
                ExprData::AssignmentExpression(assign) => {
                    let flags = if assign.operator(tree) != AssignmentOperator::Assign {
                        ReferenceFlags::default().read_write()
                    } else {
                        ReferenceFlags::default().write_only()
                    };
                    self.visit_js_assignment_target(assign.left(tree), flags);
                    expr = tree.expr_data(assign.right(tree));
                }
                ExprData::UnaryExpression(unary) => {
                    let arg = unary.argument(tree);
                    if unary.operator(tree) == UnaryOperator::Delete {
                        self.visit_js_reference_target_id(
                            arg.node_id(),
                            ReferenceFlags::default().no_access(),
                        );
                        return;
                    }
                    expr = tree.expr_data(arg);
                }
                ExprData::UpdateExpression(update) => {
                    match tree.simple_assignment_target_data(update.argument(tree)) {
                        SimpleAssignmentTargetData::IdentifierReference(ident) => {
                            self.symbols.add_js_identifier_reference(
                                tree,
                                ident,
                                self.current_scope,
                                ReferenceFlags::default().read_write(),
                            );
                            return;
                        }
                        SimpleAssignmentTargetData::MemberExpression(member) => {
                            expr = ExprData::MemberExpression(member);
                        }
                        other => {
                            self.visit_js_simple_assignment_target_fallback(
                                other,
                                ReferenceFlags::default().read_write(),
                            );
                            return;
                        }
                    }
                }
                ExprData::ConditionalExpression(cond) => {
                    self.visit_js_expr(cond.test(tree));
                    self.visit_js_expr(cond.consequent(tree));
                    expr = tree.expr_data(cond.alternate(tree));
                }
                ExprData::ParenthesizedExpression(paren) => {
                    expr = tree.expr_data(paren.expression(tree));
                }
                ExprData::ChainExpression(chain) => {
                    expr = tree.expr_data(chain.expression(tree));
                }
                ExprData::ArrayExpression(arr) => {
                    for elem in arr.elements(tree).iter() {
                        if let Some(elem) = tree.get_node_in_sub_range(elem) {
                            self.visit_js_argument(elem);
                        }
                    }
                    return;
                }
                ExprData::ObjectExpression(obj) => {
                    for prop in obj.properties(tree).iter() {
                        let prop = tree.get_node_in_sub_range(prop);
                        match tree.object_property_kind_data(prop) {
                            ObjectPropertyKindData::ObjectProperty(prop) => {
                                if prop.computed(tree) {
                                    self.visit_js_property_key(prop.key(tree));
                                }
                                self.visit_js_expr(prop.value(tree));
                            }
                            ObjectPropertyKindData::SpreadElement(spread) => {
                                self.visit_js_expr(spread.argument(tree));
                            }
                        }
                    }
                    return;
                }
                ExprData::NewExpression(new_expr) => {
                    let args = new_expr.arguments(tree);
                    if args.is_empty() {
                        expr = tree.expr_data(new_expr.callee(tree));
                    } else {
                        self.visit_js_expr(new_expr.callee(tree));
                        for arg in args.iter() {
                            let arg = tree.get_node_in_sub_range(arg);
                            self.visit_js_argument(arg);
                        }
                        return;
                    }
                }
                ExprData::SequenceExpression(seq) => {
                    for expr in seq.expressions(tree).iter() {
                        let expr = tree.get_node_in_sub_range(expr);
                        self.visit_js_expr(expr);
                    }
                    return;
                }
                ExprData::TemplateLiteral(tpl) => {
                    for expr in tpl.expressions(tree).iter() {
                        let expr = tree.get_node_in_sub_range(expr);
                        self.visit_js_expr(expr);
                    }
                    return;
                }
                ExprData::TaggedTemplateExpression(tagged) => {
                    self.visit_js_expr(tagged.tag(tree));
                    for expr in tagged.quasi(tree).expressions(tree).iter() {
                        let expr = tree.get_node_in_sub_range(expr);
                        self.visit_js_expr(expr);
                    }
                    return;
                }
                ExprData::ArrowFunctionExpression(arrow) => {
                    self.visit_js_arrow_function(arrow);
                    return;
                }
                ExprData::Function(func) => {
                    self.visit_js_function(func, false);
                    return;
                }
                ExprData::Class(class) => {
                    self.visit_js_class(class);
                    return;
                }
                ExprData::AwaitExpression(await_expr) => {
                    expr = tree.expr_data(await_expr.argument(tree));
                }
                ExprData::YieldExpression(yield_expr) => {
                    let Some(arg) = yield_expr.argument(tree) else {
                        return;
                    };
                    expr = tree.expr_data(arg);
                }
                ExprData::ImportExpression(imp) => {
                    if let Some(options) = imp.options(tree) {
                        self.visit_js_expr(imp.source(tree));
                        expr = tree.expr_data(options);
                    } else {
                        expr = tree.expr_data(imp.source(tree));
                    }
                }
                ExprData::JsxElement(el) => {
                    self.visit_js_jsx_element(el);
                    return;
                }
                ExprData::JsxFragment(fr) => {
                    self.visit_js_jsx_fragment(fr);
                    return;
                }
                ExprData::TsAsExpression(node) => {
                    self.visit_js_expr_fallback(node.node_id());
                    return;
                }
                ExprData::TsSatisfiesExpression(node) => {
                    self.visit_js_expr_fallback(node.node_id());
                    return;
                }
                ExprData::TsTypeAssertion(node) => {
                    self.visit_js_expr_fallback(node.node_id());
                    return;
                }
                ExprData::TsNonNullExpression(node) => {
                    self.visit_js_expr_fallback(node.node_id());
                    return;
                }
                ExprData::TsInstantiationExpression(node) => {
                    self.visit_js_expr_fallback(node.node_id());
                    return;
                }
            }
        }
    }

    #[inline(always)]
    fn visit_js_assignment_target(&mut self, target: AssignmentTarget, flags: ReferenceFlags) {
        let tree = self.ast;
        match tree.assignment_target_data(target) {
            AssignmentTargetData::SimpleAssignmentTarget(simple) => {
                self.visit_js_simple_assignment_target(simple, flags);
            }
            AssignmentTargetData::ArrayAssignmentTarget(array) => {
                self.visit_js_reference_target_id(array.node_id(), flags);
            }
            AssignmentTargetData::ObjectAssignmentTarget(object) => {
                self.visit_js_reference_target_id(object.node_id(), flags);
            }
        }
    }

    #[inline(always)]
    fn visit_js_simple_assignment_target(
        &mut self,
        target: SimpleAssignmentTarget,
        flags: ReferenceFlags,
    ) {
        let tree = self.ast;
        match tree.simple_assignment_target_data(target) {
            SimpleAssignmentTargetData::IdentifierReference(ident) => {
                self.symbols
                    .add_js_identifier_reference(tree, ident, self.current_scope, flags);
            }
            SimpleAssignmentTargetData::MemberExpression(member) => {
                self.visit_js_expr_complex(ExprData::MemberExpression(member));
            }
            other => self.visit_js_simple_assignment_target_fallback(other, flags),
        }
    }

    #[cold]
    #[inline(never)]
    fn visit_js_simple_assignment_target_fallback(
        &mut self,
        target: SimpleAssignmentTargetData,
        flags: ReferenceFlags,
    ) {
        match target {
            SimpleAssignmentTargetData::TsAsExpression(node) => {
                BuilderVisitor::<false, false>(self).visit_with_reference_flags(node, flags);
            }
            SimpleAssignmentTargetData::TsSatisfiesExpression(node) => {
                BuilderVisitor::<false, false>(self).visit_with_reference_flags(node, flags);
            }
            SimpleAssignmentTargetData::TsTypeAssertion(node) => {
                BuilderVisitor::<false, false>(self).visit_with_reference_flags(node, flags);
            }
            SimpleAssignmentTargetData::TsNonNullExpression(node) => {
                BuilderVisitor::<false, false>(self).visit_with_reference_flags(node, flags);
            }
            SimpleAssignmentTargetData::IdentifierReference(ident) => {
                self.symbols.add_js_identifier_reference(
                    self.ast,
                    ident,
                    self.current_scope,
                    flags,
                );
            }
            SimpleAssignmentTargetData::MemberExpression(member) => {
                self.visit_js_expr_complex(ExprData::MemberExpression(member));
            }
        }
    }

    #[inline(never)]
    fn visit_js_reference_target_id(&mut self, mut node_id: NodeId, flags: ReferenceFlags) {
        let tree = self.ast;
        loop {
            match tree.kind_data(node_id) {
                NodeKindData::IdentifierReference(ident) => {
                    self.symbols.add_js_identifier_reference(
                        tree,
                        ident,
                        self.current_scope,
                        flags,
                    );
                    return;
                }
                NodeKindData::MemberExpression(member) => {
                    self.visit_js_expr_complex(ExprData::MemberExpression(member));
                    return;
                }
                NodeKindData::ParenthesizedExpression(paren) => {
                    node_id = paren.expression(tree).node_id();
                }
                NodeKindData::AssignmentPattern(pat) => {
                    self.visit_js_reference_target_id(pat.left(tree).node_id(), flags);
                    self.visit_js_expr(pat.right(tree));
                    return;
                }
                NodeKindData::BindingRestElement(rest) => {
                    node_id = rest.argument(tree).node_id();
                }
                NodeKindData::ArrayPattern(array) => {
                    for element in array.elements(tree).iter() {
                        if let Some(element) = tree.get_node_in_sub_range(element) {
                            self.visit_js_reference_target_id(element.node_id(), flags);
                        }
                    }
                    if let Some(rest) = array.rest(tree) {
                        node_id = rest.node_id();
                    } else {
                        return;
                    }
                }
                NodeKindData::ObjectPattern(object) => {
                    for property in object.properties(tree).iter() {
                        let property = tree.get_node_in_sub_range(property);
                        if property.computed(tree) {
                            self.visit_js_property_key(property.key(tree));
                        }
                        self.visit_js_reference_target_id(property.value(tree).node_id(), flags);
                    }
                    if let Some(rest) = object.rest(tree) {
                        node_id = rest.node_id();
                    } else {
                        return;
                    }
                }
                NodeKindData::BindingProperty(property) => {
                    if property.computed(tree) {
                        self.visit_js_property_key(property.key(tree));
                    }
                    node_id = property.value(tree).node_id();
                }
                _ => {
                    self.visit_js_reference_target_fallback(node_id, flags);
                    return;
                }
            }
        }
    }

    #[inline(never)]
    fn visit_js_binding_pattern(&mut self, mut node_id: NodeId) {
        let tree = self.ast;
        loop {
            match tree.kind_data(node_id) {
                NodeKindData::BindingIdentifier(ident) => {
                    self.symbols.declare_js_binding_identifier(
                        tree,
                        ident,
                        &self.scope,
                        self.current_scope,
                    );
                    return;
                }
                NodeKindData::AssignmentPattern(pat) => {
                    self.visit_js_binding_pattern(pat.left(tree).node_id());
                    self.visit_js_expr(pat.right(tree));
                    return;
                }
                NodeKindData::BindingRestElement(rest) => {
                    node_id = rest.argument(tree).node_id();
                }
                NodeKindData::ArrayPattern(array) => {
                    for element in array.elements(tree).iter() {
                        if let Some(element) = tree.get_node_in_sub_range(element) {
                            self.visit_js_binding_pattern(element.node_id());
                        }
                    }
                    if let Some(rest) = array.rest(tree) {
                        node_id = rest.node_id();
                    } else {
                        return;
                    }
                }
                NodeKindData::ObjectPattern(object) => {
                    for property in object.properties(tree).iter() {
                        let property = tree.get_node_in_sub_range(property);
                        if property.computed(tree) {
                            self.visit_js_property_key(property.key(tree));
                        }
                        self.visit_js_binding_pattern(property.value(tree).node_id());
                    }
                    if let Some(rest) = object.rest(tree) {
                        node_id = rest.node_id();
                    } else {
                        return;
                    }
                }
                NodeKindData::BindingProperty(property) => {
                    if property.computed(tree) {
                        self.visit_js_property_key(property.key(tree));
                    }
                    node_id = property.value(tree).node_id();
                }
                _ => {
                    self.visit_js_expr_node_fallback(node_id);
                    return;
                }
            }
        }
    }

    fn visit_js_jsx_element(&mut self, node: JsxElement) {
        let tree = self.ast;
        let current = self.current_scope;
        self.symbols
            .record_jsx_usage(node.node_id(), current, false);
        let opening = node.opening_element(tree);
        self.symbols
            .add_jsx_opening_element_reference(tree, opening, current);
        for attr in opening.attributes(tree).iter() {
            let attr = tree.get_node_in_sub_range(attr);
            match tree.jsx_attribute_item_data(attr) {
                JsxAttributeItemData::JsxAttribute(attr) => {
                    if let Some(value) = attr.value(tree) {
                        match tree.jsx_attribute_value_data(value) {
                            JsxAttributeValueData::StringLiteral(_) => {}
                            JsxAttributeValueData::JsxExpressionContainer(container) => {
                                if let JsxExpressionData::Expr(expr) =
                                    tree.jsx_expression_data(container.expression(tree))
                                {
                                    self.visit_js_expr(expr);
                                }
                            }
                            JsxAttributeValueData::JsxElement(el) => self.visit_js_jsx_element(el),
                            JsxAttributeValueData::JsxFragment(fr) => {
                                self.visit_js_jsx_fragment(fr);
                            }
                        }
                    }
                }
                JsxAttributeItemData::JsxSpreadAttribute(spread) => {
                    self.visit_js_expr(spread.argument(tree));
                }
            }
        }
        self.visit_js_jsx_children(node.children(tree));
        if let Some(closing) = node.closing_element(tree) {
            self.symbols
                .add_jsx_closing_element_reference(tree, closing, current);
        }
    }

    fn visit_js_jsx_fragment(&mut self, node: JsxFragment) {
        let tree = self.ast;
        self.symbols
            .record_jsx_usage(node.node_id(), self.current_scope, true);
        self.visit_js_jsx_children(node.children(tree));
    }

    fn visit_js_jsx_children(&mut self, children: SubRange<JsxChild>) {
        let tree = self.ast;
        for child in children.iter() {
            let child = tree.get_node_in_sub_range(child);
            match tree.jsx_child_data(child) {
                JsxChildData::JsxText(_) => {}
                JsxChildData::JsxExpressionContainer(container) => {
                    if let JsxExpressionData::Expr(expr) =
                        tree.jsx_expression_data(container.expression(tree))
                    {
                        self.visit_js_expr(expr);
                    }
                }
                JsxChildData::JsxSpreadChild(spread) => {
                    self.visit_js_expr(spread.expression(tree));
                }
                JsxChildData::JsxElement(el) => self.visit_js_jsx_element(el),
                JsxChildData::JsxFragment(fr) => self.visit_js_jsx_fragment(fr),
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn visit_js_ts_export_assignment_fallback(
        &mut self,
        node: swc_next_ecma_ast::TsExportAssignment,
    ) {
        node.visit_with(&mut BuilderVisitor::<false, false>(self));
    }

    #[cold]
    #[inline(never)]
    fn visit_js_ts_namespace_export_fallback(
        &mut self,
        node: swc_next_ecma_ast::TsNamespaceExportDeclaration,
    ) {
        node.visit_with(&mut BuilderVisitor::<false, false>(self));
    }

    #[cold]
    #[inline(never)]
    fn visit_js_decl_fallback(&mut self, decl: Decl) {
        decl.visit_with(&mut BuilderVisitor::<false, false>(self));
    }

    #[cold]
    #[inline(never)]
    fn visit_js_export_default_fallback(&mut self, decl: ExportDefaultDeclarationKind) {
        decl.visit_with(&mut BuilderVisitor::<false, false>(self));
    }

    #[cold]
    #[inline(never)]
    fn visit_js_type_annotation_fallback(&mut self, ty: TsTypeAnnotation) {
        ty.visit_with(&mut BuilderVisitor::<false, false>(self));
    }

    #[cold]
    #[inline(never)]
    fn visit_js_ts_method_definition_fallback(&mut self, method: TsMethodDefinition) {
        method.visit_with(&mut BuilderVisitor::<false, false>(self));
    }

    #[cold]
    #[inline(never)]
    fn visit_js_ts_index_signature_fallback(&mut self, sig: TsIndexSignature) {
        sig.visit_with(&mut BuilderVisitor::<false, false>(self));
    }

    #[cold]
    #[inline(never)]
    fn visit_js_expr_fallback(&mut self, node_id: NodeId) {
        match self.ast.kind_data(node_id) {
            NodeKindData::TsAsExpression(node) => {
                node.visit_with(&mut BuilderVisitor::<false, false>(self));
            }
            NodeKindData::TsSatisfiesExpression(node) => {
                node.visit_with(&mut BuilderVisitor::<false, false>(self));
            }
            NodeKindData::TsTypeAssertion(node) => {
                node.visit_with(&mut BuilderVisitor::<false, false>(self));
            }
            NodeKindData::TsNonNullExpression(node) => {
                node.visit_with(&mut BuilderVisitor::<false, false>(self));
            }
            NodeKindData::TsInstantiationExpression(node) => {
                node.visit_with(&mut BuilderVisitor::<false, false>(self));
            }
            _ => {}
        }
    }

    #[cold]
    #[inline(never)]
    fn visit_js_expr_node_fallback(&mut self, node_id: NodeId) {
        if self.ast.node_kind(node_id).is_expr() {
            // SAFETY: Checked `is_expr()` immediately above.
            let expr = unsafe { Expr::from_node_id_unchecked(node_id) };
            self.visit_js_expr(expr);
        }
    }

    #[cold]
    #[inline(never)]
    fn visit_js_reference_target_fallback(&mut self, node_id: NodeId, flags: ReferenceFlags) {
        match self.ast.kind_data(node_id) {
            NodeKindData::TsAsExpression(node) => {
                BuilderVisitor::<false, false>(self).visit_with_reference_flags(node, flags);
            }
            NodeKindData::TsSatisfiesExpression(node) => {
                BuilderVisitor::<false, false>(self).visit_with_reference_flags(node, flags);
            }
            NodeKindData::TsTypeAssertion(node) => {
                BuilderVisitor::<false, false>(self).visit_with_reference_flags(node, flags);
            }
            NodeKindData::TsNonNullExpression(node) => {
                BuilderVisitor::<false, false>(self).visit_with_reference_flags(node, flags);
            }
            _ => self.visit_js_expr_node_fallback(node_id),
        }
    }
}
