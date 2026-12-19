//! Link grammar shared by inline links and block reference definitions.

use std::{borrow::Cow, range::Range};

use swc_next_simd::memchr::AsciiByteSet;

const LABEL_SPACE: [char; 4] = [' ', '\t', '\n', '\r'];
const MAX_LABEL_CHARS: usize = 999;
pub(super) const MAX_LABEL_BYTES: usize = MAX_LABEL_CHARS * char::MAX.len_utf8();

pub(super) enum LabelError {
    Blank,
    TooLong,
}

pub(super) fn check_label(label: &str) -> Result<(), LabelError> {
    // Byte length bounds the scalar count, so short labels only need the whitespace check.
    let has_text = if label.len() <= MAX_LABEL_CHARS {
        label.chars().any(|ch| !LABEL_SPACE.contains(&ch))
    } else {
        if label.len() > MAX_LABEL_BYTES {
            return Err(LabelError::TooLong);
        }
        let mut has_text = false;
        for (index, ch) in label.chars().enumerate() {
            if index == MAX_LABEL_CHARS {
                return Err(LabelError::TooLong);
            }
            has_text |= !LABEL_SPACE.contains(&ch);
        }
        has_text
    };
    has_text.then_some(()).ok_or(LabelError::Blank)
}

/// Already normalized ASCII labels can be looked up in the completed index directly.
pub(super) fn lookup_key(label: &str) -> Cow<'_, str> {
    if label
        .bytes()
        .all(|b| b.is_ascii_graphic() && !b.is_ascii_uppercase())
    {
        Cow::Borrowed(label)
    } else {
        Cow::Owned(identifier(label))
    }
}

pub(super) fn identifier(label: &str) -> String {
    let mut normalized = String::with_capacity(label.len());
    append_identifier(&mut normalized, label);
    normalized
}

pub(super) fn append_identifier(normalized: &mut String, label: &str) {
    let start = normalized.len();
    if label.bytes().all(|byte| matches!(byte, b'!'..=b'~')) {
        normalized.push_str(label);
        normalized[start..].make_ascii_lowercase();
        return;
    }
    for word in label.split(LABEL_SPACE).filter(|word| !word.is_empty()) {
        if normalized.len() != start {
            normalized.push(' ');
        }
        normalized.push_str(word);
    }
    if normalized[start..].is_ascii() {
        normalized[start..].make_ascii_lowercase();
    } else {
        // TODO: Use `str::to_casefold_unnormalized` once stable (rust-lang/rust#157000).
        let folded = unicase::UniCase::unicode(&normalized[start..]).to_folded_case();
        normalized.truncate(start);
        normalized.push_str(&folded);
    }
}

pub(super) fn skip_space(bytes: &[u8], mut pos: usize) -> usize {
    while matches!(bytes.get(pos), Some(b' ' | b'\t' | b'\n' | b'\r')) {
        pos += 1;
    }
    pos
}

pub(super) fn title_closer(opener: u8) -> Option<u8> {
    match opener {
        b'"' | b'\'' => Some(opener),
        b'(' => Some(b')'),
        _ => None,
    }
}

/// End offset of a possible reference title starting at byte zero.
pub fn link_title_end(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    delimited_end(bytes, 1, title_closer(*bytes.first()?)?).ok()
}

/// Scan an angle destination or a title. An error at the end of the input
/// allows a block definition to resume an unfinished title on the next line.
pub(super) fn delimited_end(bytes: &[u8], mut pos: usize, close: u8) -> Result<usize, usize> {
    while let Some(&byte) = bytes.get(pos) {
        match byte {
            b'\\' if escaped_punctuation(bytes, pos) => pos += 2,
            _ if byte == close => return Ok(pos + 1),
            b'<' | b'\n' | b'\r' if close == b'>' => return Err(pos),
            b'(' if close == b')' => return Err(pos),
            _ => pos += 1,
        }
    }
    Err(pos)
}

fn escaped_punctuation(bytes: &[u8], backslash: usize) -> bool {
    bytes
        .get(backslash + 1)
        .is_some_and(u8::is_ascii_punctuation)
}

pub(super) fn destination(bytes: &[u8], start: usize) -> Result<Range<usize>, usize> {
    if bytes.get(start) == Some(&b'<') {
        let end = delimited_end(bytes, start + 1, b'>')?;
        return Ok((start..end).into());
    }
    const DELIMITERS: AsciiByteSet = AsciiByteSet::new(b"\\()\x7f").with_range(0, b' ');
    let mut pos = start;
    let mut depth = 0;
    loop {
        let Some(offset) = DELIMITERS.find(&bytes[pos..]) else {
            pos = bytes.len();
            break;
        };
        pos += offset;
        match bytes[pos] {
            b'\\' => pos += usize::from(escaped_punctuation(bytes, pos)),
            b'(' => depth += 1,
            b')' if depth > 0 => depth -= 1,
            _ => break,
        }
        pos += 1;
    }
    (depth == 0).then(|| (start..pos).into()).ok_or(pos)
}

fn title_after_space(
    bytes: &[u8],
    after_space: usize,
) -> Result<(usize, Option<Range<usize>>), usize> {
    let start = skip_space(bytes, after_space);
    let Some(close) = bytes.get(start).copied().and_then(title_closer) else {
        return Ok((start, None));
    };
    let end = delimited_end(bytes, start + 1, close)?;
    Ok((skip_space(bytes, end), Some((start..end).into())))
}

/// Read the destination and optional title following a label. An inline target
/// must have its closing parenthesis. A definition can end at either field.
/// Both ranges index the supplied suffix, which can be normalized text.
pub fn link_suffix_fields(suffix: &str) -> Option<(Range<usize>, Option<Range<usize>>)> {
    let bytes = suffix.as_bytes();
    match bytes.first()? {
        b'(' => inline_target(bytes, 1)
            .ok()
            .map(|(_, destination, title)| (destination, title)),
        b':' => {
            let destination = destination(bytes, skip_space(bytes, 1)).ok()?;
            if destination.is_empty() {
                return None;
            }
            let title = match bytes.get(destination.end) {
                Some(b' ' | b'\t' | b'\n' | b'\r') => title_after_space(bytes, destination.end + 1)
                    .ok()
                    .and_then(|(_, title)| title),
                _ => None,
            };
            Some((destination, title))
        }
        _ => None,
    }
}

/// End of the target, destination and optional title in normalized inline text.
pub(super) type InlineTarget = (usize, Range<usize>, Option<Range<usize>>);

pub(super) fn inline_target(bytes: &[u8], start: usize) -> Result<InlineTarget, usize> {
    let destination = destination(bytes, skip_space(bytes, start))?;
    match bytes.get(destination.end) {
        Some(b')') => return Ok((destination.end + 1, destination, None)),
        Some(b' ' | b'\t' | b'\n' | b'\r') => {}
        _ => return Err(destination.end),
    }
    let (pos, title) = title_after_space(bytes, destination.end + 1)?;
    (bytes.get(pos) == Some(&b')'))
        .then_some((pos + 1, destination, title))
        .ok_or(pos)
}
