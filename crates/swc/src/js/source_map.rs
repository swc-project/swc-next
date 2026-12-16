//! Composition of generated source maps with input source maps.

use std::{borrow::Cow, collections::HashMap};

use sourcemap::{DecodedMap, Token};
use swc_next_ecma_ast::{DUMMY_SP, Diagnostic, Severity};

use super::{JsOutput, SourceMap};

/// Trace the source map of `output` through `input_source_map`, so that it
/// points to the original sources of the input source map.
///
/// When `input_source_map` is invalid, keep the map to the processed source
/// and add a warning diagnostic.
pub(crate) fn compose_input_source_map(output: &mut JsOutput, input_source_map: Option<&str>) {
    let (Some(map), Some(input_source_map)) = (&mut output.map, input_source_map) else {
        return;
    };
    match compose(map, input_source_map) {
        Ok(composed) => {
            *map = composed.map;
            output.sources_content = Some(composed.sources_content);
            output.ignore_list = composed.ignore_list;
        }
        Err(error) => output.diagnostics.push(Diagnostic {
            severity: Severity::Warning,
            message: Cow::Borrowed("Invalid input source map"),
            span: DUMMY_SP,
            help: Some(Cow::Owned(error)),
            labels: Vec::new(),
        }),
    }
}

/// Fields that a Source Map v3 object must have. `sourcemap` accepts objects
/// without them and decodes them as empty maps.
#[derive(serde::Deserialize)]
struct RequiredFields<'a> {
    version: u32,
    sources: Option<serde::de::IgnoredAny>,
    #[serde(borrow)]
    mappings: Option<Cow<'a, str>>,
    /// Checked for strings only: `sourcemap` decodes other values, such as
    /// `null`, as names.
    #[serde(borrow)]
    #[allow(dead_code)]
    names: Option<Vec<Cow<'a, str>>>,
    #[serde(borrow)]
    sections: Option<Vec<SectionFields<'a>>>,
}

#[derive(serde::Deserialize)]
struct SectionFields<'a> {
    #[serde(borrow)]
    map: Option<RequiredFields<'a>>,
}

impl RequiredFields<'_> {
    /// Whether this is a regular map, or an index map whose sections contain
    /// valid maps.
    fn is_valid(&self) -> bool {
        self.version == 3
            && match &self.sections {
                Some(sections) => sections
                    .iter()
                    .all(|section| section.map.as_ref().is_some_and(Self::is_valid)),
                None => {
                    self.sources.is_some()
                        && self.mappings.as_deref().is_some_and(is_valid_mappings)
                }
            }
    }
}

/// A source map composed with an input source map.
struct Composed {
    map: SourceMap,
    /// Contents of `map.sources`.
    sources_content: Vec<Option<String>>,
    /// Indexes in `map.sources` that the input source map lists in
    /// `ignoreList`.
    ignore_list: Vec<u32>,
}

