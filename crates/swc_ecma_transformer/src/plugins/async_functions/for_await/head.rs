use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{
    Argument, BindingPattern, DUMMY_SP, ForOfStatement, ForStatementLeft, NodeKindData, ScopeId,
    Stmt, VariableKind,
};
use swc_next_ecma_semantic::{
    SymbolFlags,
    scope::{ScopeFlags, ScopeKind},
};

use super::{LoopIterator, Mode};
use crate::context::{BoundIdentifier, HelperKind, TransformCtx};

impl LoopIterator {
    pub(super) fn init(
        node: ForOfStatement,
        scope: ScopeId,
        mode: Mode,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> (Self, (Stmt, Option<Stmt>)) {
        let source = node.right(ctx.ast);
        let iteration = ctx.current_scope();
        let mut uses = FxHashSet::default();
        let mut captured = FxHashSet::default();
        let mut direct_eval = false;
        ctx.move_subtree_with_references(source, iteration, scope, |ast, model, id, reference| {
            if let Some(symbol) = reference.symbol {
                if model.scope_of_symbol(symbol) == iteration {
                    uses.insert(id);
                    captured.insert(symbol);
                }
            } else if ast.get_utf8(model.reference_names()[id]) == "eval" {
                direct_eval = true;
            }
        });
        let callee = ctx.helper_reference(HelperKind::ForAwait, scope);
        let init = ctx.call(callee, [Argument::Expr(source)]);
        let mut names = ctx
            .semantic()
            .bindings(iteration)
            .filter(|&symbol| direct_eval || captured.contains(&symbol))
            .filter_map(|symbol| {
                let declaration = ctx
                    .semantic()
                    .declaration(ctx.semantic().symbol_declaration(symbol));
                let NodeKindData::BindingIdentifier(id) = ctx.ast.kind_data(declaration.node)
                else {
                    return None;
                };
                Some((symbol, id.name(ctx.ast)))
            })
            .collect::<Vec<_>>();
        if names.is_empty() {
            let binding = BoundIdentifier::named(
                ctx,
                scope,
                "_iterator",
                SymbolFlags::BLOCK_SCOPED_VAR | SymbolFlags::CONST_VAR,
            );
            let stmt = ctx.binding_statement(VariableKind::Const, binding.identifier, Some(init));
            return (Self { binding, mode }, (stmt, None));
        }

        // The iterable sees a separate uninitialized environment, including
        // through closures called after the loop. A for-in over null creates
        // that environment without entering the body or initializing a name.
        names.sort_unstable_by_key(|&(symbol, _)| symbol.index());
        let binding =
            BoundIdentifier::named(ctx, scope, "_iterator", SymbolFlags::BLOCK_SCOPED_VAR);
        let decl = ctx.binding_statement(VariableKind::Let, binding.identifier, None);
        let ids = names
            .into_iter()
            .map(|(symbol, name)| (symbol, ctx.ast.binding_identifier(DUMMY_SP, name)))
            .collect::<Vec<_>>();
        let elements = ids
            .iter()
            .map(|&(_, id)| Some(BindingPattern::BindingIdentifier(id)))
            .collect::<Vec<_>>();
        let assign = binding.assign(ctx, scope, DUMMY_SP, init);
        let guard = ctx.add_node(|ast| {
            let elements = ast.add_sub_range(elements);
            let pattern = BindingPattern::ArrayPattern(ast.array_pattern(DUMMY_SP, elements, None));
            let item = ast.variable_declarator(DUMMY_SP, pattern, None, None, false);
            let items = ast.add_sub_range([item]);
            let left = ForStatementLeft::VariableDeclaration(ast.variable_declaration(
                DUMMY_SP,
                VariableKind::Let,
                items,
                false,
            ));
            let null = ast.expr_null_literal(DUMMY_SP);
            let exprs = ast.add_sub_range([assign, null]);
            let right = ast.expr_sequence_expression(DUMMY_SP, exprs);
            let empty = ast.stmt_empty_statement(DUMMY_SP);
            ast.stmt_for_in_statement(DUMMY_SP, left, right, empty)
        });
        let flags = ctx.semantic().scope(scope).flags & ScopeFlags::STRICT;
        let head = ctx.create_child_scope(scope, guard.node_id(), ScopeKind::Block, flags);
        for (symbol, id) in ids {
            let alias = ctx.register_binding(head, id, SymbolFlags::BLOCK_SCOPED_VAR);
            ctx.split_binding_uses(symbol, alias, |id| uses.contains(&id));
        }
        ctx.move_subtree_to_scope(assign, scope, head);
        (Self { binding, mode }, (decl, Some(guard)))
    }
}
