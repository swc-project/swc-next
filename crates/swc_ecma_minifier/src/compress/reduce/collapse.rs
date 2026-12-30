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

use swc_next_ecma_ast::{Ast, Expr, ExprData, NodeId, NodeKind, SymbolId, VariableKind};
use swc_next_ecma_semantic::{Reference, SymbolFlags};

#[cfg(debug_assertions)]
use super::in_nested_code;
use super::{Context, Declarations, Reduction};
use crate::{
    compress::{
        inline::folded,
        value::{Value, skip_parentheses},
    },
    id_map::IdMap,
};

impl Reduction {
    /// Collects `collapse_vars` read targets (1–2 live reads of initialized
    /// local declarators) and, when `collect_single_writes` is set,
    /// uninitialized single-read local `var`/`let` bindings with plain
    /// assignments, in a single pass over `declarations.declarator_list`.
    ///
    /// Every single-declaration variable declarator is stored in
    /// `declarator_list`; symbols spilled to `overflow_declarators` have
    /// multiple declarations and are never eligible.
    pub(in crate::compress) fn collect_collapse_candidates(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        collect_single_writes: bool,
    ) {
        if declarations.declarator_list.is_empty() {
            return;
        }
        let semantic = context.semantic;
        // Only the conditionals rewrite removes a repeated read.
        let max_uses = if context.options.conditionals { 2 } else { 1 };
        // The statement-list rewrite removes the reads that assign the
        // properties of an object literal; see `collect_collapse_group`.
        let join_objects = context.options.join_vars
            && context.options.sequences
            && context.options.pristine_globals;
        let check_single_writes = collect_single_writes && !declarations.writes.is_empty();
        if declarations.declarator_list.len() >= 64 {
            let est = declarations.declarator_list.len() / 4;
            self.collapse_reads.reserve(est);
            if max_uses == 2 {
                self.collapse_pairs.reserve(est / 4);
            }
        }
        let has_alias_targets = !self.alias_targets.is_known_empty();
        let has_removed_symbols = !self.removed_symbols.is_known_empty();
        let has_inlined_symbols = !self.inlined_symbols.is_known_empty();
        let has_noinline = !declarations.noinline.is_known_empty();
        let has_live_uses = !self.live_uses.is_empty();
        let mut srw_candidates: Vec<(SymbolId, NodeId, NodeId, usize, usize)> = Vec::new();
        let mut srw_write_nodes: Vec<NodeId> = Vec::new();
        let mut needed_writes = IdMap::default();
        let mut needed_bloom1 = 0u64;
        let mut needed_bloom2 = 0u64;
        let mut writes_scratch: Vec<NodeId> = Vec::new();

        for &(symbol, binding, declarator) in &declarations.declarator_list {
            if declarator.in_loop_head
                || !context.in_function.contains(symbol)
                || (has_removed_symbols && self.removed_symbols.contains(symbol))
                || (has_inlined_symbols && self.inlined_symbols.contains(symbol))
            {
                continue;
            }
            let live_count = if has_live_uses {
                match self.live_uses.get(symbol.index()) {
                    Some(&live) => live as usize,
                    None => semantic.uses(symbol).len(),
                }
            } else {
                semantic.uses(symbol).len()
            };
            if let Some(init) = declarator.init {
                // An alias target also gains the reads of its eliminated
                // aliases, so its live count does not bound its reads.
                let is_alias_target = has_alias_targets && self.alias_targets.contains(symbol);
                if !is_alias_target && live_count > max_uses {
                    if join_objects
                        && live_count <= MAX_GROUP_READS
                        && matches!(
                            ast.node_kind(init.node_id()),
                            NodeKind::ObjectExpression | NodeKind::ParenthesizedExpression
                        )
                    {
                        self.collect_collapse_group(
                            ast,
                            context,
                            declarations,
                            symbol,
                            binding,
                            declarator,
                            init,
                        );
                    }
                    continue;
                }
                if !is_alias_target && live_count == 0 {
                    continue;
                }
                let flags = semantic.symbol_flags(symbol);
                if !flags.intersects(
                    SymbolFlags::FUNCTION_SCOPED_VAR
                        | SymbolFlags::BLOCK_SCOPED_VAR
                        | SymbolFlags::CONST_VAR,
                ) {
                    continue;
                }
                let name = semantic.symbol_name(symbol);
                if name.len() == 9
                    && matches!(ast.get_wtf8(name).as_bytes(), b"arguments" | b"__proto__")
                {
                    continue;
                }
                if semantic.declaration_ids(symbol).len() != 1 {
                    continue;
                }
                let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
                debug_assert_eq!(declaration.node, binding);
                // Each read is paired with whether it is a redirected read of
                // an eliminated alias, which resolves to the alias binding.
                let (read, second) = if is_alias_target {
                    let mut uses = self.post_alias_live_uses(semantic, symbol);
                    let (Some(first), second, None) = (uses.next(), uses.next(), uses.next())
                    else {
                        continue;
                    };
                    if second.is_some() && max_uses < 2 {
                        continue;
                    }
                    (first, second)
                } else {
                    let raw_uses = semantic.uses(symbol);
                    if raw_uses.len() == live_count {
                        ((raw_uses[0], false), raw_uses.get(1).map(|&id| (id, false)))
                    } else {
                        let mut uses = self.live_uses(semantic, symbol);
                        let Some(first) = uses.next() else {
                            continue;
                        };
                        ((first, false), uses.next().map(|id| (id, false)))
                    }
                };
                let (read, read_aliased) = read;
                let ref1 = semantic.reference(read);
                let ref2 = second.map(|(id, _)| semantic.reference(id));
                let (nested1, nested2) = if ref1.scope == declaration.scope
                    && ref2.is_none_or(|r| r.scope == declaration.scope)
                {
                    (false, false)
                } else {
                    let decl_boundary = context.scopes.enclosing_boundary(declaration.scope);
                    let is_nested = |reference: Reference| {
                        let nested = reference.scope != declaration.scope
                            && context.scopes.enclosing_boundary(reference.scope) != decl_boundary;
                        #[cfg(debug_assertions)]
                        debug_assert_eq!(
                            nested,
                            in_nested_code(semantic, reference.scope, declaration.scope)
                        );
                        nested
                    };
                    (is_nested(ref1), ref2.is_some_and(is_nested))
                };
                if nested1 || nested2 {
                    let decl_container = super::enclosing_container(semantic, declaration.scope);
                    if nested1 {
                        self.nested_collapse_reads.push((ref1.node, decl_container));
                    }
                    if let Some(ref2) = ref2.filter(|_| nested2) {
                        self.nested_collapse_reads.push((ref2.node, decl_container));
                    }
                    // A read in a function or a class is not a target. Such a
                    // declarator stays and stops the earlier values that can call
                    // the function, which would see the binding initialized.
                    continue;
                }
                if (!read_aliased && ref1.symbol != Some(symbol)) || !ref1.flags.is_read_only() {
                    continue;
                }
                if let (Some(ref2), Some((_, second_aliased))) = (ref2, second)
                    && ((!second_aliased && ref2.symbol != Some(symbol))
                        || !ref2.flags.is_read_only())
                {
                    continue;
                }
                // A function that moves to its use leaves its declarator, and a
                // binding that keeps a function from moving stays.
                if self.moved.blocks_collapse(declaration.node) {
                    continue;
                }
                let kind = match declarator.kind {
                    VariableKind::Var => true,
                    VariableKind::Let | VariableKind::Const => {
                        !declarations.blocks_function(ast, name)
                    }
                    _ => false,
                };
                if !kind {
                    continue;
                }
                // Reject constant initializers (left to `reduce_vars`).
                match ast.expr_data(init) {
                    ExprData::StringLiteral(_)
                    | ExprData::NumericLiteral(_)
                    | ExprData::BigIntLiteral(_)
                    | ExprData::BooleanLiteral(_)
                    | ExprData::NullLiteral(_) => continue,
                    ExprData::UnaryExpression(_)
                    | ExprData::BinaryExpression(_)
                    | ExprData::TemplateLiteral(_)
                    | ExprData::ParenthesizedExpression(_)
                        if Value::of(ast, init).is_some() =>
                    {
                        continue;
                    }
                    _ => {}
                }
                let order = context.order;
                let read_node = ref1.node;
                let read_start = order.start(read_node);
                if read_start < declarator.extent.end {
                    continue;
                }
                let second_info = match ref2 {
                    None => None,
                    Some(ref2) => {
                        let node = ref2.node;
                        let start = order.start(node);
                        if start < declarator.extent.end {
                            continue;
                        }
                        Some((node, start))
                    }
                };
                // A function stays out of a call annotated with
                // `/*@__NOINLINE__*/`, as it does for `reduce_funcs`.
                if has_noinline
                    && (declarations.noinline.contains(read_node)
                        || second_info
                            .is_some_and(|(node, _)| declarations.noinline.contains(node)))
                    && matches!(
                        ast.expr_data(folded(ast, context, init)),
                        ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
                    )
                {
                    continue;
                }
                match second_info {
                    None => {
                        self.collapse_reads.insert(declaration.node, read_node);
                    }
                    Some((second_node, second_start)) => {
                        let pair = if read_start < second_start {
                            (read_node, second_node)
                        } else {
                            (second_node, read_node)
                        };
                        self.collapse_pairs.insert(declaration.node, pair);
                    }
                }
            } else if check_single_writes {
                if !matches!(declarator.kind, VariableKind::Var | VariableKind::Let)
                    || live_count < 2
                    || !context.not_read_only.contains(symbol)
                {
                    continue;
                }
                let flags = semantic.symbol_flags(symbol);
                if !flags
                    .intersects(SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::BLOCK_SCOPED_VAR)
                    || flags.contains(SymbolFlags::CONST_VAR)
                {
                    continue;
                }
                let name = semantic.symbol_name(symbol);
                if name.len() == 9
                    && matches!(ast.get_wtf8(name).as_bytes(), b"arguments" | b"__proto__")
                {
                    continue;
                }
                if semantic.declaration_ids(symbol).len() != 1 {
                    continue;
                }
                let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
                debug_assert_eq!(declaration.node, binding);
                if self.moved.blocks_collapse(declaration.node) {
                    continue;
                }
                if declarator.kind == VariableKind::Let && declarations.blocks_function(ast, name) {
                    continue;
                }
                let raw_uses = semantic.uses(symbol);
                let mut decl_boundary = None;
                writes_scratch.clear();
                let mut sole_read = None;
                let mut ok = true;
                let check_removed = raw_uses.len() != live_count;
                for &id in raw_uses {
                    if check_removed && self.is_removed(id) {
                        continue;
                    }
                    let reference = semantic.reference(id);
                    let nested = reference.scope != declaration.scope && {
                        let boundary = *decl_boundary.get_or_insert_with(|| {
                            context.scopes.enclosing_boundary(declaration.scope)
                        });
                        context.scopes.enclosing_boundary(reference.scope) != boundary
                    };
                    #[cfg(debug_assertions)]
                    debug_assert_eq!(
                        nested,
                        in_nested_code(semantic, reference.scope, declaration.scope)
                    );
                    if reference.symbol != Some(symbol) || nested {
                        ok = false;
                        break;
                    }
                    if reference.flags.is_read_only() {
                        if sole_read.is_some() {
                            ok = false;
                            break;
                        }
                        sole_read = Some(reference.node);
                    } else if reference.flags.is_write() && !reference.flags.is_read() {
                        writes_scratch.push(reference.node);
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok
                    && let Some(read) = sole_read
                    && !writes_scratch.is_empty()
                    && !(has_noinline && declarations.noinline.contains(read))
                    && context.order.start(read) >= declarator.extent.end
                {
                    let start = srw_write_nodes.len();
                    srw_write_nodes.extend_from_slice(&writes_scratch);
                    for &node in &writes_scratch {
                        let h = (node.index() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                        needed_bloom1 |= 1u64 << (h & 63);
                        needed_bloom2 |= 1u64 << ((h >> 6) & 63);
                        needed_writes.insert(node, ());
                    }
                    srw_candidates.push((
                        symbol,
                        declarator.node.node_id(),
                        read,
                        start,
                        srw_write_nodes.len(),
                    ));
                }
            }
        }

        if !srw_candidates.is_empty() {
            // Confirm that each candidate's write-only references are plain
            // assignments (`a = expr`, not destructuring or for-in/of targets).
            for &(node, _) in &declarations.writes {
                let h = (node.index() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                if (needed_bloom1 & (1u64 << (h & 63))) != 0
                    && (needed_bloom2 & (1u64 << ((h >> 6) & 63))) != 0
                    && needed_writes.remove(&node).is_some()
                    && needed_writes.is_empty()
                {
                    break;
                }
            }
            for (symbol, declarator, read, start, end) in srw_candidates {
                let writes = &srw_write_nodes[start..end];
                if needed_writes.is_empty()
                    || writes.iter().all(|node| !needed_writes.contains_key(node))
                {
                    self.single_writes.insert(symbol, declarator, read, writes);
                }
            }
        }
    }
}

/// The most reads that a collapse group of an object literal tracks.
const MAX_GROUP_READS: usize = 8;

impl Reduction {
    /// Records the reads of a binding initialized with an object literal in
    /// `collapse_groups` when the initializer can move into any one of them:
    /// each read follows the declarator in the same function and is not a
    /// write.
    #[cold]
    #[inline(never)]
    #[expect(clippy::too_many_arguments)]
    fn collect_collapse_group(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
        binding: NodeId,
        declarator: super::Declarator,
        init: Expr,
    ) {
        if !matches!(
            ast.expr_data(skip_parentheses(ast, init)),
            ExprData::ObjectExpression(_)
        ) {
            return;
        }
        let semantic = context.semantic;
        let flags = semantic.symbol_flags(symbol);
        let name = semantic.symbol_name(symbol);
        if !flags.intersects(
            SymbolFlags::FUNCTION_SCOPED_VAR
                | SymbolFlags::BLOCK_SCOPED_VAR
                | SymbolFlags::CONST_VAR,
        ) || (name.len() == 9
            && matches!(ast.get_wtf8(name).as_bytes(), b"arguments" | b"__proto__"))
        {
            return;
        }
        let mut iter = semantic.declarations(symbol);
        if iter.len() != 1 {
            return;
        }
        let declaration = iter.next().unwrap();
        debug_assert_eq!(declaration.node, binding);
        if self.moved.blocks_collapse(declaration.node) {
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
        let decl_boundary = context.scopes.enclosing_boundary(declaration.scope);
        let mut reads: Vec<u64> = Vec::with_capacity(MAX_GROUP_READS);
        for id in self.live_uses(semantic, symbol) {
            let reference = semantic.reference(id);
            let nested = reference.scope != declaration.scope
                && context.scopes.enclosing_boundary(reference.scope) != decl_boundary;
            let start = context.order.start(reference.node);
            if nested
                || reference.symbol != Some(symbol)
                || !reference.flags.is_read_only()
                || start < declarator.extent.end
            {
                return;
            }
            reads.push((u64::from(start) << 32) | (reference.node.index() as u64));
        }
        reads.sort_unstable();
        let reads: Box<[NodeId]> = reads
            .into_iter()
            .map(|entry| NodeId::from_usize((entry as u32) as usize))
            .collect();
        self.collapse_groups.insert(declaration.node, reads);
    }
}
