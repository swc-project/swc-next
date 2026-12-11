//! Identifier mangling for local (and optional top-level) bindings.
//!
//! Assigns the shortest names to the most frequently used bindings using
//! character frequencies from the rest of the file, reusing names in inner
//! scopes that do not reference outer bindings. Top-level names stay intact
//! unless `MangleOptions::top_level` is enabled; exports are always kept.
//!
//! ```js
//! // Before
//! function sum(first, second) {
//!   const total = first + second;
//!   return total;
//! }
//!
//! // After
//! function sum(t, n) {
//!   return t + n;
//! }
//! ```

use std::cmp::Reverse;

use rustc_hash::FxHashSet;
use swc_next_allocator::Idx;
use swc_next_ecma_ast::{
    AssignmentOperator, Ast, AstWtf8, ClassType, Expr, ExprData, FunctionType, NodeId, NodeKind,
    NodeKindData, ScopeId, SymbolId,
};
use swc_next_ecma_semantic::{NameResolution, Semantic, SymbolFlags, scope::ScopeKind};

use crate::{MangleOptions, dynamic::DynamicScopes};

/// Sentinel for a node or symbol that keeps its name, and for an empty list.
const KEPT: u32 = u32::MAX;
/// High-bit tag on `OwnSymbol::tagged_id` for `SymbolFlags::FUNCTION_EXPRESSION`.
const LAST_FLAG: u32 = 1 << 31;
/// Tag on `OwnSymbol::tagged_id` for functions that have an Annex B target.
const ANNEX_B_FLAG: u32 = 1 << 30;
/// Bitmask for the raw `SymbolId` index in `OwnSymbol::tagged_id`.
const ID_MASK: u32 = ANNEX_B_FLAG - 1;
/// Bit on `ScopeState::count_and_flags` for scopes targeted by Annex B hoisting.
const SCOPE_NEEDS_ENCLOSING: u32 = 1 << 31;
/// Bit on `ScopeState::count_and_flags` for scopes owning a `CATCH_VAR` binding.
const SCOPE_HAS_CATCH_VAR: u32 = 1 << 30;
/// Bitmask for the enclosing-symbol count stored in `ScopeState::count_and_flags`.
const SCOPE_COUNT_MASK: u32 = SCOPE_HAS_CATCH_VAR - 1;

/// Compact per-node slot table sized to the number of allocated slots.
#[derive(Default)]
enum NodeSlots {
    #[default]
    Empty,
    U8(Vec<u8>),
    U16(Vec<u16>),
    U32(Vec<u32>),
}

impl NodeSlots {
    #[inline]
    fn get(&self, index: usize) -> Option<usize> {
        match self {
            Self::Empty => None,
            Self::U8(slots) => {
                let slot = *slots.get(index)?;
                (slot != u8::MAX).then_some(usize::from(slot))
            }
            Self::U16(slots) => {
                let slot = *slots.get(index)?;
                (slot != u16::MAX).then_some(usize::from(slot))
            }
            Self::U32(slots) => {
                let slot = *slots.get(index)?;
                (slot != KEPT).then_some(slot as usize)
            }
        }
    }
}

/// New names for the binding and reference nodes of mangled symbols.
#[derive(Default)]
pub(crate) struct Renames {
    /// Slot of each renamed node, indexed by node id.
    nodes: NodeSlots,
    /// Slot of each symbol, or `KEPT`.
    slots: Vec<u32>,
    /// Name of each slot.
    pub(crate) names: Vec<String>,
}

/// Words that cannot name a binding, and names whose bindings behave
/// differently.
const RESERVED: &str = "do if in for let new try var case else enum eval null this true void \
    with await break catch class const false super throw while yield delete export import \
    public return static switch typeof default extends finally package private continue \
    debugger function arguments interface protected implements instanceof";

/// The characters that can start a name, in default order.
const FIRST: &[u8; 54] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ$_";
/// The characters that can continue a name, in default order.
const REST: &[u8; 64] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ$_0123456789";

/// The characters of generated names, ordered so that frequent names use the
/// characters that the rest of the output uses most. Output with fewer
/// distinct characters compresses better.
struct Alphabet {
    first: [u8; 54],
    rest: [u8; 64],
}

impl Alphabet {
    /// Orders the characters by `scores` (aligned with `REST`), most frequent
    /// first. Ties keep the default order.
    fn from_rest_scores(scores: &[i64; 64]) -> Self {
        let mut order: [u8; 64] = std::array::from_fn(|index| index as u8);
        order.sort_by_key(|&index| Reverse(scores[usize::from(index)]));
        let mut rest = [0u8; 64];
        for (dst, index) in rest.iter_mut().zip(order) {
            *dst = REST[usize::from(index)];
        }
        let mut first = [0u8; 54];
        let mut chars = rest.iter().filter(|char| !char.is_ascii_digit());
        first.fill_with(|| *chars.next().unwrap());
        Self { first, rest }
    }

    /// Orders the characters by `frequencies`, most frequent first. Ties keep
    /// the default order.
    #[cfg(test)]
    fn new(frequencies: &[i64; 256]) -> Self {
        let scores = std::array::from_fn(|index| frequencies[usize::from(REST[index])]);
        Self::from_rest_scores(&scores)
    }

