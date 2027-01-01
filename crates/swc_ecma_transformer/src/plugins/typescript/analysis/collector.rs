use super::super::{Syntax, TypeScriptOptions};
use super::{enums::EnumCollector, modules::ModuleCollector};
use swc_next_ecma_ast::{
    ArrowFunctionExpression, Ast, BlockStatement, CallExpression, ExprData, Function, Lang,
    MemberExpression, MethodDefinition, NodeId, ObjectProperty, PropertyDefinition, PropertyKind,
    ScopeId, SimpleAssignmentTarget, TsEnumDeclaration, TsEnumMember, TsGlobalDeclaration,
    TsImportEqualsDeclaration, TsModuleDeclaration, UnaryExpression, VariableDeclaration,
    VariableDeclarator, VariableKind, Visit, VisitWith,
};
use swc_next_ecma_semantic::{Semantic, SymbolFlags};

pub(super) struct AnalysisCollector<'visit, 'ast> {
    ast: &'visit Ast<'ast>,
    semantic: &'visit Semantic<'ast>,
    pub(super) enums: EnumCollector,
    ambient: bool,
    current_enum: Option<usize>,
    constant: bool,
    immediately_invoked: Option<NodeId>,
    pub(super) modules: ModuleCollector,
    pub(super) namespaces: Vec<TsModuleDeclaration>,
    pub(super) has_merged_runtime_bindings: bool,
    required_scopes: Vec<bool>,
}

impl<'visit, 'ast> AnalysisCollector<'visit, 'ast> {
    pub(super) fn new(
        ast: &'visit Ast<'ast>,
        semantic: &'visit Semantic<'ast>,
        options: &TypeScriptOptions,
        syntax: Syntax,
    ) -> Self {
        let mut enums = EnumCollector::new(ast, semantic, options, syntax);
        let mut required_scopes = vec![false; semantic.scope_count()];
        let mut has_merged_runtime_bindings = false;

        // A use inside a closure keeps the path to that closure live. Stop at
        // the first marked ancestor so each scope is marked at most once.
        let mut mark = |mut scope: ScopeId| {
            while !required_scopes[scope.index()] {
                required_scopes[scope.index()] = true;
                let Some(parent) = semantic.scope(scope).parent else {
                    break;
                };
                scope = parent;
            }
        };
        let containers = SymbolFlags::NAMESPACE_SPACE | SymbolFlags::IMPORT_EQUALS;
        let mut declarations = containers;
        // Include all const declarations when a member initializer can depend
        // on a const. Intermediate bindings in a chain may live in other scopes.
        if enums.collect_const_bindings {
            declarations |= SymbolFlags::CONST_VAR;
        }
        for (symbol, flags) in semantic.symbol_flags_slice().iter_enumerated() {
            if !flags.intersects(declarations) {
                continue;
            }
            has_merged_runtime_bindings |= flags
                .intersects(SymbolFlags::FUNCTION | SymbolFlags::CLASS)
                && flags.intersects(SymbolFlags::VALUE_MODULE | SymbolFlags::NAMESPACE_MODULE);
            for declaration in semantic.declarations(symbol) {
                mark(declaration.scope);
            }
            if !enums.collect_const_enum_uses || !flags.intersects(containers) {
                continue;
            }
            // In N.E.A, N must expose a container or alias. Checking the
            // first step also covers longer paths without following cycles.
            if !flags.intersects(SymbolFlags::CONST_ENUM | SymbolFlags::IMPORT_EQUALS)
                && !semantic
                    .ts_namespace_members(symbol)
                    .chain(semantic.ts_enum_members(symbol))
                    .any(|member| semantic.symbol_flags(member).intersects(containers))
            {
                continue;
            }
            // A merged namespace or alias can start a longer qualified name.
            // For a plain const enum, a known direct read needs no scope walk.
            let direct = (*flags & containers) == SymbolFlags::CONST_ENUM;
            for &id in semantic.uses(symbol) {
                let reference = semantic.reference(id);
                if !reference.flags.is_read() {
                    continue;
                }
                if direct && let Some(member) = semantic.ts_const_enum_read(id) {
                    enums.inline_candidates.push(member);
                    continue;
                }
                mark(reference.scope);
            }
        }

        Self {
            ast,
            semantic,
            enums,
            required_scopes,
            has_merged_runtime_bindings,
            ambient: ast.lang() == Lang::Dts,
            current_enum: None,
            constant: false,
            immediately_invoked: None,
            modules: ModuleCollector::new(options),
            namespaces: Vec::new(),
        }
    }

    fn visit_function_contents(&mut self, node: NodeId, function: impl VisitWith<'ast, Self>) {
        let region = (self.immediately_invoked != Some(node))
            .then(|| self.enums.availability.enter_deferred());
        function.visit_children_with(self);
        if let Some(region) = region {
            self.enums.availability.exit_deferred(region);
        }
    }

    fn needs_body(&self, node: NodeId) -> bool {
        self.semantic
            .scope_of(node)
            .is_none_or(|scope| self.required_scopes[scope.index()])
    }
}

