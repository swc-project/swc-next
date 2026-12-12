//! Lexical and shared TypeScript member lookup.

use std::hash::BuildHasher;

use swc_next_allocator::hash_map::HashMap as ArenaHashMap;
use swc_next_ecma_ast::{ScopeId, SymbolId};

use super::{Range, ReferenceSpace, SymbolFlags, TsContainer, TsSpaceMask};
use crate::{
    ScopeMap, ScopeMaps, Scopes, Symbols,
    scope::{ScopeFlags, ScopeKind},
};

#[derive(Clone, Copy)]
pub(crate) struct NameLookupQuery<'a> {
    pub(crate) scope: ScopeId,
    pub(crate) name: &'a [u8],
    pub(crate) space: ReferenceSpace,
}

impl NameLookupQuery<'_> {
    fn arguments_barrier(self) -> bool {
        self.name == b"arguments"
            && matches!(self.space, ReferenceSpace::Value | ReferenceSpace::Typeof)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct LexicalLookup<'lookup, 'arena> {
    pub(crate) scopes: &'lookup Scopes,
    pub(crate) symbols: &'lookup Symbols,
    pub(crate) internal_names: &'lookup crate::InternalNames<'arena>,
    pub(crate) scope_maps: &'lookup ScopeMaps<'arena>,
}

pub(crate) struct TsNameLookup<'lookup, 'arena> {
    pub(crate) namespace_members: &'lookup ArenaHashMap<'arena, SymbolId, ScopeMap<'arena>>,
    pub(crate) enum_members: &'lookup ArenaHashMap<'arena, SymbolId, ScopeMap<'arena>>,
    pub(crate) scope_containers: &'lookup ArenaHashMap<'arena, ScopeId, Range>,
    pub(crate) containers: &'lookup [TsContainer],
    pub(crate) import_alias_spaces: &'lookup ArenaHashMap<'arena, SymbolId, TsSpaceMask>,
}

#[inline(always)]
pub(crate) fn lookup_name_in_scopes(
    lexical: LexicalLookup<'_, '_>,
    ts: &TsNameLookup<'_, '_>,
    query: NameLookupQuery<'_>,
) -> Option<SymbolId> {
    if ts.scope_containers.is_empty() {
        return lookup_lexical_name::<true, true>(lexical, Some(ts.import_alias_spaces), query);
    }
    lookup_name_with_ts_containers(lexical, ts, query)
}

#[inline(always)]
pub(super) fn lookup_name_with_ts_containers(
    lexical: LexicalLookup<'_, '_>,
    ts: &TsNameLookup<'_, '_>,
    query: NameLookupQuery<'_>,
) -> Option<SymbolId> {
    if lexical.scopes[query.scope]
        .flags
        .contains(ScopeFlags::IN_TS_LOOKUP_VIEW)
    {
        lookup_name_with_ts_containers_policy::<true>(lexical, ts, query)
    } else {
        lookup_name_with_ts_containers_policy::<false>(lexical, ts, query)
    }
}

#[inline(always)]
fn lookup_name_with_ts_containers_policy<const TS_LOOKUP: bool>(
    lexical: LexicalLookup<'_, '_>,
    ts: &TsNameLookup<'_, '_>,
    query: NameLookupQuery<'_>,
) -> Option<SymbolId> {
    let LexicalLookup {
        scopes, symbols, ..
    } = lexical;
    let arguments_barrier = query.arguments_barrier();
    let NameLookupQuery { scope, name, space } = query;
    let hash = rustc_hash::FxBuildHasher.hash_one(name);
    let mut ancestor = Some(scope);
    let mut child_kind = ScopeKind::Block;
    while let Some(current) = ancestor {
        if let Some(symbol) = lookup_scope_binding::<TS_LOOKUP, true>(
            lexical,
            Some(ts.import_alias_spaces),
            current,
            child_kind,
            query,
            hash,
        ) {
            return Some(symbol);
        }
        if scopes[current]
            .flags
            .contains(ScopeFlags::HAS_TS_CONTAINERS)
            && let Some(symbol) =
                lookup_ts_container_member(ts, symbols, current, name, hash, space)
        {
            return Some(symbol);
        }
        if arguments_barrier
            && scopes[current]
                .flags
                .contains(ScopeFlags::ARGUMENTS_BARRIER)
        {
            break;
        }
        child_kind = scopes[current].kind;
        ancestor = scopes[current].parent;
    }
    None
}

#[inline(always)]
pub(super) fn lookup_lexical_name<const TS_LOOKUP: bool, const FILTER_BY_SPACE: bool>(
    lexical: LexicalLookup<'_, '_>,
    import_alias_spaces: Option<&ArenaHashMap<'_, SymbolId, TsSpaceMask>>,
    query: NameLookupQuery<'_>,
) -> Option<SymbolId> {
    let LexicalLookup { scopes, .. } = lexical;
    let arguments_barrier = query.arguments_barrier();
    let NameLookupQuery { scope, name, .. } = query;
    let hash = rustc_hash::FxBuildHasher.hash_one(name);
    let mut ancestor = Some(scope);
    let mut child_kind = ScopeKind::Block;
    while let Some(current) = ancestor {
        if let Some(symbol) = lookup_scope_binding::<TS_LOOKUP, FILTER_BY_SPACE>(
            lexical,
            import_alias_spaces,
            current,
            child_kind,
            query,
            hash,
        ) {
            return Some(symbol);
        }
        if arguments_barrier
            && scopes[current]
                .flags
                .contains(ScopeFlags::ARGUMENTS_BARRIER)
        {
            break;
        }
        child_kind = scopes[current].kind;
        ancestor = scopes[current].parent;
    }
    None
}

// Signature queries inspect permitted declarations in a split body before
// walking outward. Runtime parameter initializers never take this edge.
#[inline(always)]
fn lookup_scope_binding<const TS_LOOKUP: bool, const FILTER_BY_SPACE: bool>(
    lexical: LexicalLookup<'_, '_>,
    import_alias_spaces: Option<&ArenaHashMap<'_, SymbolId, TsSpaceMask>>,
    current: ScopeId,
    child: ScopeKind,
    query: NameLookupQuery<'_>,
    hash: u64,
) -> Option<SymbolId> {
    let LexicalLookup {
        scopes,
        symbols,
        scope_maps,
        ..
    } = lexical;
    // The implicit arguments object shadows an expression or if-branch name,
    // even though both are represented by the same function scope.
    let arguments_barrier = query.arguments_barrier()
        && scopes[current]
            .flags
            .contains(ScopeFlags::ARGUMENTS_BARRIER);
    if TS_LOOKUP
        && is_signature_query(child, query.space)
        && let Some(body) = scopes[current].function_body
        && let Some(symbol) = lookup_scope_name(scope_maps, body, query.name, hash)
        && is_scope_binding_visible::<TS_LOOKUP, FILTER_BY_SPACE>(
            symbols,
            import_alias_spaces,
            symbol,
            child,
            query.space,
            arguments_barrier,
        )
    {
        return Some(symbol);
    }
    let symbol = lookup_scope_name(scope_maps, current, query.name, hash)?;
    if is_scope_binding_visible::<TS_LOOKUP, FILTER_BY_SPACE>(
        symbols,
        import_alias_spaces,
        symbol,
        child,
        query.space,
        arguments_barrier,
    ) {
        return Some(symbol);
    }
    // Flattened internal names remain an outer fallback when a same-named
    // type parameter or a declaration hidden from a signature is rejected.
    let &internal_name = lexical
        .internal_names
        .get(&(current, symbols[symbol].name))?;
    if internal_name == symbol {
        return None;
    }
    is_scope_binding_visible::<TS_LOOKUP, FILTER_BY_SPACE>(
        symbols,
        import_alias_spaces,
        internal_name,
        child,
        query.space,
        arguments_barrier,
    )
    .then_some(internal_name)
}

#[inline(always)]
fn is_scope_binding_visible<const TS_LOOKUP: bool, const FILTER_BY_SPACE: bool>(
    symbols: &Symbols,
    import_alias_spaces: Option<&ArenaHashMap<'_, SymbolId, TsSpaceMask>>,
    symbol: SymbolId,
    child: ScopeKind,
    space: ReferenceSpace,
    arguments_barrier: bool,
) -> bool {
    let flags = symbols[symbol].flags;
    if arguments_barrier
        && flags.intersects(SymbolFlags::FUNCTION_EXPRESSION | SymbolFlags::ANNEX_B_IF_FUNCTION)
    {
        return false;
    }
    if TS_LOOKUP && !binding_visible_from(child, flags, space) {
        return false;
    }
    if !FILTER_BY_SPACE {
        return true;
    }
    match import_alias_spaces {
        Some(spaces) => symbol_visible_in_flags(spaces, symbol, flags, space),
        None => flags.visible_in(space),
    }
}

#[inline(always)]
pub(super) fn lookup_scope_name(
    scope_maps: &ScopeMaps<'_>,
    scope: ScopeId,
    name: &[u8],
    hash: u64,
) -> Option<SymbolId> {
    let bindings = &scope_maps[scope];
    if bindings.is_empty() {
        return None;
    }
    let (_, &symbol) = bindings
        .raw_entry()
        .from_hash(hash, |candidate| *candidate == name)?;
    Some(symbol)
}

fn is_signature_query(kind: ScopeKind, space: ReferenceSpace) -> bool {
    if kind == ScopeKind::TsSignatureParameter
        && matches!(space, ReferenceSpace::Value | ReferenceSpace::Any)
    {
        return false;
    }
    matches!(
        kind,
        ScopeKind::TsTypeParameters
            | ScopeKind::TsSignatureReturn
            | ScopeKind::TsSignatureParameter
    )
}

fn binding_visible_from(child: ScopeKind, flags: SymbolFlags, space: ReferenceSpace) -> bool {
    if child == ScopeKind::TsConditionalExtends {
        return !flags.contains(SymbolFlags::TYPE_PARAMETER);
    }
    if !is_signature_query(child, space) || flags.intersects(SymbolFlags::INTERNAL_NAME) {
        return true;
    }
    // A class or enum has type meaning even when requested through `typeof`.
    // A function merged with an interface does not: only the meanings matched
    // by this query participate in the signature's local-type restriction.
    let meanings = match space {
        ReferenceSpace::Type => SymbolFlags::TYPE_SPACE,
        ReferenceSpace::Value | ReferenceSpace::Typeof => SymbolFlags::VALUE_SPACE,
        ReferenceSpace::Namespace => SymbolFlags::NAMESPACE_SPACE,
        ReferenceSpace::Any => SymbolFlags::all(),
    };
    if flags.intersects(meanings & SymbolFlags::TYPE_SPACE) {
        return flags.contains(SymbolFlags::TYPE_PARAMETER);
    }
    if child == ScopeKind::TsSignatureParameter
        && flags.intersects(SymbolFlags::VARIABLE)
        && !flags.contains(SymbolFlags::PARAMETER)
    {
        return false;
    }
    // Return annotations and type-parameter constraints can see body let/const
    // declarations, but body var declarations remain hidden. Function
    // declarations are visible in all three signature regions.
    if flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR) {
        return child != ScopeKind::TsTypeParameters && flags.contains(SymbolFlags::PARAMETER);
    }
    true
}

