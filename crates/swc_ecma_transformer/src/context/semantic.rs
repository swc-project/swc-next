//! Growing the semantic indexes makes room for new node IDs. Register each
//! binding and reference in its destination scope, even if its declaration
//! is still queued. The examples show the tree after the caller attaches
//! the prepared nodes.
//!
//! Callers compute strictness from the enclosing scope and local directives.
//! Moving a scope can require updating its descendants' flags as well.

use swc_next_ecma_ast::{
    AssignmentOperator, AssignmentTarget, Ast, AstUtf8, BindingIdentifier, DUMMY_SP, Expr,
    IdentifierReference, NodeId, NodeKindData, ReferenceId, ScopeId, SimpleAssignmentTarget, Span,
    SymbolId, Traverse, TraverseCtx, TraverseWith,
};
use swc_next_ecma_semantic::{
    Reference, ReferenceFlags, ScopeModel, SymbolFlags,
    scope::{ScopeFlags, ScopeKind},
};

use super::{StringInterner, TransformCtx, UidGenerator};

/// A generated declaration and its symbol. Attach the declaration once
/// and build a fresh reference at each use.
#[derive(Clone, Copy)]
pub struct BoundIdentifier {
    pub identifier: BindingIdentifier,
    pub symbol: SymbolId,
}

impl BoundIdentifier {
    /// Reserve a fresh name and register the binding in `scope`. Here the
    /// caller attaches the returned identifier as the catch parameter.
    /// Choosing `_unused2` avoids capturing the free read of `_unused`.
    ///
    /// ```js
    /// // Before
    /// try { run(); } catch { report(_unused); }
    /// // After
    /// try { run(); } catch (_unused2) { report(_unused); }
    /// ```
    pub fn named(
        ctx: &mut TransformCtx<'_, '_>,
        scope: ScopeId,
        base: &str,
        flags: SymbolFlags,
    ) -> BoundIdentifier {
        let name = ctx.generate_name(base, 2);
        let identifier = ctx.ast.binding_identifier(DUMMY_SP, name);
        let symbol = ctx.register_binding(scope, identifier, flags);
        BoundIdentifier { identifier, symbol }
    }

    /// Read this binding in the active scope.
    pub(crate) fn read(self, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        Expr::IdentifierReference(self.reference_read(ctx, ctx.current_scope(), DUMMY_SP))
    }

    /// Use the scope where the read will run. Both reads below share one
    /// `SymbolId`, but each has its own AST node and `ReferenceId`.
    ///
    /// ```js
    /// // Before
    /// var _temp;
    /// // After
    /// var _temp;
    /// use(_temp, _temp);
    /// ```
    pub fn reference_read(
        &self,
        ctx: &mut TransformCtx<'_, '_>,
        scope: ScopeId,
        span: Span,
    ) -> IdentifierReference {
        let node = ctx
            .ast
            .identifier_reference(span, self.identifier.name(ctx.ast));
        ctx.register_reference(scope, node, Some(self.symbol), ReferenceFlags::default());
        node
    }

    /// Create a fresh write-only target. The loop head writes `_item` and
    /// the body needs a separate [read](Self::reference_read). Compound
    /// assignments require a reference that both reads and writes.
    ///
    /// ```js
    /// // Before
    /// var _item;
    /// // After
    /// var _item;
    /// for (_item of items) use(_item);
    /// ```
    pub fn reference_write(
        &self,
        ctx: &mut TransformCtx<'_, '_>,
        scope: ScopeId,
        span: Span,
    ) -> IdentifierReference {
        let node = ctx
            .ast
            .identifier_reference(span, self.identifier.name(ctx.ast));
        ctx.register_reference(
            scope,
            node,
            Some(self.symbol),
            ReferenceFlags::default().write_only(),
        );
        node
    }

    /// Build an assignment with a fresh [write target](Self::reference_write).
    /// Reuse the right-hand side and its references, which must already
    /// belong to the destination environment.
    ///
    /// ```js
    /// // Before
    /// var _temp;
    /// initialize();
    /// // After
    /// var _temp;
    /// _temp = initialize();
    /// ```
    pub fn assign(
        &self,
        ctx: &mut TransformCtx<'_, '_>,
        scope: ScopeId,
        span: Span,
        value: Expr,
    ) -> Expr {
        let target = AssignmentTarget::SimpleAssignmentTarget(
            SimpleAssignmentTarget::IdentifierReference(self.reference_write(ctx, scope, span)),
        );
        Expr::AssignmentExpression(ctx.add_node(|ast| {
            ast.assignment_expression(span, target, value, AssignmentOperator::Assign)
        }))
    }
}

impl TransformCtx<'_, '_> {
    /// Reserve a name across plug-ins without declaring a binding.
    /// Here `generate_name("_temp", 2)` returns `_temp3` because `_temp` is
    /// declared and `_temp2` has an unresolved read.
    ///
    /// ```js
    /// // Before
    /// var _temp;
    /// use(_temp2);
    /// // After
    /// var _temp;
    /// var _temp3;
    /// use(_temp2);
    /// ```
    pub fn generate_name(&mut self, base: &str, start_suffix: u64) -> AstUtf8 {
        let (names, ast, interner) = self.names();
        names.next_name(ast, interner, base, start_suffix)
    }