    /// Estimates how often each name character occurs in the output from the
    /// source text without the names of mangled symbols (`renamed_chars`), and
    /// builds the alphabet ordered by frequency.
    fn from_source(ast: &Ast<'_>, renamed_chars: &[i64; 256]) -> Self {
        let source = ast.source().as_bytes();
        let mut scores = [0i64; 64];
        if source.len() < SAMPLE_BLOCK {
            let mut table = [0u32; 256];
            for &byte in source {
                table[usize::from(byte)] += 1;
            }
            for (score, &byte) in scores.iter_mut().zip(REST) {
                let index = usize::from(byte);
                *score = i64::from(table[index]) - renamed_chars[index];
            }
        } else {
            // Only the order matters, so a large source is sampled: one block
            // of every `stride`, scaled back up.
            let blocks = source.len().div_ceil(SAMPLE_BLOCK);
            let stride = blocks.div_ceil(SAMPLE_BLOCKS).max(1);
            // Separate tables avoid a dependency between repeated bytes.
            let mut tables = [[0u32; 256]; 4];
            for block in source.chunks(SAMPLE_BLOCK).step_by(stride) {
                let (chunks, remainder) = block.as_chunks::<4>();
                for chunk in chunks {
                    for (table, &byte) in tables.iter_mut().zip(chunk) {
                        table[usize::from(byte)] += 1;
                    }
                }
                for &byte in remainder {
                    tables[0][usize::from(byte)] += 1;
                }
            }
            let stride = stride as i64;
            for (score, &byte) in scores.iter_mut().zip(REST) {
                let index = usize::from(byte);
                let count = i64::from(tables[0][index])
                    + i64::from(tables[1][index])
                    + i64::from(tables[2][index])
                    + i64::from(tables[3][index]);
                *score = count * stride - renamed_chars[index];
            }
        }
        Self::from_rest_scores(&scores)
    }

    /// Writes the `index`th name in order of length into `buf` and returns the
    /// written ASCII bytes. The first character varies fastest.
    #[inline]
    fn write_name<'a>(&self, mut index: usize, buf: &'a mut [u8; 16]) -> &'a [u8] {
        buf[0] = self.first[index % self.first.len()];
        index /= self.first.len();
        let mut len = 1;
        while index > 0 {
            index -= 1;
            buf[len] = self.rest[index % self.rest.len()];
            index /= self.rest.len();
            len += 1;
        }
        &buf[..len]
    }

    /// Returns the `index`th name in order of length. The first character
    /// varies fastest.
    fn name(&self, index: usize) -> String {
        let mut buf = [0u8; 16];
        let bytes = self.write_name(index, &mut buf);
        std::str::from_utf8(bytes)
            .expect("generated names are ASCII")
            .to_owned()
    }
}

/// Returns the `index`th name in order of length, with the characters in
/// default order. The first character varies fastest.
pub(crate) fn name(index: usize) -> String {
    let alphabet = Alphabet {
        first: *FIRST,
        rest: *REST,
    };
    alphabet.name(index)
}

/// The size of a block of source text sampled for character frequencies.
const SAMPLE_BLOCK: usize = 4096;
/// The number of sampled blocks above which blocks are skipped.
const SAMPLE_BLOCKS: usize = 256;

/// Reserved names that mangling must not generate.
///
/// Generated names are ASCII and almost always 1..=3 bytes long (there are
/// 54 + 54*64 + 54*64*64 = 224,694 names of length <= 3), so names longer
/// than 3 bytes are only collected lazily if generation ever reaches length 4.
#[derive(Default)]
struct Reserved<'a> {
    /// Bit `b` is set when the 1-byte ASCII name `[b]` is reserved.
    one_byte: u128,
    /// Packed 2-byte (`b0 | (b1 << 8)`) and 3-byte
    /// (`(1 << 24) | b0 | (b1 << 8) | (b2 << 16)`) ASCII names. Static JS
    /// keywords of length 2 and 3 are checked inline so small inputs avoid
    /// allocating a hash set.
    short: FxHashSet<u32>,
    /// Names of length >= 4, populated lazily on first query of length >= 4.
    long: Option<FxHashSet<&'a [u8]>>,
}

impl<'a> Reserved<'a> {
    #[inline]
    fn insert_short(&mut self, name: &[u8]) {
        match *name {
            [b0] if b0 < 128 => {
                self.one_byte |= 1u128 << b0;
            }
            [b0, b1] if (b0 | b1) < 128 => {
                self.short.insert(u32::from(b0) | (u32::from(b1) << 8));
            }
            [b0, b1, b2] if (b0 | b1 | b2) < 128 => {
                self.short.insert(
                    (1u32 << 24) | u32::from(b0) | (u32::from(b1) << 8) | (u32::from(b2) << 16),
                );
            }
            _ => {}
        }
    }

    #[inline]
    fn contains(
        &mut self,
        name: &[u8],
        ast: &'a Ast<'_>,
        semantic: &Semantic<'_>,
        options: &'a MangleOptions,
        slots: &[u32],
    ) -> bool {
        match *name {
            [b0] => (self.one_byte & (1u128 << b0)) != 0,
            [b0, b1] => {
                matches!([b0, b1], [b'd', b'o'] | [b'i', b'f'] | [b'i', b'n'])
                    || (!self.short.is_empty()
                        && self.short.contains(&(u32::from(b0) | (u32::from(b1) << 8))))
            }
            [b0, b1, b2] => {
                matches!(
                    [b0, b1, b2],
                    [b'f', b'o', b'r']
                        | [b'l', b'e', b't']
                        | [b'n', b'e', b'w']
                        | [b't', b'r', b'y']
                        | [b'v', b'a', b'r']
                ) || (!self.short.is_empty()
                    && self.short.contains(
                        &((1u32 << 24)
                            | u32::from(b0)
                            | (u32::from(b1) << 8)
                            | (u32::from(b2) << 16)),
                    ))
            }
            _ => self.contains_long(name, ast, semantic, options, slots),
        }
    }

