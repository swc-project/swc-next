//! Binary semantic transfer format for the JavaScript FFI.
//!
//! Internal SWC Next transport; this API and format do not follow semver.
//! Buffers are paired with the AST transfer buffer from the same analysis pass
//! and are not intended for persistent storage or cross-version exchange.
//!
//! # Semantic Binary Format
//!
//! All values are little-endian `u32`-aligned words. Every dense section is a
//! direct bulk copy of the corresponding `#[repr(C)]` / `#[repr(transparent)]`
//! Rust storage column; derived queries (`scope.bindings`, `is_constant`,
//! binding kinds, symbol visibility) are evaluated lazily on the JavaScript
//! side. Identifiers are not duplicated in a string table: decoders read
//! original spellings from the paired AST nodes indexed by `NodeId`.
//!
//! ## `NonMaxU32` Index Encoding
//!
//! Semantic IDs (`ScopeId`, `SymbolId`, `ReferenceId`, `DeclarationId`) use
//! `NonMaxU32`, which stores bitwise-inverted 0-based indices (`~idx`) so that
//! `0` represents `None` in `Option<Id>`:
//!
//! - `0x0000_0000`: `None`
//! - `0xFFFF_FFFF` (`~0`): `Some(0)`
//! - `0xFFFF_FFFE` (`~1`): `Some(1)`
//!
//! In JavaScript, `raw === 0` tests `None` and `~raw` decodes the 0-based
//! index. Plain `NodeId`, `NodeSemanticId`, `Range`, `root_scope_id`, and
//! `ts_import_alias_spaces` symbol IDs are non-inverted 0-based `u32` values.
//!
//! ## Overview
//!
//! The buffer comprises eleven contiguous, 4-byte-aligned sections:
//!
//! | Section                  | Length                       | Element layout                                              |
//! | ------------------------ | ---------------------------- | ----------------------------------------------------------- |
//! | Header                   | 40 bytes (`10` `u32`s)       | Format version, flags, section counts, and `root_scope_id`. |
//! | `node_semantic`          | `node_count * 4`             | `NodeSemanticId` (`u32`).                                   |
//! | `scopes`                 | `scope_count * 12`           | `Scope` (`node`, `parent`, `kind`, `flags`, reserved).      |
//! | `symbol_flags`           | `symbol_count * 4`           | `SymbolFlags` (`u32`).                                      |
//! | `symbol_declarations`    | `symbol_count * 4`           | Primary `DeclarationId` (`NonMaxU32`).                      |
//! | `declarations`           | `declaration_count * 16`     | `Declaration` (`node`, `symbol`, `scope`, `flags`).         |
//! | `references`             | `reference_count * 16`       | `Reference` (`node`, `symbol`, `scope`, `flags`, reserved). |
//! | `use_ids`                | `use_count * 4`              | Flat `ReferenceId` (`NonMaxU32`) array sliced by `use_ranges`. |
//! | `use_ranges`             | `symbol_count * 8`           | `Range` (`start: u32`, `len: u32`) per symbol.              |
//! | `redeclared`             | `redeclared_word_count * 4`  | Little-endian `u32` bitset of redeclared symbols.           |
//! | `ts_import_alias_spaces` | `ts_import_alias_count * 8`  | Sparse sorted `(symbol_id: u32, space_mask: u32)` pairs.    |
//!
//! All section byte offsets are derived directly from the counts in the header.
//!
//! ## Header (40 bytes)
//!
//! | Byte offset | Type   | Field                                                                     |
//! | ----------- | ------ | ------------------------------------------------------------------------- |
//! | 0-3         | uint32 | Low 16 bits: [`FORMAT_VERSION`]; high 16 bits: header flags (see below).  |
//! | 4-7         | uint32 | `node_count` (entries in `node_semantic`)                                 |
//! | 8-11        | uint32 | `scope_count` (records in `scopes`)                                       |
//! | 12-15       | uint32 | `symbol_count` (entries in `symbol_flags`, `symbol_declarations`, `use_ranges`) |
//! | 16-19       | uint32 | `declaration_count` (records in `declarations`)                           |
//! | 20-23       | uint32 | `reference_count` (records in `references`)                               |
//! | 24-27       | uint32 | `use_count` (entries in `use_ids`)                                        |
//! | 28-31       | uint32 | `redeclared_word_count` (`u32` words in `redeclared`, `0` if none)        |
//! | 32-35       | uint32 | `ts_import_alias_count` (records in `ts_import_alias_spaces`)             |
//! | 36-39       | uint32 | `root_scope_id` (`0` for Script, `1` for Module / CommonJS)               |
//!
//! Header flags (high 16 bits of word 0):
//!
//! - [`HEADER_FLAG_HIDE_EMPTY_GLOBAL`] (`1 << 16`): `root_scope_id` is not `0`
//!   and the outer `Global` scope (`0`) has no bindings, so decoders should
//!   treat `root_scope_id`'s parent as absent instead of `0`.
//!
//! ## `node_semantic` (4 bytes per AST node)
//!
//! Indexed by `NodeId` (`0..node_count`). `0` means no semantic identity;
//! otherwise bits `30..32` carry a tag and bits `0..30` carry the plain 0-based
//! target index:
//!
//! | Tag (`bits 30..32`) | Kind      | Payload (`bits 0..30`) |
//! | ------------------- | --------- | ---------------------- |
//! | `0`                 | None      | `0`                    |
//! | `1`                 | Symbol    | `SymbolId`             |
//! | `2`                 | Reference | `ReferenceId`          |
//! | `3`                 | Scope     | `ScopeId`              |
//!
//! ## `scopes` (12 bytes per scope)
//!
//! Direct copy of [`Scope`], indexed by `ScopeId` (`0..scope_count`):
//!
//! | Byte offset | Type   | Field                                                  |
//! | ----------- | ------ | ------------------------------------------------------ |
//! | 0-3         | uint32 | `node_id`: AST `NodeId` that created this scope        |
//! | 4-7         | uint32 | `parent`: `Option<ScopeId>` (`0` = None, `~idx` = Some)|
//! | 8           | uint8  | `kind`: raw [`ScopeKind`] discriminant                 |
//! | 9           | uint8  | `flags`: raw [`ScopeFlags`] bitmask                    |
//! | 10-11       | uint16 | Reserved (`0`)                                         |
//!
//! ## `symbol_flags` (4 bytes per symbol)
//!
//! Direct copy of [`SymbolFlags`], indexed by `SymbolId` (`0..symbol_count`).
//!
//! ## `symbol_declarations` (4 bytes per symbol)
//!
//! Direct copy of primary [`DeclarationId`] (`NonMaxU32`, decode with `~raw`),
//! indexed by `SymbolId` (`0..symbol_count`).
//!
//! ## `declarations` (16 bytes per declaration)
//!
//! Direct copy of [`Declaration`], indexed by `DeclarationId`
//! (`0..declaration_count`):
//!
//! | Byte offset | Type   | Field                                       |
//! | ----------- | ------ | ------------------------------------------- |
//! | 0-3         | uint32 | `node_id`: declaring AST `NodeId`           |
//! | 4-7         | uint32 | `symbol`: `SymbolId` (`NonMaxU32`, `~raw`)  |
//! | 8-11        | uint32 | `scope`: `ScopeId` (`NonMaxU32`, `~raw`)    |
//! | 12-15       | uint32 | `flags`: per-declaration [`SymbolFlags`]    |
//!
//! ## `references` (16 bytes per reference)
//!
//! Direct copy of [`Reference`], indexed by `ReferenceId`
//! (`0..reference_count`):
//!
//! | Byte offset | Type   | Field                                                    |
//! | ----------- | ------ | -------------------------------------------------------- |
//! | 0-3         | uint32 | `node_id`: referencing AST `NodeId`                      |
//! | 4-7         | uint32 | `symbol`: `Option<SymbolId>` (`0` = None, `~idx` = Some) |
//! | 8-11        | uint32 | `scope`: enclosing `ScopeId` (`NonMaxU32`, `~raw`)       |
//! | 12          | uint8  | `properties`: bit 0 = [`REF_FLAG_READ`], bit 1 = [`REF_FLAG_WRITE`] |
//! | 13          | uint8  | `space`: raw [`ReferenceSpace`] (`0`=Value, `1`=Type, `2`=Namespace, `3`=Typeof, `4`=Any) |
//! | 14-15       | uint16 | Reserved (`0`)                                           |
//!
//! ## `use_ids` (4 bytes per resolved use)
//!
//! Direct copy of flat `ReferenceId` (`NonMaxU32`, `~raw`) array in source
//! order per symbol.
//!
//! ## `use_ranges` (8 bytes per symbol)
//!
//! Direct copy of `Range` (`start: u32`, `len: u32`), indexed by `SymbolId`.
//! Symbol `i` owns `use_ids[start .. start + len]`.
//!
//! ## `redeclared` (4 bytes per `u32` word)
//!
//! Compact little-endian bitset of symbols that have more than one declaration.
//! Empty (`redeclared_word_count == 0`) when no symbol is redeclared. Symbol
//! `i` is redeclared iff `(redeclared[i >>> 5] & (1 << (i & 31))) !== 0`.
//!
//! ## `ts_import_alias_spaces` (8 bytes per entry)
//!
//! Sparse table sorted by `symbol_id` for TypeScript `import X = A.B` aliases
//! whose resolved target narrows their visible spaces beyond `symbol_flags`:
//!
//! | Byte offset | Type   | Field                                                     |
//! | ----------- | ------ | --------------------------------------------------------- |
//! | 0-3         | uint32 | `symbol_id`: plain 0-based `SymbolId` index               |
//! | 4-7         | uint32 | `space_mask`: [`TS_SPACE_VALUE`] / [`TS_SPACE_TYPE`] / [`TS_SPACE_NAMESPACE`] / [`TS_SPACE_TYPEOF`] |

