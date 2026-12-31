//! `cargo run --example async_to_generator`
//!
//! ```js
#![doc = include_str!("../../../examples/async_to_generator/input.js")]
//! ```

use swc_next_ecma_ast::{
    ArrowFunctionExpression, Expr, Function, GetSpan, MemberExpression, NodeId, Stmt,
};

use crate::{
    Feature, TransformerOptions,
    context::{HelperKind, TransformCtx},
};
use wrapper::Wrapper;

mod for_await;
mod generator;
mod lexical;
use generator::Mode;
mod wrapper;

/// Ordinary functions stop both lexical capture and await conversion.
/// An arrow stops await conversion but inherits the outer lexical environment.
struct Frame {
    wrapper: Option<Box<Wrapper>>,
    // super needs the original method. Arrows also need the first arrow
    // wrapper below that method to preserve lexical arguments and this.
    lexical: Option<usize>,
    arrow: Option<usize>,
}

#[derive(Default)]
pub(crate) struct AsyncFunctions {
    stack: Vec<Frame>,
    pending_label: Option<(NodeId, Stmt)>,
}

impl AsyncFunctions {
    pub(crate) fn enter_function(
        &mut self,
        node: Function,
        options: &TransformerOptions,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        let generator = node.generator(ctx.ast);
        let feature = if generator {
            Feature::AsyncGenerators
        } else {
            Feature::AsyncFunctions
        };
        let lower = node.r#async(ctx.ast) && options.should_lower(feature);
        if !lower && self.stack.is_empty() {
            return;
        }
        let wrapper = lower.then(|| {
            Box::new(Wrapper::new(
                node.node_id(),
                node.params(ctx.ast),
                node.body(ctx.ast),
                false,
                if generator {
                    HelperKind::AsyncGenerator
                } else {
                    HelperKind::Async
                },
                options.assumptions,
                ctx,
            ))
        });
        let lexical = lower.then_some(self.stack.len());
        self.stack.push(Frame {
            wrapper,
            lexical,
            arrow: None,
        });
    }

    pub(crate) fn enter_arrow(
        &mut self,
        node: ArrowFunctionExpression,
        options: &TransformerOptions,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        let lower = node.r#async(ctx.ast) && options.should_lower(Feature::AsyncFunctions);
        if !lower && self.stack.is_empty() {
            return;
        }
        let wrapper = lower.then(|| {
            let body = ctx.arrow_body(node);
            Box::new(Wrapper::new(
                node.node_id(),
                node.params(ctx.ast),
                body,
                true,
                HelperKind::Async,
                options.assumptions,
                ctx,
            ))
        });
        let inherited = |owner: Option<usize>| {
            owner
                .filter(|&index| {
                    self.stack[index]
                        .wrapper
                        .as_ref()
                        .is_some_and(|wrapper| wrapper.in_environment(ctx))
                })
                .or_else(|| lower.then_some(self.stack.len()))
        };
        let parent = self.stack.last();
        let lexical = inherited(parent.and_then(|frame| frame.lexical));
        let arrow = inherited(parent.and_then(|frame| frame.arrow));
        self.stack.push(Frame {
            wrapper,
            lexical,
            arrow,
        });
    }

    pub(crate) fn exit_function(&mut self, node: Function, ctx: &mut TransformCtx<'_, '_>) {
        if let Some(wrapper) = self.stack.pop().and_then(|frame| frame.wrapper) {
            wrapper.finish_function(node, ctx);
        }
    }

    pub(crate) fn exit_arrow(
        &mut self,
        node: ArrowFunctionExpression,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        if let Some(wrapper) = self.stack.pop().and_then(|frame| frame.wrapper) {
            wrapper.finish_arrow(node, ctx);
        }
    }

    fn mode(&self) -> Mode {
        match self.stack.last().and_then(|frame| frame.wrapper.as_deref()) {
            Some(wrapper) if wrapper.helper == HelperKind::AsyncGenerator => Mode::Iterator,
            Some(_) => Mode::Promise,
            None => Mode::Native,
        }
    }

    pub(crate) fn lowering(&self) -> bool {
        self.mode() != Mode::Native
    }

    /// Suspend a generated operation in the current async environment.
    pub(crate) fn suspend(&self, value: Expr, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        self.mode().suspend(value, swc_next_ecma_ast::DUMMY_SP, ctx)
    }

    pub(crate) fn exit_stmt(
        &mut self,
        node: Stmt,
        options: &TransformerOptions,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Stmt> {
        if let Some(ret) = node.as_return_statement(ctx.ast) {
            // Returning from an async generator awaits the value *before*
            // unwinding the surrounding catch and finally clauses.
            if self.mode() == Mode::Iterator
                && let Some(value) = ret.argument(ctx.ast)
            {
                let result = Mode::Iterator.suspend(value, value.span(ctx.ast), ctx);
                ret.set_argument(ctx.ast, Some(result));
            }
            return None;
        }
        self.lower_loop(node, options, ctx)
    }

    fn environment(&mut self) -> Option<&mut Wrapper> {
        let owner = self.stack.last()?.lexical?;
        self.stack[owner].wrapper.as_deref_mut()
    }

    pub(crate) fn exit_member_expression(
        &mut self,
        node: MemberExpression,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        if let Some(wrapper) = self.environment() {
            wrapper.super_property(node, ctx);
        }
    }

    pub(crate) fn exit_expr(&mut self, node: Expr, ctx: &mut TransformCtx<'_, '_>) -> Option<Expr> {
        let frame = self.stack.last()?;
        if let Some(await_) = node.as_await_expression(ctx.ast)
            && frame.wrapper.is_some()
        {
            return Some(
                self.mode()
                    .suspend(await_.argument(ctx.ast), node.span(ctx.ast), ctx),
            );
        }
        if let Some(yield_) = node.as_yield_expression(ctx.ast)
            && self.mode() == Mode::Iterator
        {
            generator::delegate(yield_, ctx);
        }
        let owner = if node
            .as_call_expression(ctx.ast)
            .is_some_and(|call| call.callee(ctx.ast).is_super(ctx.ast))
        {
            frame.lexical?
        } else {
            frame.arrow?
        };
        self.stack[owner]
            .wrapper
            .as_deref_mut()?
            .lexical_expr(node, ctx)
    }
}
