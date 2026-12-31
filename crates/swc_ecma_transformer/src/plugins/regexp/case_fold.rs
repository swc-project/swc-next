//! Case closure for the ASCII subset of regular expression atoms.

pub(super) fn letter(out: &mut String, letter: u8, unicode: bool) {
    out.push('[');
    out.push(letter.to_ascii_uppercase() as char);
    out.push(letter.to_ascii_lowercase() as char);
    if unicode {
        unicode_aliases(out, letter, letter);
    }
    out.push(']');
}

/// Extend a union of ASCII letters, same-case ranges, digits and underscores.
/// Nested sets, escape sequences and set operations require a full parser.
pub(super) fn class(body: &[u8], unicode: bool) -> Option<String> {
    let mut bytes = body.strip_prefix(b"^").unwrap_or(body);
    let mut extra = String::new();
    while let Some((&first, rest)) = bytes.split_first() {
        let last = if let [b'-', last, tail @ ..] = rest {
            bytes = tail;
            *last
        } else {
            bytes = rest;
            first
        };
        if first > last {
            return None;
        }
        match (first, last) {
            (b'0'..=b'9', b'0'..=b'9') | (b'_', b'_') => continue,
            (b'a'..=b'z', b'a'..=b'z') | (b'A'..=b'Z', b'A'..=b'Z') => {}
            _ => return None,
        }
        let opposite = |letter: u8| {
            if letter.is_ascii_uppercase() {
                letter.to_ascii_lowercase()
            } else {
                letter.to_ascii_uppercase()
            }
        };
        extra.push(opposite(first) as char);
        if last != first {
            extra.push('-');
            extra.push(opposite(last) as char);
        }
        if unicode {
            unicode_aliases(&mut extra, first, last);
        }
    }
    Some(extra)
}

// Only long s and the Kelvin sign fold to ASCII letters in Unicode mode.
fn unicode_aliases(out: &mut String, first: u8, last: u8) {
    let range = first.to_ascii_lowercase()..=last.to_ascii_lowercase();
    if range.contains(&b'k') {
        out.push_str(r"\u212A");
    }
    if range.contains(&b's') {
        out.push_str(r"\u017F");
    }
}