use std::{mem::size_of, ptr};

#[cfg(target_endian = "big")]
use swc_next_allocator::Idx;
use swc_next_allocator::hash_map::HashMap;
use swc_next_ecma_ast::{NodeId, ReferenceId, ScopeId, SymbolId};

use crate::{
    Declaration, DeclarationId, NodeSemanticId, Reference, Semantic, SymbolFlags,
    binder::{Range, TsSpaceMask},
    scope::Scope,
};
#[cfg(doc)]
use crate::{
    ReferenceSpace,
    scope::{ScopeFlags, ScopeKind},
};

/// Wire format version stored in the low 16 bits of header word 0.
pub const FORMAT_VERSION: u32 = 1;
/// Number of `u32` words in the buffer header.
pub const HEADER_WORDS: usize = 10;
/// Byte length of the buffer header.
pub const HEADER_SIZE: usize = HEADER_WORDS * size_of::<u32>();

/// Header flag in word 0: `root_scope_id` is not `0` and the outer `Global`
/// scope (`0`) has no bindings, so `root_scope_id`'s parent should be treated
/// as absent.
pub const HEADER_FLAG_HIDE_EMPTY_GLOBAL: u32 = 1 << 16;

/// Bit shift of the 2-bit kind tag inside `node_semantic` entries.
pub const NODE_SEMANTIC_TAG_SHIFT: u32 = 30;
/// `node_semantic` tag for a binding declaration (`SymbolId` payload).
pub const NODE_SEMANTIC_TAG_SYMBOL: u32 = 1;
/// `node_semantic` tag for a reference site (`ReferenceId` payload).
pub const NODE_SEMANTIC_TAG_REFERENCE: u32 = 2;
/// `node_semantic` tag for a scope owner (`ScopeId` payload).
pub const NODE_SEMANTIC_TAG_SCOPE: u32 = 3;

