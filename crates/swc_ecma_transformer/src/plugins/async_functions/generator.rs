//! `cargo run --example async_generator_functions`
//!
//! ```js
#![doc = include_str!("../../../examples/async_generator_functions/input.js")]
//! ```

use swc_next_ecma_ast::{Argument, DUMMY_SP, Expr, Span, YieldExpression};

use crate::context::{HelperKind, TransformCtx};

/// Await in a native async function, an ES2015 generator driving a promise,
/// or an ES2015 generator driving an async iterator.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mode {
    Native,
    Promise,
    Iterator,
}

impl Mode {
    pub(super) fn suspend(self, value: Expr, span: Span, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        let awaited = match self {
            Self::Native => return ctx.add_node(|ast| ast.expr_await_expression(span, value)),
            Self::Promise => value,
            Self::Iterator => {
                let helper = ctx.helper_reference(HelperKind::Await, ctx.current_scope());
                let args = ctx.ast.add_sub_range([Argument::Expr(value)]);
                ctx.add_node(|ast| ast.expr_new_expression(DUMMY_SP, helper, None, args))
            }
        };
        ctx.add_node(|ast| ast.expr_yield_expression(span, Some(awaited), false))
    }
}

pub(super) fn delegate(node: YieldExpression, ctx: &mut TransformCtx<'_, '_>) {
    if node.delegate(ctx.ast)
        && let Some(source) = node.argument(ctx.ast)
    {
        let helper = ctx.helper_reference(HelperKind::AsyncGeneratorDelegate, ctx.current_scope());
        let iterable = ctx.call(helper, [Argument::Expr(source)]);
        node.set_argument(ctx.ast, Some(iterable));
    }
}
