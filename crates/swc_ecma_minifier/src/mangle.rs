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
    AssignmentOperator, Ast, AstUtf8, AstWtf8, ClassType, Expr, ExprData, FunctionType, NodeId,
    NodeKind, NodeKindData, ScopeId, SymbolId,
};
use swc_next_ecma_semantic::{
    NameResolution, ReferenceId, ReferenceSpace, Semantic, SymbolFlags, scope::ScopeKind,
};

use crate::{MangleOptions, compress::skip_parentheses, dynamic::DynamicScopes};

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
    /// Fixed alphabet in default character order (`a`, `b`, `c`, ...).
    const DEFAULT: Self = Self {
        first: *FIRST,
        rest: *REST,
    };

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
        Self::from_bytes(ast.source().as_bytes(), renamed_chars)
    }

    fn from_bytes(source: &[u8], renamed_chars: &[i64; 256]) -> Self {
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
            let stride_i64 = stride as i64;
            if source.len() < 256 * 1024 {
                // Four independent tables unrolled 8-way stay within 4 KB while
                // avoiding repeated-byte store-to-load stalls on medium inputs.
                let mut t0 = [0u32; 256];
                let mut t1 = [0u32; 256];
                let mut t2 = [0u32; 256];
                let mut t3 = [0u32; 256];
                for block in source.chunks(SAMPLE_BLOCK).step_by(stride) {
                    let (chunks, remainder) = block.as_chunks::<8>();
                    for &chunk in chunks {
                        t0[usize::from(chunk[0])] += 1;
                        t1[usize::from(chunk[1])] += 1;
                        t2[usize::from(chunk[2])] += 1;
                        t3[usize::from(chunk[3])] += 1;
                        t0[usize::from(chunk[4])] += 1;
                        t1[usize::from(chunk[5])] += 1;
                        t2[usize::from(chunk[6])] += 1;
                        t3[usize::from(chunk[7])] += 1;
                    }
                    for &byte in remainder {
                        t0[usize::from(byte)] += 1;
                    }
                }
                for (score, &byte) in scores.iter_mut().zip(REST) {
                    let index = usize::from(byte);
                    let count = i64::from(t0[index])
                        + i64::from(t1[index])
                        + i64::from(t2[index])
                        + i64::from(t3[index]);
                    *score = count * stride_i64 - renamed_chars[index];
                }
            } else {
                // Eight padded tables eliminate both 4-byte repeated-byte
                // forwarding stalls (e.g. indentation) and 4K cache aliasing on
                // large inputs.
                let mut tables = [[0u32; 272]; 8];
                for block in source.chunks(SAMPLE_BLOCK).step_by(stride) {
                    let (chunks, remainder) = block.as_chunks::<8>();
                    for &chunk in chunks {
                        tables[0][usize::from(chunk[0])] += 1;
                        tables[1][usize::from(chunk[1])] += 1;
                        tables[2][usize::from(chunk[2])] += 1;
                        tables[3][usize::from(chunk[3])] += 1;
                        tables[4][usize::from(chunk[4])] += 1;
                        tables[5][usize::from(chunk[5])] += 1;
                        tables[6][usize::from(chunk[6])] += 1;
                        tables[7][usize::from(chunk[7])] += 1;
                    }
                    for &byte in remainder {
                        tables[0][usize::from(byte)] += 1;
                    }
                }
                for (score, &byte) in scores.iter_mut().zip(REST) {
                    let index = usize::from(byte);
                    let count = i64::from(tables[0][index])
                        + i64::from(tables[1][index])
                        + i64::from(tables[2][index])
                        + i64::from(tables[3][index])
                        + i64::from(tables[4][index])
                        + i64::from(tables[5][index])
                        + i64::from(tables[6][index])
                        + i64::from(tables[7][index]);
                    *score = count * stride_i64 - renamed_chars[index];
                }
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
    Alphabet::DEFAULT.name(index)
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

/// Per-scope state packed together so ancestor checks, parent walks, and slot
/// assignment touch one cache line per scope.
#[derive(Clone, Copy)]
struct ScopeState {
    parent: Option<ScopeId>,
    /// Exclusive DFS subtree end when the scope tree is in DFS pre-order.
    end: u32,
    /// Head of the enclosing-symbol list for this scope, or `KEPT`.
    enclosing_head: u32,
    /// Head of the own-mangled-symbol list for this scope, or `KEPT`.
    symbol_head: u32,
}

/// Per-symbol occurrence tracking packed into 8 bytes so sequential reference
/// scans stay cache-hot.
#[derive(Clone, Copy)]
struct SymMark {
    /// Last verified and marked scope for this symbol (initially `home`), or
    /// `KEPT` if kept/demoted.
    last_scope: u32,
    /// Home scope index of the symbol.
    home: u32,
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

        let scope_cap = semantic.iter_scopes().size_hint().1.unwrap_or(0);
        let mut scopes: Vec<ScopeState> = Vec::with_capacity(scope_cap);
        let mut program_scope_0 = None;
        let mut program_scope_1 = None;
        let mut extra_program_scopes = false;
        let mut is_dfs_preorder = true;
        let mut open_scope = 0u32;
        for entry in semantic.iter_scopes() {
            let idx = entry.id.index();
            debug_assert_eq!(scopes.len(), idx);
            if entry.scope.node == program {
                if program_scope_0.is_none() {
                    program_scope_0 = Some(entry.id);
                } else if program_scope_1.is_none() {
                    program_scope_1 = Some(entry.id);
                } else {
                    extra_program_scopes = true;
                }
            }
            let parent = entry.scope.parent;
            if is_dfs_preorder {
                if idx == 0 {
                    if parent.is_some() {
                        is_dfs_preorder = false;
                    } else {
                        open_scope = 0;
                    }
                } else if let Some(parent_id) = parent {
                    let parent_idx = parent_id.index() as u32;
                    debug_assert!((parent_idx as usize) < idx);
                    let mut cur = open_scope;
                    while cur != parent_idx {
                        if cur < parent_idx {
                            is_dfs_preorder = false;
                            break;
                        }
                        scopes[cur as usize].end = idx as u32;
                        let Some(next) = scopes[cur as usize].parent else {
                            is_dfs_preorder = false;
                            break;
                        };
                        cur = next.index() as u32;
                    }
                    open_scope = idx as u32;
                } else {
                    is_dfs_preorder = false;
                }
            }
            scopes.push(ScopeState {
                parent,
                end: 0,
                enclosing_head: KEPT,
                symbol_head: KEPT,
            });
        }
        if is_dfs_preorder && !scopes.is_empty() {
            let total = scopes.len() as u32;
            let mut cur = Some(ScopeId::from_usize(open_scope as usize));
            while let Some(id) = cur {
                scopes[id.index()].end = total;
                cur = scopes[id.index()].parent;
            }
        }
        let mut named = named_bindings(ast, semantic, options);
        if !options.top_level {
            keep_blocked_global_annex_b(ast, semantic, &mut named);
        }

        let sym_count = semantic.iter_symbols().len();
        let mut own_symbols: Vec<OwnSymbol> = Vec::with_capacity(sym_count);
        let mut slots: Vec<u32> = Vec::with_capacity(sym_count);
        let mut sym_marks: Vec<SymMark> = Vec::with_capacity(sym_count);
        let mut extra_decl_sites: Vec<(u32, SymbolId)> = Vec::new();
        let mut has_annex_b_targets = false;
        let has_reserved_opts = !options.reserved.is_empty();
        let char_freq = options.char_freq;
        // The characters of the mangled names in the source text.
        let mut renamed_chars = [0i64; 256];

        for entry in semantic.iter_symbols() {
            let id = entry.id;
            let sym_idx = id.index();
            debug_assert_eq!(slots.len(), sym_idx);
            let first_decl = semantic.declaration(entry.symbol.declaration);
            let home = first_decl.scope;
            let home_idx = home.index() as u32;
            let flags = entry.symbol.flags;
            let name_id = entry.symbol.name;
            let is_program = Some(home) == program_scope_0
                || Some(home) == program_scope_1
                || (extra_program_scopes && semantic.scope(home).node == program);
            let is_kept = keeps_name(
                ast,
                semantic,
                dynamic,
                options,
                &named,
                id,
                home,
                flags,
                name_id,
                is_program,
                has_reserved_opts,
            ) || ast.node_kind(first_decl.node) != NodeKind::BindingIdentifier;
            if is_kept {
                if name_id.len() <= 3 {
                    reserved.insert_short(ast.get_wtf8(name_id).as_bytes());
                }
                slots.push(KEPT);
                sym_marks.push(SymMark {
                    last_scope: KEPT,
                    home: home_idx,
                });
                continue;
            }
            let mut decl_count = 1u32;
            let mut declarations = semantic.declarations(id);
            if declarations.len() > 1 {
                declarations.next();
                let mut decl_kept = false;
                for declaration in declarations {
                    let decl_scope = declaration.scope;
                    let decl_scope_idx = decl_scope.index() as u32;
                    if dynamic.is_visible(decl_scope)
                        || ast.node_kind(declaration.node) != NodeKind::BindingIdentifier
                    {
                        decl_kept = true;
                        break;
                    }
                    if decl_scope_idx != home_idx {
                        if !is_ancestor(home_idx, decl_scope_idx, is_dfs_preorder, &scopes) {
                            decl_kept = true;
                            break;
                        }
                        extra_decl_sites.push((decl_scope_idx, id));
                    }
                    decl_count += 1;
                }
                if decl_kept {
                    if name_id.len() <= 3 {
                        reserved.insert_short(ast.get_wtf8(name_id).as_bytes());
                    }
                    slots.push(KEPT);
                    sym_marks.push(SymMark {
                        last_scope: KEPT,
                        home: home_idx,
                    });
                    continue;
                }
            }
            let count = decl_count + semantic.uses(id).len() as u32;
            slots.push(PENDING);
            sym_marks.push(SymMark {
                last_scope: home_idx,
                home: home_idx,
            });
            if char_freq {
                for &byte in ast.get_wtf8(name_id).as_bytes() {
                    renamed_chars[usize::from(byte)] += i64::from(count);
                }
            }
            // The name of a function expression is declared first but takes a
            // slot last, so that it does not shift the parameters.
            let last = flags.contains(SymbolFlags::FUNCTION_EXPRESSION);
            let maybe_annex_b = flags.contains(SymbolFlags::FUNCTION)
                && !flags.intersects(
                    SymbolFlags::FUNCTION_EXPRESSION | SymbolFlags::NON_ANNEX_B_FUNCTION,
                );
            let has_annex_b =
                if maybe_annex_b && annex_b_target_for(semantic, flags, home).is_some() {
                    has_annex_b_targets = true;
                    true
                } else {
                    false
                };
            debug_assert!(sym_idx <= ID_MASK as usize);
            let tagged_id = (sym_idx as u32)
                | if last { LAST_FLAG } else { 0 }
                | if has_annex_b { ANNEX_B_FLAG } else { 0 };
            let head = &mut scopes[home.index()].symbol_head;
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

        // The mangled symbols that occur in each scope or its descendants but
        // belong to an ancestor. A symbol of the scope must not take their
        // slots, or it would capture their references.
        let mut enclosing_values: Vec<EnclosingEntry> = Vec::new();
        for (decl_scope, id) in extra_decl_sites {
            let mark = &mut sym_marks[id.index()];
            if mark.last_scope == KEPT {
                continue;
            }
            mark_enclosing_path(
                decl_scope,
                mark,
                id,
                is_dfs_preorder,
                has_annex_b_targets,
                &mut scopes,
                &mut enclosing_values,
            );
        }

        // Single sequential pass over all references: collects short unresolved
        // reserved names, validates references of renamable symbols, and marks
        // enclosing scopes in source order (stopping at the LCA with the last
        // marked scope for each symbol).
        let all_value_refs_are_ident = !ast.is_ts() && semantic.jsx_usages().is_empty();
        for entry in semantic.iter_references() {
            let reference = entry.reference;
            let Some(symbol) = reference.symbol else {
                if reference.name.len() <= 3 {
                    reserved.insert_short(ast.get_utf8(reference.name).as_bytes());
                }
                continue;
            };
            if reference.flags.is_uncertain() {
                demote_uncertain_candidates(
                    ast,
                    semantic,
                    entry.id,
                    &mut sym_marks,
                    &mut slots,
                    &mut reserved,
                    char_freq.then_some(&mut renamed_chars),
                );
                continue;
            }
            let mark = &mut sym_marks[symbol.index()];
            let last_scope = mark.last_scope;
            if last_scope == KEPT {
                continue;
            }
            if all_value_refs_are_ident && reference.flags.space == ReferenceSpace::Value {
                debug_assert_eq!(ast.node_kind(reference.node), NodeKind::IdentifierReference);
            } else if ast.node_kind(reference.node) != NodeKind::IdentifierReference {
                demote_symbol(
                    ast,
                    semantic,
                    symbol,
                    mark,
                    &mut slots,
                    &mut reserved,
                    char_freq.then_some(&mut renamed_chars),
                );
                continue;
            }
            let ref_scope = reference.scope.index() as u32;
            if ref_scope == last_scope {
                continue;
            }
            let home = mark.home;
            if ref_scope == home {
                mark.last_scope = home;
                continue;
            }
            if !is_ancestor(home, ref_scope, is_dfs_preorder, &scopes) {
                demote_symbol(
                    ast,
                    semantic,
                    symbol,
                    mark,
                    &mut slots,
                    &mut reserved,
                    char_freq.then_some(&mut renamed_chars),
                );
                continue;
            }
            mark_enclosing_path(
                ref_scope,
                mark,
                symbol,
                is_dfs_preorder,
                has_annex_b_targets,
                &mut scopes,
                &mut enclosing_values,
            );
        }
        drop(sym_marks);

        // Each symbol takes the lowest slot that no symbol of its scope and no
        // enclosed symbol uses. Scopes are created before their descendants,
        // in id order, so ancestor symbols have slots already.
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
                    let enclosing_entry = enclosing_values[next as usize];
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
                let parent_head = scopes[parent.index()].symbol_head;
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
                        if slot != KEPT {
                            debug_assert_ne!(slot, PENDING);
                            blocked[slot as usize] = stamp;
                            has_blocked = true;
                        }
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
                let id_idx = (tagged_id & ID_MASK) as usize;
                if slots[id_idx] == KEPT {
                    continue;
                }
                let id = SymbolId::from_usize(id_idx);
                if has_blocked {
                    while blocked.get(slot) == Some(&stamp) {
                        slot += 1;
                    }
                }
                let mut chosen = slot;
                // A sloppy block function that a lexical name keeps from
                // Annex B hoisting can lose that name. Its new name must then
                // be unused where it would hoist to, or the hoisted `var`
                // would overwrite or shadow a binding there.
                if (tagged_id & ANNEX_B_FLAG) != 0
                    && let Some(target) =
                        annex_b_target_for(semantic, semantic.symbol(id).flags, scope_id)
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
                            let mut next = target_state.enclosing_head;
                            while next != KEPT {
                                let item = enclosing_values[next as usize];
                                let s = slots[item.symbol.index()];
                                if s != KEPT {
                                    avoided.push(s);
                                }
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

        let alphabet = if char_freq {
            Alphabet::from_source(ast, &renamed_chars)
        } else {
            Alphabet::DEFAULT
        };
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
        Self { slots, names }
    }

    /// The slot of a renamed symbol.
    #[inline]
    pub(crate) fn symbol_slot(&self, symbol: SymbolId) -> Option<usize> {
        let slot = *self.slots.get(symbol.index())?;
        (slot != KEPT).then_some(slot as usize)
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
fn annex_b_target_for(
    semantic: &Semantic<'_>,
    flags: SymbolFlags,
    home: ScopeId,
) -> Option<ScopeId> {
    if !flags.contains(SymbolFlags::FUNCTION)
        || flags.intersects(SymbolFlags::FUNCTION_EXPRESSION | SymbolFlags::NON_ANNEX_B_FUNCTION)
    {
        return None;
    }
    let home = semantic.scope(home);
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

#[inline]
fn is_ancestor(home: u32, scope: u32, is_dfs_preorder: bool, scopes: &[ScopeState]) -> bool {
    if is_dfs_preorder {
        let result = home <= scope && scope < scopes[home as usize].end;
        debug_assert_eq!(result, is_ancestor_slow(home, scope, scopes));
        result
    } else {
        is_ancestor_slow(home, scope, scopes)
    }
}

#[cold]
#[inline(never)]
fn is_ancestor_slow(home: u32, mut scope: u32, scopes: &[ScopeState]) -> bool {
    while scope > home {
        let Some(parent) = scopes[scope as usize].parent else {
            return false;
        };
        debug_assert!((parent.index() as u32) < scope);
        scope = parent.index() as u32;
    }
    scope == home
}

/// Marks the ancestor scopes from `scope` up to `mark.home` (excluding `home`),
/// stopping as soon as an ancestor of `mark.last_scope` is reached when the
/// scope tree is in DFS pre-order.
#[inline(never)]
fn mark_enclosing_path(
    scope: u32,
    mark: &mut SymMark,
    symbol: SymbolId,
    is_dfs_preorder: bool,
    has_annex_b_targets: bool,
    scopes: &mut [ScopeState],
    enclosing_values: &mut Vec<EnclosingEntry>,
) {
    let home = mark.home;
    let last_scope = mark.last_scope;
    mark.last_scope = scope;
    let mut cur = scope;
    if is_dfs_preorder {
        while cur != home {
            let state = &mut scopes[cur as usize];
            if cur <= last_scope && last_scope < state.end {
                break;
            }
            if state.symbol_head != KEPT || has_annex_b_targets {
                let prev = state.enclosing_head;
                state.enclosing_head = enclosing_values.len() as u32;
                enclosing_values.push(EnclosingEntry { symbol, prev });
            }
            let Some(parent) = state.parent else {
                unreachable!("verified ancestor home must be reached");
            };
            cur = parent.index() as u32;
        }
    } else {
        while cur != home {
            let state = &mut scopes[cur as usize];
            if state.symbol_head != KEPT || has_annex_b_targets {
                let prev = state.enclosing_head;
                state.enclosing_head = enclosing_values.len() as u32;
                enclosing_values.push(EnclosingEntry { symbol, prev });
            }
            let Some(parent) = state.parent else {
                unreachable!("verified ancestor home must be reached");
            };
            cur = parent.index() as u32;
        }
    }
}

#[cold]
#[inline(never)]
fn demote_symbol(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    symbol: SymbolId,
    mark: &mut SymMark,
    slots: &mut [u32],
    reserved: &mut Reserved<'_>,
    renamed_chars: Option<&mut [i64; 256]>,
) {
    mark.last_scope = KEPT;
    slots[symbol.index()] = KEPT;
    let name = ast.get_wtf8(semantic.symbol(symbol).name).as_bytes();
    if let Some(renamed_chars) = renamed_chars {
        let count = (semantic.declarations(symbol).len() + semantic.uses(symbol).len()) as i64;
        for &byte in name {
            renamed_chars[usize::from(byte)] -= count;
        }
    }
    reserved.insert_short(name);
}

#[cold]
#[inline(never)]
fn demote_uncertain_candidates(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    reference_id: ReferenceId,
    sym_marks: &mut [SymMark],
    slots: &mut [u32],
    reserved: &mut Reserved<'_>,
    mut renamed_chars: Option<&mut [i64; 256]>,
) {
    for candidate in semantic.reference_candidates(reference_id) {
        let mark = &mut sym_marks[candidate.index()];
        if mark.last_scope != KEPT {
            demote_symbol(
                ast,
                semantic,
                candidate,
                mark,
                slots,
                reserved,
                renamed_chars.as_deref_mut(),
            );
        }
    }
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
    has_reserved_opts: bool,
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
    {
        return true;
    }
    // `var arguments` keeps the arguments object, and the shorthand `{ __proto__ }`
    // defines an own property where `{ __proto__: a }` sets the prototype.
    // Both names are 9 bytes long, so avoid reading the AST string table otherwise.
    if has_reserved_opts || name_id.len() == 9 {
        let name = ast.get_wtf8(name_id).as_bytes();
        if matches!(name, b"arguments" | b"__proto__")
            || (has_reserved_opts
                && options
                    .reserved
                    .iter()
                    .any(|reserved| reserved.as_bytes() == name))
        {
            return true;
        }
    }
    (!named.is_empty() && named.contains(&id))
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
        let flags = entry.symbol.flags;
        if !flags.contains(SymbolFlags::FUNCTION)
            || flags
                .intersects(SymbolFlags::FUNCTION_EXPRESSION | SymbolFlags::NON_ANNEX_B_FUNCTION)
        {
            continue;
        }
        let id = entry.id;
        let home = semantic.scope_of_symbol(id);
        let Some(target) = annex_b_target_for(semantic, flags, home) else {
            continue;
        };
        if semantic.scope(target).kind != ScopeKind::Global
            || semantic.linked_symbols(id).nth(1).is_some()
        {
            continue;
        }
        let name = ast.get_wtf8(entry.symbol.name).as_bytes();
        kept.insert(id);
        let mut scope = semantic.scope(home).parent;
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
    use crate::{MangleOptions, Minifier, MinifierOptions};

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

    #[test]
    fn alphabet_sampling_exact() {
        use super::{REST, SAMPLE_BLOCK, SAMPLE_BLOCKS};

        fn reference_alphabet(source: &[u8], renamed_chars: &[i64; 256]) -> Alphabet {
            let mut table = [0u32; 256];
            let stride = if source.len() < SAMPLE_BLOCK {
                for &byte in source {
                    table[usize::from(byte)] += 1;
                }
                1i64
            } else {
                let blocks = source.len().div_ceil(SAMPLE_BLOCK);
                let stride = blocks.div_ceil(SAMPLE_BLOCKS).max(1);
                for block in source.chunks(SAMPLE_BLOCK).step_by(stride) {
                    for &byte in block {
                        table[usize::from(byte)] += 1;
                    }
                }
                stride as i64
            };
            let scores = std::array::from_fn(|index| {
                let b = usize::from(REST[index]);
                i64::from(table[b]) * stride - renamed_chars[b]
            });
            Alphabet::from_rest_scores(&scores)
        }

        let mut renamed = [0i64; 256];
        renamed[usize::from(b'e')] = 17;
        renamed[usize::from(b'a')] = 5;

        for len in [
            0,
            37,
            SAMPLE_BLOCK - 1,
            SAMPLE_BLOCK,
            SAMPLE_BLOCK * 3 + 7,
            260 * 1024 + 13,
            SAMPLE_BLOCK * (SAMPLE_BLOCKS + 10) + 5,
        ] {
            let source: Vec<u8> = (0..len)
                .map(|i| b' ' + ((i * 31 + (i >> 4)) % 95) as u8)
                .collect();
            let actual = Alphabet::from_bytes(&source, &renamed);
            let expected = reference_alphabet(&source, &renamed);
            assert_eq!(actual.first, expected.first, "first mismatch for len={len}");
            assert_eq!(actual.rest, expected.rest, "rest mismatch for len={len}");
        }
    }

    #[test]
    fn mangle_edge_cases() {
        use swc_next_ecma_ast::Lang;

        let minify_with = |source: &str, lang: Lang| -> String {
            let allocator = Allocator::new();
            let result = Parser::init(
                &allocator,
                source,
                Options {
                    lang,
                    ..Options::default()
                },
                NoTokenParserConfig,
            )
            .parse();
            assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
            let mut ast = result.ast;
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
        };

        // Decorated class declaration whose decorator creates a nested scope
        // produces a non-DFS scope ordering.
        let out = minify_with(
            "function f() { let outer = 1; @((target) => { let inner = outer; return target; }) class C { m() { let local = outer; return local; } } return C; }",
            Lang::Js,
        );
        assert!(out.contains("class "), "{out}");

        // Sloppy Annex B block function whose hoist target has no own symbols
        // must still avoid outer symbols referenced inside the hoist target.
        let out = minify_with(
            "function outer(first) { function empty() { { function blk() {} use(first, blk); } } return empty; }",
            Lang::Js,
        );
        assert!(is_valid(&out), "{out}");

        // Demoting all renamable symbols (via JSX references) must not panic
        // and must preserve the demoted name.
        let out = minify_with(
            "function f() { const Comp = () => null; return <Comp />; }",
            Lang::Jsx,
        );
        assert!(out.contains("Comp"), "{out}");
    }

    #[test]
    fn char_freq_option() {
        let minify_script = |source: &str, compress: bool, mangle: MangleOptions| -> String {
            let allocator = Allocator::new();
            let parsed = Parser::init(
                &allocator,
                source,
                Options {
                    source_type: SourceType::Script,
                    ..Options::default()
                },
                NoTokenParserConfig,
            )
            .parse();
            assert!(parsed.diagnostics.is_empty());
            let mut ast = parsed.ast;
            Minifier::minify(
                &mut ast,
                MinifierOptions {
                    compress: compress.then(Default::default),
                    mangle: Some(mangle),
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
        };

        let default_mangle = MangleOptions::default();
        let fixed_mangle = MangleOptions {
            char_freq: false,
            ..MangleOptions::default()
        };
        let fixed_reserved = MangleOptions {
            char_freq: false,
            reserved: vec!["a".into()],
            ..MangleOptions::default()
        };

        let card = r#"function card(ctx){var r=ctx.i(1);function Card({title,count}){const[open,setOpen]=(0,r.useState)(false);return(0,r.jsx)("div",{onClick:()=>setOpen(!open),children:[title,count]})}ctx.s(["Card",Card])}"#;
        let list = r#"function list(ctx){var r=ctx.i(1);function List({items,label}){const[selected,setSelected]=(0,r.useState)(null);return(0,r.jsx)("ul",{"aria-label":label,children:items.map(item=>(0,r.jsx)("li",{onClick:()=>setSelected(item),children:item}))})}ctx.s(["List",List])}"#;

        let out = minify_script(card, true, fixed_mangle.clone());
        assert_eq!(
            out,
            r#"function card(a){var b=a.i(1);a.s(["Card",function({title:a,count:c}){let[d,e]=(0,b.useState)(!1);return(0,b.jsx)("div",{onClick:()=>e(!d),children:[a,c]})}])}"#
        );

        let out = minify_script(list, true, fixed_mangle.clone());
        assert_eq!(
            out,
            r#"function list(a){var b=a.i(1);a.s(["List",function({items:a,label:c}){let[d,e]=(0,b.useState)(null);return(0,b.jsx)("ul",{"aria-label":c,children:a.map(a=>(0,b.jsx)("li",{onClick:()=>e(a),children:a}))})}])}"#
        );

        let out = minify_script(card, true, default_mangle.clone());
        assert_eq!(
            out,
            r#"function card(n){var c=n.i(1);n.s(["Card",function({title:n,count:i}){let[r,t]=(0,c.useState)(!1);return(0,c.jsx)("div",{onClick:()=>t(!r),children:[n,i]})}])}"#
        );

        let out = minify_script(list, true, default_mangle);
        assert_eq!(
            out,
            r#"function list(i){var l=i.i(1);i.s(["List",function({items:i,label:n}){let[t,s]=(0,l.useState)(null);return(0,l.jsx)("ul",{"aria-label":n,children:i.map(i=>(0,l.jsx)("li",{onClick:()=>s(i),children:i}))})}])}"#
        );

        let out = minify_script(
            "function f(first, second) { return first + second; }",
            false,
            fixed_reserved,
        );
        assert_eq!(out, "function f(b,c){return b+c}");

        let params: Vec<String> = (0..55).map(|i| format!("p{i}")).collect();
        let many = format!(
            "function fn_({}) {{ return [{}]; }}",
            params.join(","),
            params.join(",")
        );
        let out = minify_script(&many, false, fixed_mangle);
        assert!(out.starts_with("function fn_(a,b,c,"));
        assert!(out.contains(",$,_,aa)"));
    }
}
