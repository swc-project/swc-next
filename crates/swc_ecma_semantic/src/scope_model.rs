//! Scope, binding, declaration, and reference indexes for transforms.
//!
//! The model consumes Semantic's basic indexes without retaining its hoisting
//! conflict tables or TypeScript member and alias lookup indexes.
//! Index mutations take semantic records and identifiers, not an AST. Transforms
//! read syntax and coordinate subtree edits through TransformCtx.

use swc_next_allocator::{
    IndexSlice,
    hash_map::HashMap as ArenaHashMap,
    vec::{ArenaIndexVec, ArenaVec},
};
use swc_next_ecma_ast::{AstUtf8, AstWtf8, NodeId, ReferenceId, ScopeId, SymbolId};

use crate::{
    BindingIterator, Declaration, DeclarationId, DeclarationIdIterator, DeclarationIterator,
    InternalNames, NodeSemanticId, Redeclarations, Reference, ReferenceIterator, ReferenceSpace,
    ScopeMap, Semantic, SymbolFlags,
    binder::{
        Range, ReferenceTable, SymbolLinks, SymbolTable, TsContainer, TsSpaceMask,
        lookup::{
            LexicalLookup, NameLookupQuery, TsNameLookup, lookup_name_in_scopes, symbol_visible_in,
        },
    },
    scope::{Scope, ScopeFlags, ScopeKind, ScopeTable},
};

/// The basic semantic indexes needed by transforms.
///
/// Scope, symbol, declaration, reference, and node identities are preserved.
/// This model maintains basic indexes without Semantic's TypeScript
/// name-resolution queries or AST traversal.
#[derive(Debug)]
pub struct ScopeModel<'a> {
    scopes: ScopeTable<'a>,
    removed_scopes: ArenaVec<'a, u64>,
    symbols: SymbolTable<'a>,
    symbol_links: SymbolLinks<'a>,
    references: ReferenceTable<'a>,
    declarations: ArenaIndexVec<'a, DeclarationId, Declaration>,
    redeclarations: Redeclarations<'a>,
    redeclared: ArenaVec<'a, u64>,
    uses: UseLists<'a>,
    scope_maps: ArenaIndexVec<'a, ScopeId, ScopeMap<'a>>,
    node_semantic: ArenaIndexVec<'a, NodeId, NodeSemanticId>,
}

/// Keep bound uses compact until a transform changes a symbol. Source
/// references and the order within each use list keep their original IDs.
struct UseLists<'a> {
    ids: ArenaVec<'a, ReferenceId>,
    ranges: ArenaIndexVec<'a, SymbolId, Range>,
    changed: ArenaHashMap<'a, SymbolId, ArenaVec<'a, ReferenceId>>,
    generated: ArenaVec<'a, ArenaVec<'a, ReferenceId>>,
}

impl<'a> UseLists<'a> {
    fn push_symbol(&mut self) {
        self.generated.push(ArenaVec::new_in(self.ids.bump()));
    }

    fn get(&self, symbol: SymbolId) -> &[ReferenceId] {
        let Some(&range) = self.ranges.get(symbol) else {
            return &self.generated[symbol.index() - self.ranges.len()];
        };
        if let Some(ids) = self.changed.get(&symbol) {
            return ids;
        }
        let start = range.start as usize;
        &self.ids[start..start + range.len as usize]
    }

    fn get_mut(&mut self, symbol: SymbolId) -> &mut ArenaVec<'a, ReferenceId> {
        let Some(&range) = self.ranges.get(symbol) else {
            return &mut self.generated[symbol.index() - self.ranges.len()];
        };
        self.changed.entry(symbol).or_insert_with(|| {
            let start = range.start as usize;
            let len = range.len as usize;
            let mut ids = ArenaVec::with_capacity_in(len + 1, self.ids.bump());
            ids.extend_from_slice(&self.ids[start..start + len]);
            ids
        })
    }
}

impl std::fmt::Debug for UseLists<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sources = self.ranges.iter_enumerated().map(|(id, _)| self.get(id));
        f.debug_list()
            .entries(sources)
            .entries(self.generated.iter())
            .finish()
    }
}

