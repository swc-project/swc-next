use std::hash::{Hash, Hasher};

use memchr::memchr2;
use rustc_hash::FxHashMap;
use swc_next_simd::prelude::*;

use crate::util::next_code_point;

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub struct SourceMap<'a> {
    pub(crate) version: u8,
    pub(crate) file: Option<&'a [u8]>,
    pub(crate) source_root: Option<&'a [u8]>,
    pub(crate) sources: Vec<Vec<u8>>,
    pub(crate) sources_content: Option<Vec<Option<&'a [u8]>>>,
    pub(crate) names: Vec<&'a [u8]>,
    pub(crate) mappings: Vec<u8>,
}

impl<'a> SourceMap<'a> {
    pub fn version(&self) -> u8 {
        self.version
    }

    pub fn file(&self) -> Option<&'a [u8]> {
        self.file
    }

    pub fn source_root(&self) -> Option<&'a [u8]> {
        self.source_root
    }

    pub fn sources(&self) -> &[Vec<u8>] {
        &self.sources
    }

    pub fn sources_content(&self) -> Option<&[Option<&'a [u8]>]> {
        self.sources_content.as_deref()
    }

    pub fn names(&self) -> &[&'a [u8]] {
        &self.names
    }

    pub fn mappings(&self) -> &[u8] {
        &self.mappings
    }

    pub fn to_json_string(&self) -> String {
        let mut capacity = 128 + self.mappings.len();
        for source in &self.sources {
            capacity += source.len() + 4;
        }
        for name in &self.names {
            capacity += name.len() + 4;
        }
        if let Some(file) = self.file {
            capacity += file.len() + 12;
        }
        if let Some(root) = self.source_root {
            capacity += root.len() + 18;
        }
        if let Some(contents) = &self.sources_content {
            for content in contents {
                if let Some(bytes) = content {
                    capacity += bytes.len() + (bytes.len() >> 3) + 4;
                } else {
                    capacity += 5;
                }
            }
        }

        let mut out = Vec::with_capacity(capacity);
        out.extend_from_slice(b"{\"version\":");
        push_u8_decimal(&mut out, self.version);

        if let Some(file) = self.file {
            assert!(
                std::str::from_utf8(file).is_ok(),
                "source map strings must be valid UTF-8"
            );
            out.extend_from_slice(b",\"file\":");
            push_json_string(&mut out, file);
        }
        if let Some(root) = self.source_root {
            assert!(
                std::str::from_utf8(root).is_ok(),
                "source map strings must be valid UTF-8"
            );
            out.extend_from_slice(b",\"sourceRoot\":");
            push_json_string(&mut out, root);
        }

        out.extend_from_slice(b",\"sources\":[");
        for (i, source) in self.sources.iter().enumerate() {
            if i != 0 {
                out.push(b',');
            }
            assert!(
                std::str::from_utf8(source).is_ok(),
                "source map strings must be valid UTF-8"
            );
            push_json_string(&mut out, source);
        }
        out.push(b']');

        if let Some(contents) = &self.sources_content {
            out.extend_from_slice(b",\"sourcesContent\":[");
            for (i, content) in contents.iter().enumerate() {
                if i != 0 {
                    out.push(b',');
                }
                if let Some(bytes) = content {
                    push_json_string(&mut out, bytes);
                } else {
                    out.extend_from_slice(b"null");
                }
            }
            out.push(b']');
        }

        out.extend_from_slice(b",\"names\":[");
        for (i, name) in self.names.iter().enumerate() {
            if i != 0 {
                out.push(b',');
            }
            push_json_string(&mut out, name);
        }
        out.push(b']');

        out.extend_from_slice(b",\"mappings\":\"");
        out.extend_from_slice(&self.mappings);
        out.extend_from_slice(b"\"}");

        debug_assert!(std::str::from_utf8(&out).is_ok());
        // SAFETY: All non-ASCII fields (`sources_content`, `names`) originate from `&str`
        // inside this crate, `file`/`source_root`/`sources` are validated above, and
        // `mappings` contains only ASCII VLQ characters.
        unsafe { String::from_utf8_unchecked(out) }
    }
}

