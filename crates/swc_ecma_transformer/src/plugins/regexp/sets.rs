//! Evaluate v-mode classes of single code points. Keep strings and unknown
//! syntax intact. An explicit stack handles nested classes without recursion.

use icu_collections::codepointinvlist::{
    CodePointInversionList, CodePointInversionListBuilder as Builder,
};

use super::{properties, unicode_fold};

type Set = CodePointInversionList<'static>;

#[derive(Clone, Copy, PartialEq)]
enum Operation {
    Union,
    Intersect,
    Subtract,
}

#[derive(Default)]
struct Class {
    values: Builder,
    negative: bool,
    populated: bool,
    pending_fold: bool,
    operation: Option<Operation>,
}

impl Class {
    fn new(rest: &mut &str) -> Self {
        Self {
            negative: eat(rest, "^"),
            ..Self::default()
        }
    }

    // A class cannot mix different set operations or apply them directly to
    // a range. A nested class constitutes one operand in its parent.
    fn operation(&mut self, op: Operation) -> Option<()> {
        if self.operation.is_some_and(|current| current != op) {
            return None;
        }
        if op != Operation::Union {
            self.close_ranges();
        }
        self.operation = Some(op);
        Some(())
    }

    fn insert(&mut self, operand: &Set) {
        match self.operation.unwrap_or(Operation::Union) {
            Operation::Union => self.values.add_set(operand),
            Operation::Intersect => self.values.retain_set(operand),
            Operation::Subtract => self.values.remove_set(operand),
        }
        self.populated = true;
    }

    fn range(&mut self, first: u32, last: u32, insensitive: bool) {
        match self.operation.unwrap_or(Operation::Union) {
            Operation::Union => {
                self.values.add_range32(first..=last);
                self.pending_fold |= insensitive;
            }
            _ if insensitive => {
                // A direct operand of && or -- can only be a single character.
                let mut values = Builder::new();
                values.add32(first);
                for &cp in unicode_fold::equivalents(first) {
                    values.add32(cp);
                }
                self.insert(&values.build());
            }
            Operation::Intersect => self.values.retain_range32(first..=last),
            Operation::Subtract => self.values.remove_range32(first..=last),
        }
        self.populated = true;
    }

    // Folding distributes over union. Batch adjacent literal ranges and
    // close them before intersection, subtraction or negation.
    fn close_ranges(&mut self) {
        if self.pending_fold {
            fold(&mut self.values);
            self.pending_fold = false;
        }
    }

    fn finish(mut self) -> Set {
        self.close_ranges();
        if self.negative {
            self.values.complement();
        }
        self.values.build()
    }
}

fn fold(values: &mut Builder) {
    let original = std::mem::take(values).build();
    values.add_set(&original);
    unicode_fold::close(&original, values);
}

fn property(name: &str, negative: bool, insensitive: bool) -> Option<Set> {
    // Engines distinguish \p{ASCII} from [\x00-\x7F] under iv. Changing
    // to iu or expanding the property would change the matches.
    if insensitive && name == "ASCII" {
        return None;
    }
    let mut values = Builder::new();
    for range in properties::ranges(name)? {
        values.add_range32(range);
    }
    if insensitive {
        fold(&mut values);
    }
    if negative {
        values.complement();
    }
    Some(values.build())
}

fn emit(input: &Set) -> String {
    let mut out = String::from("[");
    for range in input.iter_ranges() {
        properties::emit_range(&mut out, *range.start(), *range.end());
    }
    out.push(']');
    out
}

pub(super) fn property_atom(
    pattern: &str,
    start: usize,
    lower_properties: bool,
    insensitive: bool,
) -> Option<(usize, Option<String>)> {
    let (name, rest) = pattern[start + 3..].split_once('}')?;
    let negative = pattern.as_bytes()[start + 1] == b'P';
    let set = property(name, negative, insensitive)?;
    let rewrite = lower_properties || negative && insensitive;
    Some((pattern.len() - rest.len(), rewrite.then(|| emit(&set))))
}

