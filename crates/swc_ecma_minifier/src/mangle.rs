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
    AssignmentOperator, Ast, AstUtf8, ClassType, Expr, ExprData, FunctionType, NodeId, NodeKind,
    NodeKindData, ScopeId, SymbolId,
};
use swc_next_ecma_semantic::{
    Declaration, NameResolution, Semantic, SymbolFlags, scope::ScopeKind,
};

use crate::{MangleOptions, compress::skip_parentheses, dynamic::DynamicScopes, id_set::IdSet};

/// Sentinel for a node or symbol that keeps its name, and for an empty list.
const KEPT: u32 = u32::MAX;
/// Temporary slot marker for a renamable symbol before slot assignment.
const PENDING: u32 = u32::MAX - 1;
/// High-bit tag on `OwnSymbol::tagged_id` for `SymbolFlags::FUNCTION_EXPRESSION`.
const LAST_FLAG: u32 = 1 << 31;
/// Tag on `OwnSymbol::tagged_id` for functions that may have an Annex B target.
const ANNEX_B_FLAG: u32 = 1 << 30;
/// Bitmask for the raw `SymbolId` index in `OwnSymbol::tagged_id`.
const ID_MASK: u32 = ANNEX_B_FLAG - 1;

/// New names for the binding and reference nodes of mangled symbols.
#[derive(Default)]
pub(crate) struct Renames {
    /// Slot of each symbol, or `KEPT`.
    slots: Vec<u32>,
    /// Interned name of each slot.
    pub(crate) names: Vec<AstUtf8>,
    /// Per-scope start offsets into `scope_slots` (`len == scope_count + 1`
    /// when mangling ran).
    scope_slot_starts: Vec<u32>,
    /// Flat CSR of `(slot, symbol)` for every mangled symbol, grouped by owning
    /// scope.
    scope_slots: Vec<(u32, SymbolId)>,
    /// Scopes that own at least one non-empty unrenamed (kept) symbol.
    scope_has_kept: IdSet<ScopeId>,
    /// DFS pre-order subtree end index per scope, or empty if scopes were not
    /// in strict DFS pre-order.
    scope_ends: Vec<u32>,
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
    parent: Option<ScopeId>,
    /// The symbol that last marked this scope.
    mark: u32,
    /// Head of the enclosing-symbol list for this scope, or `KEPT`.
    enclosing_head: u32,
    /// Head of the own-mangled-symbol list for this scope, or `KEPT`.
    symbol_head: u32,
}

#[derive(Clone, Copy)]
struct OwnSymbol {
    /// `id.index() | LAST_FLAG (if function expression) | ANNEX_B_FLAG`.
    tagged_id: u32,
    count: u32,
    prev: u32,
}

#[derive(Clone, Copy)]
struct EnclosingEntry {
    symbol: SymbolId,
    prev: u32,
}

