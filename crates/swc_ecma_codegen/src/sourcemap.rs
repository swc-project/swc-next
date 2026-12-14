use std::{
    hash::{Hash, Hasher},
    str,
};

use memchr::{memchr2, memrchr2};
use rustc_hash::FxHashMap;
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

#[derive(Clone, Copy)]
enum PendingKind {
    Unmapped,
    Statement(u32),
    StatementWithDummy(u32),
}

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
    prev_original_loc: u32,
    pending_offset: usize,
    pending_kind: PendingKind,
    first_name_offset: Option<u32>,
    has_prev_state: bool,
    has_mapping_on_line: bool,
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
        prev_original_loc: u32::MAX,
        pending_offset: usize::MAX,
        pending_kind: PendingKind::Unmapped,
        first_name_offset: None,
        has_prev_state: false,
        has_mapping_on_line: false,
    }
}

impl<'a> ChunkBuilder<'a> {
    #[inline]
    pub(crate) fn add_statement(&mut self, original: u32, output: &[u8]) {
        if self.pending_offset != usize::MAX {
            self.resolve_pending(output);
        }
        self.pending_offset = output.len();
        self.pending_kind = PendingKind::Statement(original);
    }

    #[inline(never)]
    fn resolve_pending(&mut self, output: &[u8]) {
        let start = std::mem::replace(&mut self.pending_offset, usize::MAX);
        match self.pending_kind {
            PendingKind::Unmapped => self.flush_unmapped(start, output),
            PendingKind::StatementWithDummy(_) if start != output.len() => {
                self.flush_unmapped(start, output)
            }
            PendingKind::Statement(original) | PendingKind::StatementWithDummy(original) => {
                self.add_source_mapping(original, &output[..start]);
            }
        }
    }

    #[cold]
    pub(crate) fn add_unmapped_source_mapping(&mut self, output: &[u8]) {
        let generated_len = output.len();
        if self.pending_offset != usize::MAX {
            match self.pending_kind {
                PendingKind::Unmapped => return,
                PendingKind::Statement(original) | PendingKind::StatementWithDummy(original)
                    if self.pending_offset == generated_len =>
                {
                    self.pending_kind = PendingKind::StatementWithDummy(original);
                    return;
                }
                _ => self.resolve_pending(output),
            }
        }
        if self.prev_original_loc != u32::MAX {
            self.pending_offset = generated_len;
            self.pending_kind = PendingKind::Unmapped;
        }
    }

