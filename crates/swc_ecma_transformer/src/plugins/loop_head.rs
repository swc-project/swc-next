//! A lowered loop evaluates its source before any per-iteration bindings exist.
//! Keep the head's uninitialized bindings visible to the source and its closures.

use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{
    Ast, AstUtf8, BindingPattern, BlockStatement, DUMMY_SP, Expr, ForStatementLeft, GetSpan,
    NodeId, NodeKind, NodeKindData, ReferenceId, ScopeId, Stmt, SubRange, SymbolId, VariableKind,
    WalkFilter,
};
use swc_next_ecma_semantic::{
    Reference, ScopeModel, SymbolFlags,
    scope::{ScopeFlags, ScopeKind},
};

use crate::context::{BoundIdentifier, TransformCtx};

pub(crate) struct LoopHead {
    names: Vec<(SymbolId, AstUtf8)>,
    uses: FxHashSet<ReferenceId>,
    source_scope: ScopeId,
}

impl LoopHead {
    /// For await moves the source unconditionally. Reuse that traversal to
    /// find captures. Other loops keep the source in place unless it needs a guard.
    pub(crate) fn capture(
        source: Expr,
        destination: Option<ScopeId>,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Self> {
        let iteration = ctx.current_scope();
        let mut uses = FxHashSet::default();
        let mut captured = FxHashSet::default();
        let mut direct_eval = false;
        let mut observe = |ast: &Ast<'_>, model: &ScopeModel<'_>, id, reference: Reference| {
            if let Some(symbol) = reference.symbol {
                if model.scope_of_symbol(symbol) == iteration {
                    uses.insert(id);
                    captured.insert(symbol);
                }
            } else if ast.get_utf8(model.reference_names()[id]) == "eval" {
                direct_eval = true;
            }
        };
        if let Some(scope) = destination {
            ctx.move_subtree_with_references(source, iteration, scope, observe);
        } else {
            let model = ctx.semantic();
            let refs = WalkFilter::js(&[NodeKind::IdentifierReference, NodeKind::JsxIdentifier]);
            ctx.ast.for_each_node(source.node_id(), &refs, |node| {
                if let Some(id) = model.reference_of(node.node_id()) {
                    observe(ctx.ast, model, id, model.reference(id));
                }
            });
        }
        if captured.is_empty() && !direct_eval {
            return None;
        }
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
            return None;
        }
        names.sort_unstable_by_key(|&(symbol, _)| symbol.index());
        Some(Self {
            names,
            uses,
            source_scope: destination.unwrap_or(iteration),
        })
    }

    /// A for-in over null creates the environment without entering the
    /// body or ever initializing a name, even after the real loop finishes.
    pub(crate) fn guard(
        self,
        binding: BoundIdentifier,
        init: Expr,
        scope: ScopeId,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> (Stmt, Stmt) {
        let Self {
            names,
            uses,
            source_scope,
        } = self;
        let decl = ctx.binding_statement(VariableKind::Let, binding.identifier, None);
        let ids = names
            .into_iter()
            .map(|(symbol, name)| (symbol, ctx.ast.binding_identifier(DUMMY_SP, name)))
            .collect::<Vec<_>>();
        let elements = ids
            .iter()
            .map(|&(_, id)| Some(BindingPattern::BindingIdentifier(id)))
            .collect::<Vec<_>>();
        let assign = binding.assign(ctx, source_scope, DUMMY_SP, init);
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
        ctx.move_subtree_to_scope(assign, source_scope, head);
        (decl, guard)
    }

    /// Evaluate the source once in its own environment. A labelled loop
    /// stays inside the block, with all its original labels.
    pub(crate) fn preserve(
        self,
        node: Stmt,
        source: Expr,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> (NodeId, Stmt) {
        let iteration = ctx.current_scope();
        let parent = ctx.semantic().scope(iteration).parent.expect("loop parent");
        let (outer, scope) = block(parent, ctx);
        let binding = BoundIdentifier::named(ctx, scope, "_source", SymbolFlags::BLOCK_SCOPED_VAR);
        let (decl, guard) = self.guard(binding, source, scope, ctx);
        ctx.reparent_scope(iteration, scope);
        let value = binding.read(ctx);
        match ctx.ast.kind_data(node.node_id()) {
            NodeKindData::ForOfStatement(stmt) => stmt.set_right(ctx.ast, value),
            NodeKindData::ForInStatement(stmt) => stmt.set_right(ctx.ast, value),
            _ => unreachable!(),
        }
        let (target, statement) = labeled(node, ctx);
        let body = ctx.ast.add_sub_range([decl, guard, statement]);
        outer.set_body(ctx.ast, body);
        (target, Stmt::BlockStatement(outer))
    }
}

pub(crate) fn block(parent: ScopeId, ctx: &mut TransformCtx<'_, '_>) -> (BlockStatement, ScopeId) {
    let block = ctx.ast.block_statement(DUMMY_SP, SubRange::empty());
    let flags = ctx.semantic().scope(parent).flags & ScopeFlags::STRICT;
    let scope = ctx.create_child_scope(parent, block.node_id(), ScopeKind::Block, flags);
    (block, scope)
}

/// Keep labels directly on the loop so a labelled continue still targets it.
/// Replace the outermost label (or the loop itself) on the way out.
pub(crate) fn labeled(mut statement: Stmt, ctx: &mut TransformCtx<'_, '_>) -> (NodeId, Stmt) {
    let mut target = ctx.ancestors().next().expect("loop");
    let labels = ctx
        .ancestors()
        .skip(1)
        .map_while(|id| match ctx.ast.kind_data(id) {
            NodeKindData::LabeledStatement(label) => Some(label),
            _ => None,
        })
        .collect::<Vec<_>>();
    for label in labels {
        target = label.node_id();
        statement = ctx.add_node(|ast| {
            ast.stmt_labeled_statement(label.span(ast), label.label(ast), statement)
        });
    }
    (target, statement)
}
