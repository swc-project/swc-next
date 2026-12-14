//! Dedicated single-dispatch traversal for pure JavaScript and JSX when syntax
//! checking is disabled (`!CHECK_SYNTAX && !IS_TS`).

use swc_next_ecma_ast::{
    ArrowFunctionExpression, AssignmentOperator, BlockStatement, CatchClause, Class,
    ClassElementData, ClassType, Decl, Decorator, ExportDefaultDeclaration,
    ExportDefaultDeclarationKind, ExportDefaultDeclarationKindData, ExportNamedDeclaration,
    FormalParameterItemData, FormalParameters, Function, FunctionBody, FunctionType,
    ImportDeclaration, ImportDeclarationSpecifierData, ImportOrExportKind, JsxAttributeItemData,
    JsxAttributeValueData, JsxChild, JsxChildData, JsxElement, JsxExpressionData, JsxFragment,
    NodeId, NodeKindData, ObjectPropertyKindData, Program, Stmt, SubRange, TsIndexSignature,
    TsMethodDefinition, TsTypeAnnotation, UnaryOperator, VariableDeclaration, VariableKind,
    VisitWith,
};

use super::{BuilderVisitor, SemanticBuilder, export_expression_space};
use crate::{
    ReferenceFlags, ReferenceSpace, SymbolFlags,
    binder::{Excludes, ExportState},
    ecmascript,
    scope::{ScopeFlags, ScopeKind},
};

/// Functions with more parameters and top-level statements than this reserve
/// their bindings up front. Smaller functions keep the default growth.
const RESERVE_BINDINGS_THRESHOLD: usize = 7;

impl<'traverse, 'a> SemanticBuilder<'traverse, 'a> {
    pub(super) fn visit_js_program(&mut self, node: Program) {
        let tree = self.ast;
        for stmt in node.body(tree).iter() {
            let stmt = tree.get_node_in_sub_range(stmt);
            self.visit_js_stmt(stmt);
        }
    }

    #[inline(always)]
    fn visit_js_stmt(&mut self, stmt: Stmt) {
        self.visit_js_stmt_data(stmt, self.ast.kind_data(stmt.node_id()));
    }

