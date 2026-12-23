use std::{
    collections::hash_map::Entry,
    hash::{Hash, Hasher},
    str,
};

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Span, is_ident_continue_ascii, is_ident_start_ascii, is_identifier_continue,
    is_identifier_start,
};
use swc_next_simd::prelude::*;

use crate::util::next_code_point;

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Precomputed 1- and 2-byte Source Map VLQ encodings for all `vlq < 1024`
/// (signed deltas in `-511..=511`). For `vlq < 32`, only the first byte is part
/// of the output and the second byte is ignored padding.
const VLQ_2BYTE: [[u8; 2]; 1024] = {
    let mut table = [[0u8; 2]; 1024];
    let mut i = 0usize;
    while i < 32 {
        table[i] = [BASE64[i], 0];
        i += 1;
    }
    while i < 1024 {
        table[i] = [BASE64[(i & 31) | 32], BASE64[i >> 5]];
        i += 1;
    }
    table
};

/// Original source position and optional name index for a mapped [`SourceMapMapping`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceMapOriginal {
    pub line: u32,
    pub column: u32,
    pub name_index: Option<u32>,
}

/// A single source map entry with zero-based UTF-16 column and original
/// position.
///
/// The generated line is tracked per-line by [`RawSourceMap::lines`]. When
/// [`Self::original`] returns `None`, the entry represents a 1-field unmapped
/// segment that breaks source-map inheritance for synthetic generated code.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceMapMapping {
    generated_column: u32,
    /// `u32::MAX` for unmapped 1-field segments.
    original_line: u32,
    original_column: u32,
    /// `u32::MAX` when no name is attached.
    name_index: u32,
}

impl SourceMapMapping {
    /// Create a mapped source map entry.
    #[inline]
    pub const fn mapped(
        generated_column: u32,
        original_line: u32,
        original_column: u32,
        name_index: Option<u32>,
    ) -> Self {
        Self {
            generated_column,
            original_line,
            original_column,
            name_index: match name_index {
                Some(idx) => idx,
                None => u32::MAX,
            },
        }
    }

    /// Create a 1-field unmapped source map entry.
    #[inline]
    pub const fn unmapped(generated_column: u32) -> Self {
        Self {
            generated_column,
            original_line: u32::MAX,
            original_column: 0,
            name_index: u32::MAX,
        }
    }

    /// Zero-based generated UTF-16 column number.
    #[inline]
    pub const fn generated_column(&self) -> u32 {
        self.generated_column
    }

    /// Original source position and optional name index, or `None` for an
    /// unmapped segment.
    #[inline]
    pub const fn original(&self) -> Option<SourceMapOriginal> {
        if self.original_line == u32::MAX {
            None
        } else {
            Some(SourceMapOriginal {
                line: self.original_line,
                column: self.original_column,
                name_index: if self.name_index == u32::MAX {
                    None
                } else {
                    Some(self.name_index)
                },
            })
        }
    }
}

/// Structured source map data produced without VLQ encoding.
///
/// Stores [`SourceMapMapping`] entries grouped by generated line so bundlers
/// composing with an upstream source map can consume coordinates directly
/// without a VLQ encode/decode round trip.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RawSourceMap<N = String> {
    pub sources: Vec<String>,
    pub names: Vec<N>,
    mappings: Vec<SourceMapMapping>,
    /// Mapping index where each generated line `1..=generated_lines` starts.
    line_starts: Vec<u32>,
}

impl<N> RawSourceMap<N> {
    /// All structured mappings in generated order without generated line numbers.
    ///
    /// Use [`Self::lines`] to iterate with zero-based generated line indices.
    #[inline]
    pub fn mappings(&self) -> &[SourceMapMapping] {
        &self.mappings
    }

    /// Number of generated line breaks (`;` separators in VLQ output).
    #[inline]
    pub fn generated_lines(&self) -> u32 {
        self.line_starts.len() as u32
    }

    /// Iterate over mappings grouped by zero-based generated line.
    #[inline]
    pub fn lines(&self) -> impl Iterator<Item = &[SourceMapMapping]> + '_ {
        let mut start = 0usize;
        let line_count = self.line_starts.len() + 1;
        (0..line_count).map(move |line| {
            let end = self
                .line_starts
                .get(line)
                .map_or(self.mappings.len(), |&idx| idx as usize);
            let slice = &self.mappings[start..end];
            start = end;
            slice
        })
    }
}

impl RawSourceMap<&str> {
    /// Convert borrowed `names` into owned `String`s.
    pub fn into_owned(self) -> RawSourceMap {
        RawSourceMap {
            sources: self.sources,
            names: self.names.into_iter().map(str::to_owned).collect(),
            mappings: self.mappings,
            line_starts: self.line_starts,
        }
    }
}

/// Source map v3 data produced by code generation and transform APIs.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SourceMap<N = String> {
    pub sources: Vec<String>,
    pub names: Vec<N>,
    pub mappings: String,
}

impl<N: AsRef<str>> SourceMap<N> {
    /// Serialize as a Source Map v3 JSON string.
    ///
    /// Pass `Some(source)` to embed the original source in `sourcesContent`,
    /// or `None` to omit `sourcesContent`.
    pub fn to_json_string(&self, source: Option<&str>) -> String {
        let mut capacity = 128 + self.mappings.len();
        for s in &self.sources {
            capacity += s.len() + 4;
        }
        for name in &self.names {
            capacity += name.as_ref().len() + 4;
        }
        if let Some(source) = source {
            capacity += source.len() + (source.len() >> 3) + 20;
        }

        let mut out = Vec::with_capacity(capacity);
        out.extend_from_slice(b"{\"version\":3,\"sources\":[");
        for (i, s) in self.sources.iter().enumerate() {
            if i != 0 {
                out.push(b',');
            }
            push_json_string(&mut out, s.as_bytes());
        }
        out.push(b']');

        if let Some(source) = source {
            out.extend_from_slice(b",\"sourcesContent\":[");
            push_json_string(&mut out, source.as_bytes());
            out.push(b']');
        }

        out.extend_from_slice(b",\"names\":[");
        for (i, name) in self.names.iter().enumerate() {
            if i != 0 {
                out.push(b',');
            }
            push_json_string(&mut out, name.as_ref().as_bytes());
        }
        out.push(b']');

        out.extend_from_slice(b",\"mappings\":");
        push_json_string(&mut out, self.mappings.as_bytes());
        out.push(b'}');

        debug_assert!(str::from_utf8(&out).is_ok());
        // SAFETY: All inputs are valid UTF-8 (`&str`) and `push_json_string` preserves UTF-8.
        unsafe { String::from_utf8_unchecked(out) }
    }
}

impl SourceMap<&str> {
    /// Convert borrowed `names` into owned `String`s.
    pub fn into_owned(self) -> SourceMap {
        SourceMap {
            sources: self.sources,
            names: self.names.into_iter().map(str::to_owned).collect(),
            mappings: self.mappings,
        }
    }
}

const LOWER_HEX: &[u8; 16] = b"0123456789abcdef";

fn push_json_string(out: &mut Vec<u8>, bytes: &[u8]) {
    out.push(b'"');
    let mut start = 0;
    let mut i = 0;
    let len = bytes.len();
    while i < len {
        let mut found = false;
        while let Some(chunk) = bytes[i..].first_chunk::<16>() {
            let v = u8x16::from_array(*chunk);
            let special = v.simd_lt(u8x16::splat(0x20))
                | v.simd_eq(u8x16::splat(b'"'))
                | v.simd_eq(u8x16::splat(b'\\'));
            let run = special.first_set().unwrap_or(16);
            i += run;
            if run < 16 {
                found = true;
                break;
            }
        }
        if !found {
            while i < len {
                let b = bytes[i];
                if b < 0x20 || b == b'"' || b == b'\\' {
                    found = true;
                    break;
                }
                i += 1;
            }
            if !found {
                break;
            }
        }
        if start < i {
            out.extend_from_slice(&bytes[start..i]);
        }
        let b = bytes[i];
        match b {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            0x08 => out.extend_from_slice(b"\\b"),
            0x0c => out.extend_from_slice(b"\\f"),
            _ => {
                out.extend_from_slice(&[
                    b'\\',
                    b'u',
                    b'0',
                    b'0',
                    LOWER_HEX[(b >> 4) as usize],
                    LOWER_HEX[(b & 0x0f) as usize],
                ]);
            }
        }
        i += 1;
        start = i;
    }
    if start < len {
        out.extend_from_slice(&bytes[start..]);
    }
    out.push(b'"');
}

