//! `cargo run --example explicit_resource_management`
//!
//! ```js
#![doc = include_str!("../../../examples/explicit_resource_management/input.js")]
//! ```

use swc_next_ecma_ast::{
    Argument, BindingPattern, BlockStatement, CatchClause, DUMMY_SP, Expr, ForOfStatement, NodeId,
    NodeKindData, ObjectPropertyKind, PropertyKey, PropertyKind, Stmt, SubRange,
    VariableDeclaration, VariableKind,
};
use swc_next_ecma_semantic::{
    SymbolFlags,
    scope::{ScopeFlags, ScopeKind},
};

use super::async_functions::AsyncFunctions;
use crate::{
    Feature, ModuleFormat, TransformerOptions,
    context::{BoundIdentifier, HelperKind, TransformCtx},
};

mod program;

/// Only statement lists and loop heads containing resources need a frame.
#[derive(Default)]
pub(crate) struct Resources {
    frames: Vec<Frame>,
    changed: bool,
}

struct Frame {
    owner: NodeId,
    first: NodeId,
    stack: BoundIdentifier,
    init: Stmt,
    asynchronous: bool,
}

impl Resources {
    pub(crate) fn changed(&self) -> bool {
        self.changed
    }

    pub(crate) fn declaration(
        &mut self,
        node: VariableDeclaration,
        options: &TransformerOptions,
        functions: &AsyncFunctions,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        let asynchronous = match node.kind(ctx.ast) {
            VariableKind::Using => false,
            VariableKind::AwaitUsing => true,
            _ => return,
        };
        if asynchronous {
            ctx.observe_await(node);
        }
        // Moving an async body into a synchronous generator also moves its
        // implicit awaits. Lower the entire disposal scope in that case.
        if !options.should_lower(Feature::ExplicitResourceManagement)
            && !functions.lowering()
            && !(options.module.format == ModuleFormat::SystemJs
                && options.should_lower(Feature::AsyncFunctions)
                && ctx.in_module_scope())
        {
            return;
        }
        let Some(parent) = ctx.parent() else { return };
        let owner = match ctx.ast.kind_data(parent) {
            // A labelled continue must still target the loop inside the guard.
            NodeKindData::ForStatement(_) => ctx
                .ancestors()
                .skip(2)
                .take_while(|id| {
                    matches!(ctx.ast.kind_data(*id), NodeKindData::LabeledStatement(_))
                })
                .last()
                .unwrap_or(parent),
            _ => parent,
        };
        self.changed = true;
        if self.frames.last().is_none_or(|frame| frame.owner != owner) {
            self.frames.push(Frame::new(owner, node.node_id(), ctx));
        }
        let Some(frame) = self.frames.last_mut() else {
            return;
        };
        frame.asynchronous |= asynchronous;
        node.set_kind(ctx.ast, VariableKind::Const);
        for slot in node.declarators(ctx.ast).iter() {
            let item = ctx.ast.get_node_in_sub_range(slot);
            if let Some(value) = item.init(ctx.ast) {
                let value = if let Some(id) = item.id(ctx.ast).as_binding_identifier(ctx.ast) {
                    named(value, ctx.ast.get_utf8(id.name(ctx.ast)), ctx)
                } else {
                    value
                };
                let acquire = frame.acquire(value, asynchronous, ctx);
                item.set_init(ctx.ast, Some(acquire));
            }
        }
    }

    fn take(&mut self, owner: NodeId) -> Option<Frame> {
        if self.frames.last()?.owner == owner {
            self.frames.pop()
        } else {
            None
        }
    }

    pub(crate) fn exit_body(
        &mut self,
        owner: NodeId,
        functions: &AsyncFunctions,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        let Some(frame) = self.take(owner) else {
            return;
        };
        let container = ctx.ast.kind_data(owner);
        let body = ctx.statements(container);
        let guarded = frame.guard(body, functions, ctx);
        let list = ctx.ast.add_sub_range([frame.init, guarded]);
        ctx.set_statements(container, list);
    }

    pub(crate) fn exit_loop(
        &mut self,
        node: ForOfStatement,
        functions: &AsyncFunctions,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        let Some(frame) = self.take(node.node_id()) else {
            return;
        };
        // The original head retains its per-iteration binding and its TDZ on
        // the right. Acquire it before entering the user's (possibly shadowing) body.
        let Some(decl) = node.left(ctx.ast).as_variable_declaration(ctx.ast) else {
            return;
        };
        let Some(item) = decl.declarators(ctx.ast).get_node(ctx.ast, 0) else {
            return;
        };
        let Some(id) = item.id(ctx.ast).as_binding_identifier(ctx.ast) else {
            return;
        };
        let value = ctx.read_name(id.name(ctx.ast), DUMMY_SP);
        let acquire = frame.acquire(value, frame.asynchronous, ctx);
        let acquire = ctx.add_node(|ast| ast.stmt_expression_statement(DUMMY_SP, acquire));
        let body = ctx.ast.add_sub_range([acquire, node.body(ctx.ast)]);
        let block = frame.guarded_block(body, functions, ctx);
        node.set_body(ctx.ast, block);
    }