    #[cold]
    fn flush_unmapped(&mut self, start: usize, output: &[u8]) {
        if start == output.len() {
            return;
        }
        if start == self.prev_generated_len && self.prev_original_loc != u32::MAX {
            self.remove_mappings_at_current_column();
        } else {
            self.update_generated_line_and_column(&output[..start]);
        }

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
            let end = encode_vlq_ptr(ptr, delta);
            self.source_map
                .set_len(len + end.offset_from(base) as usize);
        }
        self.has_mapping_on_line = true;
        self.prev_state.generated_column = self.generated_column;
        self.prev_original_loc = u32::MAX;
    }

    fn remove_mappings_at_current_column(&mut self) {
        loop {
            let delimiter = memrchr2(b',', b';', &self.source_map);
            let start = delimiter.map_or(0, |index| index + 1);
            let segment = &self.source_map[start..];
            let mut values = segment.iter().copied();
            let generated_delta = decode_vlq(&mut values).unwrap();
            // The single-byte source index delta is always zero within this chunk.
            if let Some(source) = values.next() {
                debug_assert_eq!(source, b'A');
                self.prev_state.original_line -= decode_vlq(&mut values).unwrap();
                self.prev_state.original_column -= decode_vlq(&mut values).unwrap();
                self.prev_state.original_name -= decode_vlq(&mut values).unwrap_or(0);
            }
            self.prev_state.generated_column -= generated_delta;

            let follows_segment = delimiter.is_some_and(|index| self.source_map[index] == b',');
            self.source_map
                .truncate(start - usize::from(follows_segment));
            if self
                .first_name_offset
                .is_some_and(|offset| offset as usize >= start)
            {
                self.first_name_offset = None;
            }
            if !follows_segment || generated_delta != 0 {
                break;
            }
        }
        self.has_mapping_on_line = matches!(self.source_map.last(), Some(&b) if b != b';');
        self.prev_line_end = 0;
    }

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
        if self.pending_offset != usize::MAX {
            self.resolve_pending(output);
        }
        if self.prev_original_loc == original_loc
            && self.has_prev_state
            && (self.prev_generated_len == output.len()
                || if HAS_NAME {
                    NameKey(self.prev_original_name) == NameKey(original_name)
                } else {
                    self.prev_original_name.is_empty()
                })
        {
            return;
        }

        self.prev_original_loc = original_loc;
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

        let gen_col = self.generated_column;
        let gen_col_delta = gen_col - self.prev_state.generated_column;
        let orig_col_delta = original_column - self.prev_state.original_column;

        self.prev_state.generated_column = gen_col;
        self.prev_state.original_line = original_line as i32;
        self.prev_state.original_column = original_column;
        self.has_prev_state = true;

        let orig_name_delta = if HAS_NAME {
            let name_index = *self
                .names_map
                .entry(NameKey(original_name))
                .or_insert_with(|| {
                    let index = self.quoted_names.len() as u32;
                    self.quoted_names.push(original_name);
                    index
                }) as i32;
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

        // At most 1 comma + 1 byte ('A' for source_delta=0) + 4 VLQ-encoded i32 values
        // (up to 7 bytes each) = 30 bytes; keep 36 bytes of spare capacity so every
        // `encode_vlq_ptr` call has at least 7 writable bytes available.
        if self.source_map.capacity() - self.source_map.len() < 36 {
            reserve_mapping_capacity(&mut self.source_map);
        }

        let orig_len = self.source_map.len();
        // SAFETY: The capacity check above guarantees at least 36 writable bytes at `orig_len`.
        let base = unsafe { self.source_map.as_mut_ptr().add(orig_len) };
        let mut ptr = base;

        unsafe {
            ptr.write(b',');
            ptr = ptr.add(usize::from(self.has_mapping_on_line));
            self.has_mapping_on_line = true;

            ptr = encode_vlq_ptr(ptr, gen_col_delta);

            // `source_index` is always 0 within a single-source chunk, so `source_delta == 0`.
            if original_line_delta == 0 {
                ptr.cast::<[u8; 2]>().write(*b"AA");
                ptr = ptr.add(2);
            } else {
                ptr.write(b'A');
                ptr = ptr.add(1);
                ptr = encode_vlq_ptr(ptr, original_line_delta);
            }

            ptr = encode_vlq_ptr(ptr, orig_col_delta);

            if HAS_NAME {
                if self.first_name_offset.is_none() {
                    self.first_name_offset =
                        Some((orig_len + ptr.offset_from(base) as usize) as u32);
                }
                ptr = encode_vlq_ptr(ptr, orig_name_delta);
            }

            self.source_map
                .set_len(orig_len + ptr.offset_from(base) as usize);
        }
    }

    pub(crate) fn generate_chunk(mut self, output: &[u8]) -> Chunk<'a> {
        if self.pending_offset != usize::MAX {
            self.resolve_pending(output);
        }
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
            let start = index;
            while let Some(bytes) = output[index..].first_chunk::<8>() {
                let special = non_printable_ascii_mask(bytes);
                if special != 0 {
                    index += (special.trailing_zeros() / 8) as usize;
                    break;
                }
                index += 8;
            }
            if len - index < 8 {
                // The final word can overlap bytes already counted. Only advance
                // over the remaining bytes when the whole word is plain ASCII.
                if let Some(tail) = output.last_chunk::<8>()
                    && non_printable_ascii_mask(tail) == 0
                {
                    generated_column += (len - start) as i32;
                    break;
                }
                while index < len && output[index].wrapping_sub(0x20) < 0x60 {
                    index += 1;
                }
            }
            generated_column += (index - start) as i32;
            if index == len {
                break;
            }

            let b = output[index];
            if b == b'\n' {
                self.source_map.push(b';');
                self.prev_state.generated_line += 1;
                self.prev_state.generated_column = 0;
                self.has_mapping_on_line = false;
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
                    self.has_mapping_on_line = false;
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
                        self.has_mapping_on_line = false;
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

#[inline]
fn non_printable_ascii_mask(bytes: &[u8; 8]) -> u64 {
    let word = u64::from_le_bytes(*bytes);
    (word | word.wrapping_sub(0x2020_2020_2020_2020)) & 0x8080_8080_8080_8080
}

fn decode_vlq(bytes: &mut impl Iterator<Item = u8>) -> Option<i32> {
    let mut value = 0i64;
    let mut shift = 0;
    for byte in bytes {
        let digit = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => unreachable!(),
        };
        value |= i64::from(digit & 31) << shift;
        if digit < 32 {
            let magnitude = value >> 1;
            return Some(if value & 1 == 0 {
                magnitude
            } else {
                -magnitude
            } as i32);
        }
        shift += 5;
    }
    None
}

#[cold]
#[inline(never)]
fn reserve_mapping_capacity(buf: &mut Vec<u8>) {
    buf.reserve(36);
}