    #[cold]
    #[inline(never)]
    fn contains_long(
        &mut self,
        name: &[u8],
        ast: &'a Ast<'_>,
        semantic: &Semantic<'_>,
        options: &'a MangleOptions,
        slots: &[u32],
    ) -> bool {
        let long = self.long.get_or_insert_with(|| {
            let mut set: FxHashSet<&'a [u8]> = RESERVED
                .split_ascii_whitespace()
                .chain(options.reserved.iter().map(String::as_str))
                .map(str::as_bytes)
                .filter(|name| name.len() >= 4)
                .collect();
            for entry in semantic.iter_references() {
                if entry.reference.symbol.is_none() && entry.reference.name.len() >= 4 {
                    set.insert(ast.get_utf8(entry.reference.name).as_bytes());
                }
            }
            for entry in semantic.iter_symbols() {
                if slots[entry.id.index()] == KEPT && entry.symbol.name.len() >= 4 {
                    set.insert(ast.get_wtf8(entry.symbol.name).as_bytes());
                }
            }
            set
        });
        long.contains(name)
    }
}

/// Per-scope state packed together so parent walks and list updates touch one
/// cache line per scope.
#[derive(Clone, Copy)]
struct ScopeState {
    /// Phase 1: parent scope index (`KEPT` for root).
    /// Phase 2+: nearest retained strict ancestor (`KEPT` if none).
    jump: u32,
    /// Head of the own-mangled-symbol list for this scope, or `KEPT`.
    symbol_head: u32,
    /// Phase 3: last symbol that marked this scope.
    /// Phase 4/5: CSR end offset into `enclosing_symbols`.
    mark_or_end: u32,
    /// Low 30 bits store the enclosing-symbol count; upper bits store
    /// `SCOPE_NEEDS_ENCLOSING` and `SCOPE_HAS_CATCH_VAR`.
    count_and_flags: u32,
}

impl ScopeState {
    /// Whether this scope needs enclosing-symbol tracking (it owns at least
    /// one candidate mangled symbol or is an Annex B hoist target).
    #[inline]
    fn is_retained(self) -> bool {
        self.symbol_head != KEPT || (self.count_and_flags & SCOPE_NEEDS_ENCLOSING) != 0
    }
}

#[derive(Clone, Copy)]
struct OwnSymbol {
    /// `id.index() | LAST_FLAG (if function expression) | ANNEX_B_FLAG`.
    tagged_id: u32,
    /// Total occurrences (declarations + uses), or `0` if rejected during the
    /// reference pass.
    count: u32,
    prev: u32,
}

/// Compact per-symbol state read during the sequential reference pass.
#[derive(Clone, Copy)]
struct SymInfo {
    /// Home scope index, or `KEPT` when this symbol keeps its name.
    home: u32,
    /// Most recent retained cross-scope marked for this symbol, initialized to
    /// `home` so home-scope references stay read-only on the fast path.
    last_scope: u32,
}