/// Read-only input tables for transforms that still need to resolve TypeScript
/// names. Use these with the corresponding [`ScopeModel`] until type erasure
/// is complete. New declarations belong to the scope model alone.
#[derive(Debug)]
pub struct TypeScriptBindings<'a> {
    internal_names: InternalNames<'a>,
    namespace_members: ArenaHashMap<'a, SymbolId, ScopeMap<'a>>,
    enum_members: ArenaHashMap<'a, SymbolId, ScopeMap<'a>>,
    scope_containers: ArenaHashMap<'a, ScopeId, Range>,
    containers: ArenaVec<'a, TsContainer>,
    import_alias_spaces: ArenaHashMap<'a, SymbolId, TsSpaceMask>,
}

impl<'a> TypeScriptBindings<'a> {
    /// Resolve an implicit value reference, e.g. a JSX factory, using the
    /// current lexical scopes and original merged TypeScript containers.
    pub fn lookup_value(
        &self,
        model: &ScopeModel<'a>,
        scope: ScopeId,
        name: &[u8],
    ) -> Option<SymbolId> {
        let lexical = LexicalLookup {
            scopes: model.scopes.data_slice(),
            function_bodies: model.scopes.function_body_slice(),
            symbols: &model.symbols,
            internal_names: &self.internal_names,
            scope_maps: &model.scope_maps,
        };
        let ts = TsNameLookup {
            namespace_members: &self.namespace_members,
            enum_members: &self.enum_members,
            scope_containers: &self.scope_containers,
            containers: &self.containers,
            import_alias_spaces: &self.import_alias_spaces,
        };
        lookup_name_in_scopes(
            lexical,
            &ts,
            NameLookupQuery {
                scope,
                name,
                space: ReferenceSpace::Value,
            },
        )
    }

    /// The original value-space target of a reference, including import aliases.
    pub fn reference_value_target(
        &self,
        model: &ScopeModel<'a>,
        id: ReferenceId,
    ) -> Option<SymbolId> {
        let reference = model.reference(id);
        let symbol = reference.symbol?;
        let space = reference.flags.space.value_target_space();
        symbol_visible_in(&model.symbols, &self.import_alias_spaces, symbol, space)
            .then_some(symbol)
    }

    /// An exported member of a merged namespace.
    pub fn namespace_member(&self, owner: SymbolId, name: &[u8]) -> Option<SymbolId> {
        self.namespace_members
            .get(&owner)
            .and_then(|members| members.get(name))
    }

    /// A member of a merged enum.
    pub fn enum_member(&self, owner: SymbolId, name: &[u8]) -> Option<SymbolId> {
        self.enum_members
            .get(&owner)
            .and_then(|members| members.get(name))
    }
}

impl<'a> ScopeModel<'a> {
    /// Consume the semantic model, reusing its basic indexes and compact use lists.
    pub fn new(semantic: Semantic<'a>) -> Self {
        Self::with_typescript(semantic).0
    }

    /// Move the TypeScript lookup tables out alongside the mutable indexes.
    /// Both views retain input scope, symbol and reference identities.
    pub fn with_typescript(semantic: Semantic<'a>) -> (Self, TypeScriptBindings<'a>) {
        let allocator = semantic.use_ids.bump();
        let uses = UseLists {
            ids: semantic.use_ids,
            ranges: semantic.use_ranges,
            changed: ArenaHashMap::new_in(allocator),
            generated: ArenaVec::new_in(allocator),
        };

        let typescript = TypeScriptBindings {
            internal_names: semantic.internal_names,
            namespace_members: semantic.ts_namespace_members,
            enum_members: semantic.ts_enum_members,
            scope_containers: semantic.ts_scope_containers,
            containers: semantic.ts_containers,
            import_alias_spaces: semantic.ts_import_alias_spaces,
        };
        let model = Self {
            scopes: semantic.scopes,
            removed_scopes: ArenaVec::new_in(allocator),
            symbols: semantic.symbols,
            symbol_links: semantic.symbol_links,
            references: semantic.references,
            declarations: semantic.declarations,
            redeclarations: semantic.redeclarations,
            redeclared: semantic.redeclared,
            uses,
            scope_maps: semantic.scope_maps,
            node_semantic: semantic.node_semantic,
        };
        (model, typescript)
    }

