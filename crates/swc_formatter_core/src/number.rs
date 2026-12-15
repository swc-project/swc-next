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
    if raw.len() == 1
        || raw
            .strip_prefix('-')
            .unwrap_or(raw)
            .as_bytes()
            .iter()
            .all(u8::is_ascii_digit)
    {
        return Cow::Borrowed(raw);
    }
    format_decimal(raw)
}

fn format_decimal(raw: &str) -> Cow<'_, str> {
    let (mantissa, exponent) = match raw.find(['e', 'E']) {
        Some(index) => raw.split_at(index),
        None => (raw, ""),
    };
    let (integer, fraction) = match mantissa.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (mantissa, None),
    };
    let normalized_integer = if integer.is_empty() { "0" } else { integer };
    let normalized_fraction = fraction.filter(|text| !text.is_empty()).map(|text| {
        if text.bytes().all(|byte| byte.is_ascii_digit()) {
            let trimmed = text.trim_end_matches('0');
            if trimmed.is_empty() { "0" } else { trimmed }
        } else {
            text
        }
    });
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
