//! Scope, symbol, reference, and early-error analysis for the flat ECMAScript AST.
//!
//! TypeScript analysis resolves declaration identities, spaces, and visibility.
//! It does not infer expression types or evaluate conditional types. Member
//! lookup uses declarations and direct property-name syntax. Unresolved computed
//! names preserve possible property value contributions without opening type or
//! namespace lookup, inferring member names, or proving declaration conflicts.
//! References expose this uncertainty and retain every possible binding in the
//! use index. Parentheses are transparent when collecting property-name facts,
//! including where TypeScript's own member binding distinguishes their syntax.
//! Merged class/interface type parameters share declaration identity while
//! retaining occurrence-local visibility. This does not model TypeScript's
//! shared identities between type parameters and same-named instance members.
//!
//! Semantic analysis based on
//! [yuku-toolchain/yuku](https://github.com/yuku-toolchain/yuku).
//! Modified for SWC Next.

#![deny(clippy::all)]
#![deny(unused)]

use swc_next_allocator::{
    Idx, IndexSlice,
    boxed::Box as ArenaBox,
    hash_map::{HashMap as ArenaHashMap, Values},
    vec::{ArenaIndexVec, ArenaVec},
};
use swc_next_ecma_ast::{Ast, AstCtx, AstUtf8, AstWtf8, Diagnostic, NodeId, ScopeId, SymbolId};

use crate::{
    binder::{Range, ReferenceHot, ReferenceTable, SymbolLinks, TsMemberIndex},
    builder::SemanticBuilder,
    scope::ScopeTree,
};

mod binder;
mod builder;
mod ecmascript;
pub mod scope;
mod scope_model;
mod syntax_checks;

pub use binder::{
    Declaration, NameResolution, Reference, ReferenceFlags, ReferenceSpace, Symbol, SymbolFlags,
};
pub use scope_model::ScopeModel;
pub use swc_next_ecma_ast::ReferenceId;
pub use syntax_checks::SyntaxChecks;

swc_next_allocator::define_nonmax_u32_index_type! {
    /// Identifier for a declaration in a completed [`Semantic`] model.
    pub struct DeclarationId;
}

type Symbols = IndexSlice<SymbolId, [Symbol]>;
type Declarations = IndexSlice<DeclarationId, [Declaration]>;
type Scopes = IndexSlice<ScopeId, [scope::Scope]>;

// Internal names survive replacement of their scope's ordinary binding.
type InternalNames<'a> = ArenaHashMap<'a, (ScopeId, AstWtf8), SymbolId>;

type ScopeMap<'a> = ArenaHashMap<'a, &'a [u8], SymbolId>;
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

/// The semantic model of a tree, with scopes, symbols, references, and their
/// lookup certainty cross-indexed. Opaque TypeScript facts may leave multiple
/// possible reference targets. Backed by the
/// tree's arena and valid for the lifetime of the tree.
///
/// The query methods connect declaration nodes, reference nodes,
/// containing scopes, uses, and name lookup without rebuilding
/// indexes outside the arena-backed model.
#[derive(Debug)]
pub struct Semantic<'a> {
    /// Every scope, indexed by [`ScopeId`].
    scopes: ScopeTree<'a>,
    jsx_usages: ArenaVec<'a, JsxUsage>,
    /// Every symbol, in declaration order, indexed by [`SymbolId`].
    symbols: ArenaIndexVec<'a, SymbolId, Symbol>,
    symbol_links: SymbolLinks<'a>,
    /// Every reference, in source order, indexed by [`ReferenceId`].
    references: ReferenceTable<'a>,
    reference_candidates: binder::ReferenceCandidates<'a>,
    /// Every declaration in source order, indexed by [`DeclarationId`].
    declarations: ArenaIndexVec<'a, DeclarationId, Declaration>,
    /// Additional declaration ids for redeclared symbols, in source order.
    redeclarations: Redeclarations<'a>,
    /// Compact bitset of symbols that have entries in `redeclarations`.
    /// Empty when `redeclarations` is empty so common lookups do no hashing.
    redeclared: ArenaVec<'a, u64>,

    use_ids: ArenaVec<'a, ReferenceId>,
    use_ranges: ArenaIndexVec<'a, SymbolId, Range>,
    scope_maps: ArenaIndexVec<'a, ScopeId, ScopeMap<'a>>,
    internal_names: InternalNames<'a>,
    hoisting_variables: HoistingVariables<'a>,

    /// Each node records one binding, reference, or created scope identity.
    node_semantic: ArenaIndexVec<'a, NodeId, NodeSemanticId>,

    ts_members: Option<ArenaBox<'a, TsMemberIndex<'a>>>,
}

