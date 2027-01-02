use std::{iter::successors, mem::swap};

use hashbrown::HashMap;
use rustc_hash::FxBuildHasher;
use swc_next_allocator::{
    Allocator, IndexSlice,
    hash_map::HashMap as ArenaHashMap,
    vec::{ArenaIndexVec, ArenaVec},
};
use swc_next_ecma_ast::{
    Ast, AstUtf8, AstWtf8, BindingIdentifier, Class, ClassElementData, ClassType,
    ExportNamedDeclaration, ExportSpecifier, Function, FunctionType, IdentifierReference,
    ImportDeclaration, ImportOrExportKind, ImportSpecifier, JsxClosingElement, JsxElementName,
    JsxElementNameData, JsxIdentifier, JsxMemberExpressionObjectData, JsxOpeningElement,
    MemberExpression, NodeId, NodeKind, NodeKindData, ReferenceId, ScopeId, SymbolId,
    TsEnumDeclaration, TsEnumMember, TsGlobalDeclaration, TsImportEqualsDeclaration,
    TsInterfaceDeclaration, TsModuleDeclaration, TsModuleName, TsModuleNameData,
    TsModuleReferenceData, TsNamespaceExportDeclaration, TsQualifiedName, TsQualifiedNameLeftData,
    TsTypeAliasDeclaration, TsTypeNameData, TsTypePredicate, VariableDeclaration, VariableKind,
};

use crate::{
    DeclarationId, HoistingVariables, NodeSemanticId, Redeclarations, ScopeMap, ScopeMaps,
    Semantic,
    scope::{Scope, ScopeFlags, ScopeKind, ScopeTable},
    scope_table::NameQuery,
};

mod annex_b;
pub(crate) mod lookup;
mod module_instance;

use lookup::{
    LexicalLookup, NameLookupQuery, TsNameLookup, lookup_lexical_name, lookup_name_in_scopes,
    lookup_name_with_ts_containers, symbol_visible_in,
};

use annex_b::AnnexBFunction;
use module_instance::{TsModuleInstanceMemo, TsModuleInstanceState, ts_module_instance_state};

swc_next_allocator::multi_index_vec! {
    /// Arena-backed SoA storage for declared bindings (`flags`, `declaration`,
    /// `name`).
    ///
    /// ## Example
    /// ```ts
    /// interface Shape { kind: string }
    /// class Shape { kind = "circle" }
    /// //    ^^^^^ one symbol with two declarations, occupying
    /// //          both value space and type space
    /// ```
    ///
    /// Declarations that legally share a name merge into one symbol, such as
    /// `var` redeclarations, TS function overloads, and `class` with
    /// `interface` merging. [`Semantic::declarations`] lists every declaration
    /// site.
    ///
    /// `flags` is the aggregate of every compatible declaration's kinds,
    /// modifiers, and spaces. Inspect [`Semantic::declarations`] when the
    /// contribution of an individual declaration matters.
    pub(crate) struct SymbolTable<'a, SymbolId> {
        pub(crate) flags => flags_mut => flags_unchecked => flags_mut_unchecked: SymbolFlags,
        pub(crate) declaration => declaration_mut => declaration_unchecked => declaration_mut_unchecked: DeclarationId,
        pub(crate) name => name_mut => name_unchecked => name_mut_unchecked: AstWtf8,
    }
}

impl<'a> SymbolTable<'a> {
    #[inline]
    pub(crate) fn next_idx(&self) -> SymbolId {
        SymbolId::from_usize(self.len())
    }
}

/// One declaration contributing to a symbol ([`SymbolId`]).
///
/// Unlike the aggregate flags on a symbol, `flags` describes only this
/// declaration. This preserves the distinct type, value, and namespace
/// meanings of declarations that merge into one symbol.
///
/// Annex B functions can also contribute a lexical declaration and a
/// companion var declaration to distinct symbols. Both retain the same node;
/// the node's symbol identity belongs to the lexical declaration.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Declaration {
    pub node: NodeId,
    pub symbol: SymbolId,
    /// The lexical context containing this declaration. UMD global exports
    /// retain their module context without introducing a lexical binding.
    /// Canonical symbols
    /// merged across TypeScript container bodies can therefore have bindings
    /// in several scopes without assigning the symbol itself an arbitrary
    /// primary scope.
    pub scope: ScopeId,
    pub flags: SymbolFlags,
}

const _: () = {
    assert!(std::mem::size_of::<Declaration>() == 16);
    assert!(std::mem::align_of::<Declaration>() == 4);
    assert!(std::mem::offset_of!(Declaration, node) == 0);
    assert!(std::mem::offset_of!(Declaration, symbol) == 4);
    assert!(std::mem::offset_of!(Declaration, scope) == 8);
    assert!(std::mem::offset_of!(Declaration, flags) == 12);
};

bitflags::bitflags! {
    #[repr(transparent)]
    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    pub struct SymbolFlags: u32 {
        const FUNCTION_SCOPED_VAR = 1 << 0;
        const BLOCK_SCOPED_VAR = 1 << 1;
        const FUNCTION = 1 << 2;
        const CLASS = 1 << 3;
        const REGULAR_ENUM = 1 << 4;
        const CONST_ENUM = 1 << 5;
        const VALUE_MODULE = 1 << 6;
        const INTERFACE = 1 << 7;
        const TYPE_ALIAS = 1 << 8;
        const TYPE_PARAMETER = 1 << 9;
        const NAMESPACE_MODULE = 1 << 10;
        const IMPORT = 1 << 11;
        const TYPE_IMPORT = 1 << 12;
        const CONST_VAR = 1 << 13;
        const AMBIENT = 1 << 14;
        const PARAMETER = 1 << 15;
        const CATCH_VAR = 1 << 16;
        const EXPORTED = 1 << 17;
        const IS_DEFAULT = 1 << 18;
        const ENUM_MEMBER = 1 << 19;
        /// An async or generator implementation, which cannot participate in
        /// Annex B's ordinary function duplicate exception.
        const NON_ANNEX_B_FUNCTION = 1 << 20;
        /// A value module whose runtime declarations are exclusively const
        /// enums or nested const-enum-only modules. It remains visible in
        /// value space even when its default emit is erased.
        const CONST_ENUM_ONLY_MODULE = 1 << 21;
        /// A file-level `export as namespace` alias. It does not introduce a
        /// lexical binding or inherit the meanings of a same-named local.
        const UMD_EXPORT = 1 << 22;
        /// A TypeScript import-equals declaration, including type-only and
        /// external `require` aliases. Independent of target resolution.
        const IMPORT_EQUALS = 1 << 23;
        /// A named function expression's internal name. Same-named parameters
        /// and local declarations replace its scope binding with a new symbol.
        const FUNCTION_EXPRESSION = 1 << 24;
        /// A named class expression's internal name, local to its class scope.
        const CLASS_EXPRESSION = 1 << 25;
        /// The branch-local name of a sloppy if/else function declaration.
        /// Shares the function scope and is shadowed by parameters and locals.
        const ANNEX_B_IF_FUNCTION = 1 << 26;
        /// A function with a body, distinct from erased overload signatures.
        /// Used to reject duplicate implementations in lexical scopes.
        const FUNCTION_IMPLEMENTATION = 1 << 27;

        const EXPRESSION_NAME = Self::FUNCTION_EXPRESSION.bits() | Self::CLASS_EXPRESSION.bits();
        const INTERNAL_NAME = Self::EXPRESSION_NAME.bits() | Self::ANNEX_B_IF_FUNCTION.bits();

        /// `var` / `let` / `const`, parameters and catch bindings included.
        const VARIABLE = Self::FUNCTION_SCOPED_VAR.bits() | Self::BLOCK_SCOPED_VAR.bits();

        /// Any import binding, value (`import x`) or type-only (`import type x`).
        const ANY_IMPORT = Self::IMPORT.bits() | Self::TYPE_IMPORT.bits();

        /// Declarations that live in JS value space (visible at runtime).
        const VALUE_SPACE = Self::FUNCTION_SCOPED_VAR.bits()
            | Self::BLOCK_SCOPED_VAR.bits()
            | Self::FUNCTION.bits()
            | Self::CLASS.bits()
            | Self::REGULAR_ENUM.bits()
            | Self::CONST_ENUM.bits()
            | Self::VALUE_MODULE.bits()
            | Self::ENUM_MEMBER.bits();

        /// Declarations that live in TS type space.
        const TYPE_SPACE = Self::CLASS.bits()
            | Self::REGULAR_ENUM.bits()
            | Self::CONST_ENUM.bits()
            | Self::INTERFACE.bits()
            | Self::TYPE_ALIAS.bits()
            | Self::TYPE_PARAMETER.bits()
            | Self::ENUM_MEMBER.bits();

        /// Declarations a dotted type name can start from.
        const NAMESPACE_SPACE = Self::VALUE_MODULE.bits()
            | Self::NAMESPACE_MODULE.bits()
            | Self::REGULAR_ENUM.bits()
            | Self::CONST_ENUM.bits();

        const BLOCK_SCOPED_LIKE = Self::VALUE_SPACE.bits() & !Self::FUNCTION_SCOPED_VAR.bits();
    }
}

impl SymbolFlags {
    pub const NONE: Self = Self::empty();

    /// The union of two flag sets. Used when merging two compatible
    /// declarations into a single symbol.
    pub fn merge(self, other: Self) -> Self {
        self | other
    }

    fn with(mut self, flag: Self, value: bool) -> Self {
        self.set(flag, value);
        self
    }

    /// True for a `var` that hoists past intermediate blocks.
    /// Parameters and catch variables are function-scoped but do
    /// not hoist, so they return false here.
    pub fn is_hoisting_var(self) -> bool {
        self.contains(Self::FUNCTION_SCOPED_VAR)
            && !self.intersects(Self::PARAMETER | Self::CATCH_VAR)
    }

    /// True for a JavaScript value-space binding visible at runtime,
    /// meaning `var`/`let`/`const`, function, class, enum, or an
    /// instantiated namespace.
    pub fn in_value_space(self) -> bool {
        self.intersects(Self::VALUE_SPACE)
    }

    /// True for a TypeScript type-space binding, meaning interface,
    /// type alias, type parameter, plus class and enum, which exist in
    /// both spaces.
    pub fn in_type_space(self) -> bool {
        self.intersects(Self::TYPE_SPACE)
    }

    /// True for a binding a dotted type name can start from:
    /// namespaces and enums.
    pub fn in_namespace_space(self) -> bool {
        self.intersects(Self::NAMESPACE_SPACE)
    }

    /// Conservative visibility based on declaration flags alone. Resolved
    /// aliases and namespace/enum member views can narrow this result;
    /// use [`Semantic::lookup`] for name resolution in a scope.
    ///
    /// ## Example
    /// ```ts
    /// type T = string;
    /// function f() {
    ///   const T = 1;
    ///   let x: T;
    ///   // type space finds the outer alias, value space the local const
    /// }
    /// ```
    ///
    /// Value imports alias symbols of unknowable space and are visible in
    /// every space. Type-only imports are not visible to runtime value uses,
    /// but remain valid in type, namespace, and `typeof` positions.
    pub fn visible_in(self, space: ReferenceSpace) -> bool {
        match space {
            ReferenceSpace::Value => self.contains(Self::IMPORT) || self.in_value_space(),
            ReferenceSpace::Typeof => self.intersects(Self::ANY_IMPORT) || self.in_value_space(),
            ReferenceSpace::Type => self.intersects(Self::ANY_IMPORT) || self.in_type_space(),
            ReferenceSpace::Namespace => {
                self.intersects(Self::ANY_IMPORT) || self.in_namespace_space()
            }
            ReferenceSpace::Any => true,
        }
    }

    /// True for declarations a hoisting `var` is forbidden to pass
    /// through: block-scoped bindings (`let`, `const`), classes,
    /// functions, enums, and instantiated namespaces.
    pub fn is_block_scoped_like(self) -> bool {
        self.intersects(Self::BLOCK_SCOPED_LIKE)
    }

    /// Human-readable category for diagnostics.
    pub fn diagnostic_kind(self) -> &'static str {
        if self.contains(Self::FUNCTION) {
            "function"
        } else if self.contains(Self::CLASS) {
            "class"
        } else if self.intersects(Self::REGULAR_ENUM | Self::CONST_ENUM) {
            "enum"
        } else if self.intersects(Self::VALUE_MODULE | Self::NAMESPACE_MODULE) {
            "namespace"
        } else if self.contains(Self::INTERFACE) {
            "interface"
        } else if self.contains(Self::TYPE_ALIAS) {
            "type alias"
        } else if self.contains(Self::TYPE_IMPORT) {
            "type import"
        } else if self.contains(Self::IMPORT) {
            "import"
        } else if self.contains(Self::UMD_EXPORT) {
            "global export alias"
        } else if self.contains(Self::PARAMETER) {
            "parameter"
        } else if self.contains(Self::CATCH_VAR) {
            "catch parameter"
        } else if self.contains(Self::TYPE_PARAMETER) {
            "type parameter"
        } else if self.contains(Self::ENUM_MEMBER) {
            "enum member"
        } else {
            "variable"
        }
    }
}

/// Per-declaration redeclaration excludes. A new declaration using one
/// of these sets conflicts with any matching existing flag. Otherwise
/// both declarations merge into one symbol.
pub struct Excludes;

impl Excludes {
    pub const BLOCK_SCOPED_VAR: SymbolFlags = SymbolFlags::VALUE_SPACE;
    pub const FUNCTION_SCOPED_VAR: SymbolFlags = SymbolFlags::BLOCK_SCOPED_LIKE;
    /// TS functions allow overloads and namespace/class merges. JS hoist
    /// scopes additionally permit merging with `var`.
    pub const FUNCTION: SymbolFlags = SymbolFlags::VALUE_SPACE.difference(
        SymbolFlags::FUNCTION
            .union(SymbolFlags::VALUE_MODULE)
            .union(SymbolFlags::CLASS),
    );
    /// TypeScript binds class/function declarations into one symbol before
    /// checking whether their ambient/body combination is legal.
    pub const CLASS: SymbolFlags = SymbolFlags::VALUE_SPACE
        .union(SymbolFlags::TYPE_SPACE)
        .difference(
            SymbolFlags::VALUE_MODULE
                .union(SymbolFlags::INTERFACE)
                .union(SymbolFlags::FUNCTION),
        );
    /// JavaScript has no declaration-merging phase for classes and functions.
    pub const JS_CLASS: SymbolFlags = Self::CLASS.union(SymbolFlags::FUNCTION);
    pub const INTERFACE: SymbolFlags = SymbolFlags::from_bits_retain(
        SymbolFlags::REGULAR_ENUM.bits()
            | SymbolFlags::CONST_ENUM.bits()
            | SymbolFlags::TYPE_ALIAS.bits()
            | SymbolFlags::TYPE_PARAMETER.bits()
            | SymbolFlags::ENUM_MEMBER.bits(),
    );
    pub const TYPE_ALIAS: SymbolFlags = SymbolFlags::TYPE_SPACE;
    pub const REGULAR_ENUM: SymbolFlags = SymbolFlags::from_bits_retain(
        SymbolFlags::FUNCTION_SCOPED_VAR.bits()
            | SymbolFlags::BLOCK_SCOPED_VAR.bits()
            | SymbolFlags::FUNCTION.bits()
            | SymbolFlags::CLASS.bits()
            | SymbolFlags::CONST_ENUM.bits()
            | SymbolFlags::INTERFACE.bits()
            | SymbolFlags::TYPE_ALIAS.bits()
            | SymbolFlags::TYPE_PARAMETER.bits()
            | SymbolFlags::ENUM_MEMBER.bits(),
    );
    pub const CONST_ENUM: SymbolFlags = SymbolFlags::from_bits_retain(
        SymbolFlags::FUNCTION_SCOPED_VAR.bits()
            | SymbolFlags::BLOCK_SCOPED_VAR.bits()
            | SymbolFlags::FUNCTION.bits()
            | SymbolFlags::CLASS.bits()
            | SymbolFlags::REGULAR_ENUM.bits()
            | SymbolFlags::VALUE_MODULE.bits()
            | SymbolFlags::INTERFACE.bits()
            | SymbolFlags::TYPE_ALIAS.bits()
            | SymbolFlags::TYPE_PARAMETER.bits()
            | SymbolFlags::ENUM_MEMBER.bits(),
    );
    pub const VALUE_MODULE: SymbolFlags = SymbolFlags::from_bits_retain(
        SymbolFlags::FUNCTION_SCOPED_VAR.bits()
            | SymbolFlags::BLOCK_SCOPED_VAR.bits()
            | SymbolFlags::CONST_ENUM.bits()
            | SymbolFlags::ENUM_MEMBER.bits(),
    );
    pub const NAMESPACE_MODULE: SymbolFlags = SymbolFlags::NONE;
    pub const IMPORT_BINDING: SymbolFlags = SymbolFlags::ANY_IMPORT;
    pub const PARAMETER: SymbolFlags =
        SymbolFlags::VALUE_SPACE.difference(SymbolFlags::FUNCTION_SCOPED_VAR);
    pub const CATCH_VAR: SymbolFlags = SymbolFlags::VALUE_SPACE;
    // Type parameters merge (multiple `infer T` in one conditional
    // unify). Duplicate explicit `<T, T>` is caught structurally.
    pub const TYPE_PARAMETER: SymbolFlags =
        SymbolFlags::TYPE_SPACE.difference(SymbolFlags::TYPE_PARAMETER);
    pub const ENUM_MEMBER: SymbolFlags = SymbolFlags::from_bits_retain(
        SymbolFlags::VALUE_SPACE.bits()
            | SymbolFlags::INTERFACE.bits()
            | SymbolFlags::TYPE_ALIAS.bits()
            | SymbolFlags::TYPE_PARAMETER.bits(),
    );
}

swc_next_allocator::multi_index_vec! {
    /// Struct-of-arrays storage for references, splitting each 16-byte [`Reference`]
    /// record (`data`) from its 8-byte identifier spelling (`name`) in a single
    /// arena allocation.
    ///
    /// Most scans and random lookups in semantic finalization and downstream passes
    /// (such as the minifier) only inspect `(node, symbol, scope, flags)` and never
    /// read `name`. Keeping `data` in a dense 16-byte-aligned array cuts cache
    /// traffic by one-third and avoids cache-line splits on 64-byte cache lines,
    /// while `name` remains available on demand via [`crate::Semantic::reference_names`]
    /// and [`crate::ScopeModel::reference_names`].
    pub(crate) struct ReferenceTable<'a, ReferenceId> {
        pub(crate) data => data_mut => data_unchecked => data_mut_unchecked: Reference,
        pub(crate) name => name_mut => name_unchecked => name_mut_unchecked: AstUtf8,
    }
}

