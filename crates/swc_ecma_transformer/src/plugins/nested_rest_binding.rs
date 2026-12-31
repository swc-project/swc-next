//! `cargo run --example nested_rest_binding`
//!
//! ```js
#![doc = include_str!("../../examples/nested_rest_binding/input.js")]
//! ```
//!
//! Share pattern splitting with object rest. A rest binding always
//! collects the remaining values before binding its inner pattern.
use swc_next_ecma_ast::{ArrayPattern, Ast, FormalParameters};

pub(crate) fn in_array(array: ArrayPattern, ast: &Ast<'_>) -> bool {
    array.rest(ast).is_some_and(|rest| {
        let target = rest.argument(ast);
        target.is_array_pattern(ast) || target.is_object_pattern(ast)
    })
}

pub(crate) fn in_parameters(params: FormalParameters, ast: &Ast<'_>) -> bool {
    params
        .rest(ast)
        .is_some_and(|rest| !rest.argument(ast).is_binding_identifier(ast))
}
