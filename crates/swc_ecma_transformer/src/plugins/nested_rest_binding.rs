//! Share pattern splitting with object rest. A rest binding always
//! collects the remaining values before binding its inner pattern.
//!
//! `cargo run --example nested_rest_binding`
//!
//! ```js
#![doc = include_str!("../../examples/nested_rest_binding/input.js")]
//! ```

use swc_next_ecma_ast::{ArrayPattern, Ast, FormalParameters};

#[cfg(feature = "checks")]
crate::checks::feature_checks! {
    // Nested assignment targets are legal in ES2015. Only bindings introduce
    // a name, and defaults and computed keys are separate expressions.
    NestedRestBinding => BindingRestElement(ast, rest) {
        use swc_next_ecma_ast::{NodeKind, NodeKindSet, WalkFilter};

        let target = rest.argument(ast);
        let bindings = WalkFilter::enter(&[NodeKind::BindingIdentifier]).skip_set(NodeKindSet::EXPRS);
        (target.is_array_pattern(ast) || target.is_object_pattern(ast))
            && ast.has_node(target.node_id(), &bindings)
    }
    NestedRestBinding => FormalParameterRest(ast, rest) {
        !rest.argument(ast).is_binding_identifier(ast)
    }
}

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
