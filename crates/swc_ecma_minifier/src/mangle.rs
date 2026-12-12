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
            if source.len() < 32 * 1024 {
                // Four padded tables with word-wide loads stay within 4.4 KB while
                // reducing source load pressure and avoiding repeated-byte stalls.
                let mut tables = [[0u32; 272]; 4];
                for block in source.chunks(SAMPLE_BLOCK).step_by(stride) {
                    let (chunks, remainder) = block.as_chunks::<8>();
                    for &chunk in chunks {
                        let word = u64::from_le_bytes(chunk);
                        tables[0][(word & 0xff) as usize] += 1;
                        tables[1][((word >> 8) & 0xff) as usize] += 1;
                        tables[2][((word >> 16) & 0xff) as usize] += 1;
                        tables[3][((word >> 24) & 0xff) as usize] += 1;
                        tables[0][((word >> 32) & 0xff) as usize] += 1;
                        tables[1][((word >> 40) & 0xff) as usize] += 1;
                        tables[2][((word >> 48) & 0xff) as usize] += 1;
                        tables[3][((word >> 56) & 0xff) as usize] += 1;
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
                        + i64::from(tables[3][index]);
                    *score = count * stride_i64 - renamed_chars[index];
                }
            } else {
                // Eight padded tables with word-wide loads cut source memory loads
                // by 8x while eliminating 4-byte forwarding stalls and 4K cache
                // aliasing on medium and large inputs.
                let mut tables = [[0u32; 272]; 8];
                for block in source.chunks(SAMPLE_BLOCK).step_by(stride) {
                    let (chunks, remainder) = block.as_chunks::<8>();
                    for &chunk in chunks {
                        let word = u64::from_le_bytes(chunk);
                        tables[0][(word & 0xff) as usize] += 1;
                        tables[1][((word >> 8) & 0xff) as usize] += 1;
                        tables[2][((word >> 16) & 0xff) as usize] += 1;
                        tables[3][((word >> 24) & 0xff) as usize] += 1;
                        tables[4][((word >> 32) & 0xff) as usize] += 1;
                        tables[5][((word >> 40) & 0xff) as usize] += 1;
                        tables[6][((word >> 48) & 0xff) as usize] += 1;
                        tables[7][((word >> 56) & 0xff) as usize] += 1;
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

const SCOPE_HOIST_TARGET: u32 = 1 << 0;
const SCOPE_FUNCTION_BODY: u32 = 1 << 1;
const SCOPE_BLOCK: u32 = 1 << 2;
const SCOPE_ANNEX_B_TARGET: u32 = 1 << 3;
const SCOPE_STRICT: u32 = 1 << 4;
const SCOPE_PROGRAM: u32 = 1 << 5;
const SCOPE_KEEP_ALL: u32 = 1 << 6;
const SCOPE_HAS_CATCH_VAR: u32 = 1 << 7;

/// Slot-assignment flag bits packed into the top 3 bits of non-empty
/// `ScopeState::symbol_head` during the compression pass (low 29 bits hold the
/// `own_symbols` index, which is `< 2^29`, so a non-empty head never equals
/// `KEPT = u32::MAX`).
const OWN_HEAD_HOIST_TARGET: u32 = 1 << 29;
const OWN_HEAD_BLOCKS_PARENT: u32 = 1 << 30;
const OWN_HEAD_HAS_CATCH: u32 = 1 << 31;
const OWN_HEAD_MASK: u32 = (1 << 29) - 1;

/// Per-scope state packed into 16 bytes, 1-indexed (`1..=scope_count`; index
/// `0` is a sentinel `{ parent: 0, end: 0, enclosing_head: KEPT, symbol_head: KEPT }`
/// so `while cur > home` terminates cleanly when `home` is not an ancestor).
///
/// Field reuse across phases keeps the per-scope footprint at 16 bytes with no
/// auxiliary `scope_flags` vector:
/// - During scope and symbol scanning, `enclosing_head` holds `SCOPE_*` flags.
/// - During the in-place compression pass before reference scanning, the
///   slot-assignment flags are packed into the top 3 bits of non-empty
///   `symbol_head` values, `enclosing_head` is reset to `KEPT`, active scopes
///   rewrite `parent` to their nearest active ancestor while keeping
///   `end != 0`, and inactive scopes set `end = 0` and store their nearest
///   active ancestor in `parent`.
#[derive(Clone, Copy)]
struct ScopeState {
    parent: u32,
    end: u32,
    enclosing_head: u32,
    symbol_head: u32,
}

/// Per-symbol occurrence tracking packed into 8 bytes so sequential reference
/// scans stay cache-hot.
#[derive(Clone, Copy)]
struct SymMark {
    /// Last verified and marked 1-based scope for this symbol (initially
    /// `home`), or `KEPT` if kept/demoted.
    last_scope: u32,
    /// 1-based home scope index of the symbol.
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

/// Adds `count` to each byte of `bytes` in the 4-way padded character
/// histogram `rc`.
///
/// Padding each row to 264 entries (2112 bytes) avoids 4 KB aliasing stalls
/// when multiple lanes accumulate the same byte (including masked-out trailing
/// `0x00` bytes, which lie outside `REST` and are never read).
#[inline(always)]
fn accumulate_renamed_chars(src_bytes: &[u8], bytes: &[u8], count: i64, rc: &mut [[i64; 264]; 4]) {
    let len = bytes.len();
    if len == 0 {
        return;
    }
    let base = src_bytes.as_ptr() as usize;
    let off = (bytes.as_ptr() as usize).wrapping_sub(base);
    if len <= 16 && off <= src_bytes.len().saturating_sub(16) {
        let w0 = u64::from_le_bytes(src_bytes[off..off + 8].try_into().unwrap());
        let shift0 = 8usize.saturating_sub(len) * 8;
        let v0 = (w0 << shift0) >> shift0;
        rc[0][(v0 & 0xff) as usize] += count;
        rc[1][((v0 >> 8) & 0xff) as usize] += count;
        rc[2][((v0 >> 16) & 0xff) as usize] += count;
        rc[3][((v0 >> 24) & 0xff) as usize] += count;
        rc[0][((v0 >> 32) & 0xff) as usize] += count;
        rc[1][((v0 >> 40) & 0xff) as usize] += count;
        rc[2][((v0 >> 48) & 0xff) as usize] += count;
        rc[3][((v0 >> 56) & 0xff) as usize] += count;
        if len > 8 {
            let w1 = u64::from_le_bytes(src_bytes[off + 8..off + 16].try_into().unwrap());
            let shift1 = (16 - len) * 8;
            let v1 = (w1 << shift1) >> shift1;
            rc[0][(v1 & 0xff) as usize] += count;
            rc[1][((v1 >> 8) & 0xff) as usize] += count;
            rc[2][((v1 >> 16) & 0xff) as usize] += count;
            rc[3][((v1 >> 24) & 0xff) as usize] += count;
            rc[0][((v1 >> 32) & 0xff) as usize] += count;
            rc[1][((v1 >> 40) & 0xff) as usize] += count;
            rc[2][((v1 >> 48) & 0xff) as usize] += count;
            rc[3][((v1 >> 56) & 0xff) as usize] += count;
        }
    } else if off < src_bytes.len()
        && let Some(padded_end) = off.checked_add((len + 7) & !7)
        && padded_end <= src_bytes.len()
    {
        let (chunks, _) = src_bytes[off..padded_end].as_chunks::<8>();
        let last_idx = chunks.len() - 1;
        for &chunk in &chunks[..last_idx] {
            let w = u64::from_le_bytes(chunk);
            rc[0][(w & 0xff) as usize] += count;
            rc[1][((w >> 8) & 0xff) as usize] += count;
            rc[2][((w >> 16) & 0xff) as usize] += count;
            rc[3][((w >> 24) & 0xff) as usize] += count;
            rc[0][((w >> 32) & 0xff) as usize] += count;
            rc[1][((w >> 40) & 0xff) as usize] += count;
            rc[2][((w >> 48) & 0xff) as usize] += count;
            rc[3][((w >> 56) & 0xff) as usize] += count;
        }
        let w = u64::from_le_bytes(chunks[last_idx]);
        let shift = ((8 - (len & 7)) & 7) * 8;
        let v = (w << shift) >> shift;
        rc[0][(v & 0xff) as usize] += count;
        rc[1][((v >> 8) & 0xff) as usize] += count;
        rc[2][((v >> 16) & 0xff) as usize] += count;
        rc[3][((v >> 24) & 0xff) as usize] += count;
        rc[0][((v >> 32) & 0xff) as usize] += count;
        rc[1][((v >> 40) & 0xff) as usize] += count;
        rc[2][((v >> 48) & 0xff) as usize] += count;
        rc[3][((v >> 56) & 0xff) as usize] += count;
    } else {
        for &byte in bytes {
            rc[0][usize::from(byte)] += count;
        }
    }
}

impl Renames {
    /// Plans names for the symbols of `semantic` that only local code can see,
    /// and collects the AST nodes of `ScopeKind::Class` scopes into
    /// `class_nodes` for private-name mangling.
    ///
    /// Symbols that dynamic name lookup can see keep their names.
    pub(crate) fn build(
        ast: &mut Ast<'_>,
        semantic: &Semantic<'_>,
        dynamic: &DynamicScopes,
        options: &MangleOptions,
        class_nodes: &mut Vec<NodeId>,
    ) -> Self {
        let program = ast.root_program().node_id();
        let mut reserved = Reserved::default();
        for name in &options.reserved {
            reserved.insert_short(name.as_bytes());
        }

        let scope_cap = semantic.iter_scopes().size_hint().1.unwrap_or(0);
        let mut scopes: Vec<ScopeState> = Vec::with_capacity(scope_cap + 1);
        scopes.push(ScopeState {
            parent: 0,
            end: 0,
            enclosing_head: 0,
            symbol_head: KEPT,
        });
        let has_dynamic = !dynamic.is_empty();
        let mut is_dfs_preorder = true;
        let mut open_scope = 0u32;
        for entry in semantic.iter_scopes() {
            let idx = entry.id.index() as u32 + 1;
            debug_assert_eq!(scopes.len(), idx as usize);
            let kind = entry.scope.kind;
            if kind == ScopeKind::Class {
                class_nodes.push(entry.scope.node);
            }
            let parent = entry.scope.parent.map_or(0, |p| p.index() as u32 + 1);
            if is_dfs_preorder {
                if idx == 1 {
                    if parent != 0 {
                        is_dfs_preorder = false;
                    } else {
                        open_scope = 1;
                    }
                } else if parent != 0 {
                    debug_assert!(parent < idx);
                    let mut cur = open_scope;
                    while cur != parent {
                        if cur < parent {
                            is_dfs_preorder = false;
                            break;
                        }
                        scopes[cur as usize].end = idx;
                        let next = scopes[cur as usize].parent;
                        if next == 0 {
                            is_dfs_preorder = false;
                            break;
                        }
                        cur = next;
                    }
                    open_scope = idx;
                } else {
                    is_dfs_preorder = false;
                }
            }
            let mut flags = u32::from(kind.is_hoist_target())
                | (u32::from(kind == ScopeKind::FunctionBody) << 1)
                | (u32::from(kind == ScopeKind::Block) << 2)
                | (u32::from(entry.scope.flags.strict) << 4);
            if entry.scope.node == program {
                flags |= SCOPE_PROGRAM;
                if !options.top_level {
                    flags |= SCOPE_KEEP_ALL;
                }
            }
            if has_dynamic && dynamic.is_visible(entry.id) {
                flags |= SCOPE_KEEP_ALL;
            }
            scopes.push(ScopeState {
                parent,
                end: 0,
                enclosing_head: flags,
                symbol_head: KEPT,
            });
        }
        let scope_count = scopes.len() - 1;
        if is_dfs_preorder && scope_count > 0 {
            let total = scopes.len() as u32;
            let mut cur = open_scope;
            while cur != 0 {
                scopes[cur as usize].end = total;
                cur = scopes[cur as usize].parent;
            }
        }
        let mut named = named_bindings(ast, semantic, options);

        let sym_count = semantic.iter_symbols().len();
        let mut own_symbols: Vec<OwnSymbol> = Vec::with_capacity(sym_count);
        let mut slots: Vec<u32> = vec![PENDING; sym_count];
        let mut sym_marks: Vec<SymMark> = Vec::with_capacity(sym_count);
        let mut extra_decl_sites: Vec<(u32, SymbolId)> = Vec::new();
        let mut has_annex_b_targets = false;
        let has_reserved_opts = !options.reserved.is_empty();
        let mut keep_flags = SymbolFlags::empty();
        if options.keep_fn_names {
            keep_flags |= SymbolFlags::FUNCTION | SymbolFlags::FUNCTION_EXPRESSION;
        }
        if options.keep_class_names {
            keep_flags |= SymbolFlags::CLASS | SymbolFlags::CLASS_EXPRESSION;
        }
        let all_decls_are_ident = !ast.is_ts();
        let src_bytes = ast.source().as_bytes();
        // The characters of the mangled names in the source text, split across
        // four padded tables to avoid forwarding and 4 KB aliasing stalls.
        let mut renamed_tables = [[0i64; 264]; 4];

        for entry in semantic.iter_symbols() {
            let id = entry.id;
            let sym_idx = id.index();
            debug_assert_eq!(sym_marks.len(), sym_idx);
            let first_decl = semantic.declaration(entry.symbol.declaration);
            let home = first_decl.scope;
            let home_idx = home.index() as u32 + 1;
            let home_flags = scopes[home_idx as usize].enclosing_head;
            let flags = entry.symbol.flags;
            let name_id = entry.symbol.name;
            let maybe_annex_b = flags.contains(SymbolFlags::FUNCTION)
                && !flags.intersects(
                    SymbolFlags::FUNCTION_EXPRESSION | SymbolFlags::NON_ANNEX_B_FUNCTION,
                );
            let annex_b_target = if maybe_annex_b
                && (flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
                    || (home_flags & (SCOPE_HOIST_TARGET | SCOPE_STRICT)) == 0)
            {
                annex_b_target_for(semantic, flags, home)
            } else {
                None
            };
            // Keep sloppy block functions whose Annex B hoisting to the global
            // scope is blocked by an enclosing lexical binding, along with those
            // blocking bindings, so mangling does not leak a new global.
            let mut blocked_global_annex_b = false;
            if !options.top_level
                && let Some(target) = annex_b_target
                && semantic.scope(target).kind == ScopeKind::Global
                && semantic.linked_symbols(id).nth(1).is_none()
            {
                blocked_global_annex_b = true;
                let name = ast.get_wtf8(name_id).as_bytes();
                let mut scope = semantic.scope(home).parent;
                while let Some(current) = scope {
                    if let Some(blocker) = semantic.binding(current, name) {
                        let b_idx = blocker.index();
                        if b_idx < sym_idx {
                            let mark = &mut sym_marks[b_idx];
                            if mark.last_scope != KEPT {
                                demote_symbol(
                                    ast,
                                    semantic,
                                    blocker,
                                    mark,
                                    &mut slots,
                                    &mut reserved,
                                    &mut renamed_tables[0],
                                );
                            }
                        } else if b_idx > sym_idx {
                            named.insert(blocker);
                        }
                    }
                    if current == target {
                        break;
                    }
                    scope = semantic.scope(current).parent;
                }
            }
            let is_kept = blocked_global_annex_b
                || (home_flags & SCOPE_KEEP_ALL) != 0
                || ((home_flags & SCOPE_PROGRAM) != 0 && flags.contains(SymbolFlags::EXPORTED))
                || flags.intersects(keep_flags)
                || keeps_name_slow(
                    ast,
                    semantic,
                    options,
                    &named,
                    id,
                    name_id,
                    has_reserved_opts,
                )
                || if all_decls_are_ident {
                    debug_assert_eq!(ast.node_kind(first_decl.node), NodeKind::BindingIdentifier);
                    false
                } else {
                    ast.node_kind(first_decl.node) != NodeKind::BindingIdentifier
                };
            if is_kept {
                if name_id.len() <= 3 {
                    reserved.insert_short(ast.get_wtf8(name_id).as_bytes());
                }
                slots[sym_idx] = KEPT;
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
                    let decl_scope_idx = decl_scope.index() as u32 + 1;
                    if (has_dynamic && dynamic.is_visible(decl_scope))
                        || ast.node_kind(declaration.node) != NodeKind::BindingIdentifier
                    {
                        decl_kept = true;
                        break;
                    }
                    if decl_scope_idx != home_idx {
                        if !is_ancestor_state(home_idx, decl_scope_idx, is_dfs_preorder, &scopes) {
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
                    slots[sym_idx] = KEPT;
                    sym_marks.push(SymMark {
                        last_scope: KEPT,
                        home: home_idx,
                    });
                    continue;
                }
            }
            let count = decl_count + semantic.uses(id).len() as u32;
            sym_marks.push(SymMark {
                last_scope: home_idx,
                home: home_idx,
            });
            accumulate_renamed_chars(
                src_bytes,
                ast.get_wtf8(name_id).as_bytes(),
                i64::from(count),
                &mut renamed_tables,
            );
            // The name of a function expression is declared first but takes a
            // slot last, so that it does not shift the parameters.
            let last = flags.contains(SymbolFlags::FUNCTION_EXPRESSION);
            let has_annex_b = if let Some(target) = annex_b_target {
                scopes[target.index() + 1].enclosing_head |= SCOPE_ANNEX_B_TARGET;
                has_annex_b_targets = true;
                true
            } else {
                false
            };
            if flags.contains(SymbolFlags::CATCH_VAR) {
                scopes[home_idx as usize].enclosing_head |= SCOPE_HAS_CATCH_VAR;
            }
            debug_assert!(sym_idx <= ID_MASK as usize);
            let tagged_id = (sym_idx as u32)
                | if last { LAST_FLAG } else { 0 }
                | if has_annex_b { ANNEX_B_FLAG } else { 0 };
            let head = &mut scopes[home_idx as usize].symbol_head;
            debug_assert!(own_symbols.len() <= OWN_HEAD_MASK as usize);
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
        let mut renamed_chars = [0i64; 256];
        for &byte in REST {
            let idx = usize::from(byte);
            renamed_chars[idx] = renamed_tables[0][idx]
                + renamed_tables[1][idx]
                + renamed_tables[2][idx]
                + renamed_tables[3][idx];
        }

        // Compress `scopes` in place so reference walks skip empty scopes,
        // reset `enclosing_head` to `KEPT`, and pack slot-assignment flags
        // into the top 3 bits of non-empty `symbol_head` values.
        if is_dfs_preorder && !has_annex_b_targets {
            for s in 1..=scope_count {
                let state = scopes[s];
                let flags = state.enclosing_head;
                let p = state.parent as usize;
                let p_state = scopes[p];
                let parent_active = if p_state.end != 0 {
                    p as u32
                } else {
                    p_state.parent
                };
                let has_own = state.symbol_head != KEPT;
                let end = if has_own { state.end } else { 0 };
                let p_sym = p_state.symbol_head;
                let p_has_own = p_sym != KEPT;
                let mut blocks_parent = p_has_own & ((flags & SCOPE_FUNCTION_BODY) != 0);
                if p_has_own & ((p_sym & OWN_HEAD_HAS_CATCH) != 0)
                    && has_own
                    && (flags & SCOPE_BLOCK) != 0
                {
                    blocks_parent |= is_catch_body(
                        ast,
                        semantic,
                        ScopeId::from_usize(s - 1),
                        ScopeId::from_usize(p - 1),
                    );
                }
                debug_assert!(
                    !(has_own
                        && p_has_own
                        && (flags & SCOPE_BLOCK) != 0
                        && (p_sym & OWN_HEAD_HAS_CATCH) == 0
                        && is_catch_body(
                            ast,
                            semantic,
                            ScopeId::from_usize(s - 1),
                            ScopeId::from_usize(p - 1),
                        ))
                );
                let sym_head = if has_own {
                    state.symbol_head
                        | ((flags & SCOPE_HOIST_TARGET) << 29)
                        | (u32::from(blocks_parent) << 30)
                        | ((flags & SCOPE_HAS_CATCH_VAR) << 24)
                } else {
                    KEPT
                };
                scopes[s] = ScopeState {
                    parent: parent_active,
                    end,
                    enclosing_head: KEPT,
                    symbol_head: sym_head,
                };
            }
        } else {
            for s in 1..=scope_count {
                let state = scopes[s];
                let flags = state.enclosing_head;
                let p = state.parent as usize;
                let p_state = scopes[p];
                let parent_active = if p_state.end != 0 {
                    p as u32
                } else {
                    p_state.parent
                };
                let has_own = state.symbol_head != KEPT;
                let keep_active = has_own || (flags & SCOPE_ANNEX_B_TARGET) != 0;
                let end = if keep_active {
                    if is_dfs_preorder { state.end } else { 1 }
                } else {
                    0
                };
                let p_sym = p_state.symbol_head;
                let p_has_own = p_sym != KEPT;
                let mut blocks_parent = p_has_own & ((flags & SCOPE_FUNCTION_BODY) != 0);
                if p_has_own & ((p_sym & OWN_HEAD_HAS_CATCH) != 0)
                    && has_own
                    && (flags & SCOPE_BLOCK) != 0
                {
                    blocks_parent |= is_catch_body(
                        ast,
                        semantic,
                        ScopeId::from_usize(s - 1),
                        ScopeId::from_usize(p - 1),
                    );
                }
                let sym_head = if has_own {
                    state.symbol_head
                        | ((flags & SCOPE_HOIST_TARGET) << 29)
                        | (u32::from(blocks_parent) << 30)
                        | ((flags & SCOPE_HAS_CATCH_VAR) << 24)
                } else {
                    KEPT
                };
                scopes[s] = ScopeState {
                    parent: parent_active,
                    end,
                    enclosing_head: KEPT,
                    symbol_head: sym_head,
                };
            }
        }

        // The mangled symbols that occur in each active scope or its
        // descendants but belong to an ancestor. A symbol of the scope must not
        // take their slots, or it would capture their references.
        let mut enclosing_values: Vec<EnclosingEntry> =
            Vec::with_capacity(own_symbols.len().saturating_mul(2));
        for (decl_scope, id) in extra_decl_sites {
            let mark = &mut sym_marks[id.index()];
            if mark.last_scope == KEPT {
                continue;
            }
            let node = scopes[decl_scope as usize];
            let eff_scope = if node.end != 0 {
                decl_scope
            } else {
                node.parent
            };
            if eff_scope == mark.last_scope || eff_scope == mark.home {
                continue;
            }
            mark_enclosing_path(
                eff_scope,
                mark,
                id,
                is_dfs_preorder,
                &mut scopes,
                &mut enclosing_values,
            );
        }

        // Single sequential pass over all references: collects short unresolved
        // reserved names, validates references of renamable symbols, and marks
        // active enclosing scopes in source order (stopping at the LCA with the
        // last marked scope for each symbol).
        let all_value_refs_are_ident = !ast.is_ts() && semantic.jsx_usages().is_empty();
        if is_dfs_preorder {
            let mut cached_raw_scope = 0u32;
            let mut cached_eff_scope = 0u32;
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
                        &mut renamed_chars,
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
                        &mut renamed_chars,
                    );
                    continue;
                }
                let raw_scope = reference.scope.index() as u32 + 1;
                let eff_scope = if raw_scope == cached_raw_scope {
                    cached_eff_scope
                } else {
                    cached_raw_scope = raw_scope;
                    let raw = scopes[raw_scope as usize];
                    let eff = if raw.end != 0 { raw_scope } else { raw.parent };
                    cached_eff_scope = eff;
                    eff
                };
                let home = mark.home;
                if eff_scope == last_scope || eff_scope == home {
                    continue;
                }
                if eff_scope < home {
                    demote_symbol(
                        ast,
                        semantic,
                        symbol,
                        mark,
                        &mut slots,
                        &mut reserved,
                        &mut renamed_chars,
                    );
                    continue;
                }
                let mut cur = eff_scope;
                let mut reached = false;
                while cur > home {
                    let state = &mut scopes[cur as usize];
                    if cur <= last_scope && last_scope < state.end {
                        reached = true;
                        break;
                    }
                    let prev = state.enclosing_head;
                    state.enclosing_head = enclosing_values.len() as u32;
                    enclosing_values.push(EnclosingEntry { symbol, prev });
                    cur = state.parent;
                }
                if reached || cur == home {
                    mark.last_scope = eff_scope;
                } else {
                    // Demoting sets `slots[symbol] = KEPT`, so any entries
                    // pushed above are ignored during slot assignment.
                    demote_symbol(
                        ast,
                        semantic,
                        symbol,
                        mark,
                        &mut slots,
                        &mut reserved,
                        &mut renamed_chars,
                    );
                }
            }
        } else {
            scan_references_non_dfs(
                ast,
                semantic,
                all_value_refs_are_ident,
                &mut scopes,
                &mut sym_marks,
                &mut slots,
                &mut reserved,
                &mut renamed_chars,
                &mut enclosing_values,
            );
        }
        drop(sym_marks);

        // Each symbol takes the lowest slot that no symbol of its scope and no
        // enclosed symbol uses. Scopes are visited in creation id order, so
        // ancestor symbols have slots already.
        // Maintain `blocked.len() == frequencies.len() + 1` with a trailing
        // `KEPT` sentinel so the scan loop needs no bounds check.
        let mut blocked: Vec<u32> = vec![KEPT];
        let mut frequencies: Vec<u32> = Vec::new();
        let mut own: Vec<(u32, u32)> = Vec::new();
        // The slots that the names visible in an Annex B hoist target use.
        let mut hoisted: Option<(ScopeId, Vec<u32>)> = None;
        for s in 1..=scope_count {
            let state = scopes[s];
            let tagged_head = state.symbol_head;
            if tagged_head == KEPT {
                continue;
            }
            let sym_head = tagged_head & OWN_HEAD_MASK;
            let scope_id = ScopeId::from_usize(s - 1);
            let stamp = s as u32;
            let mut has_blocked = false;
            if state.enclosing_head != KEPT {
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
            if (tagged_head & OWN_HEAD_HOIST_TARGET) == 0 {
                for declaration in semantic.hoisting_declarations(scope_id) {
                    let slot = slots[semantic.declaration(declaration).symbol.index()];
                    if slot != KEPT {
                        debug_assert_ne!(slot, PENDING);
                        blocked[slot as usize] = stamp;
                        has_blocked = true;
                    }
                }
            }
            // A lexical declaration of a function body or a `catch` block
            // cannot redeclare a parameter even in a separate scope, and the
            // `var` declarations of a separate function body start with the
            // value of the parameter of the same name.
            if (tagged_head & OWN_HEAD_BLOCKS_PARENT) != 0 {
                let parent_tagged = scopes[state.parent as usize].symbol_head;
                debug_assert_ne!(parent_tagged, KEPT);
                let mut next = parent_tagged & OWN_HEAD_MASK;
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
            // Symbols take slots in declaration order, so the parameters of
            // different functions get the same names, which compresses better.
            let single;
            let scope_symbols: &[(u32, u32)] = if own_symbols[sym_head as usize].prev == KEPT {
                let item = own_symbols[sym_head as usize];
                single = [(item.tagged_id, item.count)];
                &single
            } else {
                own.clear();
                let mut next = sym_head;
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
            let mut slot = 0usize;
            for &(tagged_id, count) in scope_symbols {
                let id_idx = (tagged_id & ID_MASK) as usize;
                if slots[id_idx] == KEPT {
                    continue;
                }
                let id = SymbolId::from_usize(id_idx);
                if has_blocked {
                    while blocked[slot] == stamp {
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
                            let target_state = scopes[target.index() + 1];
                            let mut avoided = Vec::new();
                            if target_state.symbol_head != KEPT {
                                let mut next = target_state.symbol_head & OWN_HEAD_MASK;
                                while next != KEPT {
                                    let item = own_symbols[next as usize];
                                    let s = slots[(item.tagged_id & ID_MASK) as usize];
                                    if s != KEPT {
                                        avoided.push(s);
                                    }
                                    next = item.prev;
                                }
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
                    while (has_blocked && chosen < blocked.len() && blocked[chosen] == stamp)
                        || avoided.binary_search(&(chosen as u32)).is_ok()
                    {
                        chosen += 1;
                    }
                }
                debug_assert!(chosen <= frequencies.len());
                if chosen == frequencies.len() {
                    frequencies.push(count);
                    blocked.push(KEPT);
                } else {
                    frequencies[chosen] += count;
                }
                slots[id_idx] = chosen as u32;
                if chosen == slot {
                    slot += 1;
                } else {
                    blocked[chosen] = stamp;
                    has_blocked = true;
                }
            }
        }
        let slot_count = frequencies.len();
        if slot_count == 0 {
            return Self::default();
        }

        let alphabet = Alphabet::from_source(ast, &renamed_chars);
        let mut generated = Vec::with_capacity(slot_count);
        let mut group_ends = Vec::with_capacity(4);
        let short_empty = reserved.short.is_empty();
        // Length 1
        'gen_short: {
            for &b0 in &alphabet.first {
                if (reserved.one_byte & (1u128 << b0)) == 0 {
                    let bytes = [b0];
                    let name = std::str::from_utf8(&bytes).expect("generated names are ASCII");
                    generated.push(ast.add_utf8(name));
                    if generated.len() == slot_count {
                        break 'gen_short;
                    }
                }
            }
            if !generated.is_empty() {
                group_ends.push(generated.len());
            }
            // Length 2
            let len2_start = generated.len();
            for &b1 in &alphabet.rest {
                let b1_shift = u32::from(b1) << 8;
                for &b0 in &alphabet.first {
                    if !matches!([b0, b1], [b'd', b'o'] | [b'i', b'f'] | [b'i', b'n'])
                        && (short_empty || !reserved.short.contains(&(u32::from(b0) | b1_shift)))
                    {
                        let bytes = [b0, b1];
                        let name = std::str::from_utf8(&bytes).expect("generated names are ASCII");
                        generated.push(ast.add_utf8(name));
                        if generated.len() == slot_count {
                            break 'gen_short;
                        }
                    }
                }
            }
            if generated.len() > len2_start {
                group_ends.push(generated.len());
            }
            // Length 3
            let len3_start = generated.len();
            for &b2 in &alphabet.rest {
                let b2_shift = (1u32 << 24) | (u32::from(b2) << 16);
                for &b1 in &alphabet.rest {
                    let b12 = b2_shift | (u32::from(b1) << 8);
                    for &b0 in &alphabet.first {
                        if !matches!(
                            [b0, b1, b2],
                            [b'f', b'o', b'r']
                                | [b'l', b'e', b't']
                                | [b'n', b'e', b'w']
                                | [b't', b'r', b'y']
                                | [b'v', b'a', b'r']
                        ) && (short_empty || !reserved.short.contains(&(b12 | u32::from(b0))))
                        {
                            let bytes = [b0, b1, b2];
                            let name =
                                std::str::from_utf8(&bytes).expect("generated names are ASCII");
                            generated.push(ast.add_utf8(name));
                            if generated.len() == slot_count {
                                break 'gen_short;
                            }
                        }
                    }
                }
            }
            if generated.len() > len3_start {
                group_ends.push(generated.len());
            }
        }
        if generated.len() < slot_count {
            let remaining = slot_count - generated.len();
            let mut generated_bytes = Vec::with_capacity(remaining * 4);
            let mut generated_ends = Vec::with_capacity(remaining);
            let mut buf = [0u8; 16];
            let mut index = 54 + 54 * 64 + 54 * 64 * 64;
            let mut prev_len = 0usize;
            while generated_ends.len() < remaining {
                let candidate = alphabet.write_name(index, &mut buf);
                index += 1;
                if !reserved.contains(candidate, ast, semantic, options, &slots) {
                    if prev_len != 0 && candidate.len() != prev_len {
                        group_ends.push(generated.len() + generated_ends.len());
                    }
                    prev_len = candidate.len();
                    generated_bytes.extend_from_slice(candidate);
                    generated_ends.push(generated_bytes.len() as u32);
                }
            }
            drop(reserved);
            let mut offset = 0usize;
            for end in generated_ends {
                let end = end as usize;
                let name = std::str::from_utf8(&generated_bytes[offset..end])
                    .expect("generated names are ASCII");
                generated.push(ast.add_utf8(name));
                offset = end;
            }
        } else {
            drop(reserved);
        }
        group_ends.push(slot_count);
        // The most frequently used slots get the shortest names. Names of the
        // same length go to slots in slot order, so that the symbols at the
        // same position in different scopes, such as the first parameters,
        // share a name, which compresses better.
        let names = if group_ends.len() == 1 {
            generated
        } else {
            let num_groups = group_ends.len();
            // Pack `(Reverse(frequency), slot)` into a unique `u64` key so
            // O(N) selection partitions the exact same buckets as a stable
            // sort by `Reverse(frequency)`.
            let mut keys: Vec<u64> = frequencies
                .iter()
                .enumerate()
                .map(|(slot, &freq)| ((u64::from(u32::MAX - freq)) << 32) | (slot as u64))
                .collect();
            let mut buckets = vec![(num_groups - 1) as u8; slot_count];
            let mut cursors = Vec::with_capacity(num_groups);
            let mut start = 0usize;
            for (g, &end) in group_ends.iter().enumerate() {
                cursors.push(start);
                if g + 1 < num_groups {
                    let group_len = end - start;
                    keys[start..].select_nth_unstable(group_len);
                    for &key in &keys[start..end] {
                        buckets[(key as u32) as usize] = g as u8;
                    }
                }
                start = end;
            }
            let mut names = vec![generated[0]; slot_count];
            for slot in 0..slot_count {
                let g = buckets[slot] as usize;
                let cursor = cursors[g];
                names[slot] = generated[cursor];
                cursors[g] = cursor + 1;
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

/// Whether a `ScopeKind::Block` scope is the direct body of a `catch` clause.
#[cold]
#[inline(never)]
fn is_catch_body(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    scope_id: ScopeId,
    parent: ScopeId,
) -> bool {
    match ast.kind_data(semantic.scope(parent).node) {
        NodeKindData::CatchClause(catch) => {
            catch.body(ast).node_id() == semantic.scope(scope_id).node
        }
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
fn is_ancestor_state(home: u32, scope: u32, is_dfs_preorder: bool, scopes: &[ScopeState]) -> bool {
    if is_dfs_preorder {
        let result = home <= scope && scope < scopes[home as usize].end;
        debug_assert_eq!(result, is_ancestor_state_slow(home, scope, scopes));
        result
    } else {
        is_ancestor_state_slow(home, scope, scopes)
    }
}

#[cold]
#[inline(never)]
fn is_ancestor_state_slow(home: u32, mut scope: u32, scopes: &[ScopeState]) -> bool {
    while scope > home {
        let parent = scopes[scope as usize].parent;
        if parent == 0 {
            return false;
        }
        debug_assert!(parent < scope);
        scope = parent;
    }
    scope == home
}

/// Marks the active ancestor scopes from `scope` up to `mark.home` (excluding
/// `home`), stopping as soon as an ancestor of `mark.last_scope` is reached
/// when the scope tree is in DFS pre-order.
#[cold]
#[inline(never)]
fn mark_enclosing_path(
    scope: u32,
    mark: &mut SymMark,
    symbol: SymbolId,
    is_dfs_preorder: bool,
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
            let prev = state.enclosing_head;
            state.enclosing_head = enclosing_values.len() as u32;
            enclosing_values.push(EnclosingEntry { symbol, prev });
            cur = state.parent;
        }
    } else {
        while cur != home {
            let state = &mut scopes[cur as usize];
            let prev = state.enclosing_head;
            state.enclosing_head = enclosing_values.len() as u32;
            enclosing_values.push(EnclosingEntry { symbol, prev });
            cur = state.parent;
        }
    }
}

#[cold]
#[inline(never)]
#[expect(clippy::too_many_arguments)]
fn scan_references_non_dfs(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    all_value_refs_are_ident: bool,
    scopes: &mut [ScopeState],
    sym_marks: &mut [SymMark],
    slots: &mut [u32],
    reserved: &mut Reserved<'_>,
    renamed_chars: &mut [i64; 256],
    enclosing_values: &mut Vec<EnclosingEntry>,
) {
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
                sym_marks,
                slots,
                reserved,
                renamed_chars,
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
            demote_symbol(ast, semantic, symbol, mark, slots, reserved, renamed_chars);
            continue;
        }
        let raw_scope = reference.scope.index() as u32 + 1;
        let raw_node = scopes[raw_scope as usize];
        let eff_scope = if raw_node.end != 0 {
            raw_scope
        } else {
            raw_node.parent
        };
        if eff_scope == last_scope || eff_scope == mark.home {
            continue;
        }
        if !is_ancestor_state_slow(mark.home, eff_scope, scopes) {
            demote_symbol(ast, semantic, symbol, mark, slots, reserved, renamed_chars);
            continue;
        }
        mark_enclosing_path(eff_scope, mark, symbol, false, scopes, enclosing_values);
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
    renamed_chars: &mut [i64],
) {
    mark.last_scope = KEPT;
    slots[symbol.index()] = KEPT;
    let name = ast.get_wtf8(semantic.symbol(symbol).name).as_bytes();
    let count = (semantic.declarations(symbol).len() + semantic.uses(symbol).len()) as i64;
    for &byte in name {
        renamed_chars[usize::from(byte)] -= count;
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
    renamed_chars: &mut [i64; 256],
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
                renamed_chars,
            );
        }
    }
}

/// Name-based and link-based keep checks after fast scope/flag checks pass.
#[inline]
fn keeps_name_slow(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    options: &MangleOptions,
    named: &FxHashSet<SymbolId>,
    id: SymbolId,
    name_id: AstWtf8,
    has_reserved_opts: bool,
) -> bool {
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
}
