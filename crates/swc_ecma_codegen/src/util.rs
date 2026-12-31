use swc_next_allocator::wtf8::Wtf8;
use swc_next_simd::prelude::*;

const HEX: &[u8; 16] = b"0123456789ABCDEF";

/// Before ES2019 these separators are only valid in a string as part of
/// a line continuation. Preserve escaped directives in their original form.
pub(crate) fn has_unescaped_line_separator(raw: &str) -> bool {
    raw.match_indices(['\u{2028}', '\u{2029}'])
        .any(|(index, _)| {
            raw.as_bytes()[..index]
                .iter()
                .rev()
                .take_while(|&&byte| byte == b'\\')
                .count()
                .is_multiple_of(2)
        })
}

const CLASS_ALWAYS: u8 = 1 << 0;
const CLASS_DOUBLE_QUOTE: u8 = 1 << 1;
const CLASS_SINGLE_QUOTE: u8 = 1 << 2;
const CLASS_BACKTICK: u8 = 1 << 3;
const CLASS_SLASH: u8 = 1 << 4;

const BYTE_CLASS: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let b = i as u8;
        let mut class = 0;
        if b < 0x20 || b >= 0x7f || b == b'\\' {
            class |= CLASS_ALWAYS;
        }
        if b == b'"' {
            class |= CLASS_DOUBLE_QUOTE;
        }
        if b == b'\'' {
            class |= CLASS_SINGLE_QUOTE;
        }
        if b == b'`' || b == b'$' {
            class |= CLASS_BACKTICK;
        }
        if b == b'/' {
            class |= CLASS_SLASH;
        }
        table[i] = class;
        i += 1;
    }
    table
};

pub(crate) fn push_code_point_escape(out: &mut Vec<u8>, code_point: u32) {
    out.extend_from_slice(b"\\u{");
    let mut shift = 28;
    while shift > 0 && code_point >> shift == 0 {
        shift -= 4;
    }
    loop {
        out.push(HEX[((code_point >> shift) & 15) as usize]);
        if shift == 0 {
            break;
        }
        shift -= 4;
    }
    out.push(b'}');
}

#[inline(always)]
fn clean_double_quote_mask<const INLINE_SCRIPT: bool>(bytes: u8x16) -> mask8x16 {
    let mut special = (bytes - u8x16::splat(0x20)).simd_gt(u8x16::splat(0x5e))
        | bytes.simd_eq(u8x16::splat(b'\\'))
        | bytes.simd_eq(u8x16::splat(b'"'));
    if INLINE_SCRIPT {
        // `</script` requires `<`, so checking `<` avoids false positives on paths and URLs.
        special = special | bytes.simd_eq(u8x16::splat(b'<'));
    }
    special
}

/// Fast path for strings that contain no characters requiring escaping or alternative quotes.
///
/// When a string has no `b'"'` and no `b'\n'` (which is `< 0x20`), `string_quote` always chooses
/// `b'"'`. If it also has no other control bytes, `>= 0x7f` bytes, backslashes, or (when
/// `inline_script` is enabled and `len >= 8`) `<`, the output is `"<bytes>"` verbatim.
#[inline]
pub(crate) fn try_push_clean_double_quoted(
    out: &mut Vec<u8>,
    bytes: &[u8],
    inline_script: bool,
) -> bool {
    let len = bytes.len();
    if len < 8 {
        // `</script` is 8 bytes, so `inline_script` cannot trigger here.
        out.reserve(len + 2);
        let old_len = out.len();
        let mut flags = 0u8;
        // SAFETY: `out.reserve(len + 2)` guarantees at least `len + 2` bytes of spare capacity.
        // `out.len()` is only updated when every byte is clean.
        unsafe {
            let dst = out.as_mut_ptr().add(old_len);
            *dst = b'"';
            let mut i = 0;
            while i < len {
                let b = *bytes.get_unchecked(i);
                flags |= BYTE_CLASS[b as usize];
                *dst.add(1 + i) = b;
                i += 1;
            }
            if (flags & (CLASS_ALWAYS | CLASS_DOUBLE_QUOTE)) == 0 {
                *dst.add(1 + len) = b'"';
                out.set_len(old_len + len + 2);
                return true;
            }
        }
        return false;
    }

    if inline_script {
        try_push_clean_double_quoted_ge8::<true>(out, bytes)
    } else {
        try_push_clean_double_quoted_ge8::<false>(out, bytes)
    }
}

