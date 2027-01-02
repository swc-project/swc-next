//! Gather JSX references and hook signatures before registration wraps any
//! expressions. Both consumers refer to the source functions by node ID.

use super::{
    build::runtime_expression,
    hooks::{HookCollector, HookSignature},
};
use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_ecma_ast::{
    ArrowFunctionExpression, Ast, CallExpression, Class, ExprData, FormalParameters, Function,
    JsxElementName, JsxElementNameData, JsxMemberExpressionObjectData, JsxOpeningElement, NodeId,
    Program, SymbolId, VariableDeclarator, Visit, VisitWith,
};
use swc_next_ecma_semantic::Semantic;

#[derive(Default)]
pub(super) struct Analysis {
    pub used_in_jsx: FxHashSet<SymbolId>,
    pub signatures: FxHashMap<NodeId, FunctionSignatures>,
}

pub(super) struct FunctionSignatures {
    pub own: Option<HookSignature>,
    pub has_nested: bool,
}

impl Analysis {
    pub fn collect<'ast>(program: Program, ast: &Ast<'ast>, semantic: &Semantic<'ast>) -> Self {
        let mut collector = Collector {
            ast,
            semantic,
            analysis: Self::default(),
            hooks: None,
            declarator: None,
        };
        program.visit_with(&mut collector);
        collector.analysis
    }
}

struct Collector<'visit, 'ast> {
    ast: &'visit Ast<'ast>,
    semantic: &'visit Semantic<'ast>,
    analysis: Analysis,
    hooks: Option<HookCollector<'visit, 'ast>>,
    declarator: Option<VariableDeclarator>,
}

impl Collector<'_, '_> {
    fn function(&mut self, owner: NodeId, visit: impl FnOnce(&mut Self)) {
        let outer = self
            .hooks
            .replace(HookCollector::new(self.ast, self.semantic, owner));
        let before = self.analysis.signatures.len();
        visit(self);
        let hooks = std::mem::replace(&mut self.hooks, outer);
        // Children finish first. Keep the path to every nested signature,
        // even through a function with no hooks of its own.
        let has_nested = self.analysis.signatures.len() != before;
        let own = hooks.and_then(HookCollector::into_signature);
        if has_nested || own.is_some() {
            self.analysis
                .signatures
                .insert(owner, FunctionSignatures { own, has_nested });
        }
    }

    fn add_reference(&mut self, node: NodeId) {
        let symbol = self
            .semantic
            .reference_of(node)
            .and_then(|reference| self.semantic.reference(reference).symbol);
        if let Some(symbol) = symbol {
            self.analysis.used_in_jsx.insert(symbol);
        }
    }

    fn jsx_name_root(&self, name: JsxElementName) -> Option<NodeId> {
        match self.ast.jsx_element_name_data(name) {
            JsxElementNameData::JsxIdentifier(identifier) => Some(identifier.node_id()),
            JsxElementNameData::JsxMemberExpression(member) => {
                let mut object = member.object(self.ast);
                loop {
                    match self.ast.jsx_member_expression_object_data(object) {
                        JsxMemberExpressionObjectData::JsxIdentifier(identifier) => {
                            return Some(identifier.node_id());
                        }
                        JsxMemberExpressionObjectData::JsxMemberExpression(member) => {
                            object = member.object(self.ast);
                        }
                    }
                }
            }
            JsxElementNameData::JsxNamespacedName(_) => None,
        }
    }
}

impl<'ast> Visit<'ast> for Collector<'_, 'ast> {
    const VISIT_TS_TYPES: bool = false;

    fn visit_function(&mut self, node: Function) {
        self.function(node.node_id(), |this| node.visit_children_with(this));
    }

    fn visit_arrow_function_expression(&mut self, node: ArrowFunctionExpression) {
        self.function(node.node_id(), |this| node.visit_children_with(this));
    }

    // A class or parameter initializer does not contribute to the surrounding
    // signature. Still collect nested functions and JSX inside it.
    fn visit_class(&mut self, class: Class) {
        let outer = self.hooks.take();
        class.visit_children_with(self);
        self.hooks = outer;
    }

    fn visit_formal_parameters(&mut self, params: FormalParameters) {
        let outer = self.hooks.take();
        params.visit_children_with(self);
        self.hooks = outer;
    }

    fn visit_variable_declarator(&mut self, node: VariableDeclarator) {
        let outer = self.declarator.replace(node);
        node.visit_children_with(self);
        self.declarator = outer;
    }

    fn ast(&self) -> &Ast<'ast> {
        self.ast
    }

    fn visit_jsx_opening_element(&mut self, opening: JsxOpeningElement) {
        if let Some(root) = self.jsx_name_root(opening.name(self.ast)) {
            self.add_reference(root);
        }
        opening.visit_children_with(self);
    }

    fn visit_call_expression(&mut self, call: CallExpression) {
        let callee_name = match self
            .ast
            .expr_data(runtime_expression(call.callee(self.ast), self.ast))
        {
            ExprData::IdentifierReference(identifier) => {
                Some(self.ast.get_utf8(identifier.name(self.ast)))
            }
            ExprData::MemberExpression(member) => member
                .property(self.ast)
                .as_identifier_name(self.ast)
                .map(|identifier| self.ast.get_utf8(identifier.name(self.ast))),
            _ => None,
        };
        let jsx_like = callee_name
            .is_some_and(|name| matches!(name, "createElement" | "jsx" | "jsxs" | "jsxDEV"));
        if jsx_like
            && let Some(argument) = call.arguments(self.ast).iter().next()
            && let Some(expression) = self.ast.get_node_in_sub_range(argument).as_expr(self.ast)
            && let ExprData::IdentifierReference(identifier) =
                self.ast.expr_data(runtime_expression(expression, self.ast))
        {
            self.add_reference(identifier.node_id());
        }
        // Nested hooks contribute to the signature before their outer call.
        call.visit_children_with(self);
        if let Some(hooks) = &mut self.hooks {
            hooks.collect_call(call, self.declarator);
        }
    }
}
