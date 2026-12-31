//! Lower scoped flags and dotAll for matching with the literal's own flags.
//! `.source` and `.flags` describe the rewritten expression. Other unsupported
//! syntax uses the constructor and still needs runtime support.
//!
//! `cargo run --example dotall_regex`
//!
//! ```js
#![doc = include_str!("../../examples/dotall_regex/input.js")]
//! ```
//!
//! `cargo run --example sticky_regex`
//!
//! ```js
#![doc = include_str!("../../examples/sticky_regex/input.js")]
//! ```
//!
//! `cargo run --example unicode_regex`
//!
//! ```js
#![doc = include_str!("../../examples/unicode_regex/input.js")]
//! ```
//!
//! `cargo run --example unicode_sets_regex`
//!
//! ```js
#![doc = include_str!("../../examples/unicode_sets_regex/input.js")]
//! ```

mod case_fold;
mod modifiers;

use modifiers::Modifiers;

use std::borrow::Cow;

use rustc_hash::FxHashSet;
use swc_next_allocator::wtf8::{Wtf8, Wtf8Buf};
use swc_next_ecma_ast::{Argument, Ast, DUMMY_SP, Expr, GetSpan, RegExpLiteral};
use swc_next_ecma_parser::decode_string_escapes;

use crate::{Feature, FeatureSet, TransformerOptions, context::TransformCtx};

#[cfg(feature = "checks")]
pub(crate) fn checks(checks: &mut crate::checks::Checks<'_>) {
    use swc_next_ecma_ast::{NodeKind, NodeKindData};

    checks.reject(
        "RegExp",
        &[NodeKind::RegExpLiteral],
        |ast, node, options| {
            let NodeKindData::RegExpLiteral(regex) = node else {
                return false;
            };
            let flags = ast.get_utf8(regex.flags(ast));
            let pattern = ast.get_utf8(regex.pattern(ast));
            let plan = inspect(pattern, flags, options);
            plan.constructor || plan.modifiers.needed()
        },
    );
}

fn flag_features(flags: &str) -> impl Iterator<Item = Feature> + '_ {
    flags.bytes().filter_map(|flag| match flag {
        b'd' => Some(Feature::HasIndicesRegex),
        b's' => Some(Feature::DotAllRegex),
        b'u' => Some(Feature::UnicodeRegex),
        b'v' => Some(Feature::UnicodeSetsRegex),
        b'y' => Some(Feature::StickyRegex),
        _ => None,
    })
}

/// A cheap upper bound on syntax in the literal. Only the lowering hook
/// needs to distinguish real groups from escapes and character classes.
pub(crate) fn record(regex: RegExpLiteral, ast: &Ast<'_>, present: &mut FeatureSet) {
    let flags = ast.get_utf8(regex.flags(ast));
    for flag in flag_features(flags) {
        present.insert(flag);
    }
    let pattern = ast.get_utf8(regex.pattern(ast));
    if pattern.contains("(?") {
        present.insert(Feature::LookbehindAssertion);
        present.insert(Feature::NamedCapturingGroupsRegex);
        if !flags.contains(['u', 'v']) {
            present.insert(Feature::UnicodeGroupNamesRegex);
        }
        present.insert(Feature::DuplicateNamedCapturingGroupsRegex);
        present.insert(Feature::RegexpModifiers);
    }
    if flags.contains(['u', 'v']) && pattern.contains('\\') {
        present.insert(Feature::UnicodePropertyRegex);
    }
}

