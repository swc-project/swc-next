//! Scope, symbol, reference, and early-error analysis for the flat ECMAScript AST.
//!
//! TypeScript analysis resolves declaration identities, spaces, and visibility.
//! It does not infer expression types or evaluate conditional types. Merged
//! class/interface type parameters share declaration identity while retaining
//! occurrence-local visibility. This does not model TypeScript's shared
//! identities between type parameters and same-named instance members.
//!
//! Semantic analysis based on
//! [yuku-toolchain/yuku](https://github.com/yuku-toolchain/yuku).
//! Modified for SWC Next.

#![deny(clippy::all)]
#![deny(unused)]

use swc_next_allocator::{
    IndexSlice,
    hash_map::HashMap as ArenaHashMap,
    vec::{ArenaIndexVec, ArenaVec},
};
use swc_next_ecma_ast::{
    Ast, AstCtx, AstUtf8, AstWtf8, Diagnostic, MemberExpression, NodeId, ScopeId, SymbolId,
    TsImportEqualsDeclaration,
};

use crate::{
    binder::{
        Range, ReferenceTable, SymbolLinks, SymbolTable, TsContainer, TsSpaceMask,
        lookup::{
            LexicalLookup, NameLookupQuery, TsNameLookup, lookup_name_in_scopes, symbol_visible_in,
        },
    },
    builder::SemanticBuilder,
    scope::ScopeTable,
};

mod binder;
mod builder;
mod ecmascript;
pub mod ffi;
pub mod scope;
mod scope_model;
mod scope_table;
mod syntax_checks;

pub use binder::{Declaration, Reference, ReferenceFlags, ReferenceSpace, SymbolFlags};
pub use scope_model::{ScopeModel, TypeScriptBindings};
pub use swc_next_ecma_ast::ReferenceId;
pub use syntax_checks::SyntaxChecks;

swc_next_allocator::define_nonmax_u32_index_type! {
    /// Identifier for a declaration in a completed [`Semantic`] model.
    pub struct DeclarationId;
}

type Declarations = IndexSlice<DeclarationId, [Declaration]>;
type Scopes = IndexSlice<ScopeId, [scope::Scope]>;

// Internal names survive replacement of their scope's ordinary binding.
type InternalNames<'a> = ArenaHashMap<'a, (ScopeId, AstWtf8), SymbolId>;

use scope_table::{ScopeMap, ScopeMapValues};
type ScopeMaps<'a> = IndexSlice<ScopeId, [ScopeMap<'a>]>;
// Most scopes have no var declarations hoisting through them.
// Keep the var declaration, since its symbol may also contain functions.
type HoistingVariables<'a> = ArenaHashMap<'a, ScopeId, ArenaHashMap<'a, &'a [u8], DeclarationId>>;
type Redeclarations<'a> = ArenaHashMap<'a, SymbolId, ArenaVec<'a, DeclarationId>>;

/// JSX syntax whose implicit factory dependencies can be resolved by a consumer.
/// This records syntax and its lexical environment, not a particular JSX runtime.
#[derive(Debug, Clone, Copy)]
pub struct JsxUsage {
    pub node: NodeId,
    pub scope: ScopeId,
    pub is_fragment: bool,
}

