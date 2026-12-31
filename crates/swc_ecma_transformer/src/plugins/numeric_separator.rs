//! `cargo run --example numeric_separator`
//!
//! ```js
#![doc = include_str!("../../examples/numeric_separator/input.js")]
//! ```

use swc_next_ecma_ast::{Ast, AstUtf8};

/// Only the spelling changes. Keep the original radix, precision and exponent.
pub(crate) fn strip(raw: AstUtf8, ast: &mut Ast<'_>) -> Option<AstUtf8> {
    let text = ast.get_utf8(raw);
    text.contains('_')
        .then(|| ast.add_utf8(&text.replace('_', "")))
}
