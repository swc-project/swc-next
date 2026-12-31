//! Preserve capture numbers in source order. Only named groups need runtime
//! metadata. Forward references are resolved once every group has an index.
//!
//! `cargo run --example named_capturing_groups_regex`
//!
//! ```js
#![doc = include_str!("../../../examples/named_capturing_groups_regex/input.js")]
//! ```
//!
//! `cargo run --example unicode_group_names_regex`
//!
//! ```js
#![doc = include_str!("../../../examples/unicode_group_names_regex/input.js")]
//! ```
//!
//! `cargo run --example duplicate_named_capturing_groups_regex`
//!
//! ```js
#![doc = include_str!("../../../examples/duplicate_named_capturing_groups_regex/input.js")]
//! ```

use std::{borrow::Cow, ops::Range};

use rustc_hash::FxHashMap;
use swc_next_allocator::wtf8::{Wtf8, Wtf8Buf};
use swc_next_ecma_ast::{Argument, AstUtf8, DUMMY_SP, Expr, GetSpan, RegExpLiteral, is_identifier};
use swc_next_ecma_parser::decode_string_escapes;

use crate::{
    Feature, TransformerOptions,
    context::{HelperKind, TransformCtx},
};

#[derive(Default)]
pub(super) struct Captures<'p> {
    count: u32,
    names: FxHashMap<Cow<'p, Wtf8>, usize>,
    slots: Vec<Slot>,
    sites: Vec<Site<'p>>,
    parents: Vec<Disjunction>,
    lower: bool,
    unicode: bool,
    duplicates: bool,
    unsupported: bool,
}

#[derive(Default)]
struct Disjunction {
    start: usize,
    alternative: usize,
}

#[derive(Default)]
struct Slot {
    first: u32,
    others: Vec<u32>,
    previous: usize,
    references: usize,
}

struct Site<'p> {
    start: usize,
    end: usize,
    kind: Kind<'p>,
}

enum Kind<'p> {
    Capture(u32, Cow<'p, Wtf8>),
    Reference(usize),
}

impl<'p> Captures<'p> {
    pub(super) fn new(options: &TransformerOptions, unicode: bool) -> Option<Box<Self>> {
        let lower = options.should_lower(Feature::NamedCapturingGroupsRegex);
        let unicode = !unicode && options.should_lower(Feature::UnicodeGroupNamesRegex);
        let duplicates = options.should_lower(Feature::DuplicateNamedCapturingGroupsRegex);
        (lower || unicode || duplicates).then(|| {
            Box::new(Self {
                lower,
                unicode,
                duplicates,
                parents: vec![Disjunction::default()],
                ..Default::default()
            })
        })
    }

    pub(super) fn needed(&self) -> bool {
        self.lower && !self.slots.is_empty()
    }

    pub(super) fn open(&mut self, offset: usize, capturing: bool) {
        self.count += u32::from(capturing);
        self.parents.push(Disjunction {
            start: offset + 1,
            alternative: offset + 1,
        });
    }

    pub(super) fn close(&mut self) {
        if self.parents.len() > 1 {
            self.parents.pop();
        }
    }

    pub(super) fn alternative(&mut self, offset: usize) {
        self.parents.last_mut().unwrap().alternative = offset + 1;
    }

    fn slot(&mut self, name: Cow<'p, Wtf8>) -> usize {
        *self.names.entry(name).or_insert_with(|| {
            self.slots.push(Slot::default());
            self.slots.len() - 1
        })
    }

    pub(super) fn group(&mut self, offset: usize, raw: &'p str) {
        self.count += 1;
        let name = self.decode(raw);
        let index = self.slot(name.clone());
        let slot = &mut self.slots[index];
        if slot.first == 0 {
            slot.first = self.count;
        } else {
            self.lower |= self.duplicates;
            // The previous occurrence must lie in an earlier alternative
            // of the innermost disjunction containing both. All still earlier
            // occurrences were separated by this disjunction or an ancestor.
            let shared = self.parents.partition_point(|d| d.start <= slot.previous);
            self.unsupported |= self.parents[shared - 1].alternative <= slot.previous;
            slot.others.push(self.count);
        }
        slot.previous = offset;
        self.sites.push(Site {
            start: offset + 1,
            end: offset + 4 + raw.len(),
            kind: Kind::Capture(self.count, name),
        });
    }

    pub(super) fn reference(&mut self, offset: usize, raw: &'p str) {
        let name = self.decode(raw);
        let slot = self.slot(name);
        self.slots[slot].references += 1;
        self.sites.push(Site {
            start: offset,
            end: offset + 4 + raw.len(),
            kind: Kind::Reference(slot),
        });
    }

