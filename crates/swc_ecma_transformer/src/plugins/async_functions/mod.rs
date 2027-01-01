//! Track suspension and lexical capture separately when moving an async
//! body into a generator. Nested arrows inherit the receiver but have
//! their own suspension points.
//!
//! `cargo run --example async_to_generator`
//!
//! ```js
#![doc = include_str!("../../../examples/async_to_generator/input.js")]
//! ```

use swc_next_ecma_ast::{
    ArrowFunctionExpression, AstUtf8, Expr, FormalParameters, Function, GetSpan, MemberExpression,
    NodeId, NodeKindData, Stmt,
};

use crate::{Feature, TransformerOptions, context::TransformCtx};
use generator::Mode;
use wrapper::Wrapper;

mod for_await;
mod generator;
mod lexical;
mod parameters;
mod wrapper;

#[cfg(feature = "checks")]
crate::checks::feature_checks! {
    AsyncFunctions => Function(ast, f) { f.r#async(ast) && !f.generator(ast) }
    AsyncFunctions => ArrowFunctionExpression(ast, f) { f.r#async(ast) }
    AsyncGenerators => Function(ast, f) { f.r#async(ast) && f.generator(ast) }
    AsyncGenerators => ForOfStatement(ast, stmt) { stmt.r#await(ast) }
}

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
    // Splitting rest parameters can also create a frame in a normal function.
    #[inline]
    pub(crate) fn has_frames(&self) -> bool {
        !self.stack.is_empty()
    }

    /// Lowered arrows and split parameter initializers can capture `arguments`.
    #[inline]
    pub(crate) fn needs_reference(&self) -> bool {
        self.stack.last().is_some_and(|frame| frame.arrow.is_some())
    }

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
        let lower = ctx.active(feature) && node.r#async(ctx.ast);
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
                    Mode::Iterator
                } else {
                    Mode::Promise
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
        let lower = ctx.active(Feature::AsyncFunctions) && node.r#async(ctx.ast);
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
                Mode::Promise,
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
        self.stack
            .last()
            .and_then(|frame| frame.wrapper.as_deref())
            .map_or(Mode::Native, |wrapper| wrapper.mode)
    }

    /// Generators evaluate parameters before the first iterator step.
    /// Async functions with a separate parameter scope must hand back the
    /// body's promise directly to avoid an extra promise adoption turn.
    pub(crate) fn initialize_parameters(
        &mut self,
        params: FormalParameters,
        init: Stmt,
        copies: Vec<AstUtf8>,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        let owner = ctx.parent().expect("parameter owner");
        let (body, arrow, generator, asynchronous) = match ctx.ast.kind_data(owner) {
            NodeKindData::Function(f) => (
                f.body(ctx.ast),
                false,
                f.generator(ctx.ast),
                f.r#async(ctx.ast),
            ),
            NodeKindData::ArrowFunctionExpression(f) => (ctx.arrow_body(f), true, false, true),
            _ => unreachable!(),
        };
        if self.stack.is_empty() {
            self.stack.push(Frame {
                wrapper: None,
                lexical: None,
                arrow: None,
            });
        }
        let index = self.stack.len() - 1;
        let frame = &mut self.stack[index];
        let wrapper = frame.wrapper.get_or_insert_with(|| {
            Box::new(Wrapper::new(
                owner,
                params,
                body,
                arrow,
                Mode::Native,
                Default::default(),
                ctx,
            ))
        });
        wrapper.initialize_parameters(body, init, copies, generator, asynchronous, ctx);
        frame.lexical.get_or_insert(index);
        frame.arrow.get_or_insert(index);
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
            && self.mode() != Mode::Native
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