#[inline]
fn try_push_clean_double_quoted_ge8<const INLINE_SCRIPT: bool>(
    out: &mut Vec<u8>,
    bytes: &[u8],
) -> bool {
    let len = bytes.len();
    if len < 16 {
        let mut pair = [0u8; 16];
        pair[..8].copy_from_slice(&bytes[..8]);
        pair[8..].copy_from_slice(&bytes[len - 8..]);
        if clean_double_quote_mask::<INLINE_SCRIPT>(u8x16::from_array(pair)).any() {
            return false;
        }
        out.reserve(len + 2);
        let old_len = out.len();
        // SAFETY: `8 <= len < 16` and `out.reserve(len + 2)` guarantees at least `len + 2` bytes
        // of spare capacity. The two overlapping 8-byte copies cover `dst[1..1 + len]`.
        unsafe {
            let dst = out.as_mut_ptr().add(old_len);
            *dst = b'"';
            std::ptr::copy_nonoverlapping(pair.as_ptr(), dst.add(1), 8);
            std::ptr::copy_nonoverlapping(pair.as_ptr().add(8), dst.add(1 + len - 8), 8);
            *dst.add(1 + len) = b'"';
            out.set_len(old_len + len + 2);
        }
        return true;
    }

    out.reserve(len + 2);
    let old_len = out.len();
    // SAFETY: `len >= 16` and `out.reserve(len + 2)` guarantees at least `len + 2` bytes of spare
    // capacity. `out.len()` is only updated after every byte is validated and copied.
    unsafe {
        let dst = out.as_mut_ptr().add(old_len);
        *dst = b'"';
        let (chunks, remainder) = bytes.as_chunks::<16>();
        let mut offset = 0;
        for chunk in chunks {
            if clean_double_quote_mask::<INLINE_SCRIPT>(u8x16::from_array(*chunk)).any() {
                return false;
            }
            std::ptr::copy_nonoverlapping(chunk.as_ptr(), dst.add(1 + offset), 16);
            offset += 16;
        }
        if !remainder.is_empty()
            && let Some(tail) = bytes.last_chunk::<16>()
        {
            if clean_double_quote_mask::<INLINE_SCRIPT>(u8x16::from_array(*tail)).any() {
                return false;
            }
            std::ptr::copy_nonoverlapping(tail.as_ptr(), dst.add(1 + len - 16), 16);
        }
        *dst.add(1 + len) = b'"';
        out.set_len(old_len + len + 2);
    }
    true
}

/// Quotes `value` into `out` and returns whether any emitted byte is a raw
/// newline or non-ASCII byte that requires column/line scanning for source maps.
pub(crate) fn quote_into(
    out: &mut Vec<u8>,
    value: &Wtf8,
    quote: u8,
    ascii_only: bool,
    inline_script: bool,
) -> bool {
    let bytes = value.as_bytes();
    out.reserve(bytes.len() + 2);
    out.push(quote);
    let needs_column_scan = match (quote == b'`', inline_script) {
        (false, false) => quote_body_inner::<false, false>(out, bytes, quote, ascii_only),
        (false, true) => quote_body_inner::<false, true>(out, bytes, quote, ascii_only),
        (true, false) => quote_body_inner::<true, false>(out, bytes, quote, ascii_only),
        (true, true) => quote_body_inner::<true, true>(out, bytes, quote, ascii_only),
    };
    out.push(quote);
    needs_column_scan
}

/// Quotes template literal body `value` into `out` and returns whether any
/// emitted byte is a raw newline or non-ASCII byte that requires column/line
/// scanning for source maps.
pub(crate) fn quote_template_body_into(
    out: &mut Vec<u8>,
    value: &Wtf8,
    ascii_only: bool,
    inline_script: bool,
) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    out.reserve(bytes.len());
    if inline_script {
        quote_body_inner::<true, true>(out, bytes, b'`', ascii_only)
    } else {
        quote_body_inner::<true, false>(out, bytes, b'`', ascii_only)
    }
}