#[inline(always)]
fn lookup_ts_container_member(
    ts: &TsNameLookup<'_, '_>,
    symbols: &Symbols,
    scope: ScopeId,
    name: &[u8],
    hash: u64,
    space: ReferenceSpace,
) -> Option<SymbolId> {
    let &range = ts.scope_containers.get(&scope)?;
    let start = range.start as usize;
    for container in &ts.containers[start..start + range.len as usize] {
        let map = if container.is_enum {
            ts.enum_members
        } else {
            ts.namespace_members
        };
        let Some(members) = map.get(&container.owner) else {
            continue;
        };
        let Some((_, &symbol)) = members
            .raw_entry()
            .from_hash(hash, |candidate| *candidate == name)
        else {
            continue;
        };
        let visible = if container.is_enum {
            SymbolFlags::ENUM_MEMBER.visible_in(space)
        } else {
            symbol_visible_in_namespace(symbols, ts.import_alias_spaces, symbol, space)
        };
        if visible {
            return Some(symbol);
        }
    }
    None
}

#[cold]
#[inline(never)]
fn lookup_import_alias_spaces(
    import_alias_spaces: &ArenaHashMap<'_, SymbolId, TsSpaceMask>,
    symbol: SymbolId,
) -> Option<TsSpaceMask> {
    import_alias_spaces.get(&symbol).copied()
}