#[allow(dead_code)] // Used when independently-generated chunks are joined.
#[derive(Clone, Copy, Default)]
pub(crate) struct SourceMapState {
    // This isn't stored in the source map. It's only used to join source map
    // chunks together correctly.
    pub(crate) generated_line: i32,

    // These are stored in the source map in VLQ format.
    pub(crate) generated_column: i32,
    pub(crate) source_index: i32,
    pub(crate) original_line: i32,
    pub(crate) original_column: i32,
    pub(crate) original_name: i32,
    pub(crate) has_original_name: bool,
}

#[allow(dead_code)] // Used when independently-generated chunks are joined.
pub(crate) struct MappingsBuffer {
    pub(crate) data: Vec<u8>,
    pub(crate) first_name_offset: Option<u32>,
}

#[allow(dead_code)] // The single-source adapter only consumes part of a chunk.
pub(crate) struct Chunk<'a> {
    pub(crate) buffer: MappingsBuffer,
    pub(crate) quoted_names: Vec<&'a str>,

    // This end state is used to rewrite the start of a following source map
    // chunk so the delta-encoded VLQ numbers are preserved.
    pub(crate) end_state: SourceMapState,

    // There normally isn't a source mapping at the end of the file, but this
    // is needed when another source map chunk is appended after this one.
    pub(crate) final_generated_column: i32,
    pub(crate) should_ignore: bool,
}

impl<'a> Chunk<'a> {
    pub(crate) fn finalize(self, source_path: String) -> SourceMap<&'a str> {
        let Chunk {
            buffer: MappingsBuffer { data: mappings, .. },
            quoted_names: names,
            ..
        } = self;
        debug_assert!(str::from_utf8(&mappings).is_ok());
        // SAFETY: `mappings` contains only ASCII VLQ characters, `,`, and `;`.
        let mappings = unsafe { String::from_utf8_unchecked(mappings) };
        SourceMap {
            sources: vec![source_path],
            names,
            mappings,
        }
    }
}

struct NonAsciiLine {
    byte_offset_to_first_non_ascii: i32,
    columns: Vec<i32>,
}

#[derive(Default)]
pub(crate) struct LineOffsetTables {
    line_starts: Vec<i32>,
    non_ascii: FxHashMap<u32, NonAsciiLine>,
}

impl LineOffsetTables {
    #[inline]
    fn find_line(
        &self,
        original_loc: i32,
        previous_line: usize,
        has_prev_state: bool,
    ) -> (usize, i32, i32) {
        let starts = self.line_starts.as_slice();
        // `starts` ends with an `i32::MAX` sentinel, so `starts[line + 1]` is always valid.
        let num_lines = starts.len() - 1;
        let line = if has_prev_state {
            let next = previous_line + 1;
            if next < num_lines && starts[next] <= original_loc {
                if original_loc < starts[next + 1] {
                    next
                } else {
                    Self::gallop_forward(starts, num_lines, next, original_loc)
                }
            } else if original_loc < starts[previous_line] {
                Self::gallop_backward(starts, previous_line, original_loc)
            } else {
                previous_line
            }
        } else if original_loc < starts[1] {
            0
        } else {
            Self::gallop_forward(starts, num_lines, 0, original_loc)
        };
        (line, starts[line], starts[line + 1])
    }

    #[inline]
    fn gallop_forward(starts: &[i32], num_lines: usize, base: usize, original_loc: i32) -> usize {
        let mut lo = base + 1;
        if lo >= num_lines {
            return num_lines - 1;
        }
        let mut step = 1usize;
        while step < num_lines - lo && starts[lo + step] <= original_loc {
            lo += step;
            step <<= 1;
        }
        let hi = lo.saturating_add(step).min(num_lines);
        lo + starts[lo + 1..hi].partition_point(|&start| start <= original_loc)
    }

    #[cold]
    fn gallop_backward(starts: &[i32], previous_line: usize, original_loc: i32) -> usize {
        if previous_line == 0 {
            return 0;
        }
        let mut hi = previous_line - 1;
        if starts[hi] <= original_loc {
            return hi;
        }
        let mut step = 1usize;
        while step < hi && starts[hi - step] > original_loc {
            hi -= step;
            step <<= 1;
        }
        let lo = hi.saturating_sub(step);
        lo + starts[lo..hi]
            .partition_point(|&start| start <= original_loc)
            .saturating_sub(1)
    }

    #[cold]
    fn non_ascii_column(&self, original_line: usize, byte_column: i32) -> i32 {
        if let Some(info) = self.non_ascii.get(&(original_line as u32))
            && byte_column >= info.byte_offset_to_first_non_ascii
        {
            return info.columns[(byte_column - info.byte_offset_to_first_non_ascii) as usize];
        }
        byte_column
    }
}

#[inline(always)]
fn mask4_to_bitmask(m0: mask8x16, m1: mask8x16, m2: mask8x16, m3: mask8x16) -> u64 {
    let lanes = [
        m0.to_simd().to_array(),
        m1.to_simd().to_array(),
        m2.to_simd().to_array(),
        m3.to_simd().to_array(),
    ];
    // SAFETY: Each `mask8x16` contains only 0 or -1 lanes, and `lanes.as_flattened()` has length 64.
    unsafe { mask8x64::from_simd_unchecked(Simd::from_slice(lanes.as_flattened())) }.to_bitmask()
}

pub(crate) fn generate_line_offset_tables(contents: &[u8]) -> LineOffsetTables {
    let mut line_starts = Vec::with_capacity((contents.len() >> 5).max(16));
    line_starts.push(0);
    let mut non_ascii = FxHashMap::default();

    let len = contents.len();
    let mut index = 0usize;
    let lf = u8x16::splat(b'\n');
    let cr = u8x16::splat(b'\r');
    let ascii_max = u8x16::splat(0x7f);

    while let Some(block) = contents[index..].first_chunk::<64>() {
        let (chunks, _) = block.as_chunks::<16>();
        let v0 = u8x16::from_array(chunks[0]);
        let v1 = u8x16::from_array(chunks[1]);
        let v2 = u8x16::from_array(chunks[2]);
        let v3 = u8x16::from_array(chunks[3]);

        if ((v0 | v1) | (v2 | v3)).simd_gt(ascii_max).any() {
            index = scan_unicode_region(
                contents,
                index,
                index + 64,
                &mut line_starts,
                &mut non_ascii,
            );
            continue;
        }

        let lf0 = v0.simd_eq(lf);
        let lf1 = v1.simd_eq(lf);
        let lf2 = v2.simd_eq(lf);
        let lf3 = v3.simd_eq(lf);

        let cr0 = v0.simd_eq(cr);
        let cr1 = v1.simd_eq(cr);
        let cr2 = v2.simd_eq(cr);
        let cr3 = v3.simd_eq(cr);

        if ((cr0 | cr1) | (cr2 | cr3)).any() {
            let mut mask = mask4_to_bitmask(lf0 | cr0, lf1 | cr1, lf2 | cr2, lf3 | cr3);
            line_starts.reserve(64);
            let mut out_len = line_starts.len();
            let ptr = line_starts.as_mut_ptr();
            while mask != 0 {
                let tz = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let nl = index + tz;
                if contents[nl] != b'\r' || contents.get(nl + 1) != Some(&b'\n') {
                    // SAFETY: `reserve(64)` guarantees space for up to 64 entries.
                    unsafe {
                        ptr.add(out_len).write((nl + 1) as i32);
                    }
                    out_len += 1;
                }
            }
            // SAFETY: All elements up to `out_len` are initialized.
            unsafe {
                line_starts.set_len(out_len);
            }
        } else {
            let mut mask = mask4_to_bitmask(lf0, lf1, lf2, lf3);
            if mask != 0 {
                line_starts.reserve(64);
                let mut out_len = line_starts.len();
                let ptr = line_starts.as_mut_ptr();
                while mask != 0 {
                    let tz = mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    // SAFETY: `reserve(64)` guarantees space for up to 64 entries.
                    unsafe {
                        ptr.add(out_len).write((index + tz + 1) as i32);
                    }
                    out_len += 1;
                }
                // SAFETY: All elements up to `out_len` are initialized.
                unsafe {
                    line_starts.set_len(out_len);
                }
            }
        }

        index += 64;
    }

    if index < len {
        scan_unicode_region(contents, index, len, &mut line_starts, &mut non_ascii);
    }

    line_starts.push(i32::MAX);
    LineOffsetTables {
        line_starts,
        non_ascii,
    }
}

