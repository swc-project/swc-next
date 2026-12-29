//! Decimal components retain their source spelling unless normalization is needed.

use std::borrow::Cow;

struct Exponent<'a> {
    sign: &'a str,
    digits: &'a str,
}

/// Normalize a validated decimal literal without converting it to a machine
/// number. This preserves the sign of zero and arbitrarily large exponents.
#[inline]
pub fn format_number(raw: &str) -> Cow<'_, str> {
    if raw.len() == 1 {
        return Cow::Borrowed(raw);
    }
    let mut rest = raw.strip_prefix('-').unwrap_or(raw).as_bytes();
    while let [b'0'..=b'9', tail @ ..] = rest {
        rest = tail;
    }
    if rest.is_empty() {
        return Cow::Borrowed(raw);
    }
    let scanned = raw.len() - rest.len();
    if let [b'.', fraction @ ..] = rest
        && scanned != 0
        && !fraction.is_empty()
        && let Some(len) = fraction_len(fraction)
    {
        // Plain decimals only lose trailing zeros, so their normalized
        // spelling is still a prefix of the input.
        return Cow::Borrowed(&raw[..scanned + 1 + len]);
    }
    format_decimal(raw, scanned)
}

// Keep one fractional digit even for negative zero. A separator or an
// exponent in the suffix requires the full decimal rules.
#[inline]
fn fraction_len(digits: &[u8]) -> Option<usize> {
    let mut len = digits.len();
    while len > 1 && digits[len - 1] == b'0' {
        len -= 1;
    }
    // Exponents usually leave a non-digit close to the end. Check
    // from there, folding whole blocks so the comparisons can vectorize.
    let mut rest = &digits[..len];
    while let Some((head, chunk)) = rest.split_last_chunk::<8>() {
        if !chunk
            .iter()
            .fold(true, |valid, digit| valid & digit.is_ascii_digit())
        {
            return None;
        }
        rest = head;
    }
    rest.iter().rev().all(u8::is_ascii_digit).then_some(len)
}

fn format_decimal(raw: &str, scanned: usize) -> Cow<'_, str> {
    let (mantissa, exponent) = match raw[scanned..].find(['e', 'E']) {
        Some(index) => raw.split_at(scanned + index),
        None => (raw, ""),
    };
    let (integer, fraction) = match mantissa.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (mantissa, None),
    };
    let normalized_integer = if integer.is_empty() { "0" } else { integer };
    let normalized_fraction = fraction
        .filter(|text| !text.is_empty())
        .map(|text| fraction_len(text.as_bytes()).map_or(text, |len| &text[..len]));
    let normalized_exponent = exponent
        .strip_prefix(['e', 'E'])
        .and_then(|text| normalize_exponent(mantissa, text));
    let exponent_unchanged = match &normalized_exponent {
        Some(normalized) => {
            exponent
                .strip_prefix('e')
                .and_then(|text| text.strip_prefix(normalized.sign))
                == Some(normalized.digits)
        }
        None => exponent.is_empty(),
    };
    if integer == normalized_integer && fraction == normalized_fraction && exponent_unchanged {
        return Cow::Borrowed(raw);
    }

    let mut output = String::with_capacity(raw.len() + 1);
    output.push_str(normalized_integer);
    if let Some(fraction) = normalized_fraction {
        output.push('.');
        output.push_str(fraction);
    }
    if let Some(exponent) = normalized_exponent {
        output.push('e');
        output.push_str(exponent.sign);
        output.push_str(exponent.digits);
    }
    Cow::Owned(output)
}

fn normalize_exponent<'a>(mantissa: &str, text: &'a str) -> Option<Exponent<'a>> {
    let mantissa = match mantissa.as_bytes().first() {
        Some(b'+' | b'-') => &mantissa[1..],
        _ => mantissa,
    };
    if !mantissa
        .bytes()
        .all(|byte| byte.is_ascii_digit() || byte == b'.')
    {
        return Some(Exponent {
            sign: "",
            digits: text,
        });
    }
    let (sign, digits) = match text.as_bytes().first() {
        Some(b'-') => ("-", &text[1..]),
        Some(b'+') => ("", &text[1..]),
        _ => ("", text),
    };
    if digits.bytes().all(|byte| byte == b'0') {
        return None;
    }
    let zeros = digits.bytes().take_while(|byte| *byte == b'0').count();
    let remove = if digits.as_bytes().get(zeros).is_some_and(u8::is_ascii_digit) {
        zeros
    } else {
        // A separator after leading zeroes still requires its preceding digit.
        zeros.saturating_sub(1)
    };
    Some(Exponent {
        sign,
        digits: &digits[remove..],
    })
}
