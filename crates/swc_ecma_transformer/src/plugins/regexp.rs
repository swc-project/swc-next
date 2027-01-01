//! Lower scoped flags, dotAll, named captures, Unicode properties and sets.
//! Rewrites can change `.source` and `.flags`. Named captures use a RegExp
//! subclass, so a plain `new RegExp(re)` copy loses the group names. Other
//! unsupported syntax uses the constructor and still needs runtime support.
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

mod captures;
mod case_fold;
mod modifiers;
mod properties;
mod sets;
mod unicode_fold;

use captures::Captures;
use modifiers::Modifiers;

use swc_next_ecma_ast::{Argument, Ast, DUMMY_SP, Expr, GetSpan, RegExpLiteral};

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
            plan.constructor || plan.modifiers.needed() || plan.captures.is_some_and(|n| n.needed())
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

pub(crate) fn features(regex: RegExpLiteral, ast: &Ast<'_>) -> FeatureSet {
    let flags = ast.get_utf8(regex.flags(ast));
    let pattern = ast.get_utf8(regex.pattern(ast));
    let mut present = pattern_features(pattern, flags.contains(['u', 'v']));
    for flag in flag_features(flags) {
        present.insert(flag);
    }
    present
}

/// An upper bound shared by preparation and the detailed regexp scan.
/// Ordinary lookahead and noncapturing groups need no rewrite. Escapes,
/// character classes and the actual group names are checked during lowering.
fn pattern_features(pattern: &str, unicode: bool) -> FeatureSet {
    let mut present = FeatureSet::empty();
    for (offset, _) in pattern.match_indices("(?") {
        match &pattern.as_bytes()[offset + 2..] {
            [b'<', b'=' | b'!', ..] => present.insert(Feature::LookbehindAssertion),
            [b'<', ..] => {
                if present.contains(Feature::NamedCapturingGroupsRegex) {
                    present.insert(Feature::DuplicateNamedCapturingGroupsRegex);
                }
                present.insert(Feature::NamedCapturingGroupsRegex);
            }
            [b'i' | b'm' | b's' | b'-', ..] => present.insert(Feature::RegexpModifiers),
            _ => {}
        }
    }
    if !unicode
        && present.contains(Feature::NamedCapturingGroupsRegex)
        && captures::requires_unicode_name(pattern.as_bytes())
    {
        present.insert(Feature::UnicodeGroupNamesRegex);
    }
    if unicode && (pattern.contains(r"\p{") || pattern.contains(r"\P{")) {
        present.insert(Feature::UnicodePropertyRegex);
    }
    present
}

pub(crate) fn lower(
    regex: RegExpLiteral,
    options: &TransformerOptions,
    ctx: &mut TransformCtx<'_, '_>,
) -> Option<Expr> {
    let flags = ctx.ast.get_utf8(regex.flags(ctx.ast));
    let original = regex.pattern(ctx.ast);
    let pattern = ctx.ast.get_utf8(original);
    let mut plan = inspect(pattern, flags, options);
    let mut captures = plan.captures.filter(|n| n.needed());
    if captures.is_none() && !plan.modifiers.needed() && !plan.constructor {
        return None;
    }
    let lookbehind = !options.should_lower(Feature::LookbehindAssertion);
    let source = (!plan.modifiers.needed()).then_some(original);
    if captures.as_ref().is_some_and(|n| !n.can_lower()) {
        plan.constructor = true;
        captures = None;
    }
    if plan
        .modifiers
        .apply(regex, lookbehind, captures.as_deref(), ctx.ast)
    {
        if let Some(names) = captures {
            return Some(names.construct(regex, source, ctx));
        }
        if !plan.constructor {
            return None;
        }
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

struct Plan<'p> {
    captures: Option<Box<Captures<'p>>>,
    modifiers: Modifiers,
    constructor: bool,
}

impl Plan<'_> {
    fn fallback() -> Self {
        Self {
            captures: None,
            modifiers: Modifiers::default(),
            constructor: true,
        }
    }
}

