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

use swc_next_allocator::Idx;
use swc_next_ecma_ast::{
    Ast, CallExpression, Expr, ExprData, IdentifierReference, ScopeId, SymbolId, Visit, VisitWith,
};
use swc_next_ecma_semantic::{NameResolution, Semantic, scope::ScopeKind};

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

struct EvalCalls<'a, 'b> {
    ast: &'b Ast<'a>,
    semantic: &'b Semantic<'a>,
    scopes: &'b mut DynamicScopes,
}

impl<'a> Visit<'a> for EvalCalls<'a, '_> {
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
            // Strict eval creates its own environment for declarations.
            self.scopes.mark(
                self.semantic,
                scope_id,
                (!scope.flags.strict).then_some(scope.hoist_target),
            );
        }
        call.visit_children_with(self);
    }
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
    pub(crate) fn build(ast: &Ast<'_>, semantic: &Semantic<'_>) -> Self {
        let mut scopes = Self::default();
        for entry in semantic.iter_scopes() {
            if entry.scope.kind == ScopeKind::With {
                scopes.mark(semantic, entry.id, Some(entry.id));
            }
        }
        // A direct `eval` call reads either a local binding named `eval` or an
        // unresolved/uncertain reference named `eval`. Checking symbols for
        // resolved targets avoids loading source text for resolved references.
        let has_eval = semantic.iter_symbols().any(|entry| {
            entry.symbol.name.len() == 4
                && !semantic.uses(entry.id).is_empty()
                && ast.get_wtf8(entry.symbol.name).as_bytes() == b"eval"
        }) || semantic.iter_references().any(|entry| {
            !matches!(entry.reference.resolution(), NameResolution::Resolved(_))
                && entry.reference.flags.is_read()
                && {
                    let name = semantic.reference_names()[entry.id];
                    name.len() == 4 && ast.get_utf8(name) == "eval"
                }
        });
        if has_eval {
            ast.root_program().visit_with(&mut EvalCalls {
                ast,
                semantic,
                scopes: &mut scopes,
            });
        }
        if scopes.shadowed.is_empty() {
            return scopes;
        }
        // Scopes are created before their descendants, in id order.
        for entry in semantic.iter_scopes() {
            if let Some(parent) = entry.scope.parent
                && scopes.shadowed[parent.index()]
            {
                scopes.shadowed[entry.id.index()] = true;
            }
        }
        scopes
    }

    /// Marks `scope` and its ancestors as visible and `shadowed` as the root
    /// of shadowed scopes.
    fn mark(&mut self, semantic: &Semantic<'_>, scope: ScopeId, shadowed: Option<ScopeId>) {
        if self.visible.is_empty() {
            let count = semantic
                .iter_scopes()
                .last()
                .map_or(0, |entry| entry.id.index() + 1);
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