fn quote_body_inner<const IS_BACKTICK: bool, const INLINE_SCRIPT: bool>(
    out: &mut Vec<u8>,
    value: &[u8],
    quote: u8,
    ascii_only: bool,
) -> bool {
    debug_assert!(if IS_BACKTICK {
        quote == b'`'
    } else {
        quote == b'"' || quote == b'\''
    });

    let quote_byte = if IS_BACKTICK { b'`' } else { quote };
    let quote_splat = u8x16::splat(quote_byte);
    let special_mask = |bytes: u8x16| {
        let mut special = (bytes - u8x16::splat(0x20)).simd_gt(u8x16::splat(0x5e))
            | bytes.simd_eq(u8x16::splat(b'\\'))
            | bytes.simd_eq(quote_splat);
        if INLINE_SCRIPT {
            special = special | bytes.simd_eq(u8x16::splat(b'/'));
        }
        if IS_BACKTICK {
            special = special | bytes.simd_eq(u8x16::splat(b'$'));
        }
        special
    };

    let scalar_mask = CLASS_ALWAYS
        | if IS_BACKTICK {
            CLASS_BACKTICK
        } else if quote == b'"' {
            CLASS_DOUBLE_QUOTE
        } else {
            CLASS_SINGLE_QUOTE
        }
        | if INLINE_SCRIPT { CLASS_SLASH } else { 0 };

    let quote_escape = [b'\\', quote_byte];
    let mut needs_column_scan = false;
    let mut start = 0;
    let mut i = 0;
    while i < value.len() {
        let rest = &value[i..];
        if let Some(chunk) = rest.first_chunk::<16>() {
            let Some(offset) = special_mask(u8x16::from_array(*chunk)).first_set() else {
                i += 16;
                continue;
            };
            i += offset;
        } else if rest.len() >= 8 {
            // The first and last eight bytes cover the tail.
            let mut pair = [0; 16];
            pair[..8].copy_from_slice(&rest[..8]);
            pair[8..].copy_from_slice(&rest[rest.len() - 8..]);
            let Some(offset) = special_mask(u8x16::from_array(pair)).first_set() else {
                break;
            };
            i += if offset < 8 {
                offset
            } else {
                rest.len() + offset - 16
            };
        } else {
            while i < value.len() && (BYTE_CLASS[value[i] as usize] & scalar_mask) == 0 {
                i += 1;
            }
            if i == value.len() {
                break;
            }
        }

        let position = i;
        let (cp, size) = next_wtf8_code_point(value, i);
        i += size;
        let escape: Option<&[u8]> = match cp {
            // Avoid consuming a following digit as part of a legacy octal escape.
            0 if i < value.len() && value[i].is_ascii_digit() => Some(b"\\x00"),
            0 => Some(b"\\0"),
            7 => Some(b"\\x07"),
            8 => Some(b"\\b"),
            10 if !IS_BACKTICK => Some(b"\\n"),
            11 => Some(b"\\v"),
            12 => Some(b"\\f"),
            13 => Some(b"\\r"),
            27 => Some(b"\\x1B"),
            92 => Some(b"\\\\"),
            47 if INLINE_SCRIPT
                && value[..position].last() == Some(&b'<')
                && value
                    .get(i..i.saturating_add(6))
                    .is_some_and(|tail| tail.eq_ignore_ascii_case(b"script")) =>
            {
                Some(b"\\/")
            }
            // Escape JavaScript line separators and the BOM.
            0x2028 => Some(b"\\u2028"),
            0x2029 => Some(b"\\u2029"),
            0xfeff => Some(b"\\uFEFF"),
            36 if IS_BACKTICK && i < value.len() && value[i] == b'{' => Some(b"\\$"),
            x if x == quote_byte as u32 => Some(&quote_escape),
            _ => None,
        };
        let surrogate = (0xd800..=0xdfff).contains(&cp);
        if escape.is_none() && !surrogate && !(ascii_only && cp > 0x7e) {
            if cp >= 0x80 || cp == 10 {
                needs_column_scan = true;
            }
            continue;
        }

        out.extend_from_slice(&value[start..position]);
        if let Some(escape) = escape {
            out.extend_from_slice(escape);
        } else if surrogate {
            push_u16_escape(out, cp as u16);
        } else if cp <= 0xff {
            out.extend_from_slice(b"\\x");
            out.push(HEX[(cp >> 4) as usize]);
            out.push(HEX[(cp & 15) as usize]);
        } else if cp <= 0xffff {
            push_u16_escape(out, cp as u16);
        } else {
            push_code_point_escape(out, cp);
        }
        start = i;
    }
    out.extend_from_slice(&value[start..]);
    needs_column_scan
}

