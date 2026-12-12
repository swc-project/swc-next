//! Post-reduction read and write collection for `collapse_vars`.
//!
//! Identifies single-use local initializers and single-write assignments whose
//! values the traversal can collapse into their following reads.
//!
//! ```js
//! // Before
//! function f(g) {
//!   const a = g();
//!   return a.b;
//! }
//!
//! // After
//! function f(g) {
//!   return g().b;
//! }
//! ```

use swc_next_ecma_ast::{Ast, AstWtf8, ExprData, SymbolId, VariableKind};
use swc_next_ecma_semantic::{NameResolution, Reference, ReferenceId, Symbol, SymbolFlags};

use super::{
    Context, Declarations, Reduction, collect_callable, declarations::InitConstantHint,
    in_nested_code, is_reserved_inline_name,
};
use crate::{
    compress::{inline::folded, value::Value},
    id_set::IdSet,
};

impl Reduction {
    /// Records `symbol` if it is a binding that `collapse_vars` can remove: a
    /// local variable declared once by a declaration statement, with an
    /// initializer that is not a primitive constant, and with one use
    /// outside removed code that is a read after the declarator, outside
    /// functions and classes. The traversal moves the initializer only into
    /// a read in the following code of the same statement list.
    #[inline]
    pub(in crate::compress) fn collect_collapse_read(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
        info: Symbol,
        all_uses: &[ReferenceId],
    ) {
        // Only the conditionals rewrite removes a repeated read.
        let max_uses = if context.options.conditionals { 2 } else { 1 };
        if !info.flags.intersects(
            SymbolFlags::FUNCTION_SCOPED_VAR
                | SymbolFlags::BLOCK_SCOPED_VAR
                | SymbolFlags::CONST_VAR,
        ) || info
            .flags
            .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
        {
            return;
        }
        // Most symbols have more than `max_uses` uses and never lose a use.
        let lost_use = self.removed_count != 0 && self.symbol_lost_use.contains(symbol);
        if lost_use {
            let live = self.live_uses[symbol.index()] as usize;
            if live == 0 || live > max_uses {
                return;
            }
        } else if all_uses.len() > max_uses {
            return;
        }
        if !context.in_function.contains(symbol)
            || self.removed_symbols.contains(symbol)
            || self.inlined_symbols.contains(symbol)
            || !declarations.has_single_declarator(symbol)
        {
            return;
        }
        self.collect_collapse_read_slow(
            ast,
            context,
            declarations,
            symbol,
            info.name,
            (!lost_use).then_some(all_uses),
        );
    }

    #[inline(never)]
    fn collect_collapse_read_slow(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
        name: AstWtf8,
        direct_uses: Option<&[ReferenceId]>,
    ) {
        let semantic = context.semantic;
        let Some((recorded_binding, declarator)) = declarations.single_declarator_statement(symbol)
        else {
            return;
        };
        let Some(init) = declarator.init else {
            return;
        };
        // `arguments` can also name the arguments object, and a value
        // in place of `__proto__` in `{ __proto__ }` sets the prototype.
        if is_reserved_inline_name(ast, name) {
            return;
        }
        let mut iter = semantic.declarations(symbol);
        let (Some(declaration), None) = (iter.next(), iter.next()) else {
            return;
        };
        if declaration.node != recorded_binding {
            return;
        }
        let (read, second) = match direct_uses {
            Some(all_uses) => {
                debug_assert!(!all_uses.is_empty() && all_uses.len() <= 2);
                (all_uses[0], all_uses.get(1).copied())
            }
            None => {
                let mut uses = self.live_uses(semantic, symbol);
                let (Some(read), second, None) = (uses.next(), uses.next(), uses.next()) else {
                    unreachable!("live_uses count matched 1..=max_uses");
                };
                (read, second)
            }
        };
        let first_ref = semantic.reference(read);
        let second_ref = second.map(|id| semantic.reference(id));
        let mut has_nested = false;
        if in_nested_code(semantic, context.scopes, first_ref.scope, declaration.scope) {
            self.nested_collapse_reads.insert(first_ref.node);
            has_nested = true;
        }
        if let Some(second_ref) = second_ref
            && in_nested_code(
                semantic,
                context.scopes,
                second_ref.scope,
                declaration.scope,
            )
        {
            self.nested_collapse_reads.insert(second_ref.node);
            has_nested = true;
        }
        // A function that moves to its use leaves its declarator, and a
        // binding that keeps a function from moving stays.
        // A read in a function or a class is not a target. Such a
        // declarator stays and stops the earlier values that can call
        // the function, which would see the binding initialized.
        if has_nested
            || self.moved.declarators.contains(declaration.node)
            || self.moved.blockers.contains(declaration.node)
        {
            return;
        }
        let kind = match declarator.kind {
            VariableKind::Var => true,
            VariableKind::Let | VariableKind::Const => !declarations.blocks_function(ast, name),
            _ => false,
        };
        if !kind {
            return;
        }
        // Constants are left to `reduce_vars`, and a local `typeof`
        // comparison may still name a binding with a primitive value.
        let is_primitive = match declarator.init_hint {
            InitConstantHint::Literal => {
                debug_assert!(Value::of(ast, init).is_some());
                true
            }
            InitConstantHint::Never | InitConstantHint::Member | InitConstantHint::Ident => {
                debug_assert!(Value::of(ast, init).is_none());
                false
            }
            InitConstantHint::Maybe => Value::of(ast, init).is_some(),
        };
        if is_primitive {
            return;
        }
        let movable = |reference: Reference| {
            (reference.resolution() == NameResolution::Resolved(symbol)
                && reference.flags.is_read_only()
                && context.order.start(reference.node) >= declarator.extent.end)
                .then_some(reference.node)
        };
        let Some(read) = movable(first_ref) else {
            return;
        };
        // A function stays out of a call annotated with
        // `/*@__NOINLINE__*/`, as it does for `reduce_funcs`.
        if (declarations.noinline.contains(read)
            || second_ref.is_some_and(|second_ref| declarations.noinline.contains(second_ref.node)))
            && matches!(
                ast.expr_data(folded(ast, context, init)),
                ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
            )
        {
            return;
        }
        match second_ref {
            None => {
                self.collapse_reads.insert(declaration.node, read);
                collect_callable(ast, init, &mut self.collapse_functions);
            }
            Some(second_ref) => {
                let Some(second) = movable(second_ref) else {
                    return;
                };
                let order = context.order;
                let pair = if order.start(read) < order.start(second) {
                    (read, second)
                } else {
                    (second, read)
                };
                self.collapse_pairs.insert(declaration.node, pair);
                collect_callable(ast, init, &mut self.collapse_functions);
            }
        }
    }

