use std::{borrow::Cow, ops::Range};

use serde_json::Value;
use swc_next_formatter::{FormatEdit, bridge::utf8_range};

use super::{OptionSet, SnapshotOptions};

/// UTF-16 selection metadata from a Prettier fixture, before its source is available.
#[derive(Clone, Copy, Default)]
pub(super) struct FixtureRange {
    start: Option<usize>,
    end: Option<usize>,
}

impl FixtureRange {
    pub(super) fn take(options: &mut OptionSet) -> Result<Self, String> {
        fn offset(
            value: Option<Value>,
            name: &str,
            default: usize,
        ) -> Result<Option<usize>, String> {
            let Some(value) = value else { return Ok(None) };
            if value.is_null() {
                return Ok(Some(default));
            }
            let Some(index) = value.as_f64().filter(|index| index.fract() == 0.0) else {
                return Err(format!("invalid Prettier range offset {name}={value}"));
            };
            Ok(Some(if index < 0.0 { default } else { index as usize }))
        }
        let start = options.remove("rangeStart");
        let end = options.remove("rangeEnd");
        Ok(Self {
            start: offset(start, "rangeStart", 0)?,
            end: offset(end, "rangeEnd", usize::MAX)?,
        })
    }

    pub(super) fn with_markers(mut self, markers: Self, header: &mut SnapshotOptions) -> Self {
        for (key, marker, bound) in [
            ("rangeStart", markers.start, &mut self.start),
            ("rangeEnd", markers.end, &mut self.end),
        ] {
            if let Some(offset) = marker {
                *bound = Some(offset);
                header.insert(key.into(), offset.to_string());
            }
        }
        self
    }

    pub(super) fn byte_range(self, source: &str) -> Result<Option<Range<usize>>, String> {
        if self.start.is_none() && self.end.is_none() {
            return Ok(None);
        }
        let len = u32::try_from(source.encode_utf16().count())
            .map_err(|_| "fixture exceeds the UTF-16 offset limit")?;
        let in_bounds = |offset| u32::try_from(offset).ok().filter(|&offset| offset <= len);
        let start = self.start.and_then(in_bounds).unwrap_or(0);
        let end = self.end.and_then(in_bounds).unwrap_or(len);
        // Prettier treats a reversed selection as empty.
        utf8_range(source, start..end.max(start)).map(Some)
    }
}

/// Jest prints Infinity literally in snapshot headers and serializes it as null in titles.
/// Both null and an unbounded index use Prettier's default for that endpoint.
pub(super) fn bound_literal(key: &str, raw: &str) -> Option<Value> {
    if !matches!(key, "rangeStart" | "rangeEnd") {
        return None;
    }
    if raw == "Infinity" {
        return Some(Value::Null);
    }
    serde_json::from_str(raw).ok()
}

/// Prettier removes its placeholders before parsing and measures the options in UTF-16.
pub(super) fn extract_markers(source: &mut String) -> FixtureRange {
    let mut range = FixtureRange::default();
    let mut markers = [
        ("<<<PRETTIER_RANGE_START>>>", &mut range.start),
        ("<<<PRETTIER_RANGE_END>>>", &mut range.end),
    ]
    .map(|(marker, bound)| (source.find(marker), marker, bound));
    markers.sort_unstable_by_key(|(at, _, _)| *at);
    let mut removed = 0;
    for (at, marker, bound) in markers {
        let Some(at) = at else { continue };
        let at = at - removed;
        *bound = Some(source[..at].encode_utf16().count());
        source.replace_range(at..at + marker.len(), "");
        removed += marker.len();
    }
    range
}

/// Compare a complete file for both entry points, including the text outside an edit.
pub(super) fn format_selection<E, R: From<E>>(
    source: &str,
    range: Option<Range<usize>>,
    whole: impl FnOnce() -> Result<String, E>,
    selected: impl FnOnce(Range<usize>) -> Result<Option<FormatEdit>, R>,
) -> Result<String, R> {
    let Some(range) = range else {
        return whole().map_err(R::from);
    };
    let edit = selected(range)?;
    let mut output = source.to_owned();
    if let Some(edit) = edit {
        output.replace_range(edit.source_range, &edit.replacement);
    }
    Ok(output)
}

/// The upstream snapshot printer adds a gutter to headers/output and a numbered
/// code frame to the input when it shows a selection.
pub(super) fn strip_snapshot_gutter(block: &str) -> Cow<'_, str> {
    let Some((title, body)) = block.split_once('\n') else {
        return Cow::Borrowed(block);
    };
    let header = body.lines().next().unwrap_or_default();
    let Some((gutter, _)) = header.split_once(" ===") else {
        return Cow::Borrowed(block);
    };
    let mut lines = vec![title];
    for line in body.split('\n') {
        if let Some(body) = line.strip_prefix(gutter) {
            lines.push(body.strip_prefix(' ').unwrap_or(body));
        } else if let Some((number, body)) = line.split_once(" |") {
            // Only numbered lines carry input. A blank number column marks a caret annotation.
            if !number.trim_start_matches(['>', ' ']).is_empty() {
                lines.push(body.strip_prefix(' ').unwrap_or(body));
            }
        } else {
            lines.push(line);
        }
    }
    Cow::Owned(lines.join("\n"))
}
