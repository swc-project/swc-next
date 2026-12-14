use std::{
    hash::{Hash, Hasher},
    str,
};

use memchr::memchr2;
use rustc_hash::FxHashMap;
use swc_next_simd::prelude::*;

use crate::util::next_code_point;

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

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
    pub(crate) quoted_names: Vec<&'a [u8]>,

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
        let names = names
            .into_iter()
            .map(|name| {
                debug_assert!(str::from_utf8(name).is_ok());
                // SAFETY: `names` originate from `&str` inside this crate.
                unsafe { str::from_utf8_unchecked(name) }
            })
            .collect();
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
        let line = if has_prev_state
            && let Some(&next_end) = starts.get(previous_line + 2)
            && starts[previous_line + 1] <= original_loc
            && original_loc < next_end
        {
            previous_line + 1
        } else {
            starts[..starts.len() - 1]
                .partition_point(|&start| start <= original_loc)
                .saturating_sub(1)
        };
        (line, starts[line], starts[line + 1])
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

pub(crate) fn generate_line_offset_tables(contents: &[u8]) -> LineOffsetTables {
    if contents.is_ascii() {
        return generate_line_offset_tables_ascii(contents);
    }
    generate_line_offset_tables_unicode(contents)
}

fn generate_line_offset_tables_ascii(contents: &[u8]) -> LineOffsetTables {
    let mut line_starts = Vec::with_capacity((contents.len() >> 5).max(16));
    let mut line_start = 0usize;
    let mut index = 0usize;
    while let Some(pos) = memchr2(b'\n', b'\r', &contents[index..]) {
        let nl = index + pos;
        line_starts.push(line_start as i32);
        index = nl + 1;
        if contents[nl] == b'\r' && contents.get(index) == Some(&b'\n') {
            index += 1;
        }
        line_start = index;
    }
    line_starts.push(line_start as i32);
    line_starts.push(i32::MAX);
    LineOffsetTables {
        line_starts,
        non_ascii: FxHashMap::default(),
    }
}

#[cold]
fn generate_line_offset_tables_unicode(contents: &[u8]) -> LineOffsetTables {
    let mut line_starts = Vec::with_capacity((contents.len() >> 5).max(16));
    let mut non_ascii = FxHashMap::default();
    let mut line_byte_offset = 0usize;
    let mut index = 0usize;
    let len = contents.len();

    while index < len {
        let next_nl = memchr2(b'\n', b'\r', &contents[index..]).map(|pos| index + pos);
        let seg_end = next_nl.unwrap_or(len);
        let seg = &contents[line_byte_offset..seg_end];
        if seg.is_ascii() {
            if let Some(nl) = next_nl {
                line_starts.push(line_byte_offset as i32);
                index = nl + 1;
                if contents[nl] == b'\r' && contents.get(index) == Some(&b'\n') {
                    index += 1;
                }
                line_byte_offset = index;
            } else {
                break;
            }
        } else {
            let first_non_ascii = seg.iter().position(|&b| b >= 0x80).unwrap();
            if let Some(next_start) = scan_non_ascii_line(
                contents,
                line_byte_offset,
                line_byte_offset + first_non_ascii,
                &mut line_starts,
                &mut non_ascii,
            ) {
                index = next_start;
                line_byte_offset = index;
            } else {
                break;
            }
        }
    }

    line_starts.push(line_byte_offset as i32);
    line_starts.push(i32::MAX);
    LineOffsetTables {
        line_starts,
        non_ascii,
    }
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
                let line_idx = line_starts.len() as u32;
                line_starts.push(line_byte_offset as i32);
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
    let line_idx = line_starts.len() as u32;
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
        self.0.hash(state);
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

pub(crate) struct ChunkBuilder<'a> {
    source_map: Vec<u8>,
    quoted_names: Vec<&'a [u8]>,
    names_map: FxHashMap<NameKey<'a>, u32>,
    line_offset_tables: LineOffsetTables,
    prev_original_name: &'a [u8],
    prev_state: SourceMapState,
    prev_line_start: i32,
    prev_line_end: i32,
    prev_line_non_ascii_start: i32,
    last_generated_update: usize,
    generated_column: i32,
    prev_generated_len: usize,
    prev_original_loc: Option<u32>,
    first_name_offset: Option<u32>,
    has_prev_state: bool,
}