impl<'ast> Visit<'ast> for AnalysisCollector<'_, 'ast> {
    fn ast(&self) -> &Ast<'ast> {
        self.ast
    }

    // Runtime emission does not depend on expressions inside erased types.
    // Semantic reference flags already distinguish type uses from runtime uses.
    const VISIT_TS_TYPES: bool = false;

    fn visit_block_statement(&mut self, block: BlockStatement) {
        if self.needs_body(block.node_id()) {
            block.visit_children_with(self);
        }
    }

    fn visit_call_expression(&mut self, call: CallExpression) {
        let mut callee = call.callee(self.ast);
        while let ExprData::ParenthesizedExpression(parenthesized) = self.ast.expr_data(callee) {
            callee = parenthesized.expression(self.ast);
        }
        let previous = self.immediately_invoked;
        self.immediately_invoked = Some(callee.node_id());
        call.visit_children_with(self);
        self.immediately_invoked = previous;
    }

    fn visit_function(&mut self, function: Function) {
        if self.needs_body(function.node_id()) {
            self.visit_function_contents(function.node_id(), function);
        }
    }

    fn visit_arrow_function_expression(&mut self, function: ArrowFunctionExpression) {
        if self.needs_body(function.node_id()) {
            self.visit_function_contents(function.node_id(), function);
        }
    }

    fn visit_method_definition(&mut self, method: MethodDefinition) {
        method.decorators(self.ast).visit_with(self);
        // TypeScript's function-like boundary includes a method's computed name,
        // which is outside the Function node in our AST. This is only a constant
        // evaluation rule; computed names still execute when the class is created.
        let region = self.enums.availability.enter_deferred();
        method.key(self.ast).visit_with(self);
        let function = method.value(self.ast);
        if self.needs_body(function.node_id()) {
            self.visit_function_contents(function.node_id(), function);
        } else {
            // Parameter decorators resolve in the class scope, so their
            // enum reads need not appear among the method's references.
            function.params(self.ast).visit_with(self);
        }
        self.enums.availability.exit_deferred(region);
    }

    fn visit_object_property(&mut self, property: ObjectProperty) {
        let region = (property.method(self.ast) || property.kind(self.ast) != PropertyKind::Init)
            .then(|| self.enums.availability.enter_deferred());
        property.visit_children_with(self);
        if let Some(region) = region {
            self.enums.availability.exit_deferred(region);
        }
    }

    fn visit_property_definition(&mut self, property: PropertyDefinition) {
        property.decorators(self.ast).visit_with(self);
        property.key(self.ast).visit_with(self);
        property.type_annotation(self.ast).visit_with(self);
        if let Some(initializer) = property.value(self.ast) {
            let region =
                (!property.r#static(self.ast)).then(|| self.enums.availability.enter_deferred());
            initializer.visit_with(self);
            if let Some(region) = region {
                self.enums.availability.exit_deferred(region);
            }
        }
    }

    fn visit_simple_assignment_target(&mut self, target: SimpleAssignmentTarget) {
        let previous = self
            .enums
            .set_assignment_target(Some(target.node_id()), self.ast);
        target.visit_children_with(self);
        self.enums.set_assignment_target(previous, self.ast);
    }

    fn visit_ts_enum_declaration(&mut self, declaration: TsEnumDeclaration) {
        let owner =
            self.enums
                .record_enum_declaration(declaration, self.ambient, self.ast, self.semantic);
        let previous = std::mem::replace(&mut self.current_enum, owner);
        declaration.visit_children_with(self);
        self.current_enum = previous;
    }

    fn visit_ts_enum_member(&mut self, member: TsEnumMember) {
        self.enums
            .record_member_declaration(member, self.current_enum, self.semantic);
        member.visit_children_with(self);
    }

    fn visit_ts_import_equals_declaration(&mut self, declaration: TsImportEqualsDeclaration) {
        self.modules
            .record_import_equals(declaration, self.ast, self.semantic);
        declaration.visit_children_with(self);
    }

    fn visit_ts_module_declaration(&mut self, declaration: TsModuleDeclaration) {
        self.namespaces.push(declaration);
        let ambient = self.ambient;
        self.ambient |= declaration.declare(self.ast);
        declaration.visit_children_with(self);
        self.ambient = ambient;
    }

    fn visit_ts_global_declaration(&mut self, declaration: TsGlobalDeclaration) {
        let ambient = self.ambient;
        self.ambient = true;
        declaration.visit_children_with(self);
        self.ambient = ambient;
    }

    fn visit_unary_expression(&mut self, expression: UnaryExpression) {
        let target = (expression.operator(self.ast) == swc_next_ecma_ast::UnaryOperator::Delete)
            .then(|| expression.argument(self.ast).node_id());
        let previous = self.enums.set_assignment_target(target, self.ast);
        expression.visit_children_with(self);
        self.enums.set_assignment_target(previous, self.ast);
    }

    fn visit_variable_declaration(&mut self, declaration: VariableDeclaration) {
        let constant = declaration.kind(self.ast) == VariableKind::Const;
        let previous = std::mem::replace(&mut self.constant, constant);
        declaration.visit_children_with(self);
        self.constant = previous;
    }

    fn visit_variable_declarator(&mut self, declarator: VariableDeclarator) {
        self.enums
            .record_variable_declarator(declarator, self.constant, self.ast, self.semantic);
        declarator.visit_children_with(self);
    }

    fn visit_member_expression(&mut self, member: MemberExpression) {
        self.enums
            .record_member_expression(member, self.ast, self.semantic);
        member.visit_children_with(self);
    }
}
