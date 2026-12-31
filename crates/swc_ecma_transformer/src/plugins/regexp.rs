//! `cargo run --example dotall_regex`
//!
//! ```js
#![doc = include_str!("../../examples/dotall_regex/input.js")]
//! ```

//! `cargo run --example sticky_regex`
//!
//! ```js
#![doc = include_str!("../../examples/sticky_regex/input.js")]
//! ```

//! `cargo run --example unicode_regex`
//!
//! ```js
#![doc = include_str!("../../examples/unicode_regex/input.js")]
//! ```

//! `cargo run --example unicode_sets_regex`
//!
//! ```js
#![doc = include_str!("../../examples/unicode_sets_regex/input.js")]
//! ```

//! The constructor keeps unsupported syntax out of the parser. Evaluating
//! the expression still requires runtime support for the pattern and flags.
use std::borrow::Cow;

use rustc_hash::FxHashSet;
use swc_next_allocator::wtf8::{Wtf8, Wtf8Buf};
use swc_next_ecma_ast::{Argument, Ast, DUMMY_SP, Expr, GetSpan, RegExpLiteral};
use swc_next_ecma_parser::decode_string_escapes;

use crate::{Feature, FeatureSet, TransformerOptions, context::TransformCtx};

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
    if !flag_features(flags).any(|feature| options.should_lower(feature))
        && !unsupported_pattern(pattern, flags, options)
    {
        return None;
    }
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

fn unsupported_pattern(pattern: &str, flags: &str, options: &TransformerOptions) -> bool {
    let mut bytes = pattern.as_bytes();
    let sets = flags.contains('v');
    let properties =
        (sets || flags.contains('u')) && options.should_lower(Feature::UnicodePropertyRegex);
    let duplicates = options.should_lower(Feature::DuplicateNamedCapturingGroupsRegex);
    let mut names = FxHashSet::default();
    let mut depth = 0_u32;
    while let Some((&head, tail)) = bytes.split_first() {
        bytes = tail;
        match head {
            b'\\' => {
                if properties && matches!(bytes, [b'p' | b'P', b'{', ..]) {
                    return true;
                }
                bytes = bytes.get(1..).unwrap_or_default();
            }
            b'[' if depth == 0 || sets => depth += 1,
            b']' => depth = depth.saturating_sub(1),
            b'(' if depth == 0 => match bytes {
                [b'?', b'<', b'=' | b'!', ..] => {
                    if options.should_lower(Feature::LookbehindAssertion) {
                        return true;
                    }
                }
                [b'?', b'<', rest @ ..] => {
                    if options.should_lower(Feature::NamedCapturingGroupsRegex) {
                        return true;
                    }
                    let Some(end) = memchr::memchr(b'>', rest) else {
                        break;
                    };
                    let start = pattern.len() - rest.len();
                    if duplicates && !names.insert(capture_name(&pattern[start..start + end])) {
                        return true;
                    }
                    bytes = &rest[end + 1..];
                }
                [b'?', b'i' | b'm' | b's' | b'-', ..]
                    if options.should_lower(Feature::RegexpModifiers) =>
                {
                    return true;
                }
                _ => {}
            },
            _ => {}
        }
    }
    false
}