    fn visit_js_stmt_data(&mut self, mut stmt: Stmt, mut data: NodeKindData) {
        let tree = self.ast;
        loop {
            match data {
                NodeKindData::ExpressionStatement(node) => {
                    self.visit_js_expr_inline(node.expression(tree).node_id());
                    return;
                }
                NodeKindData::VariableDeclaration(node) => {
                    self.visit_js_variable_declaration(node);
                    return;
                }
                NodeKindData::BlockStatement(node) => {
                    self.visit_js_block_statement(node);
                    return;
                }
                NodeKindData::IfStatement(mut node) => loop {
                    self.visit_js_expr_inline(node.test(tree).node_id());
                    let consequent = node.consequent(tree);
                    match tree.kind_data(consequent.node_id()) {
                        NodeKindData::BlockStatement(block) => {
                            self.visit_js_block_statement(block);
                        }
                        NodeKindData::ReturnStatement(ret) => {
                            if let Some(arg) = ret.argument(tree) {
                                self.visit_js_expr_inline(arg.node_id());
                            }
                        }
                        NodeKindData::ExpressionStatement(expr_stmt) => {
                            self.visit_js_expr_inline(expr_stmt.expression(tree).node_id());
                        }
                        NodeKindData::Function(func) => {
                            self.visit_js_function(func, true);
                        }
                        other => self.visit_js_stmt_data(consequent, other),
                    }
                    let Some(alternate) = node.alternate(tree) else {
                        return;
                    };
                    match tree.kind_data(alternate.node_id()) {
                        NodeKindData::IfStatement(next_if) => {
                            node = next_if;
                        }
                        NodeKindData::Function(func) => {
                            self.visit_js_function(func, true);
                            return;
                        }
                        other => {
                            stmt = alternate;
                            data = other;
                            break;
                        }
                    }
                },
                NodeKindData::ReturnStatement(node) => {
                    if let Some(arg) = node.argument(tree) {
                        self.visit_js_expr_inline(arg.node_id());
                    }
                    return;
                }
                NodeKindData::Function(node) => {
                    self.visit_js_function(node, false);
                    return;
                }
                NodeKindData::ForStatement(node) => {
                    let saved_scope = self.push_block_scope(node.node_id());
                    if let Some(init) = node.init(tree) {
                        let init_id = init.node_id();
                        if let NodeKindData::VariableDeclaration(decl) = tree.kind_data(init_id) {
                            self.visit_js_variable_declaration(decl);
                        } else {
                            self.visit_js_expr_inline(init_id);
                        }
                    }
                    if let Some(test) = node.test(tree) {
                        self.visit_js_expr_inline(test.node_id());
                    }
                    if let Some(update) = node.update(tree) {
                        self.visit_js_expr_inline(update.node_id());
                    }
                    self.visit_js_stmt(node.body(tree));
                    self.current_scope = saved_scope;
                    return;
                }
                NodeKindData::ForInStatement(node) => {
                    let saved_scope = self.push_block_scope(node.node_id());
                    let left_id = node.left(tree).node_id();
                    if let NodeKindData::VariableDeclaration(decl) = tree.kind_data(left_id) {
                        self.visit_js_variable_declaration(decl);
                    } else {
                        self.visit_js_reference_target_inline(
                            left_id,
                            ReferenceFlags::default().write_only(),
                        );
                    }
                    self.visit_js_expr_inline(node.right(tree).node_id());
                    self.visit_js_stmt(node.body(tree));
                    self.current_scope = saved_scope;
                    return;
                }
                NodeKindData::ForOfStatement(node) => {
                    let saved_scope = self.push_block_scope(node.node_id());
                    let left_id = node.left(tree).node_id();
                    if let NodeKindData::VariableDeclaration(decl) = tree.kind_data(left_id) {
                        self.visit_js_variable_declaration(decl);
                    } else {
                        self.visit_js_reference_target_inline(
                            left_id,
                            ReferenceFlags::default().write_only(),
                        );
                    }
                    self.visit_js_expr_inline(node.right(tree).node_id());
                    self.visit_js_stmt(node.body(tree));
                    self.current_scope = saved_scope;
                    return;
                }
                NodeKindData::WhileStatement(node) => {
                    self.visit_js_expr_inline(node.test(tree).node_id());
                    stmt = node.body(tree);
                    data = tree.kind_data(stmt.node_id());
                }
                NodeKindData::DoWhileStatement(node) => {
                    self.visit_js_stmt(node.body(tree));
                    self.visit_js_expr_inline(node.test(tree).node_id());
                    return;
                }
                NodeKindData::SwitchStatement(node) => {
                    self.visit_js_expr_inline(node.discriminant(tree).node_id());
                    let cases = node.cases(tree);
                    if !cases.is_empty() {
                        let saved_scope = self.push_block_scope(node.node_id());
                        for case in cases.iter() {
                            let case = tree.get_node_in_sub_range(case);
                            if let Some(test) = case.test(tree) {
                                self.visit_js_expr_inline(test.node_id());
                            }
                            for s in case.consequent(tree).iter() {
                                let s = tree.get_node_in_sub_range(s);
                                self.visit_js_stmt(s);
                            }
                        }
                        self.current_scope = saved_scope;
                    }
                    return;
                }
                NodeKindData::TryStatement(node) => {
                    self.visit_js_block_statement(node.block(tree));
                    if let Some(handler) = node.handler(tree) {
                        self.visit_js_catch_clause(handler);
                    }
                    if let Some(finalizer) = node.finalizer(tree) {
                        self.visit_js_block_statement(finalizer);
                    }
                    return;
                }
                NodeKindData::ThrowStatement(node) => {
                    self.visit_js_expr_inline(node.argument(tree).node_id());
                    return;
                }
                NodeKindData::LabeledStatement(node) => {
                    stmt = node.body(tree);
                    data = tree.kind_data(stmt.node_id());
                }
                NodeKindData::WithStatement(node) => {
                    self.visit_js_expr_id(node.object(tree).node_id());
                    let saved_scope = self.current_scope;
                    let flags = self.inherit_strict_flag();
                    self.push_scope(ScopeKind::With, node.node_id(), flags);
                    self.visit_js_stmt(node.body(tree));
                    self.current_scope = saved_scope;
                    return;
                }
                NodeKindData::Class(node) => {
                    self.visit_js_class(node);
                    return;
                }
                NodeKindData::ImportDeclaration(node) => {
                    self.visit_js_import_declaration(node);
                    return;
                }
                NodeKindData::ExportNamedDeclaration(node) => {
                    self.visit_js_export_named_declaration(node);
                    return;
                }
                NodeKindData::ExportDefaultDeclaration(node) => {
                    self.visit_js_export_default_declaration(node);
                    return;
                }
                NodeKindData::BreakStatement(_)
                | NodeKindData::ContinueStatement(_)
                | NodeKindData::EmptyStatement(_)
                | NodeKindData::DebuggerStatement(_)
                | NodeKindData::ExportAllDeclaration(_) => return,
                _ => {
                    self.visit_js_stmt_fallback(stmt);
                    return;
                }
            }
        }
    }