    /// Total number of scope slots allocated in this model (including retired scopes).
    #[inline]
    pub fn scope_count(&self) -> usize {
        self.scopes.len()
    }

    /// The scope with the given id.
    #[inline]
    pub fn scope(&self, id: ScopeId) -> Scope {
        self.scopes.get(id)
    }

    /// Nearest ancestor (or self) where `var` declarations hoist to.
    #[inline]
    pub fn scope_hoist_target(&self, id: ScopeId) -> ScopeId {
        *self.scopes.hoist_target(id)
    }

    /// Separate body environment when `id` is a function with parameter expressions.
    #[inline]
    pub fn scope_function_body(&self, id: ScopeId) -> Option<ScopeId> {
        *self.scopes.function_body(id)
    }

    /// Returns whether `id` has not been retired via [`Self::remove_scope`].
    #[inline]
    pub fn is_scope_active(&self, id: ScopeId) -> bool {
        let index = id.index();
        self.removed_scopes
            .get(index >> 6)
            .is_none_or(|&word| (word & (1u64 << (index & 63))) == 0)
    }

    /// Total number of symbols in this model.
    #[inline]
    pub fn symbol_count(&self) -> usize {
        self.symbols.len()
    }

    /// Iterates every [`SymbolId`] in declaration order.
    #[inline]
    pub fn symbol_ids(
        &self,
    ) -> impl ExactSizeIterator<Item = SymbolId> + DoubleEndedIterator + use<> {
        (0..self.symbols.len()).map(|index| {
            // SAFETY: `SymbolTable` enforces `len <= SymbolId::MAX`.
            unsafe { SymbolId::from_usize_unchecked(index) }
        })
    }

    /// The aggregate declaration flags of `id`, without loading its name or declaration id.
    #[inline]
    pub fn symbol_flags(&self, id: SymbolId) -> SymbolFlags {
        *self.symbols.flags(id)
    }

    /// The aggregate declaration flags of all symbols, indexed by [`SymbolId`].
    #[inline]
    pub fn symbol_flags_slice(&self) -> &IndexSlice<SymbolId, [SymbolFlags]> {
        IndexSlice::new(self.symbols.as_slices().0)
    }

    /// The first declaration id contributing to `id`.
    #[inline]
    pub fn symbol_declaration(&self, id: SymbolId) -> DeclarationId {
        *self.symbols.declaration(id)
    }

    /// The first declaration ids of all symbols, indexed by [`SymbolId`].
    #[inline]
    pub fn symbol_declarations(&self) -> &IndexSlice<SymbolId, [DeclarationId]> {
        IndexSlice::new(self.symbols.as_slices().1)
    }

    /// The identifier spelling of `id`.
    #[inline]
    pub fn symbol_name(&self, id: SymbolId) -> AstWtf8 {
        *self.symbols.name(id)
    }

    /// The identifier spellings of all symbols, indexed by [`SymbolId`].
    #[inline]
    pub fn symbol_names(&self) -> &IndexSlice<SymbolId, [AstWtf8]> {
        IndexSlice::new(self.symbols.as_slices().2)
    }

