//! `cargo run --example numeric_separator`
//!
//! ```js
#![doc = include_str!("../../examples/numeric_separator/input.js")]
//! ```

use swc_next_ecma_ast::{Ast, AstUtf8};

#[cfg(feature = "checks")]
crate::checks::feature_checks! {
    NumericSeparator => NumericLiteral(ast, literal) {
        literal.raw(ast).is_some_and(|raw| ast.get_utf8(raw).contains('_'))
    }
    NumericSeparator => BigIntLiteral(ast, literal) {
        ast.get_utf8(literal.raw(ast)).contains('_')
    }
}

/// Only the spelling changes. Keep the original radix, precision and exponent.
pub(crate) fn strip(raw: AstUtf8, ast: &mut Ast<'_>) -> Option<AstUtf8> {
    let text = ast.get_utf8(raw);
    text.contains('_')
        .then(|| ast.add_utf8(&text.replace('_', "")))
}