#[cold]
fn scan_unicode_region(
    contents: &[u8],
    mut index: usize,
    end: usize,
    line_starts: &mut Vec<i32>,
    non_ascii: &mut FxHashMap<u32, NonAsciiLine>,
) -> usize {
    while index < end {
        let b = contents[index];
        if b == b'\n' {
            index += 1;
            line_starts.push(index as i32);
        } else if b == b'\r' {
            index += 1;
            if contents.get(index) == Some(&b'\n') {
                index += 1;
            }
            line_starts.push(index as i32);
        } else if b >= 0x80 {
            let line_byte_offset = *line_starts.last().unwrap() as usize;
            match scan_non_ascii_line(contents, line_byte_offset, index, line_starts, non_ascii) {
                Some(next_start) => index = next_start,
                None => return contents.len(),
            }
        } else {
            index += 1;
        }
    }
    index
}

#[cold]
fn scan_non_ascii_line(
    contents: &[u8],
    line_byte_offset: usize,
    mut index: usize,
    line_starts: &mut Vec<i32>,
    non_ascii: &mut FxHashMap<u32, NonAsciiLine>,
) -> Option<usize> {
    let mut column_byte_offset = index - line_byte_offset;
    let byte_offset_to_first_non_ascii = column_byte_offset as i32;
    let mut column = byte_offset_to_first_non_ascii;
    let mut columns = Vec::new();
    let len = contents.len();

    while index < len {
        let (code_point, width) = next_code_point(contents, index);
        let line_bytes_so_far = index - line_byte_offset;
        while column_byte_offset <= line_bytes_so_far {
            columns.push(column);
            column_byte_offset += 1;
        }

        match code_point {
            0x0d | 0x0a | 0x2028 | 0x2029 => {
                if code_point == 0x0d && contents.get(index + 1) == Some(&b'\n') {
                    column += 1;
                    index += width;
                    continue;
                }
                columns.extend(std::iter::repeat_n(column, width - 1));
                let line_idx = (line_starts.len() - 1) as u32;
                line_starts.push((index + width) as i32);
                non_ascii.insert(
                    line_idx,
                    NonAsciiLine {
                        byte_offset_to_first_non_ascii,
                        columns,
                    },
                );
                return Some(index + width);
            }
            _ if code_point <= 0xffff => column += 1,
            _ => column += 2,
        }
        index += width;
    }

    let line_bytes_so_far = len - line_byte_offset;
    while column_byte_offset <= line_bytes_so_far {
        columns.push(column);
        column_byte_offset += 1;
    }
    let line_idx = (line_starts.len() - 1) as u32;
    non_ascii.insert(
        line_idx,
        NonAsciiLine {
            byte_offset_to_first_non_ascii,
            columns,
        },
    );
    None
}

#[derive(Clone, Copy)]
struct NameKey<'a>(&'a [u8]);

impl Hash for NameKey<'_> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        let bytes = self.0;
        let len = bytes.len();
        if len <= 16 {
            if len >= 9 {
                let a0 = u64::from_ne_bytes(bytes[..8].try_into().unwrap());
                let a1 = u64::from_ne_bytes(bytes[len - 8..].try_into().unwrap());
                let mixed = ((a0 ^ 0x243f_6a88_85a3_08d3) as u128)
                    .wrapping_mul((a1 ^ 0x1319_8a2e_0370_7344) as u128);
                state.write_u64((mixed as u64) ^ ((mixed >> 64) as u64) ^ (len as u64));
            } else if len >= 4 {
                let a0 = u32::from_ne_bytes(bytes[..4].try_into().unwrap()) as u64;
                let a1 = u32::from_ne_bytes(bytes[len - 4..].try_into().unwrap()) as u64;
                state.write_u64(a0 | ((len as u64) << 32));
                state.write_u64(a1);
            } else if len > 0 {
                let v = (bytes[0] as u64)
                    | ((bytes[len >> 1] as u64) << 8)
                    | ((bytes[len - 1] as u64) << 16)
                    | ((len as u64) << 24);
                state.write_u64(v);
            } else {
                state.write_u64(0);
            }
        } else {
            state.write(bytes);
        }
    }
}

impl PartialEq for NameKey<'_> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        let a = self.0;
        let b = other.0;
        let len = a.len();
        if len != b.len() {
            return false;
        }
        if a.as_ptr() == b.as_ptr() {
            return true;
        }
        if len <= 16 {
            if len >= 8 {
                let a0 = u64::from_ne_bytes(a[..8].try_into().unwrap());
                let b0 = u64::from_ne_bytes(b[..8].try_into().unwrap());
                let a1 = u64::from_ne_bytes(a[len - 8..].try_into().unwrap());
                let b1 = u64::from_ne_bytes(b[len - 8..].try_into().unwrap());
                return a0 == b0 && a1 == b1;
            }
            if len >= 4 {
                let a0 = u32::from_ne_bytes(a[..4].try_into().unwrap());
                let b0 = u32::from_ne_bytes(b[..4].try_into().unwrap());
                let a1 = u32::from_ne_bytes(a[len - 4..].try_into().unwrap());
                let b1 = u32::from_ne_bytes(b[len - 4..].try_into().unwrap());
                return a0 == b0 && a1 == b1;
            }
            if len >= 2 {
                return a[0] == b[0] && a[len - 1] == b[len - 1] && (len == 2 || a[1] == b[1]);
            }
            return len == 0 || a[0] == b[0];
        }
        a == b
    }
}

impl Eq for NameKey<'_> {}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NameKind {
    Identifier,
    Property,
    Private,
    Jsx,
    QuotedProperty,
}

fn unquote_property(raw: &str) -> Option<&str> {
    // Keep the mapping on the opening quote, but store just the property name.
    // Recover only a single, non-empty, unescaped string from the original span.
    let quote = match raw.as_bytes().first()? {
        b'\'' => '\'',
        b'"' => '"',
        _ => return None,
    };
    let key = raw.strip_prefix(quote)?.strip_suffix(quote)?;
    (!key.is_empty() && !key.contains([quote, '\\', '\r', '\n'])).then_some(key)
}

impl NameKind {
    fn source_name(self, raw: &str) -> Option<(&str, Self)> {
        match self {
            Self::Property => {
                if matches!(raw.as_bytes().first(), Some(b'\'' | b'"')) {
                    unquote_property(raw).map(|key| (key, Self::QuotedProperty))
                } else {
                    Some((raw, Self::Identifier))
                }
            }
            Self::QuotedProperty => unquote_property(raw).map(|key| (key, Self::QuotedProperty)),
            _ => Some((raw, self)),
        }
    }

