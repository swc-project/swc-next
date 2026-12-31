//! ECMAScript property names use exact aliases. Expansion follows the
//! compiler's Unicode version, which can differ from the runtime's.
//!
//! `cargo run --example unicode_property_regex`
//!
//! ```js
#![doc = include_str!("../../../examples/unicode_property_regex/input.js")]
//! ```

use std::{fmt::Write, ops::RangeInclusive};

use icu_properties::{
    CodePointMapData, CodePointSetData, PropertyParser,
    props::{GeneralCategory, GeneralCategoryGroup, Script},
    script::ScriptWithExtensions,
};

pub(super) fn ranges(name: &str) -> Option<Vec<RangeInclusive<u32>>> {
    if !name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'='))
    {
        return None;
    }
    match name.split_once('=') {
        Some(("General_Category" | "gc", value)) => category(value),
        Some((key @ ("Script" | "sc" | "Script_Extensions" | "scx"), value)) => {
            let script = PropertyParser::<Script>::new().get_strict(value)?;
            let ranges: Vec<_> = if matches!(key, "Script" | "sc") {
                CodePointMapData::<Script>::new()
                    .iter_ranges_for_value(script)
                    .collect()
            } else {
                ScriptWithExtensions::new()
                    .get_script_extensions_ranges(script)
                    .collect()
            };
            // ICU also knows ISO codes such as Jpan and Hrkt. They have
            // no code points and are invalid as ECMAScript script values.
            (!ranges.is_empty()).then_some(ranges)
        }
        Some(_) => None,
        None => match name {
            "ASCII" => Some(std::iter::once(0..=0x7f).collect()),
            "Any" => Some(std::iter::once(0..=0x10ffff).collect()),
            "Assigned" => Some(
                CodePointMapData::<GeneralCategory>::new()
                    .iter_ranges_for_value_complemented(GeneralCategory::Unassigned)
                    .collect(),
            ),
            _ => {
                let alias = if name == "space" { "White_Space" } else { name };
                if let Some(set) = CodePointSetData::new_for_ecma262(alias.as_bytes()) {
                    Some(set.iter_ranges().collect())
                } else {
                    category(name)
                }
            }
        },
    }
}

fn category(name: &str) -> Option<Vec<RangeInclusive<u32>>> {
    let group = PropertyParser::<GeneralCategoryGroup>::new().get_strict(name)?;
    Some(
        CodePointMapData::<GeneralCategory>::new()
            .iter_ranges_for_group(group)
            .collect(),
    )
}

// In u mode \P complements the property before ignoreCase takes effect.
// A negated class would instead complement the case closure, as v does.
pub(super) fn expand(pattern: &str, start: usize, class: Option<usize>) -> Option<(usize, String)> {
    let negative = pattern.as_bytes()[start + 1] == b'P';
    let (name, after) = pattern[start + 3..].split_once('}')?;
    if let Some(class) = class {
        // An escape cannot be an endpoint of a class range. A leading or
        // trailing hyphen is literal, as is a backslash-escaped hyphen.
        let before = &pattern[class..start];
        let before = before.strip_prefix('^').unwrap_or(before);
        if let Some(left) = before.strip_suffix('-')
            && !left.is_empty()
            && left
                .bytes()
                .rev()
                .take_while(|&b| b == b'\\')
                .count()
                .is_multiple_of(2)
        {
            return None;
        }
        if after.starts_with('-') && !after.starts_with("-]") {
            return None;
        }
    }
    let ranges = ranges(name)?;
    let mut out = String::new();
    if class.is_none() {
        out.push('[');
    }
    let mut next = 0;
    for range in ranges {
        let (start, end) = range.into_inner();
        if !negative {
            emit_range(&mut out, start, end);
        } else if next < start {
            emit_range(&mut out, next, start - 1);
        }
        next = end + 1;
    }
    if negative && next <= 0x10ffff {
        emit_range(&mut out, next, 0x10ffff);
    }
    if class.is_none() {
        out.push(']');
    } else if out.is_empty() && !after.starts_with(']') {
        // Removing the empty set can expose a leading caret or join escapes.
        return None;
    }
    Some((pattern.len() - after.len(), out))
}

pub(super) fn emit_range(out: &mut String, start: u32, end: u32) {
    point(out, start);
    if start != end {
        out.push('-');
        point(out, end);
    }
}

fn point(out: &mut String, cp: u32) {
    match cp {
        0..=127 if (cp as u8).is_ascii_alphanumeric() => out.push(cp as u8 as char),
        0..=255 => write!(out, r"\x{cp:02X}").unwrap(),
        // Braces prevent adjacent surrogate escapes from forming a pair.
        0xd800..=0xdfff | 0x10000.. => write!(out, r"\u{{{cp:X}}}").unwrap(),
        _ => write!(out, r"\u{cp:04X}").unwrap(),
    }
}