impl<'a> ReferenceTable<'a> {
    #[inline]
    pub(crate) fn as_slice(&self) -> &[Reference] {
        self.as_slices().0
    }

    #[inline]
    pub(crate) fn indices(&self) -> impl Iterator<Item = ReferenceId> + use<> {
        (0..self.len()).map(ReferenceId::from_usize)
    }

    pub(crate) fn additional_names<'s>(
        &self,
        unresolved: Option<&'s [ReferenceId]>,
        resolved_count: usize,
    ) -> impl Iterator<Item = ReferenceId> + use<'s> {
        // The original use lists and unresolved IDs partition the input.
        // A transform can append references with arbitrary spellings.
        let covered = unresolved.map_or(0, |ids| resolved_count + ids.len());
        unresolved
            .unwrap_or_default()
            .iter()
            .copied()
            .chain((covered..self.len()).map(ReferenceId::from_usize))
    }
}

impl std::ops::Index<ReferenceId> for ReferenceTable<'_> {
    type Output = Reference;

    #[inline]
    fn index(&self, id: ReferenceId) -> &Self::Output {
        self.data(id)
    }
}

impl std::ops::IndexMut<ReferenceId> for ReferenceTable<'_> {
    #[inline]
    fn index_mut(&mut self, id: ReferenceId) -> &mut Self::Output {
        self.data_mut(id)
    }
}

/// A use of a name. One is recorded for every `identifier_reference`
/// in the source, for the local name in an `export { name }` specifier,
/// for JSX component tag names (`<Foo>`), and for TS type-predicate parameters
/// (`x is T`). Re-export names in `export { name } from "module"` are external
/// names, not references.
///
/// The referenced identifier spelling is stored separately in a cold array and
/// queried via [`crate::Semantic::reference_names`] or
/// [`crate::ScopeModel::reference_names`].
///
/// ## Example
/// ```ts
/// let a = b; a = 2;
/// //      ^ a read of `b`
/// //         ^ a write of `a`, flags.is_write()
/// ```
#[derive(Clone, Copy)]
#[repr(C, align(16))]
pub struct Reference {
    /// The referencing node.
    pub node: NodeId,
    /// Resolved binding, or `None` when no lexical binding or TypeScript
    /// container member is visible in the reference's space.
    pub symbol: Option<SymbolId>,
    /// The scope the reference appears in.
    pub scope: ScopeId,
    pub flags: ReferenceFlags,
    _reserved: u16,
}

impl std::fmt::Debug for Reference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reference")
            .field("node", &self.node)
            .field("symbol", &self.symbol)
            .field("scope", &self.scope)
            .field("flags", &self.flags)
            .finish()
    }
}

impl Reference {
    /// Creates a new reference record with zeroed trailing wire bytes.
    #[inline(always)]
    pub const fn new(
        node: NodeId,
        symbol: Option<SymbolId>,
        scope: ScopeId,
        flags: ReferenceFlags,
    ) -> Self {
        Self {
            node,
            symbol,
            scope,
            flags,
            _reserved: 0,
        }
    }
}

const _: () = {
    assert!(std::mem::size_of::<Reference>() == 16);
    assert!(std::mem::align_of::<Reference>() == 16);
    assert!(std::mem::offset_of!(Reference, node) == 0);
    assert!(std::mem::offset_of!(Reference, symbol) == 4);
    assert!(std::mem::offset_of!(Reference, scope) == 8);
    assert!(std::mem::offset_of!(Reference, flags) == 12);
    assert!(std::mem::offset_of!(Reference, _reserved) == 14);
    assert!(std::mem::size_of::<ReferenceFlags>() == 2);
    assert!(std::mem::offset_of!(ReferenceFlags, properties) == 0);
    assert!(std::mem::offset_of!(ReferenceFlags, space) == 1);
};

bitflags::bitflags! {
    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    struct ReferenceProperties: u8 {
        const READ = 1 << 0;
        const WRITE = 1 << 1;
    }
}

/// Whether evaluating a reference reads its previous value, writes a new
/// value, or both. Type-only references do neither.
///
/// Syntactic forms such as assignments, updates, destructuring targets, and
/// for-in/of targets are normalized to these access operations rather than
/// being exposed as separate reference kinds. Alias positions retain a read
/// only when their resolved symbol can contribute a runtime value; unresolved
/// aliases conservatively retain it.
///
/// Stored as 2 little-endian bytes (`properties` at offset `0`, `space` at
/// offset `1`). Combined with [`Reference`]'s zeroed trailing bytes, the
/// 4-byte slot at offset `12` of [`Reference`] has no uninitialized padding.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReferenceFlags {
    properties: ReferenceProperties,
    /// The declaration space this position resolves in.
    pub space: ReferenceSpace,
}

impl Default for ReferenceFlags {
    #[inline(always)]
    fn default() -> Self {
        Self {
            properties: ReferenceProperties::READ,
            space: ReferenceSpace::Value,
        }
    }
}

impl ReferenceFlags {
    /// Returns the little-endian `u32` wire representation (`properties | (space << 8)`).
    #[inline(always)]
    pub const fn raw(self) -> u32 {
        (self.properties.bits() as u32) | ((self.space as u32) << 8)
    }

    /// True when evaluation reads the binding's value.
    #[inline(always)]
    pub fn is_read(self) -> bool {
        self.properties.contains(ReferenceProperties::READ)
    }

    /// True when evaluation assigns to the binding.
    #[inline(always)]
    pub fn is_write(self) -> bool {
        self.properties.contains(ReferenceProperties::WRITE)
    }

    /// True when the same reference both reads and writes the binding,
    /// as in `value += 1` or `value++`.
    #[inline(always)]
    pub fn is_read_write(self) -> bool {
        self.properties
            .contains(ReferenceProperties::READ | ReferenceProperties::WRITE)
    }

    /// True when evaluation only reads the binding.
    #[inline(always)]
    pub fn is_read_only(self) -> bool {
        self.is_read() && !self.is_write()
    }

    /// True when evaluation only writes the binding.
    #[inline(always)]
    pub fn is_write_only(self) -> bool {
        self.is_write() && !self.is_read()
    }

    /// Changes name lookup without changing runtime access properties.
    #[inline(always)]
    pub(crate) fn with_space(mut self, space: ReferenceSpace) -> Self {
        self.space = space;
        self
    }

    #[inline(always)]
    pub fn write_only(mut self) -> Self {
        self.properties = ReferenceProperties::WRITE;
        self
    }

    #[inline(always)]
    pub(crate) fn read_write(mut self) -> Self {
        self.properties = ReferenceProperties::READ | ReferenceProperties::WRITE;
        self
    }

    #[inline(always)]
    pub(crate) fn no_access(mut self) -> Self {
        self.properties
            .remove(ReferenceProperties::READ | ReferenceProperties::WRITE);
        self
    }
}

/// The declaration space a syntactic position resolves in,
/// matching TypeScript name resolution. A binding outside a reference's
/// space does not shadow.
///
/// ## Example
/// ```ts
/// let a: T = v;
/// //     ^ type
/// //         ^ value
/// let b: N.T;
/// //     ^ namespace
/// let c: typeof v;
/// //            ^ typeof
/// export { T };
/// //       ^ any
/// ```
#[repr(u8)]
#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
pub enum ReferenceSpace {
    /// a runtime use
    #[default]
    Value,
    /// a type use, annotations, heritage clauses, type arguments
    Type,
    /// the qualifier of a dotted type name, `ns` in `ns.T`, or the root
    /// of an internal import-equals target
    Namespace,
    /// a value use inside a type, the entity of a `typeof` query or a
    /// type-predicate parameter
    Typeof,
    /// an alias position that accepts every space: `export { x }` and
    /// `import a = x`
    Any,
}

impl ReferenceSpace {
    pub(crate) fn value_target_space(self) -> Self {
        match self {
            Self::Typeof => Self::Typeof,
            Self::Value | Self::Type | Self::Namespace | Self::Any => Self::Value,
        }
    }

    /// Spaces used when traversing type syntax. This alone does not determine
    /// runtime access: `Namespace` also occurs in internal import aliases.
    pub fn in_type_position(self) -> bool {
        matches!(self, Self::Type | Self::Namespace | Self::Typeof)
    }
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) struct TsSpaceMask: u8 {
        const VALUE = 1 << 0;
        const TYPE = 1 << 1;
        const NAMESPACE = 1 << 2;
        const TYPEOF = 1 << 3;
    }
}

impl TsSpaceMask {
    pub(crate) fn from_flags(flags: SymbolFlags) -> Self {
        let mut spaces = Self::empty();
        spaces.set(Self::VALUE, flags.visible_in(ReferenceSpace::Value));
        spaces.set(Self::TYPE, flags.visible_in(ReferenceSpace::Type));
        spaces.set(Self::NAMESPACE, flags.visible_in(ReferenceSpace::Namespace));
        spaces.set(Self::TYPEOF, flags.visible_in(ReferenceSpace::Typeof));
        spaces
    }

    pub(crate) fn visible_in(self, space: ReferenceSpace) -> bool {
        match space {
            ReferenceSpace::Value => self.contains(Self::VALUE),
            ReferenceSpace::Type => self.contains(Self::TYPE),
            ReferenceSpace::Namespace => self.contains(Self::NAMESPACE),
            ReferenceSpace::Typeof => self.contains(Self::TYPEOF),
            ReferenceSpace::Any => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TsContainer {
    pub(crate) owner: SymbolId,
    pub(crate) is_enum: bool,
}

#[derive(Clone, Copy)]
enum TsContainerContext {
    UnsupportedExternalModule {
        body: Option<NodeId>,
    },
    Member {
        owner: SymbolId,
        containers: Range,
        projection_scope: Option<ScopeId>,
        body: Option<NodeId>,
        body_scope: Option<ScopeId>,
        implicit_exports: bool,
    },
}

impl TsContainerContext {
    fn body(self) -> Option<NodeId> {
        match self {
            Self::UnsupportedExternalModule { body } | Self::Member { body, .. } => body,
        }
    }
}

#[derive(Clone, Copy)]
struct TsNamespaceExportAlias<'a> {
    owner: SymbolId,
    scope: ScopeId,
    local_name: &'a [u8],
    exported_name: &'a [u8],
}

#[derive(Clone, Copy)]
struct TsImportEqualsTarget {
    alias: SymbolId,
    declaration: TsImportEqualsDeclaration,
    root_reference: ReferenceId,
    target_reference: ReferenceId,
}

bitflags::bitflags! {
    /// TypeScript checker declaration spaces used when validating that merged
    /// declarations are either all exported or all local. These are narrower
    /// than reference/export capabilities: in particular, an unresolved
    /// import does not claim every space merely because it can be referenced
    /// in every space.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct TsDeclarationSpaces: u8 {
        const VALUE = 1 << 0;
        const TYPE = 1 << 1;
        const NAMESPACE = 1 << 2;
    }
}

/// A `(start, len)` window into a backing slice.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Range {
    pub(crate) start: u32,
    pub(crate) len: u32,
}

const _: () = {
    assert!(std::mem::size_of::<Range>() == 8);
    assert!(std::mem::align_of::<Range>() == 4);
    assert!(std::mem::offset_of!(Range, start) == 0);
    assert!(std::mem::offset_of!(Range, len) == 4);
};

type UseRanges = IndexSlice<SymbolId, [Range]>;

#[derive(Debug, Clone, Copy)]
struct SymbolLink {
    parent: SymbolId,
    next: SymbolId,
    size: usize,
}

impl SymbolLink {
    fn singleton(symbol: SymbolId) -> Self {
        Self {
            parent: symbol,
            next: symbol,
            size: 1,
        }
    }
}

#[derive(Debug)]
pub(crate) struct SymbolLinks<'a> {
    links: ArenaHashMap<'a, SymbolId, SymbolLink>,
}

impl<'a> SymbolLinks<'a> {
    pub(crate) fn new_in(allocator: &'a Allocator) -> Self {
        Self {
            links: ArenaHashMap::new_in(allocator),
        }
    }

    #[inline]
    pub(crate) fn symbols(&self, symbol: SymbolId) -> impl Iterator<Item = SymbolId> + '_ {
        let empty = self.links.is_empty();
        successors(Some(symbol), move |current| {
            if empty {
                return None;
            }
            self.links
                .get(current)
                .map(|link| link.next)
                .filter(|&next| next != symbol)
        })
    }

    pub(crate) fn link(&mut self, left: SymbolId, right: SymbolId) {
        if left == right {
            return;
        }
        let mut left_root = self.root(left);
        let mut right_root = self.root(right);
        if left_root == right_root {
            return;
        }

        // Splice the two circular member lists without visiting their members.
        let left_next = self.links.get(&left).map_or(left, |link| link.next);
        let right_next = self.links.get(&right).map_or(right, |link| link.next);
        self.links
            .entry(left)
            .or_insert_with(|| SymbolLink::singleton(left))
            .next = right_next;
        self.links
            .entry(right)
            .or_insert_with(|| SymbolLink::singleton(right))
            .next = left_next;

        // Union by size bounds future root lookups; ordinary singleton symbols
        // have no entry and allocate no constraint storage.
        if self.links[&left_root].size < self.links[&right_root].size {
            swap(&mut left_root, &mut right_root);
        }
        let right_size = self.links[&right_root].size;
        self.links.get_mut(&left_root).unwrap().size += right_size;
        self.links.get_mut(&right_root).unwrap().parent = left_root;
    }

    fn root(&self, mut symbol: SymbolId) -> SymbolId {
        while let Some(link) = self.links.get(&symbol) {
            if link.parent == symbol {
                break;
            }
            symbol = link.parent;
        }
        symbol
    }
}

/// Collects symbols and references during the AST walk and finalizes
/// them into a [`Semantic`].
pub(crate) struct SymbolTracker<'a> {
    allocator: &'a Allocator,
    internal_names: crate::InternalNames<'a>,
    symbols: SymbolTable<'a>,
    symbol_links: SymbolLinks<'a>,
    references: ReferenceTable<'a>,
    jsx_usages: ArenaVec<'a, crate::JsxUsage>,
    declarations: ArenaIndexVec<'a, DeclarationId, Declaration>,
    redeclarations: Redeclarations<'a>,
    node_semantic: ArenaIndexVec<'a, NodeId, NodeSemanticId>,
    scope_maps: ArenaIndexVec<'a, ScopeId, ScopeMap<'a>>,
    hoisting_variables: HoistingVariables<'a>,
    annex_b_functions: ArenaVec<'a, AnnexBFunction>,
    ts_type_parameter_owners: ArenaHashMap<'a, ScopeId, SymbolId>,
    ts_type_parameters: ArenaHashMap<'a, SymbolId, ScopeMap<'a>>,
    ts_namespace_members: ArenaHashMap<'a, SymbolId, ScopeMap<'a>>,
    ts_enum_members: ArenaHashMap<'a, SymbolId, ScopeMap<'a>>,
    ts_const_enum_names: u64,
    ts_static_reads: Vec<(ReferenceId, MemberExpression)>,
    ts_global_owner: Option<SymbolId>,
    ts_containers: ArenaVec<'a, TsContainer>,
    ts_scope_containers: ArenaHashMap<'a, ScopeId, Range>,
    ts_namespace_export_aliases: ArenaVec<'a, TsNamespaceExportAlias<'a>>,
    ts_import_equals_targets: ArenaVec<'a, TsImportEqualsTarget>,
    ts_container_stack: Vec<TsContainerContext>,
    ts_module_instance_scratch: HashMap<NodeId, TsModuleInstanceMemo, FxBuildHasher>,
    ts_enum_owner_stack: Vec<SymbolId>,

    /// What the next `binding_identifier` will declare: its flags,
    /// redeclaration excludes, and destination scope. Valid inside an
    /// enter hook on a `binding_identifier`.
    pub(crate) pending: PendingBinding,
    /// Whether the next `binding_identifier` is the directly-exported
    /// name of an `export` declaration.
    pub(crate) export_state: ExportState,
    // true inside an ambient (`declare`) context
    ambient: bool,
}

#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
pub(crate) enum ExportState {
    #[default]
    None,
    Named,
    Default,
}

impl ExportState {
    fn is_exported(self) -> bool {
        !matches!(self, Self::None)
    }

    fn is_default(self) -> bool {
        matches!(self, Self::Default)
    }

    pub(crate) fn is_named(self) -> bool {
        matches!(self, Self::Named)
    }
}

/// The declaration context for the next `binding_identifier`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PendingBinding {
    pub flags: SymbolFlags,
    pub excludes: SymbolFlags,
    pub scope: ScopeId,
}

#[derive(Clone, Copy)]
struct PendingDeclaration {
    name: AstWtf8,
    node: NodeId,
    binding: PendingBinding,
}

#[derive(Clone, Copy)]
enum DeclarationDestination {
    Scope,
    TsTypeParameter {
        owner: SymbolId,
    },
    TsMember {
        owner: SymbolId,
        is_enum: bool,
        // Synthetic qualified-name members have no lexical binding scope.
        // Ordinary namespace and enum members retain their body scope on the
        // declaration occurrence.
        body_scope: Option<ScopeId>,
        // Global augmentations are canonical members and global bindings at
        // the same time. Their container and root scope therefore share a
        // symbol instead of adding a root lookup overlay.
        projection_scope: Option<ScopeId>,
    },
}

#[derive(Clone, Copy)]
pub(crate) struct PreparedDeclaration {
    declaration: PendingDeclaration,
    destination: DeclarationDestination,
    // Keep the body-local and canonical member candidates separate. They can
    // legally occupy disjoint TypeScript declaration spaces under one name.
    local: Option<SymbolId>,
    shared: Option<SymbolId>,
    // The symbol that receives this declaration after conflict checking.
    existing: Option<SymbolId>,
}