    fn accepts(self, original: &str) -> bool {
        match self {
            Self::Identifier | Self::Property => is_source_identifier(original),
            Self::Private => original.strip_prefix('#').is_some_and(is_source_identifier),
            Self::Jsx => is_jsx_identifier(original),
            Self::QuotedProperty => !original.is_empty(),
        }
    }
}

pub(crate) struct ChunkBuilder<'a> {
    source: &'a str,
    source_map: Vec<u8>,
    quoted_names: Vec<&'a str>,
    names_map: FxHashMap<NameKey<'a>, (u32, NameKind)>,
    line_offset_tables: LineOffsetTables,
    prev_state: SourceMapState,
    prev_line_start: i32,
    prev_line_end: i32,
    prev_line_non_ascii_start: i32,
    last_generated_update: usize,
    generated_column: i32,
    prev_original_loc: u32,
    first_name_offset: Option<u32>,
    has_prev_state: bool,
    has_mapping_on_line: bool,
    is_raw: bool,
    raw_mappings: Vec<SourceMapMapping>,
    raw_line_starts: Vec<u32>,
}

pub(crate) fn make_chunk_builder<'a>(
    source: &'a str,
    line_offset_tables: LineOffsetTables,
    source_len: usize,
) -> ChunkBuilder<'a> {
    ChunkBuilder {
        source,
        source_map: Vec::with_capacity(source_len - (source_len >> 2)),
        raw_mappings: Vec::new(),
        raw_line_starts: Vec::new(),
        quoted_names: Vec::new(),
        names_map: FxHashMap::default(),
        line_offset_tables,
        prev_state: SourceMapState::default(),
        prev_line_start: 0,
        prev_line_end: 0,
        prev_line_non_ascii_start: i32::MAX,
        last_generated_update: 0,
        generated_column: 0,
        prev_original_loc: u32::MAX,
        first_name_offset: None,
        has_prev_state: false,
        has_mapping_on_line: false,
        is_raw: false,
    }
}

pub(crate) fn make_raw_chunk_builder<'a>(
    source: &'a str,
    line_offset_tables: LineOffsetTables,
    source_len: usize,
) -> ChunkBuilder<'a> {
    ChunkBuilder {
        source,
        source_map: Vec::new(),
        raw_mappings: Vec::with_capacity(source_len >> 2),
        raw_line_starts: Vec::new(),
        quoted_names: Vec::new(),
        names_map: FxHashMap::default(),
        line_offset_tables,
        prev_state: SourceMapState::default(),
        prev_line_start: 0,
        prev_line_end: 0,
        prev_line_non_ascii_start: i32::MAX,
        last_generated_update: 0,
        generated_column: 0,
        prev_original_loc: u32::MAX,
        first_name_offset: None,
        has_prev_state: false,
        has_mapping_on_line: false,
        is_raw: true,
    }
}

impl<'a> ChunkBuilder<'a> {
    #[inline]
    pub(crate) fn add_source_mapping(
        &mut self,
        span: Span,
        output: &[u8],
        needs_column_scan: &mut bool,
    ) {
        self.add_source_mapping_at(span, span.start, output, needs_column_scan);
    }

    pub(crate) fn add_source_mapping_at(
        &mut self,
        span: Span,
        original_loc: u32,
        output: &[u8],
        needs_column_scan: &mut bool,
    ) {
        if !self.skip_mapping(span, original_loc, output, needs_column_scan) {
            if self.is_raw {
                self.emit_mapping_raw::<false>(original_loc, 0, output, needs_column_scan);
            } else {
                self.emit_mapping::<false>(original_loc, 0, output, needs_column_scan);
            }
        }
    }

    // A borrowed name from the exact source range needs no comparison.
    // Reuse the line table's ASCII check before scanning the name itself.
    #[inline]
    pub(crate) fn is_original_ascii(&self, span: Span, name: &str) -> bool {
        self.source
            .as_bytes()
            .get(span.start as usize..span.end as usize)
            .is_some_and(|raw| std::ptr::eq(raw, name.as_bytes()))
            && (self.line_offset_tables.non_ascii.is_empty()
                || (self.prev_line_non_ascii_start == i32::MAX
                    && span.start >= self.prev_line_start as u32
                    && span.end <= self.prev_line_end as u32)
                || name.is_ascii())
    }

    // An untouched unescaped string literal borrows its inner slice directly from `source`.
    #[inline]
    pub(crate) fn is_original_quoted(&self, span: Span, value: &[u8]) -> bool {
        let start = span.start as usize;
        let end = span.end as usize;
        end >= start + 2
            && self
                .source
                .as_bytes()
                .get(start + 1..end - 1)
                .is_some_and(|raw| std::ptr::eq(raw, value))
    }

    pub(crate) fn add_source_mapping_for_name(
        &mut self,
        span: Span,
        printed: &[u8],
        kind: NameKind,
        output: &[u8],
        needs_column_scan: &mut bool,
    ) {
        if self.skip_mapping(span, span.start, output, needs_column_scan) {
            return;
        }
        if (kind == NameKind::QuotedProperty || !printed.is_empty())
            && let Some(raw) = self.source.get(span.start as usize..span.end as usize)
            && let Some((original, cache_kind)) = kind.source_name(raw)
            && original.as_bytes() != printed
            && let Some(index) = self.intern_name(original, cache_kind)
        {
            if self.is_raw {
                self.emit_mapping_raw::<true>(span.start, index, output, needs_column_scan);
            } else {
                self.emit_mapping::<true>(span.start, index, output, needs_column_scan);
            }
        } else if self.is_raw {
            self.emit_mapping_raw::<false>(span.start, 0, output, needs_column_scan);
        } else {
            self.emit_mapping::<false>(span.start, 0, output, needs_column_scan);
        }
    }