/// Flag in `references` word 3: reference reads its target binding.
pub const REF_FLAG_READ: u32 = 1 << 0;
/// Flag in `references` word 3: reference writes its target binding.
pub const REF_FLAG_WRITE: u32 = 1 << 1;
/// Bit shift of the `u8` [`ReferenceSpace`] discriminant in `references` word 3.
pub const REF_SPACE_SHIFT: u32 = 8;

/// Bit in `ts_import_alias_spaces` `space_mask`: visible in value space.
pub const TS_SPACE_VALUE: u32 = 1 << 0;
/// Bit in `ts_import_alias_spaces` `space_mask`: visible in type space.
pub const TS_SPACE_TYPE: u32 = 1 << 1;
/// Bit in `ts_import_alias_spaces` `space_mask`: visible in namespace space.
pub const TS_SPACE_NAMESPACE: u32 = 1 << 2;
/// Bit in `ts_import_alias_spaces` `space_mask`: visible in `typeof` space.
pub const TS_SPACE_TYPEOF: u32 = 1 << 3;

const TS_IMPORT_ALIAS_SPACE_RECORD_SIZE: usize = 2 * size_of::<u32>();

const _: () = {
    assert!(size_of::<NodeSemanticId>() == size_of::<u32>());
    assert!(size_of::<Scope>() == 12);
    assert!(size_of::<SymbolFlags>() == size_of::<u32>());
    assert!(size_of::<DeclarationId>() == size_of::<u32>());
    assert!(size_of::<Declaration>() == 16);
    assert!(size_of::<Reference>() == 16);
    assert!(size_of::<ReferenceId>() == size_of::<u32>());
    assert!(size_of::<Range>() == 8);
    assert!(size_of::<NodeId>() == size_of::<u32>());
    assert!(size_of::<ScopeId>() == size_of::<u32>());
    assert!(size_of::<Option<ScopeId>>() == size_of::<u32>());
    assert!(size_of::<SymbolId>() == size_of::<u32>());
    assert!(size_of::<Option<SymbolId>>() == size_of::<u32>());
    assert!(unsafe { std::mem::transmute::<Option<ScopeId>, u32>(None) } == 0);
    assert!(
        unsafe { std::mem::transmute::<Option<ScopeId>, u32>(Some(ScopeId::from_usize(0))) }
            == !0u32
    );
    assert!(unsafe { std::mem::transmute::<Option<SymbolId>, u32>(None) } == 0);
    assert!(
        unsafe { std::mem::transmute::<Option<SymbolId>, u32>(Some(SymbolId::from_usize(0))) }
            == !0u32
    );
    assert!(
        unsafe { std::mem::transmute::<DeclarationId, u32>(DeclarationId::from_usize(0)) } == !0u32
    );
    assert!(
        unsafe { std::mem::transmute::<ReferenceId, u32>(ReferenceId::from_usize(0)) } == !0u32
    );
};

