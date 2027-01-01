//! `cargo run --example numeric_separator`
//!
//! ```js
#![doc = include_str!("../../examples/numeric_separator/input.js")]
//! ```

use swc_next_ecma_ast::{Ast, AstUtf8, BigIntLiteral, NumericLiteral};

#[cfg(feature = "checks")]
crate::checks::feature_checks! {
    NumericSeparator => NumericLiteral(ast, literal) {
        literal.raw(ast).is_some_and(|raw| ast.get_utf8(raw).contains('_'))
    }
    NumericSeparator => BigIntLiteral(ast, literal) {
        ast.get_utf8(literal.raw(ast)).contains('_')
    }
}

pub(crate) fn number(node: NumericLiteral, ast: &mut Ast<'_>) {
    if let Some(raw) = node.raw(ast)
        && let Some(digits) = strip(raw, ast)
    {
        node.set_raw(ast, Some(digits));
    }
}

pub(crate) fn bigint(node: BigIntLiteral, ast: &mut Ast<'_>) {
    if let Some(digits) = strip(node.raw(ast), ast) {
        node.set_raw(ast, digits);
    }
}

/// Only the spelling changes. Keep the original radix, precision and exponent.
pub(crate) fn strip(raw: AstUtf8, ast: &mut Ast<'_>) -> Option<AstUtf8> {
    // A separator requires a digit on both sides.
    if raw.len() < 3 {
        return None;
    }
    let text = ast.get_utf8(raw);
    text.contains('_')
        .then(|| ast.add_utf8(&text.replace('_', "")))
}