fn inspect<'p>(pattern: &'p str, flags: &str, options: &TransformerOptions) -> Plan<'p> {
    let mut remove_s = false;
    let mut lower_sets = false;
    let mut constructor = false;
    for feature in flag_features(flags).filter(|&feature| options.should_lower(feature)) {
        match feature {
            Feature::DotAllRegex => remove_s = true,
            Feature::UnicodeSetsRegex if !options.should_lower(Feature::UnicodeRegex) => {
                lower_sets = true;
            }
            _ => constructor = true,
        }
    }
    let sets = flags.contains('v');
    let unicode = sets || flags.contains('u');
    let present = pattern_features(pattern, unicode);
    let lowering = present.intersection(options.lowering());
    let named = present.contains(Feature::NamedCapturingGroupsRegex);
    let properties = lowering.contains(Feature::UnicodePropertyRegex);
    let lookbehind = lowering.contains(Feature::LookbehindAssertion);
    let strip_groups = lowering.contains(Feature::RegexpModifiers);
    let mut plan = Plan {
        captures: Captures::new(lowering),
        modifiers: Modifiers::new(flags, remove_s, strip_groups, lower_sets),
        constructor,
    };
    if !plan.modifiers.needed()
        && !strip_groups
        && !lookbehind
        && !properties
        && plan.captures.is_none()
    {
        return plan;
    }

    let mut references = false;
    let mut groups = false;
    let mut depth = 0_u32;
    let mut class_start = 0;
    let mut bytes = pattern.as_bytes();
    while let Some((&head, tail)) = bytes.split_first() {
        bytes = tail;
        let offset = pattern.len() - tail.len() - 1;
        match head {
            b'\\' => {
                if (lower_sets || properties) && matches!(bytes, [b'p' | b'P', b'{', ..]) {
                    if sets {
                        let Some((end, text)) = sets::property_atom(
                            pattern,
                            offset,
                            properties,
                            plan.modifiers.insensitive(),
                        ) else {
                            return Plan::fallback();
                        };
                        if let Some(text) = text {
                            plan.modifiers.replace_set(offset, end, text);
                        } else {
                            plan.modifiers.atom(offset, head);
                        }
                        bytes = &pattern.as_bytes()[end..];
                        continue;
                    }
                    let class = (depth != 0).then_some(class_start);
                    let Some((end, text)) = properties::expand(pattern, offset, class) else {
                        return Plan::fallback();
                    };
                    plan.modifiers.replace(offset, end, text);
                    bytes = &pattern.as_bytes()[end..];
                    continue;
                }
                if depth == 0 {
                    plan.modifiers.atom(offset, head);
                    // A reference is one atom. Its name can contain "$", which
                    // must never become an anchor during modifier lowering.
                    if named && let [b'k', b'<', rest @ ..] = bytes {
                        let Some(end) = memchr::memchr(b'>', rest) else {
                            return Plan::fallback();
                        };
                        references = true;
                        if let Some(names) = &mut plan.captures {
                            names.reference(offset, &pattern[offset + 3..offset + 3 + end]);
                        }
                        bytes = &rest[end + 1..];
                        continue;
                    }
                }
                if named && bytes.starts_with(b"k") {
                    return Plan::fallback();
                }
                bytes = bytes.get(1..).unwrap_or_default();
            }
            b'[' if lower_sets || sets && properties => {
                let Some((end, text)) =
                    sets::lower(pattern, offset, properties, plan.modifiers.insensitive())
                else {
                    return Plan::fallback();
                };
                if let Some(text) = text {
                    plan.modifiers.replace_set(offset, end, text);
                } else {
                    plan.modifiers
                        .class(end - 1, &pattern.as_bytes()[offset + 1..end - 1]);
                }
                bytes = &pattern.as_bytes()[end..];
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
                if let Some(names) = &mut plan.captures {
                    names.open(offset, !bytes.starts_with(b"?"));
                }
                match bytes {
                    [b'?', b'<', b'=' | b'!', ..] => {
                        plan.constructor |= options.should_lower(Feature::LookbehindAssertion);
                    }
                    [b'?', b'<', rest @ ..] => {
                        let Some(end) = memchr::memchr(b'>', rest) else {
                            return Plan::fallback();
                        };
                        groups = true;
                        if let Some(names) = &mut plan.captures {
                            names.group(offset, &pattern[offset + 3..offset + 3 + end]);
                        }
                        bytes = &rest[end + 1..];
                    }
                    [b'?', b'i' | b'm' | b's' | b'-', ..] => {
                        let Some(end) = bytes.iter().take(6).position(|&b| b == b':') else {
                            return Plan::fallback();
                        };
                        plan.modifiers.set(offset, &bytes[1..end]);
                        bytes = &bytes[end + 1..];
                    }
                    _ => {}
                }
            }
            b')' => {
                plan.modifiers.close();
                if let Some(names) = &mut plan.captures {
                    names.close();
                }
            }
            b'|' if let Some(names) = &mut plan.captures => names.alternative(offset),
            _ => plan.modifiers.atom(offset, head),
        }
    }
    // Without a named capture, a non-Unicode \k is an identity escape.
    if references && !groups && plan.modifiers.needed() {
        return Plan::fallback();
    }
    plan
}
