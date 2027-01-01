//! `cargo run --example json_strings`
//!
//! ```js
#![doc = include_str!("../../examples/json_strings/input.js")]
//! ```

use swc_next_ecma_ast::{Ast, Directive};

#[cfg(feature = "checks")]
crate::checks::feature_checks! {
    JsonStrings => Directive(ast, directive) { needs_escape(directive, ast) }
}

pub(crate) fn needs_escape<B>(directive: Directive<B>, ast: &Ast<'_, B>) -> bool {
    separators(ast.get_utf8(directive.value(ast)))
        .next()
        .is_some()
}

// An odd number of backslashes turns the separator into a line continuation,
// which is legal before ES2019 and contributes no character to the value.
fn separators(raw: &str) -> impl Iterator<Item = (usize, &str)> {
    raw.match_indices(['\u{2028}', '\u{2029}'])
        .filter(|(index, _)| {
            raw.as_bytes()[..*index]
                .iter()
                .rev()
                .take_while(|&&byte| byte == b'\\')
                .count()
                .is_multiple_of(2)
        })
}

/// Codegen quotes ordinary strings from their cooked value. Only directives
/// retain their source spelling, including escapes that affect strict mode.
pub(crate) fn lower(directive: Directive, ast: &mut Ast<'_>) {
    let literal = directive.expression(ast);
    let raw = ast.get_utf8(literal.raw(ast));
    let mut escaped = String::new();
    let mut start = 0;
    for (index, separator) in separators(raw) {
        escaped.push_str(&raw[start..index]);
        escaped.push_str(if separator == "\u{2028}" {
            r"\u2028"
        } else {
            r"\u2029"
        });
        start = index + separator.len();
    }
    if start == 0 {
        return;
    }
    escaped.push_str(&raw[start..]);
    // Directive.value is the unquoted spelling, not the decoded string.
    let value = ast.add_utf8(&escaped[1..escaped.len() - 1]);
    let raw = ast.add_utf8(&escaped);
    directive.set_value(ast, value);
    literal.set_raw(ast, raw);
}