/// # Safety
/// `ptr` must have at least 7 writable bytes available.
#[inline(always)]
unsafe fn encode_vlq_ptr(ptr: *mut u8, value: i32) -> *mut u8 {
    let vlq = (u64::from(value.unsigned_abs()) << 1) | u64::from((value as u32) >> 31);

    unsafe {
        if vlq < 1024 {
            ptr.cast::<[u8; 2]>()
                .write(*VLQ_2BYTE.get_unchecked(vlq as usize));
            return ptr.add(1 + usize::from(vlq >= 32));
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
    use super::*;

    fn encode_vlq_ref(value: i32) -> Vec<u8> {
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

    fn encode_vlq(value: i32) -> Vec<u8> {
        let mut buf = [0u8; 7];
        // SAFETY: `buf` has 7 writable bytes.
        let len = unsafe {
            let start = buf.as_mut_ptr();
            let end = encode_vlq_ptr(start, value);
            end.offset_from(start) as usize
        };
        buf[..len].to_vec()
    }

    #[test]
    fn encode_vlq_matches_spec() {
        for value in -1024..=1024 {
            assert_eq!(encode_vlq(value), encode_vlq_ref(value));
        }

        assert_eq!(encode_vlq(0), b"A");

        assert_eq!(encode_vlq(1), b"C");

        assert_eq!(encode_vlq(-1), b"D");

        assert_eq!(encode_vlq(15), b"e");

        assert_eq!(encode_vlq(-15), b"f");

        assert_eq!(encode_vlq(16), b"gB");

        assert_eq!(encode_vlq(-16), b"hB");

        assert_eq!(encode_vlq(511), b"+f");

        assert_eq!(encode_vlq(-511), b"/f");

        assert_eq!(encode_vlq(512), b"ggB");

        assert_eq!(encode_vlq(-512), b"hgB");

        assert_eq!(encode_vlq(16383), b"+/f");

        assert_eq!(encode_vlq(-16383), b"//f");

        assert_eq!(encode_vlq(16384), b"gggB");

        assert_eq!(encode_vlq(-16384), b"hggB");

        assert_eq!(encode_vlq(524_287), encode_vlq_ref(524_287));

        assert_eq!(encode_vlq(-524_287), encode_vlq_ref(-524_287));

        assert_eq!(encode_vlq(524_288), encode_vlq_ref(524_288));

        assert_eq!(encode_vlq(-524_288), encode_vlq_ref(-524_288));

        assert_eq!(encode_vlq(i32::MAX - 1), encode_vlq_ref(i32::MAX - 1));

        assert_eq!(encode_vlq(i32::MIN + 1), encode_vlq_ref(i32::MIN + 1));

        assert_eq!(encode_vlq(i32::MAX), b"+/////D");

        assert_eq!(encode_vlq(i32::MIN), b"hgggggE");
    }

    #[test]
    fn chunk_builder_tracks_lines_names_and_dedup() {
        let source = b"let a = 1;\nlet b = 2;\n";
        let tables = generate_line_offset_tables(source);
        let mut builder = make_chunk_builder(tables, source.len());

        let mut output = Vec::new();
        builder.add_source_mapping(0, &output);
        // Duplicate at same output length is skipped.
        builder.add_source_mapping(0, &output);
        output.extend_from_slice(b"let ");
        builder.add_source_mapping_for_name(4, b"a", &output);
        output.extend_from_slice(b"a = 1;\n");
        builder.add_source_mapping(11, &output);
        output.extend_from_slice(b"let ");
        builder.add_source_mapping_for_name(15, b"b", &output);
        output.extend_from_slice(b"b = 2;\n");

        let map = builder.generate_chunk(&output).finalize("test.js".into());
        assert_eq!(map.names, vec!["a", "b"]);
        assert_eq!(map.mappings, "AAAA,IAAIA;AACJ,IAAIC;");
    }

    #[test]
    fn statement_fallbacks() {
        let source = b"first\nold\nkept";
        let mut builder = make_chunk_builder(generate_line_offset_tables(source), source.len());
        builder.add_source_mapping_for_name(0, b"first", b"");
        builder.add_statement(6, b"first;");
        builder.add_unmapped_source_mapping(b"first;");
        builder.add_source_mapping_for_name(10, b"kept", b"first;");
        let chunk = builder.generate_chunk(b"first;kept;");
        let json = chunk.finalize("input.js".into()).to_json_string(None);
        let map = sourcemap::SourceMap::from_slice(json.as_bytes()).unwrap();
        assert!(
            map.tokens()
                .any(|token| token.get_dst_col() == 6 && token.get_src() == (1, 0))
        );
        assert!(
            map.tokens()
                .any(|token| token.get_dst_col() == 6 && token.get_name() == Some("kept"))
        );
    }

    #[test]
    fn unmapped_segment_replaces_same_column_mappings() {
        let source = b"first\nparent child\nlast";
        let mut builder = make_chunk_builder(generate_line_offset_tables(source), source.len());
        builder.add_source_mapping(0, b"");
        builder.add_source_mapping_for_name(6, b"parent", b"first;");
        builder.add_source_mapping_for_name(13, b"child", b"first;");
        builder.add_unmapped_source_mapping(b"first;");
        builder.add_source_mapping_for_name(19, b"last", b"first;generated;");
        let chunk = builder.generate_chunk(b"first;generated;last;");
        assert_eq!(
            chunk.buffer.first_name_offset.unwrap() as usize,
            chunk.buffer.data.len() - 1
        );
        let map = chunk.finalize("input.js".into());
        let json = map.to_json_string(None);
        let map = sourcemap::SourceMap::from_slice(json.as_bytes()).unwrap();
        assert_eq!(map.tokens().count(), 3);
        assert!(!map.lookup_token(0, 6).unwrap().has_source());
        let last = map.lookup_token(0, 16).unwrap();
        assert_eq!(last.get_src(), (2, 0));
        assert_eq!(last.get_name(), Some("last"));
    }
}
