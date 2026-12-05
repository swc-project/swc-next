//! Symbol and scope identities for the Next AST transforms.

use std::hash::BuildHasher;

use hashbrown::{HashTable, hash_table::Entry};
use rustc_hash::FxBuildHasher;
use swc_next_allocator::{Idx, IndexVec};
use swc_next_ecma_ast::*;

use super::super::hygiene;
use super::resolver;

/// Packed 4-byte node context:
/// - `0`: none
/// - `1..=0x7fff_ffff`: `Symbol(SymbolId::from_usize((raw - 1) as usize))`
/// - `0x8000_0000..=0xffff_ffff`: `Scope(ScopeId::from_usize((raw & 0x7fff_ffff) as usize))`
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(transparent)]
pub(super) struct NodeContext(u32);

const _: () = assert!(size_of::<NodeContext>() == 4);

impl NodeContext {
    pub(super) const NONE: Self = Self(0);
    const SCOPE_TAG: u32 = 1 << 31;

    #[inline]
    pub(super) fn symbol(symbol: SymbolId) -> Self {
        let idx = symbol.index();
        debug_assert!(idx < (Self::SCOPE_TAG - 1) as usize);
        Self(idx as u32 + 1)
    }

    #[inline]
    pub(super) fn scope(scope: ScopeId) -> Self {
        let idx = scope.index();
        debug_assert!(idx < Self::SCOPE_TAG as usize);
        Self(Self::SCOPE_TAG | idx as u32)
    }