#[inline(always)]
fn symbol_visible_in_namespace(
    symbols: &Symbols,
    import_alias_spaces: &ArenaHashMap<'_, SymbolId, TsSpaceMask>,
    symbol: SymbolId,
    space: ReferenceSpace,
) -> bool {
    let flags = symbols[symbol].flags;
    if !import_alias_spaces.is_empty()
        && flags.contains(SymbolFlags::IMPORT_EQUALS)
        && let Some(spaces) = lookup_import_alias_spaces(import_alias_spaces, symbol)
    {
        return spaces.visible_in(space);
    }
    (flags - SymbolFlags::ENUM_MEMBER).visible_in(space)
}

#[inline(always)]
fn symbol_visible_in_flags(
    import_alias_spaces: &ArenaHashMap<'_, SymbolId, TsSpaceMask>,
    symbol: SymbolId,
    flags: SymbolFlags,
    space: ReferenceSpace,
) -> bool {
    if !import_alias_spaces.is_empty()
        && flags.contains(SymbolFlags::IMPORT_EQUALS)
        && let Some(spaces) = lookup_import_alias_spaces(import_alias_spaces, symbol)
    {
        return spaces.visible_in(space)
            || (flags.contains(SymbolFlags::ENUM_MEMBER)
                && SymbolFlags::ENUM_MEMBER.visible_in(space));
    }
    flags.visible_in(space)
}

#[inline(always)]
pub(crate) fn symbol_visible_in(
    symbols: &Symbols,
    import_alias_spaces: &ArenaHashMap<'_, SymbolId, TsSpaceMask>,
    symbol: SymbolId,
    space: ReferenceSpace,
) -> bool {
    symbol_visible_in_flags(import_alias_spaces, symbol, symbols[symbol].flags, space)
}