/// Compact 4-byte node -> semantic identity mapping.
///
/// Layout: `0` is `None`; otherwise the top 2 bits store the kind tag
/// (`1` = Symbol, `2` = Reference, `3` = Scope) and the low 30 bits store
/// the index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

    /// The symbol with the given id.
    #[inline]
    pub fn symbol(&self, id: SymbolId) -> Symbol {
        self.symbols[id]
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
    #[inline(always)]
    pub fn reference(&self, id: ReferenceId) -> Reference {
        self.references.get(id)
    }

    /// The declaration with the given id.
    #[inline]
    pub fn declaration(&self, id: DeclarationId) -> Declaration {
        self.declarations[id]
    }

    /// The scope with the given id.
    #[inline]
    pub fn scope(&self, id: ScopeId) -> scope::Scope {
        self.scopes.get(id)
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

    /// The TypeScript source module's symbol, or `None` outside a TypeScript module.
    /// The program node records its scope rather than this export-container symbol.
    pub fn ts_source_module_symbol(&self) -> Option<SymbolId> {
        self.ts_members.as_deref()?.source_module_symbol()
    }

    /// The symbol shared by TypeScript default export declarations, including
    /// anonymous classes and functions. Expression exports do not create it.
    pub fn ts_default_export_symbol(&self) -> Option<SymbolId> {
        self.ts_members.as_deref()?.default_export_symbol()
    }

    /// The binding scope of a symbol in JavaScript semantic analysis only.
    /// Returns the scope of the symbol's first declaration.
    ///
    /// TypeScript symbols can merge declarations across multiple scopes;
    /// use the relevant [`Declaration::scope`] for TypeScript analysis.
    #[inline]
    pub fn scope_of_symbol(&self, id: SymbolId) -> ScopeId {
        let declaration = self.symbol(id).declaration;
        self.declaration(declaration).scope
    }

    /// The definite terminal symbol of an internal TypeScript import alias.
    /// Follows forwarding aliases without changing their binding identities.
    /// Returns `None` for non-aliases, opaque or cyclic targets, property-only
    /// targets, and merged contributions without a unique terminal symbol.
    /// The target retains its declaration kind, including `CONST_ENUM`, regardless
    /// of JavaScript emit options. This does not decide runtime access or emission.
    pub fn ts_import_alias_target(&self, alias: SymbolId) -> Option<SymbolId> {
        self.ts_members.as_deref()?.import_alias_target(alias)
    }

    /// The initializer's root reference in an internal `import A = N.Member`.
    /// Its access flags account for the whole alias target, not just `N`:
    /// a known type-only target does not read the root, while opaque targets
    /// conservatively retain a read. Ambient and explicit type-only aliases
    /// also have no runtime access. External `require` targets return `None`.
    ///
    /// This describes initializer access, not whether the alias is used or
    /// whether an emit option preserves its target. Use ordinary reference
    /// queries for declaration dependencies even when this reference is unread.
    /// `ast` must be the tree analyzed to produce this model.
    pub fn import_equals_reference(
        &self,
        ast: &Ast<'_>,
        declaration: swc_next_ecma_ast::TsImportEqualsDeclaration,
    ) -> Option<ReferenceId> {
        let node = ecmascript::import_equals_reference_node(ast, declaration)?;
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
            first: Some(self.symbols[id].declaration),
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

    /// Every definite or possible use site of `id`, once each in source order. Declaration sites are
    /// not uses; those are returned by [`Semantic::declarations`].
    /// An uncertain TypeScript reference is included under every candidate,
    /// even when [`Reference::symbol`] names a different, nearer candidate.
    #[inline]
    pub fn uses(&self, id: SymbolId) -> &[ReferenceId] {
        let range = self.use_ranges[id];
        let start = range.start as usize;
        &self.use_ids[start..start + range.len as usize]
    }

    /// Possible bindings for this reference, with the nearest candidate first
    /// and any additional targets in declaration order. Each symbol occurs once.
    /// A candidate is not proof that lookup succeeds: an opaque alias may not
    /// contribute to the reference's space. Inspect [`Reference::resolution`]
    /// before an operation that requires a unique target.
    pub fn reference_candidates(&self, id: ReferenceId) -> impl Iterator<Item = SymbolId> + '_ {
        self.reference(id)
            .symbol
            .into_iter()
            .chain(self.reference_candidates.additional(id).iter().copied())
    }

    /// Value bindings associated with a reference's selected bindings.
    /// Includes the alias contributions of a selected public member and follows
    /// local TypeScript ExportValue links without changing lexical identity.
    /// Alias space information determines whether each target is a definite
    /// value or only a possible one. Results are never Unresolved.
    ///
    /// This queries value meaning, not runtime usage: a `typeof` or explicit
    /// type-only export can still name a value. Access flags and emit options
    /// determine whether it is needed at runtime. Import aliases remain bindings;
    /// this does not replace them with their final property or declaration target.
    /// `ast` must be the tree analyzed to produce this model.
    pub fn reference_value_targets<'s>(
        &'s self,
        ast: &'s Ast<'_>,
        id: ReferenceId,
    ) -> impl Iterator<Item = NameResolution> + 's {
        let reference = self.reference(id);
        let name = ast.get_utf8(reference.name).as_bytes();
        let member_values = self
            .ts_members
            .as_deref()
            .and_then(|ts_members| ts_members.reference_values(id));
        let lexical_values = member_values
            .is_none()
            .then_some(())
            .into_iter()
            .flat_map(move |_| self.reference_candidates(id))
            .filter_map(move |symbol| {
                let resolution = if reference.flags.is_uncertain() {
                    NameResolution::Uncertain { candidate: symbol }
                } else {
                    NameResolution::Resolved(symbol)
                };
                let space = reference.flags.space.value_target_space();
                if let Some(ts_members) = self.ts_members.as_deref() {
                    ts_members.value_target(
                        &self.symbols,
                        &self.declarations,
                        &self.scope_maps,
                        resolution,
                        name,
                        space,
                    )
                } else {
                    TsMemberIndex::value_target_without_ts(&self.symbols, resolution, space)
                }
            });
        member_values
            .into_iter()
            .flatten()
            .copied()
            .chain(lexical_values)
    }

    /// Members declared by any declaration merged into a TypeScript namespace.
    pub fn ts_namespace_members(&self, owner: SymbolId) -> impl Iterator<Item = SymbolId> + '_ {
        self.ts_members
            .as_deref()
            .into_iter()
            .flat_map(move |ts_members| ts_members.namespace_members(owner))
    }

    /// Finds a member declared by any declaration merged into a TypeScript namespace.
    /// This returns its identity; its declaration flags do not describe its
    /// resolved visibility in every reference space or member view.
    pub fn ts_namespace_member(&self, owner: SymbolId, name: &[u8]) -> Option<SymbolId> {
        self.ts_members.as_deref()?.namespace_member(owner, name)
    }

    /// Whether a namespace has export specifiers in addition to declared members.
    /// This includes type-only and unresolved exports; query their value targets
    /// with [`Self::ts_namespace_value_targets`] before using them at runtime.
    pub fn ts_namespace_has_export_aliases(&self, owner: SymbolId) -> bool {
        self.ts_members
            .as_deref()
            .is_some_and(|ts_members| ts_members.namespace_has_export_aliases(owner))
    }

    /// Value bindings exposed by a namespace or enum's public member name.
    /// Includes resolved export-specifier contributions and ExportValue links,
    /// excludes type-only exports, and preserves uncertainty for opaque aliases.
    /// Import aliases retain their binding identities; use [`Self::ts_import_alias_target`]
    /// when the terminal declaration is needed. Contributions may repeat a symbol.
    /// This does not infer class properties or other expression types.
    pub fn ts_namespace_value_targets<'s>(
        &'s self,
        owner: SymbolId,
        name: &'s [u8],
    ) -> impl Iterator<Item = NameResolution> + 's {
        self.ts_members
            .as_deref()
            .into_iter()
            .flat_map(move |ts_members| {
                ts_members.namespace_value_targets(
                    &self.symbols,
                    &self.declarations,
                    &self.scope_maps,
                    owner,
                    name,
                )
            })
    }

    /// Members declared by any declaration merged into a TypeScript enum.
    pub fn ts_enum_members(&self, owner: SymbolId) -> impl Iterator<Item = SymbolId> + '_ {
        self.ts_members
            .as_deref()
            .into_iter()
            .flat_map(move |ts_members| ts_members.enum_members(owner))
    }

    /// Finds a member declared by any declaration merged into a TypeScript enum.
    /// This returns its identity; a merged symbol can also have declarations
    /// whose visibility belongs to a different member view.
    pub fn ts_enum_member(&self, owner: SymbolId, name: &[u8]) -> Option<SymbolId> {
        self.ts_members.as_deref()?.enum_member(owner, name)
    }

    /// The lexical binding of `name` at `scope` alone, including a hoisting
    /// `var` passing through on its way to its hoist target. This does not walk
    /// the scope chain; see [`Semantic::lookup`]. TypeScript container members
    /// are owned by their merged container environment and are therefore
    /// queried through [`Semantic::lookup`] or the container APIs instead.
    /// Source-file named exports are returned when no separate local binding
    /// owns the name; use [`Semantic::lookup`] to select a declaration space.
    /// Source-file default declarations likewise expose their local names
    /// through [`Semantic::lookup`], with separate visibility in each space.
    ///
    /// ## Example
    /// ```ts
    /// function f() { { var a; } }
    /// //             ^ binding here finds the occurrence owned by
    /// //               the function scope
    /// ```
    pub fn binding(&self, scope_id: ScopeId, name: &[u8]) -> Option<SymbolId> {
        self.scope_maps[scope_id]
            .get(name)
            .copied()
            .or_else(|| {
                if self.hoisting_variables.is_empty() {
                    return None;
                }
                self.hoisting_variables
                    .get(&scope_id)
                    .and_then(|bindings| bindings.get(name).copied())
                    .map(|declaration| self.declarations[declaration].symbol)
            })
            .or_else(|| {
                (scope_id == ScopeId::MODULE)
                    .then(|| self.ts_members.as_deref()?.source_binding(name))
                    .flatten()
            })
    }

    /// Every lexical symbol owned directly by `scope`. A hoisting `var`
    /// appears in its hoist target, not in blocks it passes through. Merged
    /// TypeScript container members are returned by the container APIs rather
    /// than projected into every declaration body. Source-file default
    /// declarations are also owned by their shared export identity. Named
    /// source-file exports are included when no separate local owns their name.
    pub fn bindings(&self, scope_id: ScopeId) -> BindingIterator<'_> {
        BindingIterator {
            inner: self.scope_maps[scope_id].values(),
            source: if scope_id == ScopeId::MODULE {
                self.ts_members
                    .as_deref()
                    .and_then(|ts_members| ts_members.source_bindings(&self.scope_maps[scope_id]))
            } else {
                None
            },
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
        self.resolve_name(scope_id, name, space).candidate()
    }

    /// Looks up a name and reports whether its target is known or only possible.
    /// Unknown contributions do not prove that an outer binding is shadowed.
    fn resolve_name(
        &self,
        scope_id: ScopeId,
        name: &[u8],
        space: ReferenceSpace,
    ) -> NameResolution {
        if let Some(ts_members) = self.ts_members.as_deref() {
            ts_members.resolve_name(self, scope_id, name, space)
        } else {
            TsMemberIndex::resolve_name_without_ts(self, scope_id, name, space)
        }
    }

    /// Iterates every `(id, scope)` pair in creation order.
    #[inline]
    pub fn iter_scopes(&self) -> ScopeIterator<'_> {
        ScopeIterator {
            list: &self.scopes.list,
            index: 0,
        }
    }

    /// Iterates every `(id, symbol)` pair in declaration order.
    #[inline]
    pub fn iter_symbols(&self) -> SymbolIterator<'_> {
        SymbolIterator {
            symbols: &self.symbols,
            index: 0,
        }
    }

    /// Iterates every `(id, reference)` pair in source order.
    #[inline]
    pub fn iter_references(&self) -> ReferenceIterator<'_> {
        ReferenceIterator {
            hot: self.references.hot_slice(),
            names: self.references.name_slice(),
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

/// A `(id, scope)` pair yielded by [`Semantic::iter_scopes`].
pub struct ScopeEntry {
    pub id: ScopeId,
    pub scope: scope::Scope,
}

/// A `(id, symbol)` pair yielded by [`Semantic::iter_symbols`].
pub struct SymbolEntry {
    pub id: SymbolId,
    pub symbol: Symbol,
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

pub struct ScopeIterator<'a> {
    list: &'a Scopes,
    index: u32,
}

impl Iterator for ScopeIterator<'_> {
    type Item = ScopeEntry;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let index = self.index as usize;
            let scope = *self.list.raw.get(index)?;
            self.index += 1;
            if scope.active {
                return Some(ScopeEntry {
                    id: ScopeId::from_usize(index),
                    scope,
                });
            }
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.list.raw.len().saturating_sub(self.index as usize);
        (0, Some(remaining))
    }
}

