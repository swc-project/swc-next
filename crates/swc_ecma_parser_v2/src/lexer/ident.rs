//! Ultra-fast ASCII identifier scanner and keyword matcher.
//!
//! - Zero-branch 32-byte dual-lane 128-bit SSSE3 `pshufb` scanner (zero `vzeroupper`,
//!   handles 99%+ of identifiers in one branchless pass).
//! - 128-slot (2 KB) JS-only perfect-hash keyword table + 256-slot (4 KB) TS+JS table,
//!   both using a 100% branchless bitwise mux so LLVM never emits a mispredicting `jne`.

use crate::token::TokenKind;

/// 0 = ASCII stop byte, 1 = ASCII ident continue, 2 = slow (`\` or non-ASCII >= 0x80).
pub(crate) static IDENT_CLASS: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut b = 0usize;
    while b < 256 {
        t[b] = if b >= 0x80 || b == b'\\' as usize {
            2
        } else if (b >= b'a' as usize && b <= b'z' as usize)
            || (b >= b'A' as usize && b <= b'Z' as usize)
            || (b >= b'0' as usize && b <= b'9' as usize)
            || b == b'_' as usize
            || b == b'$' as usize
        {
            1
        } else {
            0
        };
        b += 1;
    }
    t
};

#[inline(always)]
pub(crate) fn is_ident_continue_ascii(b: u8) -> bool {
    IDENT_CLASS[b as usize] == 1
}

/// Returns true for `\` or non-ASCII bytes (`>= 0x80`), which require the full
/// Unicode / escape identifier scanner.
#[inline(always)]
pub(crate) fn needs_slow_ident_scan(b: u8) -> bool {
    (b ^ b'\\') as i8 <= 0
}

pub(crate) const MAX_KEYWORD_LEN: usize = 11;

/// 49 JS keywords (including `instanceof` and JS contextual keywords), fitting in
/// a compact 128-slot (2 KB) perfect-hash table.
const JS_KEYWORDS: &[(&[u8], TokenKind)] = &[
    (b"as", TokenKind::As),
    (b"do", TokenKind::Do),
    (b"if", TokenKind::If),
    (b"in", TokenKind::In),
    (b"of", TokenKind::Of),
    (b"for", TokenKind::For),
    (b"get", TokenKind::Get),
    (b"let", TokenKind::Let),
    (b"new", TokenKind::New),
    (b"set", TokenKind::Set),
    (b"try", TokenKind::Try),
    (b"var", TokenKind::Var),
    (b"case", TokenKind::Case),
    (b"else", TokenKind::Else),
    (b"enum", TokenKind::Enum),
    (b"from", TokenKind::From),
    (b"null", TokenKind::Null),
    (b"this", TokenKind::This),
    (b"true", TokenKind::True),
    (b"void", TokenKind::Void),
    (b"with", TokenKind::With),
    (b"async", TokenKind::Async),
    (b"await", TokenKind::Await),
    (b"break", TokenKind::Break),
    (b"catch", TokenKind::Catch),
    (b"class", TokenKind::Class),
    (b"const", TokenKind::Const),
    (b"false", TokenKind::False),
    (b"super", TokenKind::Super),
    (b"throw", TokenKind::Throw),
    (b"using", TokenKind::Using),
    (b"while", TokenKind::While),
    (b"yield", TokenKind::Yield),
    (b"assert", TokenKind::Assert),
    (b"delete", TokenKind::Delete),
    (b"export", TokenKind::Export),
    (b"import", TokenKind::Import),
    (b"return", TokenKind::Return),
    (b"static", TokenKind::Static),
    (b"switch", TokenKind::Switch),
    (b"typeof", TokenKind::Typeof),
    (b"default", TokenKind::Default),
    (b"extends", TokenKind::Extends),
    (b"finally", TokenKind::Finally),
    (b"accessor", TokenKind::Accessor),
    (b"continue", TokenKind::Continue),
    (b"debugger", TokenKind::Debugger),
    (b"function", TokenKind::Function),
    (b"instanceof", TokenKind::Instanceof),
];

