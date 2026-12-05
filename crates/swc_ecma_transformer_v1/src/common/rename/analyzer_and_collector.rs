use std::{iter, mem};

use rustc_hash::FxHashMap;
use swc_next_allocator::{
    Idx,
    hash_set::HashSet as ArenaHashSet,
    vec::{ArenaIndexVec, ArenaVec},
};
use swc_next_ecma_ast::*;

use super::analyzer::scope::{
    Assignments, RESERVED_INFINITY, RESERVED_NAN, Scope, ScopeSymbolsBuilder,
};
use crate::common::resolver::context::Resolver;

/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L565>.
pub(super) fn analyzer_and_collect_unresolved<'ast>(
    ast: &'ast Ast<'ast>,
    resolver: &Resolver,
) -> FxHashMap<SymbolId, String> {
    let allocator = ast.allocator();
    let symbol_count = resolver.symbol_count();
    let mut analyzer = AnalyzerAndCollector {
        ast,
        resolver,
        scope: Scope::new(ScopeId::from_usize(0), true, allocator),
        next_scope_id: 1,
        hoisted: allocator.vec(),
        symbols: ArenaIndexVec::from_iter_in(
            iter::repeat_n(SymbolUsage::Unseen, symbol_count),
            allocator,
        ),
        decl_scope: ArenaIndexVec::from_iter_in(iter::repeat_n(None, symbol_count), allocator),
        pattern: false,
        hoist: false,
    };
    ast.root_program().visit_with(&mut analyzer);
    let unresolved = ArenaHashSet::from_iter_in(
        analyzer
            .symbols
            .iter_enumerated()
            .filter(|(_, usage)| **usage == SymbolUsage::Referenced)
            .map(|(id, _)| ast.get_utf8(resolver.symbol_name(id))),
        allocator,
    );
    let mut scope_symbols = ScopeSymbolsBuilder::new(resolver.symbol_count(), allocator);
    analyzer.scope.prepare_renaming(&mut scope_symbols);
    let scope_symbols = scope_symbols.finish();
    let mut assignments = Assignments::new(resolver.symbol_count(), allocator);
    analyzer.scope.rename_in_normal_mode(
        ast,
        resolver,
        &unresolved,
        &mut assignments,
        &scope_symbols,
    );
    assignments.renames
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SymbolUsage {
    Unseen,
    Referenced,
    Declared,
}

struct AnalyzerAndCollector<'visit, 'ast> {
    ast: &'visit Ast<'ast>,
    resolver: &'visit Resolver,
    scope: Scope<'ast>,
    next_scope_id: usize,
    hoisted: ArenaVec<'ast, SymbolId>,
    symbols: ArenaIndexVec<'ast, SymbolId, SymbolUsage>,
    decl_scope: ArenaIndexVec<'ast, SymbolId, Option<ScopeId>>,
    pattern: bool,
    hoist: bool,
}

impl<'ast> AnalyzerAndCollector<'_, 'ast> {
    /// SWC scope entry: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/mod.rs#L89>.
    /// SWC hoisted declarations: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/mod.rs#L123>.
    fn with_scope(&mut self, function: bool, op: impl FnOnce(&mut Self)) {
        let allocator = self.ast.allocator();
        let scope_id = ScopeId::from_usize(self.next_scope_id);
        self.next_scope_id += 1;
        let parent = mem::replace(&mut self.scope, Scope::new(scope_id, function, allocator));
        let hoisted = mem::replace(&mut self.hoisted, allocator.vec());
        let flags = (self.pattern, self.hoist);
        self.hoist = false;
        op(self);
        let mut child = mem::replace(&mut self.scope, parent);
        let child_hoisted = mem::replace(&mut self.hoisted, hoisted);
        (self.pattern, self.hoist) = flags;
        for id in child_hoisted {
            child.add_usage(id);
            self.add_decl(id, true);
        }
        self.scope.children.push(child);
    }

    /// SWC declaration queue: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/scope.rs#L60>.
    /// SWC var hoisting: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/mod.rs#L53>.
    fn add_decl(&mut self, id: SymbolId, hoist: bool) {
        if hoist && !self.scope.function {
            self.hoisted.push(id);
        } else {
            self.scope.add_decl(id, &mut self.decl_scope);
        }
    }

    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L128>.
    fn binding(&mut self, binding: BindingIdentifier, hoist: bool) {
        let Some(id) = self.resolver.symbol(binding.node_id()) else {
            return;
        };
        self.symbols[id] = SymbolUsage::Declared;
        if self.ast.get_utf8(binding.name(self.ast)) != "arguments" {
            self.add_decl(id, hoist);
        }
    }

    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/mod.rs#L189>.
    fn usage(&mut self, node: NodeId, name: AstUtf8) {
        if let Some(id) = self.resolver.symbol(node) {
            self.record_reference(id);
            if self.ast.get_utf8(name) != "arguments" {
                self.scope.add_usage(id);
            }
        }
    }

    fn record_reference(&mut self, id: SymbolId) {
        let usage = &mut self.symbols[id];
        if *usage == SymbolUsage::Unseen {
            *usage = SymbolUsage::Referenced;
        }
    }

    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L389>.
    fn function_contents(&mut self, function: Function) {
        function.params(self.ast).visit_with(self);
        function.body(self.ast).visit_with(self);
    }

    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L264>.
    fn has_rest_or_default(&self, parameters: FormalParameters) -> bool {
        parameters.rest(self.ast).is_some()
            || parameters.items(self.ast).iter().any(|id| {
                let parameter = self.ast.get_node_in_sub_range(id);
                match self.ast.formal_parameter_item_data(parameter) {
                    FormalParameterItemData::FormalParameter(parameter) => {
                        parameter.initializer(self.ast).is_some()
                    }
                    FormalParameterItemData::TsParameterProperty(property) => {
                        property.parameter(self.ast).initializer(self.ast).is_some()
                    }
                }
            })
    }

    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L375>.
    fn loop_body(&mut self, statement: Stmt) {
        self.with_scope(false, |child| {
            if let Some(block) = statement.as_block_statement(child.ast) {
                block.body(child.ast).visit_with(child);
            } else {
                statement.visit_with(child);
            }
        });
    }
}