    fn intern_name(&mut self, name: &'a str, kind: NameKind) -> Option<u32> {
        match self.names_map.entry(NameKey(name.as_bytes())) {
            Entry::Occupied(entry) => {
                // A JSX name like "a-b" isn't a valid JS identifier. Only reuse the
                // validation result for the same syntax.
                let &(index, validated_kind) = entry.get();
                (kind == validated_kind || kind.accepts(name)).then_some(index)
            }
            Entry::Vacant(entry) => {
                if !kind.accepts(name) {
                    return None;
                }
                let index = self.quoted_names.len() as u32;
                self.quoted_names.push(name);
                entry.insert((index, kind));
                Some(index)
            }
        }
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn add_unmapped_source_mapping(
        &mut self,
        output: &[u8],
        needs_column_scan: &mut bool,
    ) {
        if self.prev_original_loc == u32::MAX {
            return;
        }
        self.update_generated_line_and_column(output, needs_column_scan);
        if self.is_raw {
            self.raw_mappings
                .push(SourceMapMapping::unmapped(self.generated_column as u32));
        } else {
            let delta = self.generated_column - self.prev_state.generated_column;
            if self.source_map.capacity() - self.source_map.len() < 36 {
                reserve_mapping_capacity(&mut self.source_map);
            }
            let len = self.source_map.len();
            // SAFETY: The capacity check leaves space for the comma and the VLQ.
            unsafe {
                let base = self.source_map.as_mut_ptr().add(len);
                base.write(b',');
                let ptr = base.add(usize::from(self.has_mapping_on_line));
                let end = encode_vlq_ptr::<false>(ptr, delta);
                self.source_map
                    .set_len(len + end.offset_from(base) as usize);
            }
            self.prev_state.generated_column = self.generated_column;
            self.prev_state.has_original_name = false;
        }
        self.has_mapping_on_line = true;
        self.prev_original_loc = u32::MAX;
    }

    #[inline]
    fn skip_mapping(
        &mut self,
        span: Span,
        original_loc: u32,
        output: &[u8],
        needs_column_scan: &mut bool,
    ) -> bool {
        if span.is_dummy() {
            self.add_unmapped_source_mapping(output, needs_column_scan);
            return true;
        }
        self.prev_original_loc == original_loc
            && self.has_prev_state
            && self.last_generated_update == output.len()
    }

    #[inline(never)]
    fn emit_mapping_raw<const HAS_NAME: bool>(
        &mut self,
        original_loc: u32,
        name_index: u32,
        output: &[u8],
        needs_column_scan: &mut bool,
    ) {
        self.update_generated_line_and_column(output, needs_column_scan);
        self.prev_original_loc = original_loc;

        let original_loc_i32 = original_loc as i32;
        let original_line =
            if original_loc_i32 >= self.prev_line_start && original_loc_i32 < self.prev_line_end {
                self.prev_state.original_line as usize
            } else {
                let (line, start, end) = self.line_offset_tables.find_line(
                    original_loc_i32,
                    self.prev_state.original_line as usize,
                    self.has_prev_state,
                );
                self.prev_line_start = start;
                self.prev_line_end = end;
                self.prev_line_non_ascii_start = if self.line_offset_tables.non_ascii.is_empty() {
                    i32::MAX
                } else {
                    self.line_offset_tables
                        .non_ascii
                        .get(&(line as u32))
                        .map_or(i32::MAX, |info| info.byte_offset_to_first_non_ascii)
                };
                line
            };

        let mut original_column = original_loc_i32 - self.prev_line_start;
        if original_column >= self.prev_line_non_ascii_start {
            original_column = self
                .line_offset_tables
                .non_ascii_column(original_line, original_column);
        }

        self.prev_state.original_line = original_line as i32;
        self.prev_state.original_column = original_column;
        self.has_prev_state = true;
        self.has_mapping_on_line = true;

        self.raw_mappings.push(SourceMapMapping {
            generated_column: self.generated_column as u32,
            original_line: original_line as u32,
            original_column: original_column as u32,
            name_index: if HAS_NAME { name_index } else { u32::MAX },
        });
    }

    pub(crate) fn generate_raw_source_map(
        mut self,
        source_path: String,
        output: &[u8],
        needs_column_scan: &mut bool,
    ) -> RawSourceMap<&'a str> {
        self.finish_generated_lines(output, needs_column_scan);
        RawSourceMap {
            sources: vec![source_path],
            names: self.quoted_names,
            mappings: self.raw_mappings,
            line_starts: self.raw_line_starts,
        }
    }

    fn emit_mapping<const HAS_NAME: bool>(
        &mut self,
        original_loc: u32,
        name_index: u32,
        output: &[u8],
        needs_column_scan: &mut bool,
    ) {
        self.update_generated_line_and_column(output, needs_column_scan);
        self.prev_original_loc = original_loc;

        // At most 1 comma + 1 byte ('A' for source_delta=0) + 4 VLQ-encoded i32 values
        // (up to 7 bytes each) = 30 bytes; keep 36 bytes of spare capacity so every
        // `encode_vlq_ptr` call has at least 7 writable bytes available.
        if self.source_map.capacity() - self.source_map.len() < 36 {
            reserve_mapping_capacity(&mut self.source_map);
        }

        let original_loc_i32 = original_loc as i32;
        let (original_line, original_line_delta) =
            if original_loc_i32 >= self.prev_line_start && original_loc_i32 < self.prev_line_end {
                (self.prev_state.original_line as usize, 0)
            } else {
                let (line, start, end) = self.line_offset_tables.find_line(
                    original_loc_i32,
                    self.prev_state.original_line as usize,
                    self.has_prev_state,
                );
                self.prev_line_start = start;
                self.prev_line_end = end;
                self.prev_line_non_ascii_start = if self.line_offset_tables.non_ascii.is_empty() {
                    i32::MAX
                } else {
                    self.line_offset_tables
                        .non_ascii
                        .get(&(line as u32))
                        .map_or(i32::MAX, |info| info.byte_offset_to_first_non_ascii)
                };
                (line, line as i32 - self.prev_state.original_line)
            };

        let mut original_column = original_loc_i32 - self.prev_line_start;
        if original_column >= self.prev_line_non_ascii_start {
            original_column = self
                .line_offset_tables
                .non_ascii_column(original_line, original_column);
        }

        let gen_col = self.generated_column;
        let gen_col_delta = gen_col - self.prev_state.generated_column;
        let orig_col_delta = original_column - self.prev_state.original_column;

        self.prev_state.generated_column = gen_col;
        self.prev_state.original_line = original_line as i32;
        self.prev_state.original_column = original_column;
        self.prev_state.has_original_name = HAS_NAME;
        self.has_prev_state = true;

        let orig_name_delta = if HAS_NAME {
            let name_index = name_index as i32;
            let delta = name_index - self.prev_state.original_name;
            self.prev_state.original_name = name_index;
            delta
        } else {
            0
        };

        debug_assert_eq!(self.prev_state.source_index, 0);
        debug_assert_eq!(
            self.has_mapping_on_line,
            matches!(self.source_map.last(), Some(&b) if b != b';')
        );

        let orig_len = self.source_map.len();
        // SAFETY: The capacity check above guarantees at least 36 writable bytes at `orig_len`.
        let base = unsafe { self.source_map.as_mut_ptr().add(orig_len) };
        let mut ptr = base;

        unsafe {
            ptr.write(b',');
            ptr = ptr.add(usize::from(self.has_mapping_on_line));
            self.has_mapping_on_line = true;

            ptr = encode_vlq_ptr::<false>(ptr, gen_col_delta);

            // `source_index` is always 0 within a single-source chunk, so `source_delta == 0`.
            if original_line_delta == 0 {
                ptr.cast::<[u8; 2]>().write(*b"AA");
                ptr = ptr.add(2);
            } else {
                ptr.write(b'A');
                ptr = ptr.add(1);
                ptr = encode_vlq_ptr::<false>(ptr, original_line_delta);
            }

            ptr = encode_vlq_ptr::<false>(ptr, orig_col_delta);

            if HAS_NAME {
                if self.first_name_offset.is_none() {
                    self.first_name_offset =
                        Some((orig_len + ptr.offset_from(base) as usize) as u32);
                }
                ptr = encode_vlq_ptr::<true>(ptr, orig_name_delta);
            }

            self.source_map
                .set_len(orig_len + ptr.offset_from(base) as usize);
        }
    }