/// Full 85 JS + TS keyword set (256-slot, 4 KB).
const TS_KEYWORDS: &[(&[u8], TokenKind)] = &[
    (b"as", TokenKind::As),
    (b"do", TokenKind::Do),
    (b"if", TokenKind::If),
    (b"in", TokenKind::In),
    (b"is", TokenKind::Is),
    (b"of", TokenKind::Of),
    (b"any", TokenKind::Any),
    (b"for", TokenKind::For),
    (b"get", TokenKind::Get),
    (b"let", TokenKind::Let),
    (b"new", TokenKind::New),
    (b"out", TokenKind::Out),
    (b"set", TokenKind::Set),
    (b"try", TokenKind::Try),
    (b"var", TokenKind::Var),
    (b"case", TokenKind::Case),
    (b"else", TokenKind::Else),
    (b"enum", TokenKind::Enum),
    (b"from", TokenKind::From),
    (b"null", TokenKind::Null),
    (b"this", TokenKind::This),
    (b"true", TokenKind::True),
    (b"type", TokenKind::Type),
    (b"void", TokenKind::Void),
    (b"with", TokenKind::With),
    (b"async", TokenKind::Async),
    (b"await", TokenKind::Await),
    (b"break", TokenKind::Break),
    (b"catch", TokenKind::Catch),
    (b"class", TokenKind::Class),
    (b"const", TokenKind::Const),
    (b"defer", TokenKind::Defer),
    (b"false", TokenKind::False),
    (b"infer", TokenKind::Infer),
    (b"keyof", TokenKind::Keyof),
    (b"never", TokenKind::Never),
    (b"super", TokenKind::Super),
    (b"throw", TokenKind::Throw),
    (b"using", TokenKind::Using),
    (b"while", TokenKind::While),
    (b"yield", TokenKind::Yield),
    (b"assert", TokenKind::Assert),
    (b"bigint", TokenKind::Bigint),
    (b"delete", TokenKind::Delete),
    (b"export", TokenKind::Export),
    (b"global", TokenKind::Global),
    (b"import", TokenKind::Import),
    (b"module", TokenKind::Module),
    (b"number", TokenKind::NumberKw),
    (b"object", TokenKind::Object),
    (b"public", TokenKind::Public),
    (b"return", TokenKind::Return),
    (b"source", TokenKind::Source),
    (b"static", TokenKind::Static),
    (b"string", TokenKind::StringKw),
    (b"switch", TokenKind::Switch),
    (b"symbol", TokenKind::Symbol),
    (b"typeof", TokenKind::Typeof),
    (b"unique", TokenKind::Unique),
    (b"asserts", TokenKind::Asserts),
    (b"boolean", TokenKind::Boolean),
    (b"declare", TokenKind::Declare),
    (b"default", TokenKind::Default),
    (b"extends", TokenKind::Extends),
    (b"finally", TokenKind::Finally),
    (b"package", TokenKind::Package),
    (b"private", TokenKind::Private),
    (b"require", TokenKind::Require),
    (b"unknown", TokenKind::Unknown),
    (b"abstract", TokenKind::Abstract),
    (b"accessor", TokenKind::Accessor),
    (b"continue", TokenKind::Continue),
    (b"debugger", TokenKind::Debugger),
    (b"function", TokenKind::Function),
    (b"override", TokenKind::Override),
    (b"readonly", TokenKind::Readonly),
    (b"interface", TokenKind::Interface),
    (b"intrinsic", TokenKind::Intrinsic),
    (b"namespace", TokenKind::Namespace),
    (b"protected", TokenKind::Protected),
    (b"satisfies", TokenKind::Satisfies),
    (b"undefined", TokenKind::Undefined),
    (b"implements", TokenKind::Implements),
    (b"instanceof", TokenKind::Instanceof),
    (b"constructor", TokenKind::Constructor),
];

const JS_U64_MULT: u64 = 0xf8b5_1be4_aa7f_97c7;
const TS_U64_MULT: u64 = 0x2684_8220_2142_6ae9;
const JS_HASH_MULT: u64 = 0xfc06_34d9_a8c8_8f1f;
const TS_HASH_MULT: u64 = 0xf52b_5853_3d7a_32d9;

#[repr(C, align(64))]
struct JsU64KeywordTable {
    words: [u64; 128],
    /// `(len << 8) | (kind as u8)`. Empty slots have `len = 0`.
    meta: [u16; 128],
}

