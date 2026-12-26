//! Detection of scopes exposed to dynamic name lookup (`eval` / `with`).
//!
//! Bindings in scopes enclosing a direct `eval` or a `with` statement keep
//! their names and declarations; unaffected scopes are optimized normally.
//!
//! ```js
//! // `secret` is kept unmangled because `eval` can access it; `other` is mangled.
//! function f(secret) { eval("secret"); }
//! function g(other) { return other + 1; }
//! ```

use swc_next_ecma_ast::{
    Ast, CallExpression, Expr, ExprData, IdentifierReference, ScopeId, SymbolId, Visit, VisitWith,
};
use swc_next_ecma_semantic::{
    Semantic,
    scope::{ScopeFlags, ScopeKind},
};

/// An identifier named `eval`, including when wrapped in parentheses.
pub(crate) fn eval_reference(ast: &Ast<'_>, expr: Expr) -> Option<IdentifierReference> {
    let ExprData::IdentifierReference(reference) =
        ast.expr_data(crate::compress::skip_parentheses(ast, expr))
    else {
        return None;
    };
    let name = reference.name(ast);
    (name.len() == 4 && ast.get_utf8(name) == "eval").then_some(reference)
}

/// Returns the callee of a potentially direct eval call. A local binding
/// named `eval` can also hold the intrinsic.
pub(crate) fn direct_eval(ast: &Ast<'_>, call: CallExpression) -> Option<IdentifierReference> {
    if call.optional(ast) {
        return None;
    }
    eval_reference(ast, call.callee(ast))
}

/// Scopes whose names dynamic lookup can observe. Both lists are empty when
/// the program has no dynamic lookup.
#[derive(Default)]
pub(crate) struct DynamicScopes {
    /// Whether dynamic lookup can see the bindings of each scope.
    visible: Vec<bool>,
    /// Whether an unresolved name in each scope can resolve to a binding that
    /// dynamic lookup creates, or to an object property.
    shadowed: Vec<bool>,
}

impl DynamicScopes {
    /// Collects scopes exposed to `with` statements in a single pass over
    /// `semantic.scopes()`. Direct `eval` calls are added via
    /// [`Self::collect_eval_calls`] only when a reference named `eval` is
    /// observed during the main reference/symbol scans.
    pub(crate) fn from_with_scopes(semantic: &Semantic<'_>) -> Self {
        let mut scopes = Self::default();
        for (id, scope) in semantic.scopes().iter_enumerated() {
            if scope.kind == ScopeKind::With {
                scopes.mark(semantic, id, Some(id));
            }
        }
        scopes.propagate_shadowed(semantic);
        scopes
    }

    /// Walks the AST for direct `eval` calls and marks their enclosing scopes.
    /// Returns `true` if any direct `eval` call was found.
    #[cold]
    #[inline(never)]
    pub(crate) fn collect_eval_calls(&mut self, ast: &Ast<'_>, semantic: &Semantic<'_>) -> bool {
        let mut found = false;
        struct EvalVisitor<'a, 'b> {
            ast: &'b Ast<'a>,
            semantic: &'b Semantic<'a>,
            scopes: &'b mut DynamicScopes,
            found: &'b mut bool,
        }
        impl<'a> Visit<'a> for EvalVisitor<'a, '_> {
            const VISIT_TS_TYPES: bool = false;

            fn ast(&self) -> &Ast<'a> {
                self.ast
            }

            fn visit_call_expression(&mut self, call: CallExpression) {
                if let Some(callee) = direct_eval(self.ast, call)
                    && let Some(id) = self.semantic.reference_of(callee.node_id())
                {
                    let scope_id = self.semantic.reference(id).scope;
                    let scope = self.semantic.scope(scope_id);
                    let hoist_target = (!scope.flags.contains(ScopeFlags::STRICT))
                        .then(|| self.semantic.scope_hoist_target(scope_id));
                    // Strict eval creates its own environment for declarations.
                    self.scopes.mark(self.semantic, scope_id, hoist_target);
                    *self.found = true;
                }
                call.visit_children_with(self);
            }
        }
        ast.root_program().visit_with(&mut EvalVisitor {
            ast,
            semantic,
            scopes: self,
            found: &mut found,
        });
        if found {
            self.propagate_shadowed(semantic);
        }
        found
    }

    fn propagate_shadowed(&mut self, semantic: &Semantic<'_>) {
        if self.shadowed.is_empty() {
            return;
        }
        // Scopes are created before their descendants, in id order.
        for (id, scope) in semantic.scopes().iter_enumerated() {
            if let Some(parent) = scope.parent
                && self.shadowed[parent.index()]
            {
                self.shadowed[id.index()] = true;
            }
        }
    }

    /// Marks `scope` and its ancestors as visible and `shadowed` as the root
    /// of shadowed scopes.
    fn mark(&mut self, semantic: &Semantic<'_>, scope: ScopeId, shadowed: Option<ScopeId>) {
        if self.visible.is_empty() {
            let count = semantic.scope_count();
            self.visible = vec![false; count];
            self.shadowed = vec![false; count];
        }
        if let Some(shadowed) = shadowed {
            self.shadowed[shadowed.index()] = true;
        }
        let mut ancestor = Some(scope);
        // The ancestors of a visible scope are visible already.
        while let Some(id) = ancestor
            && !self.visible[id.index()]
        {
            self.visible[id.index()] = true;
            ancestor = semantic.scope(id).parent;
        }
    }

    /// Whether the program has no dynamic lookup.
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.visible.is_empty()
    }

    /// Whether dynamic lookup can see the bindings declared in `scope`.
    #[inline]
    pub(crate) fn is_visible(&self, scope: ScopeId) -> bool {
        self.visible.get(scope.index()).copied().unwrap_or(false)
    }

    /// Whether dynamic lookup can see a binding of `symbol`.
    pub(crate) fn contains(&self, semantic: &Semantic<'_>, symbol: SymbolId) -> bool {
        !self.visible.is_empty()
            && semantic
                .declarations(symbol)
                .any(|declaration| self.visible[declaration.scope.index()])
    }

    /// Whether an unresolved name in `scope` can resolve to a binding or an
    /// object property that only exists at run time.
    #[inline]
    pub(crate) fn shadows(&self, scope: ScopeId) -> bool {
        self.shadowed.get(scope.index()).copied().unwrap_or(false)
    }
}