fn compose(map: &SourceMap, input: &str) -> Result<Composed, String> {
    // ECMA-426 lets a server prefix a source map with a `)]}'` line, which
    // consumers remove.
    let input = match input.strip_prefix(")]}'") {
        Some(rest) => rest.split_once('\n').map_or("", |(_, map)| map),
        None => input,
    };
    // `sourcemap` rejects or does not decode some extension fields that
    // composition handles, so rewrite them before decoding.
    let normalized;
    let input = if EXTENSION_FIELDS
        .iter()
        .any(|field| input.contains(&format!("\"{field}\"")))
    {
        let mut value: serde_json::Value =
            serde_json::from_str(input).map_err(|error| error.to_string())?;
        normalize_extensions(&mut value);
        normalized = value.to_string();
        &normalized
    } else {
        input
    };
    let fields: RequiredFields = serde_json::from_str(input).map_err(|error| error.to_string())?;
    if !fields.is_valid() {
        return Err("expected a Source Map v3 object".into());
    }
    let mut decoded =
        sourcemap::decode_slice(input.as_bytes()).map_err(|error| error.to_string())?;
    resolve_sources(&mut decoded);
    // Regular maps with the generated position where each one starts, sorted
    // by that position. `None` marks the start of an index map, which is
    // unmapped up to its first section. Tracing through each section, instead
    // of a flattened map, keeps the start of a section unmapped up to its first
    // segment, and keeps sources of different sections apart.
    let mut sections = Vec::new();
    collect_sections(&decoded, (0, 0), None, &mut sections);
    // `sourcemap` decodes a negative position as a large `u32`.
    let is_negative = |position: u32| i32::try_from(position).is_err();
    let has_negative_position = sections.iter().filter_map(|(_, map)| *map).any(|map| {
        map.tokens().any(|token| {
            is_negative(token.get_dst_col())
                || token.has_source()
                    && (is_negative(token.get_src_line()) || is_negative(token.get_src_col()))
        })
    });
    if has_negative_position {
        return Err("negative position in `mappings`".into());
    }

    let mut sources = Vec::new();
    let mut sources_content = Vec::new();
    // Output source index of each input source, assigned on first use.
    let mut source_ids: Vec<Vec<Option<u32>>> = sections
        .iter()
        .map(|(_, map)| vec![None; map.map_or(0, |map| map.get_source_count() as usize)])
        .collect();
    let mut names = Vec::new();
    let mut name_ids = HashMap::new();
    let mut mappings = MappingsEncoder::default();
    for segment in Segments::new(&map.mappings) {
        let Some(original) = segment.original else {
            mappings.push_unmapped(segment.line, segment.column);
            continue;
        };
        // The input position has no original position when no section or no
        // segment of the section starts before it on its line, or when that
        // segment has no source. The output segment must then end the
        // previous mapping.
        let position = (original.line, original.column);
        let section = sections
            .partition_point(|(offset, _)| *offset <= position)
            .checked_sub(1);
        let token = section.and_then(|section| {
            let ((line, column), input) = sections[section];
            let input = input?;
            let line = original.line - line;
            let column = if line == 0 {
                original.column - column
            } else {
                original.column
            };
            lookup(input, line, column).map(|token| (section, input, token))
        });
        let Some((section, input, token)) = token else {
            mappings.push_unmapped(segment.line, segment.column);
            continue;
        };
        let input_source = token.get_src_id();
        let source = *source_ids[section][input_source as usize].get_or_insert_with(|| {
            sources.push(token.get_source().unwrap_or_default().to_owned());
            sources_content.push(input.get_source_contents(input_source).map(str::to_owned));
            sources.len() as u32 - 1
        });
        let name = token
            .get_name()
            .or_else(|| original.name.map(|name| map.names[name as usize].as_str()));
        let name = name.map(|name| {
            *name_ids.entry(name).or_insert_with(|| {
                names.push(name.to_owned());
                names.len() as u32 - 1
            })
        });
        mappings.push(
            segment.line,
            segment.column,
            source,
            token.get_src_line(),
            token.get_src_col(),
            name,
        );
    }

    let mut ignore_list: Vec<u32> = sections
        .iter()
        .zip(&source_ids)
        .filter_map(|((_, map), ids)| Some((map.as_ref()?, ids)))
        .flat_map(|(map, ids)| {
            map.ignore_list()
                .filter_map(|&source| ids.get(source as usize).copied().flatten())
        })
        .collect();
    ignore_list.sort_unstable();

    Ok(Composed {
        map: SourceMap {
            sources,
            names,
            mappings: mappings.mappings,
        },
        sources_content,
        ignore_list,
    })
}

/// The extension fields that [`normalize_extensions`] removes.
const REMOVED_FIELDS: [&str; 6] = [
    "debugId",
    "debug_id",
    "rangeMappings",
    "x_facebook_offsets",
    "x_facebook_sources",
    "x_metro_module_paths",
];

/// The extension fields that [`normalize_extensions`] rewrites.
const EXTENSION_FIELDS: [&str; 7] = [
    REMOVED_FIELDS[0],
    REMOVED_FIELDS[1],
    REMOVED_FIELDS[2],
    REMOVED_FIELDS[3],
    REMOVED_FIELDS[4],
    REMOVED_FIELDS[5],
    "x_google_ignoreList",
];

/// Rewrite the extension fields of `map` and of the maps of its sections:
///
/// - Remove the debug ID fields `debugId` and `debug_id`, `rangeMappings`, and
///   the Metro fields `x_facebook_offsets`, `x_facebook_sources`, and
///   `x_metro_module_paths`. Composition does not use them, and `sourcemap`
///   rejects forms of them that other consumers accept, such as a debug ID
///   that is not a UUID, decoded range mappings, or `null` entries. ECMA-426
///   lets consumers ignore extension fields.
/// - Use the deprecated `x_google_ignoreList` as `ignoreList` when the map has
///   no `ignoreList` or a `null` one, as ECMA-426 and browsers do. MagicString
///   still emits only `x_google_ignoreList`, and `sourcemap` does not decode
///   it.
fn normalize_extensions(map: &mut serde_json::Value) {
    let Some(map) = map.as_object_mut() else {
        return;
    };
    for field in REMOVED_FIELDS {
        map.remove(field);
    }
    if let Some(ignore_list) = map.remove("x_google_ignoreList")
        && map.get("ignoreList").is_none_or(serde_json::Value::is_null)
    {
        map.insert("ignoreList".into(), ignore_list);
    }
    if let Some(sections) = map
        .get_mut("sections")
        .and_then(|sections| sections.as_array_mut())
    {
        for section in sections {
            if let Some(map) = section.get_mut("map") {
                normalize_extensions(map);
            }
        }
    }
}