    #[inline]
    fn visit_js_block_statement(&mut self, node: BlockStatement) {
        let tree = self.ast;
        let saved_scope = self.push_block_scope(node.node_id());
        for stmt in node.body(tree).iter() {
            let stmt = tree.get_node_in_sub_range(stmt);
            self.visit_js_stmt(stmt);
        }
        self.current_scope = saved_scope;
    }

    fn visit_js_catch_clause(&mut self, node: CatchClause) {
        let tree = self.ast;
        let saved_scope = self.push_block_scope(node.node_id());
        let current = self.current_scope;
        let shares_scope = if let Some(param) = node.param(tree) {
            let param_id = param.node_id();
            if let NodeKindData::BindingIdentifier(ident) = tree.kind_data(param_id) {
                self.symbols.declare_js_simple_binding(
                    tree,
                    ident,
                    current,
                    SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::CATCH_VAR,
                    Excludes::CATCH_VAR,
                );
                true
            } else {
                let saved = self.symbols.enter_catch_clause(current);
                self.visit_js_binding_pattern(param_id);
                self.symbols.restore_context(saved);
                ecmascript::find_pattern_expression(tree, Some(param_id)).is_none()
            }
        } else {
            true
        };
        let body = node.body(tree);
        if shares_scope {
            for stmt in body.body(tree).iter() {
                let stmt = tree.get_node_in_sub_range(stmt);
                self.visit_js_stmt(stmt);
            }
        } else {
            self.visit_js_block_statement(body);
        }
        self.current_scope = saved_scope;
    }

