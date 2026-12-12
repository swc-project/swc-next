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

use swc_next_ecma_ast::{Ast, ExprData, SymbolId, VariableKind};
use swc_next_ecma_semantic::{NameResolution, ReferenceId, Symbol, SymbolFlags};

use super::{Context, Declarations, Reduction, collect_callable, in_nested_code};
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
    pub(in crate::compress) fn collect_collapse_read(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
        info: Symbol,
    ) {
        let semantic = context.semantic;
        // Only the conditionals rewrite removes a repeated read.
        let max_uses = if context.options.conditionals { 2 } else { 1 };
        // Most symbols have no use or more than one.
        let uses = semantic.uses(symbol).len();
        let is_alias_target = self.alias_targets.contains(symbol);
        if uses == 0
            || uses > max_uses && self.removed_count == 0 && !is_alias_target
            || !info.flags.intersects(
                SymbolFlags::FUNCTION_SCOPED_VAR
                    | SymbolFlags::BLOCK_SCOPED_VAR
                    | SymbolFlags::CONST_VAR,
            )
            || !context.in_function.contains(symbol)
            || self.removed_symbols.contains(symbol)
            || self.inlined_symbols.contains(symbol)
        {
            return;
        }
        let (read, second) = if is_alias_target {
            let mut uses = self.post_alias_live_uses(semantic, symbol);
            let (Some(read), second, None) = (uses.next(), uses.next(), uses.next()) else {
                return;
            };
            (read, second)
        } else {
            let mut uses = self.live_uses(semantic, symbol);
            let (Some(read), second, None) = (uses.next(), uses.next(), uses.next()) else {
                return;
            };
            ((read, false), second.map(|id| (id, false)))
        };
        if second.is_some() && max_uses < 2 {
            return;
        }
        // `arguments` can also name the arguments object, and a value
        // in place of `__proto__` in `{ __proto__ }` sets the prototype.
        if matches!(
            ast.get_wtf8(info.name).as_bytes(),
            b"arguments" | b"__proto__"
        ) {
            return;
        }
        let mut iter = semantic.declarations(symbol);
        let (Some(declaration), None) = (iter.next(), iter.next()) else {
            return;
        };
        let Some(declarator) = declarations.statement(symbol, declaration.node) else {
            return;
        };
        let Some(init) = declarator.init else {
            return;
        };
        for (read, _) in std::iter::once(read).chain(second) {
            let reference = semantic.reference(read);
            if in_nested_code(semantic, reference.scope, declaration.scope) {
                self.nested_collapse_reads.insert(reference.node);
            }
        }
        // A function that moves to its use leaves its declarator, and a
        // binding that keeps a function from moving stays.
        if self.moved.declarators.contains(declaration.node)
            || self.moved.blockers.contains(declaration.node)
        {
            return;
        }
        let kind = match declarator.kind {
            VariableKind::Var => true,
            VariableKind::Let | VariableKind::Const => {
                !declarations.blocks_function(ast, info.name)
            }
            _ => false,
        };
        // A read in a function or a class is not a target. Such a
        // declarator stays and stops the earlier values that can call
        // the function, which would see the binding initialized.
        let nested = |(read, _): (ReferenceId, bool)| {
            in_nested_code(semantic, semantic.reference(read).scope, declaration.scope)
        };
        if nested(read) || second.is_some_and(nested) {
            return;
        }
        let movable = |(read, is_aliased): (ReferenceId, bool)| {
            let reference = semantic.reference(read);
            ((is_aliased || reference.resolution() == NameResolution::Resolved(symbol))
                && reference.flags.is_read_only()
                && context.order.start(reference.node) >= declarator.extent.end)
                .then_some(reference.node)
        };
        // Constants are left to `reduce_vars`, and a local `typeof`
        // comparison may still name a binding with a primitive value.
        if !kind || Value::of(ast, init).is_some() {
            return;
        }
        let Some(read) = movable(read) else {
            return;
        };
        // A function stays out of a call annotated with
        // `/*@__NOINLINE__*/`, as it does for `reduce_funcs`.
        if (declarations.noinline.contains(read)
            || second.is_some_and(|(second, _)| {
                declarations
                    .noinline
                    .contains(semantic.reference(second).node)
            }))
            && matches!(
                ast.expr_data(folded(ast, context, init)),
                ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
            )
        {
            return;
        }
        match second {
            None => {
                self.collapse_reads.insert(declaration.node, read);
                collect_callable(ast, init, &mut self.collapse_functions);
            }
            Some(second) => {
                let Some(second) = movable(second) else {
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
                || matches!(
                    ast.get_wtf8(info.name).as_bytes(),
                    b"arguments" | b"__proto__"
                )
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
                    || in_nested_code(semantic, reference.scope, declaration.scope)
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