    /// Retained name-coupling constraints; see [`Semantic::linked_symbols`].
    #[inline]
    pub fn linked_symbols(&self, id: SymbolId) -> impl Iterator<Item = SymbolId> + '_ {
        self.symbol_links.symbols(id)
    }

    /// The reference with the given id.
    #[inline]
    pub fn reference(&self, id: ReferenceId) -> Reference {
        self.references[id]
    }

    /// The identifier spellings of all references, indexed by [`ReferenceId`].
    #[inline]
    pub fn reference_names(&self) -> &IndexSlice<ReferenceId, [AstUtf8]> {
        IndexSlice::new(self.references.as_slices().1)
    }

    /// The declaration with the given id.
    #[inline]
    pub fn declaration(&self, id: DeclarationId) -> Declaration {
        self.declarations[id]
    }

    /// The symbol declared at `node`, or `None` when the node is not a
    /// binding or member declaration site. Source-module and anonymous default
    /// export symbols do not have a node mapping.
    #[inline]
    pub fn symbol_of(&self, node: NodeId) -> Option<SymbolId> {
        self.node_semantic[node].symbol()
    }

    /// The reference recorded at `node`, or `None` when the node is
    /// not a reference site.
    #[inline]
    pub fn reference_of(&self, node: NodeId) -> Option<ReferenceId> {
        self.node_semantic[node].reference()
    }

    /// The scope created by the given node, or `None` if the node is not a
    /// scope-creating site. If a node creates multiple scopes, returns the
    /// last one created (for example, the program's source-type wrapper).
    #[inline]
    pub fn scope_of(&self, node: NodeId) -> Option<ScopeId> {
        self.node_semantic[node].scope()
    }

    /// The scope of the symbol's first declaration. Merged TypeScript symbols
    /// may have additional declarations in other scopes.
    #[inline]
    pub fn scope_of_symbol(&self, id: SymbolId) -> ScopeId {
        self.declaration(*self.symbols.declaration(id)).scope
    }

    #[inline]
    fn is_redeclared(&self, id: SymbolId) -> bool {
        let index = id.index();
        self.redeclared
            .get(index >> 6)
            .is_some_and(|&word| (word & (1u64 << (index & 63))) != 0)
    }

    fn mark_redeclared(&mut self, id: SymbolId) {
        let index = id.index();
        let word = index >> 6;
        if word >= self.redeclared.len() {
            self.redeclared.resize(word + 1, 0);
        }
        self.redeclared[word] |= 1u64 << (index & 63);
    }

    #[cold]
    #[inline(never)]
    fn redeclaration_slice(&self, id: SymbolId) -> &[DeclarationId] {
        self.redeclarations
            .get(&id)
            .map_or(&[][..], |declarations| declarations.as_slice())
    }

    /// Iterates the ids of every declaration of `id`, in source order.
    #[inline]
    pub fn declaration_ids(&self, id: SymbolId) -> DeclarationIdIterator<'_> {
        let additional = if self.is_redeclared(id) {
            self.redeclaration_slice(id)
        } else {
            &[]
        };
        DeclarationIdIterator {
            first: Some(*self.symbols.declaration(id)),
            additional: additional.iter().copied(),
        }
    }

    /// Every declaration of `id`, in source order. Usually a single element.
    #[inline]
    pub fn declarations(
        &self,
        id: SymbolId,
    ) -> impl ExactSizeIterator<Item = Declaration> + DoubleEndedIterator + '_ {
        self.declaration_ids(id).map(|id| self.declaration(id))
    }

    /// Every use retained from Semantic, in source order.
    #[inline]
    pub fn uses(&self, id: SymbolId) -> &[ReferenceId] {
        self.uses.get(id)
    }

    /// A binding owned by this lexical scope. Hoisting declarations are only
    /// recorded at their hoist target; passing-through hoisting occurrences
    /// and TypeScript member views are not retained by this model.
    #[inline]
    pub fn binding(&self, scope: ScopeId, name: &[u8]) -> Option<SymbolId> {
        self.scope_maps[scope].get(name)
    }

    /// Every lexical symbol owned directly by `scope`. A hoisting `var`
    /// appears in its hoist target, not in blocks it passes through.
    pub fn bindings(&self, scope: ScopeId) -> BindingIterator<'_> {
        BindingIterator {
            inner: self.scope_maps[scope].values(),
        }
    }

    fn active_scopes(&self) -> impl Iterator<Item = (ScopeId, Scope)> + '_ {
        self.scopes
            .data_slice()
            .iter_enumerated()
            .filter(|&(id, _)| self.is_scope_active(id))
            .map(|(id, &scope)| (id, scope))
    }

    /// Iterates every `(id, reference)` pair in source order.
    #[inline]
    pub fn iter_references(&self) -> ReferenceIterator<'_> {
        ReferenceIterator {
            references: self.references.as_slice(),
            node_semantic: Some(&self.node_semantic),
            index: 0,
        }
    }

    /// Iterates every `(id, declaration)` pair in source order.
    pub fn iter_declarations(&self) -> DeclarationIterator<'_> {
        DeclarationIterator {
            declarations: &self.declarations,
            index: 0,
        }
    }

    /// Extend node indexes for new allocations without changing existing entries.
    ///
    /// ```javascript
    /// // Before: run() and its reference are already indexed.
    /// run();
    /// // After: the caller allocates a unary wrapper in the same evaluation scope.
    /// void run();
    /// // Grow through the new NodeId and leave scope, symbol and reference slots empty.
    /// // Keep the existing call/reference entries; register new bindings and references separately.
    /// ```
    pub fn grow_to(&mut self, node_count: usize) {
        // Never truncate indexes when an already registered node is reused.
        if node_count > self.node_semantic.len() {
            self.node_semantic.resize(node_count, NodeSemanticId::NONE);
        }
    }

    /// Register a declaration and its scope binding using the caller-supplied name, text and flags.
    ///
    /// ```javascript
    /// // Before: the transform has no temporary binding.
    /// run();
    /// // After: the caller allocates and attaches a temporary declaration.
    /// var _temp;
    /// run();
    /// // Register _temp's node, name handle, arena-lived text and var flags in its hoist scope.
    /// // Reuse the symbol for an existing same-name binding and record the new declaration.
    /// // Grow through this node only; the caller registers other allocations separately.
    /// ```
    pub fn register_binding(
        &mut self,
        scope: ScopeId,
        node: NodeId,
        name: AstUtf8,
        text: &'a str,
        flags: SymbolFlags,
    ) -> SymbolId {
        debug_assert!(self.is_scope_active(scope));
        self.grow_to(node.index() + 1);
        if let Some(symbol) = self.symbol_of(node) {
            return symbol;
        }
        let declaration = self.declarations.next_idx();
        let previous = self.binding(scope, text.as_bytes());
        let existing = previous.filter(|&symbol| {
            !self
                .symbol_flags(symbol)
                .intersects(SymbolFlags::INTERNAL_NAME)
        });
        let symbol = if let Some(symbol) = existing {
            *self.symbols.flags_mut(symbol) |= flags;
            self.redeclarations
                .entry(symbol)
                .or_insert_with(|| ArenaVec::new_in(self.declarations.bump()))
                .push(declaration);
            self.mark_redeclared(symbol);
            symbol
        } else {
            let symbol = self.symbols.next_idx();
            let symbol_name = previous.map_or(name.into(), |symbol| self.symbol_name(symbol));
            self.symbols.push(flags, declaration, symbol_name);
            self.uses.push_symbol();
            self.scope_maps[scope].insert(text.as_bytes(), symbol);
            symbol
        };
        self.declarations.push(Declaration {
            node,
            symbol,
            scope,
            flags,
        });
        debug_assert!(self.node_semantic[node].is_none());
        self.node_semantic[node] = NodeSemanticId::from_symbol(symbol);
        symbol
    }

    /// Register a fresh reference record in the node indexes and its target symbol's use list.
    ///
    /// ```javascript
    /// // Before: _temp's declaration already has a SymbolId.
    /// var _temp;
    /// // After: the caller creates a read of that binding.
    /// var _temp;
    /// _temp;
    /// // Register the read's node, scope, target and flags, then append its ReferenceId to uses.
    /// // An unresolved reference has no target/use entry; registering the same node twice is invalid.
    /// ```
    pub fn register_reference(&mut self, reference: Reference, name: AstUtf8) -> ReferenceId {
        let Reference {
            node,
            scope,
            symbol: target,
            ..
        } = reference;
        debug_assert!(self.is_scope_active(scope));
        self.grow_to(node.index() + 1);
        debug_assert!(
            self.reference_of(node).is_none(),
            "reference already registered"
        );
        let id = self.references.push(reference, name);
        debug_assert!(self.node_semantic[node].is_none());
        self.node_semantic[node] = NodeSemanticId::from_reference(id);
        if let Some(symbol) = target {
            self.uses.get_mut(symbol).push(id);
        }
        id
    }
}

