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

use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{Ast, ExprData, NodeId, SymbolId, VariableKind};
use swc_next_ecma_semantic::{NameResolution, Reference, SymbolFlags};

#[cfg(debug_assertions)]
use super::in_nested_code;
use super::{Context, Declarations, Reduction, collect_callable};
use crate::compress::{inline::folded, value::Value};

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
        node_count: usize,
        collect_single_writes: bool,
    ) {
        if declarations.declarator_list.is_empty() {
            return;
        }
        let semantic = context.semantic;
        // Only the conditionals rewrite removes a repeated read.
        let max_uses = if context.options.conditionals { 2 } else { 1 };
        let check_single_writes = collect_single_writes && !declarations.writes.is_empty();
        if declarations.declarator_list.len() >= 64 {
            let est = declarations.declarator_list.len() / 4;
            self.collapse_reads.reserve(est);
            if max_uses == 2 {
                self.collapse_pairs.reserve(est);
            }
        }
        let mut nested_grown = false;
        let mut srw_candidates: Vec<(SymbolId, NodeId, NodeId, usize, usize)> = Vec::new();
        let mut srw_write_nodes: Vec<NodeId> = Vec::new();
        let mut needed_writes: FxHashSet<NodeId> = FxHashSet::default();
        let mut writes_scratch: Vec<NodeId> = Vec::new();

        for &(symbol, binding, declarator) in &declarations.declarator_list {
            if declarator.in_loop_head
                || !context.in_function.contains(symbol)
                || self.removed_symbols.contains(symbol)
                || self.inlined_symbols.contains(symbol)
            {
                continue;
            }
            let live_count = match self.live_uses.get(symbol.index()) {
                Some(&live) => live as usize,
                None => semantic.uses(symbol).len(),
            };
            if let Some(init) = declarator.init {
                // An alias target also gains the reads of its eliminated
                // aliases, so its live count does not bound its reads.
                let is_alias_target = self.alias_targets.contains(symbol);
                if !is_alias_target && (live_count == 0 || live_count > max_uses) {
                    continue;
                }
                let info = semantic.symbol(symbol);
                if !info.flags.intersects(
                    SymbolFlags::FUNCTION_SCOPED_VAR
                        | SymbolFlags::BLOCK_SCOPED_VAR
                        | SymbolFlags::CONST_VAR,
                ) || (info.name.len() == 9
                    && matches!(
                        ast.get_wtf8(info.name).as_bytes(),
                        b"arguments" | b"__proto__"
                    ))
                {
                    continue;
                }
                let mut iter = semantic.declarations(symbol);
                if iter.len() != 1 {
                    continue;
                }
                let declaration = iter.next().unwrap();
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
                let ref1 = semantic.reference(read);
                let nested1 = is_nested(ref1);
                if nested1 {
                    if !nested_grown {
                        self.nested_collapse_reads.grow_to(node_count);
                        nested_grown = true;
                    }
                    self.nested_collapse_reads.insert(ref1.node);
                }
                let ref2 = second.map(|(id, _)| semantic.reference(id));
                let nested2 = ref2.is_some_and(is_nested);
                if nested2 {
                    if !nested_grown {
                        self.nested_collapse_reads.grow_to(node_count);
                        nested_grown = true;
                    }
                    self.nested_collapse_reads.insert(ref2.unwrap().node);
                }
                // A read in a function or a class is not a target. Such a
                // declarator stays and stops the earlier values that can call
                // the function, which would see the binding initialized.
                if nested1 || nested2 {
                    continue;
                }
                if (!read_aliased && ref1.resolution() != NameResolution::Resolved(symbol))
                    || !ref1.flags.is_read_only()
                {
                    continue;
                }
                if let (Some(ref2), Some((_, second_aliased))) = (ref2, second)
                    && ((!second_aliased && ref2.resolution() != NameResolution::Resolved(symbol))
                        || !ref2.flags.is_read_only())
                {
                    continue;
                }
                // A function that moves to its use leaves its declarator, and a
                // binding that keeps a function from moving stays.
                if self.moved.declarators.contains(declaration.node)
                    || self.moved.blockers.contains(declaration.node)
                {
                    continue;
                }
                let kind = match declarator.kind {
                    VariableKind::Var => true,
                    VariableKind::Let | VariableKind::Const => {
                        !declarations.blocks_function(ast, info.name)
                    }
                    _ => false,
                };
                if !kind {
                    continue;
                }
                // Dispatch once on `init` to reject constant initializers
                // (left to `reduce_vars`) and avoid a second AST read in
                // `collect_callable` for common non-callable expressions.
                let may_be_callable = match ast.expr_data(init) {
                    ExprData::StringLiteral(_)
                    | ExprData::NumericLiteral(_)
                    | ExprData::BigIntLiteral(_)
                    | ExprData::BooleanLiteral(_)
                    | ExprData::NullLiteral(_) => continue,
                    ExprData::UnaryExpression(_)
                    | ExprData::BinaryExpression(_)
                    | ExprData::TemplateLiteral(_) => {
                        if Value::of(ast, init).is_some() {
                            continue;
                        }
                        false
                    }
                    ExprData::ParenthesizedExpression(_) => {
                        if Value::of(ast, init).is_some() {
                            continue;
                        }
                        true
                    }
                    ExprData::Function(_)
                    | ExprData::ArrowFunctionExpression(_)
                    | ExprData::ConditionalExpression(_)
                    | ExprData::LogicalExpression(_)
                    | ExprData::SequenceExpression(_)
                    | ExprData::AssignmentExpression(_)
                    | ExprData::ChainExpression(_) => true,
                    _ => false,
                };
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
                if (declarations.noinline.contains(read_node)
                    || second_info.is_some_and(|(node, _)| declarations.noinline.contains(node)))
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
                if may_be_callable {
                    collect_callable(ast, init, &mut self.collapse_functions);
                }
            } else if check_single_writes {
                if live_count < 2
                    || !matches!(declarator.kind, VariableKind::Var | VariableKind::Let)
                {
                    continue;
                }
                let info = semantic.symbol(symbol);
                if !info
                    .flags
                    .intersects(SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::BLOCK_SCOPED_VAR)
                    || info.flags.contains(SymbolFlags::CONST_VAR)
                    || (info.name.len() == 9
                        && matches!(
                            ast.get_wtf8(info.name).as_bytes(),
                            b"arguments" | b"__proto__"
                        ))
                {
                    continue;
                }
                let mut iter = semantic.declarations(symbol);
                if iter.len() != 1 {
                    continue;
                }
                let declaration = iter.next().unwrap();
                debug_assert_eq!(declaration.node, binding);
                if self.moved.declarators.contains(declaration.node)
                    || self.moved.blockers.contains(declaration.node)
                {
                    continue;
                }
                if declarator.kind == VariableKind::Let
                    && declarations.blocks_function(ast, info.name)
                {
                    continue;
                }
                let decl_boundary = context.scopes.enclosing_boundary(declaration.scope);
                writes_scratch.clear();
                let mut sole_read = None;
                let mut ok = true;
                let raw_uses = semantic.uses(symbol);
                let check_removed = raw_uses.len() != live_count;
                for &id in raw_uses {
                    if check_removed && self.is_removed(id) {
                        continue;
                    }
                    let reference = semantic.reference(id);
                    let nested = reference.scope != declaration.scope
                        && context.scopes.enclosing_boundary(reference.scope) != decl_boundary;
                    #[cfg(debug_assertions)]
                    debug_assert_eq!(
                        nested,
                        in_nested_code(semantic, reference.scope, declaration.scope)
                    );
                    if reference.resolution() != NameResolution::Resolved(symbol) || nested {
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
                {
                    let start = srw_write_nodes.len();
                    srw_write_nodes.extend_from_slice(&writes_scratch);
                    for &node in &writes_scratch {
                        needed_writes.insert(node);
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
                if needed_writes.remove(&node) && needed_writes.is_empty() {
                    break;
                }
            }
            for (symbol, declarator, read, start, end) in srw_candidates {
                let writes = &srw_write_nodes[start..end];
                if needed_writes.is_empty()
                    || writes.iter().all(|node| !needed_writes.contains(node))
                {
                    self.single_writes.insert(symbol, declarator, read, writes);
                }
            }
        }
    }
}