    pub(crate) fn generate_chunk(
        mut self,
        output: &[u8],
        needs_column_scan: &mut bool,
    ) -> Chunk<'a> {
        self.finish_generated_lines(output, needs_column_scan);
        let should_ignore = !self.has_prev_state;
        Chunk {
            buffer: MappingsBuffer {
                data: self.source_map,
                first_name_offset: self.first_name_offset,
            },
            quoted_names: self.quoted_names,
            end_state: self.prev_state,
            final_generated_column: self.generated_column,
            should_ignore,
        }
    }

    #[inline]
    fn update_generated_line_and_column(&mut self, output: &[u8], needs_column_scan: &mut bool) {
        let len = output.len();
        let index = self.last_generated_update;
        if !*needs_column_scan {
            #[cfg(debug_assertions)]
            {
                debug_assert!(
                    len >= index,
                    "generated output shrank below last_generated_update ({len} < {index})"
                );
                debug_assert!(
                    output[index..len]
                        .iter()
                        .all(|&b| b < 0x80 && b != b'\n' && b != b'\r'),
                    "needs_column_scan was false but output contained newline or non-ASCII: {:?}",
                    String::from_utf8_lossy(&output[index..len]),
                );
            }
            self.generated_column += (len - index) as i32;
            self.last_generated_update = len;
            return;
        }
        *needs_column_scan = false;
        self.update_generated_line_and_column_slow(output);
    }

    fn finish_generated_lines(&mut self, output: &[u8], needs_column_scan: &mut bool) {
        self.update_generated_line_and_column(output, needs_column_scan);
        // Compact output can end without a line terminator.
        if self.generated_column > 0 {
            self.cover_generated_line();
        }
    }

    #[inline]
    fn cover_generated_line(&mut self) {
        // Never extend a mapping into explicitly unmapped output or before
        // the first source position. A line with its own segment needs no fallback.
        if !self.has_mapping_on_line && self.prev_original_loc != u32::MAX {
            self.emit_line_coverage();
        }
    }

    #[cold]
    #[inline(never)]
    fn emit_line_coverage(&mut self) {
        if self.is_raw {
            self.raw_mappings.push(SourceMapMapping::mapped(
                0,
                self.prev_state.original_line as u32,
                self.prev_state.original_column as u32,
                None,
            ));
        } else {
            // Four zero VLQ deltas: column zero, same source, line and column.
            // Omit the name without changing the base for the next name delta.
            self.source_map.extend_from_slice(b"AAAA");
            self.prev_state.has_original_name = false;
        }
        self.has_mapping_on_line = true;
    }

    #[inline(always)]
    fn advance_generated_line(&mut self) {
        self.cover_generated_line();
        if self.is_raw {
            self.raw_line_starts.push(self.raw_mappings.len() as u32);
        } else {
            self.source_map.push(b';');
        }
        self.prev_state.generated_line += 1;
        self.prev_state.generated_column = 0;
        self.has_mapping_on_line = false;
    }

    #[cold]
    #[inline(never)]
    fn update_generated_line_and_column_slow(&mut self, output: &[u8]) {
        let len = output.len();
        let mut index = self.last_generated_update;
        if index == len {
            return;
        }
        let mut generated_column = self.generated_column;

        while index < len {
            let mut found = false;
            while let Some(chunk) = output[index..].first_chunk::<8>() {
                let word = u64::from_le_bytes(*chunk);
                let special =
                    (word | word.wrapping_sub(0x2020_2020_2020_2020)) & 0x8080_8080_8080_8080;
                if special == 0 {
                    index += 8;
                    generated_column += 8;
                } else {
                    let run = (special.trailing_zeros() >> 3) as usize;
                    index += run;
                    generated_column += run as i32;
                    found = true;
                    break;
                }
            }
            if !found {
                let start = index;
                while index < len {
                    let byte = output[index];
                    if byte.wrapping_sub(0x20) >= 0x60 {
                        found = true;
                        break;
                    }
                    index += 1;
                }
                generated_column += (index - start) as i32;
                if !found {
                    break;
                }
            }

            let b = output[index];
            if b == b'\n' {
                self.advance_generated_line();
                generated_column = 0;
                index += 1;
            } else if b < 0x80 {
                if b == b'\r' {
                    if output.get(index + 1) == Some(&b'\n') {
                        index += 1;
                        continue;
                    }
                    self.advance_generated_line();
                    generated_column = 0;
                } else {
                    generated_column += 1;
                }
                index += 1;
            } else {
                let (code_point, width) = next_code_point(output, index);
                match code_point {
                    0x2028 | 0x2029 => {
                        self.advance_generated_line();
                        generated_column = 0;
                    }
                    _ if code_point <= 0xffff => generated_column += 1,
                    _ => generated_column += 2,
                }
                index += width;
            }
        }

        self.generated_column = generated_column;
        self.last_generated_update = len;
    }
}

#[cold]
#[inline(never)]
fn reserve_mapping_capacity(buf: &mut Vec<u8>) {
    buf.reserve(36);
}

fn is_jsx_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(is_identifier_start)
        && chars.all(|ch| ch == '-' || is_identifier_continue(ch))
}

fn is_source_identifier(text: &str) -> bool {
    let Some((&first, rest)) = text.as_bytes().split_first() else {
        return false;
    };
    if is_ident_start_ascii(first) && rest.iter().all(|&b| is_ident_continue_ascii(b)) {
        return true;
    }
    let mut chars = text.chars();
    if !identifier_char(&mut chars).is_some_and(is_identifier_start) {
        return false;
    }
    while !chars.as_str().is_empty() {
        if !identifier_char(&mut chars).is_some_and(is_identifier_continue) {
            return false;
        }
    }
    true
}

// Validate escaped identifiers without allocating a decoded copy. The name
// recorded in the map keeps its original source spelling.
fn identifier_char(chars: &mut str::Chars<'_>) -> Option<char> {
    let ch = chars.next()?;
    if ch != '\\' {
        return Some(ch);
    }
    if chars.next()? != 'u' {
        return None;
    }
    let mut value = 0;
    if chars.as_str().starts_with('{') {
        chars.next();
        value = chars.next()?.to_digit(16)?;
        loop {
            let ch = chars.next()?;
            if ch == '}' {
                break;
            }
            value = (value << 4) | ch.to_digit(16)?;
            if value > 0x10_ffff {
                return None;
            }
        }
    } else {
        for _ in 0..4 {
            value = (value << 4) | chars.next()?.to_digit(16)?;
        }
    }
    char::from_u32(value)
}

/// # Safety
/// `ptr` must have at least 7 writable bytes available.
#[inline(always)]
unsafe fn encode_vlq_ptr<const FAST_3BYTE: bool>(ptr: *mut u8, value: i32) -> *mut u8 {
    let vlq = (u64::from(value.unsigned_abs()) << 1) | u64::from((value as u32) >> 31);

    unsafe {
        if vlq < 1024 {
            ptr.cast::<[u8; 2]>()
                .write(*VLQ_2BYTE.get_unchecked(vlq as usize));
            return ptr.add(1 + usize::from(vlq >= 32));
        }
        if FAST_3BYTE && vlq < 32768 {
            ptr.write(*BASE64.get_unchecked((vlq & 31) as usize | 32));
            ptr.add(1)
                .write(*BASE64.get_unchecked(((vlq >> 5) & 31) as usize | 32));
            ptr.add(2)
                .write(*BASE64.get_unchecked((vlq >> 10) as usize));
            return ptr.add(3);
        }

        encode_vlq_ptr_slow(ptr, vlq)
    }
}