    #[inline]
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
            if let NodeKindData::BindingIdentifier(ident) = tree.kind_data(id.node_id()) {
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
            } else {
                let saved = self
                    .symbols
                    .enter_js_pattern_binding(base_flags, excludes, target);
                self.visit_js_binding_pattern(id.node_id());
                self.symbols.restore_context(saved);
            }
            if let Some(ty) = declarator.type_annotation(tree) {
                self.visit_js_type_annotation_fallback(ty);
            }
            if let Some(init) = declarator.init(tree) {
                self.visit_js_expr_inline(init.node_id());
            }
        }
    }

    fn visit_js_function(&mut self, node: Function, annex_b_if_body: bool) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let enclosing = self.scope.get(saved_scope);
        let is_declaration = node.function_type(tree) == FunctionType::FunctionDeclaration;
        let body = node.body(tree);
        let flags = ScopeFlags {
            strict: enclosing.flags.strict || self.has_retroactive_use_strict(body),
            ..ScopeFlags::default()
        };
        self.push_function_scope(node.node_id(), flags);
        let params = node.params(tree);
        self.reserve_function_bindings(params, body);
        let id = node.id(tree);
        if !is_declaration && id.is_none() {
            let saved_export = self.symbols.enter_arrow_function_expression();
            let has_param_expr = self.visit_js_formal_parameters(params);
            self.visit_js_function_body(body, has_param_expr);
            self.symbols.exit_arrow_function_expression(saved_export);
            self.current_scope = saved_scope;
            return;
        }
        if is_declaration
            && !annex_b_if_body
            && let Some(ident) = id
        {
            let strict = enclosing.flags.strict;
            let ordinary = !node.generator(tree) && !node.r#async(tree);
            let target_kind = enclosing.kind;
            let annex_b_block_function = target_kind == ScopeKind::Block && !strict && ordinary;
            if annex_b_block_function {
                self.symbols.record_annex_b_function(ident, saved_scope);
            }
            let hoist_scope = target_kind.is_hoist_target() && target_kind != ScopeKind::Module;
            let mut decl_flags = SymbolFlags::FUNCTION | SymbolFlags::FUNCTION_IMPLEMENTATION;
            if !ordinary {
                decl_flags.insert(SymbolFlags::NON_ANNEX_B_FUNCTION);
            }
            let saved_export = self.symbols.export_state;
            if saved_export != ExportState::None {
                decl_flags.insert(SymbolFlags::EXPORTED);
                if saved_export == ExportState::Default {
                    decl_flags.insert(SymbolFlags::IS_DEFAULT);
                }
                self.symbols.export_state = ExportState::None;
            }
            let mut excludes = Excludes::FUNCTION | SymbolFlags::CLASS;
            if hoist_scope {
                excludes.remove(SymbolFlags::FUNCTION_SCOPED_VAR);
            } else if !annex_b_block_function {
                excludes.insert(SymbolFlags::FUNCTION_IMPLEMENTATION);
            }
            if annex_b_block_function {
                excludes.insert(SymbolFlags::NON_ANNEX_B_FUNCTION);
            }
            self.symbols
                .declare_js_simple_binding(tree, ident, saved_scope, decl_flags, excludes);
            let has_param_expr = self.visit_js_formal_parameters(params);
            self.visit_js_function_body(body, has_param_expr);
            self.symbols.export_state = saved_export;
            self.current_scope = saved_scope;
            return;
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
        let has_param_expr = self.visit_js_formal_parameters(params);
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
        for stmt in node.body(tree).iter() {
            let stmt = tree.get_node_in_sub_range(stmt);
            self.visit_js_stmt(stmt);
        }
        if has_param_expr {
            let current = self.current_scope;
            self.symbols.link_parameter_vars(&self.scope, current);
            self.current_scope = saved_scope;
        }
    }

    fn visit_js_arrow_function(&mut self, node: ArrowFunctionExpression) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let body_node = node.body(tree);
        let function_body = match tree.kind_data(body_node.node_id()) {
            NodeKindData::FunctionBody(body) => Some(body),
            _ => None,
        };
        let flags = ScopeFlags {
            strict: self.is_strict()
                || function_body.is_some_and(|body| self.has_retroactive_use_strict(body)),
            ..ScopeFlags::default()
        };
        self.push_scope(ScopeKind::Function, node.node_id(), flags);
        let export_state = self.symbols.enter_arrow_function_expression();
        let has_param_expr = self.visit_js_formal_parameters(node.params(tree));
        if let Some(body) = function_body {
            self.visit_js_function_body(body, has_param_expr);
        } else {
            self.visit_js_expr_id(body_node.node_id());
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
            if let NodeKindData::BindingIdentifier(ident) = tree.kind_data(pattern.node_id()) {
                self.symbols.declare_js_simple_binding(
                    tree,
                    ident,
                    current,
                    param_flags,
                    Excludes::PARAMETER,
                );
            } else {
                let saved = self.symbols.enter_formal_parameters(current);
                self.visit_js_binding_pattern(pattern.node_id());
                self.symbols.exit_formal_parameters(saved);
                if !has_param_expr
                    && ecmascript::find_pattern_expression(tree, Some(pattern.node_id())).is_some()
                {
                    has_param_expr = true;
                }
            }
            if let Some(ty) = parameter.type_annotation(tree) {
                self.visit_js_type_annotation_fallback(ty);
            }
            if let Some(initializer) = parameter.initializer(tree) {
                has_param_expr = true;
                self.visit_js_expr_id(initializer.node_id());
            }
        }
        if let Some(rest) = rest {
            let arg_id = rest.argument(tree).node_id();
            if let NodeKindData::BindingIdentifier(ident) = tree.kind_data(arg_id) {
                self.symbols.declare_js_simple_binding(
                    tree,
                    ident,
                    current,
                    param_flags,
                    Excludes::PARAMETER,
                );
            } else {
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
            self.visit_js_expr_id(super_class.node_id());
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
                        self.visit_js_expr_id(method.key(tree).node_id());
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
                        self.visit_js_expr_id(prop.key(tree).node_id());
                    }
                    if let Some(ty) = prop.type_annotation(tree) {
                        self.visit_js_type_annotation_fallback(ty);
                    }
                    if let Some(value) = prop.value(tree) {
                        self.visit_js_expr_id(value.node_id());
                    }
                }
                ClassElementData::StaticBlock(block) => {
                    let saved_block_scope = self.current_scope;
                    let flags = ScopeFlags {
                        strict: true,
                        arguments_barrier: true,
                    };
                    self.push_scope(ScopeKind::StaticBlock, block.node_id(), flags);
                    for stmt in block.body(tree).iter() {
                        let stmt = tree.get_node_in_sub_range(stmt);
                        self.visit_js_stmt(stmt);
                    }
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
        self.visit_js_expr_id(node.expression(self.ast).node_id());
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
            match tree.kind_data(decl.node_id()) {
                NodeKindData::VariableDeclaration(decl) => self.visit_js_variable_declaration(decl),
                NodeKindData::Function(func) => self.visit_js_function(func, false),
                NodeKindData::Class(class) => self.visit_js_class(class),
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
                    self.visit_js_expr_id(expr.node_id());
                }
            }
            _ => self.visit_js_export_default_fallback(declaration),
        }
        self.symbols.exit_export_declaration();
    }

    #[inline(always)]
    fn visit_js_expr_inline(&mut self, node_id: NodeId) {
        let tree = self.ast;
        match tree.kind_data(node_id) {
            NodeKindData::IdentifierReference(ident) => {
                self.symbols.add_js_identifier_reference(
                    tree,
                    ident,
                    self.current_scope,
                    ReferenceFlags::default(),
                );
            }
            NodeKindData::NumericLiteral(_)
            | NodeKindData::StringLiteral(_)
            | NodeKindData::BooleanLiteral(_)
            | NodeKindData::NullLiteral(_)
            | NodeKindData::ThisExpression(_) => {}
            other => self.visit_js_expr_complex(other),
        }
    }

    #[inline(always)]
    fn visit_js_expr_id(&mut self, node_id: NodeId) {
        self.visit_js_expr_inline(node_id);
    }

    fn visit_js_expr_complex(&mut self, mut data: NodeKindData) {
        let tree = self.ast;
        loop {
            match data {
                NodeKindData::IdentifierReference(ident) => {
                    self.symbols.add_js_identifier_reference(
                        tree,
                        ident,
                        self.current_scope,
                        ReferenceFlags::default(),
                    );
                    return;
                }
                NodeKindData::StringLiteral(_)
                | NodeKindData::NumericLiteral(_)
                | NodeKindData::BooleanLiteral(_)
                | NodeKindData::NullLiteral(_)
                | NodeKindData::ThisExpression(_)
                | NodeKindData::Super(_)
                | NodeKindData::BigIntLiteral(_)
                | NodeKindData::RegExpLiteral(_)
                | NodeKindData::MetaProperty(_)
                | NodeKindData::PrivateIdentifier(_) => return,
                NodeKindData::MemberExpression(mut member) => loop {
                    if member.computed(tree) {
                        self.visit_js_expr_inline(member.object(tree).node_id());
                        data = tree.kind_data(member.property(tree).node_id());
                        break;
                    }
                    let obj_id = member.object(tree).node_id();
                    match tree.kind_data(obj_id) {
                        NodeKindData::MemberExpression(inner) => {
                            member = inner;
                        }
                        NodeKindData::IdentifierReference(ident) => {
                            self.symbols.add_js_identifier_reference(
                                tree,
                                ident,
                                self.current_scope,
                                ReferenceFlags::default(),
                            );
                            return;
                        }
                        NodeKindData::ThisExpression(_) => return,
                        other => {
                            data = other;
                            break;
                        }
                    }
                },
                NodeKindData::CallExpression(call) => {
                    let args = call.arguments(tree);
                    if args.is_empty() {
                        data = tree.kind_data(call.callee(tree).node_id());
                    } else {
                        self.visit_js_expr_inline(call.callee(tree).node_id());
                        for arg in args.iter() {
                            let arg = tree.get_node_in_sub_range(arg);
                            self.visit_js_expr_inline(arg.node_id());
                        }
                        return;
                    }
                }
                NodeKindData::BinaryExpression(bin) => {
                    self.visit_js_expr_inline(bin.left(tree).node_id());
                    data = tree.kind_data(bin.right(tree).node_id());
                }
                NodeKindData::LogicalExpression(log) => {
                    self.visit_js_expr_inline(log.left(tree).node_id());
                    data = tree.kind_data(log.right(tree).node_id());
                }
                NodeKindData::AssignmentExpression(assign) => {
                    let flags = if assign.operator(tree) != AssignmentOperator::Assign {
                        ReferenceFlags::default().read_write()
                    } else {
                        ReferenceFlags::default().write_only()
                    };
                    self.visit_js_reference_target_inline(assign.left(tree).node_id(), flags);
                    data = tree.kind_data(assign.right(tree).node_id());
                }
                NodeKindData::UnaryExpression(unary) => {
                    let arg_id = unary.argument(tree).node_id();
                    if unary.operator(tree) == UnaryOperator::Delete {
                        self.visit_js_reference_target_inline(
                            arg_id,
                            ReferenceFlags::default().no_access(),
                        );
                        return;
                    }
                    data = tree.kind_data(arg_id);
                }
                NodeKindData::UpdateExpression(update) => {
                    self.visit_js_reference_target_inline(
                        update.argument(tree).node_id(),
                        ReferenceFlags::default().read_write(),
                    );
                    return;
                }
                NodeKindData::ConditionalExpression(cond) => {
                    self.visit_js_expr_inline(cond.test(tree).node_id());
                    self.visit_js_expr_inline(cond.consequent(tree).node_id());
                    data = tree.kind_data(cond.alternate(tree).node_id());
                }
                NodeKindData::ParenthesizedExpression(paren) => {
                    data = tree.kind_data(paren.expression(tree).node_id());
                }
                NodeKindData::ChainExpression(chain) => {
                    data = tree.kind_data(chain.expression(tree).node_id());
                }
                NodeKindData::SpreadElement(spread) => {
                    data = tree.kind_data(spread.argument(tree).node_id());
                }
                NodeKindData::ArrayExpression(arr) => {
                    for elem in arr.elements(tree).iter() {
                        if let Some(elem) = tree.get_node_in_sub_range(elem) {
                            self.visit_js_expr_inline(elem.node_id());
                        }
                    }
                    return;
                }
                NodeKindData::ObjectExpression(obj) => {
                    for prop in obj.properties(tree).iter() {
                        let prop = tree.get_node_in_sub_range(prop);
                        match tree.object_property_kind_data(prop) {
                            ObjectPropertyKindData::ObjectProperty(prop) => {
                                if prop.computed(tree) {
                                    self.visit_js_expr_inline(prop.key(tree).node_id());
                                }
                                self.visit_js_expr_inline(prop.value(tree).node_id());
                            }
                            ObjectPropertyKindData::SpreadElement(spread) => {
                                self.visit_js_expr_inline(spread.argument(tree).node_id());
                            }
                        }
                    }
                    return;
                }
                NodeKindData::NewExpression(new_expr) => {
                    let args = new_expr.arguments(tree);
                    if args.is_empty() {
                        data = tree.kind_data(new_expr.callee(tree).node_id());
                    } else {
                        self.visit_js_expr_inline(new_expr.callee(tree).node_id());
                        for arg in args.iter() {
                            let arg = tree.get_node_in_sub_range(arg);
                            self.visit_js_expr_inline(arg.node_id());
                        }
                        return;
                    }
                }
                NodeKindData::SequenceExpression(seq) => {
                    for expr in seq.expressions(tree).iter() {
                        let expr = tree.get_node_in_sub_range(expr);
                        self.visit_js_expr_inline(expr.node_id());
                    }
                    return;
                }
                NodeKindData::TemplateLiteral(tpl) => {
                    for expr in tpl.expressions(tree).iter() {
                        let expr = tree.get_node_in_sub_range(expr);
                        self.visit_js_expr_inline(expr.node_id());
                    }
                    return;
                }
                NodeKindData::TaggedTemplateExpression(tagged) => {
                    self.visit_js_expr_inline(tagged.tag(tree).node_id());
                    for expr in tagged.quasi(tree).expressions(tree).iter() {
                        let expr = tree.get_node_in_sub_range(expr);
                        self.visit_js_expr_inline(expr.node_id());
                    }
                    return;
                }
                NodeKindData::ArrowFunctionExpression(arrow) => {
                    self.visit_js_arrow_function(arrow);
                    return;
                }
                NodeKindData::Function(func) => {
                    self.visit_js_function(func, false);
                    return;
                }
                NodeKindData::Class(class) => {
                    self.visit_js_class(class);
                    return;
                }
                NodeKindData::AwaitExpression(expr) => {
                    data = tree.kind_data(expr.argument(tree).node_id());
                }
                NodeKindData::YieldExpression(expr) => {
                    let Some(arg) = expr.argument(tree) else {
                        return;
                    };
                    data = tree.kind_data(arg.node_id());
                }
                NodeKindData::ImportExpression(imp) => {
                    if let Some(options) = imp.options(tree) {
                        self.visit_js_expr_inline(imp.source(tree).node_id());
                        data = tree.kind_data(options.node_id());
                    } else {
                        data = tree.kind_data(imp.source(tree).node_id());
                    }
                }
                NodeKindData::JsxElement(el) => {
                    self.visit_js_jsx_element(el);
                    return;
                }
                NodeKindData::JsxFragment(fr) => {
                    self.visit_js_jsx_fragment(fr);
                    return;
                }
                other => {
                    self.visit_js_expr_fallback(other.node_id());
                    return;
                }
            }
        }
    }

    #[inline(always)]
    fn visit_js_reference_target_inline(&mut self, node_id: NodeId, flags: ReferenceFlags) {
        let tree = self.ast;
        match tree.kind_data(node_id) {
            NodeKindData::IdentifierReference(ident) => {
                self.symbols
                    .add_js_identifier_reference(tree, ident, self.current_scope, flags);
            }
            NodeKindData::MemberExpression(member) => {
                self.visit_js_expr_complex(NodeKindData::MemberExpression(member));
            }
            other => self.visit_js_reference_target_complex(other, flags),
        }
    }

    #[inline(always)]
    fn visit_js_reference_target_id(&mut self, node_id: NodeId, flags: ReferenceFlags) {
        self.visit_js_reference_target_inline(node_id, flags);
    }

    fn visit_js_reference_target_complex(&mut self, mut data: NodeKindData, flags: ReferenceFlags) {
        let tree = self.ast;
        loop {
            match data {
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
                    self.visit_js_expr_complex(NodeKindData::MemberExpression(member));
                    return;
                }
                NodeKindData::ParenthesizedExpression(paren) => {
                    data = tree.kind_data(paren.expression(tree).node_id());
                }
                NodeKindData::AssignmentPattern(pat) => {
                    self.visit_js_reference_target_inline(pat.left(tree).node_id(), flags);
                    self.visit_js_expr_inline(pat.right(tree).node_id());
                    return;
                }
                NodeKindData::BindingRestElement(rest) => {
                    data = tree.kind_data(rest.argument(tree).node_id());
                }
                NodeKindData::ArrayPattern(array) => {
                    for element in array.elements(tree).iter() {
                        if let Some(element) = tree.get_node_in_sub_range(element) {
                            self.visit_js_reference_target_inline(element.node_id(), flags);
                        }
                    }
                    if let Some(rest) = array.rest(tree) {
                        data = tree.kind_data(rest.node_id());
                    } else {
                        return;
                    }
                }
                NodeKindData::ObjectPattern(object) => {
                    for property in object.properties(tree).iter() {
                        let property = tree.get_node_in_sub_range(property);
                        if property.computed(tree) {
                            self.visit_js_expr_inline(property.key(tree).node_id());
                        }
                        self.visit_js_reference_target_inline(
                            property.value(tree).node_id(),
                            flags,
                        );
                    }
                    if let Some(rest) = object.rest(tree) {
                        data = tree.kind_data(rest.node_id());
                    } else {
                        return;
                    }
                }
                NodeKindData::BindingProperty(property) => {
                    if property.computed(tree) {
                        self.visit_js_expr_inline(property.key(tree).node_id());
                    }
                    data = tree.kind_data(property.value(tree).node_id());
                }
                other => {
                    self.visit_js_reference_target_fallback(other.node_id(), flags);
                    return;
                }
            }
        }
    }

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
                    self.visit_js_expr_id(pat.right(tree).node_id());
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
                            self.visit_js_expr_id(property.key(tree).node_id());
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
                        self.visit_js_expr_id(property.key(tree).node_id());
                    }
                    node_id = property.value(tree).node_id();
                }
                _ => {
                    self.visit_js_expr_id(node_id);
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
                                    self.visit_js_expr_id(expr.node_id());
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
                    self.visit_js_expr_id(spread.argument(tree).node_id());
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
                        self.visit_js_expr_id(expr.node_id());
                    }
                }
                JsxChildData::JsxSpreadChild(spread) => {
                    self.visit_js_expr_id(spread.expression(tree).node_id());
                }
                JsxChildData::JsxElement(el) => self.visit_js_jsx_element(el),
                JsxChildData::JsxFragment(fr) => self.visit_js_jsx_fragment(fr),
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn visit_js_stmt_fallback(&mut self, stmt: Stmt) {
        stmt.visit_with(&mut BuilderVisitor::<false, false>(self));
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
            _ => self.visit_js_expr_id(node_id),
        }
    }
}