impl Renames {
    /// Plans names for the symbols of `semantic` that only local code can see.
    ///
    /// Symbols that dynamic name lookup can see keep their names.
    pub(crate) fn build(
        ast: &mut Ast<'_>,
        semantic: &Semantic<'_>,
        dynamic: &DynamicScopes,
        options: &MangleOptions,
    ) -> Self {
        let program = ast.root_program().node_id();
        let mut reserved = Reserved::default();
        for name in &options.reserved {
            reserved.insert_short(name.as_bytes());
        }

        let scope_count_hint = semantic.iter_scopes().size_hint().1.unwrap_or(0);
        let build_scope_index = scope_count_hint > 64;
        let mut scopes = Vec::with_capacity(scope_count_hint);
        let mut scope_ends = if build_scope_index {
            vec![0u32; scope_count_hint]
        } else {
            Vec::new()
        };
        let mut scope_stack: Vec<u32> = if build_scope_index {
            Vec::with_capacity(32)
        } else {
            Vec::new()
        };
        let mut scope_ends_valid = build_scope_index;
        let mut program_scope_0 = None;
        let mut program_scope_1 = None;
        let mut extra_program_scopes = false;
        for entry in semantic.iter_scopes() {
            let idx = scopes.len();
            debug_assert_eq!(idx, entry.id.index());
            if scope_ends_valid {
                if idx >= scope_ends.len() {
                    scope_ends.push(0);
                }
                match entry.scope.parent.map(|parent| parent.index() as u32) {
                    None => {
                        if !scope_stack.is_empty() {
                            scope_ends_valid = false;
                        }
                    }
                    Some(parent) => {
                        while let Some(&top) = scope_stack.last() {
                            if top == parent {
                                break;
                            }
                            scope_ends[top as usize] = idx as u32;
                            scope_stack.pop();
                        }
                        if scope_stack.last().copied() != Some(parent) {
                            scope_ends_valid = false;
                        }
                    }
                }
                scope_stack.push(idx as u32);
            }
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
                parent: entry.scope.parent,
                mark: KEPT,
                enclosing_head: KEPT,
                symbol_head: KEPT,
            });
        }
        if scope_ends_valid {
            let total = scopes.len() as u32;
            scope_ends.truncate(scopes.len());
            while let Some(top) = scope_stack.pop() {
                scope_ends[top as usize] = total;
            }
        } else {
            scope_ends.clear();
        }
        let mut named = named_bindings(ast, semantic, options);
        if !options.top_level {
            keep_blocked_global_annex_b(ast, semantic, &mut named);
        }

        // The mangled symbols that occur in each scope or its descendants but
        // belong to an ancestor. A symbol of the scope must not take their
        // slots, or it would capture their references.
        let mut enclosing = Enclosing {
            scopes,
            values: Vec::new(),
        };
        let mut own_symbols: Vec<OwnSymbol> = Vec::new();
        let mut slots: Vec<u32> = Vec::new();
        let mut scope_has_kept = IdSet::default();
        // The characters of the mangled names in the source text.
        let mut renamed_chars = [0i64; 256];
        for entry in semantic.iter_symbols() {
            let id = entry.id;
            debug_assert_eq!(slots.len(), id.index());
            let first_decl = semantic.declaration(entry.symbol.declaration);
            let home = first_decl.scope;
            let flags = entry.symbol.flags;
            let name = ast.get_wtf8(entry.symbol.name).as_bytes();
            let is_program = Some(home) == program_scope_0
                || Some(home) == program_scope_1
                || (extra_program_scopes && semantic.scope(home).node == program);
            let is_kept = keeps_name(
                semantic, dynamic, options, &named, id, home, flags, name, is_program,
            );
            let count = if is_kept {
                None
            } else {
                mark_occurrences(ast, semantic, dynamic, &mut enclosing, id, home, first_decl)
            };
            let Some(count) = count else {
                reserved.insert_short(name);
                slots.push(KEPT);
                if build_scope_index && !name.is_empty() {
                    scope_has_kept.insert(home);
                }
                continue;
            };
            slots.push(PENDING);
            for &byte in name {
                renamed_chars[usize::from(byte)] += i64::from(count);
            }
            // The name of a function expression is declared first but takes a
            // slot last, so that it does not shift the parameters.
            let last = flags.contains(SymbolFlags::FUNCTION_EXPRESSION);
            let maybe_annex_b = flags.contains(SymbolFlags::FUNCTION)
                && !flags.intersects(
                    SymbolFlags::FUNCTION_EXPRESSION | SymbolFlags::NON_ANNEX_B_FUNCTION,
                );
            debug_assert!(id.index() <= ID_MASK as usize);
            let tagged_id = (id.index() as u32)
                | if last { LAST_FLAG } else { 0 }
                | if maybe_annex_b { ANNEX_B_FLAG } else { 0 };
            let head = &mut enclosing.scopes[home.index()].symbol_head;
            own_symbols.push(OwnSymbol {
                tagged_id,
                count,
                prev: *head,
            });
            *head = (own_symbols.len() - 1) as u32;
        }
        if own_symbols.is_empty() {
            return Self::default();
        }

        // Each symbol takes the lowest slot that no symbol of its scope and no
        // enclosed symbol uses. Scopes are created before their descendants,
        // in id order, so ancestor symbols have slots already.
        let mut blocked: Vec<u32> = Vec::new();
        let mut frequencies: Vec<u32> = Vec::new();
        let mut own: Vec<(u32, u32)> = Vec::new();
        // The slots that the names visible in an Annex B hoist target use.
        let mut hoisted: Option<(ScopeId, Vec<u32>)> = None;
        let mut scope_slot_starts = if build_scope_index {
            Vec::with_capacity(enclosing.scopes.len() + 1)
        } else {
            Vec::new()
        };
        let mut scope_slots: Vec<(u32, SymbolId)> = if build_scope_index {
            Vec::with_capacity(own_symbols.len())
        } else {
            Vec::new()
        };
        for scope in 0..enclosing.scopes.len() {
            if build_scope_index {
                scope_slot_starts.push(scope_slots.len() as u32);
            }
            let state = enclosing.scopes[scope];
            if state.symbol_head == KEPT {
                continue;
            }
            let scope_id = ScopeId::from_usize(scope);
            let semantic_scope = semantic.scope(scope_id);
            let stamp = scope as u32;
            let mut has_blocked = false;
            if state.enclosing_head != KEPT {
                if blocked.len() < frequencies.len() {
                    blocked.resize(frequencies.len(), KEPT);
                }
                let mut next = state.enclosing_head;
                while next != KEPT {
                    let enclosing_entry = enclosing.values[next as usize];
                    let slot = slots[enclosing_entry.symbol.index()];
                    if slot != KEPT {
                        debug_assert_ne!(slot, PENDING);
                        blocked[slot as usize] = stamp;
                        has_blocked = true;
                    }
                    next = enclosing_entry.prev;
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
                        debug_assert_ne!(slot, PENDING);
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
            if let Some(parent) = state.parent {
                let parent_head = enclosing.scopes[parent.index()].symbol_head;
                if parent_head != KEPT
                    && separates_parameters(
                        ast,
                        semantic,
                        semantic_scope.kind,
                        semantic_scope.node,
                        parent,
                    )
                {
                    if blocked.len() < frequencies.len() {
                        blocked.resize(frequencies.len(), KEPT);
                    }
                    let mut next = parent_head;
                    while next != KEPT {
                        let item = own_symbols[next as usize];
                        let id = (item.tagged_id & ID_MASK) as usize;
                        let slot = slots[id];
                        debug_assert_ne!(slot, KEPT);
                        debug_assert_ne!(slot, PENDING);
                        blocked[slot as usize] = stamp;
                        has_blocked = true;
                        next = item.prev;
                    }
                }
            }
            // Symbols take slots in declaration order, so the parameters of
            // different functions get the same names, which compresses better.
            let single;
            let scope_symbols: &[(u32, u32)] = if own_symbols[state.symbol_head as usize].prev
                == KEPT
            {
                let item = own_symbols[state.symbol_head as usize];
                single = [(item.tagged_id, item.count)];
                &single
            } else {
                own.clear();
                let mut next = state.symbol_head;
                let mut has_last = false;
                while next != KEPT {
                    let item = own_symbols[next as usize];
                    has_last |= (item.tagged_id & LAST_FLAG) != 0;
                    own.push((item.tagged_id, item.count));
                    next = item.prev;
                }
                if has_last {
                    own.sort_unstable_by_key(|&(tagged_id, _)| tagged_id & (LAST_FLAG | ID_MASK));
                } else {
                    own.reverse();
                }
                &own
            };
            let mut slot = 0;
            for &(tagged_id, count) in scope_symbols {
                if has_blocked {
                    while blocked.get(slot) == Some(&stamp) {
                        slot += 1;
                    }
                }
                let mut chosen = slot;
                let id = SymbolId::from_usize((tagged_id & ID_MASK) as usize);
                // A sloppy block function that a lexical name keeps from
                // Annex B hoisting can lose that name. Its new name must then
                // be unused where it would hoist to, or the hoisted `var`
                // would overwrite or shadow a binding there.
                if (tagged_id & ANNEX_B_FLAG) != 0
                    && let Some(target) = annex_b_target(semantic, id)
                {
                    let avoided = match &mut hoisted {
                        Some((scope, avoided)) if *scope == target => avoided,
                        hoisted => {
                            let target_state = enclosing.scopes[target.index()];
                            let mut avoided = Vec::new();
                            let mut next = target_state.symbol_head;
                            while next != KEPT {
                                let item = own_symbols[next as usize];
                                avoided.push(slots[(item.tagged_id & ID_MASK) as usize]);
                                next = item.prev;
                            }
                            let mut next = target_state.enclosing_head;
                            while next != KEPT {
                                let item = enclosing.values[next as usize];
                                avoided.push(slots[item.symbol.index()]);
                                next = item.prev;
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
                slots[id.index()] = chosen as u32;
                if build_scope_index {
                    scope_slots.push((chosen as u32, id));
                }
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
        if build_scope_index {
            scope_slot_starts.push(scope_slots.len() as u32);
        }

        let slot_count = frequencies.len();
        for entry in semantic.iter_references() {
            if entry.reference.symbol.is_none() && entry.reference.name.len() <= 3 {
                reserved.insert_short(ast.get_utf8(entry.reference.name).as_bytes());
            }
        }

        let alphabet = Alphabet::from_source(ast, &renamed_chars);
        let mut generated_bytes = Vec::with_capacity(slot_count * 2);
        let mut generated_ends = Vec::with_capacity(slot_count);
        let mut buf = [0u8; 16];
        let mut index = 0;
        while generated_ends.len() < slot_count {
            let candidate = alphabet.write_name(index, &mut buf);
            index += 1;
            if !reserved.contains(candidate, ast, semantic, options, &slots) {
                generated_bytes.extend_from_slice(candidate);
                generated_ends.push(generated_bytes.len() as u32);
            }
        }
        drop(reserved);
        let mut generated = Vec::with_capacity(slot_count);
        let mut offset = 0usize;
        for end in generated_ends {
            let end = end as usize;
            let name = std::str::from_utf8(&generated_bytes[offset..end])
                .expect("generated names are ASCII");
            generated.push(ast.add_utf8(name));
            offset = end;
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
            let mut names = vec![generated[0]; slot_count];
            let mut start = 0;
            while start < generated.len() {
                let len = generated[start].len();
                let mut end = start + 1;
                while end < generated.len() && generated[end].len() == len {
                    end += 1;
                }
                let group = &mut order[start..end];
                group.sort_unstable();
                for (&slot, &name) in group.iter().zip(&generated[start..end]) {
                    names[slot as usize] = name;
                }
                start = end;
            }
            names
        };
        Self {
            slots,
            names,
            scope_slot_starts,
            scope_slots,
            scope_has_kept,
            scope_ends,
        }
    }

    /// The slot of a renamed symbol.
    #[inline]
    pub(crate) fn symbol_slot(&self, symbol: SymbolId) -> Option<usize> {
        let slot = *self.slots.get(symbol.index())?;
        (slot != KEPT).then_some(slot as usize)
    }

    /// Mangled `(slot, symbol)` bindings owned by `scope`, or `None` when
    /// `scope` also owns unrenamed bindings or mangling did not run.
    #[inline]
    pub(crate) fn mangled_scope_slots(&self, scope: ScopeId) -> Option<&[(u32, SymbolId)]> {
        let idx = scope.index();
        if idx + 1 >= self.scope_slot_starts.len() || self.scope_has_kept.contains(scope) {
            return None;
        }
        let start = self.scope_slot_starts[idx] as usize;
        let end = self.scope_slot_starts[idx + 1] as usize;
        Some(&self.scope_slots[start..end])
    }

    /// DFS pre-order subtree end index per scope, if scopes are in strict DFS
    /// pre-order and mangling ran.
    #[inline]
    pub(crate) fn scope_ends(&self) -> Option<&[u32]> {
        (!self.scope_ends.is_empty()).then_some(&self.scope_ends)
    }

    /// Applies the planned renames directly to the AST's binding and reference
    /// nodes.
    pub(crate) fn apply(&self, ast: &mut Ast<'_>, semantic: &Semantic<'_>) {
        if self.names.is_empty() {
            return;
        }
        for entry in semantic.iter_declarations() {
            let slot = self.slots[entry.declaration.symbol.index()];
            if slot != KEPT {
                match ast.kind_data(entry.declaration.node) {
                    NodeKindData::BindingIdentifier(binding) => {
                        binding.set_name(ast, self.names[slot as usize]);
                    }
                    _ => debug_assert!(false, "renamed declaration must be a BindingIdentifier"),
                }
            }
        }
        for entry in semantic.iter_references() {
            if let Some(symbol) = entry.reference.symbol {
                let slot = self.slots[symbol.index()];
                if slot != KEPT {
                    debug_assert!(matches!(
                        entry.reference.resolution(),
                        NameResolution::Resolved(_)
                    ));
                    match ast.kind_data(entry.reference.node) {
                        NodeKindData::IdentifierReference(ident) => {
                            ident.set_name(ast, self.names[slot as usize]);
                        }
                        _ => {
                            debug_assert!(false, "renamed reference must be an IdentifierReference")
                        }
                    }
                }
            }
        }
    }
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
) -> bool {
    match kind {
        ScopeKind::FunctionBody => true,
        ScopeKind::Block => match ast.kind_data(semantic.scope(parent).node) {
            NodeKindData::CatchClause(catch) => catch.body(ast).node_id() == node,
            _ => false,
        },
        _ => false,
    }
}

/// The scope that the `var` binding of a function declaration would hoist to
/// under Annex B if no lexical declaration of its name prevented it: the
/// function scope of an ordinary sloppy function declared in a block or as the
/// body of an `if` statement.
fn annex_b_target(semantic: &Semantic<'_>, id: SymbolId) -> Option<ScopeId> {
    let flags = semantic.symbol(id).flags;
    if !flags.contains(SymbolFlags::FUNCTION)
        || flags.intersects(SymbolFlags::FUNCTION_EXPRESSION | SymbolFlags::NON_ANNEX_B_FUNCTION)
    {
        return None;
    }
    let home = semantic.scope(semantic.scope_of_symbol(id));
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

/// Records the scopes that each mangled symbol occurs in, between an
/// occurrence and the scope of the symbol.
struct Enclosing {
    scopes: Vec<ScopeState>,
    values: Vec<EnclosingEntry>,
}

impl Enclosing {
    /// Marks the scopes from `scope` up to `home`, excluding `home`. Returns
    /// `false` if `home` is not an ancestor of `scope`.
    #[inline]
    fn mark(&mut self, scope: ScopeId, home: ScopeId, id: SymbolId) -> bool {
        let mark = id.index() as u32;
        if scope == home || self.scopes[scope.index()].mark == mark {
            return true;
        }
        self.mark_slow(scope, home, id, mark)
    }

    #[inline(never)]
    fn mark_slow(&mut self, scope: ScopeId, home: ScopeId, id: SymbolId, mark: u32) -> bool {
        let mut current = Some(scope);
        while let Some(scope_id) = current {
            if scope_id == home {
                return true;
            }
            let state = &mut self.scopes[scope_id.index()];
            // A marked scope means the path above it is marked already.
            if state.mark == mark {
                return true;
            }
            state.mark = mark;
            let prev = state.enclosing_head;
            state.enclosing_head = self.values.len() as u32;
            current = state.parent;
            self.values.push(EnclosingEntry { symbol: id, prev });
        }
        false
    }
}

/// Whether a symbol must keep its name for a reason other than its
/// occurrences.
#[expect(clippy::too_many_arguments)]
fn keeps_name(
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    options: &MangleOptions,
    named: &FxHashSet<SymbolId>,
    id: SymbolId,
    home: ScopeId,
    flags: SymbolFlags,
    name: &[u8],
    is_program: bool,
) -> bool {
    // Top-level names are visible to other scripts and modules.
    (is_program && (!options.top_level || flags.contains(SymbolFlags::EXPORTED)))
        // The `name` property of a function or class reads its name.
        || (options.keep_fn_names
            && flags.intersects(SymbolFlags::FUNCTION | SymbolFlags::FUNCTION_EXPRESSION))
        || (options.keep_class_names
            && flags.intersects(SymbolFlags::CLASS | SymbolFlags::CLASS_EXPRESSION))
        // `eval` and `with` look names up at run time.
        || dynamic.is_visible(home)
        // `var arguments` keeps the arguments object, and the shorthand `{ __proto__ }`
        // defines an own property where `{ __proto__: a }` sets the prototype.
        || matches!(name, b"arguments" | b"__proto__")
        || (!options.reserved.is_empty()
            && options
                .reserved
                .iter()
                .any(|reserved| reserved.as_bytes() == name))
        || (!named.is_empty() && named.contains(&id))
        // Linked symbols share one name across scopes.
        || semantic.linked_symbols(id).nth(1).is_some()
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

/// Keeps sloppy block functions whose Annex B hoisting to the global scope is
/// blocked by an enclosing lexical binding, along with those blocking bindings,
/// so mangling does not assign them distinct names and leak a new global.
fn keep_blocked_global_annex_b(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    kept: &mut FxHashSet<SymbolId>,
) {
    for entry in semantic.iter_symbols() {
        let id = entry.id;
        let Some(target) = annex_b_target(semantic, id) else {
            continue;
        };
        if semantic.scope(target).kind != ScopeKind::Global
            || semantic.linked_symbols(id).nth(1).is_some()
        {
            continue;
        }
        let name = ast.get_wtf8(entry.symbol.name).as_bytes();
        kept.insert(id);
        let mut scope = semantic.scope(semantic.scope_of_symbol(id)).parent;
        while let Some(current) = scope {
            if let Some(blocker) = semantic.binding(current, name) {
                kept.insert(blocker);
            }
            if current == target {
                break;
            }
            scope = semantic.scope(current).parent;
        }
    }
}

/// Whether `value` takes its name from the binding that it is assigned to:
/// an anonymous function or arrow when `functions` is set, or an anonymous
/// class when `classes` is set.
pub(crate) fn takes_name(ast: &Ast<'_>, value: Expr, functions: bool, classes: bool) -> bool {
    match ast.expr_data(skip_parentheses(ast, value)) {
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

/// Records the scopes that the declarations and uses of a symbol occur in.
/// Returns their count, or `None` when the symbol must keep its name.
fn mark_occurrences(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    enclosing: &mut Enclosing,
    id: SymbolId,
    home: ScopeId,
    first_decl: Declaration,
) -> Option<u32> {
    if ast.node_kind(first_decl.node) != NodeKind::BindingIdentifier {
        return None;
    }
    let mut count = 1u32;
    let mut declarations = semantic.declarations(id);
    if declarations.len() > 1 {
        declarations.next();
        for declaration in declarations {
            if dynamic.is_visible(declaration.scope)
                || ast.node_kind(declaration.node) != NodeKind::BindingIdentifier
                || (declaration.scope != home && !enclosing.mark(declaration.scope, home, id))
            {
                return None;
            }
            count += 1;
        }
    }
    let uses = semantic.uses(id);
    for &reference in uses {
        let reference = semantic.reference(reference);
        if !matches!(reference.resolution(), NameResolution::Resolved(_))
            || ast.node_kind(reference.node) != NodeKind::IdentifierReference
            // Keep a symbol whose uses are outside its scope.
            || (reference.scope != home && !enclosing.mark(reference.scope, home, id))
        {
            return None;
        }
    }
    Some(count + uses.len() as u32)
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

    #[test]
    fn spanless_declarations() {
        let output = mangle_spanless(
            "function f() { { let block = 1; var hoisted = 2; use(block); } return hoisted; }",
            "hoisted",
        );
        assert!(is_valid(&output));
    }

    #[test]
    fn global_annex_b_blocking() {
        let allocator = Allocator::new();
        let parsed = Parser::init(
            &allocator,
            "{ let blocked = 1; { function blocked() {} } }",
            Options {
                source_type: SourceType::Script,
                ..Options::default()
            },
            NoTokenParserConfig,
        )
        .parse();
        let mut ast = parsed.ast;
        Minifier::minify(
            &mut ast,
            MinifierOptions {
                compress: None,
                ..MinifierOptions::default()
            },
        );
        let output = generate(
            &ast,
            GeneratorOptions {
                minify: true,
                ..GeneratorOptions::default()
            },
        )
        .code;
        assert_eq!(output, "{let blocked=1;{function blocked(){}}}");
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