/// Returns the exact number of bytes required to serialize `semantic`.
#[inline]
pub fn buffer_size(semantic: &Semantic<'_>) -> usize {
    HEADER_SIZE
        + semantic.node_semantic.len() * size_of::<NodeSemanticId>()
        + semantic.scope_count() * size_of::<Scope>()
        + semantic.symbol_count() * size_of::<SymbolFlags>()
        + semantic.symbol_count() * size_of::<DeclarationId>()
        + semantic.declarations.len() * size_of::<Declaration>()
        + size_of_val(semantic.references.as_slice())
        + semantic.use_ids.len() * size_of::<ReferenceId>()
        + semantic.use_ranges.len() * size_of::<Range>()
        + semantic.redeclared.len() * size_of::<u64>()
        + semantic.ts_import_alias_spaces.len() * TS_IMPORT_ALIAS_SPACE_RECORD_SIZE
}

/// Serializes `semantic` into `buf` and returns the required byte length.
///
/// If `buf.len()` is smaller than required, returns the required byte length
/// without writing to `buf`.
pub fn serialize_into(semantic: &Semantic<'_>, buf: &mut [u8]) -> usize {
    // SAFETY: `buf` is valid for writes of `buf.len()` bytes.
    unsafe { serialize_into_ptr(semantic, buf.as_mut_ptr(), buf.len()) }
}

/// Serializes `semantic` into `dst` (capacity `cap` bytes), initializing all
/// `required` bytes when `cap >= required`.
///
/// If `cap < required`, returns `required` without writing to `dst`.
///
/// # Safety
///
/// When `cap >= buffer_size(semantic)`, `dst` must be valid for writes of
/// `required` bytes.
pub unsafe fn serialize_into_ptr(semantic: &Semantic<'_>, dst: *mut u8, cap: usize) -> usize {
    let required = buffer_size(semantic);
    if cap < required {
        return required;
    }

    let node_count = u32::try_from(semantic.node_semantic.len()).expect("node count exceeds u32");
    let scope_count = u32::try_from(semantic.scope_count()).expect("scope count exceeds u32");
    let symbol_count = u32::try_from(semantic.symbol_count()).expect("symbol count exceeds u32");
    let declaration_count =
        u32::try_from(semantic.declarations.len()).expect("declaration count exceeds u32");
    let reference_count =
        u32::try_from(semantic.references.as_slice().len()).expect("reference count exceeds u32");
    let use_count = u32::try_from(semantic.use_ids.len()).expect("use count exceeds u32");
    let redeclared_word_count =
        u32::try_from(semantic.redeclared.len() * 2).expect("redeclared word count exceeds u32");
    let ts_import_alias_count = u32::try_from(semantic.ts_import_alias_spaces.len())
        .expect("ts import alias count exceeds u32");

    debug_assert_eq!(semantic.use_ranges.len(), semantic.symbol_count());

    let root_scope = root_scope_id(semantic);
    let mut version_and_flags = FORMAT_VERSION;
    if root_scope != ScopeId::ROOT && semantic.scope_maps[ScopeId::ROOT].is_empty() {
        version_and_flags |= HEADER_FLAG_HIDE_EMPTY_GLOBAL;
    }

    let mut writer = Writer::new(dst);

    // ====================== Header ======================
    writer.write_u32_slice(&[
        version_and_flags,
        node_count,
        scope_count,
        symbol_count,
        declaration_count,
        reference_count,
        use_count,
        redeclared_word_count,
        ts_import_alias_count,
        root_scope.index() as u32,
    ]);

    // ====================== Dense SoA Sections ======================
    let (symbol_flags, symbol_declarations, _) = semantic.symbols.as_slices();
    #[cfg(target_endian = "little")]
    // SAFETY: Every slice element below is `#[repr(C)]` or `#[repr(transparent)]`
    // with no uninitialized padding bytes (verified by compile-time assertions),
    // and `writer` has capacity `required` for all sections combined.
    unsafe {
        // node_semantic
        writer.write_slice_bytes(&semantic.node_semantic.raw);
        // scopes
        writer.write_slice_bytes(&semantic.scopes().raw);
        // symbols
        writer.write_slice_bytes(symbol_flags);
        writer.write_slice_bytes(symbol_declarations);
        // declarations
        writer.write_slice_bytes(&semantic.declarations.raw);
        // references
        writer.write_slice_bytes(semantic.references.as_slice());
        // uses
        writer.write_slice_bytes(&semantic.use_ids);
        writer.write_slice_bytes(&semantic.use_ranges.raw);
        // redeclared
        writer.write_slice_bytes(&semantic.redeclared);
    }
    #[cfg(target_endian = "big")]
    {
        // node_semantic
        for &entry in &semantic.node_semantic.raw {
            writer.write_u32(entry.0);
        }
        // scopes
        for scope in &semantic.scopes().raw {
            writer.write_u32(scope.node.index() as u32);
            writer.write_u32(encode_opt_nonmax(scope.parent));
            writer.write_u32((scope.kind as u32) | ((scope.flags.bits() as u32) << 8));
        }
        // symbols
        for &entry in symbol_flags {
            writer.write_u32(entry.bits());
        }
        for &id in symbol_declarations {
            writer.write_u32(!(id.index() as u32));
        }
        // declarations
        for decl in &semantic.declarations.raw {
            writer.write_u32(decl.node.index() as u32);
            writer.write_u32(!(decl.symbol.index() as u32));
            writer.write_u32(!(decl.scope.index() as u32));
            writer.write_u32(decl.flags.bits());
        }
        // references
        for reference in semantic.references.as_slice() {
            writer.write_u32(reference.node.index() as u32);
            writer.write_u32(encode_opt_nonmax(reference.symbol));
            writer.write_u32(!(reference.scope.index() as u32));
            writer.write_u32(reference.flags.raw());
        }
        // uses
        for &id in &semantic.use_ids {
            writer.write_u32(!(id.index() as u32));
        }
        for range in &semantic.use_ranges.raw {
            writer.write_u32(range.start);
            writer.write_u32(range.len);
        }
        // redeclared
        for &word in &semantic.redeclared {
            writer.write_u32(word as u32);
            writer.write_u32((word >> 32) as u32);
        }
    }

    // ====================== Sparse Sections ======================
    if !semantic.ts_import_alias_spaces.is_empty() {
        write_ts_import_alias_spaces(&mut writer, &semantic.ts_import_alias_spaces);
    }

    debug_assert_eq!(writer.written(dst), required);
    required
}

