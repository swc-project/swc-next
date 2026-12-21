//! Keep parser offsets in the original stream. Treat CRLF, CR and LF as
//! single breaks when reading scalar content and spacing between nodes.

use memchr::{memchr2, memrchr2};

pub(super) fn last_line_start(text: &str) -> usize {
    memrchr2(b'\r', b'\n', text.as_bytes()).map_or(0, |i| i + 1)
}

pub(super) fn strip_line_break(text: &str) -> &str {
    text.strip_suffix("\r\n")
        .or_else(|| text.strip_suffix(['\r', '\n']))
        .unwrap_or(text)
}

fn after_break(text: &str) -> &str {
    text.strip_prefix("\r\n").unwrap_or(&text[1..])
}

pub(super) fn starts_with_blank_line(text: &str) -> bool {
    text.starts_with(['\r', '\n']) && after_break(text).starts_with(['\r', '\n'])
}

// Like split('\n') on normalized text, including the last empty line.
pub(super) fn split_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = Some(text);
    std::iter::from_fn(move || {
        let text = rest.take()?;
        let Some(end) = memchr2(b'\r', b'\n', text.as_bytes()) else {
            return Some(text);
        };
        rest = Some(after_break(&text[end..]));
        Some(&text[..end])
    })
}