/// # Safety
/// `ptr` must have at least 7 writable bytes available.
#[cold]
#[inline(never)]
unsafe fn encode_vlq_ptr_slow(mut ptr: *mut u8, mut vlq: u64) -> *mut u8 {
    unsafe {
        loop {
            let mut digit = (vlq & 31) as usize;
            vlq >>= 5;
            if vlq != 0 {
                digit |= 32;
            }
            ptr.write(*BASE64.get_unchecked(digit));
            ptr = ptr.add(1);
            if vlq == 0 {
                return ptr;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::hash::BuildHasher;

    use rustc_hash::FxBuildHasher;

    use super::*;

    fn reference_line_starts(contents: &[u8]) -> Vec<i32> {
        let mut starts = vec![0i32];
        let mut i = 0;
        while i < contents.len() {
            let (cp, width) = next_code_point(contents, i);
            match cp {
                0x0d => {
                    i += width;
                    if contents.get(i) == Some(&b'\n') {
                        i += 1;
                    }
                    starts.push(i as i32);
                }
                0x0a | 0x2028 | 0x2029 => {
                    i += width;
                    starts.push(i as i32);
                }
                _ => i += width,
            }
        }
        starts.push(i32::MAX);
        starts
    }

    fn reference_vlq(value: i32) -> Vec<u8> {
        let mut vlq = if value < 0 {
            ((-(value as i64)) << 1 | 1) as u64
        } else {
            (value as u64) << 1
        };
        let mut out = Vec::new();
        loop {
            let mut digit = (vlq & 31) as usize;
            vlq >>= 5;
            if vlq != 0 {
                digit |= 32;
            }
            out.push(BASE64[digit]);
            if vlq == 0 {
                return out;
            }
        }
    }

    fn encode_vlq<const FAST_3BYTE: bool>(value: i32) -> Vec<u8> {
        let mut buf = [0u8; 7];
        // SAFETY: `buf` has 7 writable bytes.
        let len = unsafe {
            let start = buf.as_mut_ptr();
            let end = encode_vlq_ptr::<FAST_3BYTE>(start, value);
            end.offset_from(start) as usize
        };
        buf[..len].to_vec()
    }

    #[test]
    fn line_offset_tables_boundaries() {
        let line_starts = |src: &str| generate_line_offset_tables(src.as_bytes()).line_starts;

        assert_eq!(line_starts(""), reference_line_starts(b""));

        assert_eq!(line_starts("\n"), reference_line_starts(b"\n"));

        assert_eq!(line_starts("\r"), reference_line_starts(b"\r"));

        assert_eq!(line_starts("\r\n"), reference_line_starts(b"\r\n"));

        assert_eq!(
            line_starts("a\r\nb\rc\nd\n"),
            reference_line_starts(b"a\r\nb\rc\nd\n")
        );

        assert_eq!(
            line_starts("é\né"),
            reference_line_starts("é\né".as_bytes())
        );

        assert_eq!(
            line_starts("é\r\na"),
            reference_line_starts("é\r\na".as_bytes())
        );

        assert_eq!(
            line_starts("abc\u{2028}def\u{2029}ghi"),
            reference_line_starts("abc\u{2028}def\u{2029}ghi".as_bytes())
        );

        let crlf_at_63 = format!("{}\r\n{}é\r\nend", "a".repeat(63), "b".repeat(10));
        assert_eq!(
            line_starts(&crlf_at_63),
            reference_line_starts(crlf_at_63.as_bytes())
        );

        let unicode_at_63 = format!("{}é{}\n{}", "a".repeat(63), "c".repeat(70), "d".repeat(64));
        assert_eq!(
            line_starts(&unicode_at_63),
            reference_line_starts(unicode_at_63.as_bytes())
        );

        let sep_lines = format!(
            "{}\u{2028}mid\u{2029}🍕{}\r\r\nlast",
            "x".repeat(62),
            "y".repeat(65)
        );
        assert_eq!(
            line_starts(&sep_lines),
            reference_line_starts(sep_lines.as_bytes())
        );

        let trailing_cr_64 = format!("{}\r", "z".repeat(63));
        assert_eq!(
            line_starts(&trailing_cr_64),
            reference_line_starts(trailing_cr_64.as_bytes())
        );

        let tables = generate_line_offset_tables("a🍕b\nc".as_bytes());
        assert_eq!(tables.non_ascii_column(0, 0), 0);
        assert_eq!(tables.non_ascii_column(0, 1), 1);
        assert_eq!(tables.non_ascii_column(0, 5), 3);
    }

    #[test]
    fn find_line_galloping() {
        let mut src = String::new();
        for i in 0..200 {
            src.push_str(&format!("line {i:03}\n"));
        }
        let tables = generate_line_offset_tables(src.as_bytes());
        let starts = &tables.line_starts;
        let num_lines = starts.len() - 1;
        let expected = |loc: i32| {
            let line = starts[..num_lines]
                .partition_point(|&s| s <= loc)
                .saturating_sub(1);
            (line, starts[line], starts[line + 1])
        };

        let states = [
            (0usize, false),
            (0, true),
            (1, true),
            (2, true),
            (10, true),
            (64, true),
            (198, true),
            (num_lines - 1, true),
        ];
        for (prev, has_prev) in states {
            assert_eq!(tables.find_line(-1, prev, has_prev), expected(-1));

            assert_eq!(tables.find_line(0, prev, has_prev), expected(0));

            assert_eq!(tables.find_line(5, prev, has_prev), expected(5));

            assert_eq!(
                tables.find_line(starts[1], prev, has_prev),
                expected(starts[1])
            );

            assert_eq!(
                tables.find_line(starts[2], prev, has_prev),
                expected(starts[2])
            );

            assert_eq!(
                tables.find_line(starts[3], prev, has_prev),
                expected(starts[3])
            );

            assert_eq!(
                tables.find_line(starts[4], prev, has_prev),
                expected(starts[4])
            );

            assert_eq!(
                tables.find_line(starts[5] + 2, prev, has_prev),
                expected(starts[5] + 2)
            );

            assert_eq!(
                tables.find_line(starts[17], prev, has_prev),
                expected(starts[17])
            );

            assert_eq!(
                tables.find_line(starts[64] + 3, prev, has_prev),
                expected(starts[64] + 3)
            );

            assert_eq!(
                tables.find_line(starts[199], prev, has_prev),
                expected(starts[199])
            );

            assert_eq!(
                tables.find_line(starts[num_lines - 1], prev, has_prev),
                expected(starts[num_lines - 1])
            );

            assert_eq!(
                tables.find_line(i32::MAX, prev, has_prev),
                expected(i32::MAX)
            );
        }

        let single = generate_line_offset_tables(b"hello");
        assert_eq!(single.find_line(-1, 0, false), (0, 0, i32::MAX));
        assert_eq!(single.find_line(3, 0, true), (0, 0, i32::MAX));
        assert_eq!(single.find_line(i32::MAX, 0, true), (0, 0, i32::MAX));
    }

    #[test]
    fn vlq_encoding_edges() {
        for fast_3byte in [false, true] {
            let encode = |v| {
                if fast_3byte {
                    encode_vlq::<true>(v)
                } else {
                    encode_vlq::<false>(v)
                }
            };

            for value in -1024..=1024 {
                assert_eq!(encode(value), reference_vlq(value));
            }

            assert_eq!(encode(0), b"A");

            assert_eq!(encode(1), b"C");

            assert_eq!(encode(-1), b"D");

            assert_eq!(encode(15), b"e");

            assert_eq!(encode(-15), b"f");

            assert_eq!(encode(16), b"gB");

            assert_eq!(encode(-16), b"hB");

            assert_eq!(encode(511), b"+f");

            assert_eq!(encode(-511), b"/f");

            assert_eq!(encode(512), b"ggB");

            assert_eq!(encode(-512), b"hgB");

            assert_eq!(encode(16383), b"+/f");

            assert_eq!(encode(-16383), b"//f");

            assert_eq!(encode(16384), b"gggB");

            assert_eq!(encode(-16384), b"hggB");

            assert_eq!(encode(524_287), reference_vlq(524_287));

            assert_eq!(encode(-524_287), reference_vlq(-524_287));

            assert_eq!(encode(524_288), reference_vlq(524_288));

            assert_eq!(encode(-524_288), reference_vlq(-524_288));

            assert_eq!(encode(1_000_000), reference_vlq(1_000_000));

            assert_eq!(encode(-1_000_000), reference_vlq(-1_000_000));

            assert_eq!(encode(i32::MAX - 1), reference_vlq(i32::MAX - 1));

            assert_eq!(encode(i32::MIN + 1), reference_vlq(i32::MIN + 1));

            assert_eq!(encode(i32::MAX), b"+/////D");

            assert_eq!(encode(i32::MIN), b"hgggggE");
        }
    }

    #[test]
    fn name_key_and_builder_edges() {
        let hasher = FxBuildHasher;
        let samples: Vec<String> = (0..=24).map(|len| "a".repeat(len)).collect();
        for s in &samples {
            let k1 = NameKey(s.as_bytes());
            let owned = s.clone();
            let k2 = NameKey(owned.as_bytes());
            assert!(k1 == k2);
            assert_eq!(hasher.hash_one(k1), hasher.hash_one(k2));
        }

        let src = "line0\nline1\nline2\nline3\n";
        let tables = generate_line_offset_tables(src.as_bytes());
        let mut builder = make_chunk_builder(src, tables, src.len());
        let mut out = Vec::new();
        let mut needs_column_scan = false;
        builder.add_source_mapping_for_name(
            Span::new(12, 17),
            b"",
            NameKind::Identifier,
            &out,
            &mut needs_column_scan,
        );
        out.extend_from_slice(b"foo");
        builder.add_source_mapping_for_name(
            Span::new(18, 23),
            b"foo",
            NameKind::Identifier,
            &out,
            &mut needs_column_scan,
        );
        out.extend_from_slice(b"\n");
        needs_column_scan = true;
        builder.add_source_mapping_for_name(
            Span::new(0, 5),
            b"bar",
            NameKind::Identifier,
            &out,
            &mut needs_column_scan,
        );
        out.extend_from_slice(b"bar");
        builder.add_source_mapping_for_name(
            Span::new(6, 11),
            b"line1",
            NameKind::Identifier,
            &out,
            &mut needs_column_scan,
        );
        out.extend_from_slice(b"line1");
        builder.add_source_mapping_for_name(
            Span::new(18, 23),
            b"baz",
            NameKind::Identifier,
            &out,
            &mut needs_column_scan,
        );
        let map = builder
            .generate_chunk(&out, &mut needs_column_scan)
            .finalize("test.js".to_owned());
        assert_eq!(map.names, vec!["line3", "line0"]);
        assert_eq!(map.mappings, "AAEA,GACAA;AAHAC,GACA,KAEAD");

        assert!(is_source_identifier("foo"));
        assert!(is_source_identifier("_$a1"));
        assert!(is_source_identifier("café"));
        assert!(is_source_identifier(r"f\u006fo"));
        assert!(is_source_identifier(r"\u{66}oo"));
        assert!(!is_source_identifier(""));
        assert!(!is_source_identifier("new Error"));
        assert!(!is_source_identifier("try{}"));
        assert!(!is_source_identifier("\"foo\""));
        assert!(!is_source_identifier(r"f\x6fo"));
        assert!(!is_source_identifier(r"\u{}"));
        assert!(!is_source_identifier(r"\u0020"));
        assert!(!is_source_identifier(r"a\u{110000}"));
        assert!(!is_source_identifier(r"a\uD800"));
        assert!(!is_source_identifier(r"a\u{62"));
        assert!(!is_source_identifier("a-b"));
        assert!(is_jsx_identifier("a-1-β"));
        assert!(!is_jsx_identifier("-a"));
        assert!(!is_jsx_identifier("a b"));

        let src = "a-b";
        let mut builder =
            make_chunk_builder(src, generate_line_offset_tables(src.as_bytes()), src.len());
        assert_eq!(builder.intern_name(src, NameKind::Jsx), Some(0));
        assert_eq!(builder.intern_name(src, NameKind::Identifier), None);
        assert_eq!(builder.intern_name(src, NameKind::Jsx), Some(0));
    }

    #[test]
    fn chunk_builder_tracks_lines_names_and_dedup() {
        let source = "let alpha = 1;\nlet beta = 2;\n";
        let tables = generate_line_offset_tables(source.as_bytes());
        let mut builder = make_chunk_builder(source, tables, source.len());

        let mut output = Vec::new();
        let mut needs_column_scan = false;
        builder.add_source_mapping(Span::new(0, 3), &output, &mut needs_column_scan);
        // Duplicate at same output length is coalesced.
        builder.add_source_mapping(Span::new(0, 3), &output, &mut needs_column_scan);
        output.extend_from_slice(b"let ");
        builder.add_source_mapping_for_name(
            Span::new(4, 9),
            b"alpha",
            NameKind::Identifier,
            &output,
            &mut needs_column_scan,
        );
        output.extend_from_slice(b"alpha = 1;\n");
        needs_column_scan = true;
        builder.add_source_mapping(Span::new(15, 18), &output, &mut needs_column_scan);
        output.extend_from_slice(b"let ");
        builder.add_source_mapping_for_name(
            Span::new(19, 23),
            b"b",
            NameKind::Identifier,
            &output,
            &mut needs_column_scan,
        );
        output.extend_from_slice(b"b = 2;\n");
        needs_column_scan = true;

        let map = builder
            .generate_chunk(&output, &mut needs_column_scan)
            .finalize("test.js".into());
        assert_eq!(map.names, vec!["beta"]);
        assert_eq!(map.mappings, "AAAA,IAAI;AACJ,IAAIA;");
    }

    #[test]
    fn generated_line_coverage() {
        let source = "first\nsecond";
        for newline in ["\n", "\r\n", "\r", "\u{2028}", "\u{2029}"] {
            let tables = generate_line_offset_tables(source.as_bytes());
            let mut builder = make_chunk_builder(source, tables, source.len());
            let mut output = format!("header{newline}");
            builder.add_source_mapping_for_name(
                Span::new(6, 12),
                b"s",
                NameKind::Identifier,
                output.as_bytes(),
                &mut true,
            );
            output.push_str(&format!("s{newline}text{newline}  "));
            builder.add_source_mapping(Span::new(0, 5), output.as_bytes(), &mut true);
            output.push_str(&format!("first{newline}"));
            builder.add_unmapped_source_mapping(output.as_bytes(), &mut true);
            output.push_str(&format!("x{newline}y{newline}"));
            builder.add_source_mapping(Span::new(6, 12), output.as_bytes(), &mut true);
            let chunk = builder.generate_chunk(output.as_bytes(), &mut false);
            let json = chunk.finalize("input.js".into()).to_json_string(None);
            let map = sourcemap::SourceMap::from_slice(json.as_bytes()).unwrap();

            assert!(map.lookup_token(0, 0).is_none());
            let covered = map.lookup_token(2, 0).unwrap();
            assert_eq!(covered.get_dst(), (2, 0));
            assert_eq!(covered.get_src(), (1, 0));
            assert_eq!(covered.get_name(), None);
            assert!(!map.tokens().any(|t| t.get_dst() == (3, 0)));
            assert_eq!(map.lookup_token(3, 2).unwrap().get_src(), (0, 0));
            assert!(!map.tokens().any(|t| t.get_dst_line() == 5));
            assert_eq!(map.lookup_token(6, 0).unwrap().get_src(), (1, 0));
        }
    }

    #[test]
    fn unmapped_source_mappings() {
        let source = "first\nold\nlast";
        let mut builder = make_chunk_builder(
            source,
            generate_line_offset_tables(source.as_bytes()),
            source.len(),
        );
        builder.add_source_mapping_for_name(
            Span::new(0, 5),
            b"f",
            NameKind::Identifier,
            b"",
            &mut false,
        );
        builder.add_unmapped_source_mapping(b"f;\n", &mut true);
        builder.add_unmapped_source_mapping(b"f;\nx;\n", &mut true);
        builder.add_source_mapping_for_name(
            Span::new(10, 14),
            b"last",
            NameKind::Identifier,
            b"f;\nx;\ny;",
            &mut true,
        );
        let chunk = builder.generate_chunk(b"f;\nx;\ny;last;", &mut false);
        let json = chunk.finalize("input.js".into()).to_json_string(None);
        let decoded = sourcemap::SourceMap::from_slice(json.as_bytes()).unwrap();
        assert_eq!(
            decoded.lookup_token(0, 0).unwrap().get_name(),
            Some("first")
        );
        assert!(!decoded.lookup_token(1, 0).unwrap().has_source());
        assert!(!decoded.lookup_token(2, 0).unwrap().has_source());
        let last = decoded.lookup_token(2, 2).unwrap();
        assert_eq!(last.get_src(), (2, 0));
        assert_eq!(last.get_name(), None);

        let source = "original;";
        let mut builder = make_chunk_builder(
            source,
            generate_line_offset_tables(source.as_bytes()),
            source.len(),
        );
        builder.add_unmapped_source_mapping(b"", &mut false);
        let chunk = builder.generate_chunk(b"wrapped;", &mut false);
        assert!(chunk.should_ignore);
        assert!(chunk.buffer.data.is_empty());
    }
}