pub(crate) fn make_chunk_builder<'a>(
    line_offset_tables: LineOffsetTables,
    source_len: usize,
) -> ChunkBuilder<'a> {
    let est_names = ((source_len >> 9) + (source_len >> 10)).min(32768);
    ChunkBuilder {
        source_map: Vec::with_capacity(source_len - (source_len >> 2)),
        quoted_names: Vec::with_capacity(est_names),
        names_map: FxHashMap::with_capacity_and_hasher(est_names, Default::default()),
        line_offset_tables,
        prev_original_name: &[],
        prev_state: SourceMapState::default(),
        prev_line_start: 0,
        prev_line_end: 0,
        prev_line_non_ascii_start: i32::MAX,
        last_generated_update: 0,
        generated_column: 0,
        prev_generated_len: 0,
        prev_original_loc: None,
        first_name_offset: None,
        has_prev_state: false,
    }
}

impl<'a> ChunkBuilder<'a> {
    #[inline]
    pub(crate) fn add_source_mapping(&mut self, original_loc: u32, output: &[u8]) {
        self.add_source_mapping_inner::<false>(original_loc, &[], output);
    }

    #[inline]
    pub(crate) fn add_source_mapping_for_name(
        &mut self,
        original_loc: u32,
        original_name: &'a [u8],
        output: &[u8],
    ) {
        if original_name.is_empty() {
            self.add_source_mapping_inner::<false>(original_loc, &[], output);
        } else {
            self.add_source_mapping_inner::<true>(original_loc, original_name, output);
        }
    }

    fn add_source_mapping_inner<const HAS_NAME: bool>(
        &mut self,
        original_loc: u32,
        original_name: &'a [u8],
        output: &[u8],
    ) {
        if self.prev_original_loc == Some(original_loc)
            && (self.prev_generated_len == output.len()
                || if HAS_NAME {
                    NameKey(self.prev_original_name) == NameKey(original_name)
                } else {
                    self.prev_original_name.is_empty()
                })
        {
            return;
        }

        self.prev_original_loc = Some(original_loc);
        self.prev_generated_len = output.len();
        self.prev_original_name = original_name;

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

        self.update_generated_line_and_column(output);

        let name_index = if HAS_NAME {
            *self
                .names_map
                .entry(NameKey(original_name))
                .or_insert_with(|| {
                    let index = self.quoted_names.len() as u32;
                    self.quoted_names.push(original_name);
                    index
                }) as i32
        } else {
            0
        };
        self.append_mapping::<HAS_NAME>(
            original_line as i32,
            original_line_delta,
            original_column,
            name_index,
        );
    }