fn push_u8_decimal(out: &mut Vec<u8>, value: u8) {
    if value < 10 {
        out.push(b'0' + value);
    } else if value < 100 {
        out.push(b'0' + value / 10);
        out.push(b'0' + value % 10);
    } else {
        out.push(b'0' + value / 100);
        out.push(b'0' + (value / 10) % 10);
        out.push(b'0' + value % 10);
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
    pub(crate) fn finalize(self, source: &'a [u8], source_path: Vec<u8>) -> SourceMap<'a> {
        // Chunk joining and JSON assembly are intentionally outside sourcemap.rs:
        // they adapt esbuild's chunk-oriented API to this crate's single-source
        // public result type.
        let Chunk {
            buffer: MappingsBuffer { data: mappings, .. },
            quoted_names: names,
            ..
        } = self;
        SourceMap {
            version: 3,
            file: None,
            source_root: None,
            sources: vec![source_path],
            sources_content: Some(vec![Some(source)]),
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
    line_starts_with_mapping: bool,
    cover_lines_without_mappings: bool,
}

pub(crate) fn make_chunk_builder<'a>(
    line_offset_tables: LineOffsetTables,
    source_len: usize,
) -> ChunkBuilder<'a> {
    let est_names = if source_len > 0 {
        (source_len >> 8).min(4096)
    } else {
        0
    };
    ChunkBuilder {
        source_map: if source_len > 0 {
            Vec::with_capacity(source_len / 2)
        } else {
            Vec::new()
        },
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

        // There is no nested input source map in this reduced implementation,
        // so repeat prior mappings to cover otherwise-unmapped generated lines.
        line_starts_with_mapping: false,
        cover_lines_without_mappings: true,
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

        self.update_generated_line_and_column(output);

        if self.cover_lines_without_mappings
            && !self.line_starts_with_mapping
            && self.generated_column > 0
            && self.has_prev_state
        {
            debug_assert_eq!(self.source_map.last(), Some(&b';'));
            debug_assert_eq!(self.prev_state.generated_column, 0);
            self.source_map.extend_from_slice(b"AAAA");
        }

        let mut current_state = SourceMapState {
            generated_line: self.prev_state.generated_line,
            generated_column: self.generated_column,
            original_line: original_line as i32,
            original_column,
            ..SourceMapState::default()
        };
        if HAS_NAME {
            let name_index = *self
                .names_map
                .entry(NameKey(original_name))
                .or_insert_with(|| {
                    let index = self.quoted_names.len() as u32;
                    self.quoted_names.push(original_name);
                    index
                });
            current_state.original_name = name_index as i32;
            current_state.has_original_name = true;
        }
        self.append_mapping_without_remapping(current_state);
        self.line_starts_with_mapping = true;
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
                if self.cover_lines_without_mappings
                    && !self.line_starts_with_mapping
                    && self.has_prev_state
                {
                    debug_assert_eq!(self.source_map.last(), Some(&b';'));
                    debug_assert_eq!(self.prev_state.generated_column, 0);
                    self.source_map.extend_from_slice(b"AAAA;");
                } else {
                    self.source_map.push(b';');
                }
                self.prev_state.generated_line += 1;
                self.prev_state.generated_column = 0;
                generated_column = 0;
                self.line_starts_with_mapping = false;
                index += 1;
            } else if b < 0x80 {
                if b == b'\r' {
                    if output.get(index + 1) == Some(&b'\n') {
                        index += 1;
                        continue;
                    }
                    if self.cover_lines_without_mappings
                        && !self.line_starts_with_mapping
                        && self.has_prev_state
                    {
                        debug_assert_eq!(self.source_map.last(), Some(&b';'));
                        debug_assert_eq!(self.prev_state.generated_column, 0);
                        self.source_map.extend_from_slice(b"AAAA;");
                    } else {
                        self.source_map.push(b';');
                    }
                    self.prev_state.generated_line += 1;
                    self.prev_state.generated_column = 0;
                    generated_column = 0;
                    self.line_starts_with_mapping = false;
                } else {
                    generated_column += 1;
                }
                index += 1;
            } else {
                let (code_point, width) = next_code_point(output, index);
                match code_point {
                    0x2028 | 0x2029 => {
                        if self.cover_lines_without_mappings
                            && !self.line_starts_with_mapping
                            && self.has_prev_state
                        {
                            debug_assert_eq!(self.source_map.last(), Some(&b';'));
                            debug_assert_eq!(self.prev_state.generated_column, 0);
                            self.source_map.extend_from_slice(b"AAAA;");
                        } else {
                            self.source_map.push(b';');
                        }
                        self.prev_state.generated_line += 1;
                        self.prev_state.generated_column = 0;
                        generated_column = 0;
                        self.line_starts_with_mapping = false;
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

    fn append_mapping_without_remapping(&mut self, current_state: SourceMapState) {
        let last_byte = self.source_map.last().copied().unwrap_or_default();
        let name_offset = append_mapping_to_buffer(
            &mut self.source_map,
            last_byte,
            self.prev_state,
            current_state,
            false,
        );
        let previous_original_name = self.prev_state.original_name;
        self.prev_state = current_state;
        if !current_state.has_original_name {
            self.prev_state.original_name = previous_original_name;
        } else if self.first_name_offset.is_none() {
            self.first_name_offset = name_offset;
        }
        self.has_prev_state = true;
    }
}

fn append_mapping_to_buffer(
    buffer: &mut Vec<u8>,
    last_byte: u8,
    previous_state: SourceMapState,
    current_state: SourceMapState,
    omit_source: bool,
) -> Option<u32> {
    // At most 1 comma + 5 VLQ-encoded i32 values (up to 7 bytes each) = 36 bytes.
    buffer.reserve(36);
    let orig_len = buffer.len();
    // SAFETY: `reserve(36)` guarantees at least 36 bytes of spare capacity at `orig_len`.
    let base = unsafe { buffer.as_mut_ptr().add(orig_len) };
    let mut ptr = base;

    unsafe {
        if last_byte != 0 && last_byte != b';' && last_byte != b'"' {
            ptr.write(b',');
            ptr = ptr.add(1);
        }

        ptr = encode_vlq_ptr(
            ptr,
            current_state.generated_column - previous_state.generated_column,
        );
        if !omit_source {
            let source_delta = current_state.source_index - previous_state.source_index;
            if source_delta == 0 {
                ptr.write(b'A');
                ptr = ptr.add(1);
            } else {
                ptr = encode_vlq_ptr(ptr, source_delta);
            }
            ptr = encode_vlq_ptr(
                ptr,
                current_state.original_line - previous_state.original_line,
            );
            ptr = encode_vlq_ptr(
                ptr,
                current_state.original_column - previous_state.original_column,
            );
        }

        let name_offset = if current_state.has_original_name {
            let offset = (orig_len + ptr.offset_from(base) as usize) as u32;
            ptr = encode_vlq_ptr(
                ptr,
                current_state.original_name - previous_state.original_name,
            );
            Some(offset)
        } else {
            None
        };

        buffer.set_len(orig_len + ptr.offset_from(base) as usize);
        name_offset
    }
}

/// # Safety
/// `ptr` must have at least 7 writable bytes available.
#[inline(always)]
unsafe fn encode_vlq_ptr(mut ptr: *mut u8, value: i32) -> *mut u8 {
    let mut vlq = if value < 0 {
        ((-(value as i64)) << 1 | 1) as u64
    } else {
        (value as u64) << 1
    };

    unsafe {
        if vlq < 32 {
            ptr.write(*BASE64.get_unchecked(vlq as usize));
            return ptr.add(1);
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
