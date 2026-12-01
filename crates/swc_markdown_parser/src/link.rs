//! Link grammar shared by inline links and block reference definitions.

use swc_next_simd::memchr::AsciiByteSet;

use crate::Span;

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

pub(super) fn destination(bytes: &[u8], start: usize) -> Result<Span, usize> {
    if bytes.get(start) == Some(&b'<') {
        let end = delimited_end(bytes, start + 1, b'>')?;
        return Ok(Span::new(start, end));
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
    (depth == 0).then(|| Span::new(start, pos)).ok_or(pos)
}

fn following_title(bytes: &[u8], destination_end: usize) -> Result<(usize, Option<Span>), usize> {
    let mut pos = skip_space(bytes, destination_end);
    let mut title = None;
    if pos != destination_end
        && let Some(close) = bytes.get(pos).copied().and_then(title_closer)
    {
        let end = delimited_end(bytes, pos + 1, close)?;
        title = Some(Span::new(pos, end));
        pos = skip_space(bytes, end);
    }
    Ok((pos, title))
}

/// Read the destination and optional title following a label. An inline target
/// must have its closing parenthesis. A definition can end at either field.
pub fn link_suffix_fields(suffix: &str) -> Option<(Span, Option<Span>)> {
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
            let title = following_title(bytes, destination.end)
                .ok()
                .and_then(|(_, title)| title);
            Some((destination, title))
        }
        _ => None,
    }
}

pub(super) fn inline_target(
    bytes: &[u8],
    start: usize,
) -> Result<(usize, Span, Option<Span>), usize> {
    let destination = destination(bytes, skip_space(bytes, start))?;
    let (pos, title) = following_title(bytes, destination.end)?;
    (bytes.get(pos) == Some(&b')'))
        .then_some((pos + 1, destination, title))
        .ok_or(pos)
}
