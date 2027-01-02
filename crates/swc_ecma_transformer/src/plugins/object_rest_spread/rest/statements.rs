use swc_next_ecma_ast::{
    AssignmentTarget, BindingPattern, CatchClause, DUMMY_SP, Decl, Expr, ForStatementLeft,
    ForStatementLeftData, SimpleAssignmentTarget, Stmt, VariableKind,
};
use swc_next_ecma_semantic::{
    SymbolFlags,
    scope::{ScopeFlags, ScopeKind},
};

use super::{Lowerer, Rest, target_pattern};
use crate::{
    context::{Anchor, BoundIdentifier, TransformCtx},
    plugins::loop_head::LoopHead,
};

impl Rest {
    pub(crate) fn exit_catch_clause(&self, clause: CatchClause, ctx: &mut TransformCtx<'_, '_>) {
        let Some(pattern) = clause.param(ctx.ast) else {
            return;
        };
        if !self.contains(pattern) {
            return;
        }
        let temp = BoundIdentifier::named(
            ctx,
            ctx.current_scope(),
            "_error",
            SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::CATCH_VAR,
        );
        clause.set_param(
            ctx.ast,
            Some(BindingPattern::BindingIdentifier(temp.identifier)),
        );
        let bindings = self.bindings(pattern, temp, VariableKind::Let, ctx);
        let body = clause.body(ctx.ast).node_id();
        ctx.inject_statement(body, bindings, Anchor::First);
        ctx.inject_statements_to(body);
    }

    pub(crate) fn exit_loop(
        &self,
        left: ForStatementLeft,
        body: Stmt,
        source: Option<Expr>,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<(ForStatementLeft, Stmt, Option<LoopHead>)> {
        let mut head = None;
        let (left, statement) = match ctx.ast.for_statement_left_data(left) {
            ForStatementLeftData::VariableDeclaration(decl) => {
                let item = decl.declarators(ctx.ast).get_node(ctx.ast, 0)?;
                let pattern = item.id(ctx.ast);
                if !self.contains(pattern) {
                    return None;
                }
                let kind = decl.kind(ctx.ast);
                // Capture the original bindings before introducing _item or
                // other temporaries. Lowered for-await already owns the source.
                if kind != VariableKind::Var
                    && let Some(source) = source
                {
                    head = LoopHead::capture(source, None, ctx);
                }
                let flags = match kind {
                    VariableKind::Var => SymbolFlags::FUNCTION_SCOPED_VAR,
                    VariableKind::Let => SymbolFlags::BLOCK_SCOPED_VAR,
                    _ => SymbolFlags::BLOCK_SCOPED_VAR | SymbolFlags::CONST_VAR,
                };
                let temp = BoundIdentifier::named(ctx, ctx.current_scope(), "_item", flags);
                item.set_id(ctx.ast, BindingPattern::BindingIdentifier(temp.identifier));
                (left, self.bindings(pattern, temp, kind, ctx))
            }
            ForStatementLeftData::AssignmentTarget(target) => {
                let pattern = target_pattern(target, ctx.ast)?;
                if !self.needs_assignment(pattern) {
                    return None;
                }
                let scope = ctx.current_scope();
                let temp = ctx.generate_var(scope, "_item");
                let write = temp.reference_write(ctx, scope, DUMMY_SP);
                let target = AssignmentTarget::SimpleAssignmentTarget(
                    SimpleAssignmentTarget::IdentifierReference(write),
                );
                let mut effects = Vec::new();
                Lowerer::assignments(ctx, self, &mut effects).unpack(pattern, temp);
                let effects = ctx.ast.add_sub_range(effects);
                let stmt = ctx.add_node(|ast| {
                    let expr = ast.expr_sequence_expression(DUMMY_SP, effects);
                    ast.stmt_expression_statement(DUMMY_SP, expr)
                });
                (ForStatementLeft::AssignmentTarget(target), stmt)
            }
        };
        // A binding in the original block may shadow the iteration variable.
        // Keep that block nested below the new per-iteration bindings.
        let stmts = ctx.ast.add_sub_range([statement, body]);
        let block = ctx.add_node(|ast| ast.stmt_block_statement(DUMMY_SP, stmts));
        let parent = ctx.current_scope();
        let flags = ctx.semantic().scope(parent).flags & ScopeFlags::STRICT;
        let scope = ctx.create_child_scope(parent, block.node_id(), ScopeKind::Block, flags);
        if let Some(child) = ctx.semantic().scope_of(body.node_id()) {
            ctx.reparent_scope(child, scope);
        }
        Some((left, block, head))
    }

    fn bindings(
        &self,
        pattern: BindingPattern,
        temp: BoundIdentifier,
        kind: VariableKind,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Stmt {
        let mut declarations = Vec::new();
        Lowerer::declarations(ctx, self, kind, &mut declarations).unpack(pattern, temp);
        let declarations = ctx.ast.add_sub_range(declarations);
        let decl =
            ctx.add_node(|ast| ast.variable_declaration(DUMMY_SP, kind, declarations, false));
        Stmt::Declaration(Decl::VariableDeclaration(decl))
    }
}
