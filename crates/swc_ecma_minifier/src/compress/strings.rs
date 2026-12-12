//! Constant folding for string literal properties, string methods, adjacent
//! string additions, and `.concat(...)` template restoration.
//!
//! ```js
//! // Before
//! function f(name) {
//!     return "abc".charAt(0) + "def".length
//!         + (("start " + name) + " suffix " + "more")
//!         + "".concat(name, "-picker-").concat(name, "-clear");
//! }
//!
//! // After
//! function f(name) {
//!     return "a3" + ("start " + name + " suffix more")
//!         + `${name}-picker-${name}-clear`;
//! }
//! ```

use swc_next_allocator::{
    CloneIn,
    wtf8::{Wtf8, Wtf8Buf},
};
use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrayExpression, Ast, BinaryOperator, CallExpression, Expr, ExprData,
    GetSpan, MemberExpression, PropertyKeyData, StringLiteral, SubRange, TemplateLiteral,
};

use super::{
    Compressor, calls, quoted_length, substitution_length, template_quasi_length, types,
    value::{Value, is_white_space, skip_parentheses, to_uint32},
};

/// Maximum number of dynamic expressions allowed when flattening `.concat(...)`
/// chains into a `TemplateLiteral`.
const MAX_TEMPLATE_EXPRS: usize = 64;

/// Length of `text` in UTF-16 code units, with an O(1) fast path for ASCII.
#[inline]
fn utf16_len(text: &Wtf8) -> usize {
    if text.as_bytes().is_ascii() {
        text.as_bytes().len()
    } else {
        text.to_ill_formed_utf16().count()
    }
}

/// Parses a canonical non-negative integer string index (`"0"`, `"1"`, `"2"`,
/// ...), rejecting leading zeros (`"01"`), signs (`"-0"`), and whitespace.
fn parse_canonical_index(text: &Wtf8) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes == b"0" {
        return Some(0);
    }
    if bytes.is_empty() || !matches!(bytes[0], b'1'..=b'9') || !bytes.iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    text.as_str()?.parse().ok()
}

/// Approximate printed length of a constant expression, using exact quote
/// accounting for strings.
fn constant_length(value: Value<'_>, booleans: bool) -> usize {
    match value {
        Value::String(text) => quoted_length(text),
        _ => substitution_length(value, booleans),
    }
}

/// ECMAScript `ToIntegerOrInfinity` for an already-converted `f64`.
fn to_integer_or_infinity(n: f64) -> f64 {
    if n.is_nan() || n == 0.0 {
        0.0
    } else if n.is_infinite() {
        n
    } else {
        n.trunc()
    }
}

/// Clamps an integer-or-infinity value to `[0, len]`.
fn clamp_index(n: f64, len: usize) -> usize {
    if n.is_nan() || n <= 0.0 {
        0
    } else if n >= len as f64 {
        len
    } else {
        n.trunc() as usize
    }
}

/// Resolves a `String.prototype.slice` index (supports negative offsets).
fn slice_index(n: f64, len: usize) -> usize {
    let int = to_integer_or_infinity(n);
    if int == f64::NEG_INFINITY {
        0
    } else if int == f64::INFINITY {
        len
    } else if int < 0.0 {
        let shifted = len as f64 + int;
        if shifted <= 0.0 { 0 } else { shifted as usize }
    } else if int >= len as f64 {
        len
    } else {
        int as usize
    }
}