impl Renames {
    /// Plans names for the symbols of `semantic` that only local code can see.
    ///
    /// Symbols that dynamic name lookup can see keep their names.
    pub(crate) fn build(
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        dynamic: &DynamicScopes,
        options: &MangleOptions,
    ) -> Self {
        let program = ast.root_program().node_id();
        let mut reserved = Reserved::default();
        for name in &options.reserved {
            reserved.insert_short(name.as_bytes());
        }

        let mut scopes = Vec::with_capacity((ast.node_count() / 16).max(4));
        let mut program_scope_0 = None;
        let mut program_scope_1 = None;
        let mut extra_program_scopes = false;
        for entry in semantic.iter_scopes() {
            debug_assert_eq!(scopes.len(), entry.id.index());
            if entry.scope.node == program {
                if program_scope_0.is_none() {
                    program_scope_0 = Some(entry.id);
                } else if program_scope_1.is_none() {
                    program_scope_1 = Some(entry.id);
                } else {
                    extra_program_scopes = true;
                }
            }
            scopes.push(ScopeState {
                jump: entry
                    .scope
                    .parent
                    .map_or(KEPT, |parent| parent.index() as u32),
                symbol_head: KEPT,
                mark_or_end: KEPT,
                count_and_flags: 0,
            });
        }
        let named = named_bindings(ast, semantic, options);

        // Phase 1: classify symbols from their declarations and flags so empty
        // scopes can be path-compressed before marking enclosing occurrences.
        let estimated_symbols = scopes.len().saturating_mul(2).max(4);
        let mut sym_info: Vec<SymInfo> = Vec::with_capacity(estimated_symbols);
        let mut own_symbols: Vec<OwnSymbol> = Vec::with_capacity(estimated_symbols);
        let mut extra_decl_scopes: Vec<(ScopeId, SymbolId)> = Vec::new();
        // The characters of the mangled names in the source text.
        let mut renamed_chars = [0i64; 256];
        for entry in semantic.iter_symbols() {
            let id = entry.id;
            debug_assert_eq!(sym_info.len(), id.index());
            let first_decl = semantic.declaration(entry.symbol.declaration);
            let home = first_decl.scope;
            let flags = entry.symbol.flags;
            let name_id = entry.symbol.name;
            let is_program = Some(home) == program_scope_0
                || Some(home) == program_scope_1
                || (extra_program_scopes && semantic.scope(home).node == program);
            let mut is_kept = keeps_name(
                ast, semantic, dynamic, options, &named, id, home, flags, name_id, is_program,
            ) || ast.node_kind(first_decl.node) != NodeKind::BindingIdentifier;

            let mut decl_count = 1u32;
            if !is_kept {
                let mut declarations = semantic.declarations(id);
                if declarations.len() > 1 {
                    declarations.next();
                    let extra_start = extra_decl_scopes.len();
                    for declaration in declarations {
                        if dynamic.is_visible(declaration.scope)
                            || ast.node_kind(declaration.node) != NodeKind::BindingIdentifier
                        {
                            is_kept = true;
                            break;
                        }
                        if declaration.scope != home {
                            extra_decl_scopes.push((declaration.scope, id));
                        }
                        decl_count += 1;
                    }
                    if is_kept {
                        extra_decl_scopes.truncate(extra_start);
                    }
                }
            }
            if is_kept {
                if name_id.len() <= 3 {
                    reserved.insert_short(ast.get_wtf8(name_id).as_bytes());
                }
                sym_info.push(SymInfo {
                    home: KEPT,
                    last_scope: KEPT,
                });
                continue;
            }

            let count = decl_count + semantic.uses(id).len() as u32;
            for &byte in ast.get_wtf8(name_id).as_bytes() {
                renamed_chars[usize::from(byte)] += i64::from(count);
            }
            let home_idx = home.index() as u32;
            sym_info.push(SymInfo {
                home: home_idx,
                last_scope: home_idx,
            });
            // The name of a function expression is declared first but takes a
            // slot last, so that it does not shift the parameters.
            let last = flags.contains(SymbolFlags::FUNCTION_EXPRESSION);
            let has_annex_b = if let Some(target) = annex_b_target(semantic, flags, home) {
                scopes[target.index()].count_and_flags |= SCOPE_NEEDS_ENCLOSING;
                true
            } else {
                false
            };
            let home_state = &mut scopes[home.index()];
            if flags.contains(SymbolFlags::CATCH_VAR) {
                home_state.count_and_flags |= SCOPE_HAS_CATCH_VAR;
            }
            debug_assert!(id.index() <= ID_MASK as usize);
            let tagged_id = (id.index() as u32)
                | if last { LAST_FLAG } else { 0 }
                | if has_annex_b { ANNEX_B_FLAG } else { 0 };
            own_symbols.push(OwnSymbol {
                tagged_id,
                count,
                prev: home_state.symbol_head,
            });
            home_state.symbol_head = (own_symbols.len() - 1) as u32;
        }
        if own_symbols.is_empty() {
            return Self::default();
        }

        // Phase 2: path-compress `jump` in-place so every scope points straight
        // to its nearest retained strict ancestor, bypassing empty blocks.
        for index in 0..scopes.len() {
            let parent = scopes[index].jump;
            scopes[index].jump = if parent != KEPT {
                let p = parent as usize;
                if scopes[p].is_retained() {
                    parent
                } else {
                    scopes[p].jump
                }
            } else {
                KEPT
            };
        }

        // Phase 3: single sequential pass over cross-scope redeclarations and
        // references to reject invalid/uncertain uses, collect short unresolved
        // names, and record retained enclosing scopes.
        let mut enclosing_pairs: Vec<(u32, SymbolId)> = Vec::new();
        let mut rejected: Vec<u32> = Vec::new();
        for &(decl_scope, id) in &extra_decl_scopes {
            let sym_idx = id.index();
            let info = sym_info[sym_idx];
            if info.home == KEPT {
                continue;
            }
            let s = decl_scope.index() as u32;
            if s != info.home && s != info.last_scope {
                let state = scopes[s as usize];
                let eff = if state.is_retained() { s } else { state.jump };
                if eff != info.last_scope && eff != info.home {
                    if mark_enclosing(&mut scopes, &mut enclosing_pairs, eff, info.home, id) {
                        sym_info[sym_idx].last_scope = eff;
                    } else {
                        sym_info[sym_idx].home = KEPT;
                        rejected.push(sym_idx as u32);
                    }
                }
            }
        }
        for entry in semantic.iter_references() {
            let reference = entry.reference;
            match reference.resolution() {
                NameResolution::Resolved(symbol) => {
                    let sym_idx = symbol.index();
                    let info = sym_info[sym_idx];
                    if info.home == KEPT {
                        continue;
                    }
                    if ast.node_kind(reference.node) != NodeKind::IdentifierReference {
                        sym_info[sym_idx].home = KEPT;
                        rejected.push(sym_idx as u32);
                        continue;
                    }
                    let s = reference.scope.index() as u32;
                    if s != info.home && s != info.last_scope {
                        let state = scopes[s as usize];
                        let eff = if state.is_retained() { s } else { state.jump };
                        if eff != info.last_scope && eff != info.home {
                            if mark_enclosing(
                                &mut scopes,
                                &mut enclosing_pairs,
                                eff,
                                info.home,
                                symbol,
                            ) {
                                sym_info[sym_idx].last_scope = eff;
                            } else {
                                sym_info[sym_idx].home = KEPT;
                                rejected.push(sym_idx as u32);
                            }
                        }
                    }
                }
                NameResolution::Uncertain { .. } => {
                    for symbol in semantic.reference_candidates(entry.id) {
                        let sym_idx = symbol.index();
                        if sym_info[sym_idx].home != KEPT {
                            sym_info[sym_idx].home = KEPT;
                            rejected.push(sym_idx as u32);
                        }
                    }
                }
                NameResolution::Unresolved => {
                    if reference.name.len() <= 3 {
                        reserved.insert_short(ast.get_utf8(reference.name).as_bytes());
                    }
                }
            }
        }

        if !rejected.is_empty() {
            for &sym_idx in &rejected {
                let id = SymbolId::from_usize(sym_idx as usize);
                let name = ast.get_wtf8(semantic.symbol(id).name).as_bytes();
                if name.len() <= 3 {
                    reserved.insert_short(name);
                }
                let count = (semantic.declarations(id).len() + semantic.uses(id).len()) as i64;
                for &byte in name {
                    renamed_chars[usize::from(byte)] -= count;
                }
            }
            for own in &mut own_symbols {
                if sym_info[(own.tagged_id & ID_MASK) as usize].home == KEPT {
                    own.count = 0;
                }
            }
        }
        let symbol_count = sym_info.len();
        drop(sym_info);

        // Phase 4: scatter `(scope, symbol)` pairs into a contiguous CSR table.
        let mut enclosing_symbols: Vec<SymbolId> = Vec::new();
        if !enclosing_pairs.is_empty() {
            let mut offset = 0u32;
            for state in &mut scopes {
                let count = state.count_and_flags & SCOPE_COUNT_MASK;
                state.mark_or_end = offset;
                offset += count;
            }
            debug_assert_eq!(offset as usize, enclosing_pairs.len());
            enclosing_symbols.resize(enclosing_pairs.len(), SymbolId::from_usize(0));
            for &(scope, sym) in &enclosing_pairs {
                let cursor = &mut scopes[scope as usize].mark_or_end;
                enclosing_symbols[*cursor as usize] = sym;
                *cursor += 1;
            }
        }

        // Phase 5: assign slots. Each symbol takes the lowest slot that no
        // symbol of its scope and no enclosed symbol uses. Scopes are created
        // before their descendants, in id order, so ancestor symbols have slots
        // already.
        let mut slots = vec![KEPT; symbol_count];
        let mut blocked: Vec<u32> = Vec::new();
        let mut frequencies: Vec<u32> = Vec::new();
        let mut own: Vec<(u32, u32)> = Vec::new();
        // The slots that the names visible in an Annex B hoist target use.
        let mut hoisted: Option<(ScopeId, Vec<u32>)> = None;
        for scope in 0..scopes.len() {
            let state = scopes[scope];
            if state.symbol_head == KEPT {
                continue;
            }
            // Symbols take slots in declaration order, so the parameters of
            // different functions get the same names, which compresses better.
            let single;
            let scope_symbols: &[(u32, u32)] = if own_symbols[state.symbol_head as usize].prev
                == KEPT
            {
                let item = own_symbols[state.symbol_head as usize];
                if item.count == 0 {
                    continue;
                }
                single = [(item.tagged_id, item.count)];
                &single
            } else {
                own.clear();
                let mut next = state.symbol_head;
                let mut has_last = false;
                while next != KEPT {
                    let item = own_symbols[next as usize];
                    if item.count != 0 {
                        has_last |= (item.tagged_id & LAST_FLAG) != 0;
                        own.push((item.tagged_id, item.count));
                    }
                    next = item.prev;
                }
                if own.is_empty() {
                    continue;
                }
                if has_last {
                    own.sort_unstable_by_key(|&(tagged_id, _)| tagged_id & (LAST_FLAG | ID_MASK));
                } else {
                    own.reverse();
                }
                &own
            };

            let scope_id = ScopeId::from_usize(scope);
            let semantic_scope = semantic.scope(scope_id);
            let stamp = scope as u32;
            let mut has_blocked = false;
            let enclosing_count = (state.count_and_flags & SCOPE_COUNT_MASK) as usize;
            if enclosing_count != 0 {
                if blocked.len() < frequencies.len() {
                    blocked.resize(frequencies.len(), KEPT);
                }
                let end = state.mark_or_end as usize;
                let start = end - enclosing_count;
                for &symbol in &enclosing_symbols[start..end] {
                    let slot = slots[symbol.index()];
                    if slot != KEPT {
                        blocked[slot as usize] = stamp;
                        has_blocked = true;
                    }
                }
            }
            // A `var` declaration in a block also occurs in the blocks it
            // hoists through, where it conflicts with their bindings, as in
            // `{ let a; var a }`. Its home scope is an ancestor hoist target,
            // so its slot is already assigned.
            if !semantic_scope.kind.is_hoist_target() {
                for declaration in semantic.hoisting_declarations(scope_id) {
                    let slot = slots[semantic.declaration(declaration).symbol.index()];
                    if slot != KEPT {
                        if blocked.len() < frequencies.len() {
                            blocked.resize(frequencies.len(), KEPT);
                        }
                        blocked[slot as usize] = stamp;
                        has_blocked = true;
                    }
                }
            }
            // A lexical declaration of a function body or a `catch` block
            // cannot redeclare a parameter even in a separate scope, and the
            // `var` declarations of a separate function body start with the
            // value of the parameter of the same name.
            if let Some(parent) = semantic_scope.parent {
                let parent_state = scopes[parent.index()];
                if parent_state.symbol_head != KEPT
                    && separates_parameters(
                        ast,
                        semantic,
                        semantic_scope.kind,
                        semantic_scope.node,
                        parent,
                        (parent_state.count_and_flags & SCOPE_HAS_CATCH_VAR) != 0,
                    )
                {
                    if blocked.len() < frequencies.len() {
                        blocked.resize(frequencies.len(), KEPT);
                    }
                    let mut next = parent_state.symbol_head;
                    while next != KEPT {
                        let item = own_symbols[next as usize];
                        let slot = slots[(item.tagged_id & ID_MASK) as usize];
                        if slot != KEPT {
                            blocked[slot as usize] = stamp;
                            has_blocked = true;
                        }
                        next = item.prev;
                    }
                }
            }
            let mut slot = 0;
            for &(tagged_id, count) in scope_symbols {
                if has_blocked {
                    while blocked.get(slot) == Some(&stamp) {
                        slot += 1;
                    }
                }
                let mut chosen = slot;
                let id_idx = (tagged_id & ID_MASK) as usize;
                let id = SymbolId::from_usize(id_idx);
                // A sloppy block function that a lexical name keeps from
                // Annex B hoisting can lose that name. Its new name must then
                // be unused where it would hoist to, or the hoisted `var`
                // would overwrite or shadow a binding there.
                if (tagged_id & ANNEX_B_FLAG) != 0
                    && let Some(target) =
                        annex_b_target(semantic, semantic.symbol(id).flags, scope_id)
                {
                    let avoided = match &mut hoisted {
                        Some((scope, avoided)) if *scope == target => avoided,
                        hoisted => {
                            let target_state = scopes[target.index()];
                            let mut avoided = Vec::new();
                            let mut next = target_state.symbol_head;
                            while next != KEPT {
                                let item = own_symbols[next as usize];
                                let s = slots[(item.tagged_id & ID_MASK) as usize];
                                if s != KEPT {
                                    avoided.push(s);
                                }
                                next = item.prev;
                            }
                            let target_enclosing_count =
                                (target_state.count_and_flags & SCOPE_COUNT_MASK) as usize;
                            if target_enclosing_count != 0 {
                                let end = target_state.mark_or_end as usize;
                                let start = end - target_enclosing_count;
                                for &symbol in &enclosing_symbols[start..end] {
                                    let s = slots[symbol.index()];
                                    if s != KEPT {
                                        avoided.push(s);
                                    }
                                }
                            }
                            avoided.sort_unstable();
                            &mut hoisted.insert((target, avoided)).1
                        }
                    };
                    while (has_blocked && blocked.get(chosen) == Some(&stamp))
                        || avoided.binary_search(&(chosen as u32)).is_ok()
                    {
                        chosen += 1;
                    }
                }
                if frequencies.len() <= chosen {
                    frequencies.resize(chosen + 1, 0);
                }
                frequencies[chosen] += count;
                slots[id_idx] = chosen as u32;
                if chosen == slot {
                    slot += 1;
                } else {
                    if blocked.len() <= chosen {
                        blocked.resize(chosen + 1, KEPT);
                    }
                    blocked[chosen] = stamp;
                    has_blocked = true;
                }
            }
        }

        let slot_count = frequencies.len();
        if slot_count == 0 {
            return Self::default();
        }
        let nodes = build_node_slots(ast, semantic, &slots, slot_count);

        let alphabet = Alphabet::from_source(ast, &renamed_chars);
        let mut generated = Vec::with_capacity(slot_count);
        let mut buf = [0u8; 16];
        let mut index = 0;
        while generated.len() < slot_count {
            let candidate = alphabet.write_name(index, &mut buf);
            index += 1;
            if !reserved.contains(candidate, ast, semantic, options, &slots) {
                generated.push(
                    std::str::from_utf8(candidate)
                        .expect("generated names are ASCII")
                        .to_owned(),
                );
            }
        }
        // The most frequently used slots get the shortest names. Names of the
        // same length go to slots in slot order, so that the symbols at the
        // same position in different scopes, such as the first parameters,
        // share a name, which compresses better.
        let names = if generated[0].len() == generated[slot_count - 1].len() {
            generated
        } else {
            let mut order: Vec<u32> = (0..slot_count as u32).collect();
            order.sort_by_key(|&slot| Reverse(frequencies[slot as usize]));
            let mut names = vec![String::new(); slot_count];
            let mut start = 0;
            while start < generated.len() {
                let len = generated[start].len();
                let mut end = start + 1;
                while end < generated.len() && generated[end].len() == len {
                    end += 1;
                }
                let group = &mut order[start..end];
                group.sort_unstable();
                for (&slot, name) in group.iter().zip(&mut generated[start..end]) {
                    names[slot as usize] = std::mem::take(name);
                }
                start = end;
            }
            names
        };
        Self {
            nodes,
            slots,
            names,
        }
    }