impl ScopeModel<'_> {
    /// Register a fresh scope owner below an active parent with the supplied kind and flags.
    ///
    /// The caller must compute strictness from the parent context and the new scope's own directives.
    ///
    /// ```javascript
    /// // Before: run() executes in the surrounding scope.
    /// run();
    /// // After: the caller adds an arrow, which needs its own Function scope.
    /// (() => run())();
    /// // Register the arrow owner below the surrounding scope with the supplied flags.
    /// // Move existing children into it separately; the owner must not own a scope yet.
    /// ```
    pub fn create_child_scope(
        &mut self,
        parent: ScopeId,
        owner: NodeId,
        kind: ScopeKind,
        flags: ScopeFlags,
    ) -> ScopeId {
        let parent_scope = self.scope(parent);
        debug_assert!(self.is_scope_active(parent));
        debug_assert!(!self.active_scopes().any(|(_, scope)| scope.node == owner));
        debug_assert!(!matches!(kind, ScopeKind::Global | ScopeKind::Module));
        if kind == ScopeKind::FunctionBody {
            debug_assert_eq!(parent_scope.kind, ScopeKind::Function);
            debug_assert!(self.scope_function_body(parent).is_none());
        }
        self.grow_to(owner.index() + 1);
        let id = self.scopes.next_idx();
        let mut flags = flags;
        flags.set(
            ScopeFlags::IN_TS_LOOKUP_VIEW,
            kind.is_ts_lookup_view() || parent_scope.flags.contains(ScopeFlags::IN_TS_LOOKUP_VIEW),
        );
        let hoist_target = if kind.is_hoist_target() {
            id
        } else {
            self.scope_hoist_target(parent)
        };
        self.scopes.push(
            Scope::new(owner, Some(parent), kind, flags),
            hoist_target,
            None,
        );
        self.scope_maps
            .push(ScopeMap::new_in(self.declarations.bump()));
        debug_assert!(
            self.node_semantic[owner].is_none() || self.node_semantic[owner].scope().is_some()
        );
        self.node_semantic[owner] = NodeSemanticId::from_scope(id);
        if kind == ScopeKind::FunctionBody {
            *self.scopes.function_body_mut(parent) = Some(id);
        }
        id
    }

    /// Transfer a scope to a new owner and kind while preserving its contents and identities.
    ///
    /// The caller must maintain strictness inheritance and update affected descendant flags separately.
    /// The current owner must own only this scope; a replacement owner must not own another scope.
    ///
    /// ```javascript
    /// // Before: value and its uses belong to the static-block scope.
    /// class C { static { let value = 1; use(value); } }
    /// // After: reuse that scope for the generated arrow instead of rebuilding bindings.
    /// class C { static #_ = (() => { let value = 1; use(value); })(); }
    /// // Replace the StaticBlock owner with the arrow owner and change kind to Function.
    /// // Keep ScopeId, parent, bindings, references and child scopes; refresh hoist/body links.
    /// // The caller supplies arrow flags, including arguments_barrier = false.
    /// ```
    pub fn convert_scope(
        &mut self,
        scope: ScopeId,
        owner: NodeId,
        kind: ScopeKind,
        flags: ScopeFlags,
    ) {
        let original = self.scope(scope);
        debug_assert!(self.is_scope_active(scope));
        let parent = original.parent.expect("cannot convert a root scope");
        debug_assert!(!matches!(kind, ScopeKind::Global | ScopeKind::Module));
        debug_assert!(kind == ScopeKind::Function || self.scope_function_body(scope).is_none());
        debug_assert!(!self.active_scopes().any(|(id, existing)| {
            id != scope && (existing.node == original.node || existing.node == owner)
        }));
        if kind == ScopeKind::FunctionBody {
            debug_assert_eq!(self.scope(parent).kind, ScopeKind::Function);
            debug_assert!(
                self.scope_function_body(parent)
                    .is_none_or(|body| body == scope)
            );
        }
        self.grow_to(owner.index() + 1);
        if original.node != owner {
            debug_assert_eq!(self.scope_of(original.node), Some(scope));
            self.node_semantic[original.node] = NodeSemanticId::NONE;
        }
        debug_assert!(
            self.node_semantic[owner].is_none() || self.node_semantic[owner].scope().is_some()
        );
        self.node_semantic[owner] = NodeSemanticId::from_scope(scope);
        if original.kind == ScopeKind::FunctionBody && kind != ScopeKind::FunctionBody {
            *self.scopes.function_body_mut(parent) = None;
        } else if kind == ScopeKind::FunctionBody {
            *self.scopes.function_body_mut(parent) = Some(scope);
        }
        let current = self.scopes.data_mut(scope);
        current.node = owner;
        current.kind = kind;
        current.flags = flags;
        let target = if kind.is_hoist_target() {
            scope
        } else {
            self.scope_hoist_target(parent)
        };
        self.update_hoist_target(scope, target);
    }

    /// Split a set of uses between two bindings of the same name, preserving
    /// reference identities, flags and order. The destination must be fresh.
    pub fn split_binding_uses(
        &mut self,
        from: SymbolId,
        to: SymbolId,
        mut select: impl FnMut(ReferenceId) -> bool,
    ) {
        debug_assert_ne!(from, to);
        debug_assert!(self.uses.get(to).is_empty());
        let mut moved = ArenaVec::new_in(self.declarations.bump());
        self.uses.get_mut(from).retain(|&id| {
            if !select(id) {
                return true;
            }
            debug_assert_eq!(self.references[id].symbol, Some(from));
            self.references[id].symbol = Some(to);
            moved.push(id);
            false
        });
        *self.uses.get_mut(to) = moved;
    }

    /// Move a reference between active scopes without changing its identity,
    /// target, flags, or use lists. Scope ownership and declarations are separate.
    pub fn move_reference_to_scope(&mut self, reference: ReferenceId, from: ScopeId, to: ScopeId) {
        debug_assert!(self.is_scope_active(from) && self.is_scope_active(to));
        debug_assert_eq!(self.reference(reference).scope, from);
        self.references[reference].scope = to;
    }

    /// Change an active non-root scope's parent while preserving its owner and internal identities.
    ///
    /// Scope flags stay unchanged; the caller must maintain strictness inheritance in affected scopes.
    ///
    /// ```javascript
    /// // Before: the inner block is a child of f's Function scope.
    /// function f() { { let value = 1; use(value); } }
    /// // After: a generated arrow encloses the same inner block.
    /// function f() { (() => { { let value = 1; use(value); } })(); }
    /// // Reparent the block scope from f to the arrow without changing its contents.
    /// // Reject cycles and refresh descendant hoist targets; functions keep their own targets.
    /// ```
    pub fn reparent_scope(&mut self, scope: ScopeId, parent: ScopeId) {
        let original = self.scope(scope);
        debug_assert!(self.is_scope_active(scope) && self.is_scope_active(parent));
        let previous = original.parent.expect("cannot reparent a root scope");
        if previous == parent {
            return;
        }
        debug_assert!(
            self.scopes.ancestors(Some(parent)).all(|id| id != scope),
            "scope parent must not create a cycle"
        );
        if original.kind == ScopeKind::FunctionBody {
            debug_assert_eq!(self.scope(parent).kind, ScopeKind::Function);
            debug_assert!(self.scope_function_body(parent).is_none());
            *self.scopes.function_body_mut(previous) = None;
            *self.scopes.function_body_mut(parent) = Some(scope);
        }
        self.scopes.data_mut(scope).parent = Some(parent);
        let target = if original.kind.is_hoist_target() {
            scope
        } else {
            self.scope_hoist_target(parent)
        };
        self.update_hoist_target(scope, target);
    }

    /// Apply caller-computed scope flags without changing the scope's structure or identities.
    ///
    /// Only this scope's flags change; the caller must maintain strictness inheritance in affected scopes.
    ///
    /// ```javascript
    /// // Before: f's body is not explicitly strict.
    /// function f() { run(); }
    /// // After: the caller inserts a directive and computes the new strictness flag.
    /// function f() { "use strict"; run(); }
    /// // Apply the flags while keeping owner, parent, kind, bindings and node/reference mappings.
    /// ```
    pub fn set_scope_flags(&mut self, scope: ScopeId, flags: ScopeFlags) {
        debug_assert!(self.is_scope_active(scope));
        self.scopes.data_mut(scope).flags = flags;
    }

    /// Retire an empty non-root scope and clear its detached owner's mapping without recycling its ID.
    ///
    /// ```javascript
    /// // Before: an empty static block still owns a scope.
    /// class C { static {} }
    /// // After: the caller removes the block from the class body.
    /// class C {}
    /// // Require no remaining bindings, declarations, references or child scopes.
    /// // Clear the block owner's mapping and mark its scope inactive; do not delete descendants.
    /// // For a reused block body, convert_scope keeps the scope instead.
    /// ```
    pub fn remove_scope(&mut self, scope: ScopeId) {
        let original = self.scope(scope);
        debug_assert!(self.is_scope_active(scope));
        let parent = original.parent.expect("cannot remove a root scope");
        debug_assert_eq!(self.scope_of(original.node), Some(scope));
        debug_assert!(
            !self
                .active_scopes()
                .any(|(id, existing)| { id != scope && existing.node == original.node })
        );
        debug_assert!(self.scope_maps[scope].is_empty());
        debug_assert!(
            !self
                .declarations
                .iter()
                .any(|declaration| declaration.scope == scope)
        );
        debug_assert!(
            !self
                .iter_references()
                .any(|entry| entry.reference.scope == scope)
        );
        debug_assert!(
            !self
                .active_scopes()
                .any(|(_, existing)| existing.parent == Some(scope))
        );
        debug_assert!(self.scope_function_body(scope).is_none());
        if original.kind == ScopeKind::FunctionBody {
            *self.scopes.function_body_mut(parent) = None;
        }
        let word = scope.index() >> 6;
        if word >= self.removed_scopes.len() {
            self.removed_scopes.resize(word + 1, 0);
        }
        self.removed_scopes[word] |= 1u64 << (scope.index() & 63);
        self.node_semantic[original.node] = NodeSemanticId::NONE;
    }

    /// Refresh inherited hoist targets in a changed scope's branch without changing bindings.
    ///
    /// ```javascript
    /// // Before: the inner block inherits f's var hoist target.
    /// function f() { { use(); } }
    /// // After: the caller moves that block below an arrow Function scope.
    /// function f() { (() => { { use(); } })(); }
    /// // Redirect inherited hoist targets in the moved branch to the arrow.
    /// // Independent function/static-block targets and binding ownership stay unchanged.
    /// ```
    fn update_hoist_target(&mut self, scope: ScopeId, target: ScopeId) {
        let previous = self.scope_hoist_target(scope);
        if previous == target {
            return;
        }
        *self.scopes.hoist_target_mut(scope) = target;
        for index in 0..self.scopes.len() {
            // SAFETY: `index < self.scopes.len()`, which fits in `ScopeId`.
            let id = unsafe { ScopeId::from_usize_unchecked(index) };
            let current = self.scope(id);
            if !self.is_scope_active(id)
                || current.kind.is_hoist_target()
                || self.scope_hoist_target(id) != previous
            {
                continue;
            }
            let mut ancestor = current.parent;
            while let Some(ancestor_id) = ancestor {
                if ancestor_id == scope {
                    *self.scopes.hoist_target_mut(id) = target;
                    break;
                }
                ancestor = self.scope(ancestor_id).parent;
            }
        }
    }
}