#[inline]
fn root_scope_id(semantic: &Semantic<'_>) -> ScopeId {
    let root_node = semantic.scope(ScopeId::ROOT).node;
    semantic.scope_of(root_node).unwrap_or(ScopeId::ROOT)
}

#[cold]
#[inline(never)]
fn write_ts_import_alias_spaces(writer: &mut Writer, spaces: &HashMap<'_, SymbolId, TsSpaceMask>) {
    if spaces.len() == 1 {
        if let Some((&symbol, &mask)) = spaces.iter().next() {
            writer.write_u32_slice(&[symbol.index() as u32, mask.bits() as u32]);
        }
        return;
    }
    let mut entries = spaces
        .iter()
        .map(|(&symbol, &mask)| (symbol.index() as u32, mask.bits() as u32))
        .collect::<Vec<_>>();
    // In-place heapsort avoids pulling in `core::slice::sort`'s ~4.5 KiB
    // ipnsort/quicksort instantiation for this rare, tiny sparse table.
    heapsort_by_first(&mut entries);
    for (symbol, mask) in entries {
        writer.write_u32_slice(&[symbol, mask]);
    }
}

fn heapsort_by_first(slice: &mut [(u32, u32)]) {
    let len = slice.len();
    if len <= 1 {
        return;
    }
    let sift_down = |slice: &mut [(u32, u32)], mut root: usize, end: usize| loop {
        let mut child = root * 2 + 1;
        if child >= end {
            break;
        }
        if child + 1 < end && slice[child].0 < slice[child + 1].0 {
            child += 1;
        }
        if slice[root].0 < slice[child].0 {
            slice.swap(root, child);
            root = child;
        } else {
            break;
        }
    };
    for start in (0..len / 2).rev() {
        sift_down(slice, start, len);
    }
    for end in (1..len).rev() {
        slice.swap(0, end);
        sift_down(slice, 0, end);
    }
}

#[cfg(target_endian = "big")]
#[inline]
fn encode_opt_nonmax<I: Idx>(id: Option<I>) -> u32 {
    match id {
        Some(id) => !(id.index() as u32),
        None => 0,
    }
}

struct Writer {
    ptr: *mut u8,
}

impl Writer {
    #[inline]
    fn new(ptr: *mut u8) -> Self {
        Self { ptr }
    }