    /// Reserve implicit names such as a JSX factory before generating
    /// temporaries. The initial scan only sees names in the semantic model.
    pub(crate) fn reserve_name(&mut self, name: &str) {
        let (names, _, interner) = self.names();
        names.observe_str(interner, name);
    }
}

impl<'a> TransformCtx<'_, 'a> {
    fn names(&mut self) -> (&mut UidGenerator, &mut Ast<'a>, &mut StringInterner<'a>) {
        let ast = &mut *self.ast;
        let interner = &mut self.state.interner;
        let semantic = &self.state.semantic;
        let names = self.state.used_names.get_or_insert_with(|| {
            let mut names = UidGenerator::new();
            for &name in semantic.symbol_names() {
                names.observe_wtf8(ast, interner, name);
            }
            // Merged TypeScript declarations can have different source names
            // while sharing a canonical symbol, notably default exports.
            for entry in semantic.iter_declarations() {
                if let NodeKindData::BindingIdentifier(identifier) =
                    ast.kind_data(entry.declaration.node)
                {
                    names.observe_utf8(ast, interner, identifier.name(ast));
                }
            }
            for &name in semantic.reference_names() {
                names.observe_utf8(ast, interner, name);
            }
            names
        });
        (names, ast, interner)
    }

    /// `None` can mean an unresolved name or a node without a reference.
    /// Use [`ScopeModel::reference_of`] to distinguish the two.
    pub(crate) fn reference_symbol(&self, node: NodeId) -> Option<SymbolId> {
        let reference = self.semantic().reference_of(node)?;
        self.semantic().reference(reference).symbol
    }

    /// Read a name that becomes explicit during lowering, e.g. a JSX factory.
    pub(crate) fn read_name(&mut self, name: AstUtf8, span: Span) -> Expr {
        let text = self.ast.get_utf8(name).as_bytes();
        let current = self.current_scope();
        let target = self
            .typescript()
            .lookup_value(self.semantic(), current, text);
        let reference = self.ast.identifier_reference(span, name);
        self.register_reference(current, reference, target, ReferenceFlags::default());
        Expr::IdentifierReference(reference)
    }

    /// Register the exact identifier that will appear in the tree. A new
    /// node with the same spelling would lose the symbol mapping. Here
    /// `var` belongs to the hoist scope of `f` even inside the `if` block.
    ///
    /// ```js
    /// // Before
    /// function f() { if (ready) { run(); } }
    /// // After
    /// function f() { if (ready) { var _temp; run(); } }
    /// ```
    pub fn register_binding(
        &mut self,
        scope: ScopeId,
        binding: BindingIdentifier,
        flags: SymbolFlags,
    ) -> SymbolId {
        let name = binding.name(self.ast);
        let text = self.ast.get_utf8(name);
        self.state.semantic.grow_to(self.ast.node_count());
        self.state
            .semantic
            .register_binding(scope, binding.node_id(), name, text, flags)
    }

    /// Register each new reference once in its evaluation scope. The caller
    /// resolves the target. Both reads below run in `f`, but `x` targets the
    /// outer binding and `use` is unresolved (`None`).
    ///
    /// ```js
    /// // Before
    /// let x;
    /// function f() {}
    /// // After
    /// let x;
    /// function f() { use(x); }
    /// ```
    pub fn register_reference(
        &mut self,
        scope: ScopeId,
        reference: IdentifierReference,
        target: Option<SymbolId>,
        flags: ReferenceFlags,
    ) -> ReferenceId {
        let name = reference.name(self.ast);
        let reference = Reference::new(reference.node_id(), target, scope, flags);
        self.state.semantic.grow_to(self.ast.node_count());
        self.state.semantic.register_reference(reference, name)
    }

    /// Extend the semantic indexes for newly allocated nodes. A wrapper
    /// can reuse an existing call and all its references. Register any
    /// new bindings, references or scope owners separately.
    ///
    /// ```js
    /// // Before
    /// initialize();
    /// // After
    /// void initialize();
    /// ```
    pub fn add_node<N>(&mut self, f: impl FnOnce(&mut Ast<'a>) -> N) -> N {
        let node = f(self.ast);
        self.state.semantic.grow_to(self.ast.node_count());
        node
    }

    /// Give a fresh owner its own scope under an active parent.
    /// Use [`Self::move_subtree_to_scope`] to move the call's references
    /// into the new arrow's scope.
    ///
    /// ```js
    /// // Before
    /// run();
    /// // After
    /// (() => run())();
    /// ```
    pub fn create_child_scope(
        &mut self,
        parent: ScopeId,
        owner: NodeId,
        kind: ScopeKind,
        flags: ScopeFlags,
    ) -> ScopeId {
        self.state.semantic.grow_to(self.ast.node_count());
        self.state
            .semantic
            .create_child_scope(parent, owner, kind, flags)
    }

    /// Give a non-root scope a new owner, kind and flags. Its ID, parent,
    /// bindings, references and child scopes stay intact. Neither owner may
    /// own another scope. [`ScopeModel::convert_scope`] refreshes hoist
    /// targets and function body links.
    ///
    /// In this parameter default, the arrow takes over the static block's
    /// scope, including the binding and read of `x`.
    ///
    /// ```js
    /// // Before
    /// function f(C = class { static { let x = 1; use(x); } }) {}
    /// // After
    /// function f(C = class { static #_ = (() => { let x = 1; use(x); })(); }) {}
    /// ```
    pub fn convert_scope(
        &mut self,
        scope: ScopeId,
        owner: NodeId,
        kind: ScopeKind,
        flags: ScopeFlags,
    ) {
        self.state.semantic.grow_to(self.ast.node_count());
        self.state.semantic.convert_scope(scope, owner, kind, flags);
    }

    /// Walk the typed `root` to move only references evaluated in `from`,
    /// preserving their IDs and resolved symbols. Reparent direct child
    /// scopes of `from` within the subtree. Move declarations separately.
    ///
    /// The reads of `use` and the first `x` move to the class scope. The
    /// arrow changes parent but still owns the second read of `x`.
    ///
    /// ```js
    /// // Before
    /// function f(C = class { static { use(x, () => x); } }) {}
    /// // After
    /// function f(C = class { static #_ = use(x, () => x); }) {}
    /// ```
    pub fn move_subtree_to_scope(
        &mut self,
        root: impl TraverseWith<'a>,
        from: ScopeId,
        to: ScopeId,
    ) {
        self.move_subtree_with_references(root, from, to, |_, _, _, _| {});
    }

    /// Retarget selected references without changing their IDs or scopes.
    /// The new binding must have the same name and no uses yet. In this
    /// simplified rewrite, `return C` must keep referring to the class even
    /// if the outer binding read by `use(C)` is later reassigned.
    ///
    /// ```js
    /// // Before
    /// class C { self() { return C; } }
    /// use(C);
    /// // After
    /// let C = class C { self() { return C; } };
    /// use(C);
    /// ```
    pub(crate) fn split_binding_uses(
        &mut self,
        from: SymbolId,
        to: SymbolId,
        select: impl FnMut(ReferenceId) -> bool,
    ) {
        self.state.semantic.split_binding_uses(from, to, select);
    }

    /// The callback sees each reference in its original scope, including
    /// reads inside nested closures. If `from == to`, skip the walk entirely.
    pub(crate) fn move_subtree_with_references(
        &mut self,
        root: impl TraverseWith<'a>,
        from: ScopeId,
        to: ScopeId,
        observe: impl FnMut(&Ast<'a>, &ScopeModel<'a>, ReferenceId, Reference),
    ) {
        debug_assert!(self.semantic().is_scope_active(from) && self.semantic().is_scope_active(to));
        if from == to {
            return;
        }
        let mut mover = ScopeMover {
            observe,
            semantic: &mut self.state.semantic,
            from,
            to,
        };
        root.traverse_with(&mut mover, &mut TraverseCtx::new(self.ast, ()));
    }

    /// Move a non-root scope under a parent outside its own subtree.
    /// The block keeps its bindings and flags. Its hoist target changes
    /// from `f` to the arrow. Descendants inherit the change up to the
    /// next scope with its own hoist target.
    ///
    /// ```js
    /// // Before
    /// function f() { { let value = 1; use(value); } }
    /// // After
    /// function f() { (() => { { let value = 1; use(value); } })(); }
    /// ```
    pub fn reparent_scope(&mut self, scope: ScopeId, parent: ScopeId) {
        self.state.semantic.reparent_scope(scope, parent);
    }

    /// Retire an empty non-root scope and clear its owner's mapping. Move
    /// any bindings, declarations, references and child scopes first. The
    /// ID stays reserved. Use [`Self::convert_scope`] when a replacement
    /// takes over the original body.
    ///
    /// ```js
    /// // Before
    /// class C { static {} }
    /// // After
    /// class C {}
    /// ```
    pub fn remove_scope(&mut self, scope: ScopeId) {
        self.state.semantic.remove_scope(scope);
    }
}

struct ScopeMover<'c, 'a, F> {
    observe: F,
    semantic: &'c mut ScopeModel<'a>,
    from: ScopeId,
    to: ScopeId,
}

impl<'a, F: FnMut(&Ast<'a>, &ScopeModel<'a>, ReferenceId, Reference)> Traverse<'a>
    for ScopeMover<'_, 'a, F>
{
    fn enter_node(&mut self, node: NodeId, ctx: &mut TraverseCtx<'_, 'a>) {
        if let Some(scope) = self.semantic.scope_of(node) {
            // Program scopes keep their fixed outer wrapper.
            if self.semantic.scope(scope).parent == Some(self.from)
                && self.semantic.scope(self.from).node != node
            {
                self.semantic.reparent_scope(scope, self.to);
            }
        }
        if let Some(id) = self.semantic.reference_of(node) {
            let reference = self.semantic.reference(id);
            (self.observe)(ctx.ast, self.semantic, id, reference);
            if reference.scope == self.from {
                self.semantic
                    .move_reference_to_scope(id, self.from, self.to);
            }
        }
    }
}
