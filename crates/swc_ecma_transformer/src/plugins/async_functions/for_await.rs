use swc_next_ecma_ast::{
    Argument, AssignmentOperator, BindingPattern, BlockStatement, CatchClause, DUMMY_SP, Decl,
    Expr, ForOfStatement, ForStatementLeftData, GetSpan, NodeKindData, ScopeId, Stmt, SubRange,
};
use swc_next_ecma_semantic::{
    SymbolFlags,
    scope::{ScopeFlags, ScopeKind},
};

use super::{AsyncFunctions, Mode};
use crate::{
    Feature, TransformerOptions,
    context::{BoundIdentifier, TransformCtx},
};

mod head;

impl AsyncFunctions {
    pub(super) fn lower_loop(
        &mut self,
        node: Stmt,
        options: &TransformerOptions,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Stmt> {
        if let Some((outer, replacement)) = self.pending_label {
            if outer == node.node_id() {
                self.pending_label = None;
                return Some(replacement);
            }
            return None;
        }
        let loop_ = node.as_for_of_statement(ctx.ast)?;
        if !loop_.r#await(ctx.ast) {
            return None;
        }
        let mode = self.mode();
        // A wrapper that turned an async function into a generator must
        // lower its loops as well, even with a per-feature override.
        let system_execute = options.module.format == crate::ModuleFormat::SystemJs
            && options.should_lower(Feature::AsyncFunctions)
            && ctx.in_module_scope();
        if mode == Mode::Native
            && !system_execute
            && !options.should_lower(Feature::AsyncGenerators)
        {
            return None;
        }

        let iteration = ctx.current_scope();
        let parent = ctx.semantic().scope(iteration).parent.expect("loop parent");
        let (outer, scope) = block(parent, ctx);
        let (body, body_scope) = block(scope, ctx);
        let (iterator, init) = LoopIterator::init(loop_, scope, mode, ctx);
        ctx.reparent_scope(iteration, body_scope);
        let mut statement = iterator.while_loop(loop_, body_scope, ctx);

        // Keep the labels directly on the loop so a labelled continue
        // advances the iterator without closing it. Replace the whole
        // chain only once, on the way out of its outermost statement.
        let labels = ctx
            .ancestors()
            .skip(1)
            .map_while(|id| match ctx.ast.kind_data(id) {
                NodeKindData::LabeledStatement(label) => Some(label),
                _ => None,
            })
            .collect::<Vec<_>>();
        for label in &labels {
            statement = ctx.add_node(|ast| {
                ast.stmt_labeled_statement(label.span(ast), label.label(ast), statement)
            });
        }
        let list = ctx.ast.add_sub_range([statement]);
        body.set_body(ctx.ast, list);

        let handler = iterator.handler(scope, ctx);
        let finalizer = iterator.finalizer(scope, ctx);
        let guarded = ctx
            .add_node(|ast| ast.stmt_try_statement(DUMMY_SP, body, Some(handler), Some(finalizer)));
        let list = match init {
            (init, Some(head)) => ctx.ast.add_sub_range([init, head, guarded]),
            (init, None) => ctx.ast.add_sub_range([init, guarded]),
        };
        outer.set_body(ctx.ast, list);
        let replacement = Stmt::BlockStatement(outer);
        if let Some(label) = labels.last() {
            self.pending_label = Some((label.node_id(), replacement));
            None
        } else {
            Some(replacement)
        }
    }
}

fn block(parent: ScopeId, ctx: &mut TransformCtx<'_, '_>) -> (BlockStatement, ScopeId) {
    let block = ctx.ast.block_statement(DUMMY_SP, SubRange::empty());
    let flags = ctx.semantic().scope(parent).flags & ScopeFlags::STRICT;
    let scope = ctx.create_child_scope(parent, block.node_id(), ScopeKind::Block, flags);
    (block, scope)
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
        let body = ctx.ast.block_statement(DUMMY_SP, SubRange::empty());
        let handler = ctx.ast.catch_clause(DUMMY_SP, None, None, body);
        let flags = ctx.semantic().scope(parent).flags & ScopeFlags::STRICT;
        let scope = ctx.create_child_scope(parent, handler.node_id(), ScopeKind::Block, flags);
        ctx.in_scope(scope, |ctx| {
            let error = BoundIdentifier::named(
                ctx,
                scope,
                "_error",
                SymbolFlags::CATCH_VAR | SymbolFlags::FUNCTION_SCOPED_VAR,
            );
            handler.set_param(
                ctx.ast,
                Some(BindingPattern::BindingIdentifier(error.identifier)),
            );
            let reason = error.read(ctx);
            let fail = self.call("fail", [Argument::Expr(reason)], ctx);
            let stmt = ctx.add_node(|ast| ast.stmt_expression_statement(DUMMY_SP, fail));
            let list = ctx.ast.add_sub_range([stmt]);
            body.set_body(ctx.ast, list);
        });
        handler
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
