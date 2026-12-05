use std::{iter, mem, ops::Range};

use hashbrown::hash_map::Entry;
use rustc_hash::FxHashMap;
use swc_next_allocator::{
    Allocator,
    hash_map::HashMap as ArenaHashMap,
    hash_set::HashSet as ArenaHashSet,
    vec::{ArenaIndexVec, ArenaVec},
};
use swc_next_ecma_ast::{Ast, ScopeId, SymbolId};

use crate::common::resolver::context::Resolver;

pub(in crate::common::rename) const RESERVED_NAN: u8 = 1 << 0;
pub(in crate::common::rename) const RESERVED_INFINITY: u8 = 1 << 1;

pub(in crate::common::rename) struct Scope<'ast> {
    pub(in crate::common::rename) function: bool,
    pub(in crate::common::rename) is_expr_name: bool,
    pub(in crate::common::rename) reserved: u8,
    id: ScopeId,
    used_symbols: ArenaVec<'ast, SymbolId>,
    // Positions of uses in this scope and its descendants.
    uses: Range<usize>,
    pub(in crate::common::rename) queue: ArenaVec<'ast, SymbolId>,
    pub(in crate::common::rename) children: ArenaVec<'ast, Scope<'ast>>,
}

impl<'ast> Scope<'ast> {
    pub(in crate::common::rename) fn new(
        id: ScopeId,
        function: bool,
        allocator: &'ast Allocator,
    ) -> Self {
        Self {
            function,
            is_expr_name: false,
            reserved: 0,
            id,
            used_symbols: allocator.vec(),
            uses: 0..0,
            queue: allocator.vec(),
            children: allocator.vec(),
        }
    }

    #[inline]
    fn is_reserved(&self, name: &str) -> bool {
        self.reserved != 0
            && ((self.reserved & RESERVED_NAN != 0 && name == "NaN")
                || (self.reserved & RESERVED_INFINITY != 0 && name == "Infinity"))
    }