/// The semantic model of a tree, with scopes, symbols, and references
/// cross-indexed. Backed by the tree's arena and valid for the lifetime of the
/// tree.
///
/// The query methods connect declaration nodes, reference nodes,
/// containing scopes, uses, and name lookup without rebuilding
/// indexes outside the arena-backed model.
#[derive(Debug)]
pub struct Semantic<'a> {
    /// Every scope, indexed by [`ScopeId`].
    scopes: ScopeTable<'a>,
    jsx_usages: ArenaVec<'a, JsxUsage>,
    /// Every symbol, in declaration order, indexed by [`SymbolId`].
    symbols: SymbolTable<'a>,
    symbol_links: SymbolLinks<'a>,
    /// Every reference, in source order, indexed by [`ReferenceId`].
    references: ReferenceTable<'a>,
    /// Every declaration in source order, indexed by [`DeclarationId`].
    declarations: ArenaIndexVec<'a, DeclarationId, Declaration>,
    /// Additional declaration ids for redeclared symbols, in source order.
    redeclarations: Redeclarations<'a>,
    /// Compact bitset of symbols that have entries in `redeclarations`.
    /// Empty when `redeclarations` is empty so common lookups do no hashing.
    redeclared: ArenaVec<'a, u64>,

    use_ids: &'a [ReferenceId],
    /// When each use shares its symbol's spelling, only unresolved references
    /// can introduce other names. Aliased inputs use the full name table.
    unresolved_ids: Option<&'a [ReferenceId]>,
    use_ranges: ArenaIndexVec<'a, SymbolId, Range>,
    scope_maps: ArenaIndexVec<'a, ScopeId, ScopeMap<'a>>,
    internal_names: InternalNames<'a>,
    hoisting_variables: HoistingVariables<'a>,

    /// Each node records one binding, reference, or created scope identity.
    node_semantic: ArenaIndexVec<'a, NodeId, NodeSemanticId>,

    /// Exported members of each merged TypeScript namespace symbol.
    ts_namespace_members: ArenaHashMap<'a, SymbolId, ScopeMap<'a>>,
    /// Members of each merged TypeScript enum symbol.
    ts_enum_members: ArenaHashMap<'a, SymbolId, ScopeMap<'a>>,
    /// Selected static reads in strictly increasing reference order.
    ts_static_reads: Vec<(ReferenceId, MemberExpression)>,
    /// Slices into [`Self::ts_containers`] for scopes that expose merged TS containers.
    ts_scope_containers: ArenaHashMap<'a, ScopeId, Range>,
    ts_containers: ArenaVec<'a, TsContainer>,
    /// Narrowed visibility spaces for `import X = A.B` aliases with known targets.
    ts_import_alias_spaces: ArenaHashMap<'a, SymbolId, TsSpaceMask>,
}

/// Compact 4-byte node -> semantic identity mapping.
///
/// Layout: `0` is `None`; otherwise the top 2 bits store the kind tag
/// (`1` = Symbol, `2` = Reference, `3` = Scope) and the low 30 bits store
/// the index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
struct NodeSemanticId(u32);

impl NodeSemanticId {
    const TAG_MASK: u32 = 0b11 << 30;
    const PAYLOAD_MASK: u32 = !Self::TAG_MASK;
    const TAG_SYMBOL: u32 = 1 << 30;
    const TAG_REFERENCE: u32 = 2 << 30;
    const TAG_SCOPE: u32 = 3 << 30;

    const NONE: Self = Self(0);

    #[inline(always)]
    fn from_symbol(id: SymbolId) -> Self {
        let raw = id.index() as u32;
        assert!(raw <= Self::PAYLOAD_MASK, "symbol id exceeds 30 bits");
        Self(Self::TAG_SYMBOL | raw)
    }

    #[inline(always)]
    fn from_reference(id: ReferenceId) -> Self {
        let raw = id.index() as u32;
        assert!(raw <= Self::PAYLOAD_MASK, "reference id exceeds 30 bits");
        Self(Self::TAG_REFERENCE | raw)
    }

    #[inline(always)]
    fn from_scope(id: ScopeId) -> Self {
        let raw = id.index() as u32;
        assert!(raw <= Self::PAYLOAD_MASK, "scope id exceeds 30 bits");
        Self(Self::TAG_SCOPE | raw)
    }

    #[inline(always)]
    fn is_none(self) -> bool {
        self.0 == 0
    }

    #[inline(always)]
    fn symbol(self) -> Option<SymbolId> {
        if (self.0 & Self::TAG_MASK) == Self::TAG_SYMBOL {
            Some(SymbolId::from_usize((self.0 & Self::PAYLOAD_MASK) as usize))
        } else {
            None
        }
    }

    #[inline(always)]
    fn reference(self) -> Option<ReferenceId> {
        if (self.0 & Self::TAG_MASK) == Self::TAG_REFERENCE {
            Some(ReferenceId::from_usize(
                (self.0 & Self::PAYLOAD_MASK) as usize,
            ))
        } else {
            None
        }
    }

    #[inline(always)]
    fn scope(self) -> Option<ScopeId> {
        if (self.0 & Self::TAG_MASK) == Self::TAG_SCOPE {
            Some(ScopeId::from_usize((self.0 & Self::PAYLOAD_MASK) as usize))
        } else {
            None
        }
    }
}

