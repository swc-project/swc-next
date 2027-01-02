use swc_next_ecma_ast::{
    Argument, AssignmentOperator, BlockStatement, CatchClause, DUMMY_SP, Decl, Expr,
    ForOfStatement, ForStatementLeftData, GetSpan, NodeId, ScopeId, Stmt, VariableKind,
};
use swc_next_ecma_semantic::{SymbolFlags, scope::ScopeKind};

use super::{AsyncFunctions, Mode};
use crate::{
    Feature, TransformerOptions,
    context::{BoundIdentifier, HelperKind, TransformCtx},
    plugins::{
        loop_head::{self, LoopHead, block},
        object_rest_spread::Rest,
    },
};

impl AsyncFunctions {
    pub(crate) fn lower_loop(
        &self,
        loop_: ForOfStatement,
        options: &TransformerOptions,
        rest: &Rest,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<(NodeId, Stmt)> {
        let mode = self.mode();
        // A wrapper that turned an async function into a generator must
        // lower its loops as well, even with a per-feature override.
        let system_execute = options.module.format == crate::ModuleFormat::SystemJs
            && options.should_lower(Feature::AsyncFunctions)
            && ctx.in_module_scope();
        if mode == Mode::Native && !system_execute && !ctx.active(Feature::AsyncGenerators) {
            return None;
        }

        let iteration = ctx.current_scope();
        let parent = ctx.semantic().scope(iteration).parent.expect("loop parent");
        let (outer, scope) = block(parent, ctx);
        let (body, body_scope) = block(scope, ctx);
        let source = loop_.right(ctx.ast);
        let head = LoopHead::capture(source, Some(scope), ctx);
        if rest.has_patterns()
            && let Some((left, body, _)) =
                rest.exit_loop(loop_.left(ctx.ast), loop_.body(ctx.ast), None, ctx)
        {
            loop_.set_left(ctx.ast, left);
            loop_.set_body(ctx.ast, body);
        }
        let callee = ctx.helper_reference(HelperKind::ForAwait, scope);
        let init = ctx.call(callee, [Argument::Expr(source)]);
        let mut flags = SymbolFlags::BLOCK_SCOPED_VAR;
        if head.is_none() {
            flags |= SymbolFlags::CONST_VAR;
        }
        let binding = BoundIdentifier::named(ctx, scope, "_iterator", flags);
        let iterator = LoopIterator { binding, mode };
        ctx.reparent_scope(iteration, body_scope);
        let statement = iterator.while_loop(loop_, body_scope, ctx);
        let (target, statement) = loop_head::labeled(statement, ctx);
        let list = ctx.ast.add_sub_range([statement]);
        body.set_body(ctx.ast, list);

        let handler = iterator.handler(scope, ctx);
        let finalizer = iterator.finalizer(scope, ctx);
        let guarded = ctx
            .add_node(|ast| ast.stmt_try_statement(DUMMY_SP, body, Some(handler), Some(finalizer)));
        let list = if let Some(head) = head {
            let (decl, guard) = head.guard(binding, init, scope, ctx);
            ctx.ast.add_sub_range([decl, guard, guarded])
        } else {
            let decl = ctx.binding_statement(VariableKind::Const, binding.identifier, Some(init));
            ctx.ast.add_sub_range([decl, guarded])
        };
        outer.set_body(ctx.ast, list);
        Some((target, Stmt::BlockStatement(outer)))
    }
}

struct LoopIterator {
    binding: BoundIdentifier,
    mode: Mode,
}

impl LoopIterator {
    fn call<const N: usize>(
        &self,
        name: &str,
        args: [Argument; N],
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let receiver = self.binding.read(ctx);
        let callee = ctx.member(receiver, name);
        ctx.call(callee, args)
    }

    fn while_loop(
        &self,
        node: ForOfStatement,
        scope: ScopeId,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Stmt {
        let test = ctx.in_scope(scope, |ctx| {
            let next = self.call("next", [], ctx);
            let step = self.mode.suspend(next, DUMMY_SP, ctx);
            self.call("advance", [Argument::Expr(step)], ctx)
        });

        // Use the original per-iteration scope and keep the user block
        // nested inside it. The two can have bindings with the same name.
        let iterator = self.binding.read(ctx);
        let value = ctx.member(iterator, "value");
        let binding = match ctx.ast.for_statement_left_data(node.left(ctx.ast)) {
            ForStatementLeftData::VariableDeclaration(decl) => {
                let item = decl
                    .declarators(ctx.ast)
                    .get_node(ctx.ast, 0)
                    .expect("loop binding");
                item.set_init(ctx.ast, Some(value));
                Stmt::Declaration(Decl::VariableDeclaration(decl))
            }
            ForStatementLeftData::AssignmentTarget(target) => ctx.add_node(|ast| {
                let assign = ast.expr_assignment_expression(
                    DUMMY_SP,
                    target,
                    value,
                    AssignmentOperator::Assign,
                );
                ast.stmt_expression_statement(DUMMY_SP, assign)
            }),
        };
        let list = ctx.ast.add_sub_range([binding, node.body(ctx.ast)]);
        let block = ctx.ast.stmt_block_statement(DUMMY_SP, list);
        let iteration = ctx.current_scope();
        let flags = ctx.semantic().scope(iteration).flags;
        ctx.convert_scope(iteration, block.node_id(), ScopeKind::Block, flags);
        ctx.add_node(|ast| ast.stmt_while_statement(node.span(ast), test, block))
    }

    fn handler(&self, parent: ScopeId, ctx: &mut TransformCtx<'_, '_>) -> CatchClause {
        ctx.catch_clause(parent, |ctx, reason| {
            let fail = self.call("fail", [Argument::Expr(reason)], ctx);
            ctx.add_node(|ast| ast.stmt_expression_statement(DUMMY_SP, fail))
        })
    }

    fn finalizer(&self, parent: ScopeId, ctx: &mut TransformCtx<'_, '_>) -> BlockStatement {
        let (body, scope) = block(parent, ctx);
        ctx.in_scope(scope, |ctx| {
            let test = self.call("closing", [], ctx);
            let close = self.call("close", [], ctx);
            let result = self.mode.suspend(close, DUMMY_SP, ctx);
            let stmt = ctx.add_node(|ast| {
                let consequent = ast.stmt_expression_statement(DUMMY_SP, result);
                ast.stmt_if_statement(DUMMY_SP, test, consequent, None)
            });
            let list = ctx.ast.add_sub_range([stmt]);
            body.set_body(ctx.ast, list);
        });
        body
    }
}