    /// Collects uninitialized local `var` and `let` bindings declared once in
    /// a statement whose live uses are one read and one or more plain
    /// assignments in the same function. When conditional hoisting merges all
    /// writes into one, `collapse_vars` can drop both the assignment target
    /// and the declarator together.
    pub(in crate::compress) fn collect_single_read_writes(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        if declarations.writes.is_empty() {
            return;
        }
        let semantic = context.semantic;
        let mut candidates = IdSet::default();
        let mut plain_writes = IdSet::default();
        for &(node, _) in &declarations.writes {
            let Some(id) = semantic.reference_of(node) else {
                continue;
            };
            if self.is_removed(id) {
                continue;
            }
            let reference = semantic.reference(id);
            if reference.flags.is_write()
                && !reference.flags.is_read()
                && let NameResolution::Resolved(symbol) = reference.resolution()
                && context.in_function.contains(symbol)
                && !self.removed_symbols.contains(symbol)
                && !self.inlined_symbols.contains(symbol)
            {
                candidates.insert(symbol);
                plain_writes.insert(node);
            }
        }
        let mut writes = Vec::new();
        for symbol in candidates.iter() {
            let info = semantic.symbol(symbol);
            if !info
                .flags
                .intersects(SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::BLOCK_SCOPED_VAR)
                || info.flags.contains(SymbolFlags::CONST_VAR)
                || is_reserved_inline_name(ast, info.name)
            {
                continue;
            }
            let mut iter = semantic.declarations(symbol);
            let (Some(declaration), None) = (iter.next(), iter.next()) else {
                continue;
            };
            let Some(declarator) = declarations.statement(symbol, declaration.node) else {
                continue;
            };
            if declarator.init.is_some()
                || self.moved.declarators.contains(declaration.node)
                || self.moved.blockers.contains(declaration.node)
            {
                continue;
            }
            match declarator.kind {
                VariableKind::Var => {}
                VariableKind::Let if !declarations.blocks_function(ast, info.name) => {}
                _ => continue,
            }
            writes.clear();
            let mut sole_read = None;
            let mut ok = true;
            for id in self.live_uses(semantic, symbol) {
                let reference = semantic.reference(id);
                if reference.resolution() != NameResolution::Resolved(symbol)
                    || in_nested_code(semantic, context.scopes, reference.scope, declaration.scope)
                {
                    ok = false;
                    break;
                }
                if reference.flags.is_read_only() {
                    if sole_read.is_some()
                        || declarations.noinline.contains(reference.node)
                        || context.order.start(reference.node) < declarator.extent.end
                    {
                        ok = false;
                        break;
                    }
                    sole_read = Some(reference.node);
                } else if reference.flags.is_write()
                    && !reference.flags.is_read()
                    && plain_writes.contains(reference.node)
                {
                    writes.push(reference.node);
                } else {
                    ok = false;
                    break;
                }
            }
            if ok
                && let Some(read) = sole_read
                && !writes.is_empty()
            {
                self.single_writes
                    .insert(symbol, declarator.node.node_id(), read, &writes);
            }
        }
    }
}