impl<'a> Semantic<'a> {
    /// JSX usage sites and their lexical environments in traversal order.
    /// Intrinsic tags are included; a fragment also requires an element factory.
    pub fn jsx_usages(&self) -> &[JsxUsage] {
        &self.jsx_usages
    }

    /// Consecutive JSX usage sites grouped by their shared lexical scope.
    /// Binding-dependent analyses can resolve implicit runtime names once per group.
    pub fn jsx_usage_groups(&self) -> impl Iterator<Item = (ScopeId, &[JsxUsage])> {
        self.jsx_usages
            .chunk_by(|previous, next| previous.scope == next.scope)
            .map(|usages| (usages[0].scope, usages))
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

    /// The aggregate declaration flags of `id`.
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

    /// Symbols linked by JavaScript binding rules.
    ///
    /// Includes `id` exactly once, along with every transitively linked symbol,
    /// in unspecified order. Ordinary symbols yield only themselves. Catch vars,
    /// split parameter/body vars, and Annex B function bindings can couple names
    /// without sharing a binding identity, scope, or declaration flags.
    /// Their declaration names and references must be renamed together.
    ///
    /// This describes name coupling only. The chosen name must still avoid
    /// capture and preserve dynamic names and external interfaces.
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

    /// References to inspect in addition to [`Self::symbol_names`] when
    /// reserving identifiers, in ID order. Every omitted reference has its
    /// symbol's spelling.
    /// TypeScript aliases can require inspecting the complete reference table.
    pub fn additional_name_references(&self) -> impl Iterator<Item = ReferenceId> + '_ {
        self.references
            .additional_names(self.unresolved_ids, self.use_ids.len())
    }

    /// The declaration with the given id.
    #[inline]
    pub fn declaration(&self, id: DeclarationId) -> Declaration {
        self.declarations[id]
    }

    /// Total number of scopes in the program.
    #[inline]
    pub fn scope_count(&self) -> usize {
        self.scopes.len()
    }

    /// The scope with the given id.
    #[inline]
    pub fn scope(&self, id: ScopeId) -> scope::Scope {
        self.scopes.get(id)
    }

    /// Contiguous slice of hot scope records, indexed by [`ScopeId`].
    #[inline]
    pub fn scopes(&self) -> &IndexSlice<ScopeId, [scope::Scope]> {
        self.scopes.data_slice()
    }

    /// Nearest ancestor (or self) where `var` declarations hoist to.
    #[inline]
    pub fn scope_hoist_target(&self, id: ScopeId) -> ScopeId {
        *self.scopes.hoist_target(id)
    }

    /// Contiguous slice of var-hoist targets, indexed by [`ScopeId`].
    #[inline]
    pub fn scope_hoist_targets(&self) -> &IndexSlice<ScopeId, [ScopeId]> {
        self.scopes.hoist_target_slice()
    }

    /// Separate body environment when `id` is a function with parameter expressions.
    #[inline]
    pub fn scope_function_body(&self, id: ScopeId) -> Option<ScopeId> {
        *self.scopes.function_body(id)
    }

    /// Contiguous slice of separate function-body scopes, indexed by [`ScopeId`].
    #[inline]
    pub fn scope_function_bodies(&self) -> &IndexSlice<ScopeId, [Option<ScopeId>]> {
        self.scopes.function_body_slice()
    }

    /// The symbol declared at `node`, or `None` when the node is not a
    /// binding or member declaration site. Source-module and anonymous default
    /// export symbols are queried through the TypeScript export APIs.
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

    /// The binding scope of a symbol in JavaScript semantic analysis only.
    /// Returns the scope of the symbol's first declaration.
    ///
    /// TypeScript symbols can merge declarations across multiple scopes;
    /// use the relevant [`Declaration::scope`] for TypeScript analysis.
    #[inline]
    pub fn scope_of_symbol(&self, id: SymbolId) -> ScopeId {
        let declaration = *self.symbols.declaration(id);
        self.declaration(declaration).scope
    }

    /// The initializer's root reference in an internal `import A = N.Member`.
    /// External `require` targets return `None`.
    /// `ast` must be the tree analyzed to produce this model.
    pub fn import_equals_reference(
        &self,
        ast: &Ast<'_>,
        declaration: TsImportEqualsDeclaration,
    ) -> Option<ReferenceId> {
        let node = ecmascript::import_equals_reference_node(ast, declaration)?;
        self.reference_of(node)
    }

