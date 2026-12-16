//! Checks whether arrow conversion or inlining would change function context.
//!
//! ```js
//! // Before
//! (function () { return this.x; })();
//! (function () { return obj.x; })();
//!
//! // After
//! (function () { return this.x; })();
//! obj.x;
//! ```

use swc_next_ecma_ast::{
    Argument, ArrowFunctionExpression, AssignmentTarget, Ast, BindingIdentifier, BindingPattern,
    CallExpression, Class, ClassElement, ClassElementData, Decl, Expr, FormalParameterItem,
    FormalParameters, Function, IdentifierReference, MetaProperty, ObjectPropertyKind, PropertyKey,
    Stmt, Super, ThisExpression, Visit, VisitWith,
};

use crate::id_set::SmallNodeSet;

/// All checks reject direct `eval` and the names `await` and `yield` in the
/// parts of the tree they visit.
#[derive(Clone, Copy)]
pub(super) enum ContextCheck<'b> {
    /// Object methods conservatively check even nested functions and classes.
    MethodToArrow,
    /// Skip nested function contexts and arrows already checked during conversion.
    IifeToArrow(&'b SmallNodeSet),
    /// Check nested function contexts for forbidden names only.
    InlineFunction,
    /// Arrows inherit their context, so only names matter throughout the tree.
    InlineArrow,
}

impl<'b> ContextCheck<'b> {
    pub(super) fn blocks_function(self, ast: &'b Ast<'_>, function: Function) -> bool {
        let mut finder = self.finder(ast);
        // Only nested functions introduce a new context for this check.
        function.visit_children_with(&mut finder);
        finder.found
    }

    pub(super) fn blocks_inline_arrow(ast: &'b Ast<'_>, arrow: ArrowFunctionExpression) -> bool {
        let mut finder = Self::InlineArrow.finder(ast);
        arrow.visit_with(&mut finder);
        finder.found
    }

    pub(super) fn blocks_inline_body(
        ast: &'b Ast<'_>,
        is_arrow: bool,
        params: FormalParameters,
        value: Option<Expr>,
    ) -> bool {
        let check = if is_arrow {
            Self::InlineArrow
        } else {
            Self::InlineFunction
        };
        let mut finder = check.finder(ast);
        params.visit_with(&mut finder);
        if !finder.found {
            value.visit_with(&mut finder);
        }
        finder.found
    }

    fn finder<'a>(self, ast: &'b Ast<'a>) -> FunctionContext<'a, 'b> {
        FunctionContext {
            ast,
            check: self,
            own_context: !matches!(self, Self::InlineArrow),
            found: false,
        }
    }
}

struct FunctionContext<'a, 'b> {
    ast: &'b Ast<'a>,
    check: ContextCheck<'b>,
    own_context: bool,
    found: bool,
}

impl FunctionContext<'_, '_> {
    fn nested(&mut self, visit: impl FnOnce(&mut Self)) {
        if self.found || matches!(self.check, ContextCheck::IifeToArrow(_)) {
            return;
        }
        let prev = self.own_context;
        self.own_context = matches!(self.check, ContextCheck::MethodToArrow);
        visit(self);
        self.own_context = prev;
    }
}

impl<'a> Visit<'a> for FunctionContext<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_stmt(&mut self, node: Stmt) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_decl(&mut self, node: Decl) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_expr(&mut self, node: Expr) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_binding_pattern(&mut self, node: BindingPattern) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_assignment_target(&mut self, node: AssignmentTarget) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_property_key(&mut self, node: PropertyKey) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_argument(&mut self, node: Argument) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_object_property_kind(&mut self, node: ObjectPropertyKind) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_formal_parameter_item(&mut self, node: FormalParameterItem) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_class_element(&mut self, node: ClassElement) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    fn visit_function(&mut self, node: Function) {
        self.nested(|finder| node.visit_children_with(finder));
    }

    fn visit_arrow_function_expression(&mut self, node: ArrowFunctionExpression) {
        if self.found {
            return;
        }
        if let ContextCheck::IifeToArrow(converted) = self.check
            && converted.contains(node.node_id())
        {
            return;
        }
        node.visit_children_with(self);
    }

    fn visit_class(&mut self, node: Class) {
        if self.found {
            return;
        }
        if matches!(
            self.check,
            ContextCheck::MethodToArrow | ContextCheck::InlineArrow
        ) {
            node.visit_children_with(self);
            return;
        }
        // Decorators, heritage, and computed keys use the surrounding context.
        let ast = self.ast;
        node.decorators(ast).visit_with(self);
        node.super_class(ast).visit_with(self);
        for id in node.body(ast).body(ast).iter() {
            if self.found {
                return;
            }
            match ast.class_element_data(ast.get_node_in_sub_range(id)) {
                ClassElementData::MethodDefinition(method) => {
                    method.decorators(ast).visit_with(self);
                    if method.computed(ast) {
                        method.key(ast).visit_with(self);
                    }
                    method.value(ast).visit_with(self);
                }
                ClassElementData::PropertyDefinition(property) => {
                    property.decorators(ast).visit_with(self);
                    if property.computed(ast) {
                        property.key(ast).visit_with(self);
                    }
                    if let Some(value) = property.value(ast) {
                        self.nested(|finder| value.visit_with(finder));
                    }
                }
                ClassElementData::StaticBlock(block) => {
                    self.nested(|finder| block.visit_with(finder));
                }
                ClassElementData::TsMethodDefinition(_) | ClassElementData::TsIndexSignature(_) => {
                }
            }
        }
    }

    #[inline]
    fn visit_this_expression(&mut self, _node: ThisExpression) {
        if self.own_context {
            self.found = true;
        }
    }

    #[inline]
    fn visit_super(&mut self, _node: Super) {
        if self.own_context {
            self.found = true;
        }
    }

    #[inline]
    fn visit_meta_property(&mut self, _node: MetaProperty) {
        if self.own_context {
            self.found = true;
        }
    }

    #[inline]
    fn visit_call_expression(&mut self, node: CallExpression) {
        if self.found {
            return;
        }
        if crate::dynamic::direct_eval(self.ast, node).is_some() {
            self.found = true;
            return;
        }
        node.visit_children_with(self);
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if self.found {
            return;
        }
        let name = node.name(self.ast);
        let len = name.len();
        if len == 5 && matches!(self.ast.get_utf8(name), "await" | "yield")
            || self.own_context && len == 9 && self.ast.get_utf8(name) == "arguments"
        {
            self.found = true;
        }
    }

    #[inline]
    fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
        if !self.found {
            let name = node.name(self.ast);
            if name.len() == 5 && matches!(self.ast.get_utf8(name), "await" | "yield") {
                self.found = true;
            }
        }
    }
}