    fn decode(&mut self, raw: &'p str) -> Cow<'p, Wtf8> {
        self.lower |= self.unicode && requires_unicode_name(raw.as_bytes());
        let name = capture_name(raw);
        self.unsupported |= !is_identifier(name.as_bytes())
            || memchr::memchr_iter(b'\\', raw.as_bytes()).any(|i| !valid_escape(&raw[i + 1..]));
        name
    }

    pub(super) fn can_lower(&self) -> bool {
        if self.unsupported {
            return false;
        }
        // Bound the expansion when both a name and its references repeat.
        let mut remaining = self.sites.len();
        for slot in &self.slots {
            let extra = slot.references.saturating_mul(slot.others.len());
            if slot.first == 0 || extra > remaining {
                return false;
            }
            remaining -= extra;
        }
        true
    }

    pub(super) fn construct(
        &self,
        regex: RegExpLiteral,
        source: Option<AstUtf8>,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let callee = ctx.helper_reference(HelperKind::NamedRegExp, ctx.current_scope());
        let mut items = Vec::with_capacity(self.slots.len() * 2);
        for site in &self.sites {
            let Kind::Capture(index, name) = &site.kind else {
                continue;
            };
            let index =
                ctx.add_node(|ast| ast.expr_numeric_literal(DUMMY_SP, f64::from(*index), None));
            let name = ctx.ast.add_wtf8(name);
            let name =
                ctx.add_node(|ast| ast.expr_string_literal(DUMMY_SP, name, ast.empty_utf8()));
            items.push(Some(Argument::Expr(index)));
            items.push(Some(Argument::Expr(name)));
        }
        let items = ctx.ast.add_sub_range(items);
        let map = ctx.add_node(|ast| ast.expr_array_expression(DUMMY_SP, items));
        let pattern = regex.pattern(ctx.ast);
        let flags = regex.flags(ctx.ast);
        let mut string = |text: AstUtf8| {
            ctx.add_node(|ast| ast.expr_string_literal(DUMMY_SP, text.into(), ast.empty_utf8()))
        };
        let pattern = string(pattern);
        let flags = string(flags);
        let source = source.map(string);
        let args = ctx.ast.add_sub_range(
            [pattern, flags, map]
                .into_iter()
                .chain(source)
                .map(Argument::Expr),
        );
        ctx.add_node(|ast| ast.expr_new_expression(regex.span(ast), callee, None, args))
    }
}

/// Scope changes and capture names both refer to the original pattern.
/// Interleave their ordered edits while copying each unchanged span once.
pub(super) struct Output<'p> {
    pattern: &'p str,
    sites: &'p [Site<'p>],
    slots: &'p [Slot],
    output: String,
    copied: usize,
}

impl<'p> Output<'p> {
    pub(super) fn new(pattern: &'p str, captures: Option<&'p Captures<'p>>) -> Self {
        Self {
            pattern,
            sites: captures.map_or(&[], |n| &n.sites),
            slots: captures.map_or(&[], |n| &n.slots),
            output: String::new(),
            copied: 0,
        }
    }

    pub(super) fn edit(&mut self, Range { start, end }: Range<usize>) -> &mut String {
        use std::fmt::Write;

        while let Some((site, rest)) = self.sites.split_first()
            && site.start < start
        {
            self.sites = rest;
            self.output.push_str(&self.pattern[self.copied..site.start]);
            self.copied = site.end;
            if let Kind::Reference(index) = site.kind {
                let slot = &self.slots[index];
                // Only one alternative can participate. All other references
                // match the empty string. Keep a quantifier on the full
                // sequence and separate the final number from any digit.
                let wrap = !slot.others.is_empty()
                    || self
                        .pattern
                        .as_bytes()
                        .get(site.end)
                        .is_some_and(u8::is_ascii_digit);
                if wrap {
                    self.output.push_str("(?:");
                }
                write!(self.output, r"\{}", slot.first).unwrap();
                for other in &slot.others {
                    write!(self.output, r"\{other}").unwrap();
                }
                if wrap {
                    self.output.push(')');
                }
            }
        }
        self.output.push_str(&self.pattern[self.copied..start]);
        self.copied = end;
        &mut self.output
    }

    pub(super) fn finish(mut self) -> Option<String> {
        if self.copied == 0 && self.sites.is_empty() {
            return None;
        }
        self.edit(self.pattern.len()..self.pattern.len());
        Some(self.output)
    }
}

/// Capture names compare by their decoded values. Only Unicode escapes
/// are valid in a name, and adjacent surrogate escapes form one code point.
fn capture_name(raw: &str) -> Cow<'_, Wtf8> {
    if !raw.contains('\\') {
        return Cow::Borrowed(Wtf8::from_str(raw));
    }
    let mut name = Wtf8Buf::with_capacity(raw.len());
    decode_string_escapes(raw, &mut name);
    Cow::Owned(name)
}

// The string decoder also accepts identity escapes. A malformed name must
// still fail to compile, even when its decoded text looks like an identifier.
fn valid_escape(raw: &str) -> bool {
    let Some(raw) = raw.strip_prefix('u') else {
        return false;
    };
    if let Some(braced) = raw.strip_prefix('{') {
        let Some((hex, _)) = braced.split_once('}') else {
            return false;
        };
        // Surrogates can pair only in the fixed-width form.
        return hex.as_bytes().iter().all(u8::is_ascii_hexdigit)
            && u32::from_str_radix(hex, 16)
                .ok()
                .and_then(char::from_u32)
                .is_some();
    }
    raw.as_bytes()
        .get(..4)
        .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit))
}

// Engines that read group names one code unit at a time already accept
// a plain BMP escape such as \u0078 in non-Unicode patterns.
fn requires_unicode_name(name: &[u8]) -> bool {
    name.iter().any(|&byte| byte >= 0xf0)
        || memchr::memchr_iter(b'\\', name).any(|pos| {
            matches!(
                &name[pos..],
                [b'\\', b'u', b'{', ..]
                    | [
                        b'\\',
                        b'u',
                        b'd' | b'D',
                        b'8' | b'9' | b'a' | b'A' | b'b' | b'B',
                        ..
                    ]
            )
        })
}