#[derive(Clone, Copy)]
pub(crate) struct DeclarationConflictCandidate {
    pub(crate) symbol: SymbolId,
    kind: DeclarationConflictKind,
}

#[derive(Clone, Copy)]
enum DeclarationConflictKind {
    Symbol,
    // A private lexical declaration in a namespace body only conflicts with
    // the canonical member contributions declared in that same body.
    Scope(ScopeId),
}

impl PreparedDeclaration {
    pub(crate) fn name(self) -> AstWtf8 {
        self.declaration.name
    }

    pub(crate) fn node(self) -> NodeId {
        self.declaration.node
    }

    pub(crate) fn target(self) -> ScopeId {
        self.declaration.binding.scope
    }

    pub(crate) fn flags(self) -> SymbolFlags {
        self.declaration.binding.flags
    }

    pub(crate) fn excludes(self) -> SymbolFlags {
        self.declaration.binding.excludes
    }

    pub(crate) fn conflict_candidates(self) -> impl Iterator<Item = DeclarationConflictCandidate> {
        let local = self.local.map(|symbol| DeclarationConflictCandidate {
            symbol,
            kind: DeclarationConflictKind::Symbol,
        });
        let distinct_shared = self.shared.filter(|&shared| Some(shared) != self.local);
        let shared_scope = matches!(self.destination, DeclarationDestination::Scope)
            .then_some(self.declaration.binding.scope);
        let shared = distinct_shared.map(|symbol| DeclarationConflictCandidate {
            symbol,
            kind: shared_scope.map_or(
                DeclarationConflictKind::Symbol,
                DeclarationConflictKind::Scope,
            ),
        });
        local.into_iter().chain(shared)
    }
}