impl std::iter::FusedIterator for ScopeIterator<'_> {}

pub struct BindingIterator<'a> {
    inner: Values<'a, &'a [u8], SymbolId>,
    source: Option<binder::TsSourceBindingIterator<'a>>,
}

impl Iterator for BindingIterator<'_> {
    type Item = SymbolId;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.inner
            .next()
            .copied()
            .or_else(|| self.source.as_mut()?.next())
    }
}

pub struct SymbolIterator<'a> {
    symbols: &'a Symbols,
    index: u32,
}

impl Iterator for SymbolIterator<'_> {
    type Item = SymbolEntry;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let index = self.index as usize;
        let symbol = *self.symbols.raw.get(index)?;
        self.index += 1;
        Some(SymbolEntry {
            id: SymbolId::from_usize(index),
            symbol,
        })
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl ExactSizeIterator for SymbolIterator<'_> {
    #[inline]
    fn len(&self) -> usize {
        self.symbols.raw.len().saturating_sub(self.index as usize)
    }
}

impl std::iter::FusedIterator for SymbolIterator<'_> {}

pub struct ReferenceIterator<'a> {
    hot: &'a [ReferenceHot],
    names: &'a [AstUtf8],
    node_semantic: Option<&'a IndexSlice<NodeId, [NodeSemanticId]>>,
    index: u32,
}