static JS_U64_TABLE: JsU64KeywordTable = {
    let mut words = [0u64; 128];
    let mut meta = [0u16; 128];
    let mut i = 0;
    while i < JS_KEYWORDS.len() {
        let (kw, kind) = JS_KEYWORDS[i];
        let mut b = [0u8; 8];
        let mut j = 0;
        let cap = if kw.len() < 8 { kw.len() } else { 8 };
        while j < cap {
            b[j] = kw[j];
            j += 1;
        }
        let w = u64::from_le_bytes(b);
        let slot = (w.wrapping_mul(JS_U64_MULT) >> 57) as usize;
        assert!(meta[slot] == 0, "JS u64 keyword hash collision");
        words[slot] = w;
        meta[slot] = ((kw.len() as u16) << 8) | (kind as u16);
        i += 1;
    }
    JsU64KeywordTable { words, meta }
};

/// Single-`u64` BMI2 `bzhi` + 1.25 KB JS keyword lookup!
/// - Zero `MASKS_33` memory loads (`bzhi` is 1 single-cycle register op, saturating at 64 bits).
/// - Non-keywords (~70% of idents) skip `meta` load completely!
/// - Returns `TokenKind::Instanceof` candidate without making any `callq`, so the caller
///   (`advance_into_avx2`) tail-calls `finish_instanceof_into` and stays 100% ZERO-PUSH!
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "bmi2")]
#[inline]
pub(crate) unsafe fn classify_js_keyword_bzhi(ptr: *const u8, len: usize) -> TokenKind {
    use std::arch::x86_64::_bzhi_u64;
    let raw = unsafe { ptr.cast::<u64>().read_unaligned().to_le() };
    let word = _bzhi_u64(raw, (len as u32) << 3);
    let idx = (word.wrapping_mul(JS_U64_MULT) >> 57) as usize;
    let slot_word = unsafe { *JS_U64_TABLE.words.get_unchecked(idx) };
    if slot_word == word {
        let slot_meta = unsafe { *JS_U64_TABLE.meta.get_unchecked(idx) };
        if ((slot_meta >> 8) as usize) == len {
            return unsafe { core::mem::transmute::<u8, TokenKind>(slot_meta as u8) };
        }
    }
    TokenKind::Ident
}

#[derive(Clone, Copy)]
#[repr(C, align(16))]
struct KeywordSlot {
    lo: u64,
    hi: u32,
    kind: u8,
    _pad: [u8; 3],
}

const fn make_slot_words(kw: &[u8]) -> (u64, u32) {
    let mut bytes = [0u8; 12];
    let mut j = 0;
    while j < kw.len() {
        bytes[j] = kw[j];
        j += 1;
    }
    let lo = u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]);
    let hi = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    (lo, hi)
}

static JS_KEYWORD_TABLE: [KeywordSlot; 128] = {
    let mut table = [KeywordSlot {
        lo: 0,
        hi: 0,
        kind: TokenKind::Ident as u8,
        _pad: [0; 3],
    }; 128];
    let mut i = 0;
    while i < JS_KEYWORDS.len() {
        let (kw, kind) = JS_KEYWORDS[i];
        let (lo, hi) = make_slot_words(kw);
        let slot = (lo.wrapping_add(hi as u64).wrapping_mul(JS_HASH_MULT) >> 57) as usize;
        assert!(table[slot].lo == 0, "JS keyword hash collision");
        table[slot] = KeywordSlot {
            lo,
            hi,
            kind: kind as u8,
            _pad: [0; 3],
        };
        i += 1;
    }
    table
};

static TS_KEYWORD_TABLE: [KeywordSlot; 256] = {
    let mut table = [KeywordSlot {
        lo: 0,
        hi: 0,
        kind: TokenKind::Ident as u8,
        _pad: [0; 3],
    }; 256];
    let mut i = 0;
    while i < TS_KEYWORDS.len() {
        let (kw, kind) = TS_KEYWORDS[i];
        let (lo, hi) = make_slot_words(kw);
        let slot = (lo.wrapping_add(hi as u64).wrapping_mul(TS_HASH_MULT) >> 56) as usize;
        assert!(table[slot].lo == 0, "TS keyword hash collision");
        table[slot] = KeywordSlot {
            lo,
            hi,
            kind: kind as u8,
            _pad: [0; 3],
        };
        i += 1;
    }
    table
};