/// Push the regular maps in `map` with the generated position where each one
/// starts, the sections of nested index maps included. Push `None` at the start
/// of an index map, so that the code before its first section is unmapped and
/// not covered by the previous section.
///
/// A section ends where the next section of its index map starts, also for the
/// sections nested in it, so the pushed positions stay sorted.
fn collect_sections<'a>(
    map: &'a DecodedMap,
    start: (u32, u32),
    end: Option<(u32, u32)>,
    sections: &mut Vec<((u32, u32), Option<&'a sourcemap::SourceMap>)>,
) {
    match map {
        DecodedMap::Regular(map) => sections.push((start, Some(map))),
        DecodedMap::Hermes(map) => sections.push((start, Some(map))),
        DecodedMap::Index(index) => {
            // A section that starts at the same position comes later and
            // takes precedence.
            sections.push((start, None));
            // A section offset is relative to the start of the enclosing
            // section. A position past `u32::MAX` is after all generated
            // code, so saturating keeps the section after it.
            let absolute = |(line, column): (u32, u32)| {
                if line == 0 {
                    (start.0, start.1.saturating_add(column))
                } else {
                    (start.0.saturating_add(line), column)
                }
            };
            let mut children = index.sections().peekable();
            while let Some(section) = children.next() {
                let section_start = absolute(section.get_offset());
                if end.is_some_and(|end| section_start >= end) {
                    break;
                }
                let next_start = children.peek().map(|next| absolute(next.get_offset()));
                let section_end = match (next_start, end) {
                    (Some(next), Some(end)) => Some(next.min(end)),
                    (next, end) => next.or(end),
                };
                // `RequiredFields` checked that each section has a map.
                if let Some(map) = section.get_sourcemap() {
                    collect_sections(map, section_start, section_end, sections);
                }
            }
        }
    }
}

/// Return the last segment of `map` at or before `column` on `line`, if it has
/// a source.
///
/// Unlike `SourceMap::lookup_token`, look only at `line`. Range mappings do not
/// apply: [`normalize_extensions`] removes `rangeMappings`, which `sourcemap`
/// decodes in an older encoding than tools such as Babel emit, and
/// `@jridgewell/trace-mapping` ignores the field too.
fn lookup(map: &sourcemap::SourceMap, line: u32, column: u32) -> Option<Token<'_>> {
    // Segments are sorted by generated position. Find the first segment at or
    // after the position.
    let (mut low, mut high) = (0, map.get_token_count() as usize);
    while low < high {
        let middle = low + (high - low) / 2;
        if map.get_token(middle)?.get_dst() < (line, column) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    // Use the first of the segments at the position, as `lookup_token` and
    // `@jridgewell/trace-mapping` do, or else the last segment before it.
    let token = match map.get_token(low) {
        Some(token) if token.get_dst() == (line, column) => token,
        _ => map.get_token(low.checked_sub(1)?)?,
    };
    (token.get_dst_line() == line && token.has_source()).then_some(token)
}

/// Prepend the source root to each source, so that the composed map, which
/// has no source root, keeps the original source URLs.
///
/// Unlike `sourcemap`, prepend the root also to a source that starts with
/// `/`, as browsers and `@jridgewell/trace-mapping` do.
fn resolve_sources(map: &mut DecodedMap) {
    match map {
        DecodedMap::Regular(map) => resolve_source_root(map),
        DecodedMap::Index(index) => {
            for section in 0..index.get_section_count() {
                if let Some(map) = index
                    .get_section_mut(section)
                    .and_then(sourcemap::SourceMapSection::get_sourcemap_mut)
                {
                    resolve_sources(map);
                }
            }
        }
        DecodedMap::Hermes(map) => resolve_source_root(map),
    }
}

fn resolve_source_root(map: &mut sourcemap::SourceMap) {
    let Some(root) = map.get_source_root().filter(|root| !root.is_empty()) else {
        return;
    };
    // A query or fragment of the root is not part of the source paths, as in
    // URL resolution.
    let root = root.split(['?', '#']).next().unwrap_or(root);
    // Remove only one slash, so that a root such as `webpack:///` keeps its
    // empty authority. A root such as `file://` has no path, so it keeps its
    // slashes, and the joining slash below starts the path.
    let root = if root.ends_with("://") {
        root
    } else {
        root.strip_suffix('/').unwrap_or(root)
    }
    .to_owned();
    map.set_source_root(None::<&str>);
    // A source that starts with `//` names its own host and takes the scheme
    // of the root, as in URL resolution.
    let scheme = Some(root.as_str())
        .filter(|root| is_absolute_url(root))
        .and_then(|root| root.split_once(':'))
        .map(|(scheme, _)| scheme);
    for index in 0..map.get_source_count() {
        let source = map.get_source(index).unwrap_or_default();
        let source = if is_absolute_url(source) {
            continue;
        } else if source.starts_with("//") {
            match scheme {
                Some(scheme) => format!("{scheme}:{source}"),
                None => continue,
            }
        } else {
            remove_dot_segments(&format!(
                "{root}/{}",
                source.strip_prefix('/').unwrap_or(source)
            ))
        };
        map.set_source(index, &source);
    }
}