fn next_wtf8_code_point(bytes: &[u8], i: usize) -> (u32, usize) {
    // AST strings use WTF-8 so lone UTF-16 surrogates survive parsing. Go's
    // printer receives UTF-16 directly and escapes these code units verbatim.
    let byte = bytes[i];
    if byte < 0x80 {
        return (byte as u32, 1);
    }
    if byte == 0xed
        && let (Some(&b1 @ 0xa0..=0xbf), Some(&b2 @ 0x80..=0xbf)) =
            (bytes.get(i + 1), bytes.get(i + 2))
    {
        return (
            (((byte & 0x0f) as u32) << 12) | (((b1 & 0x3f) as u32) << 6) | (b2 & 0x3f) as u32,
            3,
        );
    }
    next_code_point(bytes, i)
}

pub(crate) fn push_u16_escape(out: &mut Vec<u8>, c: u16) {
    out.extend_from_slice(&[
        b'\\',
        b'u',
        HEX[(c >> 12) as usize],
        HEX[((c >> 8) & 15) as usize],
        HEX[((c >> 4) & 15) as usize],
        HEX[(c & 15) as usize],
    ]);
}

pub(crate) fn next_code_point(bytes: &[u8], i: usize) -> (u32, usize) {
    let b = bytes[i];
    if b < 0x80 {
        return (b as u32, 1);
    }

    // Match Go's UTF-8 range decoding: malformed, overlong, surrogate, and
    // out-of-range encodings each consume one byte and produce U+FFFD.
    let continuation = |offset: usize| {
        bytes
            .get(i + offset)
            .copied()
            .filter(|byte| byte & 0xc0 == 0x80)
    };
    match b {
        0xc2..=0xdf => {
            let Some(b1) = continuation(1) else {
                return (0xfffd, 1);
            };
            ((((b & 0x1f) as u32) << 6) | (b1 & 0x3f) as u32, 2)
        }
        0xe0..=0xef => {
            let Some(b1) = continuation(1) else {
                return (0xfffd, 1);
            };
            let Some(b2) = continuation(2) else {
                return (0xfffd, 1);
            };
            if (b == 0xe0 && b1 < 0xa0) || (b == 0xed && b1 >= 0xa0) {
                return (0xfffd, 1);
            }
            (
                (((b & 0x0f) as u32) << 12) | (((b1 & 0x3f) as u32) << 6) | (b2 & 0x3f) as u32,
                3,
            )
        }
        0xf0..=0xf4 => {
            let Some(b1) = continuation(1) else {
                return (0xfffd, 1);
            };
            let Some(b2) = continuation(2) else {
                return (0xfffd, 1);
            };
            let Some(b3) = continuation(3) else {
                return (0xfffd, 1);
            };
            if (b == 0xf0 && b1 < 0x90) || (b == 0xf4 && b1 >= 0x90) {
                return (0xfffd, 1);
            }
            (
                (((b & 0x07) as u32) << 18)
                    | (((b1 & 0x3f) as u32) << 12)
                    | (((b2 & 0x3f) as u32) << 6)
                    | (b3 & 0x3f) as u32,
                4,
            )
        }
        _ => (0xfffd, 1),
    }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::wtf8::{Wtf8, Wtf8Buf};

    use super::{
        quote_body_inner, quote_into, quote_template_body_into, try_push_clean_double_quoted,
    };

    fn quote_bytes_direct(bytes: &[u8], ascii_only: bool, inline_script: bool) -> Vec<u8> {
        let mut out = Vec::new();
        out.push(b'"');
        if inline_script {
            quote_body_inner::<false, true>(&mut out, bytes, b'"', ascii_only);
        } else {
            quote_body_inner::<false, false>(&mut out, bytes, b'"', ascii_only);
        }
        out.push(b'"');
        out
    }

    #[test]
    fn clean_double_quoted_matches_quote_into() {
        for inline_script in [false, true] {
            for ascii_only in [false, true] {
                for len in 0..=40 {
                    let clean: String = (0..len)
                        .map(|i| match i % 5 {
                            0 => 'a',
                            1 => '\'',
                            2 => '`',
                            3 => '$',
                            _ => '/',
                        })
                        .collect();
                    let wtf8 = Wtf8::from_str(&clean);

                    let mut fast = Vec::new();
                    assert!(
                        try_push_clean_double_quoted(&mut fast, wtf8.as_bytes(), inline_script),
                        "expected clean fast path for len={len} inline_script={inline_script}",
                    );
                    let mut slow = Vec::new();
                    quote_into(&mut slow, wtf8, b'"', ascii_only, inline_script);
                    assert_eq!(fast, slow);
                }

                for byte in 0u8..=255 {
                    for pos in [0, 3, 7, 8, 14, 15, 16, 23, 31] {
                        let mut raw = vec![b'a'; pos + 2];
                        raw[pos] = byte;

                        let mut fast = b"prefix:".to_vec();
                        let matched = try_push_clean_double_quoted(&mut fast, &raw, inline_script);
                        let mut expected = b"prefix:".to_vec();
                        expected.extend_from_slice(&quote_bytes_direct(
                            &raw,
                            ascii_only,
                            inline_script,
                        ));

                        if matched {
                            assert_eq!(fast, expected);
                        } else {
                            assert_eq!(fast, b"prefix:");
                            fast.extend_from_slice(&quote_bytes_direct(
                                &raw,
                                ascii_only,
                                inline_script,
                            ));
                            assert_eq!(fast, expected);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn special_strings_and_templates() {
        let mut cases: Vec<Wtf8Buf> = [
            "",
            "a",
            "hello world",
            "don't",
            "say \"hi\"",
            "a\nb",
            "a\rb",
            "a\r\nb",
            "\0",
            "\x005",
            "\0a",
            "\\path\\to\\file",
            "<foo",
            "</script",
            "</script>",
            "prefix</SCRIPT>suffix",
            "a/b/c/d/e/f/g/h",
            "template `backtick` ${expr} $x $",
            "1234567890\"a",
            "1234567890\\a",
            "12345678901234\n",
            "\u{2028}\u{2029}\u{feff}café 🚀",
        ]
        .into_iter()
        .map(Wtf8Buf::from_str)
        .collect();
        cases.push(Wtf8Buf::from_ill_formed_utf16(&[
            b'x' as u16,
            0xd800,
            b'y' as u16,
        ]));

        for wtf8 in &cases {
            for ascii_only in [false, true] {
                for inline_script in [false, true] {
                    let mut fast = Vec::new();
                    if !try_push_clean_double_quoted(&mut fast, wtf8.as_bytes(), inline_script) {
                        quote_into(&mut fast, wtf8, b'"', ascii_only, inline_script);
                    }
                    let mut direct = Vec::new();
                    quote_into(&mut direct, wtf8, b'"', ascii_only, inline_script);
                    assert_eq!(fast, direct);

                    let mut template_body = Vec::new();
                    quote_template_body_into(&mut template_body, wtf8, ascii_only, inline_script);
                    let mut quoted_template = Vec::new();
                    quote_into(&mut quoted_template, wtf8, b'`', ascii_only, inline_script);
                    assert_eq!(template_body, quoted_template[1..quoted_template.len() - 1]);
                }
            }
        }
    }
}