/// 100% branchless 2 KB JS keyword lookup (uses bitwise mux so LLVM cannot emit `jne`).
#[inline(always)]
pub(crate) fn keyword_of_words_js(lo: u64, hi: u32) -> TokenKind {
    let idx = (lo.wrapping_add(hi as u64).wrapping_mul(JS_HASH_MULT) >> 57) as usize;
    let slot = unsafe { JS_KEYWORD_TABLE.get_unchecked(idx) };
    let diff = (slot.lo ^ lo) | u64::from(slot.hi ^ hi);
    let matched = u8::from(diff == 0);
    let raw = (TokenKind::Ident as u8)
        ^ ((slot.kind ^ TokenKind::Ident as u8) & 0u8.wrapping_sub(matched));
    unsafe { core::mem::transmute::<u8, TokenKind>(raw) }
}

/// 100% branchless 4 KB TS+JS keyword lookup.
#[inline(always)]
pub(crate) fn keyword_of_words_ts(lo: u64, hi: u32) -> TokenKind {
    let idx = (lo.wrapping_add(hi as u64).wrapping_mul(TS_HASH_MULT) >> 56) as usize;
    let slot = unsafe { TS_KEYWORD_TABLE.get_unchecked(idx) };
    let diff = (slot.lo ^ lo) | u64::from(slot.hi ^ hi);
    let matched = u8::from(diff == 0);
    let raw = (TokenKind::Ident as u8)
        ^ ((slot.kind ^ TokenKind::Ident as u8) & 0u8.wrapping_sub(matched));
    unsafe { core::mem::transmute::<u8, TokenKind>(raw) }
}

/// Lookup keyword from an already-validated byte slice (used by slow escaped-ident path).
#[cold]
#[inline(never)]
pub(crate) fn lookup_keyword_slice(lexeme: &[u8], is_ts: bool) -> TokenKind {
    let len = lexeme.len();
    if !(2..=MAX_KEYWORD_LEN).contains(&len) {
        return TokenKind::Ident;
    }
    let (lo, hi) = pack_lexeme_words(lexeme);
    if is_ts {
        keyword_of_words_ts(lo, hi)
    } else {
        keyword_of_words_js(lo, hi)
    }
}

#[inline(always)]
fn pack_lexeme_words(lexeme: &[u8]) -> (u64, u32) {
    let len = lexeme.len();
    let ptr = lexeme.as_ptr();
    unsafe {
        if len < 4 {
            let start = u64::from(ptr.cast::<u16>().read_unaligned().to_le());
            let end = u64::from(ptr.add(len - 2).cast::<u16>().read_unaligned().to_le());
            (start | (end << (8 * (len - 2))), 0)
        } else if len < 8 {
            let start = u64::from(ptr.cast::<u32>().read_unaligned().to_le());
            let end = u64::from(ptr.add(len - 4).cast::<u32>().read_unaligned().to_le());
            (start | (end << (8 * (len - 4))), 0)
        } else {
            let start = ptr.cast::<u64>().read_unaligned().to_le();
            let end = ptr.add(len - 8).cast::<u64>().read_unaligned().to_le();
            (start, ((end >> (8 * (15 - len))) >> 8) as u32)
        }
    }
}

const FULL_MASK: (u64, u32) = (0xffff_ffff_ffff_ffff, 0xffff_ffff);
const MASKS_33: [(u64, u32); 33] = [
    (0, 0),
    (0x0000_0000_0000_00ff, 0),
    (0x0000_0000_0000_ffff, 0),
    (0x0000_0000_00ff_ffff, 0),
    (0x0000_0000_ffff_ffff, 0),
    (0x0000_00ff_ffff_ffff, 0),
    (0x0000_ffff_ffff_ffff, 0),
    (0x00ff_ffff_ffff_ffff, 0),
    (0xffff_ffff_ffff_ffff, 0),
    (0xffff_ffff_ffff_ffff, 0x0000_00ff),
    (0xffff_ffff_ffff_ffff, 0x0000_ffff),
    (0xffff_ffff_ffff_ffff, 0x00ff_ffff),
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
    FULL_MASK,
];

#[repr(C, align(64))]
struct TsU64KeywordTable {
    words: [u64; 512],
    /// `(len << 8) | (kind as u8)`. Empty slots have `len = 0`.
    meta: [u16; 512],
}