/// Remove the `.` and `..` segments from the path of `url`, as URL resolution
/// does, without going above the scheme or authority of a URL or the root of
/// an absolute path.
fn remove_dot_segments(url: &str) -> String {
    // Keep the query and fragment as they are.
    let (url, suffix) = url.split_at(url.find(['?', '#']).unwrap_or(url.len()));
    // The authority follows `scheme://` or a leading `//`. Without an
    // authority, as in `file:/src`, the path follows the scheme.
    let scheme_end = is_absolute_url(url)
        .then(|| url.find(':'))
        .flatten()
        .map(|colon| colon + 1);
    let authority_start = match scheme_end {
        Some(end) if url[end..].starts_with("//") => Some(end + 2),
        Some(_) => None,
        None => url.starts_with("//").then_some(2),
    };
    let mut path_start = authority_start.map_or(scheme_end.unwrap_or(0), |start| {
        url[start..]
            .find('/')
            .map_or(url.len(), |slash| start + slash)
    });
    // A Windows drive, as in `C:/src` or `file:///C:/src`, is part of the
    // root, which `..` does not go above.
    let drive_start = path_start + usize::from(url[path_start..].starts_with('/'));
    let drive = url.as_bytes().get(drive_start..drive_start + 2);
    if drive.is_some_and(|drive| drive[0].is_ascii_alphabetic() && drive[1] == b':')
        && matches!(url.as_bytes().get(drive_start + 2), None | Some(b'/'))
    {
        path_start = drive_start + 2;
    }
    let (prefix, path) = url.split_at(path_start);
    let is_absolute = path.starts_with('/') || !prefix.is_empty();
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "." => {}
            // An empty first segment is the root of an absolute path; other
            // empty segments, as in `a//b`, are segments that `..` removes.
            ".." => match segments.last() {
                Some(&last) if last != ".." && (!last.is_empty() || segments.len() > 1) => {
                    segments.pop();
                }
                _ if !is_absolute => segments.push(".."),
                _ => {}
            },
            _ => segments.push(segment),
        }
    }
    format!("{prefix}{}{suffix}", segments.join("/"))
}