    /// The slot of a renamed node.
    #[inline]
    pub(crate) fn slot(&self, node: NodeId) -> Option<usize> {
        self.nodes.get(node.index())
    }

    /// The slot of a renamed symbol. A reference that resolves to the symbol
    /// has the slot of the symbol, which this reads without the node table.
    #[inline]
    pub(crate) fn symbol_slot(&self, symbol: SymbolId) -> Option<usize> {
        let slot = *self.slots.get(symbol.index())?;
        (slot != KEPT).then_some(slot as usize)
    }
}

/// Builds the compact per-node slot table in a single pass over declarations
/// and references.
fn build_node_slots(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    slots: &[u32],
    slot_count: usize,
) -> NodeSlots {
    let node_count = ast.node_count();
    if slot_count <= usize::from(u8::MAX) {
        let mut nodes = vec![u8::MAX; node_count];
        fill_node_slots(&mut nodes, semantic, slots, |slot| slot as u8);
        NodeSlots::U8(nodes)
    } else if slot_count <= usize::from(u16::MAX) {
        let mut nodes = vec![u16::MAX; node_count];
        fill_node_slots(&mut nodes, semantic, slots, |slot| slot as u16);
        NodeSlots::U16(nodes)
    } else {
        let mut nodes = vec![KEPT; node_count];
        fill_node_slots(&mut nodes, semantic, slots, |slot| slot);
        NodeSlots::U32(nodes)
    }
}