    /// The terminal target reference in an internal `import A = N.Member`
    /// (the rightmost identifier `Member`, or `N` for unqualified `import A = N`).
    /// External `require` targets return `None`.
    /// `ast` must be the tree analyzed to produce this model.
    pub fn import_equals_target_reference(
        &self,
        ast: &Ast<'_>,
        declaration: TsImportEqualsDeclaration,
    ) -> Option<ReferenceId> {
        let node = ecmascript::import_equals_target_node(ast, declaration)?;
        self.reference_of(node)
    }

    #[inline]
    fn is_redeclared(&self, id: SymbolId) -> bool {
        let index = id.index();
        self.redeclared
            .get(index >> 6)
            .is_some_and(|&word| (word & (1u64 << (index & 63))) != 0)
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
    /// Symbols whose declarations merge (`var` redeclarations, TS overloads,
    /// `class` + `interface`) have one entry per declaration.
    ///
    /// ## Example
    /// ```ts
    /// var a = 1; var a = 2;
    /// //  ^ declarations[0]
    /// //             ^ declarations[1], same symbol
    /// ```
    ///
    /// A conflicting redeclaration is recorded here too, aliased onto
    /// the existing symbol so tooling on broken code still maps the node.
    #[inline]
    pub fn declarations(
        &self,
        id: SymbolId,
    ) -> impl ExactSizeIterator<Item = Declaration> + DoubleEndedIterator + '_ {
        self.declaration_ids(id)
            .map(|declaration_id| self.declaration(declaration_id))
    }

    /// Every use site of `id` in source order. Declaration sites are not uses;
    /// those are returned by [`Semantic::declarations`].
    #[inline]
    pub fn uses(&self, id: SymbolId) -> &[ReferenceId] {
        let range = self.use_ranges[id];
        let start = range.start as usize;
        &self.use_ids[start..start + range.len as usize]
    }

    /// Value binding targeted by a reference, if its resolved symbol is visible
    /// in value space (or `typeof` space for `typeof` queries).
    pub fn reference_value_target(&self, id: ReferenceId) -> Option<SymbolId> {
        let reference = self.reference(id);
        let symbol = reference.symbol?;
        let space = reference.flags.space.value_target_space();
        symbol_visible_in(&self.symbols, &self.ts_import_alias_spaces, symbol, space)
            .then_some(symbol)
    }