    pub(crate) fn generate_chunk(mut self, output: &[u8]) -> Chunk<'a> {
        self.update_generated_line_and_column(output);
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
    fn update_generated_line_and_column(&mut self, output: &[u8]) {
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
                self.source_map.push(b';');
                self.prev_state.generated_line += 1;
                self.prev_state.generated_column = 0;
                generated_column = 0;
                index += 1;
            } else if b < 0x80 {
                if b == b'\r' {
                    if output.get(index + 1) == Some(&b'\n') {
                        index += 1;
                        continue;
                    }
                    self.source_map.push(b';');
                    self.prev_state.generated_line += 1;
                    self.prev_state.generated_column = 0;
                    generated_column = 0;
                } else {
                    generated_column += 1;
                }
                index += 1;
            } else {
                let (code_point, width) = next_code_point(output, index);
                match code_point {
                    0x2028 | 0x2029 => {
                        self.source_map.push(b';');
                        self.prev_state.generated_line += 1;
                        self.prev_state.generated_column = 0;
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

    #[inline(always)]
    fn append_mapping<const HAS_NAME: bool>(
        &mut self,
        original_line: i32,
        original_line_delta: i32,
        original_column: i32,
        name_index: i32,
    ) {
        debug_assert_eq!(self.prev_state.source_index, 0);

        let needs_comma = self.source_map.last().is_some_and(|&b| b != b';');
        // At most 1 comma + 5 VLQ-encoded i32 values (up to 7 bytes each) = 36 bytes.
        self.source_map.reserve(36);
        let orig_len = self.source_map.len();
        // SAFETY: `reserve(36)` guarantees at least 36 bytes of spare capacity at `orig_len`.
        let base = unsafe { self.source_map.as_mut_ptr().add(orig_len) };
        let mut ptr = base;

        unsafe {
            if needs_comma {
                ptr.write(b',');
                ptr = ptr.add(1);
            }

            ptr = encode_vlq_ptr(
                ptr,
                self.generated_column - self.prev_state.generated_column,
            );
            if original_line_delta == 0 {
                // Both `source_delta` and `original_line_delta` are 0 (`"AA"`).
                ptr.copy_from_nonoverlapping(b"AA".as_ptr(), 2);
                ptr = ptr.add(2);
            } else {
                // `source_delta` is 0 (`'A'`).
                ptr.write(b'A');
                ptr = ptr.add(1);
                ptr = encode_vlq_ptr(ptr, original_line_delta);
            }
            ptr = encode_vlq_ptr(ptr, original_column - self.prev_state.original_column);

            if HAS_NAME {
                let offset = (orig_len + ptr.offset_from(base) as usize) as u32;
                ptr = encode_vlq_ptr(ptr, name_index - self.prev_state.original_name);
                self.prev_state.original_name = name_index;
                if self.first_name_offset.is_none() {
                    self.first_name_offset = Some(offset);
                }
            }

            self.source_map
                .set_len(orig_len + ptr.offset_from(base) as usize);
        }

        self.prev_state.generated_column = self.generated_column;
        self.prev_state.original_line = original_line;
        self.prev_state.original_column = original_column;
        self.prev_state.has_original_name = HAS_NAME;
        self.has_prev_state = true;
    }
}

/// # Safety
/// `ptr` must have at least 7 writable bytes available.
#[inline(always)]
unsafe fn encode_vlq_ptr(mut ptr: *mut u8, value: i32) -> *mut u8 {
    let mut vlq = (u64::from(value.unsigned_abs()) << 1) | u64::from((value as u32) >> 31);

    unsafe {
        if vlq < 32 {
            ptr.write(*BASE64.get_unchecked(vlq as usize));
            return ptr.add(1);
        }
        if vlq < 1024 {
            ptr.write(*BASE64.get_unchecked(((vlq & 31) | 32) as usize));
            ptr.add(1).write(*BASE64.get_unchecked((vlq >> 5) as usize));
            return ptr.add(2);
        }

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
    use super::encode_vlq_ptr;

    fn encode_vlq(value: i32) -> String {
        let mut buf = [0u8; 7];
        // SAFETY: `buf` has 7 writable bytes.
        let end = unsafe { encode_vlq_ptr(buf.as_mut_ptr(), value) };
        let len = unsafe { end.offset_from(buf.as_ptr()) as usize };
        String::from_utf8(buf[..len].to_vec()).unwrap()
    }

    #[test]
    fn encode_vlq_matches_spec() {
        assert_eq!(encode_vlq(0), "A");

        assert_eq!(encode_vlq(1), "C");

        assert_eq!(encode_vlq(-1), "D");

        assert_eq!(encode_vlq(15), "e");

        assert_eq!(encode_vlq(-15), "f");

        assert_eq!(encode_vlq(16), "gB");

        assert_eq!(encode_vlq(-16), "hB");

        assert_eq!(encode_vlq(511), "+f");

        assert_eq!(encode_vlq(-511), "/f");

        assert_eq!(encode_vlq(512), "ggB");

        assert_eq!(encode_vlq(-512), "hgB");

        assert_eq!(encode_vlq(i32::MAX), "+/////D");

        assert_eq!(encode_vlq(i32::MIN), "hgggggE");
    }
}