fn slice_index_of<T: PartialEq>(haystack: &[T], needle: &[T], start: usize) -> isize {
    let start = start.min(haystack.len());
    if needle.is_empty() {
        return start as isize;
    }
    if needle.len() > haystack.len() - start {
        return -1;
    }
    haystack[start..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map_or(-1, |pos| (start + pos) as isize)
}

fn slice_last_index_of<T: PartialEq>(haystack: &[T], needle: &[T], start: usize) -> isize {
    let len = haystack.len();
    let start = start.min(len);
    if needle.is_empty() {
        return start as isize;
    }
    if needle.len() > len {
        return -1;
    }
    let max_start = start.min(len - needle.len());
    haystack[..max_start + needle.len()]
        .windows(needle.len())
        .rposition(|w| w == needle)
        .map_or(-1, |pos| pos as isize)
}

/// Converts a constant `Value` (or omitted argument -> `"undefined"`) to `Wtf8Buf`.
fn arg_to_string(arg: Option<Value<'_>>) -> Option<Wtf8Buf> {
    let mut buf = Wtf8Buf::new();
    match arg {
        Some(value) => value.push_string(&mut buf)?,
        None => buf.push_str("undefined"),
    }
    Some(buf)
}

/// Evaluates `ToIntegerOrInfinity` on an optional argument (omitted -> `0.0`).
fn arg_to_int(arg: Option<Value<'_>>) -> Option<f64> {
    match arg {
        Some(value) => Some(to_integer_or_infinity(value.to_number()?)),
        None => Some(0.0),
    }
}

/// Result of folding a constant string method call.
enum FoldedString {
    String(Wtf8Buf),
    Number(f64),
    Boolean(bool),
    Undefined,
    StringArray(Vec<Wtf8Buf>),
}

/// ECMAScript `ToUint16` for an already-converted `f64`.
fn to_uint16(n: f64) -> u16 {
    if !n.is_finite() || n == 0.0 {
        return 0;
    }
    let int = n.trunc();
    let rem = int % 65536.0;
    let wrapped = if rem < 0.0 { rem + 65536.0 } else { rem };
    wrapped as u16
}

/// Appends the ECMAScript `GetSubstitution` expansion of `repl` (for a plain
/// string match without captures) into `out`, returning `None` if `out` would
/// exceed `max_units`.
fn push_substitution(
    out: &mut Vec<u16>,
    haystack: &[u16],
    match_pos: usize,
    match_len: usize,
    repl: &[u16],
    max_units: usize,
) -> Option<()> {
    let mut i = 0;
    while i < repl.len() {
        if repl[i] == u16::from(b'$')
            && let Some(&next) = repl.get(i + 1)
        {
            match next {
                x if x == u16::from(b'$') => {
                    if out.len() >= max_units {
                        return None;
                    }
                    out.push(u16::from(b'$'));
                    i += 2;
                    continue;
                }
                x if x == u16::from(b'&') => {
                    if out.len().saturating_add(match_len) > max_units {
                        return None;
                    }
                    out.extend_from_slice(&haystack[match_pos..match_pos + match_len]);
                    i += 2;
                    continue;
                }
                x if x == u16::from(b'`') => {
                    if out.len().saturating_add(match_pos) > max_units {
                        return None;
                    }
                    out.extend_from_slice(&haystack[..match_pos]);
                    i += 2;
                    continue;
                }
                x if x == u16::from(b'\'') => {
                    let suffix = &haystack[match_pos + match_len..];
                    if out.len().saturating_add(suffix.len()) > max_units {
                        return None;
                    }
                    out.extend_from_slice(suffix);
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        if out.len() >= max_units {
            return None;
        }
        out.push(repl[i]);
        i += 1;
    }
    Some(())
}

/// Evaluates one of the supported exact `String.prototype` methods on `s`.
fn eval_string_method(
    s: &Wtf8,
    method: &str,
    args: &[Value<'_>],
    orig_cost: usize,
) -> Option<FoldedString> {
    let ascii = s.as_bytes().is_ascii();
    match method {
        "charAt" => {
            let pos = arg_to_int(args.first().copied())?;
            if ascii {
                let bytes = s.as_bytes();
                let mut out = Wtf8Buf::new();
                if pos >= 0.0 && pos < bytes.len() as f64 {
                    out.push_str(std::str::from_utf8(&bytes[pos as usize..=pos as usize]).ok()?);
                }
                return Some(FoldedString::String(out));
            }
            let units: Vec<u16> = s.to_ill_formed_utf16().collect();
            let out = if pos >= 0.0 && pos < units.len() as f64 {
                Wtf8Buf::from_ill_formed_utf16(&[units[pos as usize]])
            } else {
                Wtf8Buf::new()
            };
            Some(FoldedString::String(out))
        }
        "charCodeAt" => {
            let pos = arg_to_int(args.first().copied())?;
            if ascii {
                let bytes = s.as_bytes();
                let code = if pos >= 0.0 && pos < bytes.len() as f64 {
                    f64::from(bytes[pos as usize])
                } else {
                    f64::NAN
                };
                return Some(FoldedString::Number(code));
            }
            let units: Vec<u16> = s.to_ill_formed_utf16().collect();
            let code = if pos >= 0.0 && pos < units.len() as f64 {
                f64::from(units[pos as usize])
            } else {
                f64::NAN
            };
            Some(FoldedString::Number(code))
        }
        "indexOf" | "includes" => {
            let needle = arg_to_string(args.first().copied())?;
            let pos = arg_to_int(args.get(1).copied())?;
            let index = if ascii && needle.as_bytes().is_ascii() {
                let start = clamp_index(pos, s.as_bytes().len());
                slice_index_of(s.as_bytes(), needle.as_bytes(), start)
            } else {
                let haystack: Vec<u16> = s.to_ill_formed_utf16().collect();
                let needle: Vec<u16> = needle.to_ill_formed_utf16().collect();
                let start = clamp_index(pos, haystack.len());
                slice_index_of(&haystack, &needle, start)
            };
            if method == "includes" {
                Some(FoldedString::Boolean(index >= 0))
            } else {
                Some(FoldedString::Number(index as f64))
            }
        }
        "lastIndexOf" => {
            let needle = arg_to_string(args.first().copied())?;
            let num_pos = match args.get(1).copied() {
                Some(v) => v.to_number()?,
                None => f64::NAN,
            };
            let pos = if num_pos.is_nan() {
                f64::INFINITY
            } else {
                to_integer_or_infinity(num_pos)
            };
            let index = if ascii && needle.as_bytes().is_ascii() {
                let start = clamp_index(pos, s.as_bytes().len());
                slice_last_index_of(s.as_bytes(), needle.as_bytes(), start)
            } else {
                let haystack: Vec<u16> = s.to_ill_formed_utf16().collect();
                let needle: Vec<u16> = needle.to_ill_formed_utf16().collect();
                let start = clamp_index(pos, haystack.len());
                slice_last_index_of(&haystack, &needle, start)
            };
            Some(FoldedString::Number(index as f64))
        }
        "slice" => {
            let start_num = match args.first().copied() {
                Some(v) => v.to_number()?,
                None => 0.0,
            };
            let end_arg = args.get(1).copied().filter(|&v| v != Value::Undefined);
            let end_num = match end_arg {
                Some(v) => Some(v.to_number()?),
                None => None,
            };
            if ascii {
                let bytes = s.as_bytes();
                let from = slice_index(start_num, bytes.len());
                let to = end_num.map_or(bytes.len(), |n| slice_index(n, bytes.len()));
                let mut out = Wtf8Buf::new();
                if from < to {
                    out.push_str(std::str::from_utf8(&bytes[from..to]).ok()?);
                }
                return Some(FoldedString::String(out));
            }
            let units: Vec<u16> = s.to_ill_formed_utf16().collect();
            let from = slice_index(start_num, units.len());
            let to = end_num.map_or(units.len(), |n| slice_index(n, units.len()));
            let out = if from < to {
                Wtf8Buf::from_ill_formed_utf16(&units[from..to])
            } else {
                Wtf8Buf::new()
            };
            Some(FoldedString::String(out))
        }
        "substring" => {
            let start_int = arg_to_int(args.first().copied())?;
            let end_arg = args.get(1).copied().filter(|&v| v != Value::Undefined);
            let end_int = match end_arg {
                Some(v) => Some(to_integer_or_infinity(v.to_number()?)),
                None => None,
            };
            if ascii {
                let bytes = s.as_bytes();
                let a = clamp_index(start_int, bytes.len());
                let b = end_int.map_or(bytes.len(), |n| clamp_index(n, bytes.len()));
                let (from, to) = if a <= b { (a, b) } else { (b, a) };
                let mut out = Wtf8Buf::new();
                out.push_str(std::str::from_utf8(&bytes[from..to]).ok()?);
                return Some(FoldedString::String(out));
            }
            let units: Vec<u16> = s.to_ill_formed_utf16().collect();
            let a = clamp_index(start_int, units.len());
            let b = end_int.map_or(units.len(), |n| clamp_index(n, units.len()));
            let (from, to) = if a <= b { (a, b) } else { (b, a) };
            Some(FoldedString::String(Wtf8Buf::from_ill_formed_utf16(
                &units[from..to],
            )))
        }
        "concat" => {
            let mut out = Wtf8Buf::new();
            out.push_wtf8(s);
            for &arg in args {
                arg.push_string(&mut out)?;
            }
            Some(FoldedString::String(out))
        }
        "startsWith" => {
            let needle = arg_to_string(args.first().copied())?;
            let pos = arg_to_int(args.get(1).copied())?;
            let matched = if ascii && needle.as_bytes().is_ascii() {
                let start = clamp_index(pos, s.as_bytes().len());
                s.as_bytes()[start..].starts_with(needle.as_bytes())
            } else {
                let haystack: Vec<u16> = s.to_ill_formed_utf16().collect();
                let needle: Vec<u16> = needle.to_ill_formed_utf16().collect();
                let start = clamp_index(pos, haystack.len());
                haystack[start..].starts_with(&needle)
            };
            Some(FoldedString::Boolean(matched))
        }
        "endsWith" => {
            let needle = arg_to_string(args.first().copied())?;
            let end_arg = args.get(1).copied().filter(|&v| v != Value::Undefined);
            let end_int = match end_arg {
                Some(v) => Some(to_integer_or_infinity(v.to_number()?)),
                None => None,
            };
            let matched = if ascii && needle.as_bytes().is_ascii() {
                let end =
                    end_int.map_or(s.as_bytes().len(), |n| clamp_index(n, s.as_bytes().len()));
                s.as_bytes()[..end].ends_with(needle.as_bytes())
            } else {
                let haystack: Vec<u16> = s.to_ill_formed_utf16().collect();
                let needle: Vec<u16> = needle.to_ill_formed_utf16().collect();
                let end = end_int.map_or(haystack.len(), |n| clamp_index(n, haystack.len()));
                haystack[..end].ends_with(&needle)
            };
            Some(FoldedString::Boolean(matched))
        }
        "trim" => {
            if let Some(text) = s.as_str() {
                let trimmed = text.trim_matches(is_white_space);
                let mut out = Wtf8Buf::new();
                out.push_str(trimmed);
                return Some(FoldedString::String(out));
            }
            // All ECMAScript `StrWhiteSpaceChar` values are BMP code points.
            let units: Vec<u16> = s.to_ill_formed_utf16().collect();
            let is_ws = |&u: &u16| char::from_u32(u32::from(u)).is_some_and(is_white_space);
            let start = units.iter().position(|u| !is_ws(u)).unwrap_or(units.len());
            let end = units
                .iter()
                .rposition(|u| !is_ws(u))
                .map_or(start, |i| i + 1);
            Some(FoldedString::String(Wtf8Buf::from_ill_formed_utf16(
                &units[start..end],
            )))
        }
        "trimStart" | "trimLeft" => {
            if let Some(text) = s.as_str() {
                let mut out = Wtf8Buf::new();
                out.push_str(text.trim_start_matches(is_white_space));
                return Some(FoldedString::String(out));
            }
            let units: Vec<u16> = s.to_ill_formed_utf16().collect();
            let is_ws = |&u: &u16| char::from_u32(u32::from(u)).is_some_and(is_white_space);
            let start = units.iter().position(|u| !is_ws(u)).unwrap_or(units.len());
            Some(FoldedString::String(Wtf8Buf::from_ill_formed_utf16(
                &units[start..],
            )))
        }
        "trimEnd" | "trimRight" => {
            if let Some(text) = s.as_str() {
                let mut out = Wtf8Buf::new();
                out.push_str(text.trim_end_matches(is_white_space));
                return Some(FoldedString::String(out));
            }
            let units: Vec<u16> = s.to_ill_formed_utf16().collect();
            let is_ws = |&u: &u16| char::from_u32(u32::from(u)).is_some_and(is_white_space);
            let end = units.iter().rposition(|u| !is_ws(u)).map_or(0, |i| i + 1);
            Some(FoldedString::String(Wtf8Buf::from_ill_formed_utf16(
                &units[..end],
            )))
        }
        "repeat" => {
            let count = arg_to_int(args.first().copied())?;
            if count < 0.0 || !count.is_finite() {
                return None;
            }
            if count == 0.0 || s.is_empty() {
                return Some(FoldedString::String(Wtf8Buf::new()));
            }
            if count > orig_cost as f64 {
                return None;
            }
            let count = count as usize;
            let total = count.checked_mul(s.len())?;
            if total > orig_cost {
                return None;
            }
            let mut out = Wtf8Buf::with_capacity(total);
            for _ in 0..count {
                out.push_wtf8(s);
            }
            Some(FoldedString::String(out))
        }
        "padStart" | "padEnd" => {
            let max_len = arg_to_int(args.first().copied())?;
            let s_len = utf16_len(s);
            if max_len <= s_len as f64 {
                let mut out = Wtf8Buf::new();
                out.push_wtf8(s);
                return Some(FoldedString::String(out));
            }
            if !max_len.is_finite() || max_len > (orig_cost + 16) as f64 {
                return None;
            }
            let filler = match args.get(1).copied().filter(|&v| v != Value::Undefined) {
                Some(v) => arg_to_string(Some(v))?,
                None => Wtf8Buf::from_str(" "),
            };
            if filler.is_empty() {
                let mut out = Wtf8Buf::new();
                out.push_wtf8(s);
                return Some(FoldedString::String(out));
            }
            let pad_len = max_len as usize - s_len;
            let pad = if filler.as_bytes().is_ascii() {
                let fb = filler.as_bytes();
                let mut bytes = Vec::with_capacity(pad_len);
                while bytes.len() < pad_len {
                    let take = (pad_len - bytes.len()).min(fb.len());
                    bytes.extend_from_slice(&fb[..take]);
                }
                let mut buf = Wtf8Buf::new();
                buf.push_str(std::str::from_utf8(&bytes).ok()?);
                buf
            } else {
                let fu: Vec<u16> = filler.to_ill_formed_utf16().collect();
                let mut units = Vec::with_capacity(pad_len);
                while units.len() < pad_len {
                    let take = (pad_len - units.len()).min(fu.len());
                    units.extend_from_slice(&fu[..take]);
                }
                Wtf8Buf::from_ill_formed_utf16(&units)
            };
            let mut out = Wtf8Buf::with_capacity(pad.len() + s.len());
            if method == "padStart" {
                out.push_wtf8(&pad);
                out.push_wtf8(s);
            } else {
                out.push_wtf8(s);
                out.push_wtf8(&pad);
            }
            Some(FoldedString::String(out))
        }
        "codePointAt" => {
            let pos = arg_to_int(args.first().copied())?;
            if pos < 0.0 {
                return Some(FoldedString::Undefined);
            }
            if ascii {
                let bytes = s.as_bytes();
                return if pos < bytes.len() as f64 {
                    Some(FoldedString::Number(f64::from(bytes[pos as usize])))
                } else {
                    Some(FoldedString::Undefined)
                };
            }
            let units: Vec<u16> = s.to_ill_formed_utf16().collect();
            if pos >= units.len() as f64 {
                return Some(FoldedString::Undefined);
            }
            let idx = pos as usize;
            let first = units[idx];
            let cp = if (0xD800..=0xDBFF).contains(&first)
                && let Some(&second) = units.get(idx + 1)
                && (0xDC00..=0xDFFF).contains(&second)
            {
                0x10000 + ((u32::from(first) - 0xD800) << 10) + (u32::from(second) - 0xDC00)
            } else {
                u32::from(first)
            };
            Some(FoldedString::Number(f64::from(cp)))
        }
        "at" => {
            let k = arg_to_int(args.first().copied())?;
            if ascii {
                let bytes = s.as_bytes();
                let len = bytes.len() as f64;
                let idx = if k < 0.0 { len + k } else { k };
                if idx < 0.0 || idx >= len {
                    return Some(FoldedString::Undefined);
                }
                let mut out = Wtf8Buf::new();
                out.push_str(std::str::from_utf8(&bytes[idx as usize..=idx as usize]).ok()?);
                return Some(FoldedString::String(out));
            }
            let units: Vec<u16> = s.to_ill_formed_utf16().collect();
            let len = units.len() as f64;
            let idx = if k < 0.0 { len + k } else { k };
            if idx < 0.0 || idx >= len {
                return Some(FoldedString::Undefined);
            }
            Some(FoldedString::String(Wtf8Buf::from_ill_formed_utf16(&[
                units[idx as usize],
            ])))
        }
        "replace" | "replaceAll" => {
            let search = arg_to_string(args.first().copied())?;
            let repl = arg_to_string(args.get(1).copied())?;
            let haystack: Vec<u16> = s.to_ill_formed_utf16().collect();
            let needle: Vec<u16> = search.to_ill_formed_utf16().collect();
            let repl_units: Vec<u16> = repl.to_ill_formed_utf16().collect();
            let max_units = orig_cost + 16;
            if method == "replace" {
                let pos = slice_index_of(&haystack, &needle, 0);
                if pos < 0 {
                    let mut out = Wtf8Buf::new();
                    out.push_wtf8(s);
                    return Some(FoldedString::String(out));
                }
                let pos = pos as usize;
                let mut out = Vec::with_capacity(haystack.len());
                out.extend_from_slice(&haystack[..pos]);
                push_substitution(
                    &mut out,
                    &haystack,
                    pos,
                    needle.len(),
                    &repl_units,
                    max_units,
                )?;
                let tail = &haystack[pos + needle.len()..];
                if out.len().saturating_add(tail.len()) > max_units {
                    return None;
                }
                out.extend_from_slice(tail);
                return Some(FoldedString::String(Wtf8Buf::from_ill_formed_utf16(&out)));
            }
            let mut out = Vec::with_capacity(haystack.len());
            if needle.is_empty() {
                for pos in 0..=haystack.len() {
                    push_substitution(&mut out, &haystack, pos, 0, &repl_units, max_units)?;
                    if pos < haystack.len() {
                        if out.len() >= max_units {
                            return None;
                        }
                        out.push(haystack[pos]);
                    }
                }
                return Some(FoldedString::String(Wtf8Buf::from_ill_formed_utf16(&out)));
            }
            let mut cursor = 0;
            while cursor <= haystack.len() {
                let pos = slice_index_of(&haystack, &needle, cursor);
                if pos < 0 {
                    break;
                }
                let pos = pos as usize;
                let chunk = &haystack[cursor..pos];
                if out.len().saturating_add(chunk.len()) > max_units {
                    return None;
                }
                out.extend_from_slice(chunk);
                push_substitution(
                    &mut out,
                    &haystack,
                    pos,
                    needle.len(),
                    &repl_units,
                    max_units,
                )?;
                cursor = pos + needle.len();
            }
            let tail = &haystack[cursor..];
            if out.len().saturating_add(tail.len()) > max_units {
                return None;
            }
            out.extend_from_slice(tail);
            Some(FoldedString::String(Wtf8Buf::from_ill_formed_utf16(&out)))
        }
        "split" => {
            let limit = match args.get(1).copied() {
                None | Some(Value::Undefined) => u32::MAX,
                Some(v) => to_uint32(v.to_number()?),
            };
            if limit == 0 {
                return Some(FoldedString::StringArray(Vec::new()));
            }
            let Some(sep_val) = args.first().copied().filter(|&v| v != Value::Undefined) else {
                let mut out = Wtf8Buf::new();
                out.push_wtf8(s);
                return Some(FoldedString::StringArray(vec![out]));
            };
            let sep = arg_to_string(Some(sep_val))?;
            if s.is_empty() {
                return if sep.is_empty() {
                    Some(FoldedString::StringArray(Vec::new()))
                } else {
                    Some(FoldedString::StringArray(vec![Wtf8Buf::new()]))
                };
            }
            let mut parts = Vec::new();
            let mut est_cost = 2usize; // `[]`
            let mut push_part = |parts: &mut Vec<Wtf8Buf>, part: Wtf8Buf| -> bool {
                if !parts.is_empty() {
                    est_cost += 1;
                }
                est_cost += quoted_length(&part);
                if est_cost > orig_cost {
                    return false;
                }
                parts.push(part);
                true
            };
            let limit = limit as usize;
            if ascii && sep.as_bytes().is_ascii() {
                let hay = s.as_bytes();
                let ndl = sep.as_bytes();
                if ndl.is_empty() {
                    for &b in hay.iter().take(limit) {
                        let mut buf = Wtf8Buf::new();
                        buf.push_str(std::str::from_utf8(&[b]).ok()?);
                        if !push_part(&mut parts, buf) {
                            return None;
                        }
                    }
                } else {
                    let mut start = 0;
                    while parts.len() < limit {
                        let pos = slice_index_of(hay, ndl, start);
                        if pos < 0 {
                            let mut buf = Wtf8Buf::new();
                            buf.push_str(std::str::from_utf8(&hay[start..]).ok()?);
                            if !push_part(&mut parts, buf) {
                                return None;
                            }
                            break;
                        }
                        let pos = pos as usize;
                        let mut buf = Wtf8Buf::new();
                        buf.push_str(std::str::from_utf8(&hay[start..pos]).ok()?);
                        if !push_part(&mut parts, buf) {
                            return None;
                        }
                        start = pos + ndl.len();
                    }
                }
            } else {
                let hay: Vec<u16> = s.to_ill_formed_utf16().collect();
                let ndl: Vec<u16> = sep.to_ill_formed_utf16().collect();
                if ndl.is_empty() {
                    for &u in hay.iter().take(limit) {
                        if !push_part(&mut parts, Wtf8Buf::from_ill_formed_utf16(&[u])) {
                            return None;
                        }
                    }
                } else {
                    let mut start = 0;
                    while parts.len() < limit {
                        let pos = slice_index_of(&hay, &ndl, start);
                        if pos < 0 {
                            if !push_part(&mut parts, Wtf8Buf::from_ill_formed_utf16(&hay[start..]))
                            {
                                return None;
                            }
                            break;
                        }
                        let pos = pos as usize;
                        if !push_part(&mut parts, Wtf8Buf::from_ill_formed_utf16(&hay[start..pos]))
                        {
                            return None;
                        }
                        start = pos + ndl.len();
                    }
                }
            }
            Some(FoldedString::StringArray(parts))
        }
        "toLowerCase" if ascii => {
            let lowered = s.as_bytes().to_ascii_lowercase();
            let mut out = Wtf8Buf::new();
            out.push_str(std::str::from_utf8(&lowered).ok()?);
            Some(FoldedString::String(out))
        }
        "toUpperCase" if ascii => {
            let uppered = s.as_bytes().to_ascii_uppercase();
            let mut out = Wtf8Buf::new();
            out.push_str(std::str::from_utf8(&uppered).ok()?);
            Some(FoldedString::String(out))
        }
        _ => None,
    }
}

/// Whether `ToString(expr)` is guaranteed to run no user code and not throw.
fn is_pure_to_string(ast: &Ast<'_>, expr: Expr) -> bool {
    types::primitive_type(ast, expr).is_some() || Value::of(ast, expr).is_some()
}

/// Unwraps redundant parentheses around an `Add` expression so merged chains do
/// not keep parentheses when `preserve_parens` is enabled.
fn unwrap_add_parens(ast: &Ast<'_>, expr: Expr) -> Expr {
    let unwrapped = skip_parentheses(ast, expr);
    if matches!(
        ast.expr_data(unwrapped),
        ExprData::BinaryExpression(binary) if binary.operator(ast) == BinaryOperator::Add
    ) {
        unwrapped
    } else {
        expr
    }
}

impl Compressor {
    /// Whether `expr` can be evaluated after an earlier argument's `ToString`
    /// without throwing, running code, or observing state mutations.
    fn is_reorder_safe_concat_arg(&self, ast: &Ast<'_>, expr: Expr) -> bool {
        let expr = skip_parentheses(ast, expr);
        if Value::of(ast, expr).is_some() {
            return true;
        }
        matches!(
            ast.expr_data(expr),
            ExprData::IdentifierReference(_) if self.candidates.collapse.is_stable(expr.node_id())
        )
    }

    /// Folds constant properties of string literals: `.length` and in-bounds
    /// canonical integer indices `[i]`.
    pub(super) fn fold_string_member(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        member: MemberExpression,
    ) -> Option<Expr> {
        if !self.options.evaluate
            || member.optional(ast)
            || self.deleted_globals.contains(node.node_id())
        {
            return None;
        }
        let ExprData::StringLiteral(literal) =
            ast.expr_data(skip_parentheses(ast, member.object(ast)))
        else {
            return None;
        };
        let s = ast.get_wtf8(literal.value(ast));
        if calls::property_name(ast, member) == Some("length") {
            let len = utf16_len(s) as f64;
            let span = node.span(ast);
            return self.value_expr(ast, span, Value::Number(len));
        }
        if !member.computed(ast) {
            return None;
        }
        let PropertyKeyData::Expr(key) = ast.property_key_data(member.property(ast)) else {
            return None;
        };
        let key_value = Value::of(ast, key)?;
        let index = match key_value {
            Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n >= 0.0 => {
                if n > usize::MAX as f64 {
                    return None;
                }
                n as usize
            }
            Value::String(k) => parse_canonical_index(k)?,
            _ => return None,
        };
        let out = if s.as_bytes().is_ascii() {
            let byte = *s.as_bytes().get(index)?;
            let mut buf = Wtf8Buf::new();
            buf.push_str(std::str::from_utf8(&[byte]).ok()?);
            buf
        } else {
            let unit = s.to_ill_formed_utf16().nth(index)?;
            Wtf8Buf::from_ill_formed_utf16(&[unit])
        };
        let orig_cost = quoted_length(s) + 2 + constant_length(key_value, self.options.booleans);
        if quoted_length(&out) > orig_cost {
            return None;
        }
        let span = node.span(ast);
        let value = ast.add_wtf8(&out);
        let raw = ast.empty_utf8();
        Some(Expr::StringLiteral(ast.string_literal(span, value, raw)))
    }

    /// Merges adjacent string constants across an addition chain:
    /// - `(a + c1) + c2` -> `a + (c1 + c2)`
    /// - `c1 + (c2 + b)` -> `(c1 + c2) + b`
    pub(super) fn fold_string_add_chain(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        left_expr: Expr,
        right_expr: Expr,
        left_val: Option<Value<'_>>,
        right_val: Option<Value<'_>>,
    ) -> Option<Expr> {
        // Left-nested: `(a + c1) + c2`
        if let Some(c2) = right_val
            && c2 != Value::BigInt
            && let ExprData::BinaryExpression(inner) =
                ast.expr_data(skip_parentheses(ast, left_expr))
            && inner.operator(ast) == BinaryOperator::Add
            && let Some(c1) = Value::of(ast, inner.right(ast))
            && c1 != Value::BigInt
        {
            let a = inner.left(ast);
            let sound = matches!(c1, Value::String(_))
                || (matches!(c2, Value::String(_))
                    && types::primitive_type(ast, a) == Some(types::PrimitiveType::String));
            if sound {
                let mut merged = Wtf8Buf::new();
                c1.push_string(&mut merged)?;
                c2.push_string(&mut merged)?;
                let orig_cost = 1
                    + constant_length(c1, self.options.booleans)
                    + constant_length(c2, self.options.booleans);
                if quoted_length(&merged) <= orig_cost {
                    let span = node.span(ast);
                    let value = ast.add_wtf8(&merged);
                    let raw = ast.empty_utf8();
                    let right = Expr::StringLiteral(ast.string_literal(span, value, raw));
                    let left = unwrap_add_parens(ast, a);
                    return Some(Expr::BinaryExpression(ast.binary_expression(
                        span,
                        left,
                        right,
                        BinaryOperator::Add,
                    )));
                }
            }
        }

        // Right-nested: `c1 + (c2 + b)`
        if let Some(c1) = left_val
            && c1 != Value::BigInt
            && let ExprData::BinaryExpression(inner) =
                ast.expr_data(skip_parentheses(ast, right_expr))
            && inner.operator(ast) == BinaryOperator::Add
            && let Some(c2) = Value::of(ast, inner.left(ast))
            && c2 != Value::BigInt
        {
            let b = inner.right(ast);
            let sound = matches!(c2, Value::String(_))
                || (matches!(c1, Value::String(_))
                    && types::primitive_type(ast, b) == Some(types::PrimitiveType::String));
            if sound {
                let mut merged = Wtf8Buf::new();
                c1.push_string(&mut merged)?;
                c2.push_string(&mut merged)?;
                let orig_cost = 1
                    + constant_length(c1, self.options.booleans)
                    + constant_length(c2, self.options.booleans);
                if quoted_length(&merged) <= orig_cost {
                    let span = node.span(ast);
                    let value = ast.add_wtf8(&merged);
                    let raw = ast.empty_utf8();
                    let left = Expr::StringLiteral(ast.string_literal(span, value, raw));
                    return Some(Expr::BinaryExpression(ast.binary_expression(
                        span,
                        left,
                        b,
                        BinaryOperator::Add,
                    )));
                }
            }
        }

        None
    }

    /// Folds constant method calls on string literals and restores template
    /// literals from `.concat(...)` chains.
    pub(super) fn compress_string_call(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
    ) -> Option<Expr> {
        if !self.options.evaluate
            || !self.options.pristine_globals
            || self.candidates.string_prototype_used
            || call.optional(ast)
        {
            return None;
        }
        let ExprData::MemberExpression(member) =
            ast.expr_data(skip_parentheses(ast, call.callee(ast)))
        else {
            return None;
        };
        if member.optional(ast) {
            return None;
        }
        let receiver = skip_parentheses(ast, member.object(ast));
        match ast.expr_data(receiver) {
            ExprData::StringLiteral(literal) => {
                self.compress_string_literal_call(ast, node, call, member, receiver, literal)
            }
            ExprData::TemplateLiteral(_) if self.options.target >= 2015 => {
                self.compress_template_concat_call(ast, node, call, member, receiver)
            }
            ExprData::IdentifierReference(ident)
                if self.candidates.string_static_safe
                    && ident.name(ast).len() == 6
                    && self.candidates.constructors.contains(receiver.node_id())
                    && ast.get_utf8(ident.name(ast)) == "String" =>
            {
                self.compress_string_static_call(ast, node, call, member)
            }
            _ => None,
        }
    }

    pub(super) fn compress_string_static_call(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        member: MemberExpression,
    ) -> Option<Expr> {
        let method = calls::property_name(ast, member)?;
        if matches!(method, "fromCharCode" | "fromCodePoint") {
            self.fold_string_from_codes(ast, node, call, method)
        } else {
            None
        }
    }

    pub(super) fn compress_string_literal_call(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        member: MemberExpression,
        receiver: Expr,
        literal: StringLiteral,
    ) -> Option<Expr> {
        let method = calls::property_name(ast, member)?;
        if method == "concat" {
            if let Some(folded) = self.fold_constant_string_method(ast, node, call, literal, method)
            {
                return Some(folded);
            }
            if self.options.target >= 2015 {
                return self.concat_to_template(ast, node, call, receiver);
            }
            return None;
        }
        self.fold_constant_string_method(ast, node, call, literal, method)
    }

    pub(super) fn compress_template_concat_call(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        member: MemberExpression,
        receiver: Expr,
    ) -> Option<Expr> {
        if calls::property_name(ast, member) != Some("concat") {
            return None;
        }
        self.concat_to_template(ast, node, call, receiver)
    }

    /// Folds `[...].join(sep)` on array literals when `Array.prototype` is
    /// pristine:
    /// - folds all-constant arrays into a single string literal when shorter,
    /// - merges adjacent constant elements in mixed arrays when shorter, and
    /// - drops redundant default `","` / `void 0` separator arguments.
    pub(super) fn compress_array_join(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
    ) -> Option<Expr> {
        if !self.options.evaluate
            || !self.options.pristine_globals
            || self.candidates.array_prototype_used
            || call.optional(ast)
        {
            return None;
        }
        let ExprData::MemberExpression(member) =
            ast.expr_data(skip_parentheses(ast, call.callee(ast)))
        else {
            return None;
        };
        if member.optional(ast) {
            return None;
        }
        let ExprData::ArrayExpression(array) =
            ast.expr_data(skip_parentheses(ast, member.object(ast)))
        else {
            return None;
        };
        self.compress_array_join_member(ast, node, call, member, array)
    }

    pub(super) fn compress_array_join_member(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        member: MemberExpression,
        array: ArrayExpression,
    ) -> Option<Expr> {
        if calls::property_name(ast, member) != Some("join") {
            return None;
        }
        let arguments = call.arguments(ast);
        let (sep, sep_cost, drop_default_arg) = match arguments.len() {
            0 => (Wtf8Buf::from_str(","), 0usize, false),
            1 => {
                let arg = ast.get_node_in_sub_range(arguments.iter().next()?);
                let ArgumentData::Expr(expr) = ast.argument_data(arg) else {
                    return None;
                };
                let value = Value::of(ast, expr)?;
                if value == Value::BigInt {
                    return None;
                }
                let cost = constant_length(value, self.options.booleans);
                if value == Value::Undefined {
                    (Wtf8Buf::from_str(","), cost, true)
                } else {
                    let mut buf = Wtf8Buf::new();
                    value.push_string(&mut buf)?;
                    let is_default = buf.as_bytes() == b",";
                    (buf, cost, is_default)
                }
            }
            _ => return None,
        };

        let raw_elements = array.elements(ast);
        let mut skip_fold = false;
        let mut has_dynamic = false;
        enum JoinItem {
            Const {
                text: Wtf8Buf,
                cost: usize,
                orig: Argument,
            },
            Dynamic(Argument),
        }
        let mut items = Vec::with_capacity(raw_elements.len());
        for id in raw_elements.iter() {
            let elem = ast.get_node_in_sub_range(id);
            let Some(arg) = elem else {
                // Sparse holes look up inherited indexed properties on
                // `Array.prototype` / `Object.prototype`, and merging earlier
                // elements would also shift which inherited index a hole reads.
                skip_fold = true;
                break;
            };
            match ast.argument_data(arg) {
                ArgumentData::SpreadElement(_) => {
                    skip_fold = true;
                    break;
                }
                ArgumentData::Expr(expr) => {
                    if let Some(value) = Value::of(ast, expr)
                        && value != Value::BigInt
                    {
                        let mut text = Wtf8Buf::new();
                        if !matches!(value, Value::Undefined | Value::Null) {
                            value.push_string(&mut text)?;
                        }
                        items.push(JoinItem::Const {
                            text,
                            cost: constant_length(value, self.options.booleans),
                            orig: arg,
                        });
                    } else {
                        has_dynamic = true;
                        items.push(JoinItem::Dynamic(arg));
                    }
                }
            }
        }

        if skip_fold {
            if drop_default_arg {
                call.set_arguments(ast, SubRange::empty());
            }
            return None;
        }

        let span = node.span(ast);
        if !has_dynamic {
            let mut orig_cost = 9 + sep_cost;
            if items.len() > 1 {
                orig_cost += items.len() - 1;
            }
            let mut joined = Wtf8Buf::new();
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    joined.push_wtf8(&sep);
                }
                if let JoinItem::Const { text, cost, .. } = item {
                    orig_cost += *cost;
                    joined.push_wtf8(text);
                }
            }
            if quoted_length(&joined) <= orig_cost {
                let value = ast.add_wtf8(&joined);
                let raw = ast.empty_utf8();
                return Some(Expr::StringLiteral(ast.string_literal(span, value, raw)));
            }
            if drop_default_arg {
                call.set_arguments(ast, SubRange::empty());
            }
            return None;
        }

        let mut merged_any = false;
        let mut new_elements: Vec<Option<Argument>> = Vec::with_capacity(items.len());
        let mut i = 0;
        while i < items.len() {
            if !matches!(items[i], JoinItem::Const { .. }) {
                if let JoinItem::Dynamic(arg) = items[i] {
                    new_elements.push(Some(arg));
                }
                i += 1;
                continue;
            }
            let start = i;
            while i < items.len() && matches!(items[i], JoinItem::Const { .. }) {
                i += 1;
            }
            let run_len = i - start;
            if run_len >= 2 {
                let mut run_cost = run_len - 1;
                let mut merged = Wtf8Buf::new();
                for (offset, item) in items[start..i].iter().enumerate() {
                    if offset > 0 {
                        merged.push_wtf8(&sep);
                    }
                    if let JoinItem::Const { text, cost, .. } = item {
                        run_cost += *cost;
                        merged.push_wtf8(text);
                    }
                }
                if quoted_length(&merged) <= run_cost {
                    let value = ast.add_wtf8(&merged);
                    let raw = ast.empty_utf8();
                    let lit = Expr::StringLiteral(ast.string_literal(span, value, raw));
                    new_elements.push(Some(Argument::Expr(lit)));
                    merged_any = true;
                    continue;
                }
            }
            for item in &items[start..i] {
                if let JoinItem::Const { orig, .. } = item {
                    new_elements.push(Some(*orig));
                }
            }
        }

        if merged_any {
            let range = ast.add_sub_range(new_elements);
            array.set_elements(ast, range);
        }
        if drop_default_arg {
            call.set_arguments(ast, SubRange::empty());
        }
        None
    }

    /// Folds `String.fromCharCode(...)` and `String.fromCodePoint(...)` calls
    /// with constant numeric arguments into a string literal when no longer.
    fn fold_string_from_codes(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        method: &str,
    ) -> Option<Expr> {
        let arguments = call.arguments(ast);
        let mut orig_cost = "String.".len() + method.len() + "()".len();
        let mut units: Vec<u16> = Vec::with_capacity(arguments.len());
        let is_code_point = method == "fromCodePoint";
        for (i, id) in arguments.iter().enumerate() {
            let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id)) else {
                return None;
            };
            let value = Value::of(ast, arg)?;
            if value == Value::BigInt {
                return None;
            }
            if i > 0 {
                orig_cost += 1;
            }
            orig_cost += constant_length(value, self.options.booleans);
            let num = value.to_number()?;
            if is_code_point {
                if !num.is_finite() || num.fract() != 0.0 || !(0.0..=1_114_111.0).contains(&num) {
                    return None;
                }
                let cp = num as u32;
                if cp <= 0xFFFF {
                    units.push(cp as u16);
                } else {
                    let offset = cp - 0x10000;
                    units.push((0xD800 + (offset >> 10)) as u16);
                    units.push((0xDC00 + (offset & 0x3FF)) as u16);
                }
            } else {
                units.push(to_uint16(num));
            }
        }
        let out = Wtf8Buf::from_ill_formed_utf16(&units);
        if quoted_length(&out) > orig_cost {
            return None;
        }
        let span = node.span(ast);
        let value = ast.add_wtf8(&out);
        let raw = ast.empty_utf8();
        Some(Expr::StringLiteral(ast.string_literal(span, value, raw)))
    }

    /// Folds a constant method call on a `StringLiteral` when shorter.
    fn fold_constant_string_method(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        literal: StringLiteral,
        method: &str,
    ) -> Option<Expr> {
        if !matches!(
            method,
            "charAt"
                | "charCodeAt"
                | "codePointAt"
                | "at"
                | "indexOf"
                | "lastIndexOf"
                | "slice"
                | "substring"
                | "concat"
                | "startsWith"
                | "endsWith"
                | "includes"
                | "trim"
                | "trimStart"
                | "trimLeft"
                | "trimEnd"
                | "trimRight"
                | "repeat"
                | "padStart"
                | "padEnd"
                | "replace"
                | "replaceAll"
                | "split"
                | "toLowerCase"
                | "toUpperCase"
        ) {
            return None;
        }
        let s = ast.get_wtf8(literal.value(ast));
        let arguments = call.arguments(ast);
        let mut values = Vec::with_capacity(arguments.len());
        let mut orig_cost = quoted_length(s) + 1 + method.len() + 2;
        for (i, id) in arguments.iter().enumerate() {
            let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id)) else {
                return None;
            };
            let value = Value::of(ast, arg)?;
            if value == Value::BigInt {
                return None;
            }
            if i > 0 {
                orig_cost += 1;
            }
            orig_cost += constant_length(value, self.options.booleans);
            values.push(value);
        }

        let result = eval_string_method(s, method, &values, orig_cost)?;
        let span = node.span(ast);
        match result {
            FoldedString::String(out) => {
                if quoted_length(&out) > orig_cost {
                    return None;
                }
                let value = ast.add_wtf8(&out);
                let raw = ast.empty_utf8();
                Some(Expr::StringLiteral(ast.string_literal(span, value, raw)))
            }
            FoldedString::Number(n) => {
                let value = Value::Number(n);
                if self.cost(value) > orig_cost {
                    return None;
                }
                self.value_expr(ast, span, value)
            }
            FoldedString::Boolean(b) => {
                let value = Value::Boolean(b);
                if self.cost(value) > orig_cost {
                    return None;
                }
                self.value_expr(ast, span, value)
            }
            FoldedString::Undefined => {
                if self.cost(Value::Undefined) > orig_cost {
                    return None;
                }
                self.value_expr(ast, span, Value::Undefined)
            }
            FoldedString::StringArray(parts) => {
                let raw = ast.empty_utf8();
                let elements: Vec<_> = parts
                    .iter()
                    .map(|part| {
                        let value = ast.add_wtf8(part);
                        let lit = Expr::StringLiteral(ast.string_literal(span, value, raw));
                        Some(Argument::Expr(lit))
                    })
                    .collect();
                let range = ast.add_sub_range(elements);
                Some(ast.expr_array_expression(span, range))
            }
        }
    }

    /// Rewrites `s.concat(a, b, ...)` on a `StringLiteral` or `TemplateLiteral`
    /// receiver to a `TemplateLiteral` when evaluation order is preserved and
    /// the template prints strictly shorter.
    fn concat_to_template(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        receiver: Expr,
    ) -> Option<Expr> {
        let arguments = call.arguments(ast);
        if arguments.is_empty() {
            // `template.concat()` returns the template string unchanged.
            if matches!(ast.expr_data(receiver), ExprData::TemplateLiteral(_)) {
                return Some(receiver);
            }
            return None;
        }

        let mut args = Vec::with_capacity(arguments.len());
        for id in arguments.iter() {
            let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id)) else {
                return None;
            };
            args.push(arg);
        }

        // Verify evaluation-order soundness: `concat` evaluates all arguments
        // before coercing any of them, while a template literal coerces each
        // substitution before evaluating the next expression.
        let mut suffix_pure = true;
        for &arg in args.iter().rev() {
            if !suffix_pure && !is_pure_to_string(ast, arg) {
                return None;
            }
            suffix_pure &= self.is_reorder_safe_concat_arg(ast, arg);
        }

        let mut quasis: Vec<Wtf8Buf> = vec![Wtf8Buf::new()];
        let mut exprs: Vec<Expr> = Vec::new();
        let mut orig_overhead = ".concat()".len() + args.len().saturating_sub(1);

        match ast.expr_data(receiver) {
            ExprData::StringLiteral(literal) => {
                let s = ast.get_wtf8(literal.value(ast));
                quasis[0].push_wtf8(s);
                orig_overhead += quoted_length(s);
            }
            ExprData::TemplateLiteral(template) => {
                orig_overhead += append_template(ast, template, &mut quasis, &mut exprs)?;
            }
            _ => return None,
        }

        for arg in args {
            if let Some(value) = Value::of(ast, arg)
                && value != Value::BigInt
            {
                value.push_string(quasis.last_mut().unwrap())?;
                orig_overhead += constant_length(value, self.options.booleans);
            } else if let ExprData::TemplateLiteral(template) =
                ast.expr_data(skip_parentheses(ast, arg))
            {
                orig_overhead += append_template(ast, template, &mut quasis, &mut exprs)?;
            } else {
                if exprs.len() >= MAX_TEMPLATE_EXPRS {
                    return None;
                }
                exprs.push(arg);
                quasis.push(Wtf8Buf::new());
            }
        }

        let span = node.span(ast);
        if exprs.is_empty() {
            let text = &quasis[0];
            if quoted_length(text) >= orig_overhead {
                return None;
            }
            let text: &Wtf8 = text;
            return self.value_expr(ast, span, Value::String(text.clone_in(ast.allocator())));
        }

        let mut new_overhead = 2 + 3 * exprs.len();
        for quasi in &quasis {
            new_overhead += template_quasi_length(quasi);
        }
        if new_overhead >= orig_overhead {
            return None;
        }

        let raw = ast.empty_utf8();
        let last = quasis.len() - 1;
        let quasi_nodes: Vec<_> = quasis
            .iter()
            .enumerate()
            .map(|(i, text)| {
                let cooked = ast.add_wtf8(text);
                ast.template_element(span, cooked, raw, i == last, false)
            })
            .collect();
        let quasis_range = ast.add_sub_range(quasi_nodes);
        let exprs_range = ast.add_sub_range(exprs);
        Some(ast.expr_template_literal(span, quasis_range, exprs_range))
    }

    /// Folds constant interpolations and flattens nested template literals inside
    /// a `TemplateLiteral` when the resulting template prints no longer.
    pub(super) fn fold_partial_template(
        &self,
        ast: &mut Ast<'_>,
        span: swc_next_ecma_ast::Span,
        template: TemplateLiteral,
    ) -> Option<Expr> {
        let template_exprs = template.expressions(ast);
        let template_quasis = template.quasis(ast);
        if template_exprs.is_empty() || template_quasis.len() != template_exprs.len() + 1 {
            return None;
        }
        let has_foldable = template_exprs.iter().any(|expr_id| {
            let inner = skip_parentheses(ast, ast.get_node_in_sub_range(expr_id));
            matches!(ast.expr_data(inner), ExprData::TemplateLiteral(_))
                || matches!(Value::of(ast, inner), Some(value) if value != Value::BigInt)
        });
        if !has_foldable {
            return None;
        }
        let mut quasis: Vec<Wtf8Buf> = Vec::with_capacity(template_quasis.len());
        let mut exprs: Vec<Expr> = Vec::with_capacity(template_exprs.len());
        let mut orig_overhead = 2 + 3 * template_exprs.len();
        let mut changed = false;

        let mut quasi_iter = template_quasis.iter();
        let first_quasi = ast.get_node_in_sub_range(quasi_iter.next()?);
        if first_quasi.is_cooked_undefined(ast) {
            return None;
        }
        let first_cooked = ast.get_wtf8(first_quasi.cooked(ast));
        orig_overhead += template_quasi_length(first_cooked);
        let mut initial = Wtf8Buf::new();
        initial.push_wtf8(first_cooked);
        quasis.push(initial);

        for (expr_id, quasi_id) in template_exprs.iter().zip(quasi_iter) {
            let expr = ast.get_node_in_sub_range(expr_id);
            let inner = skip_parentheses(ast, expr);
            if let Some(value) = Value::of(ast, inner)
                && value != Value::BigInt
            {
                orig_overhead += substitution_length(value, self.options.booleans);
                value.push_string(quasis.last_mut().unwrap())?;
                changed = true;
            } else if let ExprData::TemplateLiteral(nested) = ast.expr_data(inner) {
                orig_overhead += append_template(ast, nested, &mut quasis, &mut exprs)?;
                changed = true;
            } else {
                exprs.push(expr);
                quasis.push(Wtf8Buf::new());
            }

            let quasi = ast.get_node_in_sub_range(quasi_id);
            if quasi.is_cooked_undefined(ast) {
                return None;
            }
            let cooked = ast.get_wtf8(quasi.cooked(ast));
            orig_overhead += template_quasi_length(cooked);
            quasis.last_mut().unwrap().push_wtf8(cooked);
        }

        if !changed {
            return None;
        }

        if exprs.is_empty() {
            let text = &quasis[0];
            let string_len = quoted_length(text);
            let template_len = 2 + template_quasi_length(text);
            if string_len <= template_len && string_len <= orig_overhead {
                let value = ast.add_wtf8(text);
                let raw = ast.empty_utf8();
                return Some(Expr::StringLiteral(ast.string_literal(span, value, raw)));
            }
            if template_len >= orig_overhead {
                return None;
            }
        } else {
            let mut new_overhead = 2 + 3 * exprs.len();
            for quasi in &quasis {
                new_overhead += template_quasi_length(quasi);
            }
            if new_overhead > orig_overhead {
                return None;
            }
        }

        let raw = ast.empty_utf8();
        let last = quasis.len() - 1;
        let quasi_nodes: Vec<_> = quasis
            .iter()
            .enumerate()
            .map(|(i, text)| {
                let cooked = ast.add_wtf8(text);
                ast.template_element(span, cooked, raw, i == last, false)
            })
            .collect();
        let quasis_range = ast.add_sub_range(quasi_nodes);
        let exprs_range = ast.add_sub_range(exprs);
        Some(ast.expr_template_literal(span, quasis_range, exprs_range))
    }
}