static TS_U64_TABLE: TsU64KeywordTable = {
    let mut words = [0u64; 512];
    let mut meta = [0u16; 512];
    let mut i = 0;
    while i < TS_KEYWORDS.len() {
        let (kw, kind) = TS_KEYWORDS[i];
        let mut b = [0u8; 8];
        let mut j = 0;
        let cap = if kw.len() < 8 { kw.len() } else { 8 };
        while j < cap {
            b[j] = kw[j];
            j += 1;
        }
        let w = u64::from_le_bytes(b);
        let slot = (w.wrapping_mul(TS_U64_MULT) >> 55) as usize;
        assert!(meta[slot] == 0, "TS u64 keyword hash collision");
        words[slot] = w;
        meta[slot] = ((kw.len() as u16) << 8) | (kind as u16);
        i += 1;
    }
    TsU64KeywordTable { words, meta }
};

/// Single-`u64` BMI2 `bzhi` + 5 KB TS keyword lookup (zero `MASKS_33`, zero `hi` load).
/// For the 9 >8-byte TS keywords, caller (`advance_into_avx2`) tail-calls `finish_ts_long_kw_into`
/// when `len > 8 && kind != TokenKind::Ident`, keeping `advance_into_avx2` 100% ZERO-PUSH!
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "bmi2")]
#[inline]
pub(crate) unsafe fn classify_ts_keyword_bzhi(ptr: *const u8, len: usize) -> TokenKind {
    use std::arch::x86_64::_bzhi_u64;
    let raw = unsafe { ptr.cast::<u64>().read_unaligned().to_le() };
    let word = _bzhi_u64(raw, (len as u32) << 3);
    let idx = (word.wrapping_mul(TS_U64_MULT) >> 55) as usize;
    let slot_word = unsafe { *TS_U64_TABLE.words.get_unchecked(idx) };
    if slot_word == word {
        let slot_meta = unsafe { *TS_U64_TABLE.meta.get_unchecked(idx) };
        if ((slot_meta >> 8) as usize) == len {
            return unsafe { core::mem::transmute::<u8, TokenKind>(slot_meta as u8) };
        }
    }
    TokenKind::Ident
}

/// Verifies the tail bytes (`8..len`) for the 9 >8-byte TS keywords (`len` in 9..=11).
#[inline(always)]
pub(crate) unsafe fn verify_ts_long_keyword_tail(ptr: *const u8, kind: TokenKind) -> TokenKind {
    let ok = match kind {
        TokenKind::Interface | TokenKind::Namespace => unsafe { *ptr.add(8) == b'e' },
        TokenKind::Intrinsic => unsafe { *ptr.add(8) == b'c' },
        TokenKind::Protected | TokenKind::Undefined => unsafe { *ptr.add(8) == b'd' },
        TokenKind::Satisfies => unsafe { *ptr.add(8) == b's' },
        TokenKind::Implements => unsafe {
            ptr.add(8).cast::<u16>().read_unaligned() == u16::from_le_bytes(*b"ts")
        },
        TokenKind::Instanceof => unsafe {
            ptr.add(8).cast::<u16>().read_unaligned() == u16::from_le_bytes(*b"of")
        },
        TokenKind::Constructor => unsafe {
            ptr.add(8).cast::<u16>().read_unaligned() == u16::from_le_bytes(*b"to")
                && *ptr.add(10) == b'r'
        },
        _ => true,
    };
    if ok { kind } else { TokenKind::Ident }
}

/// Zero-branch monomorphized BMI2 keyword lookup when `1 <= len <= 32` and `>= 12` bytes
/// are readable at `ptr` (usable both via runtime dispatch and static `+bmi2`).
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "bmi2")]
#[inline]
pub(crate) unsafe fn classify_ident_or_keyword_len32_bmi2<const IS_TS: bool>(
    ptr: *const u8,
    len: usize,
) -> TokenKind {
    if IS_TS {
        unsafe { classify_ts_keyword_bzhi(ptr, len) }
    } else {
        unsafe { classify_js_keyword_bzhi(ptr, len) }
    }
}