/// A compatible class keeps its spelling, including properties supported
/// by the target. Only set expressions that need a rewrite emit ranges.
pub(super) fn lower(
    pattern: &str,
    start: usize,
    lower_properties: bool,
    insensitive: bool,
) -> Option<(usize, Option<String>)> {
    let mut rest = &pattern[start + 1..];
    let mut parents: Vec<Class> = Vec::new();
    let mut class = Class::new(&mut rest);
    let mut changed = false;
    loop {
        if eat(&mut rest, "]") {
            let end = pattern.len() - rest.len();
            if !changed {
                return Some((end, None));
            }
            let result = class.finish();
            if let Some(mut parent) = parents.pop() {
                parent.insert(&result);
                class = parent;
                continue;
            }
            return Some((end, Some(emit(&result))));
        }

        if class.populated {
            let op = if eat(&mut rest, "&&") {
                if rest.starts_with('&') {
                    return None;
                }
                Operation::Intersect
            } else if eat(&mut rest, "--") {
                Operation::Subtract
            } else {
                Operation::Union
            };
            class.operation(op)?;
            changed |= op != Operation::Union;
        }
        if eat(&mut rest, "[") {
            changed = true;
            parents.push(class);
            class = Class::new(&mut rest);
            continue;
        }
        if let Some(escaped) = rest.strip_prefix('\\') {
            match escaped.as_bytes() {
                [b'p' | b'P', b'{', ..] => {
                    let (name, tail) = escaped[2..].split_once('}')?;
                    let negative = escaped.starts_with('P');
                    changed |= lower_properties || negative && insensitive;
                    class.insert(&property(name, negative, insensitive)?);
                    rest = tail;
                    continue;
                }
                [letter @ (b'd' | b'D' | b's' | b'S' | b'w' | b'W'), ..] => {
                    class.insert(&shorthand(*letter, insensitive));
                    rest = &escaped[1..];
                    continue;
                }
                [b'q', b'{', ..] => {
                    changed = true;
                    rest = &escaped[2..];
                    let mut values = Builder::new();
                    loop {
                        let cp = character(&mut rest, &mut changed)?;
                        // Engines disagree on whether an individual cased
                        // alternative in \q should match all variants under iv.
                        if insensitive && !unicode_fold::equivalents(cp).is_empty() {
                            return None;
                        }
                        values.add32(cp);
                        if eat(&mut rest, "}") {
                            break;
                        }
                        if !eat(&mut rest, "|") {
                            return None;
                        }
                    }
                    class.insert(&values.build());
                    continue;
                }
                _ => {}
            }
        }

        let first = character(&mut rest, &mut changed)?;
        let last = if !rest.starts_with("--") && eat(&mut rest, "-") {
            class.operation(Operation::Union)?;
            character(&mut rest, &mut changed)?
        } else {
            first
        };
        if first > last {
            return None;
        }
        class.range(first, last, insensitive);
    }
}

fn shorthand(letter: u8, insensitive: bool) -> Set {
    let mut values = Builder::new();
    match letter.to_ascii_lowercase() {
        b'd' => values.add_range('0'..='9'),
        b'w' => {
            values.add_range('0'..='9');
            values.add_range('A'..='Z');
            values.add_char('_');
            values.add_range('a'..='z');
            if insensitive {
                fold(&mut values);
            }
        }
        _ => {
            // ECMAScript space includes BOM but excludes NEXT LINE.
            let spaces =
                icu_properties::CodePointSetData::new::<icu_properties::props::WhiteSpace>();
            for range in spaces.iter_ranges() {
                values.add_range32(range);
            }
            values.remove32(0x85);
            values.add32(0xfeff);
        }
    }
    if letter.is_ascii_uppercase() {
        values.complement();
    }
    values.build()
}

fn eat(rest: &mut &str, token: &str) -> bool {
    if let Some(tail) = rest.strip_prefix(token) {
        *rest = tail;
        true
    } else {
        false
    }
}

fn take(rest: &mut &str) -> Option<char> {
    let ch = rest.chars().next()?;
    *rest = &rest[ch.len_utf8()..];
    Some(ch)
}

fn character(rest: &mut &str, changed: &mut bool) -> Option<u32> {
    let ch = take(rest)?;
    if ch != '\\' {
        if "()[]{}/-|".contains(ch) || ("&!#$%*+,.:;<=>?@^`~".contains(ch) && rest.starts_with(ch))
        {
            return None;
        }
        return Some(ch as u32);
    }
    Some(match take(rest)? {
        'b' => 8,
        't' => 9,
        'n' => 10,
        'v' => 11,
        'f' => 12,
        'r' => 13,
        '0' if !rest.starts_with(|c: char| c.is_ascii_digit()) => 0,
        'c' => {
            let next = take(rest)?;
            if !next.is_ascii_alphabetic() {
                return None;
            }
            next as u32 & 31
        }
        'x' => hex(rest, 2)?,
        'u' if eat(rest, "{") => {
            let end = rest.find('}')?;
            let cp = hex(rest, end)?;
            if cp > 0x10ffff {
                return None;
            }
            *rest = &rest[1..];
            cp
        }
        'u' => {
            let lead = hex(rest, 4)?;
            if (0xd800..=0xdbff).contains(&lead)
                && let Some(mut tail) = rest.strip_prefix(r"\u")
                && let Some(trail @ 0xdc00..=0xdfff) = hex(&mut tail, 4)
            {
                *rest = tail;
                return Some(0x10000 + ((lead - 0xd800) << 10) + (trail - 0xdc00));
            }
            lead
        }
        ch if r"^$\.*+?()[]{}|/-".contains(ch) => ch as u32,
        ch if "&!#%,:;<=>@`~".contains(ch) => {
            *changed = true;
            ch as u32
        }
        _ => return None,
    })
}

fn hex(rest: &mut &str, len: usize) -> Option<u32> {
    let (digits, tail) = rest.split_at_checked(len)?;
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    *rest = tail;
    u32::from_str_radix(digits, 16).ok()
}