impl<'a> Visit<'a> for AnalyzerAndCollector<'_, 'a> {
    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/mod.rs#L189>.
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        self.usage(node.node_id(), node.name(self.ast));
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L128>.
    fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
        if self.pattern {
            self.binding(node, self.hoist);
        } else {
            self.usage(node.node_id(), node.name(self.ast));
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L249>.
    fn visit_expr(&mut self, node: Expr) {
        let pattern = mem::replace(&mut self.pattern, false);
        node.visit_children_with(self);
        self.pattern = pattern;
    }

    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/mod.rs#L189>.
    fn visit_numeric_literal(&mut self, node: NumericLiteral) {
        if !node.value(self.ast).is_finite()
            && let Some(raw) = node.raw(self.ast)
        {
            match self.ast.get_utf8(raw) {
                "NaN" => self.scope.reserved |= RESERVED_NAN,
                "Infinity" => self.scope.reserved |= RESERVED_INFINITY,
                _ => {}
            }
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L113>.
    fn visit_assignment_target(&mut self, node: AssignmentTarget) {
        let pattern = mem::replace(&mut self.pattern, false);
        node.visit_children_with(self);
        self.pattern = pattern;
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L468>.
    fn visit_variable_declaration(&mut self, node: VariableDeclaration) {
        let hoist = mem::replace(&mut self.hoist, node.kind(self.ast) == VariableKind::Var);
        node.visit_children_with(self);
        self.hoist = hoist;
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L477>.
    fn visit_variable_declarator(&mut self, node: VariableDeclarator) {
        let pattern = mem::replace(&mut self.pattern, true);
        node.id(self.ast).visit_with(self);
        self.pattern = false;
        node.init(self.ast).visit_with(self);
        self.pattern = pattern;
    }

    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L420>.
    fn visit_formal_parameter(&mut self, node: FormalParameter) {
        node.decorators(self.ast).visit_with(self);
        let flags = (self.pattern, self.hoist);
        self.pattern = true;
        self.hoist = true;
        node.pattern(self.ast).visit_with(self);
        node.initializer(self.ast).visit_with(self);
        (self.pattern, self.hoist) = flags;
    }

    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L420>.
    fn visit_formal_parameter_rest(&mut self, node: FormalParameterRest) {
        node.decorators(self.ast).visit_with(self);
        let flags = (self.pattern, self.hoist);
        self.pattern = true;
        self.hoist = true;
        node.argument(self.ast).visit_with(self);
        (self.pattern, self.hoist) = flags;
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L264>.
    fn visit_function(&mut self, node: Function) {
        if node.function_type(self.ast) == FunctionType::FunctionDeclaration {
            let binding = node.id(self.ast);
            let has_rest = self.has_rest_or_default(node.params(self.ast));
            if let Some(binding) = binding {
                self.binding(binding, true);
                if has_rest {
                    self.usage(binding.node_id(), binding.name(self.ast));
                }
            }
            self.with_scope(true, |child| {
                if has_rest && let Some(binding) = binding {
                    child.usage(binding.node_id(), binding.name(child.ast));
                }
                child.function_contents(node);
            });
        } else if let Some(binding) = node.id(self.ast) {
            self.with_scope(true, |child| {
                child.scope.is_expr_name = true;
                child.binding(binding, true);
                child.with_scope(true, |child| {
                    if child.has_rest_or_default(node.params(child.ast)) {
                        child.usage(binding.node_id(), binding.name(child.ast));
                    }
                    child.function_contents(node);
                });
            });
        } else {
            self.with_scope(true, |child| child.function_contents(node));
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L86>.
    fn visit_arrow_function_expression(&mut self, node: ArrowFunctionExpression) {
        self.with_scope(true, |child| {
            node.params(child.ast).visit_with(child);
            let pattern = mem::replace(&mut child.pattern, false);
            node.body(child.ast).visit_with(child);
            child.pattern = pattern;
        });
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L135>.
    fn visit_block_statement(&mut self, node: BlockStatement) {
        self.with_scope(false, |child| node.body(child.ast).visit_with(child));
    }
    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L446>.
    fn visit_static_block(&mut self, node: StaticBlock) {
        self.with_scope(true, |child| node.body(child.ast).visit_with(child));
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L147>.
    fn visit_catch_clause(&mut self, node: CatchClause) {
        self.with_scope(false, |child| {
            let flags = (child.pattern, child.hoist);
            child.pattern = false;
            node.body(child.ast).body(child.ast).visit_with(child);
            child.pattern = true;
            child.hoist = false;
            node.param(child.ast).visit_with(child);
            (child.pattern, child.hoist) = flags;
        });
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L173>.
    fn visit_class(&mut self, node: Class) {
        if node.class_type(self.ast) == ClassType::ClassDeclaration {
            if let Some(binding) = node.id(self.ast) {
                self.binding(binding, false);
            }
            node.decorators(self.ast).visit_with(self);
            node.super_class(self.ast).visit_with(self);
            node.body(self.ast).visit_with(self);
        } else {
            self.with_scope(false, |child| {
                if let Some(binding) = node.id(child.ast) {
                    child.scope.is_expr_name = true;
                    child.binding(binding, false);
                }
                node.decorators(child.ast).visit_with(child);
                node.super_class(child.ast).visit_with(child);
                node.body(child.ast).visit_with(child);
            });
        }
    }

    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L196>.
    fn visit_method_definition(&mut self, node: MethodDefinition) {
        if node.kind(self.ast) != MethodDefinitionKind::Constructor {
            node.key(self.ast).visit_with(self);
        }
        self.with_scope(true, |child| {
            if node.kind(child.ast) == MethodDefinitionKind::Constructor {
                node.key(child.ast).visit_with(child);
            }
            node.decorators(child.ast).visit_with(child);
            child.function_contents(node.value(child.ast));
        });
    }

    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L441>.
    fn visit_object_property(&mut self, node: ObjectProperty) {
        node.key(self.ast).visit_with(self);
        node.value(self.ast).visit_with(self);
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L375>.
    fn visit_for_statement(&mut self, node: ForStatement) {
        self.with_scope(false, |child| {
            node.init(child.ast).visit_with(child);
            node.test(child.ast).visit_with(child);
            node.update(child.ast).visit_with(child);
            child.loop_body(node.body(child.ast));
        });
    }
    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L349>.
    fn visit_for_in_statement(&mut self, node: ForInStatement) {
        self.with_scope(false, |child| {
            node.left(child.ast).visit_with(child);
            node.right(child.ast).visit_with(child);
            child.loop_body(node.body(child.ast));
        });
    }
    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L362>.
    fn visit_for_of_statement(&mut self, node: ForOfStatement) {
        self.with_scope(false, |child| {
            node.left(child.ast).visit_with(child);
            node.right(child.ast).visit_with(child);
            child.loop_body(node.body(child.ast));
        });
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L406>.
    fn visit_import_specifier(&mut self, node: ImportSpecifier) {
        self.binding(node.local(self.ast), true);
    }
    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L399>.
    fn visit_import_default_specifier(&mut self, node: ImportDefaultSpecifier) {
        self.binding(node.local(self.ast), true);
    }
    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L413>.
    fn visit_import_namespace_specifier(&mut self, node: ImportNamespaceSpecifier) {
        self.binding(node.local(self.ast), true);
    }

    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L551>.
    fn visit_export_named_declaration(&mut self, node: ExportNamedDeclaration) {
        if node.source(self.ast).is_none() {
            node.declaration(self.ast).visit_with(self);
            node.specifiers(self.ast).visit_with(self);
        }
    }
    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L238>.
    fn visit_export_specifier(&mut self, node: ExportSpecifier) {
        if let Some(local) = node.local(self.ast).as_identifier_name(self.ast) {
            self.usage(local.node_id(), local.name(self.ast));
        }
    }
    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L217>.
    fn visit_export_default_declaration(&mut self, node: ExportDefaultDeclaration) {
        match self
            .ast
            .export_default_declaration_kind_data(node.declaration(self.ast))
        {
            ExportDefaultDeclarationKindData::Class(class) => {
                if let Some(binding) = class.id(self.ast) {
                    self.binding(binding, false);
                }
                self.with_scope(true, |child| {
                    class.decorators(child.ast).visit_with(child);
                    class.super_class(child.ast).visit_with(child);
                    class.body(child.ast).visit_with(child);
                });
            }
            ExportDefaultDeclarationKindData::Function(function) => {
                if let Some(binding) = function.id(self.ast) {
                    self.binding(binding, true);
                }
                function.visit_with(self);
            }
            ExportDefaultDeclarationKindData::Expr(expression) => expression.visit_with(self),
            _ => {}
        }
    }
    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L533>.
    fn visit_jsx_element_name(&mut self, node: JsxElementName) {
        match self.ast.jsx_element_name_data(node) {
            JsxElementNameData::JsxIdentifier(identifier) => {
                self.usage(identifier.node_id(), identifier.name(self.ast));
            }
            JsxElementNameData::JsxMemberExpression(member) => {
                member.object(self.ast).visit_with(self)
            }
            JsxElementNameData::JsxNamespacedName(_) => {}
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L543>.
    fn visit_jsx_member_expression_object(&mut self, node: JsxMemberExpressionObject) {
        match self.ast.jsx_member_expression_object_data(node) {
            JsxMemberExpressionObjectData::JsxIdentifier(identifier) => {
                self.usage(identifier.node_id(), identifier.name(self.ast));
            }
            JsxMemberExpressionObjectData::JsxMemberExpression(member) => {
                member.object(self.ast).visit_with(self)
            }
        }
    }

    /// SWC analyzer skips TypeScript types: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer_and_collector.rs#L83>.
    fn visit_ts_type(&mut self, _: TsType) {}
}