#[inline]
fn fill_node_slots<T: Copy>(
    nodes: &mut [T],
    semantic: &Semantic<'_>,
    slots: &[u32],
    convert: impl Fn(u32) -> T,
) {
    for entry in semantic.iter_declarations() {
        let slot = slots[entry.declaration.symbol.index()];
        if slot != KEPT {
            nodes[entry.declaration.node.index()] = convert(slot);
        }
    }
    for entry in semantic.iter_references() {
        if let Some(symbol) = entry.reference.symbol {
            let slot = slots[symbol.index()];
            if slot != KEPT {
                nodes[entry.reference.node.index()] = convert(slot);
            }
        }
    }
}

/// Marks the retained scopes from `start` up to `home`, excluding `home`.
/// Returns `false` if `home` is not an ancestor of `start`.
#[inline(never)]
fn mark_enclosing(
    scopes: &mut [ScopeState],
    enclosing_pairs: &mut Vec<(u32, SymbolId)>,
    start: u32,
    home: u32,
    id: SymbolId,
) -> bool {
    let mark = id.index() as u32;
    let mut current = start;
    while current != KEPT {
        if current == home {
            return true;
        }
        if current < home {
            return false;
        }
        let state = &mut scopes[current as usize];
        // A marked scope means the path above it up to `home` is marked already.
        if state.mark_or_end == mark {
            return true;
        }
        state.mark_or_end = mark;
        debug_assert!((state.count_and_flags & SCOPE_COUNT_MASK) < SCOPE_COUNT_MASK);
        state.count_and_flags += 1;
        let next = state.jump;
        enclosing_pairs.push((current, id));
        current = next;
    }
    false
}

