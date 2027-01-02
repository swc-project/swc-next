//! Resolve flags from their lexical scopes before emitting changes. A target
//! without lookbehind can still handle a scoped start anchor by promoting m
//! to the whole pattern when every start anchor uses the same mode.
//!
//! `cargo run --example regexp_modifiers`
//!
//! ```js
#![doc = include_str!("../../../examples/regexp_modifiers/input.js")]
//! ```

use swc_next_ecma_ast::{Ast, RegExpLiteral};

use super::{
    captures::{Captures, Output},
    case_fold,
};

#[derive(Clone, Copy, Default)]
struct Flags {
    insensitive: bool,
    multiline: bool,
    dot_all: bool,
}

impl Flags {
    fn parse(mut self, flags: &[u8]) -> Self {
        let mut enable = true;
        for flag in flags {
            match flag {
                b'-' => enable = false,
                b'i' => self.insensitive = enable,
                b'm' => self.multiline = enable,
                b's' => self.dot_all = enable,
                _ => {}
            }
        }
        self
    }
}

#[derive(Default)]
struct Uses {
    enabled: bool,
    disabled: bool,
}

impl Uses {
    fn record(&mut self, enabled: bool) {
        self.enabled |= enabled;
        self.disabled |= !enabled;
    }

    fn mixed(&self) -> bool {
        self.enabled && self.disabled
    }

    fn preferred(&self, default: bool) -> bool {
        if self.enabled == self.disabled {
            default
        } else {
            self.enabled
        }
    }
}

enum Change {
    Modifiers(usize),
    Dot(bool),
    Anchor(bool),
    FoldLetter,
    FoldClass(String),
    Replace(usize, String),
}

#[derive(Default)]
pub(super) struct Modifiers {
    global: Flags,
    scope: Flags,
    parents: Vec<(usize, Flags)>,
    depth: usize,
    changes: Vec<(usize, Change)>,
    insensitive: Uses,
    starts: Uses,
    ends: Uses,
    remove_s: bool,
    lower_sets: bool,
    strip_groups: bool,
    found: bool,
    unicode: bool,
    unsupported: bool,
}

impl Modifiers {
    pub(super) fn new(flags: &str, remove_s: bool, strip_groups: bool, lower_sets: bool) -> Self {
        let global = Flags::default().parse(flags.as_bytes());
        Self {
            global,
            scope: global,
            remove_s,
            lower_sets,
            strip_groups,
            unicode: flags.contains(['u', 'v']),
            ..Self::default()
        }
    }

    pub(super) fn needed(&self) -> bool {
        self.remove_s || self.lower_sets || self.found
    }

    pub(super) fn insensitive(&self) -> bool {
        self.scope.insensitive
    }

    pub(super) fn replace(&mut self, offset: usize, end: usize, text: String) {
        if self.strip_groups {
            self.opaque();
        }
        self.found = true;
        self.changes.push((offset, Change::Replace(end, text)));
    }

    pub(super) fn replace_set(&mut self, offset: usize, end: usize, text: String) {
        // A folded set already contains every case variant. It can move out
        // of a local i scope even when the rest of the pattern is sensitive.
        if self.scope.insensitive {
            self.found = true;
            self.changes.push((offset, Change::Replace(end, text)));
        } else {
            self.replace(offset, end, text);
        }
    }

    pub(super) fn open(&mut self) {
        self.depth += 1;
    }

    pub(super) fn set(&mut self, offset: usize, flags: &[u8]) {
        if flags == b"-"
            || flags.iter().enumerate().any(|(i, flag)| {
                !matches!(flag, b'i' | b'm' | b's' | b'-') || flags[..i].contains(flag)
            })
        {
            self.unsupported = true;
            return;
        }
        self.parents.push((self.depth, self.scope));
        self.scope = self.scope.parse(flags);
        if self.strip_groups {
            self.found = true;
            self.changes.push((offset, Change::Modifiers(flags.len())));
        } else if flags.contains(&b's') {
            // This native scope already controls its dots. Suppress edits
            // whether the global s flag is retained or removed.
            self.scope.dot_all = self.global.dot_all && !self.remove_s;
        }
    }

    pub(super) fn close(&mut self) {
        if let Some((_, parent)) = self.parents.pop_if(|(depth, _)| *depth == self.depth) {
            self.scope = parent;
        }
        self.depth = self.depth.saturating_sub(1);
    }

    pub(super) fn class(&mut self, end: usize, body: &[u8]) {
        if !self.strip_groups {
            return;
        }
        if let Some(extra) = case_fold::class(body, self.unicode) {
            if extra.is_empty() {
                return;
            }
            if self.scope.insensitive {
                self.changes.push((end, Change::FoldClass(extra)));
                return;
            }
        }
        self.opaque();
    }