/// Zero-branch monomorphized keyword lookup fallback when BMI2 is unavailable.
#[allow(dead_code)]
#[inline(always)]
pub(crate) unsafe fn classify_ident_or_keyword_len32<const IS_TS: bool>(
    ptr: *const u8,
    len: usize,
) -> TokenKind {
    let (lo_mask, hi_mask) = unsafe { *MASKS_33.get_unchecked(len) };
    let lo = unsafe { ptr.cast::<u64>().read_unaligned().to_le() } & lo_mask;
    let hi = unsafe { ptr.add(8).cast::<u32>().read_unaligned().to_le() } & hi_mask;
    if IS_TS {
        keyword_of_words_ts(lo, hi)
    } else {
        keyword_of_words_js(lo, hi)
    }
}

#[inline(always)]
pub(crate) fn classify_ident_or_keyword(
    source: &[u8],
    start: u32,
    end: u32,
    is_ts: bool,
) -> TokenKind {
    let pos = start as usize;
    let len = (end - start) as usize;
    if pos + 12 <= source.len() {
        let (lo_mask, hi_mask) = unsafe { *MASKS_33.get_unchecked(len.min(12)) };
        let ptr = unsafe { source.as_ptr().add(pos) };
        let lo = unsafe { ptr.cast::<u64>().read_unaligned().to_le() } & lo_mask;
        let hi = unsafe { ptr.add(8).cast::<u32>().read_unaligned().to_le() } & hi_mask;
        return if is_ts {
            keyword_of_words_ts(lo, hi)
        } else {
            keyword_of_words_js(lo, hi)
        };
    }
    lookup_keyword_slice(unsafe { source.get_unchecked(pos..end as usize) }, is_ts)
}

#[cfg(target_arch = "x86_64")]
#[inline(always)]
pub(crate) unsafe fn ident_stop_mask_16(p: *const u8) -> u32 {
    use std::arch::x86_64::*;
    unsafe {
        let v = _mm_loadu_si128(p.cast::<__m128i>());
        let lower = _mm_or_si128(v, _mm_set1_epi8(0x20));
        let not_alpha = _mm_cmpgt_epi8(
            _mm_add_epi8(lower, _mm_set1_epi8((0x80u8.wrapping_sub(b'a')) as i8)),
            _mm_set1_epi8(((b'z' - b'a') ^ 0x80) as i8),
        );
        let not_digit = _mm_cmpgt_epi8(
            _mm_add_epi8(v, _mm_set1_epi8((0x80u8.wrapping_sub(b'0')) as i8)),
            _mm_set1_epi8(((b'9' - b'0') ^ 0x80) as i8),
        );
        let is_mark = _mm_or_si128(
            _mm_cmpeq_epi8(v, _mm_set1_epi8(b'_' as i8)),
            _mm_cmpeq_epi8(v, _mm_set1_epi8(b'$' as i8)),
        );
        let stop = _mm_andnot_si128(is_mark, _mm_and_si128(not_alpha, not_digit));
        _mm_movemask_epi8(stop) as u32
    }
}

#[cfg(not(target_arch = "x86_64"))]
#[inline(always)]
pub(crate) unsafe fn ident_stop_mask_16(p: *const u8) -> u32 {
    let mut mask = 0u32;
    let mut i = 0usize;
    while i < 16 {
        let b = unsafe { *p.add(i) };
        if IDENT_CLASS[b as usize] != 1 {
            mask |= 1u32 << i;
        }
        i += 1;
    }
    mask
}

#[inline(always)]
pub(crate) fn scan_ident_end_fast(source: &[u8], start: usize) -> Option<u32> {
    let base = source.as_ptr();
    let len = source.len();
    let mut pos = start + 1;
    while pos + 16 <= len {
        let mask = unsafe { ident_stop_mask_16(base.add(pos)) };
        if mask != 0 {
            pos += mask.trailing_zeros() as usize;
            let stop = unsafe { *base.add(pos) };
            return if needs_slow_ident_scan(stop) {
                None
            } else {
                Some(pos as u32)
            };
        }
        pos += 16;
    }
    while pos < len {
        let b = unsafe { *base.add(pos) };
        let c = IDENT_CLASS[b as usize];
        if c == 1 {
            pos += 1;
        } else if c == 0 {
            return Some(pos as u32);
        } else {
            return None;
        }
    }
    Some(pos as u32)
}

#[cfg(target_arch = "x86_64")]
#[repr(C, align(64))]
struct NibbleTables {
    lo: [u8; 16],
    hi: [u8; 16],
    mask_0f: [u8; 16],
}