/// Whether the bindings of a scope must not reuse the slots of the
/// parameters in its parent: the separate body of a function with parameter
/// expressions, and the block of a `catch` clause whose parameter has them.
fn separates_parameters(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    kind: ScopeKind,
    node: NodeId,
    parent: ScopeId,
    parent_has_catch_var: bool,
) -> bool {
    match kind {
        ScopeKind::FunctionBody => true,
        ScopeKind::Block if parent_has_catch_var => {
            match ast.kind_data(semantic.scope(parent).node) {
                NodeKindData::CatchClause(catch) => catch.body(ast).node_id() == node,
                _ => false,
            }
        }
        _ => false,
    }
}

/// The scope that the `var` binding of a function declaration would hoist to
/// under Annex B if no lexical declaration of its name prevented it: the
/// function scope of an ordinary sloppy function declared in a block or as the
/// body of an `if` statement.
fn annex_b_target(
    semantic: &Semantic<'_>,
    flags: SymbolFlags,
    home_id: ScopeId,
) -> Option<ScopeId> {
    if !flags.contains(SymbolFlags::FUNCTION)
        || flags.intersects(SymbolFlags::FUNCTION_EXPRESSION | SymbolFlags::NON_ANNEX_B_FUNCTION)
    {
        return None;
    }
    let home = semantic.scope(home_id);
    // The name of an `if` statement body is local to the function's own scope.
    let block = if flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION) {
        semantic.scope(home.parent?)
    } else if home.kind.is_hoist_target() || home.flags.strict {
        return None;
    } else {
        home
    };
    Some(block.hoist_target)
}

/// Whether a symbol must keep its name for a reason other than its
/// occurrences.
#[expect(clippy::too_many_arguments)]
fn keeps_name(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    options: &MangleOptions,
    named: &FxHashSet<SymbolId>,
    id: SymbolId,
    home: ScopeId,
    flags: SymbolFlags,
    name_id: AstWtf8,
    is_program: bool,
) -> bool {
    // Top-level names are visible to other scripts and modules.
    if (is_program && (!options.top_level || flags.contains(SymbolFlags::EXPORTED)))
        // The `name` property of a function or class reads its name.
        || (options.keep_fn_names
            && flags.intersects(SymbolFlags::FUNCTION | SymbolFlags::FUNCTION_EXPRESSION))
        || (options.keep_class_names
            && flags.intersects(SymbolFlags::CLASS | SymbolFlags::CLASS_EXPRESSION))
        // `eval` and `with` look names up at run time.
        || dynamic.is_visible(home)
        || (!named.is_empty() && named.contains(&id))
        // Linked symbols share one name across scopes.
        || semantic.linked_symbols(id).nth(1).is_some()
    {
        return true;
    }
    // `var arguments` keeps the arguments object, and the shorthand `{ __proto__ }`
    // defines an own property where `{ __proto__: a }` sets the prototype.
    // Both names are 9 bytes long, so avoid reading the string pool unless needed.
    if name_id.len() == 9 || !options.reserved.is_empty() {
        let name = ast.get_wtf8(name_id).as_bytes();
        if matches!(name, b"arguments" | b"__proto__")
            || (!options.reserved.is_empty()
                && options
                    .reserved
                    .iter()
                    .any(|reserved| reserved.as_bytes() == name))
        {
            return true;
        }
    }
    false
}

/// The symbols whose bindings give their names to anonymous functions or
/// classes, as in `const a = () => {}`, when `keep_fn_names` or
/// `keep_class_names` keeps the `name` property of these values.
fn named_bindings(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    options: &MangleOptions,
) -> FxHashSet<SymbolId> {
    let mut named = FxHashSet::default();
    if !options.keep_fn_names && !options.keep_class_names {
        return named;
    }
    for index in 0..ast.node_count() {
        let (target, value) = match ast.kind_data(NodeId::from_usize(index)) {
            NodeKindData::VariableDeclarator(declarator) => {
                let Some(init) = declarator.init(ast) else {
                    continue;
                };
                (declarator.id(ast).node_id(), init)
            }
            NodeKindData::FormalParameter(parameter) => {
                let Some(initializer) = parameter.initializer(ast) else {
                    continue;
                };
                (parameter.pattern(ast).node_id(), initializer)
            }
            NodeKindData::AssignmentPattern(pattern) => {
                (pattern.left(ast).node_id(), pattern.right(ast))
            }
            NodeKindData::AssignmentExpression(assignment)
                if matches!(
                    assignment.operator(ast),
                    AssignmentOperator::Assign
                        | AssignmentOperator::LogicalAndAssign
                        | AssignmentOperator::LogicalOrAssign
                        | AssignmentOperator::NullishAssign
                ) =>
            {
                (assignment.left(ast).node_id(), assignment.right(ast))
            }
            _ => continue,
        };
        if !takes_name(ast, value, options.keep_fn_names, options.keep_class_names) {
            continue;
        }
        let symbol = match ast.node_kind(target) {
            NodeKind::BindingIdentifier => semantic.symbol_of(target),
            NodeKind::IdentifierReference => semantic
                .reference_of(target)
                .and_then(|reference| semantic.reference(reference).symbol),
            _ => None,
        };
        named.extend(symbol);
    }
    named
}