pub(crate) fn lower(
    regex: RegExpLiteral,
    options: &TransformerOptions,
    ctx: &mut TransformCtx<'_, '_>,
) -> Option<Expr> {
    let flags = ctx.ast.get_utf8(regex.flags(ctx.ast));
    let pattern = ctx.ast.get_utf8(regex.pattern(ctx.ast));
    let plan = inspect(pattern, flags, options);
    let lookbehind = !options.should_lower(Feature::LookbehindAssertion);
    if plan.modifiers.apply(regex, lookbehind, ctx.ast) && !plan.constructor {
        return None;
    }
    let flags = ctx.ast.get_utf8(regex.flags(ctx.ast));
    let callee = ctx.intrinsic("RegExp");
    Some(ctx.add_node(|ast| {
        let pattern =
            ast.expr_string_literal(DUMMY_SP, regex.pattern(ast).into(), ast.empty_utf8());
        let flags = (!flags.is_empty())
            .then(|| ast.expr_string_literal(DUMMY_SP, regex.flags(ast).into(), ast.empty_utf8()));
        let args = ast.add_sub_range(std::iter::once(pattern).chain(flags).map(Argument::Expr));
        ast.expr_new_expression(regex.span(ast), callee, None, args)
    }))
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

struct Plan {
    modifiers: Modifiers,
    constructor: bool,
}

fn inspect(pattern: &str, flags: &str, options: &TransformerOptions) -> Plan {
    let mut remove_s = false;
    let mut constructor = false;
    for feature in flag_features(flags).filter(|&feature| options.should_lower(feature)) {
        if feature == Feature::DotAllRegex {
            remove_s = true;
        } else {
            constructor = true;
        }
    }
    let sets = flags.contains('v');
    let unicode = sets || flags.contains('u');
    let properties =
        unicode && options.should_lower(Feature::UnicodePropertyRegex) && pattern.contains('\\');
    // Most patterns have no special groups. Only collect mode-sensitive
    // atoms when the quick scan finds a possible modifier.
    let mut candidates = pattern.match_indices("(?").peekable();
    let groups = candidates.peek().is_some();
    let strip_groups = options.should_lower(Feature::RegexpModifiers)
        && candidates.any(|(i, _)| {
            matches!(
                pattern.as_bytes()[i + 2..].first(),
                Some(b'i' | b'm' | b's' | b'-')
            )
        });
    let mut plan = Plan {
        modifiers: Modifiers::new(flags, remove_s, strip_groups),
        constructor,
    };
    if !remove_s && !groups && !properties {
        return plan;
    }

    let check_names = !unicode && options.should_lower(Feature::UnicodeGroupNamesRegex);
    let duplicates = options.should_lower(Feature::DuplicateNamedCapturingGroupsRegex);
    let mut names = FxHashSet::default();
    let mut has_named_group = false;
    let mut reference_start = None;
    let mut unicode_reference = false;
    let mut depth = 0_u32;
    let mut class_start = 0;
    let mut bytes = pattern.as_bytes();
    while let Some((&head, tail)) = bytes.split_first() {
        bytes = tail;
        let offset = pattern.len() - tail.len() - 1;
        match head {
            b'\\' => {
                if properties && matches!(bytes, [b'p' | b'P', b'{', ..]) {
                    plan.constructor = true;
                }
                if depth == 0 {
                    plan.modifiers.atom(offset, head);
                    if check_names && bytes.starts_with(b"k<") {
                        reference_start = Some(offset + 3);
                    }
                }
                bytes = bytes.get(1..).unwrap_or_default();
            }
            b'>' if let Some(start) = reference_start.take() => {
                unicode_reference |= requires_unicode_name(&pattern.as_bytes()[start..offset]);
            }
            b'[' if depth == 0 || sets => {
                if depth == 0 {
                    class_start = offset + 1;
                }
                depth += 1;
            }
            b']' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    plan.modifiers
                        .class(offset, &pattern.as_bytes()[class_start..offset]);
                }
            }
            _ if depth != 0 => {}
            b'(' => {
                plan.modifiers.open();
                match bytes {
                    [b'?', b'<', b'=' | b'!', ..] => {
                        plan.constructor |= options.should_lower(Feature::LookbehindAssertion);
                    }
                    [b'?', b'<', rest @ ..] => {
                        let Some(end) = memchr::memchr(b'>', rest) else {
                            break;
                        };
                        has_named_group = true;
                        let start = offset + 3;
                        plan.constructor |= options
                            .should_lower(Feature::NamedCapturingGroupsRegex)
                            || check_names && requires_unicode_name(&rest[..end])
                            || duplicates
                                && !names.insert(capture_name(&pattern[start..start + end]));
                        bytes = &rest[end + 1..];
                    }
                    [b'?', b'i' | b'm' | b's' | b'-', ..] => {
                        let Some(end) = bytes.iter().take(6).position(|&b| b == b':') else {
                            plan.constructor = true;
                            break;
                        };
                        plan.modifiers.set(offset, &bytes[1..end]);
                        bytes = &bytes[end + 1..];
                    }
                    _ => {}
                }
            }
            b')' => plan.modifiers.close(),
            _ => plan.modifiers.atom(offset, head),
        }
    }
    // A reference may precede its group. Without any named capture, \k
    // in a non-Unicode pattern is just an identity escape.
    plan.constructor |= has_named_group && unicode_reference;
    plan
}