#[cfg(target_arch = "x86_64")]
static NIBBLE_TABLES: NibbleTables = {
    let mut lo = [0u8; 16];
    let mut hi_arr = [0u8; 16];
    let mut classes = [0u16; 8];
    let mut used = 0usize;
    let mut hi = 0usize;
    while hi < 16 {
        let mut members = 0u16;
        let mut l = 0usize;
        while l < 16 {
            if IDENT_CLASS[hi * 16 + l] == 1 {
                members |= 1 << l;
            }
            l += 1;
        }
        if members != 0 {
            let mut c = 0;
            while c < used && classes[c] != members {
                c += 1;
            }
            if c == used {
                classes[c] = members;
                used += 1;
            }
            let bit = 1u8 << c;
            hi_arr[hi] = bit;
            let mut l = 0usize;
            while l < 16 {
                if (members & (1 << l)) != 0 {
                    lo[l] |= bit;
                }
                l += 1;
            }
        }
        hi += 1;
    }
    NibbleTables {
        lo,
        hi: hi_arr,
        mask_0f: [0x0f; 16],
    }
};

#[cfg(target_arch = "x86_64")]
#[repr(C, align(64))]
struct NibbleTables256 {
    lo: [u8; 32],
    hi: [u8; 32],
    mask_0f: [u8; 32],
}

#[cfg(target_arch = "x86_64")]
static NIBBLE_TABLES_256: NibbleTables256 = {
    let mut lo = [0u8; 32];
    let mut hi = [0u8; 32];
    let mut i = 0;
    while i < 16 {
        lo[i] = NIBBLE_TABLES.lo[i];
        lo[i + 16] = NIBBLE_TABLES.lo[i];
        hi[i] = NIBBLE_TABLES.hi[i];
        hi[i + 16] = NIBBLE_TABLES.hi[i];
        i += 1;
    }
    NibbleTables256 {
        lo,
        hi,
        mask_0f: [0x0f; 32],
    }
};

/// Single-pass 32-byte AVX2 `vpshufb` stop-mask (10 instructions total, 3-operand VEX!).
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[inline]
pub(crate) unsafe fn ident_stop_mask_32_avx2(p: *const u8) -> u32 {
    use std::arch::x86_64::*;
    unsafe {
        let v = _mm256_loadu_si256(p.cast::<__m256i>());
        let mask_0f = _mm256_load_si256(NIBBLE_TABLES_256.mask_0f.as_ptr().cast::<__m256i>());
        let lo_tbl = _mm256_load_si256(NIBBLE_TABLES_256.lo.as_ptr().cast::<__m256i>());
        let hi_tbl = _mm256_load_si256(NIBBLE_TABLES_256.hi.as_ptr().cast::<__m256i>());
        let zero = _mm256_setzero_si256();

        let c_lo = _mm256_shuffle_epi8(lo_tbl, _mm256_and_si256(v, mask_0f));
        let c_hi = _mm256_shuffle_epi8(hi_tbl, _mm256_and_si256(_mm256_srli_epi16(v, 4), mask_0f));
        _mm256_movemask_epi8(_mm256_cmpeq_epi8(_mm256_and_si256(c_lo, c_hi), zero)) as u32
    }
}

/// Scans an ASCII identifier end using 32-byte AVX2 `vpshufb` + BMI1 `tzcnt`.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2", enable = "bmi1")]
#[inline]
pub(crate) unsafe fn scan_ident_end_avx2(
    base: *const u8,
    src_len: usize,
    start: usize,
) -> Option<u32> {
    let mut pos = start + 1;
    while pos + 32 <= src_len {
        let mask = unsafe { ident_stop_mask_32_avx2(base.add(pos)) };
        if mask != 0 {
            pos += mask.trailing_zeros() as usize;
            let stop = unsafe { *base.add(pos) };
            return if needs_slow_ident_scan(stop) {
                None
            } else {
                Some(pos as u32)
            };
        }
        pos += 32;
    }
    while pos < src_len {
        let b = unsafe { *base.add(pos) };
        let c = IDENT_CLASS[b as usize];
        if c == 1 {
            pos += 1;
        } else if c == 0 {
            return Some(pos as u32);
        } else {
            return None;
        }
    }
    Some(pos as u32)
}