    #[cfg(target_endian = "big")]
    #[inline]
    fn write_u32(&mut self, value: u32) {
        let bytes = value.to_le_bytes();
        // SAFETY: Caller checked total buffer capacity up front.
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), self.ptr, bytes.len());
            self.ptr = self.ptr.add(bytes.len());
        }
    }

    #[inline]
    fn write_u32_slice(&mut self, values: &[u32]) {
        #[cfg(target_endian = "little")]
        // SAFETY: Caller checked total buffer capacity up front.
        unsafe {
            self.write_bytes(values.as_ptr().cast::<u8>(), size_of_val(values));
        }
        #[cfg(target_endian = "big")]
        for &value in values {
            self.write_u32(value);
        }
    }

    #[cfg(target_endian = "little")]
    #[inline]
    unsafe fn write_slice_bytes<T>(&mut self, values: &[T]) {
        // SAFETY: Caller guarantees `T` has no uninitialized padding bytes and
        // `self.ptr` has at least `size_of_val(values)` writable bytes.
        unsafe {
            self.write_bytes(values.as_ptr().cast::<u8>(), size_of_val(values));
        }
    }

    #[cfg(target_endian = "little")]
    #[inline]
    unsafe fn write_bytes(&mut self, src: *const u8, len: usize) {
        if len == 0 {
            return;
        }
        // SAFETY: Caller guarantees `self.ptr` has at least `len` writable bytes.
        unsafe {
            ptr::copy_nonoverlapping(src, self.ptr, len);
            self.ptr = self.ptr.add(len);
        }
    }

    #[inline]
    fn written(&self, start: *mut u8) -> usize {
        self.ptr as usize - start as usize
    }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::{Lang, SourceType};
    use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParserOptions, Parser};

    use super::*;
    use crate::{
        AnalyzeOptions, ReferenceSpace, analyze,
        scope::{ScopeFlags, ScopeKind},
    };

    struct Decoded {
        version: u32,
        header_flags: u32,
        root_scope: u32,
        node_semantic: Vec<u32>,
        scopes: Vec<[u32; 3]>,
        symbol_flags: Vec<u32>,
        symbol_declarations: Vec<u32>,
        declarations: Vec<[u32; 4]>,
        references: Vec<[u32; 4]>,
        use_ids: Vec<u32>,
        use_ranges: Vec<[u32; 2]>,
        redeclared: Vec<u32>,
        ts_import_alias_spaces: Vec<[u32; 2]>,
    }

    impl Decoded {
        fn decode_opt_id(raw: u32) -> Option<u32> {
            (raw != 0).then_some(!raw)
        }

        fn decode_id(raw: u32) -> u32 {
            assert_ne!(raw, 0);
            !raw
        }

        fn scope_parent(&self, scope: u32) -> Option<u32> {
            if scope == self.root_scope && (self.header_flags & HEADER_FLAG_HIDE_EMPTY_GLOBAL) != 0
            {
                return None;
            }
            Self::decode_opt_id(self.scopes[scope as usize][1])
        }

        fn scope_kind(&self, scope: u32) -> u8 {
            (self.scopes[scope as usize][2] & 0xff) as u8
        }

        fn scope_flags(&self, scope: u32) -> ScopeFlags {
            ScopeFlags::from_bits_retain(((self.scopes[scope as usize][2] >> 8) & 0xff) as u8)
        }

        fn symbol_primary_decl(&self, symbol: u32) -> [u32; 4] {
            let decl_id = Self::decode_id(self.symbol_declarations[symbol as usize]);
            self.declarations[decl_id as usize]
        }

        fn symbol_uses(&self, symbol: u32) -> Vec<u32> {
            let [start, len] = self.use_ranges[symbol as usize];
            self.use_ids[start as usize..(start + len) as usize]
                .iter()
                .copied()
                .map(Self::decode_id)
                .collect()
        }

        fn is_redeclared(&self, symbol: u32) -> bool {
            let word = (symbol >> 5) as usize;
            self.redeclared
                .get(word)
                .is_some_and(|&bits| (bits & (1u32 << (symbol & 31))) != 0)
        }

        fn scope_symbols(&self, scope: u32) -> Vec<u32> {
            let mut symbols = Vec::new();
            for decl in &self.declarations {
                if Self::decode_id(decl[2]) == scope {
                    let sym = Self::decode_id(decl[1]);
                    if !symbols.contains(&sym) {
                        symbols.push(sym);
                    }
                }
            }
            symbols
        }
    }

    fn decode(bytes: &[u8]) -> Decoded {
        let (byte_chunks, remainder) = bytes.as_chunks::<4>();
        assert!(remainder.is_empty());
        let words = byte_chunks
            .iter()
            .copied()
            .map(u32::from_le_bytes)
            .collect::<Vec<_>>();
        let mut cursor = 0usize;
        let mut take = |count: usize| -> &[u32] {
            let slice = &words[cursor..cursor + count];
            cursor += count;
            slice
        };
        let header = take(HEADER_WORDS);
        let version = header[0] & 0xffff;
        let header_flags = header[0] & !0xffff;
        let node_count = header[1] as usize;
        let scope_count = header[2] as usize;
        let symbol_count = header[3] as usize;
        let declaration_count = header[4] as usize;
        let reference_count = header[5] as usize;
        let use_count = header[6] as usize;
        let redeclared_word_count = header[7] as usize;
        let ts_import_alias_count = header[8] as usize;
        let root_scope = header[9];

        let node_semantic = take(node_count).to_vec();
        let scopes = take(scope_count * 3).as_chunks::<3>().0.to_vec();
        let symbol_flags = take(symbol_count).to_vec();
        let symbol_declarations = take(symbol_count).to_vec();
        let declarations = take(declaration_count * 4).as_chunks::<4>().0.to_vec();
        let references = take(reference_count * 4).as_chunks::<4>().0.to_vec();
        let use_ids = take(use_count).to_vec();
        let use_ranges = take(symbol_count * 2).as_chunks::<2>().0.to_vec();
        let redeclared = take(redeclared_word_count).to_vec();
        let ts_import_alias_spaces = take(ts_import_alias_count * 2).as_chunks::<2>().0.to_vec();
        assert_eq!(cursor, words.len());

        Decoded {
            version,
            header_flags,
            root_scope,
            node_semantic,
            scopes,
            symbol_flags,
            symbol_declarations,
            declarations,
            references,
            use_ids,
            use_ranges,
            redeclared,
            ts_import_alias_spaces,
        }
    }

    fn options(lang: Lang, source_type: SourceType) -> ParserOptions {
        ParserOptions {
            lang,
            source_type,
            ..Default::default()
        }
    }

    fn serialize(source: &str, options: ParserOptions) -> Decoded {
        let allocator = Allocator::default();
        let parsed = Parser::init(&allocator, source, options, NoTokenParserConfig).parse();
        assert!(parsed.diagnostics.is_empty());
        let analyzed = analyze(&parsed.ast, AnalyzeOptions::default());
        let semantic = analyzed.semantic.semantic();

        let size = buffer_size(semantic);
        let mut short = vec![0xaa; size.saturating_sub(1)];
        assert_eq!(serialize_into(semantic, &mut short), size);
        assert!(short.iter().all(|&b| b == 0xaa));

        let mut buf = vec![0u8; size];
        assert_eq!(serialize_into(semantic, &mut buf), size);
        decode(&buf)
    }

    #[test]
    fn scope_roots_and_barriers() {
        let js_script = options(Lang::Js, SourceType::Script);
        let js_module = options(Lang::Js, SourceType::Module);
        let js_cjs = options(Lang::Js, SourceType::CommonJs);
        let ts_module = options(Lang::Ts, SourceType::Module);

        let script = serialize("var a = 1;", js_script);
        assert_eq!(script.version, FORMAT_VERSION);
        assert_eq!(script.header_flags, 0);
        assert_eq!(script.root_scope, 0);
        assert_eq!(script.scope_parent(0), None);
        assert_eq!(script.scope_kind(0), ScopeKind::Global as u8);

        let module = serialize("const a = 1;", js_module);
        assert_eq!(module.root_scope, 1);
        assert_eq!(module.header_flags, HEADER_FLAG_HIDE_EMPTY_GLOBAL);
        assert_eq!(module.scope_parent(1), None);
        assert_eq!(Decoded::decode_opt_id(module.scopes[1][1]), Some(0));
        assert_eq!(module.scope_kind(1), ScopeKind::Module as u8);

        let cjs = serialize("const a = 1;", js_cjs);
        assert_eq!(cjs.root_scope, 1);
        assert_eq!(cjs.header_flags, HEADER_FLAG_HIDE_EMPTY_GLOBAL);
        assert_eq!(cjs.scope_parent(1), None);
        assert!(cjs.scope_flags(1).contains(ScopeFlags::ARGUMENTS_BARRIER));

        let global_aug = serialize("export {}; declare global { var g: number; }", ts_module);
        assert_eq!(global_aug.root_scope, 1);
        assert_eq!(global_aug.header_flags, 0);
        assert_eq!(global_aug.scope_parent(1), Some(0));
        assert_eq!(global_aug.scope_symbols(0).len(), 1);

        let fn_and_arrow = serialize("function f() { const g = () => arguments; }", js_module);
        assert_eq!(fn_and_arrow.scope_kind(2), ScopeKind::Function as u8);
        assert!(
            fn_and_arrow
                .scope_flags(2)
                .contains(ScopeFlags::ARGUMENTS_BARRIER)
        );
        assert_eq!(fn_and_arrow.scope_kind(3), ScopeKind::Function as u8);
        assert!(
            !fn_and_arrow
                .scope_flags(3)
                .contains(ScopeFlags::ARGUMENTS_BARRIER)
        );

        let static_block = serialize("class C { static { let x = 1; } }", js_module);
        assert_eq!(static_block.scope_kind(3), ScopeKind::StaticBlock as u8);
        assert!(
            static_block
                .scope_flags(3)
                .contains(ScopeFlags::ARGUMENTS_BARRIER)
        );
    }

    #[test]
    fn symbols_declarations_redeclared_and_import_aliases() {
        let js_script = options(Lang::Js, SourceType::Script);
        let js_module = options(Lang::Js, SourceType::Module);
        let ts_module = options(Lang::Ts, SourceType::Module);

        let const_decl = serialize("const a = 1;", js_module);
        let a_flags = SymbolFlags::from_bits_retain(const_decl.symbol_flags[0]);
        assert!(a_flags.contains(SymbolFlags::BLOCK_SCOPED_VAR | SymbolFlags::CONST_VAR));
        assert!(const_decl.redeclared.is_empty());
        assert!(const_decl.ts_import_alias_spaces.is_empty());

        let redecl = serialize("var x = 1; var x = 2;", js_script);
        assert!(redecl.is_redeclared(0));
        assert_eq!(redecl.declarations.len(), 2);
        assert_eq!(Decoded::decode_id(redecl.declarations[0][1]), 0);
        assert_eq!(Decoded::decode_id(redecl.declarations[1][1]), 0);

        let merged = serialize("interface C { a: number } class C {}", ts_module);
        assert!(merged.is_redeclared(0));
        let merged_flags = SymbolFlags::from_bits_retain(merged.symbol_flags[0]);
        assert!(merged_flags.contains(SymbolFlags::INTERFACE | SymbolFlags::CLASS));
        assert_eq!(merged.declarations.len(), 2);

        let alias_import = serialize(
            "namespace N { export type T = number; export const v = 1; } import A = N.T; import B = N.v;",
            ts_module,
        );
        assert_eq!(alias_import.ts_import_alias_spaces.len(), 2);
        assert!(
            alias_import.ts_import_alias_spaces[0][0] < alias_import.ts_import_alias_spaces[1][0]
        );
        assert_eq!(alias_import.ts_import_alias_spaces[0][1], TS_SPACE_TYPE);
        assert_eq!(
            alias_import.ts_import_alias_spaces[1][1],
            TS_SPACE_VALUE | TS_SPACE_TYPEOF
        );

        let annex_b = serialize("{ function f() {} } f;", js_script);
        assert_eq!(annex_b.symbol_flags.len(), 2);
        assert_eq!(
            annex_b.symbol_primary_decl(0)[0],
            annex_b.symbol_primary_decl(1)[0]
        );

        let dotted = serialize(
            "namespace N.M { export const x = 1; }\nconst M = 2;",
            ts_module,
        );
        assert_eq!(dotted.scope_symbols(1), vec![0, 3]);
        assert_eq!(dotted.scope_symbols(2), vec![1]);
        assert_eq!(dotted.scope_symbols(3), vec![2]);
        assert_eq!(dotted.scope_parent(2), Some(1));
        assert_eq!(dotted.scope_parent(3), Some(2));
        assert_eq!(dotted.scope_kind(2), ScopeKind::TsModule as u8);

        let ambient_enum = serialize("declare enum E { A = 1 }", ts_module);
        assert!(
            SymbolFlags::from_bits_retain(ambient_enum.declarations[0][3])
                .contains(SymbolFlags::REGULAR_ENUM | SymbolFlags::AMBIENT)
        );
        assert!(
            SymbolFlags::from_bits_retain(ambient_enum.declarations[1][3])
                .contains(SymbolFlags::ENUM_MEMBER | SymbolFlags::AMBIENT)
        );
    }

    #[test]
    fn references_uses_and_shadowed_internal_names() {
        let js_module = options(Lang::Js, SourceType::Module);
        let ts_module = options(Lang::Ts, SourceType::Module);

        let refs = serialize("let x = 1; x = globalFn(x); x += 1;", js_module);
        assert_eq!(refs.symbol_flags.len(), 1);
        assert_eq!(refs.symbol_uses(0), vec![0, 2, 3]);
        assert_eq!(Decoded::decode_opt_id(refs.references[0][1]), Some(0));
        assert_eq!(
            refs.references[0][3] & (REF_FLAG_READ | REF_FLAG_WRITE),
            REF_FLAG_WRITE
        );
        assert_eq!(Decoded::decode_opt_id(refs.references[1][1]), None);
        assert_eq!(
            refs.references[1][3] & (REF_FLAG_READ | REF_FLAG_WRITE),
            REF_FLAG_READ
        );
        assert_eq!(
            refs.references[2][3] & (REF_FLAG_READ | REF_FLAG_WRITE),
            REF_FLAG_READ
        );
        assert_eq!(
            refs.references[3][3] & (REF_FLAG_READ | REF_FLAG_WRITE),
            REF_FLAG_READ | REF_FLAG_WRITE
        );

        let decl_node = refs.symbol_primary_decl(0)[0] as usize;
        assert_eq!(
            refs.node_semantic[decl_node],
            NODE_SEMANTIC_TAG_SYMBOL << NODE_SEMANTIC_TAG_SHIFT
        );
        let ref_node = refs.references[1][0] as usize;
        assert_eq!(
            refs.node_semantic[ref_node],
            (NODE_SEMANTIC_TAG_REFERENCE << NODE_SEMANTIC_TAG_SHIFT) | 1
        );

        let type_ref = serialize("type T = number; let x: T;", ts_module);
        assert_eq!(
            (type_ref.references[0][3] >> REF_SPACE_SHIFT) & 0xff,
            ReferenceSpace::Type as u32
        );
        assert_eq!(
            type_ref.references[0][3] & (REF_FLAG_READ | REF_FLAG_WRITE),
            0
        );

        let shadowed = serialize("const f = function Foo<Foo>() { return Foo; };", ts_module);
        let fn_scope = Decoded::decode_id(shadowed.symbol_primary_decl(1)[2]);
        let scope_symbols = shadowed.scope_symbols(fn_scope);
        assert_eq!(scope_symbols.len(), 2);
        assert_ne!(scope_symbols[0], scope_symbols[1]);
        assert!(scope_symbols.iter().any(|&s| {
            SymbolFlags::from_bits_retain(shadowed.symbol_flags[s as usize]).in_value_space()
        }));
        assert!(scope_symbols.iter().any(|&s| {
            SymbolFlags::from_bits_retain(shadowed.symbol_flags[s as usize]).in_type_space()
        }));
    }
}