    /// SWC declaration queue: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/scope.rs#L60>.
    /// SWC var hoisting: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/mod.rs#L53>.
    pub(in crate::common::rename) fn add_decl(
        &mut self,
        id: SymbolId,
        decl_scope: &mut ArenaIndexVec<'ast, SymbolId, Option<ScopeId>>,
    ) {
        self.add_usage(id);
        match decl_scope[id] {
            None => {
                decl_scope[id] = Some(self.id);
                self.queue.push(id);
            }
            Some(prev) if prev != self.id && !self.queue.contains(&id) => {
                self.queue.push(id);
            }
            _ => {}
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/scope.rs#L82>.
    pub(in crate::common::rename) fn add_usage(&mut self, id: SymbolId) {
        if self.used_symbols.last().copied() != Some(id) {
            self.used_symbols.push(id);
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/scope.rs#L99>.
    pub(in crate::common::rename) fn prepare_renaming(
        &mut self,
        symbols: &mut ScopeSymbolsBuilder<'ast>,
    ) {
        let start = symbols.add_scope(&self.used_symbols);
        for child in &mut self.children {
            child.prepare_renaming(symbols);
            self.reserved |= child.reserved;
        }
        self.uses = start..symbols.symbols.len();
    }

    /// SWC scope traversal: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/scope.rs#L113>.
    /// SWC name assignment: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/scope.rs#L154>.
    pub(in crate::common::rename) fn rename_in_normal_mode(
        &self,
        ast: &'ast Ast<'ast>,
        resolver: &Resolver,
        unresolved: &ArenaHashSet<'ast, &'ast str>,
        assignments: &mut Assignments<'ast>,
        symbols: &ScopeSymbols<'ast>,
    ) {
        if !self.queue.is_empty() {
            let mut latest: Option<ArenaHashMap<'ast, &'ast str, usize>> = None;
            let track_latest = self.queue.len() > 1;
            for &id in &self.queue {
                let original = ast.get_utf8(resolver.symbol_name(id));
                if original == "eval" || assignments.assigned[id].is_some() {
                    continue;
                }
                let mut index = latest
                    .as_ref()
                    .and_then(|map| map.get(original).copied())
                    .unwrap_or(0);
                loop {
                    let (name, owned): (&'ast str, Option<String>) = if index == 0 {
                        (original, None)
                    } else {
                        let s = format!("{original}{index}");
                        let interned = ast.allocator().alloc_str(&s);
                        (interned, Some(s))
                    };
                    index += 1;
                    if (unresolved.contains(name)
                        && (!self.is_expr_name
                            || self.captures_kept_name(ast, resolver, name, id, symbols)))
                        || self.is_reserved(name)
                    {
                        continue;
                    }
                    if assignments.conflicts(name, &self.uses, symbols) {
                        continue;
                    }
                    if track_latest && index > 1 {
                        latest
                            .get_or_insert_with(|| ArenaHashMap::new_in(ast.allocator()))
                            .insert(original, index);
                    }
                    assignments.insert(id, name, owned);
                    break;
                }
            }
        }
        for child in &self.children {
            child.rename_in_normal_mode(ast, resolver, unresolved, assignments, symbols);
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/scope.rs#L253>.
    fn captures_kept_name(
        &self,
        ast: &Ast<'ast>,
        resolver: &Resolver,
        symbol: &str,
        except: SymbolId,
        symbols: &ScopeSymbols<'ast>,
    ) -> bool {
        symbols.symbols[self.uses.clone()].iter().any(|&used| {
            let name = ast.get_utf8(resolver.symbol_name(used));
            name == "eval"
                || (name == symbol
                    && used != except
                    && !self.children.iter().any(|child| child.declares(used)))
        })
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/scope.rs#L274>.
    fn declares(&self, id: SymbolId) -> bool {
        self.queue.contains(&id) || self.children.iter().any(|child| child.declares(id))
    }
}

pub(in crate::common::rename) struct ScopeSymbolsBuilder<'ast> {
    symbols: ArenaVec<'ast, SymbolId>,
    // Each nonempty scope starts at a distinct offset in symbols.
    last_scope_start: ArenaIndexVec<'ast, SymbolId, usize>,
    counts: ArenaIndexVec<'ast, SymbolId, usize>,
}

impl<'ast> ScopeSymbolsBuilder<'ast> {
    pub(in crate::common::rename) fn new(symbol_count: usize, allocator: &'ast Allocator) -> Self {
        Self {
            symbols: ArenaVec::with_capacity_in(symbol_count, allocator),
            last_scope_start: ArenaIndexVec::from_iter_in(
                iter::repeat_n(usize::MAX, symbol_count),
                allocator,
            ),
            counts: ArenaIndexVec::from_iter_in(iter::repeat_n(0, symbol_count), allocator),
        }
    }

    fn add_scope(&mut self, symbols: &[SymbolId]) -> usize {
        let start = self.symbols.len();
        for &symbol in symbols {
            if self.last_scope_start[symbol] != start {
                self.last_scope_start[symbol] = start;
                self.counts[symbol] += 1;
                self.symbols.push(symbol);
            }
        }
        start
    }

    pub(in crate::common::rename) fn finish(self) -> ScopeSymbols<'ast> {
        let Self {
            symbols,
            counts: mut ends,
            ..
        } = self;
        // Turn counts into write offsets. Filling the index advances them to
        // the exclusive end of each symbol's sorted positions.
        let mut start = 0;
        for count in &mut ends {
            start += mem::replace(count, start);
        }
        let mut positions = ArenaVec::from_iter_in(iter::repeat_n(0, start), symbols.bump());
        for (position, &symbol) in symbols.iter().enumerate() {
            positions[ends[symbol]] = position;
            ends[symbol] += 1;
        }
        ScopeSymbols {
            symbols,
            ends,
            positions,
        }
    }
}

pub(in crate::common::rename) struct ScopeSymbols<'ast> {
    symbols: ArenaVec<'ast, SymbolId>,
    ends: ArenaIndexVec<'ast, SymbolId, usize>,
    positions: ArenaVec<'ast, usize>,
}

impl ScopeSymbols<'_> {
    fn contains(&self, scope: &Range<usize>, symbol: SymbolId) -> bool {
        let ends = self.ends.as_raw_slice();
        let start = if symbol.index() == 0 {
            0
        } else {
            ends[symbol.index() - 1]
        };
        let positions = &self.positions[start..self.ends[symbol]];
        let first = positions.partition_point(|&position| position < scope.start);
        positions
            .get(first)
            .is_some_and(|&position| position < scope.end)
    }
}

enum SymbolGroup<'ast> {
    One(SymbolId),
    Many(ArenaVec<'ast, SymbolId>),
}

pub(in crate::common::rename) struct Assignments<'ast> {
    reverse: ArenaHashMap<'ast, &'ast str, SymbolGroup<'ast>>,
    // The first symbol assigned to a name identifies that group in both indexes.
    assigned: ArenaIndexVec<'ast, SymbolId, Option<SymbolId>>,
    pub(in crate::common::rename) renames: FxHashMap<SymbolId, String>,
}

impl<'ast> Assignments<'ast> {
    pub(in crate::common::rename) fn new(symbol_count: usize, allocator: &'ast Allocator) -> Self {
        Self {
            reverse: ArenaHashMap::with_capacity_in(symbol_count, allocator),
            assigned: ArenaIndexVec::from_iter_in(iter::repeat_n(None, symbol_count), allocator),
            renames: FxHashMap::default(),
        }
    }

    fn insert(&mut self, id: SymbolId, name: &'ast str, owned: Option<String>) {
        if let Some(owned) = owned {
            self.renames.insert(id, owned);
        }
        let allocator = self.assigned.bump();
        match self.reverse.entry(name) {
            Entry::Vacant(entry) => {
                entry.insert(SymbolGroup::One(id));
                self.assigned[id] = Some(id);
            }
            Entry::Occupied(mut entry) => match entry.get_mut() {
                group @ SymbolGroup::One(_) => {
                    let SymbolGroup::One(first) = *group else {
                        unreachable!()
                    };
                    let mut vec = ArenaVec::with_capacity_in(2, allocator);
                    vec.push(first);
                    vec.push(id);
                    *group = SymbolGroup::Many(vec);
                    self.assigned[id] = Some(first);
                }
                SymbolGroup::Many(vec) => {
                    self.assigned[id] = Some(vec[0]);
                    vec.push(id);
                }
            },
        }
    }

    /// SWC conflict check: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/rename/analyzer/scope.rs#L278>.
    fn conflicts(&self, name: &str, scope: &Range<usize>, symbols: &ScopeSymbols<'ast>) -> bool {
        let Some(group) = self.reverse.get(name) else {
            return false;
        };
        // The symbol being assigned is absent from all groups.
        match group {
            SymbolGroup::One(other) => symbols.contains(scope, *other),
            SymbolGroup::Many(vec) => {
                if vec.len() > scope.len() {
                    let first = Some(vec[0]);
                    symbols.symbols[scope.clone()]
                        .iter()
                        .any(|&other| self.assigned[other] == first)
                } else {
                    vec.iter().any(|&other| symbols.contains(scope, other))
                }
            }
        }
    }
}