    #[inline]
    pub(super) fn is_none(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub(super) fn as_symbol(self) -> Option<SymbolId> {
        if self.0 != 0 && (self.0 & Self::SCOPE_TAG) == 0 {
            Some(SymbolId::from_usize((self.0 - 1) as usize))
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn as_scope(self) -> Option<ScopeId> {
        if (self.0 & Self::SCOPE_TAG) != 0 {
            Some(ScopeId::from_usize((self.0 & !Self::SCOPE_TAG) as usize))
        } else {
            None
        }
    }
}

#[derive(Clone, Copy)]
struct Symbol {
    name: AstUtf8,
    scope: ScopeId,
}

/// Preserve SWC's identity for equal spellings in the same syntax context.
/// Use AST string handles for storage and compare their contents for lookup.
#[derive(Default)]
pub(super) struct Symbols {
    entries: IndexVec<SymbolId, Symbol>,
    by_name: HashTable<SymbolId>,
}

impl Symbols {
    pub(super) fn with_capacity(capacity: usize) -> Self {
        Self {
            entries: IndexVec::with_capacity(capacity),
            by_name: HashTable::with_capacity(capacity),
        }
    }

    fn hash(scope: ScopeId, name: &str) -> u64 {
        FxBuildHasher.hash_one((scope, name))
    }

    fn find(&self, ast: &Ast<'_>, scope: ScopeId, name: &str) -> Option<SymbolId> {
        self.by_name
            .find(Self::hash(scope, name), |&id| {
                let symbol = self.entries[id];
                symbol.scope == scope && ast.get_utf8(symbol.name) == name
            })
            .copied()
    }

    pub(super) fn intern(&mut self, ast: &Ast<'_>, scope: ScopeId, name: AstUtf8) -> SymbolId {
        let name_text = ast.get_utf8(name);
        let hash = Self::hash(scope, name_text);
        match self.by_name.entry(
            hash,
            |&id| {
                let symbol = self.entries[id];
                symbol.scope == scope && ast.get_utf8(symbol.name) == name_text
            },
            |&id| {
                let symbol = self.entries[id];
                Self::hash(symbol.scope, ast.get_utf8(symbol.name))
            },
        ) {
            Entry::Occupied(entry) => *entry.get(),
            Entry::Vacant(entry) => {
                let id = self.entries.push(Symbol { name, scope });
                entry.insert(id);
                id
            }
        }
    }
}

bitflags::bitflags! {
    /// Bitflags recording ES2016+ syntax features present in the AST, collected
    /// during name resolution so `env::transform` can skip passes whose target
    /// syntax does not occur in the file.
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub(crate) struct AstFeatures: u16 {
        const CLASS              = 1 << 0;
        const STATIC_BLOCK       = 1 << 1;
        const PRIVATE_IN         = 1 << 2;
        const LOGICAL_ASSIGNMENT = 1 << 3;
        const OPTIONAL_CHAIN     = 1 << 4;
        const EXPORT_NS_FROM     = 1 << 5;
        const NULLISH_COALESCING = 1 << 6;
        const OPTIONAL_CATCH     = 1 << 7;
        const OBJECT_REST_SPREAD = 1 << 8;
        const ASYNC_FUNCTION     = 1 << 9;
        const EXPONENTIATION     = 1 << 10;
        const REGEXP             = 1 << 11;
    }
}

impl AstFeatures {
    #[inline]
    pub(crate) fn class(self) -> bool {
        self.contains(Self::CLASS)
    }
    #[inline]
    pub(crate) fn static_block(self) -> bool {
        self.contains(Self::STATIC_BLOCK)
    }
    #[inline]
    pub(crate) fn private_in(self) -> bool {
        self.contains(Self::PRIVATE_IN)
    }
    #[inline]
    pub(crate) fn logical_assignment(self) -> bool {
        self.contains(Self::LOGICAL_ASSIGNMENT)
    }
    #[inline]
    pub(crate) fn optional_chain(self) -> bool {
        self.contains(Self::OPTIONAL_CHAIN)
    }
    #[inline]
    pub(crate) fn export_ns_from(self) -> bool {
        self.contains(Self::EXPORT_NS_FROM)
    }
    #[inline]
    pub(crate) fn nullish_coalescing(self) -> bool {
        self.contains(Self::NULLISH_COALESCING)
    }
    #[inline]
    pub(crate) fn optional_catch(self) -> bool {
        self.contains(Self::OPTIONAL_CATCH)
    }
    #[inline]
    pub(crate) fn object_rest_spread(self) -> bool {
        self.contains(Self::OBJECT_REST_SPREAD)
    }
    #[inline]
    pub(crate) fn async_function(self) -> bool {
        self.contains(Self::ASYNC_FUNCTION)
    }
    #[inline]
    pub(crate) fn exponentiation(self) -> bool {
        self.contains(Self::EXPONENTIATION)
    }
    #[inline]
    pub(crate) fn regexp(self) -> bool {
        self.contains(Self::REGEXP)
    }
}

/// Tracks the legacy resolver's identities as transforms move, copy and add nodes.
pub(crate) struct Resolver {
    nodes: IndexVec<NodeId, NodeContext>,
    symbols: Symbols,
    features: AstFeatures,
    top_level: ScopeId,
    unresolved: ScopeId,
    next_scope: usize,
}

impl Resolver {
    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/resolver/mod.rs#L136>.
    pub(crate) fn new(ast: &Ast<'_>) -> Self {
        let resolved = resolver(ast);
        Self {
            top_level: resolved.top_level_scope_id,
            unresolved: resolved.unresolved_scope_id,
            next_scope: resolved.next_scope,
            nodes: resolved.nodes,
            symbols: resolved.symbols,
            features: resolved.features,
        }
    }

    #[inline]
    pub(crate) fn features(&self) -> AstFeatures {
        self.features
    }

    #[inline]
    pub(crate) fn record_feature(&mut self, feature: AstFeatures) {
        self.features.insert(feature);
    }

    #[inline]
    pub(crate) fn mark_all_features(&mut self) {
        self.features = AstFeatures::all();
    }

    fn context(&self, node: NodeId) -> NodeContext {
        self.nodes.get(node).copied().unwrap_or_default()
    }

    fn set_context(&mut self, node: NodeId, context: NodeContext) {
        if node.index() >= self.nodes.len() {
            self.nodes.resize(node.index() + 1, NodeContext::NONE);
        }
        self.nodes[node] = context;
    }

    pub(crate) fn copy_context(&mut self, from: NodeId, to: NodeId) {
        self.set_context(to, self.context(from));
    }

    pub(crate) fn symbol(&self, node: NodeId) -> Option<SymbolId> {
        self.context(node).as_symbol()
    }

    pub(crate) fn symbol_of(&self, node: NodeId) -> SymbolId {
        self.symbol(node).expect("identifier has a symbol")
    }

    pub(crate) fn same_symbol(&self, node: NodeId, other: NodeId) -> bool {
        self.symbol(node)
            .is_some_and(|symbol| self.symbol(other) == Some(symbol))
    }

    pub(crate) fn scope_of(&self, node: NodeId) -> Option<ScopeId> {
        let ctx = self.context(node);
        if let Some(scope) = ctx.as_scope() {
            Some(scope)
        } else {
            ctx.as_symbol().map(|symbol| self.scope_of_symbol(symbol))
        }
    }

    pub(crate) fn is_unresolved(&self, node: NodeId) -> bool {
        self.scope_of(node).unwrap_or(self.unresolved) == self.unresolved
    }

    pub(crate) fn scope_of_symbol(&self, symbol: SymbolId) -> ScopeId {
        self.symbols.entries[symbol].scope
    }

    pub(crate) fn symbol_count(&self) -> usize {
        self.symbols.entries.len()
    }

    pub(crate) fn symbol_name(&self, symbol: SymbolId) -> AstUtf8 {
        self.symbols.entries[symbol].name
    }

    pub(crate) fn set_symbol(&mut self, node: NodeId, symbol: SymbolId) {
        self.set_context(node, NodeContext::symbol(symbol));
    }

    pub(crate) fn lookup(&self, ast: &Ast<'_>, scope: ScopeId, name: &str) -> Option<SymbolId> {
        self.symbols.find(ast, scope, name)
    }

    pub(crate) fn scoped_symbol(
        &mut self,
        ast: &mut Ast<'_>,
        scope: ScopeId,
        name: &str,
    ) -> SymbolId {
        if let Some(symbol) = self.lookup(ast, scope, name) {
            return symbol;
        }
        let name = ast.add_utf8(name);
        self.symbols.intern(ast, scope, name)
    }

    pub(crate) fn binding(&mut self, ast: &mut Ast<'_>, symbol: SymbolId) -> BindingIdentifier {
        let binding = ast.binding_identifier(DUMMY_SP, self.symbol_name(symbol));
        self.set_symbol(binding.node_id(), symbol);
        binding
    }

    pub(crate) fn top_level(&self) -> ScopeId {
        self.top_level
    }

    pub(crate) fn fresh_scope(&mut self) -> ScopeId {
        let scope = ScopeId::from_usize(self.next_scope);
        self.next_scope += 1;
        scope
    }

    /// SWC `private_ident!`: each generated binding receives a fresh context.
    pub(crate) fn private_binding(&mut self, ast: &mut Ast<'_>, name: &str) -> BindingIdentifier {
        let scope = self.fresh_scope();
        let symbol = self.scoped_symbol(ast, scope, name);
        self.binding(ast, symbol)
    }

    pub(crate) fn symbol_reference(&mut self, ast: &mut Ast<'_>, symbol: SymbolId) -> Expr {
        let reference = ast.identifier_reference(DUMMY_SP, self.symbol_name(symbol));
        self.set_symbol(reference.node_id(), symbol);
        Expr::IdentifierReference(reference)
    }

    pub(crate) fn reference(&mut self, ast: &mut Ast<'_>, binding: BindingIdentifier) -> Expr {
        self.symbol_reference(ast, self.symbol_of(binding.node_id()))
    }

    /// Copy the resolver identity of the original JSX component root.
    pub(crate) fn source_reference(
        &mut self,
        ast: &mut Ast<'_>,
        identifier: JsxIdentifier,
    ) -> Expr {
        let reference = ast.identifier_reference(identifier.span(ast), identifier.name(ast));
        self.copy_context(identifier.node_id(), reference.node_id());
        Expr::IdentifierReference(reference)
    }

    /// SWC marks pragma roots with the top-level mark and `require` with the
    /// unresolved mark.
    pub(crate) fn marked_reference(
        &mut self,
        ast: &mut Ast<'_>,
        name: &str,
        unresolved: bool,
    ) -> Expr {
        let scope = if unresolved {
            self.unresolved
        } else {
            self.top_level
        };
        let symbol = self.scoped_symbol(ast, scope, name);
        self.symbol_reference(ast, symbol)
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/hygiene/mod.rs#L68>.
    pub(crate) fn hygiene(&mut self, ast: &mut Ast<'_>) {
        hygiene::hygiene(ast, self);
    }
}
