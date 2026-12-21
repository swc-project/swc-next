//! Normalization of individual CSS tokens. Keep source slices on the common
//! path and do not round-trip numbers through a floating point representation.

use swc_next_formatter_core::Writer;

pub(super) fn lowercase<'a>(w: &mut Writer<'a>, text: &'a str) {
    if text.as_bytes().iter().any(u8::is_ascii_uppercase) && !text.contains('\\') {
        // Most property names, pseudos and colors fit in a short token.
        let mut buf = [0; 64];
        if let Some(dst) = buf.get_mut(..text.len()) {
            dst.copy_from_slice(text.as_bytes());
            dst.make_ascii_lowercase();
            w.text_copied(str::from_utf8(dst).unwrap());
        } else {
            w.text(text.to_ascii_lowercase());
        }
    } else {
        w.text(text);
    }
}

pub(super) fn string<'a>(w: &mut Writer<'a>, text: &'a str, single: bool) {
    let old = text.as_bytes()[0];
    let inner = &text[1..text.len() - 1];
    let mut balance = 0isize;
    for b in inner.bytes() {
        match b {
            b'"' => balance += 1,
            b'\'' => balance -= 1,
            _ => {}
        }
    }
    let (new, quote) = if balance > 0 || (balance == 0 && single) {
        (b'\'', "'")
    } else {
        (b'"', "\"")
    };
    if old == new {
        w.literal_text(text);
        return;
    }
    w.text(quote);
    let mut start = 0;
    let mut escaped = false;
    for (i, b) in inner.bytes().enumerate() {
        if escaped {
            if b == old {
                w.literal_text(&inner[start..i - 1]);
                start = i;
            }
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if b == new {
            w.literal_text(&inner[start..i]);
            w.text("\\");
            start = i;
        }
    }
    w.literal_text(&inner[start..]);
    w.text(quote);
}

pub(super) fn number<'a>(w: &mut Writer<'a>, text: &'a str, preserve_unit: bool) {
    let sign = usize::from(text.starts_with(['-', '+']));
    let bytes = text.as_bytes();
    let mut end = sign;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    let fraction = bytes.get(end) == Some(&b'.');
    if fraction {
        end += 1;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
    }
    let mut mantissa = &text[..end];
    let leading_dot = bytes[sign] == b'.';
    let exponent = matches!(
        &bytes[end..],
        [b'e' | b'E', b'0'..=b'9', ..] | [b'e' | b'E', b'+' | b'-', b'0'..=b'9', ..]
    );
    let unit = &text[end..];
    if !leading_dot
        && !exponent
        && (!fraction || !mantissa.ends_with(['0', '.']))
        && (preserve_unit
            || (!matches!(unit, "q" | "hz" | "khz")
                && !unit.as_bytes().iter().any(u8::is_ascii_uppercase)))
    {
        w.text(text);
        return;
    }
    if leading_dot {
        w.text(&text[..sign]);
        w.text("0");
        mantissa = &mantissa[sign..];
    }
    if fraction {
        mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
    }
    w.text(mantissa);
    if exponent {
        let negative = bytes[end + 1] == b'-';
        end += 1 + usize::from(matches!(bytes[end + 1], b'+' | b'-'));
        let start = end;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        let digits = text[start..end].trim_start_matches('0');
        if !digits.is_empty() {
            w.text(if negative { "e-" } else { "e" });
            w.text(digits);
        }
    }
    let suffix = &text[end..];
    const UNITS: &[&str] = &[
        "em", "rem", "ex", "rex", "cap", "rcap", "ch", "rch", "ic", "ric", "lh", "rlh", "vh", "vw",
        "vi", "vb", "vmin", "vmax", "cm", "mm", "Q", "in", "pt", "pc", "px", "deg", "grad", "rad",
        "turn", "s", "ms", "Hz", "kHz", "dpi", "dpcm", "dppx", "x", "fr",
    ];
    if preserve_unit {
        w.text(suffix);
    } else if !suffix.is_empty() {
        w.text(
            UNITS
                .iter()
                .copied()
                .find(|s| suffix.eq_ignore_ascii_case(s))
                .unwrap_or(suffix),
        );
    }
}

pub(super) fn hash<'a>(w: &mut Writer<'a>, token: &'a str) {
    if matches!(token.len(), 4 | 5 | 7 | 9) && token[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        lowercase(w, token);
    } else {
        w.text(token);
    }
}