    pub(crate) fn exit_statement(
        &mut self,
        node: Stmt,
        functions: &AsyncFunctions,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Stmt> {
        let frame = self.take(node.node_id())?;
        let body = ctx.ast.add_sub_range([node]);
        Some(frame.guarded_block(body, functions, ctx))
    }
}

// Preserve NamedEvaluation before a class runs its static initializers.
// A computed property also handles bindings called __proto__.
fn named(expr: Expr, name: &str, ctx: &mut TransformCtx<'_, '_>) -> Expr {
    if !super::class::anonymous_function_or_class(expr, ctx.ast) {
        return expr;
    }
    let obj = ctx.add_node(|ast| {
        let text = ast.add_utf8(name);
        let key = ast.expr_string_literal(DUMMY_SP, text.into(), ast.empty_utf8());
        let prop = ast.object_property(
            DUMMY_SP,
            PropertyKey::Expr(key),
            expr,
            PropertyKind::Init,
            false,
            false,
            true,
        );
        let list = ast.add_sub_range([ObjectPropertyKind::ObjectProperty(prop)]);
        ast.expr_object_expression(DUMMY_SP, list)
    });
    ctx.member(obj, name)
}

impl Frame {
    fn new(owner: NodeId, first: NodeId, ctx: &mut TransformCtx<'_, '_>) -> Self {
        let scope = ctx.current_scope();
        let stack = BoundIdentifier::named(
            ctx,
            scope,
            "_using",
            SymbolFlags::BLOCK_SCOPED_VAR | SymbolFlags::CONST_VAR,
        );
        let helper = ctx.helper_reference(HelperKind::UsingCtx, scope);
        let create = ctx.call(helper, []);
        let init = ctx.binding_statement(VariableKind::Const, stack.identifier, Some(create));
        Self {
            owner,
            first,
            stack,
            init,
            asynchronous: false,
        }
    }

    fn member(&self, key: &str, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        let stack = self.stack.read(ctx);
        ctx.member(stack, key)
    }

    fn acquire(&self, value: Expr, asynchronous: bool, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        let callee = self.member("use", ctx);
        let flag =
            asynchronous.then(|| ctx.add_node(|ast| ast.expr_boolean_literal(DUMMY_SP, true)));
        ctx.call(callee, [value].into_iter().chain(flag).map(Argument::Expr))
    }

    fn handler(&self, ctx: &mut TransformCtx<'_, '_>) -> CatchClause {
        let body = ctx.ast.block_statement(DUMMY_SP, SubRange::empty());
        let handler = ctx.ast.catch_clause(DUMMY_SP, None, None, body);
        let parent = ctx.current_scope();
        let flags = ctx.semantic().scope(parent).flags & ScopeFlags::STRICT;
        let scope = ctx.create_child_scope(parent, handler.node_id(), ScopeKind::Block, flags);
        ctx.in_scope(scope, |ctx| {
            let reason = BoundIdentifier::named(
                ctx,
                scope,
                "_error",
                SymbolFlags::CATCH_VAR | SymbolFlags::FUNCTION_SCOPED_VAR,
            );
            handler.set_param(
                ctx.ast,
                Some(BindingPattern::BindingIdentifier(reason.identifier)),
            );
            let callee = self.member("fail", ctx);
            let error = reason.read(ctx);
            let fail = ctx.call(callee, [Argument::Expr(error)]);
            let stmt = ctx.add_node(|ast| ast.stmt_expression_statement(DUMMY_SP, fail));
            let statements = ctx.ast.add_sub_range([stmt]);
            body.set_body(ctx.ast, statements);
        });
        handler
    }

    fn guarded_block(
        &self,
        body: SubRange<Stmt>,
        functions: &AsyncFunctions,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Stmt {
        let guarded = self.guard(body, functions, ctx);
        let list = ctx.ast.add_sub_range([self.init, guarded]);
        ctx.add_node(|ast| ast.stmt_block_statement(DUMMY_SP, list))
    }

    fn guard(
        &self,
        body: SubRange<Stmt>,
        functions: &AsyncFunctions,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Stmt {
        let body = ctx.add_node(|ast| ast.block_statement(DUMMY_SP, body));
        let handler = self.handler(ctx);
        let cleanup = self.cleanup(functions, ctx);
        ctx.add_node(|ast| ast.stmt_try_statement(DUMMY_SP, body, Some(handler), Some(cleanup)))
    }

    fn cleanup(
        &self,
        functions: &AsyncFunctions,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> BlockStatement {
        let method = self.member("dispose", ctx);
        let dispose = ctx.call(method, []);
        let statement = if self.asynchronous {
            let value = self.member("value", ctx);
            let wait = functions.suspend(value, ctx);
            let stmt = ctx.add_node(|ast| ast.stmt_expression_statement(DUMMY_SP, wait));
            let list = ctx.ast.add_sub_range([stmt]);
            let block = ctx.add_node(|ast| ast.block_statement(DUMMY_SP, list));
            let handler = self.handler(ctx);
            let step =
                ctx.add_node(|ast| ast.stmt_try_statement(DUMMY_SP, block, Some(handler), None));
            ctx.add_node(|ast| ast.stmt_while_statement(DUMMY_SP, dispose, step))
        } else {
            ctx.add_node(|ast| ast.stmt_expression_statement(DUMMY_SP, dispose))
        };
        let list = ctx.ast.add_sub_range([statement]);
        ctx.add_node(|ast| ast.block_statement(DUMMY_SP, list))
    }
}
