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
    ArrowFunctionExpression, Ast, AstUtf8, Class, ClassElementData, Decorator, Expr,
    FormalParameters, Function, NodeId, NodeKind, NodeKindData, SubRange, WalkAction, WalkFilter,
    WalkVisitor,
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
        ast.walk_descendants_with(function, &FILTER, &mut finder)
            .is_stopped()
    }

    pub(super) fn blocks_inline_arrow(ast: &'b Ast<'_>, arrow: ArrowFunctionExpression) -> bool {
        let mut finder = Self::InlineArrow.finder(ast);
        finder.walk(arrow.node_id())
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
        finder.walk(params.node_id()) || value.is_some_and(|value| finder.walk(value.node_id()))
    }

    fn finder<'a>(self, ast: &'b Ast<'a>) -> FunctionContext<'a, 'b> {
        FunctionContext {
            ast,
            check: self,
            own_context: !matches!(self, Self::InlineArrow),
        }
    }
}

const FILTER: WalkFilter = WalkFilter::js_kinds(&[
    NodeKind::Function,
    NodeKind::ArrowFunctionExpression,
    NodeKind::Class,
    NodeKind::ThisExpression,
    NodeKind::Super,
    NodeKind::MetaProperty,
    NodeKind::CallExpression,
    NodeKind::IdentifierReference,
    NodeKind::BindingIdentifier,
]);

struct FunctionContext<'a, 'b> {
    ast: &'b Ast<'a>,
    check: ContextCheck<'b>,
    own_context: bool,
}

/// The methods return whether they found code that depends on the context.
impl FunctionContext<'_, '_> {
    fn walk(&mut self, node: NodeId) -> bool {
        self.ast.walk_with(node, &FILTER, self).is_stopped()
    }

    /// Checks code that has its own function context.
    fn nested(&mut self, walk: impl FnOnce(&mut Self) -> bool) -> bool {
        if matches!(self.check, ContextCheck::IifeToArrow(_)) {
            return false;
        }
        let prev = self.own_context;
        self.own_context = matches!(self.check, ContextCheck::MethodToArrow);
        let found = walk(self);
        self.own_context = prev;
        found
    }

    fn decorators(&mut self, decorators: SubRange<Decorator>) -> bool {
        decorators
            .iter()
            .any(|id| self.walk(self.ast.get_node_in_sub_range(id).node_id()))
    }

    /// Checks the parts of a class that use the surrounding context, such as
    /// decorators, heritage, and computed keys, apart from the other parts.
    fn class(&mut self, class: Class) -> bool {
        let ast = self.ast;
        if self.decorators(class.decorators(ast))
            || class
                .super_class(ast)
                .is_some_and(|heritage| self.walk(heritage.node_id()))
        {
            return true;
        }
        class.body(ast).body(ast).iter().any(|id| {
            match ast.class_element_data(ast.get_node_in_sub_range(id)) {
                ClassElementData::MethodDefinition(method) => {
                    self.decorators(method.decorators(ast))
                        || method.computed(ast) && self.walk(method.key(ast).node_id())
                        || self.walk(method.value(ast).node_id())
                }
                ClassElementData::PropertyDefinition(property) => {
                    self.decorators(property.decorators(ast))
                        || property.computed(ast) && self.walk(property.key(ast).node_id())
                        || property
                            .value(ast)
                            .is_some_and(|value| self.nested(|finder| finder.walk(value.node_id())))
                }
                ClassElementData::StaticBlock(block) => {
                    self.nested(|finder| finder.walk(block.node_id()))
                }
                ClassElementData::TsMethodDefinition(_) | ClassElementData::TsIndexSignature(_) => {
                    false
                }
            }
        })
    }
}

impl WalkVisitor for FunctionContext<'_, '_> {
    fn enter(&mut self, node: NodeKindData) -> WalkAction {
        let ast = self.ast;
        let reserved =
            |name: AstUtf8| name.len() == 5 && matches!(ast.get_utf8(name), "await" | "yield");
        let found = match node {
            NodeKindData::Function(_) => {
                if !self.nested(|finder| {
                    ast.walk_descendants_with(node, &FILTER, finder)
                        .is_stopped()
                }) {
                    return WalkAction::Skip;
                }
                true
            }
            NodeKindData::ArrowFunctionExpression(_) => {
                if let ContextCheck::IifeToArrow(converted) = self.check
                    && converted.contains(node.node_id())
                {
                    return WalkAction::Skip;
                }
                false
            }
            NodeKindData::Class(class)
                if !matches!(
                    self.check,
                    ContextCheck::MethodToArrow | ContextCheck::InlineArrow
                ) =>
            {
                if !self.class(class) {
                    return WalkAction::Skip;
                }
                true
            }
            NodeKindData::ThisExpression(_)
            | NodeKindData::Super(_)
            | NodeKindData::MetaProperty(_) => self.own_context,
            NodeKindData::CallExpression(call) => crate::dynamic::direct_eval(ast, call).is_some(),
            NodeKindData::IdentifierReference(reference) => {
                let name = reference.name(ast);
                reserved(name)
                    || self.own_context && name.len() == 9 && ast.get_utf8(name) == "arguments"
            }
            NodeKindData::BindingIdentifier(binding) => reserved(binding.name(ast)),
            _ => false,
        };
        if found {
            WalkAction::Stop
        } else {
            WalkAction::Continue
        }
    }
}