    /// Members declared by any declaration merged into a TypeScript namespace.
    pub fn ts_namespace_members(&self, owner: SymbolId) -> impl Iterator<Item = SymbolId> + '_ {
        self.ts_namespace_members
            .get(&owner)
            .into_iter()
            .flat_map(|members| members.values())
    }

    /// Finds a member declared by any declaration merged into a TypeScript namespace.
    pub fn ts_namespace_member(&self, owner: SymbolId, name: &[u8]) -> Option<SymbolId> {
        self.ts_namespace_members
            .get(&owner)
            .and_then(|members| members.get(name))
    }

    /// Value binding exposed by a namespace or enum's public member name.
    pub fn ts_namespace_value_target(&self, owner: SymbolId, name: &[u8]) -> Option<SymbolId> {
        if let Some(symbol) = self.ts_namespace_member(owner, name)
            && symbol_visible_in(
                &self.symbols,
                &self.ts_import_alias_spaces,
                symbol,
                ReferenceSpace::Value,
            )
        {
            return Some(symbol);
        }
        self.ts_enum_member(owner, name)
    }

    /// Returns a cached static property read of a const enum, as in `E.A`,
    /// where `id` is the reference to `E`.
    ///
    /// The binder only retains a subset of reads. On a miss, including for
    /// forward references, callers must inspect the syntax.
    pub fn ts_const_enum_read(&self, id: ReferenceId) -> Option<MemberExpression> {
        let index = self
            .ts_static_reads
            .binary_search_by_key(&id, |&(id, _)| id)
            .ok()?;
        Some(self.ts_static_reads[index].1)
    }

    /// Iterate the member symbols of all TypeScript enums in unspecified order.
    /// Use [`Self::declarations`] to inspect their merged declarations.
    pub fn ts_enum_member_symbols(&self) -> impl Iterator<Item = SymbolId> + '_ {
        self.ts_enum_members
            .values()
            .flat_map(|members| members.values())
    }

    /// Members declared by any declaration merged into a TypeScript enum.
    pub fn ts_enum_members(&self, owner: SymbolId) -> impl Iterator<Item = SymbolId> + '_ {
        self.ts_enum_members
            .get(&owner)
            .into_iter()
            .flat_map(|members| members.values())
    }

    /// Finds a member declared by any declaration merged into a TypeScript enum.
    pub fn ts_enum_member(&self, owner: SymbolId, name: &[u8]) -> Option<SymbolId> {
        self.ts_enum_members
            .get(&owner)
            .and_then(|members| members.get(name))
    }

    /// The lexical binding of `name` at `scope` alone, including a hoisting
    /// `var` passing through on its way to its hoist target. This does not walk
    /// the scope chain; see [`Semantic::lookup`]. TypeScript container members
    /// are owned by their merged container and are therefore queried through
    /// [`Semantic::lookup`] or the container APIs instead.
    ///
    /// ## Example
    /// ```ts
    /// function f() { { var a; } }
    /// //             ^ binding here finds the occurrence owned by
    /// //               the function scope
    /// ```
    pub fn binding(&self, scope_id: ScopeId, name: &[u8]) -> Option<SymbolId> {
        self.scope_maps[scope_id].get(name).or_else(|| {
            if self.hoisting_variables.is_empty() {
                return None;
            }
            self.hoisting_variables
                .get(&scope_id)
                .and_then(|bindings| bindings.get(name).copied())
                .map(|declaration| self.declarations[declaration].symbol)
        })
    }

    /// Every lexical symbol owned directly by `scope`. A hoisting `var`
    /// appears in its hoist target, not in blocks it passes through. Merged
    /// TypeScript container members are returned by the container APIs rather
    /// than projected into every declaration body.
    pub fn bindings(&self, scope_id: ScopeId) -> BindingIterator<'_> {
        BindingIterator {
            inner: self.scope_maps[scope_id].values(),
        }
    }

    /// The `var` declarations that hoist through `scope` to an outer scope,
    /// one for each name: the first such declaration in `scope`.
    ///
    /// ## Example
    /// ```ts
    /// function f() { { var a; } }
    /// //               ^ the block yields the declaration of `a`
    /// ```
    pub fn hoisting_declarations(
        &self,
        scope_id: ScopeId,
    ) -> impl Iterator<Item = DeclarationId> + '_ {
        self.hoisting_variables
            .get(&scope_id)
            .into_iter()
            .flat_map(|declarations| declarations.values().copied())
    }

    /// The nearest name-resolution candidate for `name` visible in `space`
    /// from `scope`. At each lexical layer, body-local binding candidates are
    /// considered before TypeScript container member views. A candidate
    /// outside the requested space does not shadow.
    /// [`ReferenceSpace::Any`] matches by name alone. This does not query
    /// runtime object properties when the path crosses [`scope::ScopeKind::With`].
    ///
    /// Unresolved internal TypeScript aliases remain conservative candidates.
    /// A result is not proof of their target's type or of a computed member's
    /// existence. Unknown property names permit value candidates only; they do
    /// not create type or namespace contributions. Consumers must not interpret
    /// missing member facts as absence.
    /// This query does not distinguish definite bindings from possible candidates.
    ///
    /// ## Example
    /// ```ts
    /// type T = string;
    /// function f() {
    ///   const T = 1;
    ///   // type space finds the outer alias, value space the local const
    /// }
    /// ```
    pub fn lookup(
        &self,
        scope_id: ScopeId,
        name: &[u8],
        space: ReferenceSpace,
    ) -> Option<SymbolId> {
        let query = NameLookupQuery {
            scope: scope_id,
            name,
            space,
        };
        let lexical = LexicalLookup {
            scopes: self.scopes.data_slice(),
            function_bodies: self.scopes.function_body_slice(),
            symbols: &self.symbols,
            internal_names: &self.internal_names,
            scope_maps: &self.scope_maps,
        };
        let ts = TsNameLookup {
            namespace_members: &self.ts_namespace_members,
            enum_members: &self.ts_enum_members,
            scope_containers: &self.ts_scope_containers,
            containers: &self.ts_containers,
            import_alias_spaces: &self.ts_import_alias_spaces,
        };
        lookup_name_in_scopes(lexical, &ts, query)
    }

    /// Iterates every `(id, reference)` pair in source order.
    #[inline]
    pub fn iter_references(&self) -> ReferenceIterator<'_> {
        ReferenceIterator {
            references: self.references.as_slice(),
            node_semantic: None,
            index: 0,
        }
    }

    /// Iterates every `(id, declaration)` pair in source order.
    #[inline]
    pub fn iter_declarations(&self) -> DeclarationIterator<'_> {
        DeclarationIterator {
            declarations: &self.declarations,
            index: 0,
        }
    }
}