    // Escapes, non-ASCII text and complex classes can depend on Unicode
    // canonicalization or backreference matching. Keep their original mode.
    fn opaque(&mut self) {
        self.insensitive.record(self.scope.insensitive);
        self.unsupported |= self.scope.insensitive && !self.global.insensitive;
    }

    pub(super) fn atom(&mut self, offset: usize, byte: u8) {
        let change = match byte {
            b'.' if self.scope.dot_all != (self.global.dot_all && !self.remove_s) => {
                Change::Dot(self.scope.dot_all)
            }
            _ if !self.strip_groups => return,
            b'^' => {
                self.starts.record(self.scope.multiline);
                Change::Anchor(self.scope.multiline)
            }
            b'$' => {
                self.ends.record(self.scope.multiline);
                Change::Anchor(self.scope.multiline)
            }
            b'a'..=b'z' | b'A'..=b'Z' if self.scope.insensitive => Change::FoldLetter,
            b'a'..=b'z' | b'A'..=b'Z' => {
                self.insensitive.record(false);
                return;
            }
            b'\\' | 128.. => {
                self.opaque();
                return;
            }
            _ => return,
        };
        self.changes.push((offset, change));
    }

    /// A failed rewrite keeps the original pattern and flags together.
    pub(super) fn apply(
        self,
        regex: RegExpLiteral,
        lookbehind: bool,
        captures: Option<&Captures<'_>>,
        ast: &mut Ast<'_>,
    ) -> bool {
        if !self.needed() && captures.is_none() {
            return true;
        }
        if self.unsupported || self.insensitive.mixed() || self.starts.mixed() && !lookbehind {
            return false;
        }

        let mut global = self.global;
        global.dot_all &= !self.remove_s;
        global.insensitive = self.insensitive.preferred(global.insensitive);
        global.multiline = self.starts.preferred(self.ends.preferred(global.multiline));

        let pattern = ast.get_utf8(regex.pattern(ast));
        let flags = ast.get_utf8(regex.flags(ast));
        let mut output = Output::new(pattern, captures);
        for (offset, change) in self.changes {
            let (start, end, replacement) = match change {
                // Retain the non-capturing group and any quantifier.
                Change::Modifiers(len) => (offset + 2, offset + 2 + len, ""),
                Change::Dot(enabled) => {
                    // A negated empty class consumes one code point with u
                    // or v and one UTF-16 code unit otherwise, just like dot.
                    let class = if enabled {
                        "[^]"
                    } else if self.unicode {
                        // Retain a Unicode dot for astral characters. Some
                        // engines count a negated class before $ in code units.
                        r"(?:(?![\n\r\u2028\u2029]).)"
                    } else {
                        r"[^\n\r\u2028\u2029]"
                    };
                    (offset, offset + 1, class)
                }
                Change::Anchor(enabled) if enabled != global.multiline => {
                    let anchor = match (pattern.as_bytes()[offset], enabled) {
                        (b'^', true) => r"(?<=^|[\n\r\u2028\u2029])",
                        (b'^', false) => "(?<![^])",
                        (_, true) => r"(?=$|[\n\r\u2028\u2029])",
                        (_, false) => "(?![^])",
                    };
                    (offset, offset + 1, anchor)
                }
                Change::FoldLetter if !global.insensitive => {
                    case_fold::letter(
                        output.edit(offset..offset + 1),
                        pattern.as_bytes()[offset],
                        self.unicode,
                    );
                    continue;
                }
                Change::FoldClass(ref extra) if !global.insensitive => {
                    (offset, offset, extra.as_str())
                }
                Change::Replace(end, ref text) => (offset, end, text.as_str()),
                _ => continue,
            };
            output.edit(start..end).push_str(replacement);
        }
        if let Some(output) = output.finish() {
            let pattern = ast.add_utf8(&output);
            regex.set_pattern(ast, pattern);
        }
        if self.remove_s
            || self.lower_sets
            || global.insensitive != self.global.insensitive
            || global.multiline != self.global.multiline
        {
            let mut next = String::with_capacity(flags.len());
            for flag in flags.chars() {
                match flag {
                    'i' | 'm' | 's' => {}
                    'v' if self.lower_sets => next.push('u'),
                    _ => next.push(flag),
                }
            }
            if global.insensitive {
                next.push('i');
            }
            if global.multiline {
                next.push('m');
            }
            if global.dot_all {
                next.push('s');
            }
            let flags = ast.add_utf8(&next);
            regex.set_flags(ast, flags);
        }
        true
    }
}
