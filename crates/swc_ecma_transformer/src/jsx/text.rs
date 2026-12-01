use std::borrow::Cow;

use memchr::{memchr, memchr_iter, memchr3};
use swc_next_allocator::wtf8::{Wtf8, Wtf8Buf};

pub(super) fn normalize_jsx_text(text: &Wtf8) -> Option<Cow<'_, Wtf8>> {
    let bytes = text.as_bytes();
    if memchr3(b'\r', b'\n', b'\t', bytes).is_none() {
        return (!text.is_empty()).then_some(Cow::Borrowed(text));
    }

    let mut lines = bytes.split(|byte| matches!(byte, b'\r' | b'\n')).peekable();
    let mut offset = 0;
    let mut normalized = Wtf8Buf::new();
    while let Some(line) = lines.next() {
        let start = if offset == 0 {
            0
        } else {
            line.iter()
                .position(|byte| !matches!(byte, b' ' | b'\t'))
                .unwrap_or(line.len())
        };
        let end = if lines.peek().is_some() {
            line.iter()
                .rposition(|byte| !matches!(byte, b' ' | b'\t'))
                .map_or(0, |index| index + 1)
        } else {
            line.len()
        };
        if start < end {
            if normalized.is_empty() {
                normalized.reserve(text.len());
            } else {
                normalized.push_char(' ');
            }
            let mut run_start = start;
            for tab in memchr_iter(b'\t', &line[start..end]) {
                let tab = start + tab;
                normalized.push_wtf8(text.slice(offset + run_start, offset + tab));
                normalized.push_char(' ');
                run_start = tab + 1;
            }
            normalized.push_wtf8(text.slice(offset + run_start, offset + end));
        }
        offset += line.len() + 1;
    }
    (!normalized.is_empty()).then_some(Cow::Owned(normalized))
}

pub(super) fn normalize_attribute_value(text: &Wtf8) -> Wtf8Buf {
    let mut output = Wtf8Buf::with_capacity(text.len());
    let mut remainder = text;
    while let Some(start) = memchr(b'\n', remainder.as_bytes()) {
        output.push_wtf8(remainder.slice_to(start));
        let after = remainder.slice_from(start + 1);
        let mut whitespace_bytes = 0;
        for code_point in after.code_points() {
            // Match JavaScript's `\s`: exclude NEL and include BOM.
            let Some(character) = code_point.to_char().filter(|&character| {
                (character.is_whitespace() && character != '\u{0085}') || character == '\u{feff}'
            }) else {
                break;
            };
            whitespace_bytes += character.len_utf8();
        }
        output.push_char(if whitespace_bytes == 0 { '\n' } else { ' ' });
        remainder = after.slice_from(whitespace_bytes);
    }
    output.push_wtf8(remainder);
    output
}

#[cfg(test)]
mod tests {
    use super::{Wtf8, normalize_jsx_text};

    #[test]
    fn text() {
        let text = normalize_jsx_text(Wtf8::from_str(" hello ")).unwrap();
        assert_eq!(text.as_str(), Some(" hello "));

        let text = normalize_jsx_text(Wtf8::from_str("\n  hello\n  world\n")).unwrap();
        assert_eq!(text.as_str(), Some("hello world"));

        let text = normalize_jsx_text(Wtf8::from_str("\n  \n"));
        assert_eq!(text, None);
    }
}