/// A `(id, reference)` pair yielded by [`Semantic::iter_references`].
pub struct ReferenceEntry {
    pub id: ReferenceId,
    pub reference: Reference,
}

/// A `(id, declaration)` pair yielded by [`Semantic::iter_declarations`].
pub struct DeclarationEntry {
    pub id: DeclarationId,
    pub declaration: Declaration,
}

/// Declaration ids for one symbol, in source order.
#[derive(Clone)]
pub struct DeclarationIdIterator<'a> {
    first: Option<DeclarationId>,
    additional: std::iter::Copied<std::slice::Iter<'a, DeclarationId>>,
}

impl Iterator for DeclarationIdIterator<'_> {
    type Item = DeclarationId;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.first.take().or_else(|| self.additional.next())
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl DoubleEndedIterator for DeclarationIdIterator<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.additional.next_back().or_else(|| self.first.take())
    }
}

impl ExactSizeIterator for DeclarationIdIterator<'_> {
    #[inline]
    fn len(&self) -> usize {
        usize::from(self.first.is_some()) + self.additional.len()
    }
}

impl std::iter::FusedIterator for DeclarationIdIterator<'_> {}

pub struct BindingIterator<'a> {
    inner: ScopeMapValues<'a>,
}

impl Iterator for BindingIterator<'_> {
    type Item = SymbolId;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next()
    }
}

pub struct ReferenceIterator<'a> {
    references: &'a [Reference],
    node_semantic: Option<&'a IndexSlice<NodeId, [NodeSemanticId]>>,
    index: u32,
}

pub struct DeclarationIterator<'a> {
    declarations: &'a Declarations,
    index: u32,
}

impl Iterator for ReferenceIterator<'_> {
    type Item = ReferenceEntry;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let Some(node_semantic) = self.node_semantic else {
            let index = self.index as usize;
            let reference = *self.references.get(index)?;
            self.index += 1;
            return Some(ReferenceEntry {
                id: ReferenceId::from_usize(index),
                reference,
            });
        };
        loop {
            let index = self.index as usize;
            let reference = *self.references.get(index)?;
            self.index += 1;
            if node_semantic[reference.node].reference().is_some() {
                return Some(ReferenceEntry {
                    id: ReferenceId::from_usize(index),
                    reference,
                });
            }
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.references.len().saturating_sub(self.index as usize);
        if self.node_semantic.is_none() {
            (remaining, Some(remaining))
        } else {
            (0, Some(remaining))
        }
    }
}

impl std::iter::FusedIterator for ReferenceIterator<'_> {}

impl Iterator for DeclarationIterator<'_> {
    type Item = DeclarationEntry;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let index = self.index as usize;
        let declaration = *self.declarations.raw.get(index)?;
        self.index += 1;
        Some(DeclarationEntry {
            id: DeclarationId::from_usize(index),
            declaration,
        })
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl ExactSizeIterator for DeclarationIterator<'_> {
    #[inline]
    fn len(&self) -> usize {
        self.declarations
            .raw
            .len()
            .saturating_sub(self.index as usize)
    }
}

impl std::iter::FusedIterator for DeclarationIterator<'_> {}

mod sealed {
    use swc_next_ecma_ast::AstCtx;

    pub trait Sealed {}

    impl Sealed for AstCtx<'_> {}
    impl Sealed for &AstCtx<'_> {}
    impl Sealed for &mut AstCtx<'_> {}
}

/// An owned context or a shared or exclusive borrow accepted by [`crate::analyze`].
///
/// Implementations are restricted to `AstCtx`, `&AstCtx`, and `&mut AstCtx`, so analysis
/// retains exactly the context and access permission supplied by its caller.
pub trait AstBorrow<'a>: sealed::Sealed {
    /// Returns the borrowed context without permitting mutation.
    fn as_ast_ctx(&self) -> &AstCtx<'a>;
}