/// Whether `source` starts with a URL scheme and `:`, as in `https://`,
/// `webpack:///`, or `blob:`. A one-letter scheme is a Windows drive letter.
fn is_absolute_url(source: &str) -> bool {
    source.split_once(':').is_some_and(|(scheme, _)| {
        let mut chars = scheme.chars();
        scheme.len() > 1
            && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Value of each Base64 digit, indexed by its byte.
const BASE64_VALUES: [u8; 256] = {
    let mut values = [0; 256];
    let mut i = 0;
    while i < BASE64.len() {
        values[BASE64[i] as usize] = i as u8;
        i += 1;
    }
    values
};

/// Whether `mappings` has only Base64 VLQ digits, `,`, and `;`, and no VLQ
/// value for negative zero. `sourcemap` decodes other characters as digits,
/// and decodes negative zero, which ECMA-426 decodes as the smallest 32-bit
/// value, as zero.
fn is_valid_mappings(mappings: &str) -> bool {
    let mut value = 0u64;
    let mut shift = 0;
    for byte in mappings.bytes() {
        if matches!(byte, b',' | b';') {
            value = 0;
            shift = 0;
            continue;
        }
        if !(byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/')) {
            return false;
        }
        let digit = u64::from(BASE64_VALUES[byte as usize]);
        if shift < 64 {
            value |= (digit & 31) << shift;
        }
        if digit & 32 == 0 {
            if value == 1 {
                return false;
            }
            value = 0;
            shift = 0;
        } else {
            shift += 5;
        }
    }
    true
}

struct Segment {
    line: u32,
    column: u32,
    original: Option<Original>,
}

struct Original {
    line: u32,
    column: u32,
    name: Option<u32>,
}

/// Iterator over the segments of generated `mappings`.
struct Segments<'a> {
    bytes: &'a [u8],
    position: usize,
    line: u32,
    column: i64,
    source: i64,
    original_line: i64,
    original_column: i64,
    name: i64,
}

impl<'a> Segments<'a> {
    fn new(mappings: &'a str) -> Self {
        Self {
            bytes: mappings.as_bytes(),
            position: 0,
            line: 0,
            column: 0,
            source: 0,
            original_line: 0,
            original_column: 0,
            name: 0,
        }
    }

    fn at_field(&self) -> bool {
        matches!(self.bytes.get(self.position), Some(byte) if !matches!(byte, b',' | b';'))
    }

    fn read_vlq(&mut self) -> i64 {
        let mut value = 0;
        let mut shift = 0;
        while let Some(&byte) = self.bytes.get(self.position) {
            self.position += 1;
            let digit = i64::from(BASE64_VALUES[byte as usize]);
            value |= (digit & 31) << shift;
            if digit & 32 == 0 {
                break;
            }
            shift += 5;
        }
        if value & 1 == 0 {
            value >> 1
        } else {
            -(value >> 1)
        }
    }
}

impl Iterator for Segments<'_> {
    type Item = Segment;

    fn next(&mut self) -> Option<Segment> {
        loop {
            match self.bytes.get(self.position)? {
                b';' => {
                    self.position += 1;
                    self.line += 1;
                    self.column = 0;
                }
                b',' => self.position += 1,
                _ => break,
            }
        }

        self.column += self.read_vlq();
        let mut segment = Segment {
            line: self.line,
            column: self.column as u32,
            original: None,
        };
        if self.at_field() {
            self.source += self.read_vlq();
            self.original_line += self.read_vlq();
            self.original_column += self.read_vlq();
            let name = self.at_field().then(|| {
                self.name += self.read_vlq();
                self.name as u32
            });
            // Generated maps have a single source: the processed source.
            debug_assert_eq!(self.source, 0);
            segment.original = Some(Original {
                line: self.original_line as u32,
                column: self.original_column as u32,
                name,
            });
        }
        Some(segment)
    }
}

/// Source, original line, original column, and name of a mapped segment.
type MappedSegment = (u32, u32, u32, Option<u32>);

/// Encoder of `mappings` from segments in generated order.
#[derive(Default)]
struct MappingsEncoder {
    mappings: String,
    line: u32,
    /// Last written segment: `None` before the first one, `Some(None)` for an
    /// unmapped segment, and the original position and name otherwise.
    previous: Option<Option<MappedSegment>>,
    column: u32,
    source: u32,
    original_line: u32,
    original_column: u32,
    name: u32,
}

impl MappingsEncoder {
    fn push(
        &mut self,
        line: u32,
        column: u32,
        source: u32,
        original_line: u32,
        original_column: u32,
        name: Option<u32>,
    ) {
        // Skip the segment when the previous segment already maps this position.
        if !self.start_segment(line, Some((source, original_line, original_column, name))) {
            return;
        }
        self.push_delta(column, self.column);
        self.push_delta(source, self.source);
        self.push_delta(original_line, self.original_line);
        self.push_delta(original_column, self.original_column);
        self.column = column;
        self.source = source;
        self.original_line = original_line;
        self.original_column = original_column;
        if let Some(name) = name {
            self.push_delta(name, self.name);
            self.name = name;
        }
    }

    /// Push a segment without an original position, which ends the previous
    /// mapping.
    fn push_unmapped(&mut self, line: u32, column: u32) {
        // `start_segment` skips the segment where nothing is mapped before
        // it: after another unmapped segment, or at the start of a line that
        // follows an unmapped segment or nothing.
        if !self.start_segment(line, None) {
            return;
        }
        self.push_delta(column, self.column);
        self.column = column;
    }

    /// Record `current` as the previous segment on `line`, and write the
    /// separator before it. Return whether to write the segment.
    fn start_segment(&mut self, line: u32, current: Option<MappedSegment>) -> bool {
        let previous = if line == self.line {
            self.previous
        } else {
            None
        };
        let write = match previous {
            Some(previous) => previous != current,
            // At the start of a line, write an unmapped segment only after a
            // mapped one: consumers such as Chrome DevTools look up the
            // previous segment across lines.
            None => current.is_some() || matches!(self.previous, Some(Some(_))),
        };
        if !write {
            return false;
        }
        if line == self.line {
            if previous.is_some() {
                self.mappings.push(',');
            }
        } else {
            for _ in self.line..line {
                self.mappings.push(';');
            }
            self.line = line;
            self.column = 0;
        }
        self.previous = Some(current);
        true
    }

    fn push_delta(&mut self, value: u32, previous: u32) {
        let delta = i64::from(value) - i64::from(previous);
        let mut vlq = if delta < 0 {
            ((-delta) << 1) | 1
        } else {
            delta << 1
        };
        loop {
            let mut digit = vlq & 31;
            vlq >>= 5;
            if vlq != 0 {
                digit |= 32;
            }
            self.mappings.push(BASE64[digit as usize] as char);
            if vlq == 0 {
                break;
            }
        }
    }
}

#[cfg(all(test, feature = "js_minifier", feature = "js_transformer_v1"))]
mod tests {
    use super::*;
    use crate::js::{
        JsMinifyApiOptions, JsTransformApiOptions, generator::JsGeneratorConfig,
        minifier::minify_js, transformer::transform_js_v1,
    };

    const SOURCE: &str = "export const answer: number = 42";

    fn compile_typescript() -> JsOutput {
        let options = JsTransformApiOptions {
            filename: Some("a.ts".into()),
            source_map: Some(true),
            ..JsTransformApiOptions::default()
        };
        transform_js_v1(SOURCE, options)
    }

    fn minify(source: &str, input_source_map: &str) -> JsOutput {
        let options = JsMinifyApiOptions {
            source_map: Some(true),
            input_source_map: Some(input_source_map.into()),
            generator: Some(JsGeneratorConfig {
                minify: Some(true),
                ..JsGeneratorConfig::default()
            }),
            ..JsMinifyApiOptions::default()
        };
        minify_js(source, options)
    }

    fn transform(source: &str, input_source_map: &str) -> JsOutput {
        let options = JsTransformApiOptions {
            source_map: Some(true),
            input_source_map: Some(input_source_map.into()),
            ..JsTransformApiOptions::default()
        };
        transform_js_v1(source, options)
    }

    /// Return the original line and column of the first `needle` in the ASCII
    /// output code, or `None` when it has no original position.
    fn original_position(output: &JsOutput, needle: &str) -> Option<(u32, u32)> {
        let offset = output.code.find(needle).unwrap();
        let line = output.code[..offset].matches('\n').count() as u32;
        let column = (offset - output.code[..offset].rfind('\n').map_or(0, |i| i + 1)) as u32;
        let json = output.map.as_ref().unwrap().to_json_string(None);
        let map = sourcemap::SourceMap::from_slice(json.as_bytes()).unwrap();
        // Look up across lines, as Chrome DevTools does.
        let token = map.lookup_token(line, column)?;
        assert_eq!(token.get_dst(), (line, column));
        token.has_source().then(|| token.get_src())
    }

    fn assert_original(output: &JsOutput) {
        let map = output.map.as_ref().unwrap();
        assert!(output.diagnostics.is_empty());
        assert_eq!(map.sources, ["a.ts"]);
        assert_eq!(output.sources_content, Some(vec![Some(SOURCE.into())]));
        assert_eq!(original_position(output, "42"), Some((0, 30)));
    }

    /// Assert that an invalid input source map gave a warning and the map to
    /// the processed source.
    fn assert_direct(output: JsOutput) {
        assert_eq!(output.diagnostics.len(), 1);
        assert_eq!(output.diagnostics[0].severity, Severity::Warning);
        assert_eq!(output.map.unwrap().sources, ["input.js"]);
        assert_eq!(output.sources_content, None);
    }

    #[test]
    fn input_source_map() {
        let compiled = compile_typescript();
        let input_map = compiled.map.as_ref().unwrap().to_json_string(Some(SOURCE));

        assert_original(&minify(&compiled.code, &input_map));

        assert_original(&transform(&compiled.code, &input_map));

        let index_map = format!(
            r#"{{"version":3,"sections":[{{"offset":{{"line":0,"column":0}},"map":{input_map}}}]}}"#
        );
        assert_original(&minify(&compiled.code, &index_map));

        let rooted_map = input_map.replace(
            r#""sources":["a.ts"]"#,
            r#""sourceRoot":"https://example.com/","sources":["/a.ts"]"#,
        );
        let rooted = minify(&compiled.code, &rooted_map);
        assert_eq!(rooted.map.unwrap().sources, ["https://example.com/a.ts"]);

        let rooted_map = input_map.replace(
            r#""sources":["a.ts"]"#,
            r#""sourceRoot":"src","sources":["a.ts?url=https://example.com/b.png"]"#,
        );
        let rooted = minify(&compiled.code, &rooted_map);
        assert_eq!(
            rooted.map.unwrap().sources,
            ["src/a.ts?url=https://example.com/b.png"]
        );

        let rooted_map = input_map.replace(
            r#""sources":["a.ts"]"#,
            r#""sourceRoot":"src","sources":["blob:https://example.com/a"]"#,
        );
        let rooted = minify(&compiled.code, &rooted_map);
        assert_eq!(rooted.map.unwrap().sources, ["blob:https://example.com/a"]);

        let rooted_map =
            input_map.replace(r#""sources":"#, r#""sourceRoot":"webpack:///","sources":"#);
        let rooted = minify(&compiled.code, &rooted_map);
        assert_eq!(rooted.map.unwrap().sources, ["webpack:///a.ts"]);

        let rooted_map = input_map.replace(
            r#""sources":["a.ts"]"#,
            r#""sourceRoot":"file:///C:/src//","sources":["../../../lib/a.ts"]"#,
        );
        let rooted = minify(&compiled.code, &rooted_map);
        assert_eq!(rooted.map.unwrap().sources, ["file:///C:/lib/a.ts"]);

        let rooted_map = input_map.replace(
            r#""sources":["a.ts"]"#,
            r#""sourceRoot":"src","sources":["../lib/./a.ts"]"#,
        );
        let rooted = minify(&compiled.code, &rooted_map);
        assert_eq!(rooted.map.unwrap().sources, ["lib/a.ts"]);

        let rooted_map = input_map.replace(
            r#""sources":["a.ts"]"#,
            r#""sourceRoot":"//cdn.example/assets/","sources":["../../a.ts?from=x/../y"]"#,
        );
        let rooted = minify(&compiled.code, &rooted_map);
        assert_eq!(
            rooted.map.unwrap().sources,
            ["//cdn.example/a.ts?from=x/../y"]
        );

        let rooted_map = input_map.replace(
            r#""sources":["a.ts"]"#,
            r#""sourceRoot":"https://cdn.example/src/?v=42","sources":["a.ts"]"#,
        );
        let rooted = minify(&compiled.code, &rooted_map);
        assert_eq!(
            rooted.map.unwrap().sources,
            ["https://cdn.example/src/a.ts"]
        );

        let rooted_map = input_map.replace(
            r#""sources":["a.ts"]"#,
            r#""sourceRoot":"https://app.example/assets/","sources":["//cdn.example/a.ts"]"#,
        );
        let rooted = minify(&compiled.code, &rooted_map);
        assert_eq!(rooted.map.unwrap().sources, ["https://cdn.example/a.ts"]);

        let rooted_map = input_map.replace(
            r#""sources":["a.ts"]"#,
            r#""sourceRoot":"file://","sources":["/src/a.ts"]"#,
        );
        let rooted = minify(&compiled.code, &rooted_map);
        assert_eq!(rooted.map.unwrap().sources, ["file:///src/a.ts"]);

        let rooted_map = input_map.replace(
            r#""sources":["a.ts"]"#,
            r#""sourceRoot":"file:/src/","sources":["../../a.ts"]"#,
        );
        let rooted = minify(&compiled.code, &rooted_map);
        assert_eq!(rooted.map.unwrap().sources, ["file:/a.ts"]);

        // The second section starts at `helper();`, but its first segment is
        // at `bar();`.
        let sections = r#"{"version":3,"sections":[{"offset":{"line":0,"column":0},"map":{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA"}},{"offset":{"line":0,"column":6},"map":{"version":3,"sources":["b.ts"],"names":[],"mappings":"SAAA"}}]}"#;
        let output = minify("foo();helper();bar();", sections);
        assert_eq!(output.map.as_ref().unwrap().sources, ["a.ts", "b.ts"]);
        assert_eq!(original_position(&output, "helper"), None);
        assert_eq!(original_position(&output, "bar"), Some((0, 0)));

        // Nested offsets past `u32::MAX` do not overflow.
        let far = r#"{"version":3,"sections":[{"offset":{"line":4294967295,"column":0},"map":{"version":3,"sections":[{"offset":{"line":4294967295,"column":0},"map":{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA"}}]}}]}"#;
        assert_eq!(original_position(&minify("foo();", far), "foo"), None);

        // An index map can contain index maps.
        let nested = r#"{"version":3,"sections":[{"offset":{"line":0,"column":0},"map":{"version":3,"sections":[{"offset":{"line":0,"column":0},"map":{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA"}},{"offset":{"line":0,"column":6},"map":{"version":3,"sources":["b.ts"],"names":[],"mappings":"AAAA"}}]}}]}"#;
        let output = minify("foo();bar();", nested);
        assert_eq!(output.map.as_ref().unwrap().sources, ["a.ts", "b.ts"]);
        assert_eq!(original_position(&output, "bar"), Some((0, 0)));

        // `ignoreList` follows the sources to their composed indexes.
        let ignored = r#"{"version":3,"sources":["a.ts","b.ts"],"names":[],"mappings":"AAAA,MCAA","ignoreList":[1]}"#;
        let output = minify("foo();bar();", ignored);
        assert_eq!(output.map.unwrap().sources, ["a.ts", "b.ts"]);
        assert_eq!(output.ignore_list, [1]);

        // The deprecated `x_google_ignoreList` is used when `ignoreList` is absent.
        let google = r#"{"version":3,"sources":["a.ts","b.ts"],"names":[],"mappings":"AAAA,MCAA","x_google_ignoreList":[1]}"#;
        assert_eq!(minify("foo();bar();", google).ignore_list, [1]);

        let google = r#"{"version":3,"sources":["a.ts","b.ts"],"names":[],"mappings":"AAAA,MCAA","ignoreList":null,"x_google_ignoreList":[1]}"#;
        assert_eq!(minify("foo();bar();", google).ignore_list, [1]);

        // The nested index map starts at `helper();`, but its first section
        // starts at `bar();`.
        let nested_gap = r#"{"version":3,"sections":[{"offset":{"line":0,"column":0},"map":{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA"}},{"offset":{"line":0,"column":6},"map":{"version":3,"sections":[{"offset":{"line":0,"column":9},"map":{"version":3,"sources":["b.ts"],"names":[],"mappings":"AAAA"}}]}}]}"#;
        let output = minify("foo();helper();bar();", nested_gap);
        assert_eq!(original_position(&output, "helper"), None);
        assert_eq!(original_position(&output, "bar"), Some((0, 0)));

        // The nested section at `baz();` is cut by the next outer section at
        // `bar();`.
        let nested_overlap = r#"{"version":3,"sections":[{"offset":{"line":0,"column":0},"map":{"version":3,"sections":[{"offset":{"line":0,"column":0},"map":{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA"}},{"offset":{"line":0,"column":12},"map":{"version":3,"sources":["old.ts"],"names":[],"mappings":"AAAA"}}]}},{"offset":{"line":0,"column":6},"map":{"version":3,"sources":["b.ts"],"names":[],"mappings":"AAAA,MAAA"}}]}"#;
        let output = minify("foo();bar();baz();", nested_overlap);
        assert_eq!(output.map.as_ref().unwrap().sources, ["a.ts", "b.ts"]);

        // Sections with the same source name keep their own contents.
        let sections = r#"{"version":3,"sections":[{"offset":{"line":0,"column":0},"map":{"version":3,"sources":["a.ts"],"sourcesContent":["foo();"],"names":[],"mappings":"AAAA"}},{"offset":{"line":0,"column":6},"map":{"version":3,"sources":["a.ts"],"sourcesContent":["bar();"],"names":[],"mappings":"AAAA"}}]}"#;
        let output = minify("foo();bar();", sections);
        assert_eq!(output.map.unwrap().sources, ["a.ts", "a.ts"]);
        assert_eq!(
            output.sources_content,
            Some(vec![Some("foo();".into()), Some("bar();".into())])
        );

        // `helper();` has no original position in the input map.
        let unmapped = r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA,M,SACA"}"#;
        let output = minify("foo();helper();bar();", unmapped);
        assert_eq!(original_position(&output, "foo"), Some((0, 0)));
        assert_eq!(original_position(&output, "helper"), None);
        assert_eq!(original_position(&output, "bar"), Some((1, 0)));

        // The first of two segments at the same position wins.
        let duplicate = r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA,AACA"}"#;
        let output = minify("foo();", duplicate);
        assert_eq!(original_position(&output, "foo"), Some((0, 0)));

        // The range mapping of the first line does not cover the second line.
        let range =
            r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":"EAAA;","rangeMappings":"B"}"#;
        let output = transform("  foo();\nhelper();", range);
        assert_eq!(original_position(&output, "helper"), None);

        // Decoded range mappings do not block composition.
        let range = r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA","rangeMappings":[[0]]}"#;
        assert_eq!(minify("foo();", range).map.unwrap().sources, ["a.ts"]);

        // The unmapped `helper();` starts a line of the output.
        let unmapped_start =
            r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA;A;AACA"}"#;
        let output = transform("foo();\nhelper();\nbar();", unmapped_start);
        assert_eq!(original_position(&output, "helper"), None);

        // `helper();` is on a line without segments in the input map.
        let unmapped_line =
            r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA;;AACA"}"#;
        let output = minify("foo();\nhelper();\nbar();", unmapped_line);
        assert_eq!(original_position(&output, "helper"), None);
        assert_eq!(original_position(&output, "bar"), Some((1, 0)));

        // The transform prints each statement on its own line.
        let output = transform("foo();helper();bar();", unmapped);
        assert_eq!(original_position(&output, "foo"), Some((0, 0)));
        assert_eq!(original_position(&output, "helper"), None);
        assert_eq!(original_position(&output, "bar"), Some((1, 0)));

        // Metro fields with `null` entries do not block composition.
        let metro = r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA","x_facebook_sources":[[null]]}"#;
        assert_eq!(minify("foo();", metro).map.unwrap().sources, ["a.ts"]);

        let metro = r#"{"version":3,"sections":[{"offset":{"line":0,"column":0},"map":{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA"}}],"x_facebook_offsets":[0,null,1],"x_metro_module_paths":["a.ts",null,"b.ts"]}"#;
        assert_eq!(minify("foo();", metro).map.unwrap().sources, ["a.ts"]);

        // A debug ID that is not a UUID does not block composition.
        let debug_id = r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA","debugId":"git-abc1234"}"#;
        assert_eq!(minify("foo();", debug_id).map.unwrap().sources, ["a.ts"]);

        // The input map names the renamed `a` as `answer`.
        let named = r#"{"version":3,"sources":["a.ts"],"names":["answer"],"mappings":"AAAAA"}"#;
        assert_eq!(minify("a();", named).map.unwrap().names, ["answer"]);

        // A `)]}'` line before the map is removed.
        let prefixed =
            ")]}'\n{\"version\":3,\"sources\":[\"a.ts\"],\"names\":[],\"mappings\":\"AAAA\"}";
        assert_eq!(minify("foo();", prefixed).map.unwrap().sources, ["a.ts"]);

        assert_direct(minify(&compiled.code, "{"));

        assert_direct(minify(&compiled.code, "{}"));

        let invalid = r#"{"version":3,"sources":["a.ts"]}"#;
        assert_direct(minify(&compiled.code, invalid));

        let invalid = r#"{"version":3,"names":[],"mappings":""}"#;
        assert_direct(minify(&compiled.code, invalid));

        let invalid = r#"{"version":3,"sections":[{"offset":{"line":0,"column":0},"map":{}}]}"#;
        assert_direct(minify(&compiled.code, invalid));

        let invalid = r#"{"version":3,"sources":["a.ts"],"names":[null],"mappings":"AAAAA"}"#;
        assert_direct(minify(&compiled.code, invalid));

        let invalid = r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAD"}"#;
        assert_direct(minify(&compiled.code, invalid));

        let invalid = r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAgC,MAA B"}"#;
        assert_direct(minify(&compiled.code, invalid));

        let invalid = r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAB"}"#;
        assert_direct(minify(&compiled.code, invalid));

        let invalid = r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":"DAAA"}"#;
        assert_direct(minify(&compiled.code, invalid));

        let invalid = r#"{"version":3,"sources":["a.ts"],"names":[],"mappings":"AAAA;AAAD"}"#;
        assert_direct(minify(&compiled.code, invalid));
    }
}