/// Flattens `template` into `(quasis, exprs)` and returns its overhead length
/// (excluding the lengths of its dynamic expressions).
fn append_template(
    ast: &Ast<'_>,
    template: TemplateLiteral,
    quasis: &mut Vec<Wtf8Buf>,
    exprs: &mut Vec<Expr>,
) -> Option<usize> {
    let template_exprs = template.expressions(ast);
    if exprs.len() + template_exprs.len() > MAX_TEMPLATE_EXPRS {
        return None;
    }
    let mut overhead = 2 + 3 * template_exprs.len();
    let mut expr_iter = template_exprs.iter();
    for (i, id) in template.quasis(ast).iter().enumerate() {
        let quasi = ast.get_node_in_sub_range(id);
        if quasi.is_cooked_undefined(ast) {
            return None;
        }
        let cooked = ast.get_wtf8(quasi.cooked(ast));
        overhead += template_quasi_length(cooked);
        if i == 0 {
            quasis.last_mut().unwrap().push_wtf8(cooked);
        } else {
            let mut buf = Wtf8Buf::new();
            buf.push_wtf8(cooked);
            quasis.push(buf);
        }
        if let Some(expr_id) = expr_iter.next() {
            exprs.push(ast.get_node_in_sub_range(expr_id));
        }
    }
    Some(overhead)
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
    use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParseOptions, Parser};

    use crate::{CompressOptions, Minifier, MinifierOptions};

    fn minify_parsed(source: &str, compress: CompressOptions, preserve_parens: bool) -> String {
        let allocator = Allocator::new();
        let result = Parser::init(
            &allocator,
            source,
            ParseOptions {
                preserve_parens,
                ..ParseOptions::default()
            },
            NoTokenParserConfig,
        )
        .parse();
        assert!(result.diagnostics.is_empty());
        let mut ast = result.ast;
        let options = MinifierOptions {
            compress: Some(compress),
            mangle: None,
        };
        Minifier::minify(&mut ast, options);
        generate(
            &ast,
            GeneratorOptions {
                minify: true,
                ..GeneratorOptions::default()
            },
        )
        .code
    }

    fn minify_with(source: &str, compress: CompressOptions) -> String {
        let output = minify_parsed(source, compress.clone(), false);
        assert_eq!(minify_parsed(&output, compress, false), output);
        output
    }

    fn minify(source: &str) -> String {
        minify_with(source, CompressOptions::default())
    }

    #[test]
    fn string_properties_and_methods() {
        let unpristine = CompressOptions {
            pristine_globals: false,
            ..CompressOptions::default()
        };

        assert_eq!(
            minify("function f(){return 'abc'.charAt(0)+'def'.length}"),
            "function f(){return\"a3\"}"
        );

        assert_eq!(
            minify("function f(){return '😀'.length}"),
            "function f(){return 2}"
        );

        assert_eq!(
            minify("function f(){return '😀'[0]}"),
            "function f(){return\"\\uD83D\"}"
        );

        assert_eq!(
            minify("function f(){return '😀'.charAt(1)}"),
            "function f(){return\"\\uDE00\"}"
        );

        assert_eq!(
            minify("function f(){return '😀'.charCodeAt(0)}"),
            "function f(){return 55357}"
        );

        assert_eq!(
            minify("function f(){return 'a😀b'.slice(1,3)}"),
            "function f(){return\"😀\"}"
        );

        assert_eq!(
            minify("function f(){return 'a😀b'.indexOf('b')}"),
            "function f(){return 3}"
        );

        assert_eq!(
            minify("function f(){return 'abc'[0]}"),
            "function f(){return\"a\"}"
        );

        assert_eq!(
            minify("function f(){return 'abc'['1']}"),
            "function f(){return\"b\"}"
        );

        assert_eq!(
            minify("function f(){return 'abc'[-0]}"),
            "function f(){return\"a\"}"
        );

        assert_eq!(
            minify("function f(){return 'abc'['01']}"),
            "function f(){return\"abc\"[\"01\"]}"
        );

        assert_eq!(
            minify("function f(){return 'a'[5]}"),
            "function f(){return\"a\"[5]}"
        );

        assert_eq!(
            minify("function f(){return delete 'abc'.length}"),
            "function f(){return delete\"abc\".length}"
        );

        assert_eq!(
            minify("function f(){return 'aba'.lastIndexOf('a')}"),
            "function f(){return 2}"
        );

        assert_eq!(
            minify("function f(){return 'abc'.slice(1,void 0)}"),
            "function f(){return\"bc\"}"
        );

        assert_eq!(
            minify("function f(){return 'abc'.substring(2,1)}"),
            "function f(){return\"b\"}"
        );

        assert_eq!(
            minify("function f(){return 'abc'.startsWith('ab')}"),
            "function f(){return!0}"
        );

        assert_eq!(
            minify("function f(){return 'abc'.endsWith('c',void 0)}"),
            "function f(){return!0}"
        );

        assert_eq!(
            minify("function f(){return 'abc'.includes('b')}"),
            "function f(){return!0}"
        );

        assert_eq!(
            minify("function f(){return ' \\u00A0a\\uFEFF '.trim()}"),
            "function f(){return\"a\"}"
        );

        assert_eq!(
            minify("function f(){return '\\u0085a'.trim()}"),
            "function f(){return\"\u{85}a\"}"
        );

        assert_eq!(
            minify("function f(){return 'AbC'.toLowerCase()+'AbC'.toUpperCase()}"),
            "function f(){return\"abcABC\"}"
        );

        assert_eq!(
            minify("function f(){return 'İ'.toLowerCase()}"),
            "function f(){return\"İ\".toLowerCase()}"
        );

        assert_eq!(
            minify("function f(){return 'a'.concat(1e20)}"),
            "function f(){return\"a\".concat(1e20)}"
        );

        assert_eq!(
            minify_with("function f(){return 'abc'.length}", unpristine.clone()),
            "function f(){return 3}"
        );

        assert_eq!(
            minify_with("function f(){return 'abc'.charAt(0)}", unpristine),
            "function f(){return\"abc\".charAt(0)}"
        );
    }

    #[test]
    fn string_add_chains() {
        assert_eq!(
            minify("function f(x){return('start '+x)+' suffix '+'more'}"),
            "function f(x){return\"start \"+x+\" suffix more\"}"
        );

        assert_eq!(
            minify_parsed(
                "function f(x){return('start '+x)+' suffix '+'more'}",
                CompressOptions::default(),
                true
            ),
            "function f(x){return\"start \"+x+\" suffix more\"}"
        );

        assert_eq!(
            minify("function f(x){return('start '+x)+1+'px'}"),
            "function f(x){return\"start \"+x+\"1px\"}"
        );

        assert_eq!(
            minify("function f(x){return 'a'+('b'+x)}"),
            "function f(x){return\"ab\"+x}"
        );

        assert_eq!(
            minify("function f(x){return(x+1)+'b'}"),
            "function f(x){return x+1+\"b\"}"
        );

        assert_eq!(
            minify("function f(x){return 'a'+(1+x)}"),
            "function f(x){return\"a\"+(1+x)}"
        );

        assert_eq!(
            minify("function f(x){return(1+1)+'b'}"),
            "function f(x){return\"2b\"}"
        );
    }

    #[test]
    fn string_prototype_patching() {
        assert_eq!(
            minify("String.prototype.charAt=g;function f(){return'abc'.charAt(0)}"),
            "function f(){return\"abc\".charAt(0)}String.prototype.charAt=g;"
        );

        let input = "globalThis.String.prototype.charAt=g;function f(){return'abc'.charAt(0)}";
        let output = minify(input);
        assert_eq!(
            output,
            "function f(){return\"abc\".charAt(0)}globalThis.String.prototype.charAt=g;"
        );

        assert_eq!(
            minify("function f(){return'abc'.charAt(0)}"),
            "function f(){return\"a\"}"
        );
    }

    #[test]
    fn concat_to_template_literals() {
        let es5 = CompressOptions {
            target: 5,
            ..CompressOptions::default()
        };
        let unpristine = CompressOptions {
            pristine_globals: false,
            ..CompressOptions::default()
        };

        assert_eq!(
            minify("function f(name){return''.concat(name,'-picker-').concat(name,'-clear')}"),
            "function f(name){return`${name}-picker-${name}-clear`}"
        );

        assert_eq!(
            minify("function f(a){return''.concat(a)}"),
            "function f(a){return`${a}`}"
        );

        assert_eq!(
            minify("function f(a,b){return''.concat(a,b)}"),
            "function f(a,b){return`${a}${b}`}"
        );

        assert_eq!(
            minify("function f(a,b){return''.concat(a(),b())}"),
            "function f(a,b){return\"\".concat(a(),b())}"
        );

        assert_eq!(
            minify("function f(a,b){return''.concat(a(),'-',b)}"),
            "function f(a,b){return`${a()}-${b}`}"
        );

        assert_eq!(
            minify("function f(o){let x=1;x=2;return''.concat(o,x)}"),
            "function f(o){let x=1;return x=2,\"\".concat(o,x)}"
        );

        assert_eq!(
            minify("function f(x){return'$'.concat('{',x)}"),
            "function f(x){return`\\${${x}`}"
        );

        assert_eq!(
            minify("function f(x){return'`a`b`c`d`e`f`'.concat(x)}"),
            "function f(x){return\"`a`b`c`d`e`f`\".concat(x)}"
        );

        assert_eq!(
            minify_with("function f(name){return''.concat(name,'-picker-')}", es5),
            "function f(name){return\"\".concat(name,\"-picker-\")}"
        );

        assert_eq!(
            minify_with(
                "function f(name){return''.concat(name,'-picker-')}",
                unpristine
            ),
            "function f(name){return\"\".concat(name,\"-picker-\")}"
        );
    }
    #[test]
    fn template_keys_and_interpolations() {
        assert_eq!(
            minify("function f(a){return a[`foo`]}"),
            "function f(a){return a.foo}"
        );

        assert_eq!(
            minify("function f(a){return a[`404`]}"),
            "function f(a){return a[404]}"
        );

        assert_eq!(
            minify("function f(v){return {[`foo`]:v,[`a-b`]:1,[`__proto__`]:v}}"),
            "function f(v){return{foo:v,\"a-b\":1,[`__proto__`]:v}}"
        );

        assert_eq!(
            minify("function f(o){const {[`foo`]:a}=o;return a}"),
            "function f(o){let{foo:a}=o;return a}"
        );

        assert_eq!(
            minify("function f(x){return `a${1}b${x}c${'d'}`}"),
            "function f(x){return`a1b${x}cd`}"
        );

        assert_eq!(
            minify("function f(x){return `a${`b${x}c`}d`}"),
            "function f(x){return`ab${x}cd`}"
        );

        assert_eq!(
            minify("function f(){return `line1\n${'line2'}\nline3`}"),
            "function f(){return`line1\nline2\nline3`}"
        );

        assert_eq!(
            minify("function f(){return `a\\`b`}"),
            "function f(){return\"a`b\"}"
        );

        assert_eq!(
            minify("function f(){return `a\\`b\\n\\n\\n`}"),
            "function f(){return`a\\`b\n\n\n`}"
        );

        assert_eq!(
            minify("function f(x){return tag`a${1}b${x}`}"),
            "function f(x){return tag`a${1}b${x}`}"
        );
    }

    #[test]
    fn array_literal_join() {
        let unpristine = CompressOptions {
            pristine_globals: false,
            ..CompressOptions::default()
        };

        assert_eq!(
            minify("function f(){return['a','b','c'].join('-')}"),
            "function f(){return\"a-b-c\"}"
        );

        assert_eq!(
            minify("function f(){return['a','b'].join()}"),
            "function f(){return\"a,b\"}"
        );

        assert_eq!(
            minify("function f(){return['a','b'].join(void 0)}"),
            "function f(){return\"a,b\"}"
        );

        assert_eq!(
            minify("function f(){return[1,null,void 0,!0,'x'].join('|')}"),
            "function f(){return\"1|||true|x\"}"
        );

        assert_eq!(
            minify("function f(){return[].join('-')}"),
            "function f(){return\"\"}"
        );

        assert_eq!(
            minify("function f(x){return[x,'a','b'].join('-')}"),
            "function f(x){return[x,\"a-b\"].join(\"-\")}"
        );

        assert_eq!(
            minify("function f(x,y){return[x,y].join(',')}"),
            "function f(x,y){return[x,y].join()}"
        );

        assert_eq!(
            minify("function f(x,y){return[x,y].join(void 0)}"),
            "function f(x,y){return[x,y].join()}"
        );

        assert_eq!(
            minify("function f(x){return[...x].join(',')}"),
            "function f(x){return[...x].join()}"
        );

        assert_eq!(
            minify("function f(){return[1,1,1,1].join('very-long-separator')}"),
            "function f(){return[1,1,1,1].join(\"very-long-separator\")}"
        );

        let input = "Object.prototype[0]='inherited';console.log([,].join())";
        let output = minify(input);
        assert_eq!(
            output,
            "Object.prototype[0]=\"inherited\",console.log([,].join());"
        );

        assert_eq!(
            minify("function f(){return['a',,'b'].join('-')}"),
            "function f(){return[\"a\",,\"b\"].join(\"-\")}"
        );

        assert_eq!(
            minify("function f(x){return['a','b',,x].join('-')}"),
            "function f(x){return[\"a\",\"b\",,x].join(\"-\")}"
        );

        assert_eq!(
            minify("function f(x){return['a','b'].join(x)}"),
            "function f(x){return[\"a\",\"b\"].join(x)}"
        );

        assert_eq!(
            minify("function f(){return[1n,2n].join(',')}"),
            "function f(){return[1n,2n].join()}"
        );

        assert_eq!(
            minify("Array.prototype.join=g;function f(){return['a','b'].join('-')}"),
            "function f(){return[\"a\",\"b\"].join(\"-\")}Array.prototype.join=g;"
        );

        let input = "globalThis.Array.prototype.join=()=>'x';console.log(['a','b'].join('-'))";
        let output = minify(input);
        assert_eq!(
            output,
            "globalThis.Array.prototype.join=()=>\"x\",console.log([\"a\",\"b\"].join(\"-\"));"
        );

        let input = "window['Array']['prototype'].join=g;function f(){return['a','b'].join('-')}";
        let output = minify(input);
        assert_eq!(
            output,
            "function f(){return[\"a\",\"b\"].join(\"-\")}window.Array.prototype.join=g;"
        );

        let input = "function f(){eval('');return['a','b'].join('-')}Array.prototype.join=g";
        let output = minify(input);
        assert_eq!(
            output,
            "function f(){return eval(\"\"),[\"a\",\"b\"].join(\"-\")}Array.prototype.join=g;"
        );

        assert_eq!(
            minify_with("function f(){return['a','b'].join('-')}", unpristine),
            "function f(){return[\"a\",\"b\"].join(\"-\")}"
        );
    }

    #[test]
    fn extended_string_methods_and_from_codes() {
        assert_eq!(
            minify("function f(){return'ab'.repeat(3)}"),
            "function f(){return\"ababab\"}"
        );

        assert_eq!(
            minify("function f(){return'0'.repeat(24)}"),
            "function f(){return\"0\".repeat(24)}"
        );

        assert_eq!(
            minify("function f(){return'a'.repeat(-1)}"),
            "function f(){return\"a\".repeat(-1)}"
        );

        assert_eq!(
            minify("function f(){return'  ab  '.trimStart()}"),
            "function f(){return\"ab  \"}"
        );

        assert_eq!(
            minify("function f(){return'  ab  '.trimEnd()}"),
            "function f(){return\"  ab\"}"
        );

        assert_eq!(
            minify("function f(){return'ab'.padStart(5,'0')}"),
            "function f(){return\"000ab\"}"
        );

        assert_eq!(
            minify("function f(){return'ab'.padEnd(5)}"),
            "function f(){return\"ab   \"}"
        );

        assert_eq!(
            minify("function f(){return'ab'.padStart(40)}"),
            "function f(){return\"ab\".padStart(40)}"
        );

        assert_eq!(
            minify("function f(){return'ab'.codePointAt(1)}"),
            "function f(){return 98}"
        );

        assert_eq!(
            minify("function f(){return'𐀀'.codePointAt(0)}"),
            "function f(){return 65536}"
        );

        assert_eq!(
            minify("function f(){return'ab'.codePointAt(5)}"),
            "function f(){}"
        );

        assert_eq!(
            minify("function f(){return'ab'.at(-1)}"),
            "function f(){return\"b\"}"
        );

        assert_eq!(minify("function f(){return'ab'.at(5)}"), "function f(){}");

        assert_eq!(
            minify("function f(){return'a.b.c'.replace('.','$$')}"),
            "function f(){return\"a$b.c\"}"
        );

        assert_eq!(
            minify("function f(){return'a.b.c'.replaceAll('.','-')}"),
            "function f(){return\"a-b-c\"}"
        );

        assert_eq!(
            minify("function f(){return'a,b'.split(',')}"),
            "function f(){return[\"a\",\"b\"]}"
        );

        assert_eq!(
            minify("function f(){return''.split('')}"),
            "function f(){return[]}"
        );

        assert_eq!(
            minify("function f(){return''.split(',')}"),
            "function f(){return[\"\"]}"
        );

        assert_eq!(
            minify("function f(){return'a,b,c'.split(',',2)}"),
            "function f(){return[\"a\",\"b\"]}"
        );

        assert_eq!(
            minify("function f(){return'a|b|c|d|e|f|g|h|i|j'.split('|')}"),
            "function f(){return\"a|b|c|d|e|f|g|h|i|j\".split(\"|\")}"
        );

        assert_eq!(
            minify("function f(){return String.fromCharCode(65,66)}"),
            "function f(){return\"AB\"}"
        );

        assert_eq!(
            minify("function f(){return String.fromCodePoint(65,65536)}"),
            "function f(){return\"A𐀀\"}"
        );

        assert_eq!(
            minify("function f(){return String.fromCodePoint(-1)}"),
            "function f(){return String.fromCodePoint(-1)}"
        );

        assert_eq!(
            minify("String.fromCharCode=g;function f(){return String.fromCharCode(65)}"),
            "function f(){return String.fromCharCode(65)}String.fromCharCode=g;"
        );

        let input = "const S=globalThis.String;S.fromCharCode=g;function f(){return String.fromCharCode(65)}";
        assert_eq!(
            minify(input),
            "function f(){return String.fromCharCode(65)}let S=globalThis.String;S.fromCharCode=g;"
        );

        let input = "const S=window['String'];S.fromCharCode=g;function f(){return String.fromCharCode(65)}";
        assert_eq!(
            minify(input),
            "function f(){return String.fromCharCode(65)}let S=window.String;S.fromCharCode=g;"
        );

        let input = "function patch(S){S.fromCharCode=()=>'patched'}patch(globalThis.String);console.log(String.fromCharCode(65))";
        assert_eq!(
            minify(input),
            "function patch(S){S.fromCharCode=()=>\"patched\"}patch(globalThis.String),console.log(String.fromCharCode(65));"
        );
    }
}