impl<'a> AstBorrow<'a> for AstCtx<'a> {
    fn as_ast_ctx(&self) -> &AstCtx<'a> {
        self
    }
}

impl<'a> AstBorrow<'a> for &AstCtx<'a> {
    fn as_ast_ctx(&self) -> &AstCtx<'a> {
        self
    }
}

impl<'a> AstBorrow<'a> for &mut AstCtx<'a> {
    fn as_ast_ctx(&self) -> &AstCtx<'a> {
        self
    }
}

/// An owned or borrowed AST together with its current semantic model.
///
/// Only [`analyze`] can create this binding. Owned contexts and both forms of
/// borrow permit queries while keeping the AST unchanged. Only a binding with
/// an exclusive borrow can currently be consumed by an in-place transform.
pub struct SemanticAst<'a, A: AstBorrow<'a>> {
    ast: A,
    semantic: Semantic<'a>,
}

impl<'a, A: AstBorrow<'a>> SemanticAst<'a, A> {
    /// Returns the analyzed AST without permitting mutation.
    pub fn ctx(&self) -> &AstCtx<'a> {
        self.ast.as_ast_ctx()
    }

    /// Returns the current semantic model for queries.
    pub fn semantic(&self) -> &Semantic<'a> {
        &self.semantic
    }

    /// Consumes the binding and returns its original context or borrow and semantic model.
    ///
    /// Subsequent AST mutations may invalidate the detached model. A new
    /// binding must be obtained by analyzing the context again.
    pub fn into_parts(self) -> (A, Semantic<'a>) {
        (self.ast, self.semantic)
    }
}

/// Semantic analysis output and any requested scope-dependent early errors.
pub struct SemanticReturn<'a, A: AstBorrow<'a>> {
    pub semantic: SemanticAst<'a, A>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Default, Clone, Copy, Eq, Hash, PartialEq)]
pub struct AnalyzeOptions {
    /// Which scope-dependent syntax errors to check and report.
    ///
    /// Disabled by default. Use [`SyntaxChecks::all`] to enable every check.
    pub check_syntax: SyntaxChecks,
}

/// Analyzes a tree and binds its current [`Semantic`] model to the supplied context or borrow.
///
/// Pass `AstCtx` to transfer ownership, `&AstCtx` for queries, or `&mut AstCtx` to
/// reserve exclusive access for a subsequent in-place transform. Analysis itself
/// only reads the AST.
/// Reborrow an existing mutable reference with `&mut *ast` if it will be used
/// again after consuming the analysis binding.
///
/// The checks selected by [`AnalyzeOptions::check_syntax`] report scope-dependent early
/// errors separately from parser diagnostics. Diagnostics do not borrow the tree.
pub fn analyze<'a, A: AstBorrow<'a>>(ast: A, options: AnalyzeOptions) -> SemanticReturn<'a, A> {
    // SAFETY: Analysis only reads handles obtained from this AST.
    let tree = unsafe { ast.as_ast_ctx().ast() };
    let (semantic, diagnostics) = analyze_impl(tree, options);
    SemanticReturn {
        semantic: SemanticAst { ast, semantic },
        diagnostics,
    }
}

// Keep AST traversal non-generic over the context's ownership or borrow form.
fn analyze_impl<'a>(tree: &Ast<'a>, options: AnalyzeOptions) -> (Semantic<'a>, Vec<Diagnostic>) {
    let mut builder = SemanticBuilder::new(tree, options.check_syntax);
    builder.visit_program();
    builder.build()
}

/// Checks scope-dependent syntax errors without building a [`Semantic`] model.
///
/// Returns the same diagnostics as [`analyze`] with
/// [`AnalyzeOptions::check_syntax`] set to `checks`. Use [`SyntaxChecks::all`]
/// to include every check, including TypeScript aliases.
/// Reference resolution and the model's use indexes are not needed for these
/// checks and are skipped. Diagnostics do not borrow the tree.
pub fn check_syntax(ast: &AstCtx<'_>, checks: SyntaxChecks) -> Vec<Diagnostic> {
    if checks.is_empty() {
        return Vec::new();
    }
    // SAFETY: Syntax checking only reads handles obtained from this AST.
    let ast = unsafe { ast.ast() };
    let mut builder = SemanticBuilder::new(ast, checks);
    builder.visit_program();
    builder.into_diagnostics()
}