impl Default for PendingBinding {
    fn default() -> Self {
        Self {
            flags: SymbolFlags::NONE,
            excludes: SymbolFlags::NONE,
            scope: ScopeId::ROOT,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct SavedContext {
    pending: PendingBinding,
    export_state: ExportState,
    ambient: bool,
}

// Keep a cheap prefilter for enum receivers. A collision adds a candidate
// to check after binding. A forward reference uses the ordinary walk.
#[inline]
fn enum_name_bit(ast: &Ast<'_>, name: AstUtf8) -> u64 {
    let first = ast
        .get_utf8(name)
        .as_bytes()
        .first()
        .copied()
        .unwrap_or_default();
    1u64.wrapping_shl(name.len().wrapping_add(u32::from(first)))
}

impl<'a> SymbolTracker<'a> {
    pub fn init(tree: &Ast<'a>) -> Self {
        let allocator = tree.allocator();
        let nodes = tree.node_count();
        let mut node_semantic = ArenaIndexVec::with_capacity_in(nodes, allocator);
        node_semantic.resize(nodes, NodeSemanticId::NONE);
        let symbol_cap = (nodes / 12).max(4).min(nodes);
        let ref_cap = (nodes / 4).max(4).min(nodes);
        let scope_cap = (nodes / 16).max(2);
        Self {
            allocator,
            internal_names: crate::InternalNames::new_in(allocator),
            symbols: SymbolTable::with_capacity_in(symbol_cap, allocator),
            symbol_links: SymbolLinks::new_in(allocator),
            references: ReferenceTable::with_capacity_in(ref_cap, allocator),
            jsx_usages: ArenaVec::new_in(allocator),
            declarations: ArenaIndexVec::with_capacity_in(symbol_cap, allocator),
            redeclarations: Redeclarations::new_in(allocator),
            node_semantic,
            scope_maps: ArenaIndexVec::with_capacity_in(scope_cap, allocator),
            hoisting_variables: HoistingVariables::new_in(allocator),
            annex_b_functions: ArenaVec::new_in(allocator),
            ts_type_parameter_owners: ArenaHashMap::new_in(allocator),
            ts_type_parameters: ArenaHashMap::new_in(allocator),
            ts_namespace_members: ArenaHashMap::new_in(allocator),
            ts_enum_members: ArenaHashMap::new_in(allocator),
            ts_const_enum_names: 0,
            ts_static_reads: Vec::new(),
            ts_global_owner: None,
            ts_containers: ArenaVec::new_in(allocator),
            ts_scope_containers: ArenaHashMap::new_in(allocator),
            ts_namespace_export_aliases: ArenaVec::new_in(allocator),
            ts_import_equals_targets: ArenaVec::new_in(allocator),
            ts_container_stack: Vec::new(),
            ts_module_instance_scratch: HashMap::with_hasher(FxBuildHasher),
            ts_enum_owner_stack: Vec::new(),
            pending: PendingBinding::default(),
            export_state: ExportState::None,
            // A declaration file is ambient in its entirety.
            ambient: tree.lang() == swc_next_ecma_ast::Lang::Dts,
        }
    }

    pub fn enter_export_named_declaration(
        &mut self,
        tree: &Ast<'a>,
        declaration: ExportNamedDeclaration,
    ) {
        // The declaration form always exports its binding, even when
        // `export_kind` is type. The pure re-export form has no inner
        // binding and remains dependent on its export kind.
        if declaration.declaration(tree).is_some()
            || declaration.export_kind(tree) != ImportOrExportKind::Type
        {
            self.export_state = ExportState::Named;
        }
    }

    pub fn enter_export_default_declaration(&mut self) {
        self.export_state = ExportState::Default;
    }

    pub fn exit_export_declaration(&mut self) {
        self.export_state = ExportState::None;
    }

    #[inline]
    pub fn enter_variable_declaration(
        &mut self,
        tree: &Ast<'a>,
        declaration: VariableDeclaration,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
    ) -> SavedContext {
        let saved = self.save_context();
        let kind = declaration.kind(tree);
        self.pending = match kind {
            VariableKind::Var => {
                let target = *scope.hoist_target(current_scope);
                let mut excludes = Excludes::FUNCTION_SCOPED_VAR;
                // JS permits var/function merges in hoist scopes, except modules.
                if !tree.is_ts() && scope.get(target).kind != ScopeKind::Module {
                    excludes.remove(SymbolFlags::FUNCTION);
                }
                PendingBinding {
                    flags: SymbolFlags::FUNCTION_SCOPED_VAR.with(
                        SymbolFlags::AMBIENT,
                        declaration.declare(tree) || self.ambient,
                    ),
                    excludes,
                    scope: target,
                }
            }
            VariableKind::Const | VariableKind::Using | VariableKind::AwaitUsing => {
                PendingBinding {
                    flags: (SymbolFlags::BLOCK_SCOPED_VAR | SymbolFlags::CONST_VAR).with(
                        SymbolFlags::AMBIENT,
                        declaration.declare(tree) || self.ambient,
                    ),
                    excludes: Excludes::BLOCK_SCOPED_VAR,
                    scope: current_scope,
                }
            }
            VariableKind::Let => PendingBinding {
                flags: SymbolFlags::BLOCK_SCOPED_VAR.with(
                    SymbolFlags::AMBIENT,
                    declaration.declare(tree) || self.ambient,
                ),
                excludes: Excludes::BLOCK_SCOPED_VAR,
                scope: current_scope,
            },
        };
        saved
    }

    #[inline]
    pub fn enter_function(
        &mut self,
        tree: &Ast<'a>,
        function: Function,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
        annex_b_if_body: bool,
    ) -> SavedContext {
        let saved = self.save_context();
        let is_declaration = function.function_type(tree) == FunctionType::FunctionDeclaration;
        let enclosing = scope
            .get(current_scope)
            .parent
            .expect("a function scope has an enclosing scope");
        // Declaration placement follows the enclosing code, independently
        // of a "use strict" directive in the function's own body.
        let strict = scope.get(enclosing).flags.contains(ScopeFlags::STRICT);
        let ordinary = !function.generator(tree) && !function.r#async(tree);
        // Preserve the branch-local binding without allocating an implicit
        // block. Like an expression name, it is distinct from parameters,
        // body declarations and same-named declarations in the outer scope.
        let branch_local = annex_b_if_body && !strict && ordinary;
        let target = if is_declaration && !branch_local {
            enclosing
        } else {
            current_scope
        };

        let target_kind = scope.get(target).kind;
        let annex_b_block_function = is_declaration
            && (target_kind == ScopeKind::Block || branch_local)
            && !strict
            && ordinary;
        if annex_b_block_function
            && !self.ambient
            && let Some(name) = function.id(tree)
        {
            self.annex_b_functions.push(AnnexBFunction {
                name,
                scope: enclosing,
            });
        }
        let hoist_scope = target_kind.is_hoist_target() && target_kind != ScopeKind::Module;
        // TS signatures merge with implementations. Duplicate implementations
        // follow the same hoist-scope and Annex B rules as JavaScript.
        self.pending = PendingBinding {
            flags: (SymbolFlags::FUNCTION | SymbolFlags::FUNCTION_IMPLEMENTATION)
                .with(SymbolFlags::FUNCTION_EXPRESSION, !is_declaration)
                .with(SymbolFlags::ANNEX_B_IF_FUNCTION, branch_local)
                .with(SymbolFlags::NON_ANNEX_B_FUNCTION, !ordinary)
                .with(SymbolFlags::AMBIENT, self.ambient),
            excludes: Excludes::FUNCTION
                .with(SymbolFlags::CLASS, !tree.is_ts())
                .with(
                    SymbolFlags::FUNCTION_SCOPED_VAR,
                    tree.is_ts() || !hoist_scope,
                )
                .with(
                    SymbolFlags::FUNCTION_IMPLEMENTATION,
                    !hoist_scope && !annex_b_block_function,
                )
                .with(SymbolFlags::NON_ANNEX_B_FUNCTION, annex_b_block_function),
            scope: target,
        };
        // Expression names are local.
        if !is_declaration {
            self.export_state = ExportState::None;
        }
        saved
    }

    pub fn enter_ts_function(
        &mut self,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
    ) -> SavedContext {
        let saved = self.save_context();
        let target = scope
            .get(current_scope)
            .parent
            .expect("a TypeScript function scope has a parent");
        self.pending = PendingBinding {
            flags: SymbolFlags::FUNCTION | SymbolFlags::AMBIENT,
            excludes: Excludes::FUNCTION,
            scope: target,
        };
        saved
    }

    pub fn enter_class(
        &mut self,
        tree: &Ast<'a>,
        class: Class,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
    ) -> SavedContext {
        let saved = self.save_context();
        let is_declaration = class.class_type(tree) == ClassType::ClassDeclaration;
        self.pending = PendingBinding {
            flags: SymbolFlags::CLASS
                .with(SymbolFlags::CLASS_EXPRESSION, !is_declaration)
                .with(SymbolFlags::AMBIENT, class.declare(tree) || self.ambient),
            excludes: if tree.is_ts() {
                Excludes::CLASS
            } else {
                Excludes::JS_CLASS
            },
            scope: if is_declaration {
                scope
                    .get(current_scope)
                    .parent
                    .expect("a class declaration scope has a parent")
            } else {
                current_scope
            },
        };
        // Expression names are local.
        if !is_declaration {
            self.export_state = ExportState::None;
        }
        saved
    }

    #[inline]
    pub fn enter_formal_parameters(&mut self, current_scope: ScopeId) -> SavedContext {
        let saved = self.save_context();
        self.pending = PendingBinding {
            flags: (SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::PARAMETER).with(
                SymbolFlags::AMBIENT,
                self.pending.flags.contains(SymbolFlags::AMBIENT),
            ),
            excludes: Excludes::PARAMETER,
            scope: current_scope,
        };
        self.export_state = ExportState::None;
        saved
    }

    /// Restores the context to what it was before the matching enter.
    #[inline]
    pub fn exit_formal_parameters(&mut self, saved: SavedContext) {
        self.pending = saved.pending;
        self.ambient = saved.ambient;
    }

    #[inline]
    pub(crate) fn enter_js_pattern_binding(
        &mut self,
        flags: SymbolFlags,
        excludes: SymbolFlags,
        scope: ScopeId,
    ) -> SavedContext {
        let saved = self.save_context();
        self.pending = PendingBinding {
            flags,
            excludes,
            scope,
        };
        saved
    }

    #[inline]
    pub fn enter_arrow_function_expression(&mut self) -> ExportState {
        std::mem::take(&mut self.export_state)
    }

    #[inline]
    pub fn exit_arrow_function_expression(&mut self, saved: ExportState) {
        debug_assert_eq!(self.export_state, ExportState::None);
        self.export_state = saved;
    }

    // Members are not the exported binding.
    #[inline]
    pub fn enter_class_body(&mut self) {
        self.export_state = ExportState::None;
    }

    pub fn enter_ts_module_block(&mut self, current_scope: ScopeId) {
        self.export_state = ExportState::None;
        let context = self
            .ts_container_stack
            .last_mut()
            .expect("a TypeScript module block has a context");
        let TsContainerContext::Member {
            containers,
            body_scope,
            ..
        } = context
        else {
            return;
        };
        *body_scope = Some(current_scope);
        let containers = *containers;
        self.record_ts_scope_containers(current_scope, containers);
    }

    pub fn enter_ts_enum_body(&mut self, current_scope: ScopeId) {
        self.export_state = ExportState::None;
        let owner = *self
            .ts_enum_owner_stack
            .last()
            .expect("an enum body has an owner");
        let start = self.ts_containers.len();
        self.ts_containers.push(TsContainer {
            owner,
            is_enum: true,
        });
        self.record_ts_scope_containers(
            current_scope,
            Range {
                start: start as u32,
                len: 1,
            },
        );
    }

    pub fn enter_ts_enum_members(&mut self, owner: SymbolId) {
        self.ts_enum_owner_stack.push(owner);
    }

    pub fn exit_ts_enum_members(&mut self, owner: SymbolId) {
        let exited = self.ts_enum_owner_stack.pop();
        debug_assert_eq!(exited, Some(owner));
    }

    pub fn enter_ts_module_body(
        &mut self,
        tree: &Ast<'a>,
        declaration: TsModuleDeclaration,
        scopes: &mut ScopeTable<'a>,
        current_scope: &mut ScopeId,
        scope_flags: ScopeFlags,
    ) -> Vec<PreparedDeclaration> {
        let name = declaration.id(tree);
        let (declarations, containers) =
            self.prepare_ts_module_containers(tree, name, scopes, current_scope, scope_flags);
        let body = declaration.body(tree).map(|body| body.node_id());
        let context = if containers.len == 0 {
            TsContainerContext::UnsupportedExternalModule { body }
        } else {
            // The body's own owner precedes qualified-name ancestors.
            let owner = self.ts_containers[containers.start as usize].owner;
            TsContainerContext::Member {
                owner,
                containers,
                projection_scope: None,
                body,
                body_scope: None,
                implicit_exports: self.ambient
                    && !ts_module_has_export_declarations(tree, declaration.body(tree)),
            }
        };
        self.ts_container_stack.push(context);
        declarations
    }

    pub fn exit_ts_module_body(&mut self) {
        self.ts_container_stack
            .pop()
            .expect("a TypeScript module body owner exists");
    }

    pub fn enter_import_declaration(
        &mut self,
        tree: &Ast<'a>,
        declaration: ImportDeclaration,
        current_scope: ScopeId,
    ) -> SavedContext {
        let saved = self.save_context();
        self.pending = import_pending(declaration.import_kind(tree), current_scope);
        saved
    }

    pub fn enter_ts_import_equals_declaration(
        &mut self,
        import_kind: ImportOrExportKind,
        current_scope: ScopeId,
    ) -> SavedContext {
        let saved = self.save_context();
        self.pending = import_pending(import_kind, current_scope);
        self.pending.flags |= SymbolFlags::IMPORT_EQUALS;
        saved
    }

    pub fn enter_import_specifier(
        &mut self,
        tree: &Ast,
        specifier: ImportSpecifier,
    ) -> SavedContext {
        let saved = self.save_context();
        if specifier.import_kind(tree) == ImportOrExportKind::Type {
            self.pending.flags = SymbolFlags::TYPE_IMPORT;
            self.pending.excludes = Excludes::IMPORT_BINDING;
        }
        saved
    }

    #[inline]
    pub fn enter_catch_clause(&mut self, current_scope: ScopeId) -> SavedContext {
        let saved = self.save_context();
        self.pending = PendingBinding {
            flags: SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::CATCH_VAR,
            excludes: Excludes::CATCH_VAR,
            scope: current_scope,
        };
        saved
    }

    pub fn enter_ts_interface_declaration(
        &mut self,
        tree: &Ast<'a>,
        declaration: TsInterfaceDeclaration,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
    ) -> SavedContext {
        // The id binds in the surrounding scope. Type-parameter and
        // body bindings live in a scope pushed by the builder.
        let saved = self.save_context();
        self.pending = PendingBinding {
            flags: SymbolFlags::INTERFACE.with(
                SymbolFlags::AMBIENT,
                declaration.declare(tree) || self.ambient,
            ),
            excludes: Excludes::INTERFACE,
            scope: scope
                .get(current_scope)
                .parent
                .expect("an interface scope has a parent"),
        };
        saved
    }

    pub fn enter_ts_type_alias_declaration(
        &mut self,
        tree: &Ast<'a>,
        declaration: TsTypeAliasDeclaration,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
    ) -> SavedContext {
        let saved = self.save_context();
        self.pending = PendingBinding {
            flags: SymbolFlags::TYPE_ALIAS.with(
                SymbolFlags::AMBIENT,
                declaration.declare(tree) || self.ambient,
            ),
            excludes: Excludes::TYPE_ALIAS,
            scope: scope
                .get(current_scope)
                .parent
                .expect("a type alias scope has a parent"),
        };
        saved
    }

    pub fn enter_ts_enum_declaration(
        &mut self,
        tree: &Ast<'a>,
        declaration: TsEnumDeclaration,
        current_scope: ScopeId,
    ) -> SavedContext {
        let saved = self.save_context();
        let (flags, excludes) = if declaration.is_const(tree) {
            self.ts_const_enum_names |= enum_name_bit(tree, declaration.id(tree).name(tree));
            (SymbolFlags::CONST_ENUM, Excludes::CONST_ENUM)
        } else {
            (SymbolFlags::REGULAR_ENUM, Excludes::REGULAR_ENUM)
        };
        self.pending = PendingBinding {
            flags: flags.with(
                SymbolFlags::AMBIENT,
                declaration.declare(tree) || self.ambient,
            ),
            excludes,
            scope: current_scope,
        };
        saved
    }

    pub fn enter_ts_module_declaration(
        &mut self,
        tree: &Ast<'a>,
        declaration: TsModuleDeclaration,
        current_scope: ScopeId,
    ) -> SavedContext {
        let saved = self.save_context();
        if matches!(
            tree.ts_module_name_data(declaration.id(tree)),
            TsModuleNameData::StringLiteral(_)
        ) {
            if declaration.declare(tree) {
                self.ambient = true;
            }
            return saved;
        }
        let state = ts_module_instance_state(
            tree,
            declaration,
            &self.ts_container_stack,
            &mut self.ts_module_instance_scratch,
        );
        let instantiated = state != TsModuleInstanceState::NonInstantiated;
        let mut flags = SymbolFlags::NAMESPACE_MODULE.with(SymbolFlags::VALUE_MODULE, instantiated);
        flags.set(
            SymbolFlags::CONST_ENUM_ONLY_MODULE,
            state == TsModuleInstanceState::ConstEnumOnly,
        );
        self.pending = PendingBinding {
            flags: flags.with(
                SymbolFlags::AMBIENT,
                declaration.declare(tree) || self.ambient,
            ),
            excludes: if instantiated {
                Excludes::VALUE_MODULE
            } else {
                Excludes::NAMESPACE_MODULE
            },
            scope: current_scope,
        };
        // `declare` makes the whole body ambient.
        if declaration.declare(tree) {
            self.ambient = true;
        }
        saved
    }

    pub fn enter_ts_global_declaration(
        &mut self,
        tree: &Ast<'a>,
        declaration: TsGlobalDeclaration,
    ) -> SavedContext {
        let saved = self.save_context();
        let identifier = declaration.id(tree);
        let existing = self.ts_global_owner;
        let (owner, _) = self.declare_symbol(
            tree,
            PendingDeclaration {
                name: identifier.name(tree).into(),
                node: identifier.node_id(),
                binding: PendingBinding {
                    flags: SymbolFlags::NAMESPACE_MODULE | SymbolFlags::AMBIENT,
                    excludes: Excludes::NAMESPACE_MODULE,
                    scope: ScopeId::ROOT,
                },
            },
            existing,
            true,
        );
        let containers = self.append_ts_namespace_containers([owner]);
        if existing.is_none() {
            self.ts_global_owner = Some(owner);
        }
        self.ambient = true;
        self.ts_container_stack.push(TsContainerContext::Member {
            owner,
            containers,
            projection_scope: Some(ScopeId::ROOT),
            body: Some(declaration.body(tree).node_id()),
            body_scope: None,
            implicit_exports: true,
        });
        saved
    }

    pub fn exit_ts_global_declaration(&mut self, saved: SavedContext) {
        self.ts_container_stack
            .pop()
            .expect("a TypeScript global body context exists");
        self.restore_context(saved);
    }

    pub fn enter_ts_type_parameter(
        &mut self,
        tree: &Ast<'a>,
        in_infer_type: bool,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
    ) -> SavedContext {
        // `TsTypeParameter` wraps `<T>` and `infer U`.
        let saved = self.save_context();
        // `infer` declares in the enclosing conditional scope so the
        // true branch sees it, even from inside a signature type.
        let target = if in_infer_type {
            infer_owner(scope, current_scope)
        } else if scope.get(current_scope).kind == ScopeKind::TsTypeParameters {
            scope
                .get(current_scope)
                .parent
                .expect("type parameters have an owning declaration scope")
        } else {
            current_scope
        };
        self.pending = PendingBinding {
            flags: SymbolFlags::TYPE_PARAMETER,
            excludes: Excludes::TYPE_PARAMETER,
            scope: target,
        };
        // TS7 stores class/interface parameters in the merged owner's Members,
        // but only exposes parameters declared by the current occurrence. Keep
        // that identity index separate from both lexical scopes and exports.
        let owner = match tree.kind_data(scope.get(target).node) {
            NodeKindData::Class(class) if class.class_type(tree) == ClassType::ClassDeclaration => {
                class
                    .id(tree)
                    .and_then(|id| self.symbol_of_node(id.node_id()))
            }
            NodeKindData::TsInterfaceDeclaration(interface) => {
                self.symbol_of_node(interface.id(tree).node_id())
            }
            _ => None,
        };
        if let Some(owner) = owner {
            self.ts_type_parameter_owners.insert(target, owner);
        }
        self.export_state = ExportState::None;
        saved
    }

    pub fn enter_ts_mapped_type(
        &mut self,
        in_infer_type: bool,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
    ) -> SavedContext {
        // Mapped type keys `[K in T]` are bare binding identifiers, so the
        // same pending context as a type parameter applies.
        let saved = self.save_context();
        let target = if in_infer_type {
            infer_owner(scope, current_scope)
        } else {
            current_scope
        };
        self.pending = PendingBinding {
            flags: SymbolFlags::TYPE_PARAMETER,
            excludes: Excludes::TYPE_PARAMETER,
            scope: target,
        };
        self.export_state = ExportState::None;
        saved
    }

    pub fn enter_ts_function_type(&mut self, current_scope: ScopeId) -> SavedContext {
        self.enter_signature_type(current_scope)
    }

    pub fn enter_ts_constructor_type(&mut self, current_scope: ScopeId) -> SavedContext {
        self.enter_signature_type(current_scope)
    }

    pub fn enter_ts_method_signature(&mut self, current_scope: ScopeId) -> SavedContext {
        self.enter_signature_type(current_scope)
    }

    pub fn enter_ts_call_signature_declaration(&mut self, current_scope: ScopeId) -> SavedContext {
        self.enter_signature_type(current_scope)
    }

    pub fn enter_ts_construct_signature_declaration(
        &mut self,
        current_scope: ScopeId,
    ) -> SavedContext {
        self.enter_signature_type(current_scope)
    }

    pub fn enter_ts_index_signature(&mut self, current_scope: ScopeId) -> SavedContext {
        self.enter_signature_type(current_scope)
    }

    fn enter_signature_type(&mut self, current_scope: ScopeId) -> SavedContext {
        // Erasure does not remove signature parameters from the value namespace.
        // FormalParameters uses the same role; index signatures bind directly.
        let saved = self.save_context();
        self.pending = PendingBinding {
            flags: SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::PARAMETER,
            excludes: Excludes::PARAMETER,
            scope: current_scope,
        };
        self.export_state = ExportState::None;
        saved
    }

    #[inline]
    pub(crate) fn save_context(&self) -> SavedContext {
        SavedContext {
            pending: self.pending,
            export_state: self.export_state,
            ambient: self.ambient,
        }
    }

    #[inline]
    pub(crate) fn restore_context(&mut self, saved: SavedContext) {
        self.pending = saved.pending;
        self.export_state = saved.export_state;
        self.ambient = saved.ambient;
    }

    #[inline(always)]
    pub(crate) fn prepare_declaration(
        &self,
        tree: &Ast<'a>,
        name: AstWtf8,
        node: NodeId,
    ) -> PreparedDeclaration {
        let name_text = tree.get_wtf8(name).as_bytes();
        let local = self
            .own_binding(self.pending.scope, name_text)
            .filter(|&symbol| {
                !self
                    .symbols
                    .flags(symbol)
                    .intersects(SymbolFlags::INTERNAL_NAME)
            });
        let (destination, shared, existing) = if let Some(owner) =
            self.pending_type_parameter_owner()
        {
            let shared = self
                .ts_type_parameters
                .get(&owner)
                .and_then(|parameters| parameters.get(name_text));
            (
                DeclarationDestination::TsTypeParameter { owner },
                shared,
                local.or(shared),
            )
        } else if let Some((owner, projection_scope)) = self.pending_ts_namespace_destination() {
            let mut shared = self.ts_container_member(owner, name_text);
            if shared.is_none()
                && let Some(scope) = projection_scope
            {
                shared = self.binding(scope, name_text);
            }
            (
                DeclarationDestination::TsMember {
                    owner,
                    is_enum: false,
                    body_scope: Some(self.pending.scope),
                    projection_scope,
                },
                shared,
                shared,
            )
        } else {
            let shared = self.current_ts_body_member(self.pending.scope, name_text);
            (DeclarationDestination::Scope, shared, local)
        };

        let mut flags = self.pending.flags;
        let exported = self.export_state.is_exported()
            || matches!(destination, DeclarationDestination::TsMember { .. });
        flags.set(SymbolFlags::EXPORTED, exported);
        flags.set(SymbolFlags::IS_DEFAULT, self.export_state.is_default());
        let declaration = PendingDeclaration {
            name,
            node,
            binding: PendingBinding {
                flags,
                ..self.pending
            },
        };
        PreparedDeclaration {
            declaration,
            destination,
            local,
            shared,
            existing,
        }
    }

    pub fn declare_binding_identifier(
        &mut self,
        tree: &Ast<'a>,
        identifier: BindingIdentifier,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
    ) {
        let Some((node, name)) = self.binding_identifier_declaration(tree, identifier, scope)
        else {
            return;
        };
        let declaration_id = self.declare(tree, name.into(), node);
        self.finish_binding_identifier(tree, name, declaration_id, scope, current_scope);
    }

    #[inline]
    pub(crate) fn record_annex_b_function(&mut self, name: BindingIdentifier, scope: ScopeId) {
        self.annex_b_functions.push(AnnexBFunction { name, scope });
    }

    #[inline]
    pub(crate) fn declare_js_simple_binding(
        &mut self,
        tree: &Ast<'a>,
        identifier: BindingIdentifier,
        target: ScopeId,
        flags: SymbolFlags,
        excludes: SymbolFlags,
    ) -> DeclarationId {
        let node = identifier.node_id();
        debug_assert!(!tree.is_ts());
        debug_assert!(node.index() < tree.node_count());
        debug_assert!(!flags.intersects(SymbolFlags::INTERNAL_NAME));
        let name = identifier.name(tree);
        let name_text = tree.get_utf8(name).as_bytes();
        let declaration_id = self.declarations.next_idx();
        let bindings = &mut self.scope_maps[target];
        let query = NameQuery::new(name_text);
        let id = match bindings.entry_with_query(query) {
            swc_next_allocator::hash_table::Entry::Vacant(vacant) => {
                let new_id = self.symbols.next_idx();
                self.symbols.push(flags, declaration_id, name.into());
                vacant.insert(query.into_entry(name_text, new_id));
                new_id
            }
            swc_next_allocator::hash_table::Entry::Occupied(mut entry) => declare_occupied_binding(
                &mut self.symbols,
                &mut self.redeclarations,
                self.allocator,
                entry.get_mut().symbol_mut(),
                declaration_id,
                flags,
                excludes,
            ),
        };
        self.declarations.push(Declaration {
            node,
            symbol: id,
            scope: target,
            flags,
        });
        self.node_semantic[node] = NodeSemanticId::from_symbol(id);
        declaration_id
    }

    #[inline]
    pub fn declare_js_binding_identifier(
        &mut self,
        tree: &Ast<'a>,
        identifier: BindingIdentifier,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
    ) {
        debug_assert!(!tree.is_ts());
        debug_assert_eq!(self.scope_maps.len(), scope.len());
        if self.pending.flags.is_empty() {
            return;
        }
        let node = identifier.node_id();
        let name = identifier.name(tree);
        let declaration_id = self.declare_scope_binding(tree, name.into(), node);
        if self.pending.flags.is_hoisting_var() && current_scope != self.pending.scope {
            self.record_hoisting_var(tree, name, declaration_id, scope, current_scope);
        }
    }

    pub(crate) fn declare_prepared_binding_identifier(
        &mut self,
        tree: &Ast<'a>,
        identifier: BindingIdentifier,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
        prepared: PreparedDeclaration,
    ) {
        let Some((node, name)) = self.binding_identifier_declaration(tree, identifier, scope)
        else {
            return;
        };
        debug_assert_eq!(prepared.node(), node);
        debug_assert_eq!(prepared.name(), name.into());
        let declaration_id = self.declare_prepared(tree, prepared);
        self.finish_binding_identifier(tree, name, declaration_id, scope, current_scope);
    }

    pub(crate) fn prepare_ts_enum_member(
        &mut self,
        tree: &Ast<'a>,
        member: TsEnumMember,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
    ) -> Option<PreparedDeclaration> {
        self.sync_scope_maps_from(scope);
        // Members are lexically visible inside the enum body:
        //
        //   enum E { a, b = a }
        //   //              ^ resolves to the member
        //
        // Member names are not BindingIdentifiers, so they declare here.
        // Literal computed names denote the same member as their unwrapped
        // string or no-substitution template form.
        let member_name = member.id(tree).node_id();
        let name = text_member_name(tree, member_name, false)?;
        let owner = *self
            .ts_enum_owner_stack
            .last()
            .expect("an enum member has an owner");
        let flags = SymbolFlags::ENUM_MEMBER.with(SymbolFlags::AMBIENT, self.in_ambient_context());
        let name_text = tree.get_wtf8(name).as_bytes();
        let shared = self.ts_container_member(owner, name_text);
        let local = self.own_binding(current_scope, name_text);
        let prepared = PreparedDeclaration {
            declaration: PendingDeclaration {
                name,
                node: member.node_id(),
                binding: PendingBinding {
                    flags,
                    excludes: Excludes::ENUM_MEMBER,
                    scope: current_scope,
                },
            },
            destination: DeclarationDestination::TsMember {
                owner,
                is_enum: true,
                body_scope: Some(current_scope),
                projection_scope: None,
            },
            local,
            shared,
            existing: shared,
        };
        Some(prepared)
    }

    pub(crate) fn declare_prepared_ts_enum_member(
        &mut self,
        tree: &Ast<'a>,
        prepared: PreparedDeclaration,
    ) {
        debug_assert!(prepared.flags().contains(SymbolFlags::ENUM_MEMBER));
        self.declare_prepared(tree, prepared);
    }

    /// Declares the pending binding for `name` at `node`. A compatible
    /// existing binding is merged. On conflict, its flags remain unchanged
    /// because the caller reports the diagnostic. Every node is still stored
    /// as a declaration for error recovery.
    // Keep map-entry temporaries out of the visitor shared with syntax checking.
    #[inline(never)]
    pub fn declare(&mut self, tree: &Ast<'a>, name: AstWtf8, node: NodeId) -> DeclarationId {
        debug_assert!(node.index() < tree.node_count());

        if self.ts_container_stack.is_empty() && self.pending_type_parameter_owner().is_none() {
            return self.declare_scope_binding(tree, name, node);
        }

        self.declare_ts_context_binding(tree, name, node)
    }

    #[inline]
    fn declare_scope_binding(
        &mut self,
        tree: &Ast<'a>,
        name: AstWtf8,
        node: NodeId,
    ) -> DeclarationId {
        debug_assert!(node.index() < tree.node_count());
        let name_text = tree.get_wtf8(name).as_bytes();
        let target = self.pending.scope;
        let mut declaration_flags = self.pending.flags;
        declaration_flags.set(SymbolFlags::EXPORTED, self.export_state.is_exported());
        declaration_flags.set(SymbolFlags::IS_DEFAULT, self.export_state.is_default());
        let declaration_id = self.declarations.next_idx();
        let bindings = &mut self.scope_maps[target];
        let query = NameQuery::new(name_text);
        let id = match bindings.entry_with_query(query) {
            swc_next_allocator::hash_table::Entry::Vacant(vacant) => {
                let new_id = self.symbols.next_idx();
                self.symbols.push(declaration_flags, declaration_id, name);
                vacant.insert(query.into_entry(name_text, new_id));
                new_id
            }
            swc_next_allocator::hash_table::Entry::Occupied(mut entry) => declare_occupied_binding(
                &mut self.symbols,
                &mut self.redeclarations,
                self.allocator,
                entry.get_mut().symbol_mut(),
                declaration_id,
                declaration_flags,
                self.pending.excludes,
            ),
        };
        self.declarations.push(Declaration {
            node,
            symbol: id,
            scope: target,
            flags: declaration_flags,
        });
        if declaration_flags.intersects(SymbolFlags::INTERNAL_NAME) {
            self.record_internal_name(id);
        }
        self.node_semantic[node] = NodeSemanticId::from_symbol(id);
        declaration_id
    }

    fn record_ts_scope_containers(&mut self, scope: ScopeId, containers: Range) {
        let prev = self.ts_scope_containers.insert(scope, containers);
        debug_assert!(prev.is_none());
    }

    fn append_ts_namespace_containers(
        &mut self,
        owners: impl IntoIterator<Item = SymbolId>,
    ) -> Range {
        let start = self.ts_containers.len();
        for owner in owners {
            self.ts_containers.push(TsContainer {
                owner,
                is_enum: false,
            });
        }
        Range {
            start: start as u32,
            len: (self.ts_containers.len() - start) as u32,
        }
    }

    #[inline(always)]
    fn pending_ts_namespace_destination(&self) -> Option<(SymbolId, Option<ScopeId>)> {
        let TsContainerContext::Member {
            owner,
            projection_scope,
            body_scope,
            implicit_exports,
            ..
        } = *self.ts_container_stack.last()?
        else {
            return None;
        };
        let implicitly_exported = implicit_exports
            && body_scope == Some(self.pending.scope)
            && !self.pending.flags.intersects(SymbolFlags::ANY_IMPORT);
        (self.export_state.is_exported() || implicitly_exported)
            .then_some((owner, projection_scope))
    }

    #[inline(always)]
    fn current_ts_body_member(&self, scope: ScopeId, name: &[u8]) -> Option<SymbolId> {
        let TsContainerContext::Member {
            owner, body_scope, ..
        } = *self.ts_container_stack.last()?
        else {
            return None;
        };
        if body_scope != Some(scope) {
            return None;
        }
        let member = self
            .ts_namespace_members
            .get(&owner)
            .and_then(|members| members.get(name))?;
        self.symbol_declared_in_scope(member, scope)
            .then_some(member)
    }

    #[inline(always)]
    fn prepare_ts_module_containers(
        &mut self,
        tree: &Ast<'a>,
        name: TsModuleName,
        scopes: &mut ScopeTable<'a>,
        current_scope: &mut ScopeId,
        scope_flags: ScopeFlags,
    ) -> (Vec<PreparedDeclaration>, Range) {
        match tree.ts_module_name_data(name) {
            TsModuleNameData::BindingIdentifier(identifier) => {
                let owner = self.node_semantic[identifier.node_id()].symbol();
                let containers = owner.map_or_else(Range::default, |owner| {
                    self.append_ts_namespace_containers([owner])
                });
                (Vec::new(), containers)
            }
            TsModuleNameData::StringLiteral(_) => (Vec::new(), Range::default()),
            TsModuleNameData::TsQualifiedName(qualified) => {
                let mut members = Vec::new();
                let Some(root) = collect_ts_module_path(tree, qualified, &mut members) else {
                    return (Vec::new(), Range::default());
                };
                let Some(mut owner) = self.node_semantic[root].symbol() else {
                    return (Vec::new(), Range::default());
                };
                let mut owners = Vec::with_capacity(members.len() + 1);
                owners.push(owner);
                let mut declarations = Vec::new();
                for (name, node, scope_node) in members {
                    let parent = owner;
                    let member_scope = scopes.push_scope(
                        *current_scope,
                        ScopeKind::TsModule,
                        scope_node,
                        scope_flags,
                    );
                    *current_scope = member_scope;
                    self.record_scope(scope_node, member_scope);
                    let mut flags = self.pending.flags;
                    flags.insert(SymbolFlags::EXPORTED);
                    let declaration = PendingDeclaration {
                        name,
                        node,
                        binding: PendingBinding {
                            flags,
                            ..self.pending
                        },
                    };
                    let (next_owner, prepared) =
                        self.declare_ts_namespace_member(tree, parent, declaration, member_scope);
                    owner = next_owner;
                    if prepared.shared.is_some() {
                        declarations.push(prepared);
                    }
                    owners.push(owner);
                }
                let containers = self.append_ts_namespace_containers(owners.into_iter().rev());
                (declarations, containers)
            }
        }
    }

    pub fn record_ts_global_export(
        &mut self,
        tree: &Ast<'a>,
        declaration: TsNamespaceExportDeclaration,
        current_scope: ScopeId,
    ) {
        if current_scope != ScopeId::MODULE || tree.lang() != swc_next_ecma_ast::Lang::Dts {
            return;
        }
        let identifier = declaration.id(tree);
        self.declare_symbol(
            tree,
            PendingDeclaration {
                name: identifier.name(tree).into(),
                node: identifier.node_id(),
                binding: PendingBinding {
                    flags: SymbolFlags::UMD_EXPORT,
                    excludes: SymbolFlags::empty(),
                    scope: current_scope,
                },
            },
            None,
            true,
        );
    }

    fn pending_type_parameter_owner(&self) -> Option<SymbolId> {
        if !self.pending.flags.contains(SymbolFlags::TYPE_PARAMETER) {
            return None;
        }
        self.ts_type_parameter_owners
            .get(&self.pending.scope)
            .copied()
    }

    /// An infer parameter is visible in its own constraint as well as the
    /// conditional true branch, without exposing its siblings' infer names.
    pub fn expose_ts_infer_parameter(
        &mut self,
        tree: &Ast<'a>,
        name: BindingIdentifier,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
    ) {
        self.sync_scope_maps_from(scope);
        let symbol = self
            .symbol_of_node(name.node_id())
            .expect("the infer parameter is already declared");
        self.insert_scope_binding(tree, current_scope, name.name(tree).into(), symbol);
    }

    #[inline(always)]
    fn binding_identifier_declaration(
        &mut self,
        tree: &Ast<'a>,
        identifier: BindingIdentifier,
        scope: &ScopeTable<'a>,
    ) -> Option<(NodeId, AstUtf8)> {
        self.sync_scope_maps_from(scope);
        // The declaration role comes from the enclosing syntax, independently
        // of whether references in that syntax produce runtime access.
        if self.pending.flags.is_empty() {
            return None;
        }
        Some((identifier.node_id(), identifier.name(tree)))
    }

    #[inline(always)]
    fn finish_binding_identifier(
        &mut self,
        tree: &Ast<'a>,
        name: AstUtf8,
        declaration_id: DeclarationId,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
    ) {
        // Register a hoisting var in every block it passes through so
        // block-scoped redeclarations see it.
        let declaration = self.declarations[declaration_id];
        if declaration.flags.is_hoisting_var() && current_scope != declaration.scope {
            self.record_hoisting_var(tree, name, declaration_id, scope, current_scope);
        }
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn record_hoisting_var(
        &mut self,
        tree: &Ast<'a>,
        name: AstUtf8,
        declaration_id: DeclarationId,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
    ) {
        let declaration = self.declarations[declaration_id];
        let name = tree.get_utf8(name).as_bytes();
        for scope_id in scope.ancestors(Some(current_scope)) {
            if scope_id == declaration.scope {
                break;
            }
            self.hoisting_variables
                .entry(scope_id)
                .or_insert_with(|| ArenaHashMap::new_in(self.allocator))
                .entry(name)
                .or_insert(declaration_id);
            if tree.node_kind(scope.get(scope_id).node) == NodeKind::CatchClause
                && let Some(catch) = self.own_binding(scope_id, name)
                && self.symbols.flags(catch).contains(SymbolFlags::CATCH_VAR)
            {
                self.symbol_links.link(declaration.symbol, catch);
            }
        }
    }

    pub(crate) fn link_parameter_vars(&mut self, scopes: &ScopeTable<'a>, body: ScopeId) {
        self.sync_scope_maps_from(scopes);
        let parameters = scopes.get(body).parent.expect("function body has a parent");
        // Inspect the completed body so a function implementation suppresses
        // parameter-to-var initialization independently of declaration order.
        for entry in self.scope_maps[parameters].iter() {
            let parameter = entry.symbol();
            if self
                .symbols
                .flags(parameter)
                .contains(SymbolFlags::PARAMETER)
                && let Some(var) = self.scope_maps[body].get_by_entry(entry)
                && self
                    .symbols
                    .flags(var)
                    .contains(SymbolFlags::FUNCTION_SCOPED_VAR)
                && !self
                    .symbols
                    .flags(var)
                    .contains(SymbolFlags::FUNCTION_IMPLEMENTATION)
            {
                self.symbol_links.link(parameter, var);
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn declare_ts_context_binding(
        &mut self,
        tree: &Ast<'a>,
        name: AstWtf8,
        node: NodeId,
    ) -> DeclarationId {
        let plan = self.prepare_declaration(tree, name, node);
        self.declare_prepared(tree, plan)
    }

    #[inline(always)]
    fn declare_prepared(&mut self, tree: &Ast<'a>, plan: PreparedDeclaration) -> DeclarationId {
        match plan.destination {
            DeclarationDestination::TsTypeParameter { owner } => {
                let declaration = plan.declaration;
                let (id, declaration_id) =
                    self.declare_symbol(tree, declaration, plan.existing, true);
                if plan.local.is_none() {
                    self.insert_scope_binding(
                        tree,
                        declaration.binding.scope,
                        declaration.name,
                        id,
                    );
                }
                let allocator = self.allocator;
                let parameters = self
                    .ts_type_parameters
                    .entry(owner)
                    .or_insert_with(|| ScopeMap::new_in(allocator));
                let name = tree.get_wtf8(declaration.name).as_bytes();
                if parameters.get(name).is_none() {
                    parameters.insert(name, id);
                }
                declaration_id
            }
            DeclarationDestination::Scope => {
                let (id, declaration_id) =
                    self.declare_symbol(tree, plan.declaration, plan.existing, true);
                if plan.existing.is_none() {
                    let declaration = plan.declaration;
                    self.insert_scope_binding(
                        tree,
                        declaration.binding.scope,
                        declaration.name,
                        id,
                    );
                }
                declaration_id
            }
            DeclarationDestination::TsMember {
                owner,
                is_enum,
                body_scope,
                projection_scope,
            } => self.declare_ts_member_in_container(
                tree,
                owner,
                is_enum,
                body_scope,
                projection_scope,
                plan.declaration,
                plan.existing,
            ),
        }
    }

    fn ts_container_member(&self, owner: SymbolId, name: &[u8]) -> Option<SymbolId> {
        if let Some(members) = self.ts_namespace_members.get(&owner)
            && let Some(symbol) = members.get(name)
        {
            return Some(symbol);
        }
        let members = self.ts_enum_members.get(&owner)?;
        members.get(name)
    }

    fn declare_ts_namespace_member(
        &mut self,
        tree: &Ast<'a>,
        owner: SymbolId,
        declaration: PendingDeclaration,
        actual_scope: ScopeId,
    ) -> (SymbolId, PreparedDeclaration) {
        let name = declaration.name;
        let name_text = tree.get_wtf8(name).as_bytes();
        let shared_existing = self.ts_container_member(owner, name_text);
        let local_existing = self.own_binding(actual_scope, name_text);
        let mut declaration = declaration;
        declaration.binding.scope = actual_scope;
        let prepared = PreparedDeclaration {
            declaration,
            destination: DeclarationDestination::TsMember {
                owner,
                is_enum: false,
                body_scope: Some(actual_scope),
                projection_scope: None,
            },
            local: local_existing,
            shared: shared_existing,
            existing: shared_existing,
        };
        let declaration_id = self.declare_prepared(tree, prepared);
        let symbol = self.declarations[declaration_id].symbol;
        (symbol, prepared)
    }

    #[expect(clippy::too_many_arguments)]
    fn declare_ts_member_in_container(
        &mut self,
        tree: &Ast<'a>,
        owner: SymbolId,
        is_enum: bool,
        body_scope: Option<ScopeId>,
        projection_scope: Option<ScopeId>,
        mut declaration: PendingDeclaration,
        existing: Option<SymbolId>,
    ) -> DeclarationId {
        let name = declaration.name;
        let name_text = tree.get_wtf8(name).as_bytes();
        let symbol_scope = body_scope.unwrap_or(declaration.binding.scope);
        declaration.binding.scope = symbol_scope;
        let merges =
            existing.is_none_or(|existing| self.declaration_merges(existing, declaration.binding));
        let (id, declaration_id) = self.declare_symbol(tree, declaration, existing, true);

        if merges {
            let map = if is_enum {
                &mut self.ts_enum_members
            } else {
                &mut self.ts_namespace_members
            };
            let allocator = self.allocator;
            let members = map
                .entry(owner)
                .or_insert_with(|| ScopeMap::new_in(allocator));
            if members.get(name_text).is_none() {
                members.insert(name_text, id);
            }
            if let Some(scope) = projection_scope {
                if let Some(projected) = self.binding(scope, name_text) {
                    debug_assert_eq!(projected, id);
                } else {
                    self.insert_scope_binding(tree, scope, name, id);
                }
            }
        }
        declaration_id
    }

    #[inline(always)]
    fn declare_symbol(
        &mut self,
        tree: &Ast<'a>,
        declaration: PendingDeclaration,
        existing: Option<SymbolId>,
        record_node: bool,
    ) -> (SymbolId, DeclarationId) {
        let PendingDeclaration {
            name,
            node,
            binding,
        } = declaration;
        let declaration_flags = binding.flags;
        debug_assert!(node.index() < tree.node_count());
        let declaration_id = self.declarations.next_idx();
        let id = if let Some(existing) = existing {
            let merges = self.declaration_merges(existing, binding);
            if merges {
                let flags = self.symbols.flags_mut(existing);
                *flags = merge_symbol_flags(*flags, declaration_flags);
            }
            self.redeclarations
                .entry(existing)
                .or_insert_with(|| ArenaVec::with_capacity_in(1, self.allocator))
                .push(declaration_id);
            existing
        } else {
            let new_id = self.symbols.next_idx();
            let symbol_name = self
                .scope_maps
                .get(binding.scope)
                .and_then(|bindings| bindings.get(tree.get_wtf8(name).as_bytes()))
                .filter(|&symbol| {
                    self.symbols
                        .flags(symbol)
                        .intersects(SymbolFlags::INTERNAL_NAME)
                })
                .map_or(name, |symbol| *self.symbols.name(symbol));
            self.symbols
                .push(declaration_flags, declaration_id, symbol_name);
            new_id
        };

        self.declarations.push(Declaration {
            node,
            symbol: id,
            scope: binding.scope,
            flags: declaration_flags,
        });
        self.record_internal_name(id);
        if record_node {
            debug_assert!(
                self.node_semantic[node].is_none() || self.node_semantic[node].symbol().is_some()
            );
            self.node_semantic[node] = NodeSemanticId::from_symbol(id);
        }
        (id, declaration_id)
    }

    #[cold]
    #[inline(never)]
    fn record_internal_name(&mut self, id: SymbolId) {
        if self
            .symbols
            .flags(id)
            .intersects(SymbolFlags::INTERNAL_NAME)
        {
            let scope = self.declarations[*self.symbols.declaration(id)].scope;
            self.internal_names
                .entry((scope, *self.symbols.name(id)))
                .or_insert(id);
        }
    }

    #[inline(always)]
    fn insert_scope_binding(
        &mut self,
        tree: &Ast<'a>,
        scope: ScopeId,
        name: AstWtf8,
        id: SymbolId,
    ) {
        let name = tree.get_wtf8(name).as_bytes();
        self.scope_maps[scope].insert(name, id);
    }

    fn sync_scope_maps_from(&mut self, scope: &ScopeTable<'a>) {
        if self.scope_maps.len() < scope.len() {
            self.sync_scope_maps(scope.len());
        }
    }

    fn sync_scope_maps(&mut self, count: usize) {
        let additional = count - self.scope_maps.len();
        self.scope_maps.reserve(additional);
        for _ in 0..additional {
            self.scope_maps.push(ScopeMap::new_in(self.allocator));
        }
    }

    pub fn record_ts_import_equals_target(
        &mut self,
        tree: &Ast<'a>,
        declaration: TsImportEqualsDeclaration,
        current_scope: ScopeId,
    ) {
        let alias = self
            .symbol_of_node(declaration.id(tree).node_id())
            .expect("an import-equals binding has a symbol");
        let TsModuleReferenceData::TsTypeName(type_name) =
            tree.ts_module_reference_data(declaration.module_reference(tree))
        else {
            return;
        };
        let Some(root) = crate::ecmascript::import_equals_reference_node(tree, declaration) else {
            return;
        };
        // The module reference has just been visited, so the root is normally
        // the last reference. Match the node instead of relying on that order.
        let root_reference = self
            .references
            .as_slice()
            .iter()
            .enumerate()
            .rfind(|(_, reference)| reference.node == root)
            .map(|(idx, _)| ReferenceId::from_usize(idx));
        debug_assert!(
            root_reference.is_some(),
            "an internal import target has a root reference"
        );
        let Some(root_reference) = root_reference else {
            return;
        };
        let target_reference = match tree.ts_type_name_data(type_name) {
            TsTypeNameData::IdentifierReference(_) => root_reference,
            TsTypeNameData::TsQualifiedName(qualified) => {
                let right = qualified.right(tree);
                let flags = ReferenceFlags::default()
                    .no_access()
                    .with_space(ReferenceSpace::Any);
                self.references.push(
                    Reference::new(right.node_id(), None, current_scope, flags),
                    right.name(tree),
                )
            }
        };
        self.ts_import_equals_targets.push(TsImportEqualsTarget {
            alias,
            declaration,
            root_reference,
            target_reference,
        });
    }

    /// Remember the read of `E.A` while both the receiver and its parent
    /// are available. Resolution still determines whether `E` is an enum.
    #[inline]
    pub fn add_static_member_read(
        &mut self,
        tree: &Ast<'a>,
        identifier: IdentifierReference,
        member: MemberExpression,
        scope: ScopeId,
        flags: ReferenceFlags,
    ) {
        let name = identifier.name(tree);
        let id = self.add_reference(tree, name, scope, identifier.node_id(), flags);
        // A chain can hide the reference consumed by `delete E?.A`.
        // Leave optional accesses to the caller's context-aware walk.
        if self.ts_const_enum_names != 0
            && self.ts_const_enum_names & enum_name_bit(tree, name) != 0
            && !member.optional(tree)
        {
            self.ts_static_reads.push((id, member));
        }
    }

    #[inline]
    pub fn add_identifier_reference(
        &mut self,
        tree: &Ast<'a>,
        identifier: IdentifierReference,
        current_scope: ScopeId,
        flags: ReferenceFlags,
    ) {
        self.add_reference(
            tree,
            identifier.name(tree),
            current_scope,
            identifier.node_id(),
            flags,
        );
    }

    #[inline(always)]
    pub(crate) fn add_js_reference(
        &mut self,
        tree: &Ast<'a>,
        name: AstUtf8,
        current_scope: ScopeId,
        node: NodeId,
        flags: ReferenceFlags,
    ) {
        debug_assert!(!self.in_ambient_context());
        debug_assert!(node.index() < tree.node_count());
        self.references
            .push(Reference::new(node, None, current_scope, flags), name);
    }

    #[inline(always)]
    pub fn add_js_identifier_reference(
        &mut self,
        tree: &Ast<'a>,
        identifier: IdentifierReference,
        current_scope: ScopeId,
        flags: ReferenceFlags,
    ) {
        self.add_js_reference(
            tree,
            identifier.name(tree),
            current_scope,
            identifier.node_id(),
            flags,
        );
    }

    pub fn add_local_export_reference(
        &mut self,
        tree: &Ast<'a>,
        specifier: ExportSpecifier,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
        flags: ReferenceFlags,
    ) {
        let Some(local) = specifier.local(tree).as_identifier_name(tree) else {
            return;
        };
        self.sync_scope_maps_from(scope);
        self.add_reference(
            tree,
            local.name(tree),
            current_scope,
            local.node_id(),
            flags,
        );
        if flags.is_read()
            && let Some(TsContainerContext::Member {
                owner, body_scope, ..
            }) = self.ts_container_stack.last().copied()
            && body_scope == Some(current_scope)
            && let Some(exported) = specifier.exported(tree).as_identifier_name(tree)
        {
            self.ts_namespace_export_aliases
                .push(TsNamespaceExportAlias {
                    owner,
                    scope: current_scope,
                    local_name: tree.get_utf8(local.name(tree)).as_bytes(),
                    exported_name: tree.get_utf8(exported.name(tree)).as_bytes(),
                });
        }
    }

    pub fn add_ts_type_predicate_reference(
        &mut self,
        tree: &Ast<'a>,
        predicate: TsTypePredicate,
        scope: &ScopeTable<'a>,
        current_scope: ScopeId,
    ) {
        self.sync_scope_maps_from(scope);
        // `param is T` parses `param` as an IdentifierName but it
        // references the enclosing function or signature parameter. Its
        // binding identity is preserved even when the signature is erased.
        let parameter_name = predicate.parameter_name(tree);
        let parameter_node = parameter_name.node_id();
        let NodeKindData::IdentifierName(parameter_name) = tree.kind_data(parameter_node) else {
            return;
        };
        let name = parameter_name.name(tree);
        let parameter_scope = if scope.get(current_scope).kind == ScopeKind::TsSignatureReturn {
            scope
                .get(current_scope)
                .parent
                .expect("a return annotation has an owning signature")
        } else {
            current_scope
        };
        let Some(parameter) = self.own_binding(parameter_scope, tree.get_utf8(name).as_bytes())
        else {
            return;
        };
        if !self
            .symbol_flags(parameter)
            .contains(SymbolFlags::PARAMETER)
        {
            return;
        }
        self.add_reference(
            tree,
            name,
            current_scope,
            parameter_node,
            ReferenceFlags::default()
                .with_space(ReferenceSpace::Typeof)
                .no_access(),
        );
    }

    pub fn record_jsx_usage(&mut self, node: NodeId, scope: ScopeId, is_fragment: bool) {
        self.jsx_usages.push(crate::JsxUsage {
            node,
            scope,
            is_fragment,
        });
    }

    pub fn add_jsx_opening_element_reference(
        &mut self,
        tree: &Ast<'a>,
        element: JsxOpeningElement,
        current_scope: ScopeId,
    ) {
        // The root of a component tag is a JS binding
        // reference. Lowercase tags are intrinsic element names; the
        // rest of a member chain is property syntax.
        self.add_jsx_reference(tree, element.name(tree), current_scope);
    }

    pub fn add_jsx_closing_element_reference(
        &mut self,
        tree: &Ast<'a>,
        element: JsxClosingElement,
        current_scope: ScopeId,
    ) {
        self.add_jsx_reference(tree, element.name(tree), current_scope);
    }

    fn add_jsx_reference(&mut self, tree: &Ast<'a>, name: JsxElementName, scope: ScopeId) {
        let element_name = tree.jsx_element_name_data(name);
        let Some(identifier) = jsx_tag_root(tree, element_name) else {
            return;
        };
        let name = identifier.name(tree);
        let text = tree.get_utf8(name).as_bytes();
        if matches!(element_name, JsxElementNameData::JsxIdentifier(_))
            && (text.first().is_some_and(u8::is_ascii_lowercase) || text.contains(&b'-'))
        {
            return;
        }
        if text == b"this" {
            return;
        }
        self.add_reference(
            tree,
            name,
            scope,
            identifier.node_id(),
            ReferenceFlags::default(),
        );
    }

    /// Records an identifier reference at `node` in `scope`.
    pub fn add_reference(
        &mut self,
        tree: &Ast<'a>,
        name: AstUtf8,
        scope: ScopeId,
        node: NodeId,
        flags: ReferenceFlags,
    ) -> ReferenceId {
        debug_assert!(node.index() < tree.node_count());
        // Ambient syntax still resolves through the same declaration space,
        // but its erased expressions do not access the binding at runtime and
        // may reference type-only imports in value positions (`declare class Z
        // extends A`, `declare enum E { B = A }`).
        let flags = if self.in_ambient_context() {
            let flags = flags.no_access();
            if flags.space == ReferenceSpace::Value {
                flags.with_space(ReferenceSpace::Typeof)
            } else {
                flags
            }
        } else {
            flags
        };
        self.references
            .push(Reference::new(node, None, scope, flags), name)
    }

    #[inline]
    pub fn in_ambient_context(&self) -> bool {
        self.ambient || self.pending.flags.contains(SymbolFlags::AMBIENT)
    }

    pub(crate) fn in_unsupported_ts_external_module(&self) -> bool {
        matches!(
            self.ts_container_stack.last(),
            Some(TsContainerContext::UnsupportedExternalModule { .. })
        )
    }

    #[inline(always)]
    fn declaration_merges(&self, existing: SymbolId, binding: PendingBinding) -> bool {
        let existing = *self.symbols.flags(existing);
        !existing.intersects(binding.excludes)
    }

    /// The aggregate declaration flags of `id`.
    #[inline]
    pub(crate) fn symbol_flags(&self, id: SymbolId) -> SymbolFlags {
        *self.symbols.flags(id)
    }

    #[inline]
    pub(crate) fn conflict_candidate_info(
        &self,
        candidate: DeclarationConflictCandidate,
    ) -> (SymbolFlags, NodeId) {
        match candidate.kind {
            DeclarationConflictKind::Symbol => {
                let flags = *self.symbols.flags(candidate.symbol);
                let declaration = self.declarations[*self.symbols.declaration(candidate.symbol)];
                return (flags, declaration.node);
            }
            DeclarationConflictKind::Scope(_) => {}
        }
        let mut declarations = self.conflict_candidate_declarations(candidate);
        let first = declarations
            .next()
            .expect("a scoped conflict candidate has a declaration in that scope");
        let flags = declarations.fold(first.flags, |flags, declaration| {
            merge_symbol_flags(flags, declaration.flags)
        });
        (flags, first.node)
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn has_non_ambient_class_declaration(
        &self,
        candidate: DeclarationConflictCandidate,
    ) -> bool {
        self.conflict_candidate_declarations(candidate)
            .any(|declaration| {
                declaration.flags.contains(SymbolFlags::CLASS)
                    && !declaration.flags.contains(SymbolFlags::AMBIENT)
            })
    }

    fn conflict_candidate_declarations(
        &self,
        candidate: DeclarationConflictCandidate,
    ) -> impl Iterator<Item = Declaration> + '_ {
        let first = std::iter::once(*self.symbols.declaration(candidate.symbol));
        let rest = self
            .redeclarations
            .get(&candidate.symbol)
            .into_iter()
            .flatten()
            .copied();
        first
            .chain(rest)
            .map(|declaration| self.declarations[declaration])
            .filter(move |declaration| match candidate.kind {
                DeclarationConflictKind::Scope(scope) => declaration.scope == scope,
                _ => true,
            })
    }

    pub fn symbol_of_node(&self, node: NodeId) -> Option<SymbolId> {
        self.node_semantic[node].symbol()
    }

    /// Reserves room for `additional` bindings in `scope`, so that scopes
    /// with many declarations do not rehash their names while they grow.
    #[inline]
    pub(crate) fn reserve_bindings(&mut self, scope: ScopeId, additional: usize) {
        self.scope_maps[scope].reserve(additional);
    }

    #[inline]
    pub(crate) fn record_scope(&mut self, node: NodeId, id: ScopeId) {
        debug_assert_eq!(self.scope_maps.len(), id.index());
        self.scope_maps.push(ScopeMap::new_in(self.allocator));
        let slot = &mut self.node_semantic[node];
        debug_assert!(slot.is_none() || slot.scope().is_some());
        *slot = NodeSemanticId::from_scope(id);
    }

    /// The `binding_identifier` node of the earliest declaration of `id`.
    /// Later declarations merged into the symbol do not change it.
    pub fn first_decl_of(&self, id: SymbolId) -> NodeId {
        let declaration_id = *self.symbols.declaration(id);
        self.declarations[declaration_id].node
    }

    /// The binding of `name` declared directly in `scope`, excluding
    /// hoisting `var`s passing through.
    pub fn own_binding(&self, scope: ScopeId, name: &[u8]) -> Option<SymbolId> {
        self.scope_maps.get(scope).and_then(|map| map.get(name))
    }

    fn symbol_declared_in_scope(&self, symbol: SymbolId, scope: ScopeId) -> bool {
        let first = *self.symbols.declaration(symbol);
        if self.declarations[first].scope == scope {
            return true;
        }
        self.redeclarations
            .get(&symbol)
            .is_some_and(|declarations| {
                declarations
                    .iter()
                    .any(|declaration| self.declarations[*declaration].scope == scope)
            })
    }

    /// Checks whether an existing symbol has an overlapping declaration in
    /// the same binding scope whose exported/local visibility differs from
    /// the incoming declaration.
    /// TypeScript permits that difference across merged namespace bodies and
    /// across disjoint declaration spaces, but not within one body and space.
    #[cold]
    #[inline(never)]
    pub(crate) fn has_same_scope_export_visibility_conflict(
        &self,
        prepared: PreparedDeclaration,
        symbol: SymbolId,
    ) -> bool {
        // Default exports are checked by TypeScript's separate TS2652 rule.
        // This path implements only the named-export/local TS2395 invariant.
        let flags = prepared.flags();
        let target = prepared.target();
        if flags.contains(SymbolFlags::IS_DEFAULT) {
            return false;
        }
        let incoming_exported = flags.contains(SymbolFlags::EXPORTED);
        let incoming_spaces = ts_declaration_spaces(flags);
        if incoming_spaces.is_empty() {
            return false;
        }
        let first = *self.symbols.declaration(symbol);
        if self.declaration_has_export_visibility_conflict(
            first,
            target,
            incoming_exported,
            incoming_spaces,
        ) {
            return true;
        }
        self.redeclarations
            .get(&symbol)
            .is_some_and(|declarations| {
                declarations.iter().copied().any(|declaration| {
                    self.declaration_has_export_visibility_conflict(
                        declaration,
                        target,
                        incoming_exported,
                        incoming_spaces,
                    )
                })
            })
    }

    fn declaration_has_export_visibility_conflict(
        &self,
        declaration: DeclarationId,
        scope: ScopeId,
        incoming_exported: bool,
        incoming_spaces: TsDeclarationSpaces,
    ) -> bool {
        let declaration = self.declarations[declaration];
        declaration.scope == scope
            && !declaration.flags.contains(SymbolFlags::IS_DEFAULT)
            && declaration.flags.contains(SymbolFlags::EXPORTED) != incoming_exported
            && ts_declaration_spaces(declaration.flags).intersects(incoming_spaces)
    }

    /// The binding of `name` at `scope`, including a hoisting `var` passing
    /// through on its way to its hoist target.
    pub fn binding(&self, scope: ScopeId, name: &[u8]) -> Option<SymbolId> {
        self.own_binding(scope, name).or_else(|| {
            self.hoisting_declaration(scope, name)
                .map(|declaration| self.declarations[declaration].symbol)
        })
    }

    fn hoisting_declaration(&self, scope: ScopeId, name: &[u8]) -> Option<DeclarationId> {
        if self.hoisting_variables.is_empty() {
            return None;
        }
        self.hoisting_variables
            .get(&scope)
            .and_then(|map| map.get(name).copied())
    }

    pub(crate) fn hoisting_conflict(
        &self,
        prepared: PreparedDeclaration,
        name: &[u8],
    ) -> Option<Declaration> {
        // Passing vars are conflict-only declarations, never binding candidates.
        // Only declarations that exclude var need the scope's hoisting map.
        if !prepared
            .excludes()
            .contains(SymbolFlags::FUNCTION_SCOPED_VAR)
        {
            return None;
        }
        let scope = match prepared.destination {
            DeclarationDestination::TsMember { body_scope, .. } => body_scope?,
            _ => prepared.target(),
        };
        let declaration = self.hoisting_declaration(scope, name)?;
        Some(self.declarations[declaration])
    }

    /// Finalizes the tracker into a complete [`Semantic`]. Builds the
    /// declaration, use, and node indexes and resolves every reference
    /// to its declaring symbol. The result aliases tracker storage and
    /// remains valid for the source tree's arena lifetime.
    pub fn finalize(mut self, tree: &Ast<'a>, mut scopes: ScopeTable<'a>) -> Semantic<'a> {
        // The walk must have ended balanced.
        debug_assert_eq!(self.export_state, ExportState::None);
        debug_assert!(self.ts_container_stack.is_empty());
        debug_assert!(self.ts_enum_owner_stack.is_empty());
        if self.scope_maps.len() < scopes.len() {
            self.sync_scope_maps(scopes.len());
        }
        for &scope in self.ts_scope_containers.keys() {
            scopes
                .data_mut(scope)
                .flags
                .insert(ScopeFlags::HAS_TS_CONTAINERS);
        }
        if !self.ts_namespace_export_aliases.is_empty() {
            self.resolve_ts_namespace_export_aliases();
        }
        let symbol_count = self.symbols.len();

        let mut use_ranges = ArenaIndexVec::with_capacity_in(symbol_count, self.allocator);
        use_ranges.resize(symbol_count, Range::default());

        let ts_import_alias_spaces = if self.ts_import_equals_targets.is_empty() {
            ArenaHashMap::new_in(self.allocator)
        } else {
            self.resolve_ts_import_equals_targets(tree, &scopes, &mut use_ranges)
        };

        if !self.ts_scope_containers.is_empty() {
            self.resolve_references_with_ts_containers(
                tree,
                &scopes,
                &ts_import_alias_spaces,
                &mut use_ranges,
            );
        } else if scopes
            .data_slice()
            .iter()
            .any(|scope| scope.kind.is_ts_lookup_view())
        {
            self.resolve_lexical_references::<true, true>(
                tree,
                &scopes,
                &ts_import_alias_spaces,
                &mut use_ranges,
            );
        } else if tree.is_ts() {
            // No signature or conditional-type view can alter lexical lookup.
            // Select the policy once instead of testing every ancestor edge.
            self.resolve_lexical_references::<false, true>(
                tree,
                &scopes,
                &ts_import_alias_spaces,
                &mut use_ranges,
            );
        } else if !self.references.is_empty() {
            // No signature or conditional-type view can alter lexical lookup.
            // Select the policy once instead of testing every ancestor edge.
            self.resolve_lexical_references::<false, false>(
                tree,
                &scopes,
                &ts_import_alias_spaces,
                &mut use_ranges,
            );
        }

        if !self.ts_static_reads.is_empty() {
            self.resolve_const_enum_reads();
        }

        // Use index: prefix-sum and fill. Resolution counted uses above;
        // `len` now doubles as the write cursor during the fill.
        let mut use_offset = 0u32;
        for range in &mut use_ranges {
            range.start = use_offset;
            use_offset += range.len;
            range.len = 0;
        }
        // Namespace exports and import-equals can resolve a name through an
        // alias. Merged default exports can also share a symbol across names.
        let aliases = !self.ts_namespace_export_aliases.is_empty()
            || !self.ts_import_equals_targets.is_empty()
            || self.redeclarations.iter().any(|(&symbol, others)| {
                self.symbols.flags(symbol).contains(SymbolFlags::IS_DEFAULT)
                    || others.iter().any(|&id| {
                        self.declarations[id]
                            .flags
                            .contains(SymbolFlags::IS_DEFAULT)
                    })
            });
        // Partition one allocation into per-symbol uses and a suffix of
        // unresolved IDs in source order. Only the first part is serialized.
        let mut ids: ArenaVec<'a, ReferenceId> =
            ArenaVec::with_capacity_in(self.references.len(), self.allocator);
        let mut unresolved = use_offset as usize;
        let dst = ids.as_mut_ptr();
        for (idx, reference) in self.references.as_slice().iter().enumerate() {
            let id = ReferenceId::from_usize(idx);
            let index = if let Some(symbol) = reference.symbol {
                debug_assert!(
                    aliases
                        || tree.get_utf8(*self.references.name(id)).as_bytes()
                            == tree.get_wtf8(*self.symbols.name(symbol)).as_bytes()
                );
                let range = &mut use_ranges[symbol];
                let index = (range.start + range.len) as usize;
                range.len += 1;
                debug_assert!(index < use_offset as usize);
                index
            } else {
                let index = unresolved;
                unresolved += 1;
                index
            };
            debug_assert!(index < self.references.len());
            // SAFETY: Each symbol advances within its own prefix-sum range.
            // The unresolved cursor starts after all ranges. Each reference
            // fills exactly one of these disjoint slots.
            unsafe { dst.add(index).write(id) };
            let slot = &mut self.node_semantic[reference.node];
            debug_assert!(slot.is_none() || slot.reference().is_some());
            *slot = NodeSemanticId::from_reference(id);
        }
        debug_assert_eq!(use_ranges.iter().map(|r| r.len).sum::<u32>(), use_offset);
        debug_assert_eq!(unresolved, self.references.len());
        // SAFETY: All slots were initialized by the partition above.
        unsafe { ids.set_len(self.references.len()) };
        let (use_ids, unresolved) = ids.into_bump_slice().split_at(use_offset as usize);
        let unresolved_ids = (!aliases).then_some(unresolved);

        let declarations = self.declarations;
        let redeclarations = self.redeclarations;
        let mut redeclared = ArenaVec::new_in(self.allocator);
        if !redeclarations.is_empty() {
            redeclared.resize(symbol_count.div_ceil(64), 0u64);
            for &symbol in redeclarations.keys() {
                let index = symbol.index();
                redeclared[index >> 6] |= 1u64 << (index & 63);
            }
        }
        let node_semantic = self.node_semantic;

        Semantic {
            scopes,
            symbols: self.symbols,
            symbol_links: self.symbol_links,
            references: self.references,
            jsx_usages: self.jsx_usages,
            declarations,
            redeclarations,
            redeclared,
            use_ids,
            unresolved_ids,
            use_ranges,
            scope_maps: self.scope_maps,
            internal_names: self.internal_names,
            hoisting_variables: self.hoisting_variables,
            node_semantic,
            ts_namespace_members: self.ts_namespace_members,
            ts_enum_members: self.ts_enum_members,
            ts_static_reads: self.ts_static_reads,
            ts_scope_containers: self.ts_scope_containers,
            ts_containers: self.ts_containers,
            ts_import_alias_spaces,
        }
    }

    // Receiver names alone cannot distinguish shadowing or type-only
    // references. Keep the original ReferenceId order for binary search.
    #[inline(never)]
    fn resolve_const_enum_reads(&mut self) {
        self.ts_static_reads.retain(|&(id, _)| {
            let reference = self.references[id];
            reference.flags.is_read()
                && reference.symbol.is_some_and(|symbol| {
                    self.symbols.flags(symbol).contains(SymbolFlags::CONST_ENUM)
                })
        });
    }

    #[cold]
    #[inline(never)]
    fn resolve_ts_namespace_export_aliases(&mut self) {
        let mut changed = true;
        while changed {
            changed = false;
            for index in 0..self.ts_namespace_export_aliases.len() {
                let alias = self.ts_namespace_export_aliases[index];
                let symbol = self.scope_maps[alias.scope]
                    .get(alias.local_name)
                    .or_else(|| {
                        self.ts_namespace_members
                            .get(&alias.owner)
                            .and_then(|members| members.get(alias.local_name))
                    });
                let Some(symbol) = symbol else {
                    continue;
                };
                let allocator = self.allocator;
                let members = self
                    .ts_namespace_members
                    .entry(alias.owner)
                    .or_insert_with(|| ScopeMap::new_in(allocator));
                if members.get(alias.exported_name).is_none() {
                    members.insert(alias.exported_name, symbol);
                    changed = true;
                }
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn resolve_ts_import_equals_targets(
        &mut self,
        tree: &Ast<'a>,
        scopes: &ScopeTable<'_>,
        use_ranges: &mut UseRanges,
    ) -> ArenaHashMap<'a, SymbolId, TsSpaceMask> {
        let count = self.ts_import_equals_targets.len();
        let mut alias_indices = HashMap::with_capacity_and_hasher(count, FxBuildHasher);
        for (index, target) in self.ts_import_equals_targets.iter().enumerate() {
            alias_indices.entry(target.alias).or_insert(index);
        }

        let lexical = LexicalLookup {
            scopes: scopes.data_slice(),
            function_bodies: scopes.function_body_slice(),
            symbols: &self.symbols,
            internal_names: &self.internal_names,
            scope_maps: &self.scope_maps,
        };

        let mut alias_spaces = ArenaHashMap::new_in(self.allocator);
        let mut states = vec![ImportEqualsState::Pending; count];
        let mut root_owners = vec![None; count];
        let mut stack: Vec<ImportEqualsFrame<'a>> = Vec::new();
        let mut terminals: Vec<Option<ImportEqualsTerminal>> = vec![None; count];
        let mut visited_flag = vec![0u8; count]; // 0 = pending, 1 = visiting, 2 = done
        let mut path = Vec::new();

        for _pass in 0..=count {
            states.fill(ImportEqualsState::Pending);
            let ts = TsNameLookup {
                namespace_members: &self.ts_namespace_members,
                enum_members: &self.ts_enum_members,
                scope_containers: &self.ts_scope_containers,
                containers: &self.ts_containers,
                import_alias_spaces: &alias_spaces,
            };

            self.resolve_import_equals_pass(
                tree,
                lexical,
                &ts,
                &alias_indices,
                &mut states,
                &mut root_owners,
                &mut stack,
            );
            compute_import_equals_terminals(
                &alias_indices,
                &states,
                &mut terminals,
                &mut visited_flag,
                &mut path,
            );
            let (next_alias_spaces, any_non_namespace) =
                self.collect_import_alias_spaces(tree, lexical, &ts, &root_owners, &terminals);
            let needs_repass = any_non_namespace
                && self.import_equals_needs_repass(tree, lexical, &root_owners, &next_alias_spaces);
            alias_spaces = next_alias_spaces;
            if !needs_repass {
                break;
            }
        }

        for (entry, state) in self.ts_import_equals_targets.iter().copied().zip(states) {
            let ImportEqualsState::Resolved { symbol, .. } = state else {
                unreachable!("all import-equals targets resolved");
            };
            if entry.target_reference != entry.root_reference {
                self.references[entry.target_reference].symbol = symbol;
                if let Some(symbol) = symbol {
                    use_ranges[symbol].len += 1;
                }
            }
        }
        alias_spaces
    }

    fn make_import_equals_frame(
        &self,
        tree: &Ast<'a>,
        lexical: LexicalLookup<'_, '_>,
        ts: &TsNameLookup<'_, '_>,
        index: usize,
        root_owners: &mut [Option<SymbolId>],
    ) -> ImportEqualsFrame<'a> {
        let entry = self.ts_import_equals_targets[index];
        let root_ref = self.references[entry.root_reference];
        let root_name = tree
            .get_utf8(*self.references.name(entry.root_reference))
            .as_bytes();
        let owner = lookup_name_in_scopes(
            lexical,
            ts,
            NameLookupQuery {
                scope: root_ref.scope,
                name: root_name,
                space: ReferenceSpace::Namespace,
            },
        );
        root_owners[index] = owner;
        let segments = collect_import_equals_segments(tree, entry);
        ImportEqualsFrame {
            index,
            segments,
            seg_idx: 0,
            owner,
            has_static_property: false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_import_equals_pass(
        &self,
        tree: &Ast<'a>,
        lexical: LexicalLookup<'_, '_>,
        ts: &TsNameLookup<'_, '_>,
        alias_indices: &HashMap<SymbolId, usize, FxBuildHasher>,
        states: &mut [ImportEqualsState],
        root_owners: &mut [Option<SymbolId>],
        stack: &mut Vec<ImportEqualsFrame<'a>>,
    ) {
        for root in 0..states.len() {
            if !matches!(states[root], ImportEqualsState::Pending) {
                continue;
            }
            states[root] = ImportEqualsState::Resolving;
            stack.push(self.make_import_equals_frame(tree, lexical, ts, root, root_owners));
            while let Some(frame) = stack.last_mut() {
                if frame.owner.is_none() || frame.seg_idx == frame.segments.len() {
                    states[frame.index] = ImportEqualsState::Resolved {
                        symbol: frame.owner,
                        has_static_property: frame.has_static_property,
                    };
                    stack.pop();
                    continue;
                }
                let current = frame.owner.unwrap();
                if let Some(&alias_index) = alias_indices.get(&current) {
                    match states[alias_index] {
                        ImportEqualsState::Resolved { symbol, .. } => {
                            frame.owner =
                                follow_resolved_aliases(alias_indices, states, current, symbol);
                        }
                        ImportEqualsState::Resolving => frame.owner = None,
                        ImportEqualsState::Pending => {
                            states[alias_index] = ImportEqualsState::Resolving;
                            stack.push(self.make_import_equals_frame(
                                tree,
                                lexical,
                                ts,
                                alias_index,
                                root_owners,
                            ));
                        }
                    }
                    continue;
                }
                let segment = frame.segments[frame.seg_idx];
                frame.seg_idx += 1;
                let owner_flags = *self.symbols.flags(current);
                frame.has_static_property = owner_flags.contains(SymbolFlags::FUNCTION)
                    || (owner_flags.contains(SymbolFlags::CLASS)
                        && self.class_has_static_member(tree, lexical.scopes, current, segment));
                frame.owner = self.ts_container_member(current, segment);
            }
        }
    }

    fn class_has_static_member(
        &self,
        tree: &Ast<'a>,
        scopes: &crate::Scopes,
        class_symbol: SymbolId,
        name: &[u8],
    ) -> bool {
        if name == b"prototype" {
            return true;
        }
        for scope in scopes {
            if scope.kind != ScopeKind::Class {
                continue;
            }
            let NodeKindData::Class(class) = tree.kind_data(scope.node) else {
                continue;
            };
            if class
                .id(tree)
                .and_then(|id| self.node_semantic[id.node_id()].symbol())
                != Some(class_symbol)
            {
                continue;
            }
            for element in class.body(tree).body(tree).iter() {
                let element = tree.get_node_in_sub_range(element);
                let (is_static, key, computed) = match tree.class_element_data(element) {
                    ClassElementData::PropertyDefinition(prop) => {
                        (prop.r#static(tree), prop.key(tree), prop.computed(tree))
                    }
                    ClassElementData::MethodDefinition(method) => (
                        method.r#static(tree),
                        method.key(tree),
                        method.computed(tree),
                    ),
                    ClassElementData::TsMethodDefinition(method) => (
                        method.r#static(tree),
                        method.key(tree),
                        method.computed(tree),
                    ),
                    _ => continue,
                };
                if !is_static {
                    continue;
                }
                let key = crate::ecmascript::unwrap_parentheses(tree, key.node_id());
                if let Some(text) = text_member_name(tree, key, computed) {
                    if tree.get_wtf8(text).as_bytes() == name {
                        return true;
                    }
                } else if computed && !is_numeric_property_key(tree, key) {
                    return true;
                }
            }
        }
        false
    }

    fn collect_import_alias_spaces(
        &self,
        tree: &Ast<'a>,
        lexical: LexicalLookup<'_, '_>,
        ts: &TsNameLookup<'_, '_>,
        root_owners: &[Option<SymbolId>],
        terminals: &[Option<ImportEqualsTerminal>],
    ) -> (ArenaHashMap<'a, SymbolId, TsSpaceMask>, bool) {
        let mut next_alias_spaces = ArenaHashMap::new_in(self.allocator);
        let mut any_non_namespace = false;
        for (index, (entry, terminal)) in self
            .ts_import_equals_targets
            .iter()
            .copied()
            .zip(terminals.iter().copied())
            .enumerate()
        {
            let mut spaces = match terminal {
                Some(ImportEqualsTerminal {
                    symbol: terminal,
                    has_static_property,
                }) => {
                    let terminal_flags = *self.symbols.flags(terminal);
                    let mut spaces = if terminal_flags.contains(SymbolFlags::IMPORT) {
                        TsSpaceMask::all()
                    } else if terminal_flags.contains(SymbolFlags::TYPE_IMPORT) {
                        TsSpaceMask::TYPE | TsSpaceMask::NAMESPACE | TsSpaceMask::TYPEOF
                    } else {
                        TsSpaceMask::from_flags(terminal_flags)
                    };
                    if has_static_property {
                        spaces |= TsSpaceMask::VALUE | TsSpaceMask::TYPEOF;
                    }
                    spaces
                }
                None => TsSpaceMask::all(),
            };
            if entry.target_reference == entry.root_reference {
                let root_owner = root_owners[index];
                let root_ref = self.references[entry.root_reference];
                let root_name = tree
                    .get_utf8(*self.references.name(entry.root_reference))
                    .as_bytes();
                if !spaces.contains(TsSpaceMask::VALUE)
                    && lookup_name_in_scopes(
                        lexical,
                        ts,
                        NameLookupQuery {
                            scope: root_ref.scope,
                            name: root_name,
                            space: ReferenceSpace::Value,
                        },
                    )
                    .is_some_and(|symbol| Some(symbol) != root_owner)
                {
                    spaces |= TsSpaceMask::VALUE | TsSpaceMask::TYPEOF;
                }
                if !spaces.contains(TsSpaceMask::TYPE)
                    && lookup_name_in_scopes(
                        lexical,
                        ts,
                        NameLookupQuery {
                            scope: root_ref.scope,
                            name: root_name,
                            space: ReferenceSpace::Type,
                        },
                    )
                    .is_some_and(|symbol| Some(symbol) != root_owner)
                {
                    spaces |= TsSpaceMask::TYPE;
                }
                if !spaces.contains(TsSpaceMask::TYPEOF)
                    && lookup_name_in_scopes(
                        lexical,
                        ts,
                        NameLookupQuery {
                            scope: root_ref.scope,
                            name: root_name,
                            space: ReferenceSpace::Typeof,
                        },
                    )
                    .is_some_and(|symbol| Some(symbol) != root_owner)
                {
                    spaces |= TsSpaceMask::TYPEOF;
                }
            }
            if entry.declaration.import_kind(tree) == ImportOrExportKind::Type {
                spaces.remove(TsSpaceMask::VALUE);
            }
            if let Some(redeclarations) = self.redeclarations.get(&entry.alias) {
                let first = *self.symbols.declaration(entry.alias);
                for decl_id in std::iter::once(first).chain(redeclarations.iter().copied()) {
                    let flags = self.declarations[decl_id].flags;
                    if !flags.intersects(SymbolFlags::IMPORT_EQUALS | SymbolFlags::ENUM_MEMBER) {
                        spaces |= TsSpaceMask::from_flags(flags);
                    }
                }
            }
            next_alias_spaces
                .entry(entry.alias)
                .and_modify(|existing| *existing |= spaces)
                .or_insert(spaces);
        }
        next_alias_spaces.retain(|_, spaces| *spaces != TsSpaceMask::all());
        for &spaces in next_alias_spaces.values() {
            if !spaces.contains(TsSpaceMask::NAMESPACE) {
                any_non_namespace = true;
                break;
            }
        }
        (next_alias_spaces, any_non_namespace)
    }

    fn import_equals_needs_repass(
        &self,
        tree: &Ast<'a>,
        lexical: LexicalLookup<'_, '_>,
        root_owners: &[Option<SymbolId>],
        next_alias_spaces: &ArenaHashMap<'a, SymbolId, TsSpaceMask>,
    ) -> bool {
        let next_ts = TsNameLookup {
            namespace_members: &self.ts_namespace_members,
            enum_members: &self.ts_enum_members,
            scope_containers: &self.ts_scope_containers,
            containers: &self.ts_containers,
            import_alias_spaces: next_alias_spaces,
        };
        for (index, &prev) in root_owners.iter().enumerate() {
            let Some(prev) = prev else {
                continue;
            };
            let Some(&spaces) = next_alias_spaces.get(&prev) else {
                continue;
            };
            if spaces.contains(TsSpaceMask::NAMESPACE) {
                continue;
            }
            let root_ref_id = self.ts_import_equals_targets[index].root_reference;
            let root_ref = self.references[root_ref_id];
            let resolved = lookup_name_in_scopes(
                lexical,
                &next_ts,
                NameLookupQuery {
                    scope: root_ref.scope,
                    name: tree.get_utf8(*self.references.name(root_ref_id)).as_bytes(),
                    space: ReferenceSpace::Namespace,
                },
            );
            if resolved != Some(prev) {
                return true;
            }
        }
        false
    }

    #[inline(always)]
    fn is_pre_resolved_import_equals_target(&self, cursor: &mut usize, id: ReferenceId) -> bool {
        while let Some(target) = self.ts_import_equals_targets.get(*cursor) {
            if target.target_reference == target.root_reference || target.target_reference < id {
                *cursor += 1;
            } else {
                break;
            }
        }
        let Some(target) = self.ts_import_equals_targets.get(*cursor) else {
            return false;
        };
        if target.target_reference == id {
            *cursor += 1;
            return true;
        }
        false
    }

    #[cold]
    #[inline(never)]
    fn resolve_references_with_ts_containers(
        &mut self,
        tree: &Ast<'a>,
        scopes: &ScopeTable<'_>,
        import_alias_spaces: &ArenaHashMap<'a, SymbolId, TsSpaceMask>,
        use_ranges: &mut UseRanges,
    ) {
        let mut target_cursor = 0usize;
        for id in self.references.indices() {
            if self.is_pre_resolved_import_equals_target(&mut target_cursor, id) {
                continue;
            }
            let reference = self.references[id];
            let name = tree.get_utf8(*self.references.name(id)).as_bytes();
            let query = NameLookupQuery {
                scope: reference.scope,
                name,
                space: reference.flags.space,
            };
            let lexical = LexicalLookup {
                scopes: scopes.data_slice(),
                function_bodies: scopes.function_body_slice(),
                symbols: &self.symbols,
                internal_names: &self.internal_names,
                scope_maps: &self.scope_maps,
            };
            let ts = TsNameLookup {
                namespace_members: &self.ts_namespace_members,
                enum_members: &self.ts_enum_members,
                scope_containers: &self.ts_scope_containers,
                containers: &self.ts_containers,
                import_alias_spaces,
            };
            let resolved = lookup_name_with_ts_containers(lexical, &ts, query);
            if reference.flags.space == ReferenceSpace::Any {
                self.references[id].flags = self.resolved_reference_flags(
                    reference,
                    name,
                    resolved,
                    lexical,
                    import_alias_spaces,
                    Some(&ts),
                );
            }
            self.references[id].symbol = resolved;
            if let Some(symbol) = resolved {
                use_ranges[symbol].len += 1;
            }
        }
    }

    fn resolve_lexical_references<const TS_LOOKUP: bool, const FILTER_BY_SPACE: bool>(
        &mut self,
        tree: &Ast<'a>,
        scopes: &ScopeTable<'_>,
        import_alias_spaces: &ArenaHashMap<'a, SymbolId, TsSpaceMask>,
        use_ranges: &mut UseRanges,
    ) {
        if !TS_LOOKUP && !FILTER_BY_SPACE {
            self.resolve_javascript_references(tree, scopes, use_ranges);
            return;
        }
        let mut target_cursor = 0usize;
        for id in self.references.indices() {
            if self.is_pre_resolved_import_equals_target(&mut target_cursor, id) {
                continue;
            }
            let reference = self.references[id];
            let name = tree.get_utf8(*self.references.name(id)).as_bytes();
            let query = NameLookupQuery {
                scope: reference.scope,
                name,
                space: reference.flags.space,
            };
            let lexical = LexicalLookup {
                scopes: scopes.data_slice(),
                function_bodies: scopes.function_body_slice(),
                symbols: &self.symbols,
                internal_names: &self.internal_names,
                scope_maps: &self.scope_maps,
            };
            let resolved = lookup_lexical_name::<TS_LOOKUP, FILTER_BY_SPACE>(
                lexical,
                Some(import_alias_spaces),
                query,
            );
            if reference.flags.space == ReferenceSpace::Any {
                self.references[id].flags = self.resolved_reference_flags(
                    reference,
                    query.name,
                    resolved,
                    lexical,
                    import_alias_spaces,
                    None,
                );
            }
            self.references[id].symbol = resolved;
            if let Some(symbol) = resolved {
                use_ranges[symbol].len += 1;
            }
        }
    }

    fn resolve_javascript_references(
        &mut self,
        tree: &Ast<'a>,
        scopes: &ScopeTable<'_>,
        use_ranges: &mut UseRanges,
    ) {
        #[derive(Clone, Copy)]
        struct ScopeJump {
            effective: Option<ScopeId>,
            next: Option<ScopeId>,
        }

        const EMPTY_JUMP: ScopeJump = ScopeJump {
            effective: None,
            next: None,
        };

        // JavaScript name lookup can skip scopes without bindings: record,
        // for every scope, its nearest binding scope (`effective`) and the
        // nearest binding ancestor of `effective` (`next`). Keep the original
        // tree for public queries and `arguments` lookup.
        let scope_count = scopes.len();
        let mut stack_jumps = [EMPTY_JUMP; 64];
        let mut heap_jumps = Vec::new();
        let jumps: &mut [ScopeJump] = if scope_count <= stack_jumps.len() {
            &mut stack_jumps[..scope_count]
        } else {
            heap_jumps.resize(scope_count, EMPTY_JUMP);
            &mut heap_jumps
        };
        for (id, scope) in scopes.data_slice().iter_enumerated() {
            let parent_jump = scope.parent.map(|parent| {
                debug_assert!(parent.index() < id.index());
                jumps[parent.index()]
            });
            let jump = if self.scope_maps[id].is_empty() {
                parent_jump.unwrap_or(EMPTY_JUMP)
            } else {
                ScopeJump {
                    effective: Some(id),
                    next: parent_jump.and_then(|jump| jump.effective),
                }
            };
            jumps[id.index()] = jump;
        }

        #[cold]
        #[inline(never)]
        fn resolve_arguments(
            scopes: &ScopeTable<'_>,
            symbols: &SymbolTable<'_>,
            internal_names: &crate::InternalNames<'_>,
            scope_maps: &ScopeMaps<'_>,
            scope: ScopeId,
            name: &[u8],
            space: ReferenceSpace,
        ) -> Option<SymbolId> {
            let lexical = LexicalLookup {
                scopes: scopes.data_slice(),
                function_bodies: scopes.function_body_slice(),
                symbols,
                internal_names,
                scope_maps,
            };
            let query = NameLookupQuery { scope, name, space };
            lookup_lexical_name::<false, false>(lexical, None, query)
        }

        let scope_maps = &self.scope_maps;
        let symbols = &self.symbols;
        let internal_names = &self.internal_names;

        let (references, names) = self.references.as_slices_mut();
        for (reference, &ref_name) in references.iter_mut().zip(names.iter()) {
            debug_assert!(matches!(
                reference.flags.space,
                ReferenceSpace::Value | ReferenceSpace::Any
            ));
            let name = tree.get_utf8(ref_name).as_bytes();
            let resolved_symbol = if name == b"arguments" {
                resolve_arguments(
                    scopes,
                    symbols,
                    internal_names,
                    scope_maps,
                    reference.scope,
                    name,
                    reference.flags.space,
                )
            } else {
                let jump = jumps[reference.scope.index()];
                if let Some(first) = jump.effective {
                    let query = NameQuery::new(name);
                    if query.is_inline() {
                        let (hash, w0, w1, w2) = (query.hash, query.w0, query.w1, query.w2);
                        if let Some(sym) = scope_maps[first].get_inline(hash, w0, w1, w2) {
                            Some(sym)
                        } else if let Some(mut current) = jump.next {
                            let mut found = None;
                            loop {
                                if let Some(sym) = scope_maps[current].get_inline(hash, w0, w1, w2)
                                {
                                    found = Some(sym);
                                    break;
                                }
                                let Some(next) = jumps[current.index()].next else {
                                    break;
                                };
                                current = next;
                            }
                            found
                        } else {
                            None
                        }
                    } else {
                        let hash = query.hash;
                        if let Some(sym) = scope_maps[first].get_heap(hash, name) {
                            Some(sym)
                        } else if let Some(mut current) = jump.next {
                            let mut found = None;
                            loop {
                                if let Some(sym) = scope_maps[current].get_heap(hash, name) {
                                    found = Some(sym);
                                    break;
                                }
                                let Some(next) = jumps[current.index()].next else {
                                    break;
                                };
                                current = next;
                            }
                            found
                        } else {
                            None
                        }
                    }
                } else {
                    None
                }
            };

            if let Some(symbol) = resolved_symbol {
                if reference.flags.space == ReferenceSpace::Any
                    && !symbols.flags(symbol).visible_in(ReferenceSpace::Value)
                {
                    reference.flags = reference.flags.no_access();
                }
                reference.symbol = Some(symbol);
                use_ranges[symbol].len += 1;
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn resolved_reference_flags(
        &self,
        reference: Reference,
        name: &[u8],
        resolved: Option<SymbolId>,
        lexical: LexicalLookup<'_, '_>,
        import_alias_spaces: &ArenaHashMap<'a, SymbolId, TsSpaceMask>,
        ts: Option<&TsNameLookup<'_, '_>>,
    ) -> ReferenceFlags {
        debug_assert_eq!(reference.flags.space, ReferenceSpace::Any);
        let Some(symbol) = resolved else {
            return reference.flags;
        };
        if symbol_visible_in(
            &self.symbols,
            import_alias_spaces,
            symbol,
            ReferenceSpace::Value,
        ) {
            return reference.flags;
        }
        let value_query = NameLookupQuery {
            scope: reference.scope,
            name,
            space: ReferenceSpace::Value,
        };
        let has_outer_value = match ts {
            Some(ts) => lookup_name_in_scopes(lexical, ts, value_query).is_some(),
            None => lookup::lookup_lexical_name_ts(lexical, Some(import_alias_spaces), value_query)
                .is_some(),
        };
        if has_outer_value {
            reference.flags
        } else {
            reference.flags.no_access()
        }
    }
}

#[cold]
#[inline(never)]
fn declare_occupied_binding<'a>(
    symbols: &mut SymbolTable<'a>,
    redeclarations: &mut Redeclarations<'a>,
    allocator: &'a Allocator,
    existing_slot: &mut SymbolId,
    declaration_id: DeclarationId,
    declaration_flags: SymbolFlags,
    excludes: SymbolFlags,
) -> SymbolId {
    let existing = *existing_slot;
    let existing_flags = *symbols.flags(existing);
    // The internal name shares the function scope, but is shadowed
    // rather than redeclared by parameters and local declarations.
    // Keep its symbol and AST identity while replacing the name map.
    if existing_flags.intersects(SymbolFlags::INTERNAL_NAME) {
        let symbol_name = *symbols.name(existing);
        let new_id = symbols.next_idx();
        symbols.push(declaration_flags, declaration_id, symbol_name);
        *existing_slot = new_id;
        new_id
    } else {
        let merges = !existing_flags.intersects(excludes);
        if merges {
            *symbols.flags_mut(existing) = merge_symbol_flags(existing_flags, declaration_flags);
        }
        redeclarations
            .entry(existing)
            .or_insert_with(|| ArenaVec::with_capacity_in(1, allocator))
            .push(declaration_id);
        existing
    }
}

#[derive(Clone, Copy)]
enum ImportEqualsState {
    Pending,
    Resolving,
    Resolved {
        symbol: Option<SymbolId>,
        has_static_property: bool,
    },
}

struct ImportEqualsFrame<'a> {
    index: usize,
    segments: Vec<&'a [u8]>,
    seg_idx: usize,
    owner: Option<SymbolId>,
    has_static_property: bool,
}

#[derive(Clone, Copy)]
struct ImportEqualsTerminal {
    symbol: SymbolId,
    has_static_property: bool,
}

fn collect_import_equals_segments<'a>(
    tree: &Ast<'a>,
    entry: TsImportEqualsTarget,
) -> Vec<&'a [u8]> {
    if entry.target_reference == entry.root_reference {
        return Vec::new();
    }
    let TsModuleReferenceData::TsTypeName(type_name) =
        tree.ts_module_reference_data(entry.declaration.module_reference(tree))
    else {
        return Vec::new();
    };
    let TsTypeNameData::TsQualifiedName(mut qualified) = tree.ts_type_name_data(type_name) else {
        return Vec::new();
    };
    let mut segments = Vec::new();
    loop {
        segments.push(tree.get_utf8(qualified.right(tree).name(tree)).as_bytes());
        match tree.ts_qualified_name_left_data(qualified.left(tree)) {
            TsQualifiedNameLeftData::TsQualifiedName(left) => qualified = left,
            _ => break,
        }
    }
    segments.reverse();
    segments
}

fn step_resolved_alias(
    alias_indices: &HashMap<SymbolId, usize, FxBuildHasher>,
    states: &[ImportEqualsState],
    symbol: SymbolId,
) -> Option<Option<SymbolId>> {
    let &index = alias_indices.get(&symbol)?;
    match states[index] {
        ImportEqualsState::Resolved { symbol: next, .. } => Some(next),
        ImportEqualsState::Pending | ImportEqualsState::Resolving => None,
    }
}

fn follow_resolved_aliases(
    alias_indices: &HashMap<SymbolId, usize, FxBuildHasher>,
    states: &[ImportEqualsState],
    start: SymbolId,
    first_next: Option<SymbolId>,
) -> Option<SymbolId> {
    let mut slow = Some(start);
    let mut fast = first_next;
    while let Some(next) = fast {
        let Some(step1) = step_resolved_alias(alias_indices, states, next) else {
            break;
        };
        fast = step1;
        if fast == slow {
            return None;
        }
        let Some(next2) = fast else {
            break;
        };
        let Some(step2) = step_resolved_alias(alias_indices, states, next2) else {
            break;
        };
        fast = step2;
        slow = slow.and_then(|symbol| step_resolved_alias(alias_indices, states, symbol).flatten());
        if fast == slow {
            return None;
        }
    }
    fast
}

fn compute_import_equals_terminals(
    alias_indices: &HashMap<SymbolId, usize, FxBuildHasher>,
    states: &[ImportEqualsState],
    terminals: &mut [Option<ImportEqualsTerminal>],
    visited_flag: &mut [u8],
    path: &mut Vec<usize>,
) {
    terminals.fill(None);
    visited_flag.fill(0);
    for root in 0..states.len() {
        if visited_flag[root] != 0 {
            continue;
        }
        let mut cur = root;
        let mut resolved = loop {
            visited_flag[cur] = 1;
            path.push(cur);
            let ImportEqualsState::Resolved {
                symbol: Some(symbol),
                has_static_property,
            } = states[cur]
            else {
                break None;
            };
            let Some(&next) = alias_indices.get(&symbol) else {
                break Some(ImportEqualsTerminal {
                    symbol,
                    has_static_property,
                });
            };
            match visited_flag[next] {
                0 => cur = next,
                1 => break None,
                _ => break terminals[next],
            }
        };
        for idx in path.drain(..).rev() {
            visited_flag[idx] = 2;
            if let Some(terminal) = &mut resolved
                && let ImportEqualsState::Resolved {
                    has_static_property: true,
                    ..
                } = states[idx]
            {
                terminal.has_static_property = true;
            }
            terminals[idx] = resolved;
        }
    }
}

fn import_pending(kind: ImportOrExportKind, scope: ScopeId) -> PendingBinding {
    PendingBinding {
        flags: if kind == ImportOrExportKind::Type {
            SymbolFlags::TYPE_IMPORT
        } else {
            SymbolFlags::IMPORT
        },
        excludes: Excludes::IMPORT_BINDING,
        scope,
    }
}

fn infer_owner(scope: &ScopeTable<'_>, current_scope: ScopeId) -> ScopeId {
    // Like TS7's getInferTypeContainer, select the nearest conditional whose
    // extends subtree contains the declaration, even across nested branches.
    for id in scope.ancestors(Some(current_scope)) {
        let region = scope.get(id);
        if region.kind == ScopeKind::TsConditionalExtends {
            return region
                .parent
                .expect("an extends view has a conditional owner");
        }
    }
    current_scope
}

fn collect_ts_module_path(
    tree: &Ast<'_>,
    qualified: TsQualifiedName,
    members: &mut Vec<(AstWtf8, NodeId, NodeId)>,
) -> Option<NodeId> {
    let root = match tree.ts_qualified_name_left_data(qualified.left(tree)) {
        TsQualifiedNameLeftData::BindingIdentifier(identifier) => identifier.node_id(),
        TsQualifiedNameLeftData::TsQualifiedName(left) => {
            collect_ts_module_path(tree, left, members)?
        }
        TsQualifiedNameLeftData::IdentifierReference(_)
        | TsQualifiedNameLeftData::IdentifierName(_)
        | TsQualifiedNameLeftData::ThisExpression(_) => return None,
    };
    let right = qualified.right(tree);
    members.push((
        right.name(tree).into(),
        right.node_id(),
        qualified.node_id(),
    ));
    Some(root)
}

// Walks a JSX tag name to its leftmost JsxIdentifier. Returns None for
// namespaced names (`<svg:path>`) and non-tag shapes.
fn jsx_tag_root(tree: &Ast<'_>, name: JsxElementNameData) -> Option<JsxIdentifier> {
    let mut current = name;
    loop {
        match current {
            JsxElementNameData::JsxIdentifier(identifier) => return Some(identifier),
            JsxElementNameData::JsxMemberExpression(member) => {
                match tree.jsx_member_expression_object_data(member.object(tree)) {
                    JsxMemberExpressionObjectData::JsxIdentifier(jsx_identifier) => {
                        current = JsxElementNameData::JsxIdentifier(jsx_identifier)
                    }
                    JsxMemberExpressionObjectData::JsxMemberExpression(jsx_member_expression) => {
                        current = JsxElementNameData::JsxMemberExpression(jsx_member_expression)
                    }
                }
            }
            JsxElementNameData::JsxNamespacedName(_) => return None,
        }
    }
}

// TypeScript gives an ambient namespace body an implicit export context unless
// it contains an export declaration or export assignment. `export as
// namespace` does not change that context.
fn ts_module_has_export_declarations(
    tree: &Ast<'_>,
    body: Option<swc_next_ecma_ast::TsModuleBody>,
) -> bool {
    let Some(body) = body else {
        return false;
    };
    match tree.kind_data(body.node_id()) {
        NodeKindData::TsModuleBlock(block) => block.body(tree).iter().any(|statement| {
            let statement = tree.get_node_in_sub_range(statement).node_id();
            ts_statement_is_export_declaration(tree, statement)
        }),
        NodeKindData::TsModuleDeclaration(declaration) => {
            ts_module_has_export_declarations(tree, declaration.body(tree))
        }
        _ => false,
    }
}

fn ts_statement_is_export_declaration(tree: &Ast, statement: NodeId) -> bool {
    match tree.kind_data(statement) {
        NodeKindData::ExportNamedDeclaration(export) => export.declaration(tree).is_none(),
        NodeKindData::ExportDefaultDeclaration(export) => {
            export.declaration(tree).as_expr(tree).is_some()
        }
        NodeKindData::ExportAllDeclaration(_) | NodeKindData::TsExportAssignment(_) => true,
        _ => false,
    }
}

fn symbol_flags_clear_const_enum_only(flags: SymbolFlags) -> bool {
    flags.intersects(SymbolFlags::FUNCTION | SymbolFlags::CLASS | SymbolFlags::REGULAR_ENUM)
        || flags.contains(SymbolFlags::VALUE_MODULE)
            && !flags.contains(SymbolFlags::CONST_ENUM_ONLY_MODULE)
}

fn merge_symbol_flags(existing: SymbolFlags, incoming: SymbolFlags) -> SymbolFlags {
    let mut merged = existing.merge(incoming);
    if merged.contains(SymbolFlags::CONST_ENUM_ONLY_MODULE)
        && (symbol_flags_clear_const_enum_only(existing)
            || symbol_flags_clear_const_enum_only(incoming))
    {
        merged.remove(SymbolFlags::CONST_ENUM_ONLY_MODULE);
    }
    // An overload implementation emits at runtime, so the merged symbol is
    // non-ambient.
    merged.set(
        SymbolFlags::AMBIENT,
        existing.contains(SymbolFlags::AMBIENT) && incoming.contains(SymbolFlags::AMBIENT),
    );
    merged
}

fn ts_declaration_spaces(flags: SymbolFlags) -> TsDeclarationSpaces {
    if flags.intersects(SymbolFlags::ANY_IMPORT) {
        // TypeScript derives import-clause and namespace-import spaces from
        // the resolved target. This single-file binder intentionally does not
        // invent those target meanings when module resolution is unavailable.
        return TsDeclarationSpaces::empty();
    }

    let mut spaces = TsDeclarationSpaces::empty();
    if flags.intersects(SymbolFlags::INTERFACE | SymbolFlags::TYPE_ALIAS | SymbolFlags::ENUM_MEMBER)
    {
        spaces.insert(TsDeclarationSpaces::TYPE);
    }
    if flags.intersects(SymbolFlags::CLASS | SymbolFlags::REGULAR_ENUM | SymbolFlags::CONST_ENUM) {
        spaces.insert(TsDeclarationSpaces::VALUE | TsDeclarationSpaces::TYPE);
    }
    if flags.contains(SymbolFlags::VALUE_MODULE) {
        spaces.insert(TsDeclarationSpaces::VALUE | TsDeclarationSpaces::NAMESPACE);
    } else if flags.contains(SymbolFlags::NAMESPACE_MODULE) {
        spaces.insert(TsDeclarationSpaces::NAMESPACE);
    }
    if flags.intersects(
        SymbolFlags::FUNCTION_SCOPED_VAR
            | SymbolFlags::BLOCK_SCOPED_VAR
            | SymbolFlags::FUNCTION
            | SymbolFlags::ENUM_MEMBER,
    ) {
        spaces.insert(TsDeclarationSpaces::VALUE);
    }
    spaces
}

fn is_numeric_property_key(tree: &Ast<'_>, node: NodeId) -> bool {
    match tree.kind_data(node) {
        NodeKindData::NumericLiteral(_) => true,
        NodeKindData::UnaryExpression(unary) => {
            matches!(
                unary.operator(tree),
                swc_next_ecma_ast::UnaryOperator::Positive
                    | swc_next_ecma_ast::UnaryOperator::Negate
            ) && matches!(
                tree.kind_data(crate::ecmascript::unwrap_parentheses(
                    tree,
                    unary.argument(tree).node_id(),
                )),
                NodeKindData::NumericLiteral(_)
            )
        }
        _ => false,
    }
}

fn text_member_name(tree: &Ast<'_>, node: NodeId, computed: bool) -> Option<AstWtf8> {
    match tree.kind_data(node) {
        NodeKindData::IdentifierName(identifier) if !computed => Some(identifier.name(tree).into()),
        NodeKindData::StringLiteral(literal) => Some(literal.value(tree)),
        NodeKindData::TemplateLiteral(template)
            if template.expressions(tree).is_empty() && template.quasis(tree).len() == 1 =>
        {
            let quasi_id = template.quasis(tree).iter().next()?;
            let quasi = tree.get_node_in_sub_range(quasi_id);
            (!quasi.is_cooked_undefined(tree)).then(|| quasi.cooked(tree))
        }
        _ => None,
    }
}