/// Whether `value` takes its name from the binding that it is assigned to:
/// an anonymous function or arrow when `functions` is set, or an anonymous
/// class when `classes` is set.
pub(crate) fn takes_name(ast: &Ast<'_>, mut value: Expr, functions: bool, classes: bool) -> bool {
    while let ExprData::ParenthesizedExpression(parenthesized) = ast.expr_data(value) {
        value = parenthesized.expression(ast);
    }
    match ast.expr_data(value) {
        ExprData::ArrowFunctionExpression(_) => functions,
        ExprData::Function(function) => {
            functions
                && function.function_type(ast) == FunctionType::FunctionExpression
                && function.id(ast).is_none()
        }
        ExprData::Class(class) => {
            classes
                && class.class_type(ast) == ClassType::ClassExpression
                && class.id(ast).is_none()
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::{
        Ast, BindingIdentifier, DUMMY_SP, NodeId, NodeKindData, SetSpan, Severity, SourceType,
    };
    use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
    use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};
    use swc_next_ecma_semantic::{AnalyzeOptions, SyntaxChecks, analyze};

    use super::Alphabet;
    use crate::{Minifier, MinifierOptions};

    /// Minifies `source` without compression after the binding named
    /// `spanless` loses its source span, as in an AST from a transform.
    fn mangle_spanless(source: &str, spanless: &str) -> String {
        let allocator = Allocator::new();
        let result =
            Parser::init(&allocator, source, Options::default(), NoTokenParserConfig).parse();
        let mut ast = result.ast;
        // SAFETY: The handles below come from this AST.
        let tree: &mut Ast<'_> = unsafe { ast.ast_mut() };
        let binding = (0..tree.node_count())
            .map(NodeId::from_usize)
            .find_map(|node| match tree.kind_data(node) {
                NodeKindData::BindingIdentifier(binding)
                    if tree.get_utf8(binding.name(tree)) == spanless =>
                {
                    Some(binding)
                }
                _ => None,
            })
            .unwrap();
        BindingIdentifier::set_span(binding, tree, DUMMY_SP);
        let options = MinifierOptions {
            compress: None,
            ..MinifierOptions::default()
        };
        Minifier::minify(&mut ast, options);
        generate(
            &ast,
            GeneratorOptions {
                minify: true,
                ..GeneratorOptions::default()
            },
        )
        .code
    }

    /// Whether `source` parses and passes the semantic syntax checks.
    fn is_valid(source: &str) -> bool {
        let allocator = Allocator::new();
        let result =
            Parser::init(&allocator, source, Options::default(), NoTokenParserConfig).parse();
        let analysis = analyze(
            &result.ast,
            AnalyzeOptions {
                check_syntax: SyntaxChecks::all(),
            },
        );
        result
            .diagnostics
            .iter()
            .chain(&analysis.diagnostics)
            .all(|diagnostic| diagnostic.severity != Severity::Error)
    }

    /// Minifies `source` as a sloppy script with mangling only.
    fn mangle_only(source: &str) -> String {
        let allocator = Allocator::new();
        let mut ast = Parser::init(
            &allocator,
            source,
            Options {
                source_type: SourceType::Script,
                ..Options::default()
            },
            NoTokenParserConfig,
        )
        .parse()
        .ast;
        Minifier::minify(
            &mut ast,
            MinifierOptions {
                compress: None,
                ..MinifierOptions::default()
            },
        );
        generate(
            &ast,
            GeneratorOptions {
                minify: true,
                ..GeneratorOptions::default()
            },
        )
        .code
    }

    #[test]
    fn spanless_declarations() {
        let output = mangle_spanless(
            "function f() { { let block = 1; var hoisted = 2; use(block); } return hoisted; }",
            "hoisted",
        );
        assert!(is_valid(&output), "{output}");
    }

    #[test]
    fn empty_scope_compression() {
        let output = mangle_only(
            "function outer(){var value=1;return function(){{let blocked=2;{function blocked(){}}}return value}}",
        );
        assert!(is_valid(&output), "{output}");
        let value_name = output
            .rsplit_once("return ")
            .unwrap()
            .1
            .trim_end_matches('}');
        assert!(
            !output.contains(&format!("function {value_name}(")),
            "{output}"
        );

        let catch_output = mangle_only("function f(){try{}catch({a=1}){let b=2;use(a,b)}}");
        assert!(is_valid(&catch_output), "{catch_output}");
    }

    #[test]
    fn names() {
        let alphabet = Alphabet::new(&[0; 256]);
        assert_eq!(alphabet.name(0), "a");
        assert_eq!(alphabet.name(53), "_");
        assert_eq!(alphabet.name(54), "aa");
        assert_eq!(alphabet.name(55), "ba");
        assert_eq!(alphabet.name(54 + 54), "ab");
        assert_eq!(alphabet.name(54 + 54 * 64 - 1), "_9");
        assert_eq!(alphabet.name(54 + 54 * 64), "aaa");
    }

    #[test]
    fn frequencies() {
        let mut frequencies = [0; 256];
        frequencies[usize::from(b'e')] = 3;
        frequencies[usize::from(b'1')] = 2;
        frequencies[usize::from(b't')] = 1;
        let alphabet = Alphabet::new(&frequencies);
        assert_eq!(alphabet.name(0), "e");
        assert_eq!(alphabet.name(1), "t");
        assert_eq!(alphabet.name(2), "a");
        assert_eq!(alphabet.name(54), "ee");
        assert_eq!(alphabet.name(54 + 54), "e1");
    }
}