pub struct DeclarationIterator<'a> {
    declarations: &'a Declarations,
    index: u32,
}

impl Iterator for ReferenceIterator<'_> {
    type Item = ReferenceEntry;

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        let Some(node_semantic) = self.node_semantic else {
            let index = self.index as usize;
            let hot = *self.hot.get(index)?;
            // SAFETY: `self.hot` and `self.names` come from the same `ReferenceTable`
            // and therefore always have identical length.
            let name = unsafe { *self.names.get_unchecked(index) };
            self.index += 1;
            return Some(ReferenceEntry {
                id: ReferenceId::from_usize(index),
                reference: Reference {
                    name,
                    scope: hot.scope,
                    node: hot.node,
                    symbol: hot.symbol,
                    flags: hot.flags,
                },
            });
        };
        loop {
            let index = self.index as usize;
            let hot = *self.hot.get(index)?;
            self.index += 1;
            if node_semantic[hot.node].reference().is_some() {
                // SAFETY: `self.hot` and `self.names` have identical length.
                let name = unsafe { *self.names.get_unchecked(index) };
                return Some(ReferenceEntry {
                    id: ReferenceId::from_usize(index),
                    reference: Reference {
                        name,
                        scope: hot.scope,
                        node: hot.node,
                        symbol: hot.symbol,
                        flags: hot.flags,
                    },
                });
            }
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.hot.len().saturating_sub(self.index as usize);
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

#[derive(Debug, Default, Clone, Copy)]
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
